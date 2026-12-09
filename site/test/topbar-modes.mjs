#!/usr/bin/env node
// topbar-modes.mjs: the mode tabs (generate in the bar, radio in the menu) are one group with one active tab, in every order.
//   node site/test/topbar-modes.mjs
// Headless Chrome against mock-server.mjs. Checks, at 1280 and at 390 (touch): there is no compose tab (it is generate's
// Advanced); opening generate, then a panel from the menu (marks), then generate again leaves generate active only while it is
// open; radio never shows as active beside an open panel; leaving for /radio closes
// the drawer; a page restored by the back button (pageshow, persisted) shows no stale tab; the deep link /radio has exactly
// one current page in its nav; and the group holds after playback starts.
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { CHROME, launch, sleep } from './cdp.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
if (!fs.existsSync(CHROME)) { console.log(`SKIP topbar-modes: no Chrome at ${CHROME}`); process.exit(0); }
let failed = 0;
const check = (name, ok, detail = '') => { console.log(`${ok ? '  ok  ' : ' FAIL '} ${name}${!ok && detail ? `\n         ${detail}` : ''}`); if (!ok) failed++; };

const port = await new Promise((res) => { const s = net.createServer(); s.listen(0, '127.0.0.1', () => { const p = s.address().port; s.close(() => res(p)); }); });
const srv = spawn('node', [path.join(here, 'mock-server.mjs'), '--port', String(port)], { stdio: ['ignore', 'ignore', 'inherit'] });
process.on('exit', () => { try { srv.kill('SIGKILL'); } catch { /* gone */ } });
const base = `http://127.0.0.1:${port}`;
for (let i = 0; i < 80; i++) { try { if ((await fetch(`${base}/healthz`)).ok) break; } catch { /* starting */ } await sleep(100); }

const page = await launch({ width: 1280, height: 800, args: ['--disable-audio-output'] });
const ready = () => page.eval('(async()=>{ for (let i=0;i<300 && !(window.__btw);i++) await new Promise(r=>setTimeout(r,50)); await window.__btw.ready.catch(()=>{}); for (let i=0;i<300 && !(window.__btw.app.beatscript);i++) await new Promise(r=>setTimeout(r,50)); return true })()', true);
const active = () => page.eval('window.__btw.app.activeModes()');
const click = (id) => page.eval(`document.getElementById(${JSON.stringify(id)}).click(); true`);
const drawerOpen = () => page.eval('!document.getElementById("drawer").hidden');
// the tab's look: a tab that is not active has the plain button's colours (the CSS keys on aria-expanded / aria-current)
const looks = () => page.eval(`['btn-generate','lnk-radio'].map((id) => { const e = document.getElementById(id); const a = e.getAttribute('aria-expanded') === 'true' || e.getAttribute('aria-current') === 'page'; return [id, a, getComputedStyle(e).borderTopColor]; })`);

async function suite(label, width, height, touch) {
  await page.cdp('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: touch });
  await page.cdp('Emulation.setTouchEmulationEnabled', touch ? { enabled: true, maxTouchPoints: 5 } : { enabled: false });
  await page.goto(`${base}/`);
  await ready();
  const show = async (id) => { // at a phone's width the tools live in the menu
    await page.eval(`(()=>{ const e=document.getElementById(${JSON.stringify(id)}); const r=e.getBoundingClientRect(); if(!r.width){ document.getElementById('btn-menu').click(); } return true })()`);
  };
  check(`${label}: nothing is active at load`, (await active()).length === 0, JSON.stringify(await active()));
  await show('btn-generate'); await click('btn-generate'); await sleep(300);
  check(`${label}: generate opens and is the only active tab`, JSON.stringify(await active()) === '["btn-generate"]' && await drawerOpen(), JSON.stringify(await active()));
  check(`${label}: there is no compose tab (generate's Advanced has its BPM and key)`, (await page.eval('!document.getElementById("btn-compose")')) === true);
  await show('btn-marks'); await click('btn-marks'); await sleep(300);
  check(`${label}: a panel from the menu (marks) replaces generate, and is not a mode`, (await active()).length === 0 && await drawerOpen() && (await page.eval('document.getElementById("drawer-title").textContent')) === 'Drafts and marks', JSON.stringify(await active()));
  await show('btn-generate'); await click('btn-generate'); await sleep(300);
  check(`${label}: and generate replaces it`, JSON.stringify(await active()) === '["btn-generate"]', JSON.stringify(await active()));
  const lk = await looks();
  const gen = lk.find((x) => x[0] === 'btn-generate'), rad = lk.find((x) => x[0] === 'lnk-radio');
  check(`${label}: the active tab looks active and radio looks idle`, gen[1] && !rad[1] && gen[2] !== rad[2], JSON.stringify(lk));
  // leaving for radio: the click closes the drawer first (navigation itself is stopped here so the page stays to be read)
  await page.eval(`window.__nav = []; document.addEventListener('click', (e) => { const a = e.target.closest && e.target.closest('a#lnk-radio'); if (a) { window.__nav.push(a.getAttribute('href')); e.preventDefault(); } }, true); true`);
  await show('lnk-radio'); await click('lnk-radio'); await sleep(300);
  check(`${label}: choosing radio leaves no panel active behind it`, (await active()).length === 0 && !(await drawerOpen()), JSON.stringify(await active()));
  check(`${label}: radio is a link to /radio`, JSON.stringify(await page.eval('window.__nav')) === '["/radio"]');
  // the back button restores the page from the cache (persisted pageshow): no stale tab
  await show('btn-generate'); await click('btn-generate'); await sleep(200);
  await page.eval(`window.dispatchEvent(new PageTransitionEvent('pageshow', { persisted: true })); true`);
  await sleep(200);
  check(`${label}: a page restored by the back button shows no active tab`, (await active()).length === 0 && !(await drawerOpen()), JSON.stringify(await active()));
  // after playback starts the group still holds
  await show('btn-generate'); await click('btn-generate'); await sleep(200);
  await page.eval(`document.getElementById('btn-play').click(); true`);
  await sleep(1500);
  const a = await active();
  check(`${label}: after playback starts at most one tab is active`, a.length <= 1, JSON.stringify(a));
  // the deep link /radio
  await page.goto(`${base}/radio`);
  await sleep(600);
  const cur = await page.eval(`[...document.querySelectorAll('header.top nav a')].filter((a) => a.getAttribute('aria-current') === 'page').map((a) => a.textContent.trim())`);
  check(`${label}: /radio has exactly one current page in its nav`, JSON.stringify(cur) === '["Radio"]', JSON.stringify(cur));
  const genOnRadio = await page.eval(`!!document.getElementById('btn-generate')`);
  check(`${label}: and no generate tab beside it`, genOnRadio === false);
}
await suite('desktop 1280', 1280, 800, false);
await suite('phone 390', 390, 844, true);
console.log(failed ? `\n${failed} FAILED` : '\nall ok');
process.exit(failed ? 1 : 0);
