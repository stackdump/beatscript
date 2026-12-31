/* score.js: the music of this box, and only the music. No sound code, no page code; it runs in node.
   An episode is one seed. Episode(seed, text) writes the whole plan at once: number, title, segments, tempo and key of every bar, how each
   segment gives way to the next, and every line the robot says. bar(n) then writes the notes of bar n; it is a pure function.

   A note is [instrument, midi, length in sixteenths, level 0..1, need, extra]. need: how far the "lick" knob must be turned before it is played. */
(root => { "use strict";
const Words = typeof require === "function" ? require("./words.js") : root.Words;
const rng = a => () => { a = a + 0x6D2B79F5 | 0; let t = Math.imul(a ^ a >>> 15, 1 | a); t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t; return ((t ^ t >>> 14) >>> 0) / 4294967296; };
const mix = (a, b) => Math.imul(a ^ Math.imul(b + 1, 0x9E3779B1), 0x85EBCA6B) >>> 0;
const pick = (r, l) => l[r() * l.length | 0], mod = (a, n) => ((a % n) + n) % n, lerp = (a, b, x) => a + (b - a) * x, clamp = (x, a, b) => Math.min(b, Math.max(a, x));
const NAMES = ["C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B"];

/* ---------- tables, written by hand ---------- */
/* the line he will not let go: a rhythm (X accent, x note, ~ slides into the next, . rest) and a contour (semitones over the root) */
const RHYTHM = ["X.xx.xX~x.X.x~x.", "X..xX.x~x.xX..x.", "Xxx.X~x.xX.x.Xx.", "X.X~x..xX.x.X~x.", "x.X.x~xX..x.X.xx", "X~x.xx.X.x~x.X.x", "X..X..x~x.X..xx.", "Xx.xX.x.X~x.xx.X", "X.x~x.X.xxX..x~x", "xX.x.X~x.x.xX.x."];
const CONTOUR = [[0, 0, 12, 0, 3, 0, 10, 0, 7, 12], [0, 12, 0, 0, 10, 7, 0, 3, 5, 0], [0, 3, 0, 12, 0, 1, 0, 10, 12, 0], [0, 0, 3, 5, 0, 12, 10, 0, 0, 3], [0, 7, 0, 10, 0, 0, 12, 3, 0, 5], [12, 0, 0, 10, 0, 3, 0, 0, 7, 1], [0, 0, 6, 5, 3, 0, 12, 0, 10, 0], [0, 12, 10, 0, 3, 0, 0, 5, 12, 0], [0, 5, 0, 3, 12, 0, 0, 7, 10, 0], [0, 0, 0, 12, 1, 0, 3, 0, 10, 12]];
const SCALE = [0, 2, 3, 5, 7, 8, 10], SPICE = [1, 6]; /* minor; the two spices are never on a strong beat */
/* changes: [root over the key, minor or major], one for every two bars */
const CHANGES = [[[0, "m"], [8, "M"], [10, "M"], [0, "m"]], [[0, "m"], [0, "m"], [8, "M"], [10, "M"]], [[0, "m"], [5, "m"], [8, "M"], [10, "M"]], [[0, "m"], [3, "M"], [8, "M"], [10, "M"]]];
const LIFT = [[[0, "m"], [8, "M"], [3, "M"], [10, "M"]], [[8, "M"], [10, "M"], [0, "m"], [3, "M"]], [[0, "m"], [3, "M"], [10, "M"], [8, "M"]]]; /* the hopeful ones, for the anthem and the credits */
const STILL = [[0, "m"]];
const CHORD = { m: [0, 3, 7], M: [0, 4, 7] };
/* drums: digits are levels, 9 is full */
const D = {
  four: "9...9...9...9...", off: "..8...8...8...8.", clap: "....8.......8...",
  hat: ["3.4.3.4.3.4.3.45", "34.434.434.434.4", "2.5.2.5.2.5.2.53"], ride: "6.4.6.4.6.4.6.4.", shake: "2342234223422342",
  half: ["9.....5...6.....", "9..4....0.7..5..", "9......6..8....."].map(s => s.replace(/0/g, ".")), halfsnare: "........9.......", halfhat: ["4.242.4242.4.242", "4.4.42444.4.4244"],
  electro: ["9..6..9...6.....", "9.....6..9.6....", "9..9....6.9..6.."], electrosnare: "....9.......9..3", electrohat: "4343434343434346",
  breaks: ["9.6.......69....", "9.6....6..9.....", "9..6......96..6."], breaksnare: ["....9..4.4..9..4", "....9..4.4..9.5.", "....9.4..4.49..."], breakhat: "6.4.6.4.6.4.6.4.",
  trip: ["9......6..9.....", "9.6.......9..5..", "9.....4.9......."], tripsnare: "....9.......9...", triphat: ["5.3.5.345.3.5.3.", "5.345.3.5.3.5.34"],
  dub: "9...9...9...9...", dubrim: ["...5......4.....", "......5.....4..."], dubhat: "..5...5...5...5.",
  robot: "9...9...9...9.6.", robotsnap: "....7.......7...", fill: ["........6.6.7788", "....5.5.6.667788", "......6...6.7878"] };
/* the wobble: [start, length, how many times it opens per beat], two bars at a time */
const WOB = [[[0, 6, 1], [6, 4, 2], [10, 6, 3]], [[0, 8, 2], [8, 4, 4], [12, 4, 1]], [[0, 4, 3], [4, 4, 3], [8, 8, 1]], [[0, 10, .5], [10, 6, 4]], [[0, 6, 2], [6, 6, 3], [12, 4, 4]], [[0, 12, 1], [12, 4, 3]]];
const EBASS = ["9.7...9.7..9..6.", "9..9..7.9...7.7.", "9.9.7..9..7.9..."], BBASS = ["9..7....6.9..7..", "9.....7..9..6...", "9..7..9.....7.6."], TBASS = ["9......5..8.....", "9..6......8..5..", "9.......7..6...."], ARP = ["x.xx.xx.x.xx.xx.", "xx.xx.xxxx.xx.xx", "x.x.xxx.x.x.xxx."];
const STAB = ["...7......5.....", "..6......7......", "......7.....4..."];

/* ---------- the kinds of segment ----------
   ch: its channel. bars: shortest and longest. fam: no two neighbours of one family. ratio: tempo against the episode's. beat: straight or broken,
   for the blends. level: its loudness against the others, in dB, measured and set by hand. rows: which layers play in each eighth bar of its form. */
const KINDS = {
  cold:    { ch: 1,  name: "cold open",          fam: "acid",  bars: [24, 40], ratio: 1,     say: ["ident"],                 rows: ["a", "ah", "akh", "akhor"] },
  title:   { ch: 2,  name: "title sequence",     fam: "title", bars: [16, 24], ratio: 1,     say: ["title"],                 rows: ["akhocv", "akhocvr"] },
  acid:    { ch: 3,  name: "acid, the main theme", fam: "acid", bars: [64, 112], ratio: 1,   say: ["warning"],               rows: ["akh", "akho", "akhoc", "akhocb", "ahp", "akhoc", "akhocb", "akhocbr"] },
  climb:   { ch: 14, name: "the long climb",     fam: "acid",  bars: [56, 88], ratio: 1,     say: [],                        rows: ["akh", "akhc", "akhob", "akhocbr", "abp", "akhobr", "akhocbr", "abu"] },
  half:    { ch: 5,  name: "halftime drop",      fam: "half",  bars: [48, 80], ratio: 1,     say: ["instruction"],           rows: ["kshw", "kshwv", "kshwv", "pav", "kshw", "kshwv"] },
  electro: { ch: 6,  name: "electro detour",     fam: "broken", bars: [48, 80], ratio: .94,  say: ["warning", "instruction"], rows: ["kha", "ksha", "kshab", "kshabz", "apz", "kshab", "kshabz"] },
  breaks:  { ch: 7,  name: "breakbeat detour",   fam: "broken", bars: [48, 80], ratio: 1,    say: ["instruction"],           rows: ["kha", "ksha", "kshab", "kshabv", "pa", "kshab", "kshabv"] },
  dub:     { ch: 8,  name: "dub techno breather", fam: "slow", bars: [40, 72], ratio: .88,   say: ["night"],                 rows: ["kpa", "khpa", "khtpab", "khtpab", "pab", "khtpab"] },
  trip:    { ch: 9,  name: "trip-hop breather",  fam: "slow",  bars: [32, 48], ratio: 2 / 3, say: ["night", "night"],        rows: ["ksha", "kshab", "kshabp", "abp", "kshabp"] },
  robot:   { ch: 10, name: "the robot sings",    fam: "robot", bars: [48, 72], ratio: 1,     say: [],                        rows: ["kha", "khsab", "khsabp", "pa", "khsab", "khsabp"] },
  anthem:  { ch: 12, name: "rave anthem",        fam: "anthem", bars: [48, 80], ratio: 1,    say: ["anthem"],                rows: ["pea", "khpea", "khocpeba", "khocpebav", "pea", "khocpeba", "khocpebav"] },
  surf:    { ch: 0,  name: "channel surfing",    fam: "surf",  bars: [32, 48], ratio: 1,     say: [],                        rows: ["-"] },
  card:    { ch: 11, name: "test card",          fam: "card",  bars: [24, 32], ratio: 1,     say: ["test", "test"],          rows: ["pla", "pla", "plah"] },
  reprise: { ch: 3,  name: "that line again",    fam: "again", bars: [48, 80], ratio: 1,     say: ["reprise"],               rows: ["a", "akh", "akhoc", "akhocb", "akhocbv", "akhocbvr"] },
  tag:     { ch: 13, name: "the tag",            fam: "tag",   bars: [16, 16], ratio: 1,     say: ["tag"],                   rows: ["kha", "akh"] },
  credits: { ch: 15, name: "end credits",        fam: "end",   bars: [32, 48], ratio: .88,   say: [],                        rows: ["kpl", "khplb", "khoplb", "khoplba", "pla"] } };
/* the acts, as slots; each slot is a list to choose from. Between them the shape stays: cold open, title, two or three acts, tag, credits */
const SHAPES = [
  { acts: 3, slots: [["acid"], ["electro", "breaks", "anthem", "half"], ["robot", "surf"], "|", ["dub", "trip", "card"], ["electro", "breaks", "anthem", "acid"], ["surf", "robot", "card", "half"], "|", ["climb"], ["half", "anthem"], ["reprise"]] },
  { acts: 3, slots: [["acid"], ["half", "breaks", "electro"], "|", ["surf", "robot"], ["dub", "trip"], ["anthem", "electro", "breaks"], ["acid", "robot", "surf"], "|", ["climb"], ["half"], ["reprise"]] },
  { acts: 2, slots: [["acid"], ["breaks", "electro"], ["anthem", "half"], ["surf", "robot", "card"], "|", ["trip", "dub"], ["robot", "electro", "breaks", "surf"], ["climb"], ["half", "anthem"], ["reprise"]] },
  { acts: 3, slots: [["acid"], ["robot", "electro"], ["half", "breaks", "surf"], "|", ["trip", "dub", "card"], ["breaks", "electro", "anthem"], "|", ["surf", "robot", "acid"], ["climb"], ["anthem", "half"], ["reprise"]] }];
const HOME = [9, 9, 9, 9, 9, 4, 4, 2, 2, 7, 0]; /* the key: mostly A minor, sometimes a neighbour */
const AWAY = { electro: [0, 7, 5], breaks: [0, 7, 5], dub: [0, 5, 7], trip: [0, 5, 2], robot: [0, 7], anthem: [0, 5, 7], surf: [0], card: [0, 5], half: [0, 0, 7] };
const LENGTH = [20.6, 23.9]; /* minutes */

/* ---------- small rules ---------- */
/* how far apart two minor keys are on the circle of fifths */
const far = (a, b) => { const x = mod((a - b) * 7, 12); return Math.min(x, 12 - x); };
const at = (pc, lo) => lo + mod(pc - lo, 12); /* the first note of that name from lo upwards */
const voicing = (pc, type, lo) => CHORD[type].map(n => at(pc + n, lo)).sort((a, b) => a - b);
const put = (ev, ins, pat, m = 0, len = 1, k = 1, need = 0, x) => { for (let i = 0; i < 16; i++) if (pat[i] !== "." && pat[i] !== "0") ev[i].push([ins, m, len, pat[i] / 9 * k, need, x]); };

/* the line: sixteen steps, each null or {n, ac, sl, need}. The first ten or so are the line itself; what lick adds beyond the middle are ghosts between them */
function theme(r) { const rh = pick(r, RHYTHM), co = pick(r, CONTOUR), l = Array(16).fill(null); let j = 0; const rank = [];
  for (let i = 0; i < 16; i++) { if (rh[i] === ".") continue; let n = co[j++ % co.length]; if (i % 4 === 0 && SPICE.includes(n)) n = 0; l[i] = { n, ac: rh[i] === "X", sl: rh[i] === "~", need: 0 }; if (rh[i] !== "X" && i) rank.push(i); }
  rank.forEach((s, q) => { l[s].need = +(.06 + .36 * q / rank.length).toFixed(3); }); for (const i of rank) if (l[i].sl) l[(i + 1) % 16] && (l[(i + 1) % 16].need = Math.min(l[(i + 1) % 16].need, l[i].need));
  let g = 0; for (let i = 0; i < 16; i++) if (!l[i]) { l[i] = { n: g % 3 === 1 ? 12 : 0, ac: false, sl: false, need: +(.56 + .06 * g).toFixed(3), ghost: true }; g++; } return l; }
/* what he does to it. Every segment says which of these it uses */
const TURN = {
  same: l => l, up: l => l.map((x, i) => i >= 8 && x && !x.ghost ? { ...x, n: x.n >= 12 ? x.n : x.n + 12 } : x), late: l => l.map((_, i) => l[mod(i - 4, 16)]).map((x, i) => x && i % 4 === 0 && SPICE.includes(x.n) ? { ...x, n: 0 } : x),
  thin: l => l.map(x => x && (x.ac ? x : { ...x, need: x.ghost ? x.need : Math.max(x.need, .3) + .3 })), canon: l => l.map((_, i) => l[mod(i - 3, 16)]).map((x, i) => x && { ...x, n: i % 4 === 0 && SPICE.includes(x.n) ? 0 : x.n, ac: x.ac && i % 2 === 0 }),
  tail: l => l.map((x, i) => i >= 12 ? { ...l[i - 12], need: Math.min(.4, l[i - 12].need) } : x), octave: l => l.map((x, i) => x && !x.ghost ? { ...x, n: mod(x.n, 12) + (i % 4 === 2 ? 12 : 0) } : x) };

/* ---------- the plan ---------- */
function plan(seed) { const r = rng(mix(seed, 11)); for (let a = 0; ; a++) { const shape = pick(r, SHAPES), out = [["cold", 0], ["title", 0]], used = { cold: 1, title: 1 }; let act = 1, bad = false;
    for (const s of shape.slots) { if (s === "|") { act++; continue; } const last = out[out.length - 1][0], ok = s.filter(k => k !== last && KINDS[k].fam !== KINDS[last].fam && (used[k] || 0) < (k === "acid" || k === "half" ? 2 : 1)); if (!ok.length) { bad = true; break; } const k = pick(r, ok); used[k] = (used[k] || 0) + 1; out.push([k, act]); }
    if (bad) continue; out.push(["tag", 0], ["credits", 0]); if (Object.keys(used).length + 2 >= 11 || a > 60) return { shape, list: out }; } }

/* how one segment gives way to the next. bars: how long both play. A blend needs one tempo and near keys; everything else is a cut that is covered */
function passage(r, a, b) { const A = KINDS[a.kind], B = KINDS[b.kind], ratio = b.bpm / a.bpm, d = far(a.key, b.key), one = Math.abs(ratio - 1) < 1e-6;
  if (a.kind === "climb") return { type: "drop", bars: 0 };
  if (a.kind === "surf" || b.kind === "surf") return { type: "static", bars: 0 };
  if (b.kind === "tag") return { type: "echo", bars: 0 };
  if (one && d <= 1 && a.kind !== "cold") return r() < .6 ? { type: "blend", bars: 8 } : { type: "filter", bars: 4 };
  if (a.kind === "cold") return { type: "drop", bars: 0 };
  if (!one && ratio > .92 && ratio < 1.09 && d <= 1) return { type: "ramp", bars: 4 };
  return { type: r() < .6 ? "echo" : "static", bars: 0 }; }

const FALL = { blend: "blended over eight bars, the bass changes hands halfway", filter: "one filter closes while the other opens", echo: "the last beat echoes away", static: "a burst of static", drop: "a build, then the drop", ramp: "the tempo moves first, then a short blend" };

/* text: what Words.parseLines and parseLexicon returned */
function Episode(seed, text) { seed = seed >>> 0 || 1; const r = rng(mix(seed, 3)), G = text.lines, L = text.lexicon, home = pick(r, HOME), bpm = 137 + (r() * 7 | 0), line = theme(rng(mix(seed, 5))), number = 1 + (mix(seed, 77) % 999);
  const tr = rng(mix(seed, 9)), title = pick(tr, G.titles).replace(/\{(\w+)\}/g, (_, k) => pick(tr, G[k] || ["signal"]));
  const { list } = plan(seed), segs = list.map(([kind, act], i) => { const K = KINDS[kind], q = rng(mix(seed, 100 + i)); return { i, id: `${seed}:${i}`, kind, act, name: K.name, ch: K.ch || 16 + (q() * 40 | 0), bpm: Math.round(bpm * K.ratio), key: mod(home + (AWAY[kind] ? pick(q, AWAY[kind]) : 0), 12), bars: K.bars[0], seed: mix(seed, 200 + i) }; });
  /* give the time away eight bars at a time, to whoever is furthest from its longest */
  const goal = lerp(LENGTH[0], LENGTH[1], r()) * 60, secs = s => s.bars * 240 / s.bpm; let total = segs.reduce((a, s) => a + secs(s), 0); const want = segs.map(() => .35 + r() * .65);
  while (total < goal) { let best = null, low = 9; segs.forEach((s, i) => { const [a, b] = KINDS[s.kind].bars, room = b - s.bars; if (room < 8 || secs(s) + 1920 / s.bpm > 232) return; const x = (s.bars - a + 4) / ((b - a) * want[i]); if (x < low) { low = x; best = s; } }); if (!best) break; best.bars += 8; total += 1920 / best.bpm; }
  const pr = rng(mix(seed, 21)); segs.forEach((s, i) => { s.out = i < segs.length - 1 ? passage(pr, s, segs[i + 1]) : { type: "static", bars: 0 }; s.in = i ? segs[i - 1].out : { type: "static", bars: 0 }; });
  /* the choices inside each segment */
  segs.forEach(s => { const q = rng(s.seed), C = l => pick(q, l); Object.assign(s, { hat: C(D.hat), half: C(D.half), halfhat: C(D.halfhat), ek: C(D.electro), eb: C(EBASS), bk: C(D.breaks), bs: C(D.breaksnare), bb: C(BBASS), tk: C(D.trip), th: C(D.triphat), tb: C(TBASS), rim: C(D.dubrim), stab: C(STAB), arp: C(ARP), wob: [C(WOB), C(WOB), C(WOB), C(WOB)], fill: C(D.fill), wave: q() < .62 ? "sawtooth" : "square",
    changes: s.kind === "anthem" || s.kind === "credits" ? C(LIFT) : s.kind === "acid" || s.kind === "climb" || s.kind === "cold" || s.kind === "electro" || s.kind === "reprise" ? STILL : C(CHANGES), rows: KINDS[s.kind].rows });
    if (s.kind === "surf") { s.dials = []; const all = Object.keys(KINDS).filter(k => !["cold", "title", "surf", "tag", "credits", "reprise", "climb"].includes(k)); let b = 0, last = ""; while (b < s.bars) { const k = pick(q, all.filter(x => x !== last && KINDS[x].fam !== (KINDS[last] || {}).fam)), n = Math.min(s.bars - b, q() < .45 ? 2 : 4); const K = KINDS[k]; s.dials.push({ from: b, bars: n, kind: k, ch: K.ch, row: Math.min(K.rows.length - 1, 2) }); last = k; b += n; } } });
  let bar = 0, sec = 0; const bars = []; segs.forEach((s, i) => { s.from = bar; s.at = sec; const nx = segs[i + 1]; for (let k = 0; k < s.bars; k++) { const x = s.out.type === "ramp" && nx ? clamp((k - s.bars + 8) / 8, 0, 1) : 0, b = lerp(s.bpm, nx ? nx.bpm : s.bpm, x); bars.push({ s, k, bpm: b, at: sec }); sec += 240 / b; } bar += s.bars; s.secs = sec - s.at; });
  const E = { seed, number, title, home, bpm, line, segs, bars, secs: sec, next: mix(seed, 0x5EED) || 1, says: [] }; script(E, G, L); E.bar = n => writeBar(E, n);
  E.list = () => segs.map(s => ({ at: s.at, secs: s.secs, name: s.name, kind: s.kind, act: s.act, key: NAMES[s.key] + " minor", bpm: s.bpm, into: s.i < segs.length - 1 ? s.out.type : "the next episode", says: E.says.filter(y => y.seg === s.i).map(y => y.text) })); return E; }

/* ---------- what the robot says, and when ----------
   Never twice the same line in an episode (the hook of the robot's own song excepted). A line starts on a bar, is over before its segment ends,
   and takes its notes from the key: "flat" is one note, "step" falls to the root at the end of a phrase, "line" borrows the notes of the acid line. */
const VOICE = 45, low = pc => at(pc, VOICE - 3);
function script(E, G, L) { const r = rng(mix(E.seed, 31)), spent = new Set(), says = E.says;
  const take = g => { const l = (G[g] || []).filter(t => !spent.has(t)); if (!l.length) return null; const t = pick(r, l); spent.add(t); return t; };
  const say = (s, k, text, how = "step", o = {}) => { if (!text) return 0; const bpm = E.bars[s.from + k].bpm, f = Words.fit(text, bpm, L, o), n = Math.ceil(f.steps / 16); if (k < (s.in.bars || 0) || k + n > s.bars) return 0; const last = says[says.length - 1]; if (last && last.bar + last.bars > s.from + k) return 0;
    const root = low(s.key), notes = E.line.filter(x => !x.ghost).map(x => mod(x.n, 12)).filter(x => !SPICE.includes(x)); let j = 0;
    f.syl.forEach(y => { const m = how === "line" ? root + notes[j++ % notes.length] : how === "step" ? root + (y.last ? 0 : y.stress ? 3 : 0) : root; y.midi = how === "choir" ? voicing(s.key, "m", root).concat(root + 12) : [m]; });
    says.push({ seg: s.i, bar: s.from + k, bars: n, bpm, text, how, syl: f.syl, steps: f.steps }); return n; };
  const fillin = t => t && t.replace("{number}", E.number).replace("{title}", E.title);
  for (const s of E.segs) { const K = KINDS[s.kind], P = s.bars / 8; let first = s.in.bars ? 8 : 0;
    if (s.act && E.segs[s.i - 1].act !== s.act && s.act > 1) { const t = (G.act || []).filter(t => !spent.has(t) && (/act (two|three)/.test(t) ? t.startsWith(s.act === 2 ? "act two" : "act three") : true)); if (t.length) { const x = pick(r, t); spent.add(x); say(s, first + 4, x); first += 8; } }
    if (s.kind === "cold") say(s, 8, take("ident"));
    else if (s.kind === "title") say(s, 0, fillin(pick(r, G.title)), "step");
    else if (s.kind === "climb") { say(s, 24, take("warning")); const t = pick(r, G.countdown); say(s, s.bars - 4, t, "flat", { every: 16 }); }
    else if (s.kind === "robot") { const hook = take("hook"); for (let p = first / 8; p < P; p++) { say(s, p * 8, p % 2 ? take("verse") : hook, p % 2 ? "line" : "choir"); if (p % 2) say(s, p * 8 + 4, hook, "line"); } }
    else if (s.kind === "surf") s.dials.forEach((d, i) => { if (d.bars > 2 || i % 2) say(s, d.from, take("channel"), "flat"); });
    else if (s.kind === "credits") for (let k = first + 4; k + 4 <= s.bars; k += 4) say(s, k, take("credits"));
    else if (s.kind === "tag") say(s, 4, take("tag"));
    else { const n = K.say.length; K.say.forEach((g, i) => { const p = clamp(Math.round((i + 1) * P / (n + 1)), 1, P - 1); say(s, Math.max(first, p * 8), take(g)); }); } } }

/* ---------- the notes ---------- */
const empty = () => Array.from({ length: 16 }, () => []);
/* put the line down as acid. o: which voice, octave, level */
function acid(ev, s, l, { ins = "acid", lo = 38, k = 1, ch = null, len = .55, lick = 0 } = {}) { const root = at(s.key, lo); for (let i = 0; i < 16; i++) { const x = l[i]; if (!x) continue; let n = x.n; if (ch && i % 4 === 0) { const c = CHORD[ch[1]].map(c => mod(ch[0] + c, 12)), p = mod(n, 12); if (!c.includes(p)) { let b = c[0], e = 99; for (const q of c) { const d = Math.min(mod(q - p, 12), mod(p - q, 12)); if (d < e) { e = d; b = q; } } n = b + (n >= 12 && b < 8 ? 12 : 0); } }
    ev[i].push([ins, root + n, x.sl ? 1.15 : len, (x.ac ? 1 : x.ghost ? .5 : .66) * k, Math.max(0, x.need - lick), { ac: x.ac, sl: x.sl }]); } }
const roll = (ev, p, k = 1) => { for (let i = 0; i < 16; i++) { if (p < .5 && i % 2) continue; ev[i].push(["snare", 1, 1, (.16 + .5 * p + (i % 4 ? 0 : .08)) * k, 0]); } };

/* one bar of one segment. k may run past the end while the next one blends in: then the last row goes on */
function write(E, s, k, kind = s.kind, row) { const ev = empty(), ctl = { cut: [.5, .5], fx: [] }, P = s.bars / 8, ph = Math.min(P - 1, k >> 3), b = k & 7, rows = KINDS[kind].rows, has = row !== undefined ? rows[row] : rows[P > 1 ? Math.round(ph * (rows.length - 1) / (P - 1)) : 0], on = c => has.includes(c), end = k >= s.bars, last = b === 7 && !end, x = Math.min(1, (k + 1) / s.bars), x0 = Math.min(1, k / s.bars);
  const ch = s.changes[(k >> 1) % s.changes.length], pc = mod(s.key + ch[0], 12), chord = lo => voicing(pc, ch[1], lo), q = rng(mix(s.seed, 1000 + k)), L = E.line, fillnow = last && kind !== "dub" && kind !== "card";
  const cut = (a, c) => { ctl.cut = [lerp(a, c, x0), lerp(a, c, x)]; }, sub = (pat, ins = "sub", len = 1.7, k = 1) => put(ev, ins, pat, at(pc, 28), len, k), wander = .5 + .16 * Math.sin(k / 16 * Math.PI * 2 + s.seed % 7); if (b === 0 && k && on("k")) ctl.fx.push(["crash", 0, .5]);
  const changed = () => { let l = L; const o = mod(k >> 2, 4); if (o === 1) l = TURN.up(l); if (o === 3) l = TURN.tail(l); return l; };
  if (kind === "cold") { cut(.16, .62); acid(ev, s, L, {}); ctl.hum = Math.max(0, .8 - x * .6); }
  else if (kind === "title") { cut(.6, .7); acid(ev, s, b === 3 || last ? TURN.tail(L) : L); put(ev, "sub", "..9...9...9...9.", at(s.key, 28), 1.6, .8); }
  else if (kind === "acid") { ctl.cut = [wander, wander + .02]; acid(ev, s, changed()); if (on("b")) put(ev, "sub", "..9...9...9...9.", at(s.key, 28), 1.5, .9); if (on("p")) { ctl.cut = [lerp(.35, .8, b / 8), lerp(.35, .8, (b + 1) / 8)]; } }
  else if (kind === "climb") { cut(.3, .95); acid(ev, s, on("b") && b % 4 === 3 ? TURN.tail(L) : L); if (on("b")) { acid(ev, s, TURN.canon(L), { ins: "acid2", lo: 50, k: .7 }); ctl.cut2 = [lerp(.2, .8, x0), lerp(.2, .8, x)]; } if (on("k")) put(ev, "sub", "..8...8...8...8.", at(s.key, 28), 1.4, .9); }
  else if (kind === "reprise") { cut(.16, .8); acid(ev, s, L); if (on("b")) { acid(ev, s, TURN.canon(L), { ins: "acid2", lo: 50, k: .55 }); ctl.cut2 = [.45, .5]; put(ev, "sub", "..9...9...9...9.", at(s.key, 28), 1.5, .9); } }
  else if (kind === "half") { const w = s.wob[(k >> 1) % 4], two = w[k % 2 ? 1 : 0] && w; ctl.cut = [.42, .5]; if (on("w")) for (const [st, ln, rate] of two) ev[st].push(["wob", at(pc, 28), ln * .96, .9, 0, { rate }]); acid(ev, s, on("w") ? TURN.thin(L) : L, { lo: 50, k: on("w") ? .5 : .8, ch }); }
  else if (kind === "electro") { ctl.cut = [wander - .06, wander]; acid(ev, s, TURN.octave(L), { k: .95 }); if (on("b")) sub(s.eb, "ebass", 1.3); if (on("z") && b % 2) put(ev, "zap", "......5.....4.7.", 0, 1, .8); }
  else if (kind === "breaks") { ctl.cut = [wander - .04, wander + .04]; acid(ev, s, b & 2 ? TURN.late(L) : L, { ch, k: .85 }); if (on("b")) sub(s.bb, "sub", 2.4); }
  else if (kind === "dub") { ctl.cut = [.3 + .12 * Math.sin(k / 5), .3 + .12 * Math.sin((k + 1) / 5)]; acid(ev, s, TURN.thin(L), { k: .55, ch }); put(ev, "stab", s.stab, 0, 3, 1, 0, { notes: chord(55) }); if (on("b")) sub("9.....7...8.....", "sub", 3); ctl.echo = .55; }
  else if (kind === "trip") { ctl.cut = [.34, .4]; const h = k % 2 ? 8 : 0, slow = Array.from({ length: 16 }, (_, i) => i % 2 ? null : L[h + i / 2]).map((x, i) => x && { ...x, sl: false, n: i % 4 === 0 && SPICE.includes(x.n) ? 0 : x.n }); acid(ev, s, slow, { k: .72, ch, len: 1.3 }); if (on("b")) sub(s.tb, "sub", 3.2); if (on("p") || k % 4 === 0) ev[0].push(["ep", 0, 14, .7, 0, { notes: chord(57) }]); ctl.echo = .3; }
  else if (kind === "robot") { ctl.cut = [.36, .42]; acid(ev, s, TURN.thin(L), { k: .7 }); if (on("b")) sub("9..9..9...9.9...", "ebass", 1.2, .8); }
  else if (kind === "anthem") { cut(.35, .7); acid(ev, s, TURN.thin(L), { k: .6, ch, lo: 50 }); const c = chord(57), up = c.concat(c[0] + 12), order = [0, 2, 1, 3, 2, 1, 3, 0]; let j = k; if (on("e")) for (let i = 0; i < 16; i++) if (s.arp[i] === "x") ev[i].push(["arp", up[order[j++ % 8]] + (i > 11 && b % 2 ? 12 : 0), 1, i % 4 ? .6 : .8, 0]); if (on("b")) sub("..9...9...9...9.", "sub", 1.6, .9); }
  else if (kind === "card") { ctl.cut = [.22, .3]; acid(ev, s, TURN.thin(L), { k: .6, ch }); ctl.hum = .5; ctl.echo = .4; }
  else if (kind === "tag") { ctl.cut = [.4, .5]; acid(ev, s, L); put(ev, "sub", "..8...8...8...8.", at(s.key, 28), 1.5, .8); }
  else if (kind === "credits") { ctl.cut = [.3, .36]; if (on("a")) acid(ev, s, TURN.thin(L), { k: .55, ch }); else acid(ev, s, TURN.thin(L), { k: .34, ch }); if (on("b")) sub("9.....9...7.....", "sub", 3); ctl.echo = .35; }
  /* the layers any segment may ask for */
  if (on("l")) { const n = L.filter(x => !x.ghost).slice(0, 8), c = CHORD[ch[1]].map(v => at(pc + v, 69)); for (let i = 0; i < 4; i++) if (i % 2 === 0 || k % 2) { const w = at(s.key + n[(i + (k % 2) * 4) % n.length].n, 69), near = c.reduce((a, v) => Math.abs(v - w) < Math.abs(a - w) ? v : a, c[0]); ev[i * 4].push(["bell", i % 2 ? (SPICE.includes(mod(w - s.key, 12)) ? near : near) : near, 4, i ? .55 : .75, 0]); } }
  if (on("p") && !["dub", "trip"].includes(kind) && k % 2 === 0) ev[0].push(["pad", 0, 32, .7, 0, { notes: chord(55) }]);
  if (on("v") && k % 2 === 0) { ev[0].push(["hoover", 0, kind === "title" ? 6 : 11, .8, 0, { notes: chord(50) }]); if (kind !== "title") ev[12].push(["hoover", 0, 3, .6, 0, { notes: chord(50) }]); }
  const straight = !["half", "electro", "breaks", "trip", "dub"].includes(kind), stop = fillnow && straight && ph % 2 && q() < .6;
  if (on("k")) put(ev, kind === "half" || kind === "trip" ? "kickh" : kind === "electro" ? "kick8" : "kick", { half: s.half, electro: s.ek, breaks: s.bk, trip: s.tk, robot: D.robot }[kind] || (stop ? "9...9...9......." : D.four));
  if (kind === "half" && on("s")) { put(ev, "snare", D.halfsnare); put(ev, "clap", D.halfsnare, 0, 1, .8); if (on("h")) put(ev, "hat", b % 2 ? s.halfhat : D.halfhat[0]); }
  else if (kind === "electro") { if (on("s")) put(ev, "snare", D.electrosnare); if (on("h")) put(ev, "hat", D.electrohat); }
  else if (kind === "breaks") { if (on("s")) put(ev, "snare", s.bs); if (on("h")) put(ev, "hat", D.breakhat, 0, 1, 1.1); if (on("s")) put(ev, "ohat", "..........6....."); }
  else if (kind === "trip") { if (on("s")) put(ev, "snare", D.tripsnare, 2); if (on("h")) put(ev, "hat", s.th); }
  else if (kind === "dub") { if (on("h")) put(ev, "ohat", D.dubhat, 0, 1, .7); if (on("t")) put(ev, "rim", s.rim); }
  else { if (on("h")) put(ev, "hat", s.hat); if (on("o")) put(ev, "ohat", D.off); if (on("c")) put(ev, "clap", D.clap); if (on("s")) put(ev, "clap", D.robotsnap, 0, 1, .8); if (on("r")) put(ev, "ride", D.ride); }
  if (fillnow && on("k") && !(kind === "climb" && on("u")) && row === undefined) { const f = q() < .5 ? s.fill : pick(q, D.fill); for (let i = 8; i < 16; i++) if (f[i] !== ".") ev[i].push([q() < .5 ? "tom" : "snare", q() < .5 ? 45 : 50, 1, f[i] / 14, 0]); }
  /* the build: eight bars of roll and a rising wind; the last beat of all belongs to the line and the voice */
  if (kind === "climb" && on("u")) { roll(ev, (b + 1) / 8); if (b === 0) ctl.fx.push(["riser", 0, 1, 8]); if (b < 6) put(ev, "kick", D.four, 0, 1, .8); }
  if (kind === "cold" && ph === P - 1) { if (b >= 4) roll(ev, (b - 3) / 5, .7); if (b === 4) ctl.fx.push(["riser", 0, .7, 4]); }
  return { ev, ctl, has }; }

/* bar n of the episode: one or two decks, and what happens on top of them */
function writeBar(E, n) { const B = E.bars[n], { s, k } = B, prev = E.segs[s.i - 1], next = E.segs[s.i + 1], fx = [], decks = []; let ch = s.ch, w;
  if (s.kind === "surf") { const i = s.dials.findIndex(d => k >= d.from && k < d.from + d.bars), d = s.dials[i]; w = write(E, { ...s, bars: 1e3, changes: s.changes }, k - d.from + 8 * d.row, d.kind, d.row); ch = d.ch; if (k === d.from) w.ctl.fx = w.ctl.fx.filter(f => f[0] !== "crash"); if (k === d.from + d.bars - 1) fx.push(["burst", 14, 1]); w.dial = i; }
  else w = write(E, s, k);
  const m = { hp: [0, 0], lp: [1, 1], g: [1, 1], send: 0 }, it = prev && prev.out, io = s.out, left = s.bars - k;
  if (it && it.bars && k < it.bars) { const o = write(E, prev, prev.bars + k), x0 = k / it.bars, x1 = (k + 1) / it.bars, om = { hp: [0, 0], lp: [1, 1], g: [1, 1], send: 0 };
    if (it.type === "blend") { const half = x0 >= .5; /* the new one comes up without its bass; at the middle the bass changes hands */ m.hp = half ? [0, 0] : [.5, .5]; om.hp = half ? [.5, lerp(.5, .8, (x1 - .5) * 2)] : [0, 0]; m.g = [Math.min(1, .35 + x0 * 1.3), Math.min(1, .35 + x1 * 1.3)]; om.g = [Math.min(1, 1.65 - x0 * 1.55), Math.min(1, 1.65 - x1 * 1.55)]; }
    else { m.hp = [lerp(.62, 0, x0), lerp(.62, 0, x1)]; om.lp = [lerp(1, .12, x0), lerp(1, .12, x1)]; m.g = [Math.min(1, .5 + x0), Math.min(1, .5 + x1)]; om.g = [1 - x0 * .6, 1 - x1 * (x1 === 1 ? .95 : .6)]; }
    for (const l of o.ev) for (let i = l.length; i--;) if (l[i][0] === "crash") l.splice(i, 1); o.ctl.fx = []; decks.push({ id: prev.id, kind: prev.kind, s: prev, ...o, mix: om }); }
  if (io.type === "echo" && left === 1) { m.send = .8; for (let i = 12; i < 16; i++) w.ev[i] = w.ev[i].filter(e => e[0] === "acid" || e[0] === "stab" || e[0] === "bell"); }
  if (io.type === "static" && left === 1) fx.push(["burst", 12, 1]);
  if (io.type === "drop" && left === 1) { for (let i = 14; i < 16; i++) w.ev[i] = w.ev[i].filter(e => e[0] === "acid" || e[0] === "acid2"); }
  if (!k && it && it.type === "drop") fx.push(["boom", 0, 1]); if (!k && it && it.type !== "blend" && it.type !== "filter" && it.type !== "ramp") fx.push(["crash", 0, .7]);
  if (!next && left <= 4) m.g = [lerp(.35, 1, left / 4), lerp(.35, 1, (left - 1) / 4)];
  decks.push({ id: s.id + (w.dial === undefined ? "" : "/" + w.dial), kind: w.dial === undefined ? s.kind : s.dials[w.dial].kind, s, ...w, mix: m });
  return { n, seg: s, k, ch, bpm: B.bpm, at: B.at, decks, fx: fx.concat(w.ctl.fx), say: E.says.find(y => y.bar === n) || null }; }

const Score = { Episode, KINDS, SHAPES, CHORD, SCALE, SPICE, NAMES, TURN, FALL, LENGTH, RHYTHM, CONTOUR, far, theme, rng, mix };
if (typeof module === "object" && module.exports) module.exports = Score; else root.Score = Score;
})(typeof globalThis === "object" ? globalThis : this);
