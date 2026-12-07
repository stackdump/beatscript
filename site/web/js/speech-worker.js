/**
 * speech-worker.js: the spoken samples' model, off the main thread and off the audio thread (docs/beatscript/ext-say.md,
 * "In the browser"). js/speech.js starts it only for a program that has a `sample NAME from say "..."`.
 *
 * Phonon 31M (gradium/phonon-31m-en, Apache-2.0) runs in phonon-tts 0.8.1's WebAssembly build: the single-threaded module
 * WITHOUT Relaxed SIMD, on the CPU. That build is the canonical renderer for the web: the same text, voice and seed give the
 * same PCM, bit for bit, in Chromium, Firefox and WebKit, on x86_64 and arm64 (measured 2026-12-07). Never the threaded,
 * Relaxed-SIMD or WebGPU builds: each of those is another take.
 *
 * Every file comes from this site (/speech/, put there by scripts/fetch-speech-web.sh at its pinned revision) and is checked
 * against its pinned SHA-256 before use. The files and the clips are kept in the Cache API, so a program is downloaded and
 * spoken once per browser.
 *
 *   page -> worker
 *     {type:'probe', id, clips}                    -> {type:'probe', id, missing, modelCached, modelBytes}
 *     {type:'make', id, rate, clips}                -> {type:'progress', id, phase:'model'|'voices'|'clips', done, total}...
 *                                                     then {type:'made', id, clips:{name: Float32Array at rate}, info:[...]}
 *                                                     or {type:'error', id, message}
 *   clips: [{name, text, voice, voice_id, voice_sha256, seed}] (djweb `beatscript_speech`)
 */

const BASE = new URL('../speech/', import.meta.url).href;
const RUNTIME = { dir: 'phonon-tts-0.8.1/', glue: 'phonon_tts.js', wasm: 'phonon_tts_simd_bg.wasm', wasmSha256: 'bf2e107fb53bae918ff52548f9df98583cc58186ce1562b547182c4f73f23c4a' };
const MODEL = {
    repo: 'gradium/phonon-31m-en',
    revision: '8f7a37c94a4c58b04c8287300c53f11d2e208eae',
    files: {
        'model.q8.gguf': 'a7d9aad2cd6dc66473f24a08bc6d2939030ef4d751ef82349361fbef3272dbae',
        'tokenizer.json': '691a00068fa7b989f2f3e5ae5daa2d1a5bb319f2d5360deafcfb19a8bb6e7936', // gitleaks:allow (a public file's SHA-256)
        'config.json': 'b5d0f88353638370d94035b7d73d7d6577c0554d78f8d7ecfd40490aae39ae85',
    },
    bytes: 64512352 + 277967 + 4634,
};
const VOICES_REVISION = '0ee17205f254b5abc43b266c8a0f215565c352f7';
const TEMPERATURE = 0.3;
const MODEL_RATE = 24000;
const CACHE = 'beatscript-speech-v1';

const modelDir = () => `${BASE}phonon-31m-en/${MODEL.revision}/`;
const voiceUrl = (id) => `${BASE}phonon-voices/${VOICES_REVISION}/voices/${id}.safetensors`;

/** What makes a clip, as text: its SHA-256 is the clip's key (the web's own: another runtime is another take). */
export function recipe(c) {
    return `beatscript-speech-web 1\nruntime=phonon-tts-0.8.1/wasm-simd128/1-thread/cpu\nmodel=${MODEL.repo}@${MODEL.revision}\nweights=sha256:${MODEL.files['model.q8.gguf']}\nquant=q8\nvoices=gradium/phonon-voices@${VOICES_REVISION}\nvoice=${c.voice}\nvoice_sha256=${c.voice_sha256}\nlang=en\ntemperature=${TEMPERATURE}\nseed=${c.seed}\nrate=${MODEL_RATE}\ntext=${c.text}\n`;
}

