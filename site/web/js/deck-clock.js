/**
 * deck-clock.js: what happens on a bar line of the page's engine, to the sample (engine-worklet.js's half that knows the time).
 *
 * The page talks to the audio thread by messages, so what a program does on a bar line is asked for in the bar before and done here,
 * where the line falls: a render quantum with one in it is rendered in pieces, and the change is made between them.
 *
 *   start / stop    a deck that comes in or goes out while another plays: its first step is on the other deck's line
 *   tempo           a deck's next net may have another tempo. The engine takes it when the net is handed over (a bar early) and again
 *                   when the net goes in (a 16th early: a net waiting for the line goes in as the old one's last step begins, which
 *                   still plays). The deck keeps the tempo it had until the line, and takes the new one there
 *   recordings      a deck that plays a file from this device (audio-deck.js): its starts and stops cut the quantum here too, and its
 *                   place is the program's clock, so a net can come in on its line as on another net's
 *
 * Pure (no audio scope, no wasm): `dj` is given to each call, anything with the engine's state / set_playing / set_tempo / render, so
 * unit.mjs drives it with a fake.
 */

export const TICKS_PER_BAR = 16;
const DECKS = ['A', 'B'];
const PROGRAM = 'program'; // a leader that is no deck: the clock of a program with a recording, which runs on where nothing plays

/** Frames to render before the step a deck's clock is `ticks` away from is the next frame to come: it falls on the frame that fills the count. */
function framesTo(ticks, bpm, sampleRate) {
    return Math.max(0, Math.ceil(ticks * ((sampleRate * 60) / bpm / 4) - 1e-6) - 1);
}

export class DeckClock {
    /** `recordings`: the decks' recordings (audio-deck.js AudioDecks), or null where there are none. */
    constructor(sampleRate, recordings = null) {
        this.sr = sampleRate;
        this.recordings = recordings;
        // last: the deck's place as last read (null: it has not played since it was started); bpm: its tempo then; nets: how many
        // nets have gone by on it
        this.decks = { A: { last: null, bpm: 0, nets: 0 }, B: { last: null, bpm: 0, nets: 0 } };
        this.waiting = []; // {deck, on, leader}: a start or a stop on the leader's next bar line (PROGRAM: the recordings' clock's)
        this.holds = { A: null, B: null }; // {from, to, bars}: the tempo kept until the deck's next bar line (the `bars`th), and the one from there
        this.quiet = 0; // frames that can go by before anything here has to look at the decks again
    }

    /**
     * A deck's place in its net, {pos (ticks, 16 to the bar), bpm}, or null when it does not play. As `Engine::beat_state` reads it,
     * the transport's tick counts the step being played from 1, so the place is (tick - 1) + how far into it. In the last step before
     * another net's first the count is the new net's already, 0: that is the end of the old one, not the top of the new one. (Read
     * as the top, every section's bar line came a 16th early: a deck that waited for it came in 0.125 s ahead at 120 BPM.)
     */
    place(dj, deck) {
        const d = this.decks[deck];
        const r = this.recordings ? this.recordings.place(deck) : undefined;
        if (r !== undefined) { d.last = null; d.bpm = 0; return r; }
        let s;
        try { s = JSON.parse(dj.state(deck)); } catch { return null; }
        if (!s.playing) { d.last = null; d.bpm = 0; return null; }
        const raw = (Number(s.position) || 0) - 1;
        const bpm = Number(s.tempo) || 0;
        if (raw >= 0) {
            if (d.last !== null && raw < d.last) d.nets++;
            d.last = raw;
            d.bpm = bpm;
            return { pos: raw, bpm };
        }
        // (nothing played yet: started, and its first step is the next frame)
        if (d.last === null) return { pos: 0, bpm };
        return { pos: (Math.floor(d.last / TICKS_PER_BAR) + 1) * TICKS_PER_BAR + raw, bpm };
    }

    /** The deck's transport, now. */
    set(dj, deck, on) {
        this.waiting = this.waiting.filter((w) => w.deck !== deck);
        this.quiet = 0;
        dj.set_playing(deck, on);
        if (!on) this.holds[deck] = null;
    }

    /** The deck's transport on the next bar line of `leader`; at once when that deck does not play and no other clock runs. */
    setOnLine(dj, deck, on, leader) {
        if (!this.place(dj, leader)) {
            if (!on || !this.recordings || !this.recordings.program()) { this.set(dj, deck, on); return; }
            leader = PROGRAM;
        }
        this.waiting = this.waiting.filter((w) => w.deck !== deck);
        this.waiting.push({ deck, on, leader });
        this.quiet = 0;
    }

    /** A recording took the deck: what was to happen to the net that had it does not. */
    taken(deck) {
        this.waiting = this.waiting.filter((w) => w.deck !== deck);
        this.holds[deck] = null;
        this.quiet = 0;
    }

