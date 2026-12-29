// duck.mjs: does a `duck` pump on the page as it does in the server's render?
//
//   node site/test/parity/duck.mjs [--beatscript PATH] [--program FILE] [--no-chrome]
//
// A bar's loudness hardly moves under a pump (repros/21-duck passed the level gate while the page had none), so this looks at each
// beat. The program (default repros/39-duck-sections.beatscript: deck B's held note is all that is heard) is rendered with its `duck`
// lines and without them, three ways:
//   stream   `beatscript render`: what /api/render serves and `listen` hears, the booth's engine
//   engine   web/parity.html in headless Chrome: the live path (js/engine.js, js/engine-worklet.js and the module)
//   render   js/render.js in Node: the page's render-first path (the same engine and worklet on a clock of its own)
// Each beat's dip is the level with the duck over the level without it, 5 to 30 ms after the beat (the pump is down) and 350 to
// 450 ms after it (it is back). Both must be within TOL dB of the stream's on every beat, but those the program names itself
// (`# late: 24 33`, with why: a known gap, printed), and the stream itself must dip (or the test would pass on silence). Exit 1 when a check fails; SKIP (exit 0) without the module, Chrome or beatscript.
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { findBeatscriptCli, missing, site, start, WASM_DIR, wasmDir } from './harness.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const argv = process.argv.slice(2);
const opt = (name, dflt) => { const i = argv.indexOf(name); return i >= 0 ? argv[i + 1] : dflt; };
const SR = 48000;
const TOL = 1.0;
const cli = findBeatscriptCli(opt('--beatscript'));
const why = missing(cli);
if (why) { console.log(`SKIP duck.mjs: ${why}`); process.exit(0); }

const text = fs.readFileSync(path.resolve(opt('--program', path.join(here, 'repros', '39-duck-sections.beatscript'))), 'utf8');
const plain = text.split('\n').filter((l) => !/^\s*duck /.test(l)).join('\n');
const bpm = Number((/^tempo\s+(\d+(?:\.\d+)?)/m.exec(text) || [])[1] || 120);
const beat = 60 / bpm;
const LATE = new Set(((/^# late: ([\d ]+)/m.exec(text) || [])[1] || '').split(' ').filter(Boolean).map(Number));

/** Interleaved s16 as mono floats from the first sound on. */
function mono(buf) {
    const n = Math.floor(buf.length / 4);
    const x = new Float32Array(n);
    for (let i = 0; i < n; i++) x[i] = (buf.readInt16LE(i * 4) + buf.readInt16LE(i * 4 + 2)) / 65536;
    const first = x.findIndex((v) => Math.abs(v) > 0.001);
    return x.subarray(Math.max(0, first));
}
const level = (x, from, to) => {
    let s = 0;
    const [a, b] = [Math.round(from * SR), Math.min(x.length, Math.round(to * SR))];
    for (let i = a; i < b; i++) s += x[i] * x[i];
    return b > a ? 10 * Math.log10(s / (b - a) + 1e-12) : -120;
};
/** Per beat {down, back} in dB, or null where nothing plays. */
const dips = (x, dry, beats) => Array.from({ length: beats }, (_, k) => (level(dry, k * beat + 0.35, k * beat + 0.45) < -60 ? null : {
    down: level(x, k * beat + 0.005, k * beat + 0.03) - level(dry, k * beat + 0.005, k * beat + 0.03),
    back: level(x, k * beat + 0.35, k * beat + 0.45) - level(dry, k * beat + 0.35, k * beat + 0.45),
}));

function stream(t) {
    const r = spawnSync(cli, ['render', '--sr', String(SR), '--format', 's16le', '-'], { input: t, maxBuffer: 1 << 30 });
    if (r.status !== 0) throw new Error(`beatscript render: ${r.stderr}`);
    return r.stdout;
}
const S = { with: stream(text), without: stream(plain) };
const seconds = S.with.length / 4 / SR;
const beats = Math.round(seconds / beat);
const sides = { stream: S };

const { renderProgram } = await import(pathToFileURL(path.join(site, 'web', 'js', 'render.js')).href);
const { pcm16 } = await import(pathToFileURL(path.join(site, 'web', 'js', 'render-model.js')).href);
if (!WASM_DIR) {
    const module = await WebAssembly.compile(fs.readFileSync(path.join(wasmDir(), 'beatscript_bg.wasm')));
    const one = async (t) => { const r = await renderProgram({ module, text: t, sampleRate: SR }); const p = pcm16(r.left, r.right); return Buffer.from(p.buffer, p.byteOffset, p.byteLength); };
    sides.render = { with: await one(text), without: await one(plain) };
} else console.log('# render: skipped (js/render.js reads site/web/wasm, not PARITY_WASM_DIR)');

if (!argv.includes('--no-chrome')) {
    const h = await start();
    try {
        sides.engine = {};
        for (const [k, t] of [['with', text], ['without', plain]]) {
            const r = await h.render({ program: t, name: `duck-${k}`, seconds: seconds + 1.5, sampleRate: SR });
            if (!r.ok) throw new Error(`engine ${k}: ${r.error}`);
            if (r.ignored && r.ignored.length) console.log(`# engine ${k} ignored: ${JSON.stringify(r.ignored)}`);
            sides.engine[k] = r.pcm;
        }
    } finally {
        await h.close();
    }
}

const D = Object.fromEntries(Object.entries(sides).map(([k, v]) => [k, dips(mono(v.with), mono(v.without), beats)]));
const fmt = (d) => (d ? `${d.down.toFixed(1).padStart(6)} ${d.back.toFixed(1).padStart(5)}` : '     -     -');
console.log(`beat  ${Object.keys(D).map((k) => k.padEnd(12)).join('  ')}   (dB down after the beat, and back before the next)`);
for (let k = 0; k < beats; k++) console.log(`${String(k).padStart(4)}  ${Object.values(D).map((d) => fmt(d[k])).join('  ')}`);

const failures = [];
const check = (ok, what) => { console.log(`${ok ? 'ok' : 'FAIL'} - ${what}`); if (!ok) failures.push(what); };
const ducked = D.stream.filter((d) => d && d.down < -6).length;
check(ducked >= 6, `the stream's deck B goes down on ${ducked} beats`);
for (const k of Object.keys(D).filter((x) => x !== 'stream')) {
    const off = D.stream.map((s, i) => [i, s, D[k][i]]).filter(([, s, d]) => (!s !== !d) || (s && (Math.abs(s.down - d.down) > TOL || Math.abs(s.back - d.back) > TOL))).filter(([i, s, d]) => !(LATE.has(i) && s && d && (console.log(`# ${k}: beat ${i} is known to differ: ${fmt(s)} / ${fmt(d)}`), true)));
    check(!off.length, `${k}: every ${LATE.size ? 'other ' : ''}beat is within ${TOL} dB of the stream's${off.length ? `, but ${off.map(([i, s, d]) => `beat ${i}: ${fmt(s)} / ${fmt(d)}`).join('; ')}` : ''}`);
}
process.exit(failures.length ? 1 : 0);
