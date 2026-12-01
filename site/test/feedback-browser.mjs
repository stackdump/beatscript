#!/usr/bin/env node
// Feedback in a real browser, against the real beatscript-serve (headless Chrome):
//
//   1. the footer has a "feedback" link (not the top bar); it opens a form with a kind, a text box, and the program-CID box
//      unticked; with no identity the form says it will be sent unsigned
//   2. unsigned: sending shows a clear confirmation ("received ... unsigned"); the server stored it with signed:false, no key id,
//      and no program CID (the box was not ticked)
//   3. tick the CID box: the stored record carries the program's CID
//   4. unsigned is limited: the fourth in an hour is refused with words, not a silent failure
//   5. a browser key: after signing in (the page's own key), the form says it will be signed with the key, no extra step;
//      sending shows "signed with your key"; the server stored signed:true, proof signature, the key id
//   6. a signature that does not match is refused (401) and stores nothing
//   7. nothing of feedback is in the program store
//
//   node site/test/feedback-browser.mjs --bin target/debug/beatscript-serve [--wasm site/web/wasm]
//   CHROME=/usr/bin/google-chrome

import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import net from 'node:net';
import { fileURLToPath } from 'node:url';
import { launch, sleep } from './cdp.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const repo = path.join(here, '..', '..');
const arg = (k, d) => { const i = process.argv.indexOf(`--${k}`); return i < 0 ? d : process.argv[i + 1]; };
const BIN = arg('bin', process.env.BEATSCRIPT_SERVE || path.join(repo, 'target', 'release', 'beatscript-serve'));
const WASM = arg('wasm', [path.join(repo, 'site', 'web', 'wasm'), path.join(repo, '..', 'beatscript', 'site', 'web', 'wasm')].find((d) => fs.existsSync(path.join(d, 'beatscript_bg.wasm'))));

const results = [];
const check = (name, ok, detail = '') => { results.push({ name, ok }); console.log(`${ok ? '  ok  ' : ' FAIL '} ${name}${!ok && detail ? `\n         ${detail}` : ''}`); };
const freePort = () => new Promise((res, rej) => { const s = net.createServer(); s.listen(0, '127.0.0.1', () => { const p = s.address().port; s.close(() => res(p)); }); s.on('error', rej); });

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'beatscript-feedback-'));
const web = path.join(tmp, 'web');
fs.cpSync(path.join(repo, 'site', 'web'), web, { recursive: true });
if (!WASM) { console.error('no built wasm: pass --wasm <dir with beatscript_bg.wasm>'); process.exit(2); }
fs.rmSync(path.join(web, 'wasm'), { recursive: true, force: true });
fs.cpSync(WASM, path.join(web, 'wasm'), { recursive: true });
const data = path.join(tmp, 'data');
fs.mkdirSync(data);

const port = await freePort();
const ORIGIN = `http://127.0.0.1:${port}`;
const server = spawn(BIN, ['-addr', `127.0.0.1:${port}`, '-data', data, '-web', web, '-examples', path.join(repo, 'site', 'examples'), '-log-dir', 'off', '-public-url', ORIGIN], { stdio: ['ignore', 'ignore', 'pipe'] });
let serr = '';
server.stderr.on('data', (d) => { serr += d; });
for (let i = 0; i < 200; i++) {
  try { const r = await fetch(`${ORIGIN}/api/info`); if (r.ok) break; } catch { /* not yet */ }
  await sleep(100);
  if (i === 199) { console.error(`beatscript-serve did not come up: ${serr.slice(-2000)}`); process.exit(1); }
}
const page = await launch({ width: 1280, height: 800 });
const done = async (code) => { try { await page.close(); } catch { /* gone */ } try { server.kill('SIGTERM'); } catch { /* gone */ } fs.rmSync(tmp, { recursive: true, force: true }); process.exit(code); };
process.on('unhandledRejection', async (e) => { console.error(e); await done(1); });

const stored = () => { try { return fs.readdirSync(path.join(data, 'feedback')).filter((f) => f.endsWith('.json')).sort().map((f) => JSON.parse(fs.readFileSync(path.join(data, 'feedback', f), 'utf8'))); } catch { return []; } };
const ready = () => page.waitFor('!!(window.__app && window.__app.beatscript && window.__app.editor && window.__app.editor.text.length > 0)', 30000);
const send = async (text, { tickCid = false } = {}) => {
  await page.eval(`(() => { const t = document.querySelector('#fb-text'); t.value = ${JSON.stringify(text)}; t.dispatchEvent(new Event('input')); const c = document.querySelector('#fb-cid'); if (c) c.checked = ${tickCid}; document.querySelector('#fb-send').click(); })()`);
  await page.waitFor(`/received|Too many|wait|limit|went wrong|bad|Write something|try again/i.test(document.querySelector('#fb-status').textContent)`, 15000);
  return page.eval(`document.querySelector('#fb-status').textContent`);
};
const openForm = async () => {
  if (await page.eval(`document.querySelector('#drawer').hidden`)) await page.eval(`document.querySelector('#btn-feedback').click()`);
  await page.waitFor(`!!document.querySelector('#fb-send')`, 10000);
};

