// render-model.js: the render mode's arithmetic, pure so Node tests it without the engine (site/test/unit.mjs).
//
// - clockOf(raw): the ENGINE's clock of a program (djweb BeatscriptClock, djlive::view::Clock, from BeatscriptTimeline.clock())
//   as the page calls it: its bars and seconds both ways through the program's tempo map (a section's own tempo, a curve, 120
//   before the first tempo), the song's count and the runtime's (a song that loops goes round), the grid's beat and tempo at a
//   second, and the status words. Every place a page turns bars into seconds or back reads it (the render's length, its
//   progress and the clock it gives the runtime, the stream's, the position line, the time line, a tap on the Timeline, the
//   queue's minutes), so none of them works a tempo out, and the four beats of a bar are the engine's.
// - renderPlan(report, limits, clock): how long one pass of a program is, as beatscript render plans it
//   (crates/beatscript-cli/src/render.rs `plan`): an arranged song is its sections once (an `end` cuts it shorter), else
//   `end at bar N`, else 16 bars; then capped at the limits the site renders to (beatscript-serve -render-max-bars /
//   -render-max-seconds as deployed: 256, 600), the seconds on the program's clock, as the CLI's.
// - framesAt(seconds, sampleRate): the frames of `seconds`, rounded as beatscript's frame_of (framesOf(bars, bpm, sampleRate),
//   at one tempo, is kept for the player package's callers; nothing on the page uses it).
// - s16(x) and wav(left, right, sampleRate): 16-bit PCM, rounded as beatscript's s16 writer (half away from zero), in a WAV.
// - statusAt(seconds, plan): what the position line says at a place in the render, in the runtime's status words
//   (embed-model.js reads them), so the card says "verse 2/3 bar 3/8" in either mode: the engine's, off the plan's clock.

export const RENDER_LIMITS = Object.freeze({ maxBars: 256, maxSeconds: 600 });

/**
 * The engine's clock of a program (a djweb BeatscriptClock, `raw`) as the page calls it. Bars are from 0, seconds from the first
 * bar; a time within 0.1 ms before a beat is on it.
 *   secondsAt(bar), barAt(seconds), barsIn(seconds), statusAt(seconds, bars)   the song's count: one pass
 *   runSeconds(bar), runBar(seconds), runBeat(seconds), bpmAt(seconds), barsFor(seconds)   the runtime's: a song that loops
 *                                                                                       goes round its tempo map each pass
 * statusAt answers the runtime's status words ({song_bar, section, section_bar, section_bars}, else {song_bar, song_bars}), the
 * song's bar held to `bars` (0: the song's). tempo() is the one tempo the song plays at (the view's `tempo`), null when it moves
 * or the program says none; data() is the clock's own data (`beatscript.clock/1`), which BeatscriptClock.from_data rebuilds it
 * from (a Worker's clock: clock-client.js). null for no clock.
 */
export function clockOf(raw) {
  if (!raw) return null;
  return {
    raw,
    secondsAt: (bar) => raw.seconds_at(bar),
    barAt: (seconds) => raw.bar_at(seconds),
    barsIn: (seconds) => raw.bars_in(seconds),
    runSeconds: (bar) => raw.run_seconds(bar),
    runBar: (seconds) => raw.run_bar(seconds),
    runBeat: (seconds) => raw.run_beat(seconds),
    bpmAt: (seconds) => raw.bpm_at(seconds),
    barsFor: (seconds) => raw.bars_for(seconds),
    statusAt: (seconds, bars = 0) => JSON.parse(raw.status_at(seconds, Math.max(0, Math.floor(Number(bars) || 0)))),
    tempo: () => {
      const t = typeof raw.tempo === 'function' ? raw.tempo() : null;
      return typeof t === 'number' && Number.isFinite(t) ? t : null;
    },
    data: () => (typeof raw.data === 'function' ? raw.data() : null),
    free() { if (raw.free) raw.free(); },
  };
}

/**
 * One pass of the program: {bars, programBars, bpm, seconds, loops, cut, notes, clock}. `report` is the check report
 * (beatscript.check: tempo, arranged, song_bars, end_bar, loops). A cut says which limit made it shorter. `clock` is the
 * engine's clock of the program (clockOf: BeatscriptTimeline.clock()): the plan's seconds and its cut at `maxSeconds` are its,
 * and the plan carries it for what reads the render's position. `bpm` is the program's first tempo (what a header shows).
 */