const hex = (buf) => [...new Uint8Array(buf)].map((b) => b.toString(16).padStart(2, '0')).join('');
const sha256 = async (bytes) => hex(await crypto.subtle.digest('SHA-256', bytes));
export const clipKey = async (c) => sha256(new TextEncoder().encode(recipe(c)));
const clipUrl = (key) => `${BASE}clip/${key}.f32`;

let cache = null;
async function openCache() {
    if (cache === null) {
        try { cache = await caches.open(CACHE); } catch { cache = false; } // no Cache API (a private window): fetch each time
    }
    return cache || null;
}

/** A pinned file: from the cache, else fetched (with progress) and checked; a file that is not its pin is never used or kept. */
async function pinned(url, want, onBytes) {
    const c = await openCache();
    if (c) {
        const hit = await c.match(url);
        if (hit) {
            const b = new Uint8Array(await hit.arrayBuffer());
            if ((await sha256(b)) === want) return b;
            await c.delete(url);
        }
    }
    const r = await fetch(url);
    if (!r.ok) throw new Error(`${url.slice(BASE.length)}: HTTP ${r.status}`);
    let b;
    if (onBytes && r.body) {
        const total = Number(r.headers.get('content-length')) || 0;
        const reader = r.body.getReader();
        const parts = [];
        let n = 0;
        for (;;) {
            const { done, value } = await reader.read();
            if (done) break;
            parts.push(value);
            n += value.length;
            onBytes(value.length, total);
        }
        b = new Uint8Array(n);
        let o = 0;
        for (const p of parts) { b.set(p, o); o += p.length; }
    } else b = new Uint8Array(await r.arrayBuffer());
    const got = await sha256(b);
    if (got !== want) throw new Error(`${url.slice(BASE.length)} is not the pinned file (sha256 ${got.slice(0, 12)}, want ${want.slice(0, 12)})`);
    if (c) { try { await c.put(url, new Response(b)); } catch { /* quota: it is used anyway, just not kept */ } }
    return b;
}

async function isCached(url) {
    const c = await openCache();
    return !!(c && (await c.match(url)));
}

let model = null; // {m, voices: Map voice_sha256 -> index}
let loading = null;

async function loadModel(post) {
    if (model) return model;
    if (loading) return loading;
    loading = (async () => {
        let done = 0;
        const total = MODEL.bytes;
        const onBytes = (n) => { done += n; post({ phase: 'model', done, total }); };
        const glue = await import(`${BASE}${RUNTIME.dir}${RUNTIME.glue}`);
        const wasm = await pinned(`${BASE}${RUNTIME.dir}${RUNTIME.wasm}`, RUNTIME.wasmSha256);
        await glue.default({ module_or_path: wasm });
        const dir = modelDir();
        const [weights, tok, cfg] = await Promise.all(Object.entries(MODEL.files).map(([f, want]) => pinned(dir + f, want, onBytes)));
        post({ phase: 'model', done: total, total });
        const m = await glue.Model.load(weights, tok, cfg, 'q8', 'en', undefined, undefined, 'cpu');
        model = { m, voices: new Map() };
        return model;
    })();
    try { return await loading; } finally { loading = null; }
}

async function voiceIndex(c) {
    const have = model.voices.get(c.voice_sha256);
    if (have !== undefined) return have;
    const idx = model.m.add_voice(await pinned(voiceUrl(c.voice_id), c.voice_sha256));
    model.voices.set(c.voice_sha256, idx);
    return idx;
}

async function speak(c) {
    const m = model.m;
    m.start_generation(await voiceIndex(c), c.text, TEMPERATURE, BigInt(c.seed));
    const parts = [];
    let n = 0;
    while (m.next_chunk() !== undefined) {
        for (;;) {
            const f = await m.generation_step();
            if (f === undefined) break;
            parts.push(f);
            n += f.length;
        }
    }
    const pcm = new Float32Array(n);
    let o = 0;
    for (const p of parts) { pcm.set(p, o); o += p.length; }
    return pcm;
}

/**
 * `pcm` from `from` Hz to `to` Hz: windowed-sinc (Blackman, 32 zero crossings a side), as beatscript-speech `resample` does.
 * The clip (24 kHz) is the canonical part; this copy is only for the context's rate.
 */
