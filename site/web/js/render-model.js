// render-model.js: the render mode's arithmetic, pure so Node tests it without the engine (site/test/unit.mjs).
//
// - programClock(secondsAt, bars, tempo): a program's clock, the second every beat of its first `bars` bars starts at, from
//   the ENGINE's tempo map (`secondsAt` is BeatscriptTimeline.bar_seconds: a section's own tempo, a curve, 120 before the
//   first tempo). clockSeconds / clockBar / clockBeat / clockBpm read it, both ways. Every place a page turns bars into
//   seconds or back reads a clock (the render's length and frames, the clock the render gives the runtime, the position
//   line, a tap on the Timeline), so they are one clock, the tempo map's, and none of them works a tempo out itself.
// - renderPlan(report, limits, secondsAt, tempo): how long one pass of a program is, as beatscript render plans it
//   (crates/beatscript-cli/src/render.rs `plan`): an arranged song is its sections once (an `end` cuts it shorter), else
//   `end at bar N`, else 16 bars; then capped at the limits the site renders to (beatscript-serve -render-max-bars /
//   -render-max-seconds as deployed: 256, 600), the seconds through the tempo map, as the CLI's.
// - framesAt(seconds, sampleRate): the frames of `seconds`, rounded as beatscript's frame_of (framesOf(bars, bpm, sampleRate),
//   at one tempo, is kept for the player package's callers; nothing on the page uses it).
// - s16(x) and wav(left, right, sampleRate): 16-bit PCM, rounded as beatscript's s16 writer (half away from zero), in a WAV.
// - statusAt(seconds, plan, sections): what the position line says at a place in the render, in the runtime's
//   status words (embed-model.js reads them), so the card says "verse 2/3 bar 3/8" in either mode.

export const RENDER_LIMITS = Object.freeze({ maxBars: 256, maxSeconds: 600 });

/** Within this many seconds before a beat is on the beat: what a media element's clock rounds off a seek. */
const ON_BEAT_S = 1e-4;

/**
 * Seconds from bar 0 to `bar` at one tempo, for a caller whose module has no tempo map (a page whose JS was deployed before
 * its wasm, which carries BeatscriptTimeline): the old arithmetic, kept only there. The engine's is `secondsAt`.
 */
export function constantSeconds(tempo) {
  const bpm = Number(tempo) > 0 ? Number(tempo) : 120;
  return (bar) => (bar * 240) / bpm;
}

/**
 * A program's clock over its first `bars` bars: `beats[i]` is the second beat i starts at (four to a bar, `bars * 4 + 1` of
 * them, the last the end of bar `bars`), each the engine's `secondsAt(i / 4)`; `tempo` is the one tempo the engine says the
 * song plays at (the timeline view's `tempo`), else null. With `tempo` the clock is that tempo exactly; without, a position
 * between two beats is read on the beat's own length (a ramp's tempo moves less than a tenth of a percent within a beat).
 */
export function programClock(secondsAt, bars, tempo = null) {
  const n = Math.max(1, Math.floor(Number(bars) || 0));
  const beats = new Array(n * 4 + 1);
  let last = 0;
  for (let i = 0; i <= n * 4; i++) {
    const s = i === 0 ? 0 : Number(secondsAt(i / 4));
    last = Number.isFinite(s) && s >= last ? s : last;
    beats[i] = last;
  }
  return { bars: n, tempo: Number(tempo) > 0 ? Number(tempo) : null, beats };
}

/** Seconds from bar 0 to `bar` (from 0, fractional) on the clock; past its last bar, on at its last beat's length. */
export function clockSeconds(clock, bar) {
  const b = Number(bar);
  if (!(b > 0) || !clock) return 0;
  if (clock.tempo) return (b * 240) / clock.tempo;
  const B = clock.beats;
  const n = B.length - 1;
  const x = b * 4;
  if (Number.isInteger(x) && x <= n) return B[x];
  const i = Math.min(Math.floor(x), n - 1);
  return B[i] + (x - i) * (B[i + 1] - B[i]);
}

/**
 * The beat (from bar 0's downbeat, fractional) at `seconds` on the clock: the inverse of clockSeconds, four to a bar. A time
 * within ON_BEAT_S before a beat is that beat (a seek to a bar's start is in that bar, whatever the media clock rounded).
 */
export function clockBeat(clock, seconds) {
  const t = Number(seconds);
  if (!(t > 0) || !clock) return 0;
  if (clock.tempo) {
    const beat = (t * clock.tempo) / 60;
    const k = Math.round(beat);
    return k > beat && (k * 60) / clock.tempo - t <= ON_BEAT_S ? k : beat;
  }
  const B = clock.beats;
  const n = B.length - 1;
  // the last beat that starts at or before t
  let lo = 0;
  let hi = n;
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1;
    if (B[mid] <= t + ON_BEAT_S) lo = mid;
    else hi = mid - 1;
  }
  const i = Math.min(lo, n - 1);
  const d = B[i + 1] - B[i];
  return i + (d > 0 ? Math.max(0, (t - B[i]) / d) : 0);
}

/** The bar (from 0, fractional) at `seconds` on the clock. */
export function clockBar(clock, seconds) {
  return clockBeat(clock, seconds) / 4;
}

