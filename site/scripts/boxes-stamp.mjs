#!/usr/bin/env node
// boxes-stamp.mjs: writes V, the hash of the files a box's service worker keeps, into each sw.js under site/web/boxes/.
//
//   node site/scripts/boxes-stamp.mjs            write
//   node site/scripts/boxes-stamp.mjs --check    exit 1 when one is out of date (site/test/boxes-unit.mjs runs this)
//
// A browser looks for a new worker by comparing sw.js, so a box whose files changed without its V would keep old copies for
// offline use. Run it after any change under site/web/boxes/.
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '../web/boxes');
const check = process.argv.includes('--check');
let stale = 0;
for (const dir of ['', ...fs.readdirSync(root)].filter((d) => fs.existsSync(path.join(root, d, 'sw.js')))) {
  const at = path.join(root, dir, 'sw.js');
  const src = fs.readFileSync(at, 'utf8');
  const files = JSON.parse(/^const FILES = (\[.*\]);$/m.exec(src)[1]);
  const h = crypto.createHash('sha256').update(fs.readFileSync(path.join(root, 'shell/worker.js')));
  for (const f of files) h.update(`\0${f}\0`).update(fs.readFileSync(path.join(root, dir, f === './' ? 'index.html' : f)));
  const out = src.replace(/^const V = ".*";$/m, `const V = "${h.digest('hex').slice(0, 8)}";`);
  if (out === src) continue;
  stale++;
  if (check) console.log(`out of date: boxes/${path.join(dir, 'sw.js')} (run node site/scripts/boxes-stamp.mjs)`);
  else fs.writeFileSync(at, out);
}
if (check && stale) process.exit(1);
console.log(check ? 'every box\'s sw.js is up to date' : `${stale} written`);
