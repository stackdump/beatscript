// The music boxes (site/web/boxes, site/BOXES.md) without a browser: what the server's policy, the installed apps and the
// service workers need of the files, and what must never be in them.
//   node --test site/test/boxes-unit.mjs        (the browser's part is site/test/boxes-browser.mjs)

import test from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import { fileURLToPath } from 'node:url';
import { BOXES, boxSize, boxSrc } from '../web/js/box.js';

const here = path.dirname(fileURLToPath(import.meta.url));
const web = path.join(here, '..', 'web');
const boxes = path.join(web, 'boxes');
const read = (f) => fs.readFileSync(path.join(boxes, f), 'utf8');
const list = JSON.parse(read('boxes.json'));
const MADE = ['acid', 'tropical', 'deep', 'dnb', 'bossa', 'likstatik']; // the boxes with an engine of their own
const ALL = ['radio', ...MADE];
/** The page of a box: the radio's is the radio's own page, at both addresses. */
const page = (b) => (b === 'radio' ? fs.readFileSync(path.join(web, 'radio/index.html'), 'utf8') : read(`${b}/index.html`));
const pngSize = (f) => { const b = fs.readFileSync(path.join(boxes, f)); assert.equal(b.toString('latin1', 1, 4), 'PNG', f); return `${b.readUInt32BE(16)}x${b.readUInt32BE(20)}`; };
const files = (d = boxes) => fs.readdirSync(d, { withFileTypes: true }).flatMap((e) => (e.isDirectory() ? files(path.join(d, e.name)) : [path.join(d, e.name)]));