    /** A net is on its way to `deck`: a stop that waited for the line is taken back (the deck has something to play from there). */
    loading(deck) {
        this.waiting = this.waiting.filter((w) => w.deck !== deck || w.on);
    }

    /** A net was handed to `deck`. `tempo`: the program's on the line it lands on (null: the net's own). Before the next render. */
    landed(dj, deck, tempo = null) {
        let s;
        try { s = JSON.parse(dj.state(deck)); } catch { return; }
        const own = Number(s.baseTempo) || 0;
        const to = tempo > 0 ? tempo : own;
        // the tempo it plays at: as last read, for the engine may say the new one already
        const from = this.holds[deck] ? this.holds[deck].from : this.decks[deck].bpm || Number(s.tempo) || 0;
        this.holds[deck] = null;
        this.quiet = 0;
        if (!s.playing) {
            if (to > 0 && to !== own) dj.set_tempo(deck, to);
            return;
        }
        if (!(from > 0) || !(to > 0) || (from === to && to === own)) return;
        dj.set_tempo(deck, from);
        // (handed over in the bar's last step, it waits for the line after this one)
        const p = this.place(dj, deck);
        const bars = p && TICKS_PER_BAR - (p.pos % TICKS_PER_BAR) <= 1 ? 2 : 1;
        this.holds[deck] = { from, to, bars };
    }

    /**
     * The program's tempo for a deck, from the page's pass (`deck tempo`). `nets`: the deck's count in the report the page went by;
     * another one is of a net that has gone by since, and its tempo with it.
     */
    tempo(dj, deck, bpm, nets) {
        if (!(bpm > 0) || (nets !== undefined && nets !== null && nets !== this.decks[deck].nets)) return;
        if (this.holds[deck]) this.holds[deck].from = bpm;
        this.decks[deck].bpm = bpm;
        this.quiet = 0;
        dj.set_tempo(deck, bpm);
    }

    get busy() { return this.waiting.length > 0 || this.holds.A !== null || this.holds.B !== null; }

    /** Do what is due at the next frame; the frames that can be rendered before the next thing is. */
    due(dj) {
        let next = this.sr;
        // each deck's ticks and frames to its bar line, at the tempo it keeps until then
        const left = {};
        const line = {};
        const bpm = {};
        for (const d of DECKS) {
            const p = this.place(dj, d);
            left[d] = p ? TICKS_PER_BAR - (p.pos % TICKS_PER_BAR) : 0;
            bpm[d] = p ? p.bpm : 0;
            line[d] = p ? framesTo(left[d], this.holds[d] ? this.holds[d].from : p.bpm, this.sr) : 0;
        }
        for (const d of DECKS) {
            const h = this.holds[d];
            if (!h) continue;
            if (line[d] === 0) {
                if (h.bars > 1) { h.bars--; next = 1; continue; }
                this.holds[d] = null;
                this.decks[d].bpm = h.to;
                dj.set_tempo(d, h.to);
                continue;
            }
            next = Math.min(next, line[d]);
            // the net goes in on the first frame of the bar's last step, with its own tempo: the old one is put back on the next frame
            if (left[d] > 1) next = Math.min(next, framesTo(left[d] - 1, h.from, this.sr) + 1);
            else if (bpm[d] !== h.from) dj.set_tempo(d, h.from);
        }
        if (this.waiting.some((w) => w.leader === PROGRAM)) {
            const p = this.recordings.program();
            line[PROGRAM] = p ? framesTo(TICKS_PER_BAR - (p.pos % TICKS_PER_BAR), p.bpm, this.sr) : 0;
        }
        const now = this.waiting.filter((w) => line[w.leader] === 0);
        for (const w of this.waiting) if (line[w.leader] > 0) next = Math.min(next, line[w.leader]);
        for (const w of now) this.set(dj, w.deck, w.on);
        return Math.max(1, next);
    }

    /** One quantum into `left` / `right`: `dj.render`, cut where something is due. */
    render(dj, left, right) {
        const n = left.length;
        const rec = this.recordings && this.recordings.use ? this.recordings : null;
        let i = 0;
        while (i < n) {
            let k = n - i;
            const look = this.busy && this.quiet < k;
            if (look) {
                const next = this.due(dj);
                k = Math.min(k, next);
                // (nothing for a while: the decks are not read again on every quantum of the bar)
                this.quiet = Math.max(0, next - 4 * n);
            }
            // (after the decks: a tempo that changed on this line is the one the recordings' clock goes on at)
            if (rec) k = Math.min(k, rec.due(dj, k, look));
            if (!look) this.quiet = Math.max(0, this.quiet - k);
            if (k === n) dj.render(left, right);
            else dj.render(left.subarray(i, i + k), right.subarray(i, i + k));
            if (rec) rec.advance(k);
            i += k;
        }
    }
}
