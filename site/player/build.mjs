// build.mjs: assemble the self-contained player package (project-datum 6669) into one directory, publish-ready.
//
//   node site/player/build.mjs [--wasm <dir>] [--out <dir>]
//
// --wasm: the browser module (beatscript.js + beatscript_bg.wasm, from scripts/build-web-wasm.sh); default
//         site/web/wasm. --out: default site/player/dist (git-ignored: the wasm is built from a private repo, as
//         site/web/wasm is, so the package is assembled, never committed).
//
// The output is the npm package and also the files to put beside a page:
//   beatscript-track.js        the element (ESM)        beatscript-track.umd.js   a classic-script loader of it
//   beatscript-radio.js        <beatscript-radio>: a station and its player (the /radio page's models, the same engine)
//   beatscript-render.js       the offline render (mode="render"; also usable on its own, in a page, a Worker or Node)
//   render-model.js            its arithmetic and the WAV writer (both re-export the editor's: js/render*.js)
//   js/                        the editor's engine and render, unchanged (engine.js, its worklet and composer, the facade;
//                              render.js, render-client.js, render-worker.js, render-model.js: the editor's render source's)
//   wasm/beatscript.js                the wasm-bindgen glue    wasm/beatscript_bg.wasm.b64.js   the module, base64, as an ES module
//   test/csp.html              a page under an artifact-like CSP that plays a program
//   test/radio.html            the same for <beatscript-radio>
//   beatscript-track.d.ts      its types                LICENSE, LICENSES/         MIT (code), CC0-1.0 (programs, data)
//   package.json, README.md, hashes.json (sha256 of every file, and the module's own hashes.json)
// The module is inlined so that nothing is fetched (a page whose connect-src is 'self' cannot fetch a .wasm from a CDN,
// but it can import a script from one). No npm, no bundler: files are copied as they are.

import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const web = path.join(here, '..', 'web');
const arg = (k, d) => { const i = process.argv.indexOf(k); return i > 0 ? process.argv[i + 1] : d; };
const wasmDir = path.resolve(arg('--wasm', path.join(web, 'wasm')));
const out = path.resolve(arg('--out', path.join(here, 'dist')));

// the engine's own files, and nothing of the editor: what engine.js, its worklet (speech-voices.js: a `speech` call's clips,
// played in the worklet; audio-deck.js: engine.js and the worklet import it, and a player adds no file) and composer import, and the facade
// (station-model.js and version.js: wasm-mock.js imports them; highlight.js and util.js: the editor's syntax highlighting, for the
// `highlight` attribute); and the render the editor's render source plays, the same files (render.js and its worker,
// client and model)
const ENGINE = ['engine.js', 'engine-worklet.js', 'speech-voices.js', 'deck-clock.js', 'audio-deck.js', 'engine-composer.js', 'engine-polyfill.js', 'engine-calls.js', 'mixer-model.js', 'wasm.js', 'wasm-mock.js', 'version.js', 'embed-model.js', 'station-model.js', 'generator-version.js', 'highlight.js', 'util.js', 'render.js', 'render-client.js', 'render-worker.js', 'render-model.js',
  // <beatscript-radio>: the /radio page's models (the play order, the handoff and its bridges, the playlist's formatting, the
  // presence pause) and the driver, the same files the page runs
  'driver.js', 'handoff-model.js', 'playlist-model.js', 'queue-model.js'];
// the player's own files, at the package's top level
const OWN = ['beatscript-track.js', 'beatscript-track.umd.js', 'beatscript-track.d.ts', 'beatscript-radio.js', 'beatscript-radio.d.ts', 'beatscript-render.js', 'render-model.js', 'package.json'];

for (const f of ['beatscript.js', 'beatscript_bg.wasm']) {
  if (!fs.existsSync(path.join(wasmDir, f))) {
    console.error(`build.mjs: ${path.join(wasmDir, f)} is missing: build it with scripts/build-web-wasm.sh ${wasmDir}`);
    process.exit(2);
  }
}