test('the shelf: seven boxes from one data file, the radio first, each with its page and its card', () => {
  assert.deepEqual(list.map((b) => b.url), ALL.map((b) => `/boxes/${b}/`));
  for (const b of list) {
    assert.ok(b.name && b.description && /^#[0-9a-f]{6}$/.test(b.colour), b.name);
    assert.equal(pngSize(`${b.url.slice('/boxes/'.length)}og.png`), '1200x630');
  }
  const noscript = /<noscript>([\s\S]*?)<\/noscript>/.exec(read('index.html'))[1];
  assert.deepEqual([...noscript.matchAll(/href="([^"]+)">([^<]+)</g)].map((m) => [m[1], m[2]]), list.map((b) => [b.url, b.name]), 'the list without JavaScript is the same list');
});

test('the policy is not loosened: no inline script, style or handler in a box page', () => {
  for (const [name, html] of [['shelf', read('index.html')], ['offline', read('radio/offline.html')], ...ALL.map((b) => [b, page(b)])]) {
    for (const m of html.matchAll(/<script\b([^>]*)>([\s\S]*?)<\/script>/g)) assert.ok(/\bsrc="\//.test(m[1]) && !m[2].trim(), `${name}: inline script`);
    assert.doesNotMatch(html, /<style\b|\sstyle="|\son[a-z]+="/, name);
    assert.doesNotMatch(html, /(src|href)="(https?:)?\/\/(?!beatscript\.app\/|github\.com\/stackdump\/beatscript)/, `${name}: something from another site`);
  }
  for (const b of MADE) assert.doesNotMatch(read(`${b}/box.js`), /new Worker\([^)]*blob|importScripts|\beval\(|new Function/, b);
});

test('each box is an app of its own: a distinct id, start_url and scope, its icons, its card', () => {
  const ids = new Set([JSON.parse(fs.readFileSync(path.join(web, 'manifest.webmanifest'), 'utf8')).id]);
  for (const b of ['', ...ALL]) {
    const at = `/boxes/${b ? `${b}/` : ''}`;
    const dir = at.slice('/boxes/'.length);
    const m = JSON.parse(read(`${dir}manifest.webmanifest`));
    for (const k of ['id', 'start_url', 'scope']) assert.equal(m[k], at, `${at} ${k}`);
    assert.ok(!ids.has(m.id)); ids.add(m.id);
    assert.equal(m.display, 'standalone');
    for (const i of m.icons) { assert.ok(i.src.startsWith(at), i.src); assert.equal(pngSize(i.src.slice('/boxes/'.length)), i.sizes, i.src); }
    assert.ok(m.icons.some((i) => i.purpose === 'maskable'));
    assert.equal(pngSize(`${dir}apple-touch-icon.png`), '180x180');
    const html = b ? page(b) : read('index.html');
    for (const s of [`<link rel="manifest" href="${at}manifest.webmanifest">`, `<link rel="canonical" href="https://beatscript.app${at}">`, `property="og:url" content="https://beatscript.app${at}"`, `property="og:image" content="https://beatscript.app${at}og.png"`, `rel="apple-touch-icon" sizes="180x180" href="${at}apple-touch-icon.png"`]) assert.ok(html.includes(s), `${at}: ${s}`);
  }
});

test('every file a page names is there, and is the box’s own or the shell’s', () => {
  for (const b of MADE) {
    const at = `/boxes/${b}/`;
    for (const m of page(b).matchAll(/<(?:script|link|img)\b[^>]*\b(?:src|href)="(\/[^"]*)"/g)) {
      assert.ok(m[1].startsWith(at) || m[1].startsWith('/boxes/shell/'), `${b}: ${m[1]}`);
      assert.ok(fs.existsSync(path.join(web, m[1])), m[1]);
    }
    assert.ok(read(`${b}/box.js`).includes(`/boxes/${b}/clock.js`), `${b}: its clock is a file of its own`);
    assert.equal(read(`${b}/clock.js`), read('acid/clock.js'), 'the clocks are one file, once per box: a worker is matched to a service worker by its own address');
  }
  for (const m of page('radio').matchAll(/<(?:script|link|img)\b[^>]*\b(?:src|href)="(\/[^"]*\.[a-z]+)"/g)) assert.ok(fs.existsSync(path.join(web, m[1])), m[1]);
});

test('the help panel is the same on all seven: one button, its label, the start button’s, and the links', () => {
  for (const b of ALL) {
    const html = page(b);
    for (const s of ['id="help" class="sh-help" aria-label="Help: how this box works" aria-haspopup="dialog">?</button>', '<dialog id="panel" class="sh-panel" aria-labelledby="panel-name">', 'id="panel-x" aria-label="Close"', '<a href="/boxes/">All the boxes</a>', '<script src="/boxes/shell/shell.js"></script>', 'href="/boxes/shell/shell.css"', '<p id="note" class="sh-note" role="status">']) assert.equal(html.split(s).length, 2, `${b}: ${s}`);
    assert.match(html, /id="btn" class="b" role="button" tabindex="0" aria-label="Start [^"]+" data-next="[^"]+"/, b);
    const outside = html.replace(/<dialog id="panel"[\s\S]*?<\/dialog>/, '');
    assert.doesNotMatch(outside, /Press the/, `${b}: an instruction outside the panel`);
  }
});

test('the menu: made by the shell alone, never in a frame, its list and faces saved or sent where they are needed', () => {
  const shell = read('shell/shell.js');
  assert.match(shell, /if \(!document\.documentElement\.classList\.contains\("embed"\)\) menu\(\);/);
  for (const b of ALL) {
    assert.doesNotMatch(page(b), /id="(menu|boxes)"/, `${b}: the shell makes the menu`);
    assert.ok(read(`${b}/sw.js`).includes('"../boxes.json"'), `${b}: the list is there with no network`);
    assert.match(page(b), new RegExp(`<link rel="canonical" href="https://beatscript.app/boxes/${b}/">`), `${b}: how the menu knows this box`);
  }
  for (const b of list) assert.equal(pngSize(`${b.url.slice('/boxes/'.length)}icons/icon-192.png`), '192x192', b.name);
});

test('the service workers: up to date, one scope each, and nothing outside it answered', async () => {
  execFileSync('node', [path.join(here, '../scripts/boxes-stamp.mjs'), '--check'], { stdio: 'pipe' });
  for (const b of ['', ...ALL]) {
    const at = `/boxes/${b ? `${b}/` : ''}`;
    const on = {};
    const deleted = [];
    const self = { location: new URL(`https://beatscript.app${at}sw.js`), addEventListener: (t, f) => { on[t] = f; }, skipWaiting() {}, clients: { claim: async () => {} } };
    const caches = { keys: async () => ['beatscript-shell-abc', 'beatscript-public-data', 'box-acid-0', 'box-bossa-0', 'box-deep-0', 'box-dnb-0', 'box-likstatik-0', 'box-radio-0', 'box-shelf-0', 'box-tropical-0'], delete: async (k) => { deleted.push(k); }, open: async () => ({ match: async () => undefined, put: async () => {} }) };
    const ctx = vm.createContext({ self, caches, URL, Promise, fetch: async () => { throw new Error('no network'); }, importScripts: () => {} });
    vm.runInContext(`${read(`${at.slice('/boxes/'.length)}sw.js`)}\n${read('shell/worker.js')}`, ctx);
    let done; on.activate({ waitUntil: (p) => { done = p; } }); await done;
    assert.deepEqual(deleted, [`box-${b || 'shelf'}-0`], `${at} deletes only its own old caches`);
    const answers = (url, mode = 'cors', method = 'GET') => { let yes = false; on.fetch({ request: { url, mode, method }, respondWith: (p) => { yes = true; p.catch(() => {}); }, waitUntil() {} }); return yes; };
    const home = `https://beatscript.app${at}`;
    assert.ok(answers(home, 'navigate'), `${at} its page`);
    for (const u of ['/', '/js/station.js', '/wasm/beatscript_bg.wasm', '/api/info', '/api/session/x/events', '/radio', '/sw.js', ...ALL.filter((x) => x !== b).map((x) => `/boxes/${x}/`)]) assert.ok(!answers(`https://beatscript.app${u}`, u.endsWith('/') ? 'navigate' : 'cors'), `${at} answers for ${u}`);
    assert.ok(!answers(home, 'cors', 'POST'));
    if (b) assert.ok(!answers(`${home}embed`, 'navigate') && !answers(`${home}embed?seed=abc`, 'navigate'), `${at} its embed page is the network's: a saved copy of the box would refuse the frame`);
    assert.ok(!answers('https://elsewhere.example/', 'cors'));
  }
});

test('only what may be public: no recorded sound, no address of a machine or a person', () => {
  for (const f of files()) {
    const rel = path.relative(boxes, f);
    assert.match(rel, /\.(html|css|js|json|txt|png|svg|webmanifest|beatscript)$/, `${rel}: a kind of file the boxes do not have`);
    if (rel.endsWith('.png')) { assert.doesNotMatch(fs.readFileSync(f).toString('latin1'), /(tEXt|iTXt|zTXt|eXIf)/, `${rel}: carries metadata`); continue; }
    assert.doesNotMatch(fs.readFileSync(f, 'utf8'), /vocal|\bbtw\b|\/home\/|\b10\.\d+\.\d+\.|192\.168\.|localhost|@[a-z]+\.(com|io|org)/i, rel);
  }
});

test('the acid box as a program: beside the box, not on the shelf, and the example\u2019s own text', () => {
  const at = 'acid/beatscript', html = read(`${at}/index.html`);
  assert.equal(read(`${at}/acid.beatscript`), fs.readFileSync(path.join(here, '../../examples/beatscript/box-acid.beatscript'), 'utf8'));
  assert.ok(!read('boxes.json').includes(at), 'not a card');
  assert.doesNotMatch(html, /<style|\sstyle=|<script>|\son\w+=/, 'the strict policy');
  assert.match(page('acid'), /<dialog[\s\S]*href="\/boxes\/acid\/beatscript\/"[\s\S]*<\/dialog>/, 'the way to it is in the help panel');
  for (const m of (html + read(`${at}/box.js`)).matchAll(/(?:src=|href=|from |fetch\()["'](\/(?!wasm\/)[^"']*\.\w+)["']/g)) assert.ok(fs.existsSync(path.join(web, m[1])), m[1]);
  assert.ok(!JSON.parse(/^const FILES = (\[.*\]);$/m.exec(read('acid/sw.js'))[1]).some((f) => f.includes('beatscript')), 'the small box\u2019s worker does not keep it');
});

test('<beatscript-box>: its list of boxes is the pages\u2019 and the server\u2019s', () => {
  assert.deepEqual(Object.keys(BOXES).sort(), [...ALL].sort());
  const rs = fs.readFileSync(path.join(here, '../../crates/beatscript-serve/src/site.rs'), 'utf8');
  assert.deepEqual([.../const BOXES: &\[&str\] = &\[(.*)\];/.exec(rs)[1].matchAll(/"(\w+)"/g)].map((m) => m[1]).sort(), [...ALL].sort());
  for (const b of ALL) {
    const html = page(b), css = b === 'radio' ? read('radio/front.css') : read(`${b}/box.css`);
    const [, , w, h] = /<svg id="box" viewBox="([^"]+)"/.exec(html)[1].split(' ').map(Number);
    assert.deepEqual(BOXES[b].shape, [w, h], b);
    assert.ok(Math.abs(Number(/--sh-ratio:([\d.]+)/.exec(css)[1]) - w / h) < 0.002, `${b}: --sh-ratio`);
    const knobs = [...html.matchAll(/data-knob="(\w+)" role="slider"[^>]*aria-valuemin="(\d+)" aria-valuemax="(\d+)"/g)].map((m) => [m[1], [Number(m[2]), Number(m[3])]]);
    assert.deepEqual(Object.fromEntries(knobs), BOXES[b].knobs, b);
    assert.equal((html.match(/<html lang="en">/g) || []).length, 1, `${b}: the server's mark goes here`);
    assert.ok(html.indexOf('shell/shell.js') < html.indexOf('shell/embed.js'), b);
  }
  for (const b of MADE) assert.match(read(`${b}/box.js`), /Embed\.ready\(\{knobs:turn,stop:\(\)=>power\(false\)\}\);\nif\(!Embed\.on&&"serviceWorker"/, b);
});

test('<beatscript-box>: the frame\u2019s address, and values that make no sense', () => {
  const at = (a) => boxSrc(a, 'https://beatscript.app');
  assert.equal(at({ name: 'acid' }), 'https://beatscript.app/boxes/acid/embed');
  assert.equal(at({ name: ' Acid ', seed: 'K3X9Q', cutoff: '70', resonance: '0' }), 'https://beatscript.app/boxes/acid/embed?seed=k3x9q&cutoff=70&resonance=0');
  assert.equal(at({ name: 'deep', pace: '200', swing: '12.5', haze: '-1', depth: 'x' }), 'https://beatscript.app/boxes/deep/embed?pace=124&swing=12.5');
  for (const seed of ['', '0', 'zzzzzzz', '12345678', 'a b', '../x', '"><script>', 'a&cutoff=1']) assert.equal(at({ name: 'acid', seed }), 'https://beatscript.app/boxes/acid/embed', seed);
  assert.equal(at({ name: 'acid', sun: '10', station: 'x', n: '3' }), 'https://beatscript.app/boxes/acid/embed', 'another box\u2019s attributes');
  assert.equal(at({ name: 'radio', station: 'tempo 124\nstation {\n}\n', n: '3', seed: 'abc' }), 'https://beatscript.app/boxes/radio/embed?s=tempo%20124%0Astation%20%7B%0A%7D%0A&n=3');
  assert.equal(at({ name: 'radio', station: 'x'.repeat(2001), n: '-1' }), 'https://beatscript.app/boxes/radio/embed');
  for (const name of [undefined, null, '', 'nope', 'constructor', '__proto__', '../radio', 'shell']) assert.equal(at({ name }), null, String(name));
  assert.deepEqual(['small', 'medium', 'large', null, '', 'huge', '300', '300px', '1', '9999', '-5'].map((s) => boxSize('acid', s)[0]), [240, 360, 520, 360, 360, 360, 300, 300, 200, 800, 360]);
  assert.deepEqual(boxSize('acid', 'medium'), [360, 414]);
});

test('how to embed: a live tag for each box, each with its code, and nothing inline', () => {
  const html = read('embed/index.html');
  const live = [...html.replace(/<pre[\s\S]*?<\/pre>/g, '').matchAll(/<beatscript-box ([^>]*)>/g)].map((m) => m[1]);
  assert.deepEqual(live.map((a) => /name="(\w+)"/.exec(a)[1]).sort(), [...ALL].sort());
  for (const a of live) assert.ok(html.includes(`&lt;beatscript-box ${a}&gt;`), `the code of ${a}`);
  assert.doesNotMatch(html, /<style\b|\sstyle="|\son[a-z]+="|<script(?![^>]*\bsrc="\/)/);
  const md = fs.readFileSync(path.join(here, '../../docs/beatscript/embed.md'), 'utf8');
  for (const b of ALL) for (const k of Object.keys(BOXES[b].knobs)) assert.ok(html.includes(`<code>${k}</code>`) && md.includes(`\`${k}\``), k);
});