/** The tempo at `seconds`: the song's one tempo where it has one, else the beat's own (the tempo that takes the beat's seconds). */
export function clockBpm(clock, seconds) {
  if (!clock) return 120;
  if (clock.tempo) return clock.tempo;
  const B = clock.beats;
  const n = B.length - 1;
  const i = Math.max(0, Math.min(n - 1, Math.floor(clockBeat(clock, seconds))));
  const d = B[i + 1] - B[i];
  return d > 0 ? 60 / d : 120;
}

/** The most whole bars, at most `cap`, that fit in `seconds` through `secondsAt`; at least 1. */
function barsIn(secondsAt, seconds, cap) {
  let lo = 1;
  let hi = Math.max(1, cap);
  if (secondsAt(lo) > seconds + 1e-9) return 1;
  while (lo < hi) {
    const mid = Math.ceil((lo + hi) / 2);
    if (secondsAt(mid) <= seconds + 1e-9) lo = mid;
    else hi = mid - 1;
  }
  return lo;
}

/**
 * The whole bars a play of `seconds` takes through `secondsAt` (the engine's tempo map): the first bar line at or past it,
 * at least 1 (a play of so many minutes ends on a bar line). `cap` bounds the search.
 */
export function barsFor(secondsAt, seconds, cap = 1 << 20) {
  const s = Number(seconds);
  if (!(s > 0)) return 1;
  const fit = barsIn(secondsAt, s, cap);
  return secondsAt(fit) >= s - 1e-9 ? fit : Math.min(cap, fit + 1);
}

/**
 * One pass of the program: {bars, programBars, bpm, seconds, loops, cut, notes, clock}. `report` is the check report
 * (beatscript.check: tempo, arranged, song_bars, end_bar, loops). A cut says which limit made it shorter. `secondsAt` is the
 * engine's tempo map for the program (BeatscriptTimeline.bar_seconds) and `tempo` the one tempo it says the song plays at
 * (the view's, null when it moves): the plan's seconds, its cut at `maxSeconds` and its clock are the tempo map's. Without
 * them (a module older than BeatscriptTimeline) they are the program's first tempo, as before. `bpm` is that first tempo.
 */
export function renderPlan(report, limits = RENDER_LIMITS, secondsAt = null, tempo = undefined) {
  const r = report || {};
  const bpm = Number(r.tempo) > 0 ? Number(r.tempo) : 120;
  const engine = typeof secondsAt === 'function';
  const at = engine ? secondsAt : constantSeconds(bpm);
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
  // the bars that fit in maxSeconds through the tempo map
  const fitBars = barsIn(at, maxSeconds, bars);
  if (bars > fitBars) { bars = fitBars; cut = 'seconds'; }
  const notes = [];
  if (r.loops && r.arranged) notes.push('the song loops: the render is one pass through its sections');
  if (!r.arranged && !end) notes.push('the program has no end: 16 bars');
  if (cut === 'bars') notes.push(`cut at ${maxBars} bars of the program's ${programBars}`);
  if (cut === 'seconds') notes.push(`cut at ${maxSeconds} s: ${bars} of the program's ${programBars} bars`);
  const clock = programClock(at, bars, engine ? (tempo === undefined ? null : tempo) : bpm);
  return { bars, programBars, bpm, seconds: clockSeconds(clock, bars), loops: !!(r.loops && r.arranged), cut, notes, clock };
}

/** Frames of `seconds` at `sampleRate`, as beatscript's frame_of: (seconds · sr) rounded, at least 1. */
export function framesAt(seconds, sampleRate) {
  return Math.max(1, Math.round(seconds * sampleRate));
}

/**
 * Frames of `bars` bars at one tempo `bpm`: the package's `./render-model` export keeps it for its callers (a program whose
 * tempo never moves). The page never uses it: a render's frames are framesAt its plan's seconds, on the tempo map.
 */
export function framesOf(bars, bpm, sampleRate) {
  return framesAt(constantSeconds(bpm)(bars), sampleRate);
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
 * The runtime's status words at `seconds` into the render (embed-model.js positionModel reads them): song_bar, and
 * within the section that plays then, section, section_bar and section_bars; else song_bars. The bar is the plan's clock's
 * (the tempo map's; a plan from before clocks: its first tempo's).
 */
export function statusAt(seconds, plan, sections) {
  const clock = plan.clock || programClock(constantSeconds(plan.bpm), plan.bars, plan.bpm);
  const songBar = Math.min(plan.bars, Math.floor(clockBar(clock, Math.max(0, seconds)) + 1e-9) + 1);
  const secs = Array.isArray(sections) ? sections : [];
  const s = secs.find((x) => songBar - 1 >= x.start && songBar - 1 < x.start + x.bars);
  if (s) return { song_bar: songBar, section: s.name, section_bar: songBar - s.start, section_bars: s.bars };
  return { song_bar: songBar, song_bars: plan.bars };
}

/** `m:ss` of a number of seconds. */
export function clock(seconds) {
  const t = Math.max(0, Math.floor(seconds + 1e-9));
  return `${Math.floor(t / 60)}:${String(t % 60).padStart(2, '0')}`;
}