fs.rmSync(out, { recursive: true, force: true });
fs.mkdirSync(path.join(out, 'js'), { recursive: true });
fs.mkdirSync(path.join(out, 'wasm'), { recursive: true });
fs.mkdirSync(path.join(out, 'test'), { recursive: true });
const cp = (from, to) => fs.copyFileSync(from, path.join(out, to));
for (const f of OWN) cp(path.join(here, 'src', f), f);
// the embed config (site/embed/embed-config.js): the one config the player, the studio and beatscript-serve's embed tool read
cp(path.join(here, '..', 'embed', 'embed-config.js'), 'embed-config.js');
cp(path.join(here, 'README.md'), 'README.md');
cp(path.join(here, 'test', 'csp.html'), 'test/csp.html');
cp(path.join(here, 'test', 'radio.html'), 'test/radio.html');
// the licences: the code is MIT; the bundled programs (test/csp.html's) and the engine's data (kits, voices, the sing
// tables, built into the wasm) are CC0-1.0, as REUSE.toml says for the repository
const repo = path.join(here, '..', '..');
cp(path.join(repo, 'LICENSE'), 'LICENSE');
fs.mkdirSync(path.join(out, 'LICENSES'), { recursive: true });
for (const f of ['MIT.txt', 'CC0-1.0.txt']) cp(path.join(repo, 'LICENSES', f), `LICENSES/${f}`);
for (const f of ENGINE) cp(path.join(web, 'js', f), `js/${f}`);
cp(path.join(wasmDir, 'beatscript.js'), 'wasm/beatscript.js');
const wasm = fs.readFileSync(path.join(wasmDir, 'beatscript_bg.wasm'));
fs.writeFileSync(path.join(out, 'wasm', 'beatscript_bg.wasm.b64.js'), `// beatscript_bg.wasm (${wasm.length} bytes, sha256 ${crypto.createHash('sha256').update(wasm).digest('hex')}), base64: imported, never fetched\nexport const WASM_BASE64 = '${wasm.toString('base64')}';\n`);

// every import the copied files make must be a copied file: a missing one would be fetched from nowhere
for (const dir of ['', 'js', 'wasm']) {
  for (const f of fs.readdirSync(path.join(out, dir)).filter((f) => f.endsWith('.js'))) {
    // the code, without its comments (a doc comment's example import is not an import)
    const src = fs.readFileSync(path.join(out, dir, f), 'utf8').replace(/\/\*[\s\S]*?\*\//g, '').replace(/^\s*\/\/.*$/gm, '');
    for (const m of src.matchAll(/(?:from\s+|import\s*\(\s*|import\s+)'(\.[^']+)'/g)) {
      const target = path.join(out, dir, m[1]);
      if (!fs.existsSync(target)) throw new Error(`${path.join(dir, f)} imports ${m[1]}, which the package does not have`);
    }
    if (/https?:\/\/beatscript\.app\/(?!p\/|docs|#|embed-config\.schema\.json)/.test(src)) throw new Error(`${path.join(dir, f)} names a beatscript.app URL that is not a plain link`);
  }
}

// every path package.json's "files" names must be in the package, or npm publishes without it
for (const f of JSON.parse(fs.readFileSync(path.join(out, 'package.json'), 'utf8')).files || []) {
  if (f !== 'hashes.json' && !fs.existsSync(path.join(out, f))) throw new Error(`package.json files names ${f}, which the package does not have`);
}

const files = {};
const walk = (d) => {
  for (const f of fs.readdirSync(path.join(out, d))) {
    const rel = path.join(d, f);
    if (fs.statSync(path.join(out, rel)).isDirectory()) walk(rel);
    else files[rel] = { sha256: crypto.createHash('sha256').update(fs.readFileSync(path.join(out, rel))).digest('hex'), size: fs.statSync(path.join(out, rel)).size };
  }
};
walk('');
let module = null;
try { module = JSON.parse(fs.readFileSync(path.join(wasmDir, 'hashes.json'), 'utf8')); } catch { /* an older build */ }
fs.writeFileSync(path.join(out, 'hashes.json'), JSON.stringify({ files, module }, null, 2) + '\n');
const total = Object.values(files).reduce((a, f) => a + f.size, 0);
console.log(`build.mjs: wrote ${out}: ${Object.keys(files).length} files, ${(total / 1048576).toFixed(1)} MB`);