export function resample(pcm, from, to) {
    if (from === to || !pcm.length) return pcm.slice();
    const ZC = 32;
    const ratio = to / from;
    const cutoff = Math.min(ratio, 1);
    const half = ZC / cutoff;
    const nOut = Math.round(pcm.length * ratio);
    const out = new Float32Array(nOut);
    for (let i = 0; i < nOut; i++) {
        const t = i / ratio;
        const lo = Math.max(0, Math.ceil(t - half));
        const hi = Math.min(pcm.length - 1, Math.floor(t + half));
        let acc = 0, wsum = 0;
        for (let j = lo; j <= hi; j++) {
            const d = j - t;
            let s = 1;
            if (Math.abs(d) >= 1e-12) { const a = Math.PI * d * cutoff; s = Math.sin(a) / a; }
            const w = 0.42 + 0.5 * Math.cos((Math.PI * d) / half) + 0.08 * Math.cos((2 * Math.PI * d) / half);
            const k = s * w;
            acc += pcm[j] * k;
            wsum += k;
        }
        out[i] = Math.abs(wsum) > 1e-12 ? acc / wsum : 0;
    }
    return out;
}

async function cachedClip(key) {
    const c = await openCache();
    if (!c) return null;
    const hit = await c.match(clipUrl(key));
    if (!hit) return null;
    const want = hit.headers.get('x-pcm-sha256');
    const b = await hit.arrayBuffer();
    if (!want || (await sha256(b)) !== want) { await c.delete(clipUrl(key)); return null; }
    return new Float32Array(b);
}

async function probe(clips) {
    let missing = 0;
    for (const c of clips) if (!(await cachedClip(await clipKey(c)))) missing++;
    const modelCached = missing === 0 || (await isCached(modelDir() + 'model.q8.gguf'));
    return { missing, modelCached, modelBytes: MODEL.bytes };
}

async function make(clips, rate, post) {
    const out = {};
    const info = [];
    const todo = [];
    for (const c of clips) {
        const key = await clipKey(c);
        const pcm = await cachedClip(key);
        if (pcm) out[c.name] = { pcm, key, cached: true };
        else todo.push({ c, key });
    }
    if (todo.length) {
        await loadModel(post);
        let done = 0;
        post({ phase: 'clips', done, total: todo.length });
        for (const { c, key } of todo) {
            const pcm = await speak(c);
            const sum = await sha256(pcm);
            const cc = await openCache();
            if (cc) { try { await cc.put(clipUrl(key), new Response(pcm.slice().buffer, { headers: { 'x-pcm-sha256': sum } })); } catch { /* quota */ } }
            out[c.name] = { pcm, key, cached: false };
            post({ phase: 'clips', done: ++done, total: todo.length });
        }
    }
    const res = {};
    const transfer = [];
    for (const c of clips) {
        const o = out[c.name];
        const sum = await sha256(o.pcm);
        info.push({ name: c.name, key: o.key, pcm_sha256: sum, seconds: o.pcm.length / MODEL_RATE, cached: o.cached });
        const r = resample(o.pcm, MODEL_RATE, rate);
        res[c.name] = r;
        transfer.push(r.buffer);
    }
    return { clips: res, info, transfer };
}

// in a Worker only (the tests import this module for recipe and resample)
if (typeof self !== 'undefined') self.onmessage = async (e) => {
    const msg = e.data || {};
    const id = msg.id;
    try {
        if (msg.type === 'probe') self.postMessage({ type: 'probe', id, ...(await probe(msg.clips || [])) });
        else if (msg.type === 'make') {
            const r = await make(msg.clips || [], Number(msg.rate) || 48000, (p) => self.postMessage({ type: 'progress', id, ...p }));
            self.postMessage({ type: 'made', id, clips: r.clips, info: r.info }, r.transfer);
        }
    } catch (err) {
        self.postMessage({ type: 'error', id, message: String((err && err.message) || err) });
    }
};