export function renderPlan(report, limits = RENDER_LIMITS, clock = null) {
  if (!clock || typeof clock.secondsAt !== 'function') throw new TypeError("renderPlan: the program's clock is needed (BeatscriptTimeline.clock())");
  const r = report || {};
  const bpm = Number(r.tempo) > 0 ? Number(r.tempo) : 120;
  const end = Number.isInteger(r.end_bar) && r.end_bar > 0 ? r.end_bar : null;
  let programBars;
  if (r.arranged) {
    const song = Number.isInteger(r.song_bars) && r.song_bars > 0 ? r.song_bars : 16;
    programBars = end ? Math.min(end, song) : song;
  } else {
    programBars = end || 16;
  }
  programBars = Math.max(1, programBars);
  const maxBars = Math.max(1, Math.floor(Number(limits.maxBars) || RENDER_LIMITS.maxBars));
  const maxSeconds = Number(limits.maxSeconds) > 0 ? Number(limits.maxSeconds) : RENDER_LIMITS.maxSeconds;
  let bars = programBars;
  let cut = null;
  if (bars > maxBars) { bars = maxBars; cut = 'bars'; }
  // the whole bars that fit in maxSeconds, on the program's clock
  const fitBars = Math.max(1, clock.barsIn(maxSeconds));
  if (bars > fitBars) { bars = fitBars; cut = 'seconds'; }
  const notes = [];
  if (r.loops && r.arranged) notes.push('the song loops: the render is one pass through its sections');
  if (!r.arranged && !end) notes.push('the program has no end: 16 bars');
  if (cut === 'bars') notes.push(`cut at ${maxBars} bars of the program's ${programBars}`);
  if (cut === 'seconds') notes.push(`cut at ${maxSeconds} s: ${bars} of the program's ${programBars} bars`);
  return { bars, programBars, bpm, seconds: clock.secondsAt(bars), loops: !!(r.loops && r.arranged), cut, notes, clock };
}

/** Frames of `seconds` at `sampleRate`, as beatscript's frame_of: (seconds · sr) rounded, at least 1. */
export function framesAt(seconds, sampleRate) {
  return Math.max(1, Math.round(seconds * sampleRate));
}

/**
 * Frames of `bars` bars at one tempo `bpm`, four beats a bar: the package's `./render-model` export keeps it for its callers (a
 * program whose tempo never moves). The page never uses it: a render's frames are framesAt its plan's seconds, on the clock.
 */
export function framesOf(bars, bpm, sampleRate) {
  return framesAt((bars * 240) / bpm, sampleRate);
}

/** One sample as 16 bits: clamped, then rounded half away from zero, as beatscript's s16 writer (and parity.html). */
export function s16(x) {
  const c = x < -1 ? -1 : x > 1 ? 1 : x !== x ? 0 : x;
  return c < 0 ? -Math.round(-c * 32768) : Math.round(c * 32767);
}

/** Interleaved 16-bit PCM of two channels. */
export function pcm16(left, right) {
  const n = left.length;
  const out = new Int16Array(n * 2);
  for (let i = 0; i < n; i++) {
    out[2 * i] = s16(left[i]);
    out[2 * i + 1] = s16(right[i]);
  }
  return out;
}

/** A stereo 16-bit WAV file (a Uint8Array) of `left` / `right` at `sampleRate`. */
export function wav(left, right, sampleRate) {
  const pcm = pcm16(left, right);
  const data = pcm.byteLength;
  const bytes = new Uint8Array(44 + data);
  const v = new DataView(bytes.buffer);
  const tag = (at, s) => { for (let i = 0; i < 4; i++) bytes[at + i] = s.charCodeAt(i); };
  tag(0, 'RIFF');
  v.setUint32(4, 36 + data, true);
  tag(8, 'WAVE');
  tag(12, 'fmt ');
  v.setUint32(16, 16, true); // PCM fmt chunk
  v.setUint16(20, 1, true); // PCM
  v.setUint16(22, 2, true); // channels
  v.setUint32(24, sampleRate, true);
  v.setUint32(28, sampleRate * 4, true); // bytes a second
  v.setUint16(32, 4, true); // bytes a frame
  v.setUint16(34, 16, true); // bits
  tag(36, 'data');
  v.setUint32(40, data, true);
  // little-endian samples (every engine this runs on is little-endian, as is WAV)
  bytes.set(new Uint8Array(pcm.buffer), 44);
  return bytes;
}

/**
 * The runtime's status words at `seconds` into the render (embed-model.js positionModel reads them): song_bar, and within the
 * section that plays then, section, section_bar and section_bars; else song_bars. The engine's (the plan's clock: its tempo map
 * and its sections), the song's bar held to the plan's bars.
 */
export function statusAt(seconds, plan) {
  return plan.clock.statusAt(Math.max(0, Number(seconds) || 0), plan.bars);
}

/** `m:ss` of a number of seconds. */
export function clock(seconds) {
  const t = Math.max(0, Math.floor(seconds + 1e-9));
  return `${Math.floor(t / 60)}:${String(t % 60).padStart(2, '0')}`;
}
