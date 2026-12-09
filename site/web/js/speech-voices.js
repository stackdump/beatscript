/**
 * speech-voices.js: spoken samples on the audio thread (docs/beatscript/ext-say.md). engine-worklet.js owns one SpeechVoices
 * and adds its output to the engine's after Dj.render, as it adds the Wheel's.
 *
 * The clips come ready made (js/speech.js makes them in a Worker, ahead of playback, at the context's rate): nothing here
 * fetches, decodes or allocates per sample. A `speech play` call (engine-calls.js) starts a play: one hit at the line's start,
 * or a hit on every hit of its step pattern, bar after bar (bar k of the line plays the pattern's bar k mod its cycle), each
 * hit restarting the clip (or its crop) and cutting the one before; `speech stop` (the line's end) cuts it. The same layout as
 * the offline render's (crates/beatscript-cli/src/speech.rs `timelines`), on a live clock.
 *
 * The clock: ticks (16 to the bar) counted here frame by frame from the leading deck's place when the first play arrives, and
 * re-read from the engine every few quanta (a jump of more than a tick, a loop or a new net, is followed). A line starts on a
 * bar line: a call that arrives within the first quarter of a bar (the runtime services every ~25 ms) belongs to that bar,
 * and its first hit, if already past, starts that far into the clip so it stays on the grid.
 *
 * Not here: `route=vocoder` (the browser plays spoken samples dry; engine-calls.js skips a routed one with a note).
 */

/** The declick on a hit that is cut (by the next hit, the line's end, or a crop's end) and on a cropped start: 2 ms. */
const DECLICK_S = 0.002;
/** The speech strip's trim in the offline render (6 dB). */
const TRIM = 2.0;
/** A call later than this into its bar (ticks) starts on the next bar line. */
const LATE_TICKS = 4;

export class SpeechVoices {
    constructor(sampleRate) {
        this.sr = sampleRate;
        this.clips = new Map(); // name -> Float32Array at sampleRate
        this.plays = [];
        this.tick = null; // the clock, in ticks; null until a play needs it
        this.bpm = 120;
        this.declick = Math.max(1, Math.round(DECLICK_S * sampleRate));
    }

    /** `{name: Float32Array}` (replaces those names, keeps the others). */
    setClips(clips) {
        for (const [name, pcm] of Object.entries(clips || {})) if (pcm instanceof Float32Array) this.clips.set(name, pcm);
    }

    clear() {
        this.plays = [];
        this.tick = null;
    }

    get busy() {
        return this.plays.length > 0;
    }

    /**
     * A `speech` call's params: {action: play|stop, sample, crop?, gain?, fade?, bars?}. `place` is the leading deck's
     * {pos (ticks), bpm} or null when no deck plays. Returns a note when the call cannot play (no such clip), else null.
     */
    call(p, place) {
        const sample = String(p.sample || '');
        if (p.action === 'stop') {
            for (const pl of this.plays) if (pl.sample === sample) pl.until = true;
            return null;
        }
        if (p.action !== 'play') return null;
        const pcm = this.clips.get(sample);
        if (!pcm) return `the spoken sample \`${sample}\` is not ready`;
        if (this.tick === null || !this.plays.length) {
            this.tick = place ? place.pos : 0;
            if (place && place.bpm > 0) this.bpm = place.bpm;
        } else if (place && place.bpm > 0) this.bpm = place.bpm;
        // a sample played again before it was stopped: the first stops where the second starts
        for (const pl of this.plays) if (pl.sample === sample) pl.until = true;
        const into = ((this.tick % 16) + 16) % 16;
        const lineTick = into < LATE_TICKS ? this.tick - into : this.tick - into + 16;
        const beatFrames = (60 / this.bpm) * this.sr;
        let c0 = 0, c1 = pcm.length;
        if (Array.isArray(p.crop) && p.crop.length === 2) {
            c0 = Math.min(pcm.length, Math.round(Number(p.crop[0]) * beatFrames));
            c1 = Math.min(pcm.length, Math.round(Number(p.crop[1]) * beatFrames));
        }
        if (c1 <= c0) return null;
        let fade = 0;
        if (p.fade === 'beat') fade = Math.round(beatFrames);
        else if (p.fade === 'bar') fade = Math.round(4 * beatFrames);
        else if (typeof p.fade === 'string' && p.fade.endsWith('ms')) fade = Math.round((parseFloat(p.fade) / 1000) * this.sr) || 0;
        const bars = Array.isArray(p.bars) ? p.bars.filter(Array.isArray).map((b) => b.map(Number).filter((x) => x >= 0 && x < 1).sort((a, b) => a - b)) : [];
        this.plays.push({
            sample, pcm, c0, c1, fade,
            gain: (Number.isFinite(Number(p.gain)) ? Number(p.gain) : 1) * TRIM,
            bars, lineTick, bar: 0, hit: 0, done: false, until: false,
            voices: [], // {pos (in the crop), rel (frames of release left, or -1)}
        });
        return null;
    }

