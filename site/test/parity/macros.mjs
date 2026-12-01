// macros.mjs: does the page's engine play a program's `macro` lines and its `sing` line as the server's render does?
//
//   node site/test/parity/macros.mjs [--beatscript PATH] [--program FILE] [--out DIR]
//
// The program (default repros/29-macros-sing.beatscript: a filter sweep, a stutter, a pump, a riser and a tape stop, each on its
// own bars, over a groove whose deck B sings) is rendered three ways on each side: as written, without its `macro` lines and
// without its `sing` line. stream = `beatscript render` (what /api/render serves, `listen`, the stems); engine = web/parity.html
// in headless Chrome (js/engine.js + js/engine-calls.js + the djweb wasm, harness.mjs). Then, with analyze.mjs's bar measures:
//
//   heard     every macro's bars differ from the same bars without the macros, on BOTH sides (log-mel distance over
//             HEARD_MEL dB, or loudness over HEARD_LU), and the bars before the first macro do not; the sung line is heard
//             on both sides the same way
//   parity    on each macro's bars the engine is within the render-parity level gate of the stream (|dLUFS| <= LUFS_TOL,
//             log-mel <= MEL_TOL dB), and the size of each macro's effect agrees (the engine's mel effect within
//             EFFECT_TOL dB of the stream's)
//
// Prints a table and writes <out>/macros.json. Exit 1 when a check fails; SKIP (exit 0) without the wasm, Chrome or beatscript.
// Runs on a build host (workbit, gir), never on valoper. One engine call on every host makes it pass: djrust `Engine::fire_effect`
// (the `effects` live op the page sends, djhost fx_view::fire in the render, the phone's `effects` noun).
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { compare } from './analyze.mjs';
import { findBeatscriptCli, int16, missing, start } from './harness.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const argv = process.argv.slice(2);
const opt = (name, dflt) => { const i = argv.indexOf(name); return i >= 0 ? argv[i + 1] : dflt; };
const SR = 48000;
const BEATSCRIPT_CLI = findBeatscriptCli(opt('--beatscript'));
const FILE = path.resolve(opt('--program', path.join(here, 'repros', '29-macros-sing.beatscript')));
const OUT = path.resolve(opt('--out', path.join(here, 'out-macros')));
// heard: the bars before the first macro are the same to the sample with and without the macros (0 dB, 0 LU), so a bar
// half a dB away is the macro's; a pump on a held pad moves the bar's loudness by about 0.9 LU (its steps by 5 dB)
const HEARD_MEL = 0.5, HEARD_LU = 0.5, LUFS_TOL = 1.5, MEL_TOL = 3.0, EFFECT_TOL = 3.0;
/** A program's macros, from its `at bar N: macro ID on DECK [over M bars]` lines: [id, first bar it is heard on, counted from 1 as analyze.mjs
 * counts them, bars]. `at bar N` is 0-based (docs/BEATSCRIPT.md: `at bar 1` is the first bar after the start), so its bar here is N + 1. */
function macrosOf(text) {
    const out = [];
    for (const l of text.split('\n')) {
        const m = /^at bar (\d+):\s*(?:control:\s*)?macro\s+([\w-]+)\s+on\s+\w+(?:\s+over\s+(\d+)\s+bars?)?/.exec(l.trim());
        if (m) out.push([m[2], Number(m[1]) + 1, Number(m[3] || 1)]);
    }
    return out;
}

const why = missing(BEATSCRIPT_CLI);
if (why) { console.log(`SKIP macros.mjs: ${why}`); process.exit(0); }

const text = fs.readFileSync(FILE, 'utf8');
const without = (what) => text.split('\n').filter((l) => !l.includes(what)).join('\n');
const programs = { full: text, plain: without('macro '), unsung: without(' sing ') };
const MACROS = macrosOf(text);

function stream(t) {
    return new Promise((resolve, reject) => {
        const p = spawn(BEATSCRIPT_CLI, ['render', '--sr', String(SR), '--format', 's16le', '--max-bars', '512', '-'], { stdio: ['pipe', 'pipe', 'pipe'] });
        const out = [], err = [];
        p.stdout.on('data', (d) => out.push(d));
        p.stderr.on('data', (d) => err.push(d));
        p.on('close', (code) => {
            const events = Buffer.concat(err).toString().split('\n').filter(Boolean).map((l) => { try { return JSON.parse(l); } catch { return {}; } });
            const st = events.find((e) => e.event === 'start');
            if (code !== 0 || !st) reject(new Error(`beatscript render: ${Buffer.concat(err)}`));
            else resolve({ pcm: Buffer.concat(out), bars: st.bars, seconds: st.seconds });
        });
        p.stdin.end(t);
    });
}

const S = {};
for (const [k, t] of Object.entries(programs)) S[k] = await stream(t);
const bars = S.full.bars;
const h = await start();
const E = {};
try {
    for (const [k, t] of Object.entries(programs)) {
        const r = await h.render({ program: t, name: `macros-${k}`, seconds: S[k].seconds + 1.5, sampleRate: SR });
        if (!r.ok) throw new Error(`engine ${k}: ${r.error}`);
        E[k] = { pcm: r.pcm, ignored: r.ignored, warns: r.warns, calls: r.calls };
    }
} finally {
    await h.close();
}

