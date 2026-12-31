/* sound.js: the instruments of this box, made from arithmetic. No recordings. It knows nothing about chords or form: it plays the notes
   that score.js writes. Every struck or plucked note is worked out once (make) and then played from memory, so a phone has little to do. */
(root => { "use strict";
const rng = a => () => { a = a + 0x6D2B79F5 | 0; let t = Math.imul(a ^ a >>> 15, 1 | a); t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t; return ((t ^ t >>> 14) >>> 0) / 4294967296; };
const hz = m => 440 * Math.pow(2, (m - 69) / 12);
function filt(d, sr, type, f, Q, dB = 0) { const w = 2 * Math.PI * Math.min(f, sr * .45) / sr, s = Math.sin(w), c = Math.cos(w), a = s / 2 / Q, A = Math.pow(10, dB / 40); let b, n, a2;
  if (type === "peak") { b = [1 + a * A, -2 * c, 1 - a * A]; n = 1 + a / A; a2 = 1 - a / A; } else { b = type === "hp" ? [(1 + c) / 2, -1 - c, (1 + c) / 2] : type === "lp" ? [(1 - c) / 2, 1 - c, (1 - c) / 2] : [a, 0, -a]; n = 1 + a; a2 = 1 - a; }
  let x1 = 0, x2 = 0, y1 = 0, y2 = 0; for (let i = 0; i < d.length; i++) { const x = d[i], y = (b[0] * x + b[1] * x1 + b[2] * x2 + 2 * c * y1 - a2 * y2) / n; x2 = x1; x1 = x; y2 = y1; y1 = y; d[i] = y; } return d; }
/* everything equally loud over its first tenth of a second, and a clean end */
function even(d, sr, to = .2) { let e = 0; const n = Math.min(d.length, sr * .1 | 0), dn = sr * .04 | 0; for (let i = 0; i < n; i++) e += d[i] * d[i]; const k = to / Math.sqrt(e / n + 1e-12); for (let i = 0; i < d.length; i++) d[i] *= k; for (let i = 0; i < dn; i++) d[d.length - 1 - i] *= i / dn; return d; }

/* A nylon string. The pluck is a soft pulse and its echo from the bridge, which is what the place of the finger on the string does; it
   runs round a loop one period long that loses a little treble every time. Then the wood: three resonances of the box, and the thud of
   the finger. firm 0 is the flesh of the thumb, 1 is a nail. */
function nylon(sr, m, firm) { const f = hz(m), r = rng(m * 131 + firm * 7 + 1), sec = m < 48 ? 2.6 : m < 58 ? 2.2 : 1.8, d = new Float32Array(sr * sec | 0), P = sr / f, b = firm ? .27 : .4, N = Math.floor(P - b - .1), fr = P - N - b, ap = (1 - fr) / (1 + fr), t60 = 3.4 * Math.pow(82 / f, .42), g = Math.pow(10, -3 / (f * t60));
  const w = Math.max(3, sr * (firm ? .00026 : .00055) | 0), spot = Math.round(P * (firm ? .17 : .24)), x = new Float32Array(N + w * 2 + spot + 8); let lp = 0;
  for (let i = 0; i < w * 2; i++) { const p = .5 - .5 * Math.cos(Math.PI * i / w); x[i] += p; x[i + spot] -= p * .86; } for (let i = 0; i < N; i++) { lp += .22 * (r() * 2 - 1 - lp); x[i] += lp * (firm ? .16 : .1); }
  let a1 = 0, y1 = 0; for (let i = 0; i < d.length; i++) { const l = i > N ? g * ((1 - b) * d[i - N] + b * d[i - N - 1]) : i === N ? g * (1 - b) * d[0] : 0, y = ap * l + a1 - ap * y1; a1 = l; y1 = y; d[i] = (i < x.length ? x[i] : 0) + y; }
  filt(d, sr, "hp", Math.min(70, f * .7), .7); filt(d, sr, "peak", 104, 2.2, 3.5); filt(d, sr, "peak", 212, 2.6, 4); filt(d, sr, "peak", 430, 2, 2); filt(d, sr, "lp", firm ? 7500 : 4200, .6);
  const th = new Float32Array(sr * .05 | 0); for (let i = 0; i < th.length; i++) th[i] = (r() * 2 - 1) * Math.exp(-i / sr / .007) * Math.min(1, i / 40); filt(filt(th, sr, "bp", 240, .8), sr, "lp", 900, .7); even(d, sr); let pk = 0; for (const v of th) pk = Math.max(pk, Math.abs(v)); for (let i = 0; i < th.length; i++) d[i] += th[i] / pk * (firm ? .07 : .1);
  for (let i = 0, n = sr * .0025 | 0; i < n; i++) d[i] *= i / n; return d; }

/* Tones that die away, each at its own speed: [ratio, level, seconds to fall by 1/e]. rise: how slowly it speaks. */
const BODY = {
  bass: { len: 1.9, p: [[1, 1, .62], [2, .62, .46], [3.003, .4, .3], [4.01, .22, .2], [5.02, .12, .13], [6.04, .06, .09], [7.06, .03, .06]], rise: .006, thud: [.16, .009, 700], low: .15, ref: 55 },
  ep: { len: 3.9, p: [[1, 1, 1.5], [2, .16, .8], [3, .06, .5], [4.01, .03, .3], [7.05, .05, .05], [11.1, .018, .03]], rise: .004, thud: [.02, .004, 1500], low: .3, ref: 330 } };
function tones(sr, k, m) { const B = BODY[k], f = hz(m), r = rng(m * 37 + k.length), d = new Float32Array(sr * B.len | 0); for (const [ra, a, tau] of B.p) { const w = 2 * Math.PI * f * ra / sr; if (w > 2.4) continue; const T = tau * Math.pow(B.ref / f, B.low), N = Math.min(d.length, sr * T * 7 | 0), g = Math.exp(-1 / (sr * T)), c = 2 * g * Math.cos(w); let y1 = 0, y2 = -a * Math.sin(w) / g; const up = sr * B.rise * (ra > 1.5 && ra < 4.5 && k === "bass" ? 3 : 1);
    y1 = 0; for (let i = 0; i < N; i++) { const y = i ? c * y1 - g * g * y2 : 0; d[i] += i < up ? y * i / up : y; y2 = i ? y1 : -a * Math.sin(w) / g; y1 = y; } }
  const [a, tau, cut] = B.thud, q = 1 - Math.exp(-2 * Math.PI * cut / sr); let z = 0; for (let i = 0; i < sr * tau * 8; i++) { z += q * (r() * 2 - 1 - z); d[i] += a * 5 * z * Math.exp(-i / (sr * tau)) * Math.min(1, i / 60); } return even(d, sr); }

/* the drums: all of them small */
function drum(sr, k) { const r = rng(k.length * 977 + k.charCodeAt(0)), N = s => new Float32Array(sr * s | 0), noise = (s, tau, at) => { const d = N(s); for (let i = 0; i < d.length; i++) { const t = i / sr; d[i] = (r() * 2 - 1) * Math.exp(-Math.max(0, t - at) / tau) * Math.min(1, t / at); } return d; }, sine = (s, f0, f1, ft, tau) => { const d = N(s); let p = 0; for (let i = 0; i < d.length; i++) { const t = i / sr; p += 2 * Math.PI * (f1 + (f0 - f1) * Math.exp(-t / ft)) / sr; d[i] = Math.sin(p) * Math.exp(-t / tau) * Math.min(1, t / .0012); } return d; }, sum = (s, ...l) => { const d = N(s); for (const [x, v] of l) for (let i = 0; i < x.length && i < d.length; i++) d[i] += v * x[i]; return d; };
  let d; if (k === "kick") d = sum(.3, [sine(.3, 92, 54, .02, .085), 1], [filt(noise(.03, .006, .002), sr, "lp", 900, .6), .5]);
  /* a stick laid across the drum: the wood of the stick, the rim, and a little of the shell */
  else if (k === "stick") d = sum(.12, [sine(.12, 1780, 1690, .003, .011), .62], [sine(.12, 1130, 1090, .003, .016), .5], [sine(.12, 445, 420, .004, .02), .34], [filt(noise(.02, .003, .0008), sr, "bp", 3100, .8), .8]);
  else if (k === "hat") d = filt(filt(noise(.09, .017, .0012), sr, "hp", 6200, .7), sr, "lp", 11500, .7);
  else if (k === "brush") d = filt(filt(noise(.2, .045, .022), sr, "bp", 4200, .5), sr, "hp", 1700, .7);
  else d = filt(filt(noise(.13, .021, .016), sr, "bp", 6400, .9), sr, "hp", 3200, .7);
  let pk = 0; for (const v of d) pk = Math.max(pk, Math.abs(v)); const e = Math.min(d.length, sr * .012 | 0); for (let i = 0; i < d.length; i++) d[i] *= Math.min(1, (d.length - i) / e) / pk; return d; }

/* the whole band and its room */
function Rig(ctx) { const sr = ctx.sampleRate, G = (v, to) => { const g = ctx.createGain(); g.gain.value = v; if (to) g.connect(to); return g; }, F = (type, f, q, to, gain) => { const n = ctx.createBiquadFilter(); n.type = type; n.frequency.value = f; n.Q.value = q; if (gain !== undefined) n.gain.value = gain; if (to) n.connect(to); return n; }, pan = (p, to) => { if (!ctx.createStereoPanner) return to; const n = ctx.createStereoPanner(); n.pan.value = p; n.connect(to); return n; };
  /* out: a slow, light hand on the level, then a ceiling that only the odd peak reaches */
  const ceil = ctx.createWaveShaper(), cv = new Float32Array(4097); for (let i = 0; i < 4097; i++) { const x = (i / 2048 - 1) * 2, a = Math.abs(x); cv[i] = Math.sign(x) * (a < .6 ? a : .6 + .24 * Math.tanh((a - .6) / .24)); } ceil.curve = cv; ceil.connect(ctx.destination);
  const pre = G(.5, ceil), glue = ctx.createDynamicsCompressor(); glue.threshold.value = -16; glue.knee.value = 14; glue.ratio.value = 1.6; glue.attack.value = .03; glue.release.value = .3; const trim = G(1.18, pre); glue.connect(trim);
  const top = F("highshelf", 2400, 0, glue, 0), floor = F("lowshelf", 230, 0, top, 0), rumble = F("highpass", 32, .6, floor), mix = G(1, rumble);
  /* a small warm room: a few early walls, then half a second of dark tail */
  const nr = rng(11), rev = ctx.createConvolver(), wet = G(.5, mix), ir = ctx.createBuffer(2, sr * .8 | 0, sr); for (let c = 0; c < 2; c++) { const d = ir.getChannelData(c), n = d.length; let y = 0; for (let i = 0; i < n; i++) { const t = i / sr; y += (.5 - .34 * i / n) * ((nr() * 2 - 1) * Math.exp(-t / .15) * Math.min(1, t / .012) - y); d[i] = y; } for (const [ms, v] of [[7, .5], [12, -.4], [17, .32], [23, .26], [31, -.2]]) d[sr * (ms + c * 1.7) / 1000 | 0] += v; } rev.buffer = ir; rev.connect(wet); const rin = F("highpass", 190, .5, rev), send = (from, v) => { from.connect(G(v, rin)); };
  const gOut = G(1, mix), gShelf = F("highshelf", 1800, 0, pan(-.14, gOut), 0), gLp = F("lowpass", 4200, .5, gShelf), gtr = G(1, gLp); send(gOut, .3);
  const bOut = G(1, mix), bEdge = F("peaking", 700, .7, bOut, 7), bassIn = G(1, bEdge); send(bOut, .06);
  const dOut = G(1, mix), kickIn = G(1, dOut), stickIn = pan(.2, dOut), hatIn = pan(.32, dOut), shkIn = pan(-.36, dOut); send(stickIn, .5); send(hatIn, .12); send(shkIn, .14);
  const lOut = G(1, mix), lTone = F("lowpass", 5200, .4, lOut), epOut = G(1, lTone); send(lOut, .5);
  /* the electric piano drifts slowly from side to side */
  const eL = pan(-.5, epOut), eR = pan(.5, epOut), eA = G(.75, eL), eB = G(.75, eR), lfo = (f, a, to) => { const o = ctx.createOscillator(), g = G(a, to); o.frequency.value = f; o.connect(g); o.start(); return g; }; lfo(3.9, .2, eA.gain); lfo(3.9, -.2, eB.gain); const ep = G(1); ep.connect(eA); ep.connect(eB);
  const nb = ctx.createBuffer(1, sr * 2, sr); { const d = nb.getChannelData(0); for (let i = 0; i < d.length; i++) d[i] = nr() * 2 - 1; }
  /* the two blown voices each have one player, who takes one note at a time and slides between tied ones */
  const wave = l => ctx.createPeriodicWave(new Float32Array(l.length + 1), Float32Array.from([0, ...l])), blown = (l, build) => { const o = ctx.createOscillator(), amp = G(0), vib = lfo(5.1, 0, o.detune); o.setPeriodicWave(wave(l)); o.connect(amp); o.start(); return { o, amp, vib, ...build(amp) }; };
  const flute = blown([1, .34, .14, .05, .025, .01], amp => { const s = ctx.createBufferSource(), air = G(.05, amp), bp = F("bandpass", 1500, 1.1, air); s.buffer = nb; s.loop = true; s.connect(bp); s.start(); amp.connect(F("highpass", 260, .5, pan(.18, lTone))); return { bp }; });
  const mute = blown(Array.from({ length: 14 }, (_, k) => Math.pow(k + 1, -.75)), amp => { const lp = F("lowpass", 3000, .6, pan(.22, lTone)), form = F("peaking", 1500, 1.6, lp, 11), hp = F("highpass", 420, .7, form); amp.connect(hp); return { form }; });
  /* the shelf of notes made so far; the oldest goes when there are too many */
  const shelf = new Map(), size = 84, make = (k, m) => k === "nylon0" ? nylon(sr, m, 0) : k === "nylon1" ? nylon(sr, m, 1) : BODY[k] ? tones(sr, k, m) : drum(sr, k), body = (k, m) => { const id = k + ":" + m; let b = shelf.get(id); if (b) { shelf.delete(id); shelf.set(id, b); return b; } const d = make(k, m); b = ctx.createBuffer(1, d.length, sr); b.getChannelData(0).set(d); shelf.set(id, b); if (shelf.size > size) shelf.delete(shelf.keys().next().value); return b; };
  for (const k of ["kick", "stick", "hat", "brush", "shk"]) body(k, 0);
  let step8 = 60 / 132 / 2, breeze = .5, warmth = .5;
  const play = (b, t, v, to, rate = 1) => { const s = ctx.createBufferSource(), g = G(v, to); s.buffer = b; if (rate !== 1) s.playbackRate.value = rate; s.connect(g); s.start(t); return { s, g, v }; };
  /* a string can only sound one note: the next pluck on it stops the last, and lifting the finger stops it too */
  const strings = [], stop = (x, t, tau) => { x.g.gain.cancelScheduledValues(t); x.g.gain.setTargetAtTime(0, t, tau); x.s.stop(t + tau * 9); }, pluck = (n, k, m, t, v, len, to, lift) => { const was = strings[n]; if (was && was.t < t) { if (was.end > t) stop(was, t, .006); } const x = play(body(k, m), t, v, to); x.t = t; x.end = t + len; x.g.gain.setValueAtTime(v, x.end); x.g.gain.setTargetAtTime(0, x.end, lift); x.s.stop(x.end + lift * 9); strings[n] = x; };
  const blow = (v, t, m, d, lv, tied, slow) => { const f = hz(m), g = v.amp.gain, L = step8 * d, end = t + L; for (const p of [g, v.o.frequency, v.vib.gain]) p.cancelScheduledValues(t); if (v.tied) v.o.frequency.setTargetAtTime(f, t, .014); else v.o.frequency.setValueAtTime(f, t); if (v.bp) v.bp.frequency.setTargetAtTime(Math.min(6000, f * 2), t, .01);
    g.setTargetAtTime(lv, t, v.tied ? .03 : slow); if (d > 2.2) g.setTargetAtTime(lv * .82, t + .3, .4); v.vib.gain.setTargetAtTime(0, t, .02); if (d > 1.6) v.vib.gain.setTargetAtTime(v === mute ? 9 : 13, t + .24, .16); if (!tied) g.setTargetAtTime(0, end, .045); else g.setTargetAtTime(0, end + step8, .05); v.tied = tied; };
  const V = {
    gtr(t, m, d, v, x) { m.forEach((n, i) => pluck(x.strings[i], "nylon1", n, t + x.lag[i] / 1000, .52 * v * x.lv[i], step8 * d, gtr, .045)); },
    thumb(t, m, d, v, x) { pluck(x, "nylon0", m, t, .4 * v, step8 * d, gtr, .06); },
    bass(t, m, d, v) { pluck(9, "bass", m, t, .42 * v, step8 * d, bassIn, .05); },
    kick(t, m, d, v) { play(body("kick", 0), t, .19 * v, kickIn); },
    stick(t, m, d, v) { play(body("stick", 0), t, .22 * v, stickIn); },
    hat(t, m, d, v) { if (m === 2) play(body("brush", 0), t, .1 * v, hatIn); else play(body("hat", 0), t, .13 * v, hatIn); },
    shk(t, m, d, v) { play(body("shk", 0), t + (m === .5 ? step8 / 2 : 0), .17 * v, shkIn); },
    flute(t, m, d, v, x) { blow(flute, t, m, d, .125 * v, x.tied, .03); },
    mute(t, m, d, v, x) { blow(mute, t, m, d, .082 * v, x.tied, .018); },
    ep(t, m, d, v) { pluck(10, "ep", m, t, .34 * v, step8 * d, ep, .09); },
    pad(t, m, d, v) { m.forEach((n, i) => { const x = play(body("ep", n), t + i * .012, .13 * v, ep), e = t + step8 * d; x.g.gain.setValueAtTime(.13 * v, e); x.g.gain.setTargetAtTime(0, e, .1); x.s.stop(e + .9); }); } };
  const needs = ([k, m]) => k === "gtr" ? m.map(n => ["nylon1", n]) : k === "thumb" ? [["nylon0", m]] : k === "bass" ? [["bass", m]] : k === "ep" ? [["ep", m]] : k === "pad" ? m.map(n => ["ep", n]) : [];
  const set = (t, tc) => { const w = warmth; top.gain.setTargetAtTime(5 - 13 * w, t, tc); floor.gain.setTargetAtTime(-3.5 + 7 * w, t, tc); gLp.frequency.setTargetAtTime(13000 * Math.pow(.17, w), t, tc); gShelf.gain.setTargetAtTime(3 - 5 * w, t, tc); lTone.frequency.setTargetAtTime(8000 * Math.pow(.25, w), t, tc); wet.gain.setTargetAtTime(.4 + .3 * w, t, tc); trim.gain.setTargetAtTime(1.18, t, tc); }; set(0, .001);
  let jobs = [], busy = false; const nextJob = () => { let j; while ((j = jobs[0]) && shelf.has(j[0] + ":" + j[1])) jobs.shift(); if (!j) { busy = false; return; } body(j[0], j[1]); jobs.shift(); setTimeout(nextJob, 4); };
  return { only(k) { for (const [n, x] of [["guitar", gOut], ["bass", bOut], ["drums", dOut], ["lead", lOut]]) if (n !== k) x.disconnect(); }, /* one part alone, for measuring */
    set(b, w) { breeze = b; warmth = w; set(ctx.currentTime, .03); }, pace(b) { step8 = 30 / b; }, notes: () => shelf.size,
    /* make a cell's sounds before it is due, one at a time; what the first step needs, at once */
    warm(c, first) { if (first) jobs.length = 0; c.ev.forEach((l, s) => { for (const e of l) for (const [k, m] of needs(e)) { if (first && s < 1) body(k, m); else if (!shelf.has(k + ":" + m)) jobs.push([k, m]); } }); if (!busy && jobs.length) { busy = true; setTimeout(nextJob, 0); } },
    /* the breeze knob: each note has a point where it starts to come in, and is all there a little later */
    step(c, i, t) { for (const [ins, m, d, v, late, need, x] of c.ev[i]) { const k = need ? Math.min(1, (breeze - need) / .12 + .55) : 1; if (k <= 0) continue; V[ins](Math.max(ctx.currentTime, t + late / 1000), m, d, v * k, x); } } }; }
const Sound = { Rig, nylon, tones, drum, hz, BODY };
if (typeof module === "object" && module.exports) module.exports = Sound; else root.Sound = Sound;
})(typeof globalThis === "object" ? globalThis : this);
