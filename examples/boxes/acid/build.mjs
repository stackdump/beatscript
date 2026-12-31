#!/usr/bin/env node
// build.mjs WASM_DIR OUT_DIR [EDITOR_URL]: the acid box as a folder of files that needs no server of its own and, once loaded, no
// internet. The page is the site's own, site/web/boxes/acid/beatscript/. WASM_DIR is what scripts/build-web-wasm.sh wrote. EDITOR_URL is where "Open this in BeatScript" goes.
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const [, , wasm, out, editor] = process.argv;
if (!wasm || !out) { console.error('usage: build.mjs WASM_DIR OUT_DIR [EDITOR_URL]'); process.exit(2); }
const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, '../../..');
const js = path.join(root, 'site/web/js');
const page = path.join(root, 'site/web/boxes/acid/beatscript');
// the site's addresses, as this folder's
const local = (s) => s.replaceAll('/boxes/acid/beatscript/', './').replaceAll("'/wasm/", "'./wasm/").replaceAll("'/js/", "'./js/");
fs.rmSync(path.join(out, 'js'), { recursive: true, force: true });
for (const d of ['js', 'wasm']) fs.mkdirSync(path.join(out, d), { recursive: true });

// the engine's modules: what engine.js, its worklet and its composer import, and nothing else of the editor
const files = [];
const put = (rel, bytes) => { fs.writeFileSync(path.join(out, rel), bytes); files.push([rel, bytes]); };
const seen = new Set();
const take = (name) => {
  if (seen.has(name)) return;
  seen.add(name);
  const src = fs.readFileSync(path.join(js, name), 'utf8');
  put(`js/${name}`, src);
  for (const m of src.matchAll(/^(?:import|export)[^;]*?from\s+'\.\/([\w-]+\.js)'|^import '\.\/([\w-]+\.js)'|new URL\('\.\/([\w-]+\.js)'/gm)) take(m[1] || m[2] || m[3]);
};
take('engine.js');
for (const f of ['beatscript.js', 'beatscript_bg.wasm']) put(`wasm/${f}`, fs.readFileSync(path.join(wasm, f)));
put('acid.beatscript', fs.readFileSync(path.join(root, 'examples/beatscript/box-acid.beatscript')));
put('box.js', local(fs.readFileSync(path.join(page, 'box.js'), 'utf8')));
put('box.css', fs.readFileSync(path.join(page, 'box.css')));
put('manifest.webmanifest', fs.readFileSync(path.join(here, 'manifest.webmanifest')));
let html = local(fs.readFileSync(path.join(page, 'index.html'), 'utf8'))
  .replace('<html lang="en">', '<html lang="en" data-offline="1">')
  .replace(/<link rel="icon"[^\n]*\n<meta name="robots"[^\n]*\n/, '<link rel="manifest" href="./manifest.webmanifest">\n')
  .replace(' · <a href="/boxes/acid/">The small acid box</a>', '');
if (editor) html = html.replace('<html lang="en"', `<html lang="en" data-editor="${editor.replace(/"/g, '&quot;')}"`);
put('index.html', html);
const rev = crypto.createHash('sha256').update(files.map(([n, b]) => n + crypto.createHash('sha256').update(b).digest('hex')).join('\n')).digest('hex').slice(0, 12);
fs.writeFileSync(path.join(out, 'sw.js'), fs.readFileSync(path.join(here, 'sw.template.js'), 'utf8').replace('__REV__', rev).replace('__FILES__', JSON.stringify(['./', ...files.map(([n]) => `./${n}`)])));
console.log(`${files.length} files, ${files.reduce((n, [, b]) => n + Buffer.byteLength(b), 0)} bytes, ${rev}`);
