/* words.js: from a line of text to syllables on the beat. No sound code. The text is in lines.txt and lexicon.txt.
   A syllable is {on, v, co, stress, at, len, last}: consonants, a vowel, consonants; when (in sixteenths from the start) and how long. */
(root => { "use strict";
const VOWELS = new Set("aa ae uh aw eh er ii ee uu oo ay ie oy ow oh".split(" "));
const CONS = new Set("p b t d k g f v s z sh zh th dh h m n ng l r w y ch j".split(" "));
const DIGITS = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine"];

function parseLines(text) { const G = {}; let g = null; for (let l of text.split(/\r?\n/)) { l = l.trim(); if (!l || l[0] === "#") continue; const m = l.match(/^\[(\w+)\]$/); if (m) G[g = m[1]] = G[g] || []; else if (g) G[g].push(l); } return G; }
function parseLexicon(text) { const L = {}; for (const l of text.split(/\r?\n/)) { if (!l.trim() || l[0] === "#") continue; const [w, ...p] = l.trim().split(/\s+/); L[w] = p; } return L; }

/* For a word nobody wrote down: longest match first, one stress, on the first vowel. */
const RULES = [["tion", "sh uh n"], ["igh", "ie"], ["tch", "ch"], ["ing", "ii ng"], ["sh", "sh"], ["ch", "ch"], ["th", "th"], ["ph", "f"], ["ck", "k"], ["ng", "ng"], ["qu", "k w"], ["wh", "w"], ["kn", "n"], ["wr", "r"],
  ["ee", "ee"], ["ea", "ee"], ["oo", "oo"], ["ou", "ow"], ["ow", "oh"], ["ai", "ay"], ["ay", "ay"], ["oa", "oh"], ["oi", "oy"], ["oy", "oy"], ["au", "aw"], ["aw", "aw"], ["er", "er"], ["ir", "er"], ["ur", "er"], ["ar", "aa r"], ["or", "aw r"], ["ew", "oo"], ["ey", "ee"],
  ["bb", "b"], ["dd", "d"], ["ff", "f"], ["gg", "g"], ["ll", "l"], ["mm", "m"], ["nn", "n"], ["pp", "p"], ["rr", "r"], ["ss", "s"], ["tt", "t"], ["zz", "z"],
  ["a", "ae"], ["b", "b"], ["c", "k"], ["d", "d"], ["e", "eh"], ["f", "f"], ["g", "g"], ["h", "h"], ["i", "ii"], ["j", "j"], ["k", "k"], ["l", "l"], ["m", "m"], ["n", "n"], ["o", "aa"], ["p", "p"], ["r", "r"], ["s", "s"], ["t", "t"], ["u", "uh"], ["v", "v"], ["w", "w"], ["x", "k s"], ["y", "ee"], ["z", "z"]];
const LONG = { a: "ay", e: "ee", i: "ie", o: "oh", u: "oo" };
function guess(w) { const out = []; let i = 0; while (i < w.length) { const m = w.slice(i).match(/^([aeiou])([bcdfgklmnprstvz])e(?=$|s$)/); /* a silent e makes the vowel before it long */
    if (m) { out.push(LONG[m[1]], ...(m[2] === "c" ? ["s"] : m[2] === "g" ? ["j"] : [m[2]])); i += 3; continue; }
    const r = RULES.find(([k]) => w.startsWith(k, i)); if (r) { out.push(...r[1].split(" ")); i += r[0].length; } else i++; }
  if (!out.some(p => VOWELS.has(p))) out.push("uh"); const v = out.findIndex(p => VOWELS.has(p)); out[v] += "!"; return out; }

const CLUSTER = new Set("s p,s t,s k,s m,s n,s l,s w,p r,b r,t r,d r,k r,g r,f r,th r,sh r,p l,b l,k l,g l,f l,t w,d w,k w,g w,p y,b y,k y,f y,m y,h y,v y,s t r,s p r,s k r,s p l,s k w".split(","));
/* cut a word into syllables: consonants between two vowels go with the second as far as English lets them */
function syllables(ph) { const nuc = ph.map((p, i) => VOWELS.has(p.replace("!", "")) ? i : -1).filter(i => i >= 0), out = [];
  nuc.forEach((n, k) => { const from = k ? nuc[k - 1] + 1 : 0, run = ph.slice(from, n); let cut = 0; if (k) { cut = run.length; for (let s = 0; s < run.length; s++) { const r = run.slice(s); if (r.length === 1 ? r[0] !== "ng" : CLUSTER.has(r.join(" "))) { cut = s; break; } } out[k - 1].co.push(...run.slice(0, cut)); }
    out.push({ on: run.slice(cut), v: ph[n].replace("!", ""), co: [], stress: ph[n].endsWith("!") }); });
  if (out.length) out[out.length - 1].co.push(...ph.slice(nuc[nuc.length - 1] + 1)); return out; }

/* the text as phrases of words; {number} is read digit by digit */
function read(text, lex, unknown) { return text.toLowerCase().split(/[.,?!;:]+/).map(p => p.trim()).filter(Boolean).map(p => p.split(/[^a-z0-9']+/).filter(Boolean).flatMap(w => /^\d+$/.test(w) ? [...w].map(d => DIGITS[+d]) : [w]).map(w => { w = w.replace(/'/g, ""); let ph = lex[w]; if (!ph) { if (unknown) unknown.push(w); ph = guess(w); } return { word: w, syl: syllables(ph) }; })); }

/* About how long a consonant takes, in seconds. voice.js uses the same table, so what fits here fits there. */
const TIME = { p: .085, t: .085, k: .09, b: .06, d: .055, g: .06, f: .085, s: .095, sh: .1, th: .08, h: .055, v: .055, z: .075, zh: .075, dh: .045, m: .075, n: .07, ng: .08, l: .055, r: .055, w: .055, y: .05, ch: .115, j: .09 };
const load = (l, k = 1) => l.reduce((a, c) => a + TIME[c], 0) * (l.length > 1 ? .8 : 1) * k;

/* Put a line on the grid. A stressed syllable takes about a fifth of a second and starts on an eighth; an unstressed one is shorter; a phrase
   ends long and the next starts on a beat. every: words start this many steps apart, whatever they need (a countdown). Returns {syl, steps, text}. */
function fit(text, bpm, lex, { every = 0, slow = 1, unknown } = {}) { const s = 15 / bpm, out = []; let at = 0; const phrases = read(text, lex, unknown);
  phrases.forEach((ph, pi) => { if (out.length) { const e = out[out.length - 1]; at = Math.ceil((e.at + e.len + 1) / 4) * 4; } const flat = ph.flatMap(w => w.syl.map((y, i) => ({ ...y, first: i === 0, word: w.word })));
    flat.forEach((y, i) => { const next = flat[i + 1], end = !next, need = load(y.co) + (next ? load(next.on) : 0) + (y.stress ? .1 : .06), want = (y.stress ? .2 : .13) * slow;
      if (every && y.first) at = Math.ceil(at / every) * every; else if (y.stress && at % 2) { const e = out[out.length - 1]; if (e && !e.last) e.len++; at++; }
      let len = Math.max(1, Math.round(want / s), Math.ceil(need / s - .15)); if (end) len = Math.max(len + 1, Math.round(.3 * slow / s)); out.push({ on: y.on, v: y.v, co: y.co, stress: y.stress, word: y.first ? y.word : "", at, len, last: end }); at += len; }); });
  const e = out[out.length - 1]; return { text, syl: out, steps: e ? e.at + e.len : 0 }; }
const Words = { VOWELS, CONS, TIME, load, parseLines, parseLexicon, read, syllables, guess, fit };
if (typeof module === "object" && module.exports) module.exports = Words; else root.Words = Words;
})(typeof globalThis === "object" ? globalThis : this);
