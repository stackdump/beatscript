/* voice.js: the robot. A formant synthesizer made from arithmetic: a buzz at the pitch of the note goes through five resonances in a row
   (the mouth), hiss goes through two beside them (the teeth and the lips). No recording, no model. One pure function from syllables to
   samples; it runs in node too. The formant tables are averages of the kind found in any phonetics textbook, set by hand. */
(root => { "use strict";
const Words = typeof require === "function" ? require("./words.js") : root.Words, TIME = Words.TIME;
const SR = 22050;
/* vowels: the first three resonances, in Hz; two rows: from, to */
const V = { ee: [[280, 2250, 2950]], ii: [[400, 1950, 2550]], eh: [[560, 1800, 2520]], ae: [[700, 1700, 2450]], aa: [[740, 1120, 2480]], aw: [[570, 860, 2450]], uu: [[450, 1060, 2280]], oo: [[310, 920, 2250]], uh: [[620, 1210, 2420]], er: [[470, 1330, 1680]],
  ay: [[500, 1880, 2520], [320, 2180, 2800]], ie: [[740, 1220, 2500], [360, 2060, 2650]], oy: [[540, 860, 2420], [360, 2000, 2600]], ow: [[740, 1260, 2480], [400, 920, 2300]], oh: [[540, 980, 2400], [380, 820, 2280]] };
/* consonants. f: resonances (0 = those of the vowel beside it); av voice, ah breath, af hiss; n: hiss as [centre, width, level] twice; stop: closed, then a burst */
const C = {
  m: { f: [270, 1000, 2200], av: 1.1, nasal: 1 }, n: { f: [270, 1650, 2600], av: 1.1, nasal: 1 }, ng: { f: [270, 2050, 2650], av: 1.1, nasal: 1 },
  l: { f: [350, 1100, 2750], av: .62 }, r: { f: [330, 1180, 1580], av: .62 }, w: { f: [300, 640, 2200], av: .6 }, y: { f: [270, 2250, 3000], av: .6 },
  h: { f: [0, 0, 0], ah: .5 },
  s: { f: [320, 1750, 2650], af: .62, n: [[6200, 2600, 1], [8200, 2600, .8]] }, z: { f: [280, 1750, 2650], av: .32, af: .36, n: [[6200, 2600, 1], [8200, 2600, .7]] },
  sh: { f: [320, 1900, 2600], af: .6, n: [[2700, 900, 1], [4600, 1800, .7]] }, zh: { f: [280, 1900, 2600], av: .32, af: .36, n: [[2700, 900, 1], [4600, 1800, .6]] },
  f: { f: [320, 1000, 2250], af: .3, n: [[1500, 1800, .5], [7200, 4500, 1]] }, v: { f: [280, 1000, 2250], av: .4, af: .13, n: [[1500, 1800, .5], [7200, 4500, 1]] },
  th: { f: [320, 1350, 2550], af: .27, n: [[1700, 1500, .4], [6600, 4200, 1]] }, dh: { f: [280, 1350, 2550], av: .42, af: .08, n: [[1700, 1500, .4], [6600, 4200, 1]] },
  p: { f: [300, 850, 2200], stop: [.012, .03], af: .55, n: [[900, 900, 1], [2400, 2500, .35]], ah: .4 }, b: { f: [260, 850, 2200], stop: [.01, .004], av: .16, af: .4, n: [[800, 800, 1], [2200, 2200, .3]] },
  t: { f: [300, 1780, 2700], stop: [.018, .034], af: .75, n: [[4300, 2000, 1], [6800, 2600, .7]], ah: .4 }, d: { f: [260, 1780, 2700], stop: [.014, .005], av: .16, af: .5, n: [[3900, 2000, 1], [6400, 2600, .5]] },
  k: { f: [300, 0, 0], stop: [.022, .036], af: .75, n: [[0, 700, 1], [4200, 1800, .25]], ah: .42, back: 1 }, g: { f: [260, 0, 0], stop: [.018, .006], av: .16, af: .55, n: [[0, 700, 1], [4000, 1800, .2]], back: 1 },
  ch: { f: [300, 1900, 2650], stop: [.07, .01], af: .66, n: [[2700, 1000, 1], [4600, 1900, .7]], ah: .2 }, j: { f: [260, 1900, 2650], stop: [.05, .004], av: .18, af: .5, n: [[2700, 1000, 1], [4600, 1900, .6]] } };

const T = { vow: .03, nas: .12, b1: 130, b2: 500, b3: 500 }; /* how fast the mouth moves; how dull a nasal is */
const noise = a => () => { a ^= a << 13; a ^= a >>> 17; a ^= a << 5; return a / 2147483648; };

/* syl: [{on, v, co, t, d, hz: [..]}] in seconds; t is where the VOWEL starts, so vowels, not consonants, land on the beat.
   Returns {data, lead}: play data at (time of the line - lead). */
function speak(syl, { size = 1, seed = 1 } = {}) {
  /* 1. every sound gets a start and an end */
  const ph = [], first = syl[0], dur = (c, one) => TIME[c] * (one ? 1 : .8), sum = a => a.reduce((p, q) => p + q, 0), lead = sum(first.on.map(c => dur(c, first.on.length === 1))) + .03; let end = 0, joined = false;
  syl.forEach((y, i) => { const nx = syl[i + 1], stop = y.t + y.d, join = !!nx && nx.t - stop < .02, room = join ? nx.t : stop, tail = y.co.map(c => dur(c, y.co.length === 1)), head = join ? nx.on.map(c => dur(c, nx.on.length === 1)) : [];
    /* squeeze the consonants when the note is too short for them */
    const have = room - y.t - .055, k = Math.min(1, Math.max(.45, have / (sum(tail) + sum(head) || 1)));
    if (!joined) { let t = y.t - sum(y.on.map(c => dur(c, y.on.length === 1))); y.on.forEach(c => { const d = dur(c, y.on.length === 1); ph.push({ c, a: t, b: t + d, y }); t += d; }); }
    let t = room - (sum(tail) + sum(head)) * k; ph.push({ v: y.v, a: y.t, b: t, y }); tail.forEach((d, j) => { ph.push({ c: y.co[j], a: t, b: t + d * k, y, coda: 1 }); t += d * k; });
    if (join) nx.on.forEach((c, j) => { ph.push({ c, a: t, b: t + head[j] * k, y: nx }); t += head[j] * k; }); joined = join; end = Math.max(end, t); });
  const N = Math.ceil((lead + end + .06) * SR), H = 110, F = Math.ceil(N / H) + 1, tr = Array.from({ length: 11 }, () => new Float32Array(F)), lv = [new Float32Array(F), new Float32Array(F)]; /* a frame is 5 ms: f1 f2 f3 av ah af nasal, hiss centre and width twice */
  /* 2. the resonances glide from sound to sound */
  const keys = [], targets = p => { const v = V[p.y.v]; if (p.v) return v; const nb = p.coda ? v[v.length - 1] : v[0], c = C[p.c]; if (c.back) { const f2 = nb[1] > 1500 ? 2150 : Math.max(1000, nb[1] * 1.12); return [[c.f[0], f2, f2 + 420]]; } return [c.f.map((x, i) => x || nb[i])]; };
  ph.forEach(p => { const t = targets(p), d = p.b - p.a, e = p.v ? Math.min(T.vow, d * .33) : d * (C[p.c].nasal ? T.nas : .3); p.f = t[0]; keys.push([p.a + e, t[0]]); if (t[1]) keys.push([p.a + d * .35, t[0]], [p.b - Math.min(.03, d * .2), t[1]]); else keys.push([p.b - e, t[0]]); });
  keys.sort((a, b) => a[0] - b[0]); let ki = 0;
  for (let i = 0; i < F; i++) { const t = i * H / SR - lead; while (ki < keys.length - 1 && keys[ki + 1][0] <= t) ki++; const a = keys[ki], b = keys[Math.min(ki + 1, keys.length - 1)], x = b[0] > a[0] ? Math.min(1, Math.max(0, (t - a[0]) / (b[0] - a[0]))) : 0; for (let j = 0; j < 3; j++) tr[j][i] = (a[1][j] + (b[1][j] - a[1][j]) * x) * size; }
  /* 3. how loud the buzz, the breath and the hiss are */
  for (const p of ph) { const c = p.v ? null : C[p.c], i0 = Math.max(0, Math.round((p.a + lead) * SR / H)), i1 = Math.min(F, Math.round((p.b + lead) * SR / H)); for (let i = i0; i < i1; i++) {
      if (!c) { tr[3][i] = p.y.stress === false ? .82 : 1; continue; } const left = (i1 - i) * H / SR, st = c.stop; let on = 1; if (st) on = left <= st[1] ? 2 : left <= st[0] + st[1] ? 1 : 0;
      tr[6][i] = c.nasal ? 1 : 0; tr[3][i] = st && on === 2 && c.av ? .5 : c.av || 0; if (c.ah && (!st || on === 2)) tr[4][i] = c.ah; if (c.af && on === 1) tr[5][i] = c.af;
      if (c.n) for (let k = 0; k < 2; k++) { tr[7 + 2 * k][i] = c.n[k][0] || p.f[1]; tr[8 + 2 * k][i] = c.n[k][1]; lv[k][i] = c.n[k][2]; } } }
  /* 4. sound */
  const out = new Float32Array(N), R = noise(seed * 7919 + 13), res = () => ({ a: 0, b: 0, c: 0, y1: 0, y2: 0 }), set = (r, f, w) => { const q = Math.exp(-Math.PI * w / SR); r.c = -q * q; r.b = 2 * q * Math.cos(2 * Math.PI * Math.min(f, SR * .47) / SR); r.a = 1 - r.b - r.c; }, go = (r, x) => { const y = r.a * x + r.b * r.y1 + r.c * r.y2; r.y2 = r.y1; r.y1 = y; return y; };
  const c = [res(), res(), res(), res(), res()], z = [res(), res()], phase = [0, .37, .71, .13], zg = [0, 0]; set(c[3], 3400 * size, 260); set(c[4], 4600 * size, 380);
  /* the hiss filters are set for unit gain at their centre, not at zero */
  const band = (k, f, w) => { set(z[k], f, w); const q = Math.exp(-Math.PI * w / SR); zg[k] = (1 - q * q) / (z[k].a || 1); };
  let av = 0, ah = 0, af = 0, si = 0, px = 0; const sm = 1 - Math.exp(-1 / (SR * .004)), fast = 1 - Math.exp(-1 / (SR * .0012));
  for (let n = 0; n < N; n++) { const i = n / H | 0; if (n % 22 === 0) { const x = (n % H) / H, j = Math.min(F - 1, i + 1), at = k => tr[k][i] + (tr[k][j] - tr[k][i]) * x, ns = tr[6][i]; set(c[0], at(0), ns ? T.b1 : 85); set(c[1], at(1), ns ? T.b2 : 115); set(c[2], at(2), ns ? T.b3 : 170); for (let k = 0; k < 2; k++) if (tr[7 + 2 * k][i]) band(k, tr[7 + 2 * k][i], tr[8 + 2 * k][i]); const t = n / SR - lead; while (si < syl.length - 1 && t >= syl[si + 1].t - .03) si++; }
    /* the buzz: a sawtooth for each pitch, with its corner rounded off so that it does not alias. The pitch steps, it never glides: a machine. */
    const hz = syl[si].hz; let b = 0; for (let k = 0; k < hz.length; k++) { const d = hz[k] / SR; let p = phase[k] += d; if (p >= 1) p = phase[k] -= 1; let s = 2 * p - 1; if (p < d) { const u = p / d; s -= u + u - u * u - 1; } else if (p > 1 - d) { const u = (p - 1) / d; s -= u * u + u + u + 1; } b -= s; } b /= Math.sqrt(hz.length);
    av += sm * (tr[3][i] - av); ah += sm * (tr[4][i] - ah); af += (tr[5][i] > af ? fast : sm) * (tr[5][i] - af);
    const w = R(); let x = b * av + w * ah * .7; for (let k = 0; k < 5; k++) x = go(c[k], x);
    /* a little lift at the top, so that a mouth this dark can still be understood */
    const y = x + 1.4 * (x - px); px = x; let h = 0; if (af > .002) for (let k = 0; k < 2; k++) h += go(z[k], w) * zg[k] * lv[k][i];
    out[n] = y * .5 + h * af * HISS; }
  /* 5. one level for every line, and nothing sticks out */
  let e = 0, m = 0; for (const v of out) if (Math.abs(v) > .01) { e += v * v; m++; } const g = .16 / Math.sqrt(e / (m || 1) + 1e-9); for (let n = 0; n < N; n++) { const v = out[n] * g; out[n] = Math.tanh(v * 1.5) / 1.5 * Math.min(1, n / 60, (N - n) / 200); }
  return { data: out, lead, sr: SR }; }
const HISS = 1;
const Voice = { speak, SR, V, C, T };
if (typeof module === "object" && module.exports) module.exports = Voice; else root.Voice = Voice;
})(typeof globalThis === "object" ? globalThis : this);