const bpm = Number((/^tempo\s+(\d+(?:\.\d+)?)/m.exec(text) || [])[1] || 120);
const cmp = (a, b) => compare(int16(a), int16(b), { sr: SR, bpm, bars });
// a bar's distance: log-mel and |dLUFS| (a bar silent on one side only is as far as a bar can be)
const dist = (r) => ({ mel: r.mel || 0, lu: Number.isFinite(r.dLufs) ? Math.abs(r.dLufs) : 99 });
const byBar = (c) => new Map(c.bars.map((r) => [r.bar, dist(r)]));
const effS = byBar(cmp(S.plain.pcm, S.full.pcm)), effE = byBar(cmp(E.plain.pcm, E.full.pcm));
const singS = byBar(cmp(S.unsung.pcm, S.full.pcm)), singE = byBar(cmp(E.unsung.pcm, E.full.pcm));
const par = byBar(cmp(S.full.pcm, E.full.pcm));
const heardIn = (m, from, n) => { let best = { mel: 0, lu: 0 }; for (let b = from; b < from + n; b++) { const d = m.get(b); if (d) best = { mel: Math.max(best.mel, d.mel), lu: Math.max(best.lu, d.lu) }; } return best; };
const isHeard = (d) => d.mel > HEARD_MEL || d.lu > HEARD_LU;

if (process.env.MACROS_DEBUG) {
    for (const [n, c] of [['stream full-plain', cmp(S.plain.pcm, S.full.pcm)], ['engine full-plain', cmp(E.plain.pcm, E.full.pcm)], ['engine-stream full', cmp(S.full.pcm, E.full.pcm)], ['engine-stream plain', cmp(S.plain.pcm, E.plain.pcm)]]) {
        console.log(n, 'offset', c.offsetMs, c.bars.map((r) => `${r.bar}:${r.lufs_s}/${r.lufs_e} mel ${r.mel}`).join(' | '));
    }
}
const failures = [];
const rows = [];
const first = Math.min(...MACROS.map((m) => m[1]));
for (let b = 1; b < first; b++) {
    for (const [side, m] of [['stream', effS], ['engine', effE]]) {
        const d = m.get(b);
        if (d && isHeard(d)) failures.push(`bar ${b} has no macro, but the ${side} differs without them: mel ${d.mel} dB, ${d.lu} LU`);
    }
}
for (const [id, from, n] of MACROS) {
    const s = heardIn(effS, from, n), e = heardIn(effE, from, n), p = heardIn(par, from, n);
    const row = { macro: id, bars: `${from}..${from + n - 1}`, streamMel: s.mel, streamLU: s.lu, engineMel: e.mel, engineLU: e.lu, parityMel: p.mel, parityLU: p.lu };
    rows.push(row);
    if (!isHeard(s)) failures.push(`macro ${id}: not heard in the stream (mel ${s.mel} dB, ${s.lu} LU)`);
    if (!isHeard(e)) failures.push(`macro ${id}: not heard in the engine (mel ${e.mel} dB, ${e.lu} LU)`);
    if (p.mel > MEL_TOL || p.lu > LUFS_TOL) failures.push(`macro ${id}: the engine is off the stream on its bars (mel ${p.mel} dB, ${p.lu} LU)`);
    if (Math.abs(e.mel - s.mel) > EFFECT_TOL) failures.push(`macro ${id}: its effect is ${e.mel} dB in the engine and ${s.mel} dB in the stream`);
}
const sungS = heardIn(singS, 1, bars), sungE = heardIn(singE, 1, bars);
rows.push({ macro: 'sing', bars: `1..${bars}`, streamMel: sungS.mel, streamLU: sungS.lu, engineMel: sungE.mel, engineLU: sungE.lu });
if (!isHeard(sungS)) failures.push(`the sung line is not heard in the stream (mel ${sungS.mel} dB)`);
if (!isHeard(sungE)) failures.push(`the sung line is not heard in the engine (mel ${sungE.mel} dB)`);
const ignored = [...new Set(E.full.ignored || [])];
if (ignored.some((x) => /macro|effects/.test(x))) failures.push(`the engine ignored: ${ignored.join('; ')}`);

console.log('| macro | bars | stream effect mel dB / LU | engine effect mel dB / LU | engine vs stream mel dB / LU |');
console.log('|---|---|---|---|---|');
for (const r of rows) console.log(`| ${r.macro} | ${r.bars} | ${r.streamMel} / ${r.streamLU} | ${r.engineMel} / ${r.engineLU} | ${r.parityMel ?? '-'} / ${r.parityLU ?? '-'} |`);
fs.mkdirSync(OUT, { recursive: true });
fs.writeFileSync(path.join(OUT, 'macros.json'), JSON.stringify({ program: path.relative(here, FILE), thresholds: { HEARD_MEL, HEARD_LU, LUFS_TOL, MEL_TOL, EFFECT_TOL }, rows, ignored, warns: E.full.warns, failures }, null, 1));
if (failures.length) { for (const f of failures) console.log(`FAIL ${f}`); process.exit(1); }
console.log(`macros.mjs: ${MACROS.length} macros and the sung line heard on both sides, the engine within the gate of the stream`);
