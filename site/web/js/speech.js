/**
 * speech.js: spoken samples in the page (docs/beatscript/ext-say.md, "In the browser"). A program that says
 * `sample NAME from say "words"` has its clips made before it plays, by Phonon 31M in a Worker (speech-worker.js), and handed
 * to the engine's worklet, which plays them on the grid (speech-voices.js).
 *
 * Local only: app.js loads this module on a page opened from this machine whose server was started with `-local-speech`
 * (App.localSpeechOn), and never on a public site.
 *
 * The rules:
 * - A program without `from say` costs nothing: no worker, no request, no wait (`mentions` is a regex on the text).
 * - The model (64.5 MB) loads only for a program that speaks, with its progress shown; it and every clip are kept by the
 *   browser (Cache API), so the second time is instant. On a device that asks to save data, or a small one, the page asks
 *   before that download (and plays without the voices if told not to).
 * - Nothing here blocks the audio thread or the main thread: the model runs in its Worker.
 * - If the model cannot load (offline, out of memory, a blocked file), the program plays without its spoken samples and
 *   the page says why, once.
 *
 * The audio is the model's output (Phonon 31M and Gradium's voices, Apache-2.0): the program text keeps its own licence, the
 * clips are not marked CC0 (docs/beatscript/ext-say.md, "Rights").
 */

const MENTIONS = /\bfrom\s+say\s+"/;

/** Whether a program's text may have spoken samples (cheap; the language says for sure). */
export function mentions(text) {
    return typeof text === 'string' && MENTIONS.test(text);
}

/** A device that should be asked before a 64.5 MB download: data saver on, a metered 2G/3G link, or little memory. */
export function shouldAsk(nav = globalThis.navigator) {
    const c = nav && nav.connection;
    if (c && (c.saveData || /(^|-)2g$|^3g$/.test(String(c.effectiveType || '')))) return true;
    if (nav && typeof nav.deviceMemory === 'number' && nav.deviceMemory < 4) return true;
    return false;
}

const mb = (n) => (n / 1e6).toFixed(1);

export class Speech {
    /**
     * `listClips(text)`: djweb's `beatscript_speech` (JSON). `ui`: {progress(text, fraction|null), ask(bytes) -> Promise<bool>,
     * done(), note(text)}. `workerUrl` for tests.
     */
    constructor({ listClips, ui, workerUrl } = {}) {
        this.listClips = listClips;
        this.ui = ui || {};
        this.workerUrl = workerUrl || new URL('./speech-worker.js', import.meta.url);
        this.worker = null;
        this.seq = 0;
        this.waiting = new Map();
        this.ready = new Map(); // `${key}@${rate}` -> Float32Array (kept here: the engine's copy is transferred)
        this.byName = new Map(); // name -> `${key}@${rate}` for the program last prepared
        this.declined = false; // told "not now" this page: not asked again until reload
        this.failed = null; // why the model would not load, said once
    }

    spawn() {
        if (this.worker) return this.worker;
        this.worker = new Worker(this.workerUrl, { type: 'module', name: 'beatscript-speech' });
        this.worker.onmessage = (e) => {
            const m = e.data || {};
            const w = this.waiting.get(m.id);
            if (!w) return;
            if (m.type === 'progress') { w.progress && w.progress(m); return; }
            this.waiting.delete(m.id);
            if (m.type === 'error') w.reject(new Error(m.message));
            else w.resolve(m);
        };
        this.worker.onerror = (e) => {
            const err = new Error((e && e.message) || 'the speech worker stopped');
            for (const w of this.waiting.values()) w.reject(err);
            this.waiting.clear();
            this.worker = null;
        };
        return this.worker;
    }

    ask(msg, progress) {
        const id = ++this.seq;
        return new Promise((resolve, reject) => {
            this.waiting.set(id, { resolve, reject, progress });
            this.spawn().postMessage({ ...msg, id });
        });
    }

    /**
     * Make the program's clips at `rate` and give them to `engine.speechClips`. Resolves {clips: n, skipped?: reason} and
     * never throws: a program always plays, with its spoken samples or without them.
     */
    async prepare(text, rate, engine, live = () => true) {
        if (!mentions(text) || !this.listClips) return { clips: 0 };
        let list;
        try { list = JSON.parse(this.listClips(text)); } catch { return { clips: 0 }; }
        const clips = (list && list.clips) || [];
        if (!clips.length) return { clips: 0 };
        if (this.failed) return { clips: 0, skipped: this.failed };
        try {
            const p = await this.ask({ type: 'probe', clips });
            if (!live()) return { clips: 0 };
            if (p.missing && !p.modelCached) {
                if (this.declined) return { clips: 0, skipped: 'declined' };
                if (shouldAsk() && this.ui.ask && !(await this.ui.ask(p.modelBytes))) {
                    this.declined = true;
                    return { clips: 0, skipped: 'declined' };
                }
                if (!live()) return { clips: 0 };
            }
            const label = (m) => {
                if (m.phase === 'model') return [`Loading the voice model: ${mb(m.done)} of ${mb(m.total)} MB (once; kept by the browser)`, m.total ? m.done / m.total : null];
                if (m.phase === 'clips') return [`Speaking the samples: ${m.done} of ${m.total}`, m.total ? m.done / m.total : null];
                return ['Preparing the spoken samples', null];
            };
            if (p.missing && this.ui.progress) this.ui.progress(...label({ phase: p.modelCached ? 'clips' : 'model', done: 0, total: p.modelCached ? p.missing : p.modelBytes }));
            // "Play without them" (ui calls skip()) lets the program start now; the worker finishes and keeps the clips for next time
            const skipped = new Promise((resolve) => { this.skipNow = () => resolve(null); });
            const made = await Promise.race([this.ask({ type: 'make', clips, rate }, (m) => this.ui.progress && this.ui.progress(...label(m))), skipped]);
            this.skipNow = null;
            if (!made) return { clips: 0, skipped: 'skipped' };
            this.byName.clear();
            for (const i of made.info) this.byName.set(i.name, `${i.key}@${rate}`);
            for (const [name, pcm] of Object.entries(made.clips)) this.ready.set(this.byName.get(name), pcm);
            this.lastInfo = made.info;
            this.send(engine);
            return { clips: clips.length, info: made.info };
        } catch (err) {
            this.failed = String((err && err.message) || err);
            if (this.ui.note) this.ui.note(`The spoken samples could not load (${this.failed}), so this program plays without them.`);
            return { clips: 0, skipped: this.failed };
        } finally {
            if (this.ui.done) this.ui.done();
        }
    }

    /** Start the program without its spoken samples (the progress banner's button). */
    skip() {
        if (this.skipNow) this.skipNow();
    }

    /** Hand the last program's clips to an engine (again: a new engine after a reload of the audio). */
    send(engine) {
        if (!engine || typeof engine.speechClips !== 'function' || !this.byName.size) return;
        const out = {};
        for (const [name, k] of this.byName) {
            const pcm = this.ready.get(k);
            if (pcm) out[name] = pcm.slice();
        }
        engine.speechClips(out);
    }

    dispose() {
        if (this.worker) this.worker.terminate();
        this.worker = null;
    }
}