try {
  await page.goto(`${ORIGIN}/`);
  await ready();

  // 1. where it is and what it says before anything is sent
  check('1. the feedback link is in the footer, not the crowded top bar', await page.eval(`!!document.querySelector('#transport #btn-feedback') && !document.querySelector('#top #btn-feedback')`));
  await openForm();
  check('1. the drawer is titled Feedback and has a kind, a text box and Send', await page.eval(`document.querySelector('#drawer-title').textContent === 'Feedback' && !!document.querySelector('#fb-kind') && !!document.querySelector('#fb-text') && !!document.querySelector('#fb-send')`));
  check('1. with no identity the form says it will be sent unsigned', await page.eval(`/unsigned/i.test(document.querySelector('#fb-how').textContent)`));
  check('1. the program-CID box is off by default', await page.eval(`(() => { const c = document.querySelector('#fb-cid'); return !c || c.checked === false; })()`));
  check('1. an empty message is not sent', (await send('   ')).includes('Write something') && stored().length === 0);

  // 2. unsigned
  const said = await send('The kick clips on the second bar');
  check('2. a clear confirmation says received and unsigned', /received/.test(said) && /unsigned/.test(said), said);
  let rows = stored();
  check('2. stored unsigned: signed false, proof none, no key id', rows.length === 1 && rows[0].signed === false && rows[0].proof === 'none' && !('key_id' in rows[0]), JSON.stringify(rows));
  check('2. the page address and kind are kept; no program CID', rows[0] && rows[0].page === '/' && rows[0].kind === 'bug' && !('cid' in rows[0]) && rows[0].client === 'web', JSON.stringify(rows[0]));
  check('2. the form is cleared after sending', await page.eval(`document.querySelector('#fb-text').value === ''`));

  // 3. the CID, only when ticked
  const hasCid = await page.eval(`!!document.querySelector('#fb-cid')`);
  check('3. the page offers the program CID box', hasCid);
  if (hasCid) {
    await send('Includes the program', { tickCid: true });
    rows = stored();
    const withCid = rows.find((r) => r.text === 'Includes the program');
    check('3. a ticked box sends the program CID', rows.length === 2 && withCid && typeof withCid.cid === 'string' && withCid.cid.length > 20, JSON.stringify(withCid));
    check('3. an unticked one did not', rows.filter((r) => r.text !== 'Includes the program').every((r) => !('cid' in r)));
  }

  // 4. unsigned is limited
  await send('third one');
  const limited = await send('fourth one');
  check('4. the fourth unsigned in an hour is refused with words', /too many|slow down|try again/i.test(limited) && !/received/.test(limited), limited);

  // 5. a browser key signs automatically
  const user = await page.eval(`import('/js/auth.js').then((m) => m.signIn(window.__app.api, 'ed25519', { hosts: [location.host] })).then((u) => { window.__app.user = u; window.__app.updateUser(); return JSON.stringify(u); })`, true).then(JSON.parse);
  check('5. signed in with the browser key', /^ed25519:[0-9a-f]{64}$/.test(user.id), JSON.stringify(user));
  await page.eval(`document.querySelector('#drawer-close').click()`);
  await openForm();
  check('5. the form says this will be signed with the key, no extra step', await page.eval(`/signed with your key/i.test(document.querySelector('#fb-how').textContent) && /no extra step/i.test(document.querySelector('#fb-how').textContent)`));
  const signedSaid = await send('Please add a swing knob', {});
  check('5. the confirmation says signed with your key', /signed with your key/.test(signedSaid), signedSaid);
  rows = stored();
  const last = rows.find((r) => r.text === 'Please add a swing knob');
  check('5. stored signed: signed true, proof signature, the key id', last && last.signed === true && last.proof === 'signature' && last.key_id === user.id, JSON.stringify(last));

  // 6. a bad signature is refused and stores nothing
  const before = stored().length;
  const bad = await page.eval(`(async () => {
    const m = await import('/js/auth.js'); const f = await import('/js/feedback-model.js');
    const ts = Math.floor(Date.now() / 1000); const text = 'original';
    const s = await m.signEd25519(await f.feedbackMessage({ kind: 'bug', ts, text }));
    const r = await fetch('/api/feedback', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ kind: 'bug', text: 'tampered after signing', sig: { type: s.type, address: s.address, signature: s.signature, ts } }) });
    return r.status + ' ' + ((await r.json()).error || {}).code;
  })()`, true);
  check('6. a signature over other text is refused (401 bad_signature)', bad === '401 bad_signature', bad);
  check('6. and nothing is stored', stored().length === before);

  // 7. apart from the programs
  const programs = fs.existsSync(path.join(data, 'programs')) ? fs.readdirSync(path.join(data, 'programs')) : [];
  check('7. nothing of feedback is in the program store', programs.every((f) => !/fb_/.test(f)) && fs.existsSync(path.join(data, 'feedback')));
  const errs = page.logs.filter((l) => l.type === 'exception' || l.type === 'error');
  check('the page logged no error', errs.length === 0, JSON.stringify(errs.slice(0, 3)));
} catch (e) {
  check('the run completed', false, String(e && e.stack || e));
}
const failed = results.filter((r) => !r.ok).length;
console.log(`\n${results.length - failed}/${results.length} checks passed`);
await done(failed ? 1 : 0);
