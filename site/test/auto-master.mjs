// The auto master in the browser's engine (docs/beatscript/auto-master.md), in Node, on the real module: the page's own render
// (js/render.js, the code the editor, the player and an embed render with) of three programs, with it and without.
//
//   BEATSCRIPT_WASM=<dir> BEATSCRIPT_BIN=<beatscript> node site/test/auto-master.mjs     (skips without the module)
//
// Checks, per program: the same PCM every time; the listener's switch and `master: auto off` give the same samples, unlike the
// mastered ones; the samples stay under the -1 dBTP ceiling; and, with BEATSCRIPT_BIN, the server's render (`beatscript render`)
// is as loud as the page's, with the auto master and without, within 0.1 dB.

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import crypto from 'node:crypto';
import { spawnSync } from 'node:child_process';
import { fileURLToPath, pathToFileURL } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const web = path.join(here, '..', 'web');
const wasm = process.env.BEATSCRIPT_WASM || path.join(web, 'wasm');
if (!fs.existsSync(path.join(wasm, 'beatscript_bg.wasm'))) {
  console.log(`# skip: no ${wasm}/beatscript_bg.wasm (scripts/build-web-wasm.sh ${wasm})`);
  process.exit(0);
}
const bin = process.env.BEATSCRIPT_BIN || '';
const root = fs.mkdtempSync(path.join(os.tmpdir(), 'beatscript-auto-master-'));
fs.cpSync(path.join(web, 'js'), path.join(root, 'js'), { recursive: true });
fs.mkdirSync(path.join(root, 'wasm'));
for (const f of ['beatscript.js', 'beatscript_bg.wasm']) fs.copyFileSync(path.join(wasm, f), path.join(root, 'wasm', f));

const failures = [];
const check = (ok, what) => { console.log(`${ok ? 'ok' : 'FAIL'} - ${what}`); if (!ok) failures.push(what); };
const module = await WebAssembly.compile(fs.readFileSync(path.join(wasm, 'beatscript_bg.wasm')));
const { renderProgram } = await import(pathToFileURL(path.join(root, 'js', 'render.js')).href);
const glue = await import(pathToFileURL(path.join(root, 'wasm', 'beatscript.js')).href);
glue.initSync({ module });

const SR = 44100;
const f32 = (r) => [r.left, r.right];
const sha = ([l, r]) => crypto.createHash('sha256').update(Buffer.from(l.buffer, l.byteOffset, l.byteLength)).update(Buffer.from(r.buffer, r.byteOffset, r.byteLength)).digest('hex').slice(0, 16);
const db = (x) => 20 * Math.log10(x);
const rms = ([l, r]) => { let s = 0; for (let i = 0; i < l.length; i++) s += l[i] * l[i] + r[i] * r[i]; return db(Math.sqrt(s / (2 * l.length))); };
const peak = ([l, r]) => { let p = 0; for (let i = 0; i < l.length; i++) p = Math.max(p, Math.abs(l[i]), Math.abs(r[i])); return db(p); };

const page = async (text, autoMaster = true) => f32(await renderProgram({ module, text, sampleRate: SR, autoMaster }));
/** The server's render of `text`: `beatscript render`, s16le stereo. */
function server(text, master = true) {
  const r = spawnSync(bin, ['render', '--sr', String(SR), ...(master ? [] : ['--no-auto-master'])], { input: text, maxBuffer: 1 << 30 });
  if (r.status !== 0) throw new Error(`beatscript render: ${r.stderr.toString().slice(-400)}`);
  const n = r.stdout.length >> 2;
  const out = [new Float32Array(n), new Float32Array(n)];
  for (let i = 0; i < n; i++) { out[0][i] = r.stdout.readInt16LE(4 * i) / 32768; out[1][i] = r.stdout.readInt16LE(4 * i + 2) / 32768; }
  return out;
}

const gen = JSON.parse(glue.beatscript_generate(JSON.stringify({ genre: 'acid', seed: '42', length: 'short' })));
const PROGRAMS = [
  ['a quiet hand-written loop', 'tempo 124\nkey am\ndeck A: kick x ~ ~ ~ x ~ ~ ~ vel=60 | hihat ~ ~ x ~ vel=40\ndeck B: bass a1 ~ a1 ~ c2 ~ a1 ~ vel=60\ndeck A: level 0.4\ndeck B: level 0.4\nend at bar 8\n'],
  ['a loud one', 'tempo 128\nkey am\ndeck A: kick x! ~ ~ ~ x! ~ ~ ~ vel=127 | clap ~ ~ ~ ~ x ~ ~ ~ vel=127\ndeck B: bass a1 ~ a1 ~ a1 ~ a1 ~ vel=127 inst=sub-bass | harmony chord(am) vel=110\nmaster: level 1\nend at bar 8\n'],
  ['a generated track', gen.text],
];
for (const [name, text] of PROGRAMS) {
  const off = text.replace(/^(tempo .*\n)/m, '$1master: auto off\n').replace(/^master: auto (?!off).*\n/m, '');
  const [on, again, plain, written] = [await page(text), await page(text), await page(text, false), await page(off)];
  check(rms(on) > -40, `${name}: it is not silent (${rms(on).toFixed(1)} dB)`);
  check(sha(on) === sha(again), `${name}: the same samples again (${sha(on)})`);
  check(sha(on) !== sha(plain), `${name}: the auto master is heard (${rms(plain).toFixed(2)} -> ${rms(on).toFixed(2)} dB RMS)`);
  check(sha(plain) === sha(written), `${name}: the listener's switch and \`master: auto off\` are the same sound`);
  check(peak(on) <= -0.99, `${name}: the samples stay under -1 dB (${peak(on).toFixed(2)})`);
  if (!bin) continue;
  const [s, sp] = [server(text), server(text, false)];
  check(Math.abs(rms(s) - rms(on)) < 0.1, `${name}: the server's render is as loud as the page's (${rms(s).toFixed(2)} and ${rms(on).toFixed(2)} dB)`);
  check(Math.abs(rms(sp) - rms(plain)) < 0.1, `${name}: and without the auto master (${rms(sp).toFixed(2)} and ${rms(plain).toFixed(2)} dB)`);
}
fs.rmSync(root, { recursive: true, force: true });
console.log(failures.length ? `${failures.length} failed` : 'all ok');
process.exit(failures.length ? 1 : 0);
