// Which sound source plays a program: the in-browser engine, the server's stream, or a render made in this browser and
// played as one audio file. Pure (app.js pickSource).

/** The sources a person can pick, and 'auto'. */
export const SOURCES = ['engine', 'stream', 'render'];

/** The remembered choice (localStorage) as a source or 'auto': anything else is auto. */
export function storedSource(v) {
    return SOURCES.includes(v) ? v : 'auto';
}

/**
 * 'engine' | 'stream' | 'render' | null.
 *   engine   the engine is loaded           stream  the server has the program, or may be given it (canStream)
 *   render   the page can render it here (the module is loaded, the program needs no asset files)
 *   pref     the person's choice: 'engine' | 'stream' | 'render' | anything else (auto)
 *   trigger  'eval' (an edit, Cmd+Enter) or 'load' (open, generate, the landing's Play)
 *   loops    the program loops (its check's `loops`)
 *
 * Auto plays a loaded program on the stream (it starts sooner than a compile) and an edit on the engine (it lands on the
 * next bar). A program that LOOPS goes to the engine when the engine is there: the stream is a finite render of one pass,
 * so on the stream it would end, not start again (test/parity/loop.mjs).
 */
export function chooseSource({ engine, stream, render = false, pref, trigger, loops }) {
    if (pref === 'render') return render ? 'render' : null;
    if (pref === 'engine') return engine ? 'engine' : null;
    if (pref === 'stream') return stream ? 'stream' : null;
    if (trigger === 'load' && !(loops && engine)) return stream ? 'stream' : engine ? 'engine' : null;
    if (engine) return 'engine';
    return stream ? 'stream' : null;
}

/** What the sound settings say about a choice, under the source buttons (app.js updateTransport). */
export function sourceNote(pref) {
    if (pref === 'engine') return 'Engine: everything plays live in this page; edits land on the next bar.';
    if (pref === 'stream') return 'Stream: the server renders the track and streams it.';
    if (pref === 'render') return 'Render: this browser renders the whole track first, then plays it as one audio file.';
    return 'Auto: a track starts on the stream, which starts sooner; an edit plays on the engine, where it lands on the next bar.';
}

/**
 * What the transport's status says, from what plays (app.js updateTransport passes the page's state):
 *   word    one word for anyone: playing, loading, stopped (and paused, ended, error, offline, no sound)
 *   long    the word, with a render's progress where the bar has room (`loading 42%`)
 *   detail  what the sound is doing, in the words a person who chose a source wants (`stream · 8.3 s ahead`): the status's
 *           title and the sound settings' line
 *   kind    the icon: live (sounding), idle, error, offline;  busy  the sound is on its way (a spinner)
 * `s`: {record, progName, pending: {state, progress, error} | null (a render on its way), render: {state, rendered} | null (a
 * render that plays), stream: {state, error, ahead} | null (a stream that plays), engine: bool (the engine plays), sounding,
 * starting (Play is pressed and still wanted, its sound not here yet), startingStream (what is on its way is a stream),
 * engineState, engineError, wasmOk, serverOk}.
 */
export function transportStatus(s) {
    const out = (word, detail, kind = 'idle', busy = false, long = word) => ({ word, long, detail, kind, busy });
    if (s.record) return out(s.progName || '', '', 'idle', false);
    const p = s.pending;
    if (p && p.state === 'rendering') {
        const pr = p.progress || {};
        const pct = Math.floor(100 * (pr.fraction || 0));
        return out('loading', `render · rendering ${pct}% · bar ${pr.bars || 0}/${pr.totalBars || 0}`, 'idle', true, `loading ${pct}%`);
    }
    if (p && p.state === 'error') return out('error', `render error: ${p.error && p.error.message}`, 'error');
    const r = s.render;
    if (r) {
        if (r.state === 'paused') return out('paused', 'render · paused');
        if (r.state === 'ended') return out('ended', 'render · ended');
        const d = r.rendered || {};
        return out('playing', `render · rendered audio${d.cached ? ' (cached)' : d.ms ? ` in ${(d.ms / 1000).toFixed(1)} s` : ''}`, 'live');
    }
    const st = s.stream;
    if (st) {
        if (st.state === 'connecting') return out('loading', 'stream · rendering…', 'idle', true);
        if (st.state === 'buffering') return out('loading', 'stream · buffering…', 'idle', true);
        if (st.state === 'error') return out('error', `stream error: ${st.error && st.error.message}`, 'error');
        return out('playing', `stream · ${Number(st.ahead || 0).toFixed(1)} s ahead`, 'live');
    }
    if (s.engine) return s.sounding ? out('playing', 'engine · live: edits land on the next bar', 'live') : out('loading', 'engine · preparing the song…', 'idle', true);
    // Play is pressed and nothing sounds yet: loading from the press, not from the first byte of the stream
    if (s.starting) return out('loading', s.startingStream ? 'stream · rendering…' : s.engineState === 'loading' ? 'starting · the engine is loading' : 'starting…', 'idle', true);
    if (s.wasmOk === undefined) return out('loading', 'loading the language module…', 'idle', true);
    if (s.wasmOk === false) return out('no sound', 'the language module did not load: checking, formatting and sound are off', 'offline');
    if (s.serverOk === false && s.engineState !== 'ready') return out('offline', 'stopped · the server is not reachable', 'offline');
    if (s.engineState === 'loading') return out('stopped', 'stopped · the engine is loading');
    if (s.engineState === 'failed') return out('stopped', `stopped · the engine did not load${s.engineError ? ` (${s.engineError})` : ''}, so tracks stream from the server`);
    return out('stopped', s.serverOk === false ? 'stopped · the server is not reachable: the engine plays' : 'stopped');
}

/** What to say when a streamed render runs out: a looping program's stream is one pass of it. */
export function renderEndedMessage(loops) {
    return loops ? 'The render ended: the stream is one pass of a looping program. Play it on the engine to keep it looping.' : 'The render ended.';
}

/**
 * Whether the engine is stuttering enough to say "Audio stuttering? Try render.": `now` is what the browser and the
 * engine report so far, `was` the same a moment ago (both {underruns, inline, slow}: the context's underrun events
 * where the browser counts them, nets the worklet compiled on its own thread, the worklet's slow blocks). Two new
 * underruns, or any net compiled on the audio thread, is a stutter.
 */
export function stuttering(now, was) {
    const d = (k) => Math.max(0, (Number(now && now[k]) || 0) - (Number(was && was[k]) || 0));
    return d('underruns') >= 2 || d('inline') >= 1 || d('slow') >= 3;
}

export const STUTTER_HINT = 'Audio stuttering? Try render.';

/**
 * The tempo the transport shows (app.js updateTransport): while a program plays, the runtime's now (its grid's bpm, which a
 * tempo that moves moves); stopped, the loaded program's one tempo as the engine has it (its clock's tempo(): the Timeline's
 * `tempo`), and none when that tempo moves or the clock is not here yet (playing with no grid yet: none). Never what played before: a stopped page shows the
 * program it has, not the last grid it ran. `grid` is the runtime's last grid, `clock` the loaded program's (null: none yet).
 */
export function transportTempo({ playing = false, grid = null, clock = null } = {}) {
    if (playing) {
        const b = grid && Number(grid.bpm);
        return b > 0 ? b : null; // no grid yet (a stream whose clock is on its way): no tempo, not a guess
    }
    const t = clock && typeof clock.tempo === 'function' ? clock.tempo() : null;
    return typeof t === 'number' && t > 0 ? t : null;
}