    /** The next hit of a play at or after `from` ticks, or null when it has no more (a play with no pattern hits once). */
    nextHit(pl) {
        if (pl.done) return null;
        if (!pl.bars.length) return pl.hit === 0 ? pl.lineTick : null;
        for (let guard = 0; guard < 64; guard++) {
            const hits = pl.bars[pl.bar % pl.bars.length];
            if (pl.hit < hits.length) return pl.lineTick + 16 * pl.bar + 16 * hits[pl.hit];
            pl.bar++;
            pl.hit = 0;
        }
        return null;
    }

    /**
     * Add this quantum's speech to `l`/`r` (the engine's output, already rendered). `resync` is the leading deck's place
     * re-read from the engine ({pos, bpm} or null), given every few quanta.
     */
    renderAdd(l, r, resync) {
        if (!this.plays.length) return;
        const n = l.length;
        if (resync) {
            if (resync.bpm > 0) this.bpm = resync.bpm;
            if (Math.abs(resync.pos - this.tick) > 1) {
                // the deck jumped (a loop, a new net): keep the plays' own bars, move the clock
                const d = resync.pos - this.tick;
                for (const pl of this.plays) pl.lineTick += d;
                this.tick = resync.pos;
            }
        }
        if (!this.mix || this.mix.length < n) this.mix = new Float32Array(n);
        const mix = this.mix;
        mix.fill(0, 0, n);
        let any = false;
        const tpf = (this.bpm * 4) / 60 / this.sr; // ticks per frame
        const t0 = this.tick, t1 = t0 + n * tpf;
        for (const pl of this.plays) {
            if (pl.until) {
                for (const v of pl.voices) if (v.rel < 0) v.rel = this.declick;
                pl.done = true;
            }
            // the hits in this quantum (a first hit already past by under LATE_TICKS starts that far into the clip)
            const starts = [];
            for (;;) {
                const h = this.nextHit(pl);
                if (h === null) break;
                // the hit's frame, rounded: one that rounds to this quantum's end is the next quantum's first frame
                const f = Math.round((h - t0) / tpf);
                if (f >= n) break;
                pl.hit++;
                if (!pl.bars.length) pl.done = true;
                if (h < t0 - LATE_TICKS) continue;
                starts.push(f); // a late first hit (f < 0) starts -f frames into the clip
            }
            let si = 0;
            const len = pl.c1 - pl.c0;
            const fin = pl.c0 > 0 ? Math.max(pl.fade, this.declick) : pl.fade;
            for (let j = 0; j < n; j++) {
                while (si < starts.length && starts[si] <= j) {
                    for (const v of pl.voices) if (v.rel < 0) v.rel = this.declick;
                    pl.voices.push({ pos: Math.max(0, j - starts[si]), rel: -1 });
                    si++;
                }
                if (!pl.voices.length) continue;
                any = true;
                let s = 0;
                for (const v of pl.voices) {
                    if (v.pos >= len || v.rel === 0) { v.rel = 0; continue; }
                    let g = pl.gain;
                    if (fin > 0 && v.pos < fin) g *= v.pos / fin;
                    const left = len - v.pos;
                    const fout = pl.c1 < pl.pcm.length ? Math.max(pl.fade, this.declick) : pl.fade;
                    if (fout > 0 && left <= fout) g *= (left - 1) / fout;
                    if (v.rel > 0) { g *= v.rel / this.declick; v.rel--; }
                    s += pl.pcm[pl.c0 + v.pos] * g;
                    v.pos++;
                }
                mix[j] += s;
            }
            pl.voices = pl.voices.filter((v) => v.rel !== 0 && v.pos < len);
        }
        if (any) {
            for (let j = 0; j < n; j++) {
                l[j] = soft(l[j] + mix[j]);
                if (r !== l) r[j] = soft(r[j] + mix[j]);
            }
        }
        this.plays = this.plays.filter((pl) => !(pl.done && !pl.voices.length));
        this.tick = t1;
        if (!this.plays.length) this.tick = null;
    }
}

/** A soft knee above 0.9: the speech is added after the engine's master, so the sum is kept off the rails. */
function soft(x) {
    const a = Math.abs(x);
    if (a <= 0.9) return x;
    const y = 0.9 + 0.1 * Math.tanh((a - 0.9) / 0.1);
    return x < 0 ? -y : y;
}
