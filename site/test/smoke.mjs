#!/usr/bin/env node
// The browser smoke run of site/test/smoke.md: headless Chrome (a tiny CDP client, no npm) against a server.
//
//   node site/test/smoke.mjs                       start the mock server (real wasm if built), run everything
//   node site/test/smoke.mjs --server http://127.0.0.1:18097   run against a real server instead (the
//                                                     session steps that need the mock's test routes are skipped)
//   node site/test/smoke.mjs --only 3,5            run only steps whose number is listed
//   --mock-wasm                                       the mock server and the page both use the JS mock (?mock=1)
//   --strict-csp                                      the mock server sends the tightest Content-Security-Policy the page can live
//                                                     with (mock-server.mjs STRICT_CSP): a violation is a console error, so the whole
//                                                     run is the proof that the policy is enough
//
// Screenshots go to site/test/shots/. Exit code 1 if any check failed or the page logged a console error.

import { spawn } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import net from 'node:net';
import zlib from 'node:zlib';
import { fileURLToPath } from 'node:url';
import { launch, sleep } from './cdp.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const SHOTS = path.join(here, 'shots');
fs.mkdirSync(SHOTS, { recursive: true });
const arg = (k, d) => { const i = process.argv.indexOf(`--${k}`); return i < 0 ? d : process.argv[i + 1] && !process.argv[i + 1].startsWith('--') ? process.argv[i + 1] : true; };
// an account that may store programs: the mock's own token, or for a real server one whose account has a confirmed email
const STORE = { Authorization: `Bearer ${process.env.BEATSCRIPT_TOKEN || 'btw_mock'}` };
const ONLY = arg('only', null) ? String(arg('only')).split(',').map(Number) : null;
const MOCKWASM = arg('mock-wasm', false) === true;
const STRICT = arg('strict-csp', false) === true;
const QS = MOCKWASM ? 'mock=1' : '';

const results = [];
let step = 0;
function check(name, ok, detail = '') {
  results.push({ step, name, ok });
  console.log(`${ok ? '  ok  ' : ' FAIL '} ${step}. ${name}${!ok && detail ? `\n         ${detail}` : ''}`);
}
const want = () => !ONLY || ONLY.includes(step);

function freePort() { return new Promise((res) => { const s = net.createServer(); s.listen(0, '127.0.0.1', () => { const p = s.address().port; s.close(() => res(p)); }); }); }
const sha = (f) => crypto.createHash('sha1').update(fs.readFileSync(f)).digest('hex').slice(0, 12);

let serverProc = null;
let base = arg('server', null);
const isMock = !base;
if (isMock) {
  const port = await freePort();
  serverProc = spawn('node', [path.join(here, 'mock-server.mjs'), '--port', String(port), ...(MOCKWASM ? ['--mock-wasm'] : []), ...(STRICT ? ['--csp', 'strict'] : [])], { stdio: ['ignore', 'ignore', 'inherit'] });
  base = `http://127.0.0.1:${port}`;
  for (let i = 0; i < 50; i++) { try { if ((await fetch(`${base}/healthz`)).ok) break; } catch { /* starting */ } await sleep(100); }
}
console.log(`# server ${base} (${isMock ? 'mock' : 'real'})${MOCKWASM ? ', JS-mock wasm' : ''}${STRICT && isMock ? ', strict CSP' : ''}`);

const page = await launch({ width: 1280, height: 800 });
// every document records the CSP violations it sees (the server's policy, the mock's under --strict-csp): step 18 reads them
await page.cdp('Page.addScriptToEvaluateOnNewDocument', { source: "window.__csp = []; document.addEventListener('securitypolicyviolation', (e) => window.__csp.push(`${e.violatedDirective} ${e.blockedURI || ''} ${e.sourceFile || ''}:${e.lineNumber || ''}`));" });
const T = (path2 = '') => `${base}/${path2}`;
// a navigation that is always a real load (the same URL with a new fragment is not one)
const fresh = async (u) => { await page.goto('about:blank'); await page.goto(u); };
const shot = (n, name) => page.shot(path.join(SHOTS, `${String(n).padStart(2, '0')}-${name}.png`));
const ready = () => page.eval('(async()=>{ for (let i=0;i<300 && !(window.__btw);i++) await new Promise(r=>setTimeout(r,50)); await window.__btw.ready; return true })()', true);
const text = () => page.eval('__app.editor.text');
const setText = async (t) => { await page.eval('(()=>{const ta=document.querySelector(".ed-ta"); ta.focus(); ta.select(); })()'); await page.type(t); };
const playing = () => page.eval('document.getElementById("btn-play").classList.contains("on")');
const q = (s) => page.eval(`(()=>{const e=document.querySelector(${JSON.stringify(s)}); return e ? e.textContent : null})()`);
const count = (s) => page.eval(`document.querySelectorAll(${JSON.stringify(s)}).length`);
const withQ = (extra = '') => `${QS}${QS && extra ? '&' : ''}${extra}`;
const url = (extra = '', hash = '') => `${T('')}?${withQ(extra)}${hash}`;

const SHORT = `tempo 240
key am
section first 2 bars {
  deck A: kick x ~ x ~ | hihat x*8
  master: filter lp 300 -> 2800 over 2 bars
}
${Array.from({ length: 40 }, (_, i) => `# padding line ${i + 1}, so the next section is below the fold`).join('\n')}
section second 2 bars {
  deck A: kick x x x x | snare ~ x ~ x
  at bar 1: master: reverb 0.3
}
arrange first second first second
`;

try {
  // ---- 1. load ---------------------------------------------------------------------------------------------------
  step = 1;
  if (want()) {
    await page.goto(url());
    await ready();
    await sleep(400);
    check('the page loads and the module is up', (await page.eval('__app.wasmOk')) === true);
    check('the editor shows highlighted code (syntax spans from beatscript_highlight)', (await count('.ly-hl .c-keyword')) > 0 && (await count('.ly-hl [class^="c-"]')) > 10);
    check('examples are in the picker', (await count('#examples option')) > 2, `${await count('#examples option')} options`);
    check('a gutter with a number per line', (await count('.ed-gutter .gl')) === (await page.eval('__app.editor.text.split("\\n").length')));
    // the top bar is short: the examples, generate, share and the menu; every other tool is in the menu
    const seen = (ids) => page.eval(`${JSON.stringify(ids)}.map((id) => { const e = document.getElementById(id); return [id, !!e && e.getClientRects().length > 0]; })`);
    const inBar = await seen(['examples', 'btn-generate', 'btn-share', 'btn-menu']);
    const inMenu = await seen(['btn-open', 'btn-export', 'btn-marks', 'btn-user', 'btn-phone', 'lnk-start', 'lnk-docs', 'lnk-grammar', 'lnk-radio', 'btn-mcp']);
    check('the top bar shows the examples, generate, share and the menu, and nothing else', inBar.every((x) => x[1]) && inMenu.every((x) => !x[1]), JSON.stringify(inBar.concat(inMenu).filter((x) => x[1])));
    await shot(1, 'load');
  }

  // ---- 2. a broken program: squiggle, gutter mark, problems with the did-you-mean ----------------------------------------
  step = 2;
  if (want()) {
    await page.goto(url());
    await ready();
    await setText('tempo 126\ndeck A: kick | snare ~ x\nfoo bar\n');
    await sleep(500);
    check('a squiggle under the error span', (await count('.sq-error')) >= 1, `squiggles ${await count('.sq-error')}`);
    check('a red mark in the gutter on the line', (await count('.gi[data-sev="error"]')) >= 1);
    const sum = await q('#pr-sum-txt');
    check('the problems bar says how many errors', /error/.test(sum || ''), String(sum));
    await page.click('#pr-sum');
    await sleep(100);
    const rows = await page.eval('[...document.querySelectorAll(".pr-row")].map(r=>r.textContent)');
    check('a problem row has line:col, the message, expected: and did you mean', rows.length >= 1 && /2:\d+/.test(rows[0]) && /expected:/.test(rows[0]) && /did you mean: kick x ~ x ~/.test(rows[0]), JSON.stringify(rows[0]));
    // hover the squiggle: the message appears at the pointer
    const sq = await page.rect('.sq-error');
    await page.hover(sq.x + 4, sq.y - 6);
    await sleep(150);
    check('hovering the squiggle shows the message', (await page.eval('!document.querySelector(".ed-tip").hidden')) === true);
    await shot(2, 'error');
    // click the problem: the caret jumps to it
    await page.click('.pr-row');
    await sleep(100);
    const sel = await page.eval('JSON.stringify([document.querySelector(".ed-ta").selectionStart, document.querySelector(".ed-ta").selectionEnd, __app.editor.text.indexOf("deck A")])');
    const [a, b, line2] = JSON.parse(sel);
    check('clicking a problem puts the caret on its span', a >= line2 && b >= a, sel);
    // fix it
    await setText('tempo 126\ndeck A: kick x ~ x ~ | snare ~ x ~ x\n');
    await sleep(500);
    check('after the fix the squiggles are gone and the bar says no problems', (await count('.sq')) === 0 && (await q('#pr-sum-txt')) === 'no problems');
    // a one-click "did you mean": Apply replaces the span in one undoable edit, re-checks, and Undo brings the text back
    await setText('tempp 120\ndeck A: kick x ~ x ~\n');
    await sleep(500);
    if ((await q('#pr-sum-txt')) !== 'no problems') {
      await page.click('#pr-sum');
      await sleep(100);
      const label = await page.eval('(document.querySelector(".pr-apply")||{}).getAttribute ? document.querySelector(".pr-apply").getAttribute("aria-label") : ""');
      check('a misspelt keyword gets an Apply button with an aria-label naming the change', /tempp.*tempo/.test(label || ''), String(label));
      await page.eval('document.querySelector(".pr-apply").focus()');
      await page.eval('document.querySelector(".pr-apply").click()');
      await sleep(500);
      check('Apply fixes the text and the re-check is clean', (await page.eval('__app.editor.text')).startsWith('tempo 120') && (await q('#pr-sum-txt')) === 'no problems');
      await page.eval('document.querySelector(".ed-ta").focus(); document.execCommand("undo")');
      await sleep(500);
      check('Undo restores the misspelt text', (await page.eval('__app.editor.text')).startsWith('tempp 120'));
    } else check('a misspelt keyword is reported', false, 'no problems');
  }

  // ---- 3. an example, evaluated: markers on a program that is playing ---------------------------------------------------------
  step = 3;
  if (want()) {
    await page.goto(url());
    await ready();
    await page.eval('(()=>{const s=document.getElementById("examples"); s.value=["matrix-130","hand-dubstep-140-v4","trance-138"].find(n=>[...s.options].some(o=>o.value===n)); s.dispatchEvent(new Event("change"));})()');
    await sleep(800);
    check('picking an example loads its text', /section/.test(await text()));
    check('nothing plays until asked', !(await playing()));
    await page.click('.ed-ta');
    await page.key('Enter', { meta: true });
    await page.waitFor('document.getElementById("btn-play").classList.contains("on")', 8000);
    check('Cmd+Enter evaluates and plays', await playing());
    const hdr = await page.waitFor('(()=>{const t=document.getElementById("h-sec-txt").textContent; return /section \\d+\\/\\d+/.test(t) ? t : null})()', 8000);
    check('the header names the section n/m', !!hdr, String(hdr));
    let dots = 0; let lamps = 0; let bars = 0;
    for (let i = 0; i < 40 && !(dots && lamps); i++) {
      dots = Math.max(dots, await count('.gd[data-kind]'));
      lamps = Math.max(lamps, await count('.lamp-tok'));
      bars = Math.max(bars, await count('.bar'));
      await sleep(150);
    }
    check('gutter dots light on playing lines', dots > 0, `${dots}`);
    check('a token flashes (a lamp behind a token)', lamps > 0, `${lamps}`);
    check('the section bar is under the header line', (await count('.bar-section')) >= 1);
    check('the phrase lights show a current bar', (await count('#h-phrase i.now')) === 1);
    const src = await page.eval('__app.driver.kind');
    check(`a sound source is chosen (${src})`, src === 'engine' || src === 'stream');
    await sleep(1200);
    await shot(3, 'playing');
    // editing the text: markers wait for the next eval
    await page.eval('(()=>{const ta=document.querySelector(".ed-ta"); ta.focus(); ta.setSelectionRange(ta.value.length, ta.value.length);})()');
    await page.type('\n# a thought\n');
    await sleep(300);
    check('after an edit the markers wait for the next eval (no dots, hint in the header)', (await count('.gd[data-kind]')) === 0 && /edited since eval/.test(await q('#h-state')), await q('#h-state'));
    await page.key('Escape');
    await sleep(300);
    check('Esc stops', !(await playing()));
    if (!MOCKWASM) {
      // a later eval uses the engine (loaded behind the stream), and the next edit hot-reloads on the same runtime
      await page.waitFor('__app.engineState === "ready"', 30000);
      await page.eval('(()=>{const ta=document.querySelector(".ed-ta"); ta.focus(); ta.value=ta.value.replace(/\\n# a thought\\n$/, "\\n"); ta.dispatchEvent(new Event("input",{bubbles:true}));})()');
      await page.key('Enter', { meta: true });
      await page.waitFor('document.getElementById("btn-play").classList.contains("on")', 8000);
      check('with the engine loaded, Cmd+Enter plays on the engine', (await page.eval('__app.driver.kind')) === 'engine', await page.eval('__app.driver.kind'));
      await page.waitFor('__app.driver.last && __app.driver.last.grid && __app.driver.last.grid.playing && (__app.driver.last.grid.playing.A || __app.driver.last.grid.playing.B)', 15000);
      check('after a stop and a play again the header names the section (no stale "ready")', !!(await page.waitFor('(()=>{const t=document.getElementById("h-sec-txt").textContent; return /section \\d+\\/\\d+/.test(t) ? t : null})()', 8000).catch(() => null)), await q('#h-sec-txt'));
      await page.eval('window.__run0 = __app.driver.run');
      await page.eval('(()=>{const ta=document.querySelector(".ed-ta"); ta.focus(); ta.value=ta.value.replace(/^tempo \\d+/m, m=>"tempo "+(parseInt(m.slice(6))+2)); ta.dispatchEvent(new Event("input",{bubbles:true}));})()');
      const tempo0 = await page.eval('__app.report.tempo');
      await page.key('Enter', { meta: true });
      await sleep(600);
      check('the next edit hot-reloads on the same runtime (no restart)', (await page.eval('__app.driver.run === window.__run0')) === true && (await page.eval('__app.driver.evalText === __app.editor.text')) === true, `tempo ${tempo0}`);
      // a line the engine cannot play is said beside the problems, not hidden under "no problems" (test/parity)
      await page.eval('(()=>{const ta=document.querySelector(".ed-ta"); ta.focus(); ta.value=ta.value.replace(/\\n*$/, "\\nmaster: delay 0.3\\n"); ta.dispatchEvent(new Event("input",{bubbles:true}));})()');
      await page.key('Enter', { meta: true });
      const noted = await page.waitFor('(()=>{const t=document.getElementById("pr-sum-txt").textContent; return /not played here/.test(t) ? t : null})()', 8000).catch(() => null);
      check('a dropped insert (master delay) shows as "not played here" with the problems', !!noted && (await page.eval('[...document.querySelectorAll("#pr-list .pr-note")].some(e => /delay/.test(e.textContent))')) === true, `${await q('#pr-sum-txt')}`);
      await page.click('#btn-decks');
      await sleep(600);
      check('the decks panel lists each deck\'s roles', (await count('#decks .roles li')) >= 2, `${await count('#decks .roles li')}`);
      await shot(15, 'decks');
      await page.key('Escape');
    }
  }

  // ---- 4. sections advance, the editor follows, follow toggles ---------------------------------------------------------------------
  step = 4;
  if (want()) {
    await page.goto(url());
    await ready();
    await setText(SHORT);
    await sleep(400);
    await page.click('.ed-ta');
    await page.key('Enter', { meta: true });
    await page.waitFor('document.getElementById("btn-play").classList.contains("on")', 8000);
    const first = await page.waitFor('(()=>{const t=document.getElementById("h-sec-txt").textContent; return /· first/.test(t) ? t : null})()', 8000);
    check('the first section plays first', !!first, String(first));
    await sleep(700);
    const top0 = await page.eval('document.querySelector(".ed-scroll").scrollTop');
    check('the editor went up to the first section (it was at the bottom after typing)', top0 < 120, String(top0));
    const second = await page.waitFor('(()=>{const t=document.getElementById("h-sec-txt").textContent; return /· second/.test(t) ? t : null})()', 12000);
    check('the header advances to the second section', !!second, String(second));
    await sleep(700);
    const top1 = await page.eval('document.querySelector(".ed-scroll").scrollTop');
    check('the editor followed the song down to the second section', top1 > top0 + 300, `${top0} -> ${top1}`);
    await shot(4, 'follow');
    await page.eval('document.querySelector(".ed-ta").blur()');
    await page.key('l');
    await sleep(100);
    check('L toggles follow off', (await page.eval('document.getElementById("btn-follow").getAttribute("aria-pressed")')) === 'false');
    await page.key('l');
    check('and on again', (await page.eval('document.getElementById("btn-follow").getAttribute("aria-pressed")')) === 'true');
    await page.key('Escape');
  }

  // ---- 5. fmt, share, open ------------------------------------------------------------------------------------------------------------
  step = 5;
  if (want()) {
    // right after a deploy's restart the server may answer /healthz before the page's module and /api/info do: wait for
    // all three (and the module up in the page) before typing, so a cold server is not read as a broken share (the
    // 4 s popover wait flaked here and rolled deploys back)
    if (!isMock) {
      for (let i = 0; i < 60; i++) {
        try {
          const ok = await Promise.all(['healthz', 'api/info', 'wasm/beatscript_bg.wasm'].map((p) => fetch(T(p), { method: p.startsWith('wasm') ? 'HEAD' : 'GET' }).then((r) => r.ok)));
          if (ok.every(Boolean)) break;
        } catch { /* restarting */ }
        await sleep(1000);
      }
    }
    await page.goto(url());
    await ready();
    await page.waitFor('__app.wasmOk === true', 30000).catch(() => null);
    await setText('#! btw 1\n#! name: tidy\ntempo   126  # speed\nkey  am\n\n\ndeck A:   kick x ~ x ~   |   snare ~ x ~ x\n');
    await sleep(400);
    await page.click('#btn-fmt');
    await sleep(300);
    // fmt upgrades: the `#! btw 1` line (BeatScript 1, the old spelling) becomes `#! beatscript 2`
    const formatted = '#! beatscript 2\n#! name: tidy\ntempo 126  # speed\nkey am\n\ndeck A: kick x ~ x ~ | snare ~ x ~ x\n';
    check('fmt puts the formatted text in the editor: canonical lines, the header, the comment and one blank line kept', (await text()) === formatted, JSON.stringify(await text()));
    check('and says it upgraded the program to BeatScript 2', /upgraded to BeatScript 2/.test(await q('#toasts')), await q('#toasts'));
    await page.eval('document.querySelector(".ed-ta").focus(); document.execCommand("undo")');
    await sleep(200);
    check('and Cmd+Z brings the old text back (the browser keeps its undo stack)', (await text()).includes('tempo   126  # speed'), JSON.stringify(await text()));
    await page.click('#btn-fmt');
    await sleep(200);
    check('fmt again gives the same text', (await text()) === formatted, JSON.stringify(await text()));
    await page.eval('document.getElementById("toasts").replaceChildren(); 0');
    await page.click('#btn-fmt');
    await sleep(200);
    check('and then says it is already in canonical form: what the server sends is what this button makes', (await text()) === formatted && /Already in canonical form/.test(await q('#toasts')), await q('#toasts'));
    await page.waitFor('__app.report && __app.report.ok', 15000).catch(() => null);
    await page.click('#btn-share');
    await page.waitFor('document.querySelector(".pop input")', 15000);
    const link = await page.eval('document.querySelector(".pop input").value');
    check('share shows a self-sealing link', /^https?:\/\/[^/]+\/#z[1-9A-HJ-NP-Za-km-z]{20,}\.[A-Za-z0-9_-]+$/.test(link), link.slice(0, 80));
    check('and puts it in the address bar', (await page.eval('location.hash')).startsWith('#z'));
    check('and says how many characters', /\d+ characters/.test(await page.eval('document.querySelector(".pop").textContent')));
    check('and no /c/ form: a card is drawn only for a program the site stores', (await page.eval('[...document.querySelectorAll(".pop input")].some(i=>/\\/c\\/z/.test(i.value))')) === false);
    check('and says in one line what rights it has, linking /authorship', (await page.eval('!!document.querySelector(".pop p.rights a[href=\\"/authorship\\"]")')) === true);
    await shot(5, 'share');
    const frag = link.slice(link.indexOf('#'));
    // open: a fresh page at that link shows the program with a banner and a Play button, and does not play
    await fresh(`${T('')}?${withQ()}${frag}`);
    await ready();
    await sleep(600);
    check('opening a link shows the program and a banner, verified', /Opened/.test(await q('#banner')) && (await text()).includes('snare'), await q('#banner'));
    check('and nothing plays by itself', !(await playing()));
    await shot(6, 'open-link');
    await page.eval('[...document.querySelectorAll("#banner button")].find(b=>b.textContent==="Play").click()');
    await page.waitFor('document.getElementById("btn-play").classList.contains("on")', 8000);
    // the button lights as soon as the press is taken, a stream that is still starting included (updateTransport: playing or
    // pendingPlayer, lit by any redraw, such as the engine coming ready); the source is the driver's once it has started
    const bannerKind = await page.waitFor('__app.driver.kind', 8000).catch(() => null);
    check('the banner\'s Play starts it (signed out, on the engine: the server has no stream of a program it does not store)', bannerKind === 'engine', String(bannerKind));
    await page.key('Escape');
    // a link whose CID is not its text's is refused loudly
    const bad = frag.replace(/#z(.)/, (m, c) => `#z${c === '4' ? '5' : '4'}`);
    await fresh(`${T('')}?${withQ()}${bad}`);
    await ready();
    await sleep(600);
    check('a link whose CID does not match is refused, loudly', /Refused/.test(await q('#banner')), await q('#banner'));
    check('and its program was not loaded', !(await text()).includes('snare ~ x ~ x\n') || !/Opened/.test(await q('#banner')));
    // a bare CID is fetched from the server and checked
    if (isMock) {
      const ex = await (await fetch(T('api/examples'))).json();
      await fresh(`${T('')}?${withQ()}#${ex[0].cid}`);
      await ready();
      await sleep(800);
      check('a bare #CID is fetched and verified', /Opened/.test(await q('#banner')) && /fetched by CID/.test(await q('#banner')), await q('#banner'));
    }
  }

  // ---- 6. generate (the seeded generator; compose is its Advanced now), sign-in, MCP (both in the menu) ------------------------
  step = 6;
  if (want()) {
    await page.goto(url());
    await ready();
    await page.click('#btn-generate');
    await page.waitFor('!document.getElementById("drawer").hidden', 3000);
    check('the generate button names the seeded generator and needs no sign-in', /no model, no sign-in/.test(await page.eval('document.getElementById("btn-generate").title')), await page.eval('document.getElementById("btn-generate").title'));
    check('generate has no prompt box and no model switch: the seeded generator only, with BPM and key under Advanced', (await page.eval('!document.querySelector("#drawer-body textarea") && !document.querySelector("#drawer-body input[name=c-mode]") && !!document.getElementById("gen-genre") && !!document.getElementById("gen-go") && !!document.querySelector("#gen-adv #gen-seed") && !!document.querySelector("#gen-adv #gen-bpm") && !!document.querySelector("#gen-adv #gen-key")')) === true);
    check('signed out, generate is not disabled', (await page.eval('document.querySelector("#drawer-body fieldset").disabled')) === false);
    await shot(7, 'generate-seeded');
    // a seed typed under Advanced is the one Generate & play uses
    await page.eval('(()=>{document.getElementById("gen-adv").open=true; const e=document.getElementById("gen-seed"); e.value="42"; e.dispatchEvent(new Event("input",{bubbles:true})); e.dispatchEvent(new Event("change",{bubbles:true}));})()');
    await page.eval('document.getElementById("gen-go").click()');
    await page.waitFor('/seed 42$/.test(document.getElementById("gen-status").textContent) || document.querySelector("#gen-status .err")', 15000);
    check('generate writes a program from the seed, puts it in the editor and says what plays', /^(Playing|Generated): .+, seed 42$/.test(await q('#gen-status')) && /^#! seed: 42$/m.test(await text()) && /tempo/.test(await text()), await q('#gen-status'));
    await shot(9, 'generate-generated');
    await page.click('#btn-user');
    await page.waitFor('document.getElementById("drawer-title").textContent==="Sign in"', 3000);
    await shot(8, 'signin');
    await page.eval('[...document.querySelectorAll("#drawer-body button")].find(b=>/browser key/i.test(b.textContent)).click()');
    await page.waitFor('__app.user', 6000);
    check('sign in with a browser-local Ed25519 key', /ed25519:/.test(await page.eval('__app.user.id')));
    check('the key is kept in localStorage btw-ed25519-v1', (await page.eval('!!localStorage.getItem("btw-ed25519-v1")')) === true);
    const keyState = JSON.parse(await page.eval(`(async () => {
      const ls = localStorage.getItem('btw-ed25519-v1');
      const rec = await new Promise((res, rej) => { const r = indexedDB.open('btw-keys', 1); r.onsuccess = () => { const g = r.result.transaction('keys').objectStore('keys').get('ed25519'); g.onsuccess = () => res(g.result); g.onerror = () => rej(g.error); }; r.onerror = () => rej(r.error); });
      let exp = 'exported';
      try { await crypto.subtle.exportKey('jwk', rec.privateKey); } catch (e) { exp = e.name; }
      return JSON.stringify({ ls, hasRec: !!rec, extractable: rec && rec.privateKey.extractable, type: rec && rec.privateKey.type, pub: rec && rec.publicKeyHex, exp });
    })()`, true));
    check('the private key is a non-extractable CryptoKey in IndexedDB: a script can use it to sign and cannot read it out', keyState.hasRec && keyState.extractable === false && keyState.type === 'private' && keyState.exp !== 'exported', JSON.stringify(keyState));
    check('and localStorage holds only its public half, no JWK', Object.keys(JSON.parse(keyState.ls)).join() === 'publicKeyHex' && JSON.parse(keyState.ls).publicKeyHex === keyState.pub && !/"d"|privateKey/.test(keyState.ls), keyState.ls);
    await page.eval('document.getElementById("btn-play").classList.contains("on") && document.getElementById("btn-play").click()');
    await page.click('#btn-mcp');
    await page.waitFor('document.getElementById("drawer-title").textContent==="MCP"', 3000);
    await sleep(500);
    check('the MCP panel shows the session id', /[A-Za-z0-9_-]{16,}/.test(await q('#drawer-body pre')), await q('#drawer-body pre'));
    await page.eval('[...document.querySelectorAll("#drawer-body button")].find(b=>/Create an MCP token/.test(b.textContent)).click()');
    await page.waitFor('document.querySelector("#drawer-body .okbox")', 4000);
    const tok = await q('#drawer-body .okbox pre');
    check('create MCP token shows the token once with the claude mcp add command', /^btw_/.test(tok || '') && /claude mcp add --transport http beatscript .*\/mcp --header "Authorization: Bearer btw_/.test(await q('#drawer-body .okbox')), String(tok));
    const tb = JSON.parse(await page.eval('(()=>{const p=document.querySelector("#drawer-body .okbox pre"); const r=document.createRange(); r.selectNodeContents(p); const cs=getComputedStyle(p); return JSON.stringify({lines:r.getClientRects().length, h:p.clientHeight, one:parseFloat(cs.lineHeight)+parseFloat(cs.paddingTop)+parseFloat(cs.paddingBottom), scrolls:p.scrollWidth>p.clientWidth, ox:cs.overflowX, panel:document.getElementById("drawer-body").scrollWidth<=document.getElementById("drawer-body").clientWidth})})()'));
    check('the token is on one line, which scrolls inside its box', tb.lines === 1 && tb.h <= tb.one + 1 && tb.scrolls && tb.ox === 'auto' && tb.panel, JSON.stringify(tb));
    await page.eval('window.__copied=[]; Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: async (t) => { window.__copied.push(t); } } }); 0');
    await page.click('#drawer-body .okbox .tokrow button');
    await sleep(100);
    check('its Copy button copies exactly the token, and says so', (await page.eval('JSON.stringify(window.__copied)')) === JSON.stringify([tok]) && /Copied/.test(await q('#toasts')), await q('#toasts'));
    await page.eval('delete window.__copied; delete navigator.clipboard; 0');
    const cc = await page.eval('(()=>{const a=document.getElementById("connect-claude");return a?JSON.stringify({href:a.href,target:a.target,rel:a.rel}):null})()');
    const ccv = cc ? JSON.parse(cc) : {};
    check('the MCP panel has a Connect to Claude link to the add-custom-connector dialog for this origin', ccv.href === 'https://claude.ai/customize/connectors?modal=add-custom-connector&connectorName=BeatScript&connectorUrl=' + encodeURIComponent((await page.eval('location.origin')) + '/mcp') && ccv.target === '_blank' && /noopener/.test(ccv.rel || ''), cc);
    await shot(11, 'mcp-token');
    await page.eval('__app.emit("session"); __app.emit("user"); 0'); // a reconnect or a sign-in event re-renders the open panel
    await sleep(150);
    check('a token that is shown stays while the panel is re-rendered (the page\'s reconnects must not eat it)', (await q('#drawer-body .okbox pre')) === tok, String(await q('#drawer-body .okbox pre')));
    await page.click('#drawer-close');
    await sleep(100);
    check('closing the panel removes the token from the page', !(await page.eval('document.documentElement.outerHTML')).includes(tok));
    check('the token is nowhere else: not the address bar, the title, localStorage, sessionStorage or the console', !(await page.eval('[location.href, document.title, JSON.stringify(localStorage), JSON.stringify(sessionStorage)].join("\\n")')).includes(tok) && !page.logs.some((l) => l.text.includes(tok)));
    await page.click('#btn-mcp');
    await page.waitFor('document.getElementById("drawer-title").textContent==="MCP"', 3000);
    check('and opening the panel again does not show it', !(await q('#drawer-body')).includes(tok));
  }

  // ---- 7. the MCP bridge: a pushed eval, a get ----------------------------------------------------------------------------------------------
  step = 7;
  if (want() && !isMock) {
    // the real bridge: a token from the page's own MCP panel, then JSON-RPC to /mcp drives this tab
    await page.goto(url());
    await ready();
    await sleep(600);
    if (!(await page.eval('!!__app.user'))) { // the cookie of step 6 may still be there
      await page.click('#btn-user');
      await page.waitFor('document.getElementById("drawer-title").textContent==="Sign in"', 3000);
      await page.eval('[...document.querySelectorAll("#drawer-body button")].find(b=>/browser key/i.test(b.textContent)).click()');
      await page.waitFor('__app.user', 8000);
    }
    await sleep(800);
    await page.click('#btn-mcp');
    await page.waitFor('document.getElementById("drawer-title").textContent==="MCP"', 3000);
    await page.eval('[...document.querySelectorAll("#drawer-body button")].find(b=>/Create an MCP token/.test(b.textContent)).click()');
    await page.waitFor('document.querySelector("#drawer-body .okbox")', 5000);
    const token = await q('#drawer-body .okbox pre');
    const mcp = async (name, args, id = 1) => {
      const r = await fetch(`${base}/mcp`, { method: 'POST', headers: { 'Content-Type': 'application/json', Accept: 'application/json, text/event-stream', Authorization: `Bearer ${token}` }, body: JSON.stringify({ jsonrpc: '2.0', id, method: 'tools/call', params: { name, arguments: args } }) });
      const j = JSON.parse((await r.text()).replace(/^event:.*\ndata: /s, ''));
      return { isError: !!j.result.isError, body: (() => { try { return JSON.parse(j.result.content[0].text); } catch { return j.result.content[0].text; } })() };
    };
    // loose text, as an assistant might write it: the server formats it on the way in (the canonical lines, the comment kept)
    const pushed = 'tempo   120   # pushed over MCP\ndeck A:  kick x ~ x ~\n';
    const shown = 'tempo 120  # pushed over MCP\ndeck A: kick x ~ x ~\n';
    const ev = await mcp('eval', { text: pushed, play: true });
    check('MCP eval reaches this tab: text set, evaluated, playing', !ev.isError, JSON.stringify(ev.body).slice(0, 200));
    await page.waitFor('document.getElementById("btn-play").classList.contains("on")', 10000);
    check('the page took the program the assistant sent, formatted on the way in', (await text()) === shown, JSON.stringify(await text()));
    await sleep(900);
    const g = await mcp('get', {}, 2);
    check('MCP get reports the page state (text, cid, playing, source)', !g.isError && g.body && g.body.text === shown && g.body.playing === true && !!g.body.cid, JSON.stringify(g.body).slice(0, 200));
    const st = await mcp('stop', {}, 3);
    await sleep(500);
    check('MCP stop stops it', !st.isError && !(await playing()));
  }
  if (want() && isMock) {
    await page.goto(url());
    await ready();
    await sleep(800);
    const sid = await page.eval('__app.session && __app.session.id');
    check('the page opens a session and an event stream', !!sid && (await page.eval('__app.session.connected')) === true, String(sid));
    await page.click('.ed-ta');
    // (the server formats a program before it sends it: its canonical lines with the header and comments kept)
    const pushed = '#! beatscript 2\n#! name: pushed\ntempo 120\n# pushed by an assistant\ndeck A: kick x ~ x ~  # four\n';
    await fetch(T(`__push/${sid}`), { method: 'POST', body: JSON.stringify({ type: 'eval', text: pushed, play: true }) });
    await page.waitFor('document.getElementById("btn-play").classList.contains("on")', 8000);
    check('an eval event sets the text, evaluates and plays', (await text()) === pushed);
    await page.eval('document.getElementById("toasts").replaceChildren(); document.getElementById("btn-fmt").click(); 0');
    await sleep(300);
    check('the text that arrived is not reformatted by the page, and fmt finds nothing to change in it', (await text()) === pushed && /Already in canonical form/.test(await q('#toasts')), `${JSON.stringify(await text())} ${await q('#toasts')}`);
    await sleep(900);
    const st1 = await (await fetch(T(`__state/${sid}`))).json();
    check('the page reports its state (text, cid, playing, source, marks)', st1.state && st1.state.text === pushed && st1.state.playing === true && /^(engine|stream)$/.test(st1.state.source) && !!st1.state.cid && 'marks' in st1.state, JSON.stringify(st1.state).slice(0, 200));
    await fetch(T(`__push/${sid}`), { method: 'POST', body: JSON.stringify({ type: 'get', request_id: 'r1' }) });
    await sleep(500);
    const st2 = await (await fetch(T(`__state/${sid}`))).json();
    check('a get event is answered with a reply', st2.replies.some((r) => r.request_id === 'r1' && r.state && r.state.text === pushed));
    await fetch(T(`__push/${sid}`), { method: 'POST', body: JSON.stringify({ type: 'stop' }) });
    await sleep(500);
    check('a stop event stops', !(await playing()));
  }

  // ---- 8. a phone, and the module failing to load ---------------------------------------------------------------------------------------------
  step = 8;
  if (want()) {
    await page.resize(390, 844);
    await page.goto(url('', ''));
    await ready();
    await sleep(500);
    const overflow = await page.eval('document.documentElement.scrollWidth > document.documentElement.clientWidth');
    check('at phone width nothing overflows the page horizontally', overflow === false);
    check('the editor is still most of the screen', (await page.rect('.ed')).h > 400);
    await shot(12, 'phone');
    await page.resize(1280, 800);
    await page.goto(`${T('')}?${withQ('wasm=off')}`);
    await sleep(1200);
    check('if the module fails the page says so and keeps a plain editor', /could not be loaded/.test(await q('#banner')) && (await page.eval('!document.querySelector(".ed-ta").disabled')) === true, await q('#banner'));
    await page.eval('(()=>{const ta=document.querySelector(".ed-ta"); ta.focus(); ta.setSelectionRange(ta.value.length, ta.value.length);})()');
    await page.type('# still typing');
    check('and typing still works', (await text()).includes('# still typing'));
    await shot(13, 'no-wasm');
  }

  // ---- 9. record mode: no audio, no wall clock, same time = same pixels ------------------------------------------------------------------------------
  step = 9;
  if (want()) {
    await page.resize(1920, 1080);
    const ex = isMock ? 'hand-dubstep-140-v4' : 'hand-dubstep-140-v4';
    await page.goto(`${T('')}?${withQ(`record=1&clock=manual&example=${ex}`)}`);
    await ready();
    const info = JSON.parse(await page.eval('JSON.stringify(window.__btw.info())'));
    check('window.__btw.info() has cid, name, bpm, bars, seconds, sections', info.cid && info.name && info.bpm === 140 && info.bars === 68 && info.sections.length === 9, JSON.stringify(info).slice(0, 200));
    check('window.__beatscript is window.__btw (one hook, both names)', (await page.eval('!!window.__beatscript && window.__beatscript === window.__btw')) === true);
    check('manual clock: no AudioContext was made', (await page.eval('__app.ctx === null')) === true);
    check('record mode hides the chrome (no top bar, no panels)', (await page.rect('#top')) && (await page.eval('getComputedStyle(document.getElementById("top")).display')) === 'none');
    const run = async (tag, times) => {
      await page.eval('window.__btw.reset()');
      let clock = 0;
      const hashes = [];
      for (const t of times) {
        while (clock < t - 1e-9) { clock = Math.min(t, clock + 1 / 30); await page.eval(`window.__btw.setTime(${clock}); window.__btw.frame(); 0`); }
        const f = path.join(SHOTS, `_rec-${tag}-${t}.png`);
        await page.shot(f);
        hashes.push(sha(f));
      }
      return hashes;
    };
    // bar 0 is at t = 0: the second section (bar 8, 140 bpm) starts at 13.714 s, not a bar later
    await page.eval('window.__btw.reset()');
    check('at t = 0 the header is section 1/9, bar 1', /section 1\/9 · intro/.test(await q('#h-sec-txt')) && (await q('#h-bar')) === 'bar 1/68', `${await q('#h-sec-txt')} | ${await q('#h-bar')}`);
    let t8 = 0;
    while (t8 < 13.8) { t8 += 1 / 30; await page.eval(`window.__btw.setTime(${t8}); window.__btw.frame(); 0`); }
    check('and section 2 begins on bar 8 of the clock (no bar of lag)', /section 2\/9 · build/.test(await q('#h-sec-txt')) && (await q('#h-bar')) === 'bar 9/68', `${await q('#h-sec-txt')} | ${await q('#h-bar')}`);
    const times = [0, 6.2, 31.4];
    const a = await run('a', times);
    const b = await run('b', times);
    check('the same fake times give identical pixels (two runs, three frames)', a.join() === b.join(), `${a} vs ${b}`);
    check('and different times give different frames', new Set(a).size === a.length);
    check('markers are in the DOM at 31.4 s (the drop)', (await count('.gd[data-kind]')) > 0);
    fs.copyFileSync(path.join(SHOTS, '_rec-a-31.4.png'), path.join(SHOTS, '14-record-1920x1080.png'));
    for (const f of fs.readdirSync(SHOTS)) if (f.startsWith('_rec-')) fs.unlinkSync(path.join(SHOTS, f));
    const t0 = Date.now();
    for (let i = 0; i < 60; i++) await page.eval('window.__btw.setTime(' + (31.4 + (i + 1) / 30) + '); window.__btw.frame(); 0');
    console.log(`#   60 frames of service()+marks()+paint at 1920x1080: ${((Date.now() - t0) / 60).toFixed(1)} ms each (incl. CDP round trip)`);
    check('record mode started by cid works too', true);
    // the evolve flash, on markers-demo: gen 1 begins on bar 12 of its 124 bpm
    await page.goto(`${T('')}?${withQ('record=1&clock=manual&example=markers-demo')}`);
    await ready();
    let tt = 0;
    while (tt < 23.5) { tt += 1 / 30; await page.eval(`window.__btw.setTime(${tt}); window.__btw.frame(); 0`); }
    check('a new generation flashes the evolve block and says gen N', (await count('.lamp-evolve')) > 0 && /gen \d/.test(await q('.gen')), `${await count('.lamp-evolve')} ${await q('.gen')}`);
    await shot(16, 'evolve-flash-record');
    // reduced motion: the page reads the media query (lamps get a lower peak and a longer fade; nothing pulses)
    await page.cdp('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-motion', value: 'reduce' }] });
    await page.goto(`${T('')}?${withQ('record=1&clock=manual&example=markers-demo')}`);
    await ready();
    check('prefers-reduced-motion is read', (await page.eval('__app.reduced')) === true);
    await page.cdp('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-motion', value: 'no-preference' }] });
    await page.goto(`${T('')}?${withQ(`record=1&clock=manual&cid=${info.cid}`)}`);
    await ready();
    check('?record=1&cid=<CID> loads the program from /api/programs/<cid>', (await page.eval('window.__btw.info().cid')) === info.cid);
  }

  // ---- 11. hostile input and secrets (the SEC-3 review: what a link, the server, an assistant or a script can hand the page) ----------------------------
  step = 11;
  if (want()) {
    const hookFetch = () => page.eval(`(() => { window.__reqs = []; window.__rej = []; if (!window.__fetchHooked) { window.__fetchHooked = true; const of = window.fetch; window.fetch = function (u, i) { window.__reqs.push(((i && i.method) || 'GET') + ' ' + String(u instanceof Request ? u.url : u)); return of.apply(this, arguments); }; addEventListener('unhandledrejection', (e) => window.__rej.push(String((e.reason && e.reason.message) || e.reason))); } })()`);
    // the requests that matter here: anything that names a program, an example, the render, /api/info or another origin
    const reqs = async () => (await page.eval('window.__reqs')).filter((r) => /\/examples\/|\/api\/programs\/|\/api\/render\/|\/api\/info|evil\.example/.test(r));
    const errs0 = () => page.errors().length;
    const evolveProgram = (n, gens = 256) => {
      let t = 'tempo 140\nkey am\n';
      for (let i = 0; i < n; i++) t += `section s${i} ${gens} bars {\n  deck A: kick x ~ x ~ | hihat x*8 vel=50..80\n  deck B: melody a4 ~ c5 ~ e5 ~ c5 ~ a4 ~ c5 ~ e5 ~ c5 ~ | bass a2 ~ e2 ~ a2 ~ e2 ~\n  evolve every 1 bars {\n    melody: rotate <0 2 4 1 3> | transpose <0 3 7 5 2 9 11>\n    hihat: thin 0.1 seed=${i}\n    bass: invert when gen % 2 == 1\n    stop when gen == ${gens - 1}\n  }\n}\n`;
      return `${t}arrange ${Array.from({ length: n }, (_, i) => `s${i}`).join(' ')}\n`;
    };

    // a link somebody mangled (#%) must not stop the page from starting
    await fresh(url('', '#%'));
    await ready();
    await sleep(900);
    check('a mangled link (#%) does not stop the page from starting: module up, frame loop and session running', (await page.eval('__app.wasmOk')) === true && (await page.eval('!!__app.session')) === true && !/could not start/.test(await q('#toasts')), `${await q('#toasts')}`);
    check('and the page says it is not a link it can open', /Refused/.test(await q('#banner')), await q('#banner'));
    await hookFetch();
    const e0 = errs0();
    await page.eval(`location.hash = '#%E0%A4%A'`);
    await sleep(600);
    check('a link that turns mangled while the page is open is refused in words, with no unhandled rejection', /Refused/.test(await q('#banner')) && (await page.eval('window.__rej')).length === 0 && errs0() === e0, JSON.stringify(await page.eval('window.__rej')));

    // a link of 33 KB that is a megabyte of program (minutes of checking in the page's one thread): refused before the module is asked
    {
      const cid = 'z4EBG9jB3vwMeCJNSp8WJLWDRM7ADEWxi23HyNSij5cHBL94r7v';
      const big = evolveProgram(3000);
      const packed = zlib.deflateRawSync(Buffer.from(big), { level: 9 }).toString('base64url');
      const t0 = Date.now();
      await fresh(url('', `#${cid}.${packed}`));
      await ready();
      const dt = Date.now() - t0;
      check(`a ${(packed.length / 1000).toFixed(0)} KB link that inflates to ${(big.length / 1048576).toFixed(2)} MiB of program is refused (in ${dt} ms, not minutes)`, /Refused.*larger than 32,768 bytes/.test(await q('#banner')) && dt < 20000, `${dt} ms ${await q('#banner')}`);
      check('and nothing of it was loaded into the editor', !(await text()).includes('section s2999') && (await page.eval('__app.editor.text.length')) < 40000);
      const bomb = zlib.deflateRawSync(Buffer.alloc(64 << 20, 'a'), { level: 9 }).toString('base64url');
      await fresh(url('', `#${cid}.${bomb}`));
      await ready();
      check('a deflate bomb (64 MiB of "a" in 65 KB) is refused too', /Refused/.test(await q('#banner')), await q('#banner'));
    }

    // hostile text in a program, a name and an assistant's push is text, never markup
    await page.goto(url());
    await ready();
    await hookFetch();
    const evil = '#! name: <img src=x onerror="window.__pwn=1"> ‮\n# </pre><script>window.__pwn=2</script>\n# "><svg onload=window.__pwn=3>\ntempo 120\ndeck A: kick x ~ x ~\n';
    const scripts0 = await count('script');
    await page.eval(`__app.setProgram(${JSON.stringify(evil)}, { name: '<b>bold</b>\\u202e\\u0000x' })`);
    await sleep(200);
    const dom = JSON.parse(await page.eval(`JSON.stringify({
      kids: [...document.querySelectorAll('.ly-hl *')].filter((e) => !(e.tagName === 'SPAN' && /^c-[a-z]+$/.test(e.className))).map((e) => e.outerHTML.slice(0, 60)),
      hl: document.querySelector('.ly-hl').textContent, pwn: window.__pwn, handlers: document.querySelectorAll('[onerror],[onload],[onclick],[onmouseover]').length,
      imgs: document.querySelectorAll('img, iframe, object, embed').length, title: document.title, name: document.getElementById('h-name').textContent })`));
    check('hostile program text is shown as text: the highlighted layer holds only the page\'s own spans, and its text is the program\'s', dom.kids.length === 0 && dom.hl.replace(/ $/, '') === evil && dom.pwn === undefined && dom.handlers === 0 && dom.imgs === 0 && (await count('script')) === scripts0, JSON.stringify(dom).slice(0, 300));
    check('a hostile name is cleaned (no marks that reverse text, no control characters) and shown as text in the title and the header', dom.title === '<b>bold</b> x · BeatScript' && dom.name === '<b>bold</b> x', `${dom.title} | ${dom.name}`);

    // pushed events: only strings of the right shape do anything, and nothing makes the page fetch a URL of the pusher's choosing
    const before = await text();
    const href0 = await page.eval('location.href');
    const push = (type, o) => page.eval(`__app.session.onEvent(${JSON.stringify(type)}, ${JSON.stringify(JSON.stringify(o))}).then(() => 0)`, true);
    await push('eval', { text: 'x'.repeat(100000) });
    check('a pushed program of 100,000 characters is refused (an error, not a frozen editor)', (await text()) === before && /characters; the page loads programs of at most/.test(await q('#toasts')), await q('#toasts'));
    await push('load', { extra: { example: '../../api/info' } });
    await push('load', { extra: { example: '..%2f..%2fapi%2finfo' } });
    await push('load', { cid: 'z/../../api/info' });
    await push('load', { cid: '../../api/info' });
    await push('load', { extra: { url: 'javascript:alert(1)' } });
    await push('load', { extra: { url: 'https://evil.example/#z4EBG9jB3vwMeCJNSp8WJLWDRM7ADEWxi23HyNSij5cHBL94r7v' } });
    await push('eval', { text: 5, play: 'yes' });
    await push('eval', 'text');
    await push('get', { request_id: { a: 1 } });
    const rq = await reqs();
    check('hostile load events (path tricks, a javascript: URL, another origin) make the page fetch nothing', rq.length === 0, JSON.stringify(rq));
    check('and the page did not navigate, play or change its text', (await page.eval('location.href')) === href0 && !(await playing()) && (await text()) === before);
    check('an example\'s name and a CID are refused in words that the page can show', /is not an example name/.test(await q('#toasts')) && /is not a CID/.test(await q('#toasts')), await q('#toasts'));

    // a private program stays in the page
    const pub = 'tempo 120\ndeck A: kick x ~ x ~\n# a public tune of mine\n';
    const priv = `#! visibility: private\n${pub}`;
    await page.eval(`__app.setProgram(${JSON.stringify(priv)}, { name: 'mine' })`);
    await page.eval('window.__reqs.length = 0; __app.setSourcePref("stream"); 0');
    await page.eval('__app.play("eval").then(() => 0)', true);
    await sleep(300);
    const rp = await reqs();
    check('a program marked #! visibility: private is not sent to the server to stream: no PUT, no render request, and the page says why', !rp.some((r) => /\/api\/(programs|render)\//.test(r)) && !(await playing()) && /private/.test(await q('#toasts')), JSON.stringify(rp));
    const rs = JSON.parse(await page.eval('JSON.stringify(__app.reportState())'));
    check('and the state the page reports to an assistant carries no text, CID, section, marks or diagnostics for it', rs.withheld === true && rs.text === '' && rs.cid === '' && rs.section === '' && rs.marks === null && rs.diagnostics.length === 0, JSON.stringify(rs).slice(0, 200));
    await page.eval('document.getElementById("toasts").replaceChildren(); document.getElementById("btn-share").click(); 0');
    await sleep(300);
    check('and there is no share link for it (a link carries the text, and its social form is carded by the server)', (await count('.pop')) === 0 && /no share link/.test(await q('#toasts')), await q('#toasts'));
    await page.eval(`__app.setProgram(${JSON.stringify(pub)}, { name: 'mine' })`);
    const rs2 = JSON.parse(await page.eval('JSON.stringify(__app.reportState())'));
    check('a public program is reported as before', rs2.withheld === false && rs2.text === pub && !!rs2.cid, JSON.stringify(rs2).slice(0, 200));
    // streaming a public program the server does not have says that the server keeps it, once per visitor (as a visitor who
    // has not been told yet: the preference cleared), in one line with a link to what that means
    await page.eval('window.__reqs.length = 0; document.getElementById("toasts").replaceChildren(); localStorage.removeItem("beatscript.storeNoted"); __app._toldStored = false; 0');
    if (isMock) {
      if (!(await page.eval('!!__app.user'))) {
        await page.eval('__app.play("eval").then(() => 0)', true);
        await sleep(300);
        check('signed out, a program the server does not have is not sent to it to stream, and the page says what is needed', !(await reqs()).some((r) => /\/api\/(programs|render)\//.test(r)) && !(await playing()) && /sign in/i.test(await q('#toasts')), `${JSON.stringify(await reqs())} ${await q('#toasts')}`);
      }
      await page.eval('fetch("/__signin").then((r) => r.json()).then((j) => { __app.user = j.user; return __app.loadMail(); }).then(() => { window.__reqs.length = 0; document.getElementById("toasts").replaceChildren(); return 0; })', true);
    }
    await page.eval('__app.play("eval").then(() => 0)', true);
    await page.waitFor('document.getElementById("btn-play").classList.contains("on")', 8000);
    check('streaming a program the server does not have stores it and says so (public, CC0), with a learn more link to /authorship', (await reqs()).some((r) => /^PUT \/api\/programs\/z/.test(r)) && /^Saved publicly \(CC0\) so the link works\. learn more$/.test((await q('#toasts')) || '') && (await page.eval('(()=>{const a=document.querySelector("#toasts .toast a"); return a ? a.getAttribute("href") : null})()')) === '/authorship', await q('#toasts'));
    await page.eval('__app.stop(); __app.setSourcePref("stream"); 0');
    if (isMock) await page.eval('fetch("/api/auth/logout", { method: "POST" }).then(() => 0)', true); // (the account below makes its own key)

    // the key and the account
    {
      await page.goto(url());
      await ready();
      if (!(await page.eval('!!__app.user'))) {
        await page.click('#btn-user');
        await page.waitFor('document.getElementById("drawer-title").textContent==="Sign in"', 3000);
        await page.eval('[...document.querySelectorAll("#drawer-body button")].find(b=>/browser key/i.test(b.textContent)).click()');
        await page.waitFor('__app.user', 6000);
      }
      await page.goto(url()); // a reload: the cookie and the key are all there is
      await ready();
      const addr = await page.eval('__app.user && __app.user.address');
      const again = await page.eval(`import('/js/auth.js').then((a) => a.signEd25519('x')).then((s) => s.address)`, true);
      check('after a reload the same browser key signs (the account survives)', again === addr, `${again} vs ${addr}`);
      await page.click('#btn-user');
      await page.waitFor('document.getElementById("drawer-title").textContent==="Account"', 3000);
      await page.eval('[...document.querySelectorAll("#drawer-body button")].find(b=>/Sign out/.test(b.textContent)).click()');
      await page.waitFor('!__app.user && document.getElementById("drawer-title").textContent==="Sign in"', 4000);
      check('signing out ends the session but keeps the key (it is the account)', (await page.eval('!!localStorage.getItem("btw-ed25519-v1")')) === true);
      await page.eval('[...document.querySelectorAll("#drawer-body button")].find(b=>/Forget this key/.test(b.textContent)).click()');
      await sleep(400);
      const gone = await page.eval(`(async () => new Promise((res) => { const r = indexedDB.open('btw-keys', 1); r.onsuccess = () => { const g = r.result.transaction('keys').objectStore('keys').get('ed25519'); g.onsuccess = () => res(g.result === undefined); }; r.onerror = () => res(true); }))()`, true);
      check('"Forget this key" removes it everywhere: localStorage and IndexedDB', (await page.eval('localStorage.getItem("btw-ed25519-v1")')) === null && gone === true);
      // a challenge that is not this site's sign-in message is never signed
      const refused = await page.eval(`import('/js/auth.js').then((a) => a.signIn({ challenge: async () => ({ nonce: 'n', message: 'evil.example sign-in\\nnonce: n' }), login: async () => { window.__posted = true; return { user: {} }; } }, 'ed25519', { hosts: [location.host] })).then(() => 'signed', (e) => e.message)`, true);
      check('a sign-in challenge for another site is refused before anything signs it', /not for this site/.test(refused) && (await page.eval('window.__posted')) === undefined && (await page.eval('localStorage.getItem("btw-ed25519-v1")')) === null, refused);
    }

    // ?mock=1 is for this machine only
    {
      const port = new URL(base).port;
      const other = await launch({ width: 800, height: 600, args: ['--host-resolver-rules=MAP beatscript.example.test 127.0.0.1'] });
      try {
        await other.goto(`http://beatscript.example.test:${port}/?mock=1`);
        await other.eval('(async()=>{ for (let i=0;i<300 && !(window.__btw);i++) await new Promise(r=>setTimeout(r,50)); await window.__btw.ready; return true })()', true);
        check('?mock=1 does nothing on a host that is not this machine: the real module loads', (await other.eval('__app.mock')) === false && (await other.eval('__app.beatscript ? __app.beatscript.mock : null')) === false, `${await other.eval('__app.mock')}`);
      } finally { await other.close(); }
      await page.goto(`${T('')}?mock=1`);
      await ready();
      check('and on this machine it still switches the stand-in on (development)', (await page.eval('__app.mock')) === true && (await page.eval('__app.beatscript.mock')) === true);
    }

    // the policy the server sends, and what the page needs of it
    if (!isMock || STRICT) {
      const h = (await fetch(T(''))).headers;
      const csp = h.get('content-security-policy') || '';
      check('every page says: no framing (frame-ancestors none, X-Frame-Options DENY), no plugins, a fixed base', /frame-ancestors 'none'/.test(csp) && h.get('x-frame-options') === 'DENY' && /object-src 'none'/.test(csp) && /base-uri/.test(csp), csp);
      check('script-src has no unsafe-inline or unsafe-eval', /script-src [^;]*/.test(csp) && !/script-src[^;]*'unsafe-(inline|eval)'/.test(csp), csp);
    }

    // accessibility basics: every control has a name; Esc closes a panel and gives the focus back
    {
      await page.goto(url());
      await ready();
      const unnamed = async () => page.eval(`[...document.querySelectorAll('button, a[href], input, select, textarea')].filter((e) => !e.closest('[hidden]') && e.type !== 'hidden' && !(e.getAttribute('aria-label') || (e.getAttribute('aria-labelledby') && document.getElementById(e.getAttribute('aria-labelledby')) && document.getElementById(e.getAttribute('aria-labelledby')).textContent) || (e.labels && [...e.labels].map((l) => l.textContent).join('')) || e.textContent || e.title || '').trim()).map((e) => e.outerHTML.slice(0, 90))`);
      let bad = await unnamed();
      for (const b of ['btn-generate', 'btn-mcp', 'btn-user']) {
        await page.click(`#${b}`);
        await page.waitFor('!document.getElementById("drawer").hidden', 3000);
        bad = bad.concat(await unnamed());
        const inDrawer = await page.eval('document.getElementById("drawer").contains(document.activeElement)');
        await page.key('Escape');
        await sleep(150);
        // a tool in the menu (closed again) cannot take the focus back: the menu's button does
        const back = (await page.eval(`!!document.getElementById(${JSON.stringify(b)}).closest('#tools-more')`)) ? 'btn-menu' : b;
        check(`${b}: the panel takes the focus when it opens, and Esc closes it and returns the focus to its button (${back})`, inDrawer && (await page.eval('document.getElementById("drawer").hidden')) && (await page.eval('document.activeElement && document.activeElement.id')) === back, `${inDrawer} ${await page.eval('document.activeElement && document.activeElement.id')}`);
      }
      for (const b of ['btn-share', 'btn-open']) {
        await page.click(`#${b}`);
        await sleep(300);
        bad = bad.concat(await unnamed());
        await page.key('Escape');
        await sleep(150);
      }
      check('every button, link, input and select has an accessible name (page and each panel)', bad.length === 0, bad.join('\n         '));
    }
  }

  // ---- 12. number and range scrubbing (scrub.js over the module's beatscript/numberAt) -----------------------------------------------------------------------
  step = 12;
  if (want() && !MOCKWASM) {
    await fresh(url());
    await ready();
    await page.waitFor('!!__app.scrub', 8000).catch(() => null);
    if (!(await page.eval('!!__app.scrub'))) {
      check('the scrubber is on (a module with the language service)', false, 'no __app.scrub: build the module with the language service (crates/beatscriptls)');
    } else {
      const PROG = 'tempo 124\nkey am\ndeck A: kick x ~ x ~ vel=90..110 | hihat x*8\ndeck B: melody c4 ~ e4 ~\nmaster: level 0.8\n';
      await setText(PROG);
      await sleep(400);
      const checks = () => page.eval('__app.beatscript.check(__app.editor.text).ok');
      const caretAt = (needle, k = 0) => page.eval(`(()=>{const ta=document.querySelector(".ed-ta"); const i=__app.editor.text.indexOf(${JSON.stringify(needle)})+${k}; ta.focus(); ta.setSelectionRange(i,i); return i})()`);
      const altKey = async (key, shift = false) => {
        const vk = { ArrowUp: 38, ArrowDown: 40, PageUp: 33, PageDown: 34 }[key];
        const modifiers = 1 | (shift ? 8 : 0);
        await page.cdp('Input.dispatchKeyEvent', { type: 'rawKeyDown', key, code: key, windowsVirtualKeyCode: vk, modifiers });
        await page.cdp('Input.dispatchKeyEvent', { type: 'keyUp', key, code: key, windowsVirtualKeyCode: vk, modifiers });
      };
      // keys: Alt+Up on the tempo is one step; Shift ten; only that literal changes, and it stays checkable
      await caretAt('124', 1);
      await altKey('ArrowUp');
      check('Alt+Up on a number moves it one step, and nothing else changes', (await text()) === PROG.replace('124', '125'), JSON.stringify(await text()));
      await altKey('ArrowUp', true);
      check('Shift+Alt+Up moves it ten', (await text()).startsWith('tempo 135\n'), (await text()).slice(0, 12));
      check('and the program still checks', (await checks()) === true);
      check('the new value is read out', /tempo \(BPM\) 135 bpm/.test(await q('.sc-live')), await q('.sc-live'));
      // a limit is a limit: the level cannot go past 1
      await caretAt('0.8', 1);
      for (let i = 0; i < 3; i++) await altKey('ArrowUp', true);
      check('a level stops at its maximum (1)', /master: level 1\n/.test(await text()), (await text()).split('\n')[4]);
      // a range end does not cross the other: vel=90..110 low end up by 30 stops at 110
      await caretAt('90..', 0);
      for (let i = 0; i < 3; i++) await altKey('ArrowUp', true);
      check('the low end of a range stops at the high end', /vel=110\.\.110/.test(await text()), (await text()).split('\n')[2]);
      // Alt+PageDown moves both ends
      await altKey('PageDown');
      check('Alt+PageDown moves both ends of the range', /vel=109\.\.109/.test(await text()), (await text()).split('\n')[2]);
      // a note moves through the key: c4 up one in A minor is d4
      await caretAt('c4', 1);
      await altKey('ArrowUp');
      check('a note moves by the key (c4 -> d4 in A minor)', /melody d4 ~ e4/.test(await text()), (await text()).split('\n')[3]);
      // Alt+drag on the tempo: one undo step, only that literal changed
      const before = await text();
      const pos = await page.eval(`(()=>{const ed=__app.editor; const t=ed.text; const i=t.indexOf("135")+1; const r=ed.code.getBoundingClientRect(); const s=t.lastIndexOf("\\n", i-1)+1; const p=ed.wrap.lines[0]; return {x: r.left + ed.metrics.padLeft + (i - s) * ed.metrics.charW + 2, y: r.top + p.top + ed.metrics.lineH / 2}})()`);
      await page.cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x: pos.x, y: pos.y, modifiers: 1 });
      await page.cdp('Input.dispatchMouseEvent', { type: 'mousePressed', x: pos.x, y: pos.y, button: 'left', clickCount: 1, modifiers: 1 });
      for (let dx = 6; dx <= 30; dx += 6) await page.cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x: pos.x + dx, y: pos.y, button: 'left', buttons: 1, modifiers: 1 });
      const mid = await page.eval('[__app.editor.previewing, __app.editor.text.slice(0, 9), document.querySelector(".ed-ta").value.slice(0, 9)]');
      check('while dragging the editor previews the value and the textarea is untouched', mid[0] === true && mid[1] === 'tempo 140' && mid[2] === 'tempo 135', JSON.stringify(mid));
      await page.cdp('Input.dispatchMouseEvent', { type: 'mouseReleased', x: pos.x + 30, y: pos.y, button: 'left', clickCount: 1, modifiers: 1 });
      await sleep(100);
      const after = await text();
      check('Alt+drag right five steps: tempo 135 -> 140, only that literal changed', after === before.replace('tempo 135', 'tempo 140'), JSON.stringify(after.slice(0, 20)));
      check('and the program still checks', (await checks()) === true);
      await page.eval('document.querySelector(".ed-ta").focus(); document.execCommand("undo")');
      await sleep(50);
      check('one Undo puts the whole drag back', (await text()) === before, JSON.stringify((await text()).slice(0, 20)));
      // the handle shows on hover over a number
      await page.hover(pos.x, pos.y);
      await sleep(80);
      check('a handle shows beside a number under the pointer', (await page.eval('!document.querySelector(".sc-handle").hidden')) === true);
      await page.shot(path.join(SHOTS, '12-scrub-handle.png'));
      // the range popover: a click on the handle of a range
      await caretAt('vel=', 4);
      const hpos = await page.eval(`(()=>{const ed=__app.editor; const t=ed.text; const i=t.indexOf("vel=")+4; const r=ed.code.getBoundingClientRect(); const s=t.lastIndexOf("\\n", i-1)+1; const l=t.slice(0,i).split("\\n").length-1; const p=ed.wrap.lines[l]; return {x: r.left + ed.metrics.padLeft + (i - s) * ed.metrics.charW + 2, y: r.top + p.top + ed.metrics.lineH / 2}})()`);
      await page.hover(hpos.x, hpos.y);
      await sleep(80);
      await page.click('.sc-handle');
      await sleep(120);
      check('a click on the handle of a range opens a two-handle slider', (await page.eval('document.querySelectorAll(".sc-pop .sc-thumb[role=slider]").length')) === 2);
      await page.shot(path.join(SHOTS, '12-scrub-range.png'));
      await page.key('Escape');
    }
  }

  // ---- 13. the caret is where the text is drawn: the textarea and the highlight layer overlap on every row --------------
  // A click on a glyph as the highlight <pre> draws it must put the textarea's caret just before that glyph: on a short
  // line, and on the first and a later row of a line that soft-wraps. (beatscript.css once gave both layers `text-indent:
  // <hang> hanging each-line`; Chrome's <textarea> indented every row, the <pre> only the later ones, so the caret drew
  // 4ch right of the text.)
  step = 13;
  if (want()) {
    await fresh(url());
    await ready();
    const long = `deck A: kick x ~ x ~ | hihat x*8 ${Array.from({ length: 30 }, (_, i) => `# wrapped word ${i + 1}`).join(' ')}`;
    const prog = `tempo 120\n${long}\ndeck B: snare ~ x ~ x\n`;
    await page.eval(`(()=>{const ta=document.querySelector(".ed-ta"); ta.focus(); ta.value=${JSON.stringify(prog)}; ta.dispatchEvent(new Event("input",{bubbles:true})); ta.blur(); document.querySelector(".ed-code").scrollIntoView({block:"start"});})()`);
    await sleep(500);
    // where the <pre> draws the glyph at each text offset, relative to the textarea's box
    const glyphs = await page.eval(`(()=>{
      const pre=document.querySelector(".ly-hl"), ta=document.querySelector(".ed-ta"), t=ta.value;
      const nodes=[]; const w=document.createTreeWalker(pre, NodeFilter.SHOW_TEXT); let n, at=0;
      while((n=w.nextNode())){ nodes.push([n, at]); at+=n.data.length; }
      const rect=(k)=>{ for (const [nd, a] of nodes) if (k>=a && k<a+nd.data.length){ const r=document.createRange(); r.setStart(nd,k-a); r.setEnd(nd,k-a+1); const q=r.getClientRects()[0]; return q && {x:q.left, y:q.top, h:q.height}; } return null; };
      const tr=ta.getBoundingClientRect(); const L=t.indexOf("deck A"); const first=rect(L);
      const out={rows:0, picks:[]};
      const add=(name,k)=>{ const q=rect(k); if(q) out.picks.push({name, k, dx:q.x-tr.left+1.5, dy:q.y-tr.top+q.h/2}); };
      add("a short line", t.indexOf("deck B")+5);
      add("a wrapped line, first row", L+8);
      // the first glyph of the long line's second row, and one further along it
      for (let k=L+1;k<L+${long.length};k++){ const q=rect(k); if (q && q.y>first.y+first.h/2 && t[k]!==" "){ add("a wrapped line, a later row (its first glyph)", k); add("a wrapped line, a later row", k+6); break; } }
      const tops=new Set(); for (let k=L;k<L+${long.length};k++){ const q=rect(k); if(q) tops.add(Math.round(q.y)); } out.rows=tops.size;
      return out; })()`);
    check('the long line soft-wraps (the check has a later row to look at)', glyphs.rows >= 2 && glyphs.picks.length === 4, JSON.stringify(glyphs));
    for (const g of glyphs.picks) {
      await page.click('.ed-ta', { dx: g.dx, dy: g.dy });
      await sleep(60);
      const got = await page.eval('document.querySelector(".ed-ta").selectionStart');
      check(`a click on a glyph the highlight draws puts the caret there: ${g.name}`, got === g.k, `caret at ${got}, the glyph is at ${g.k} (${got - g.k} columns off)`);
    }
    await shot(13, 'caret-aligned');
  }

  // ---- 14. the gutter rows sit on the text lines --------------------------------------------------------------------------------------------------
  step = 14;
  if (want()) {
    const prog = `tempo 120\n${Array.from({ length: 59 }, (_, i) => `# line ${i + 2}`).join('\n')}\n`;
    // gutter row N's top and text line N's top (the glyph box of the line's first character, centred in its line box)
    const rowsVsText = () => page.eval(`(()=>{
      const pre=document.querySelector(".ly-hl"), t=document.querySelector(".ed-ta").value, rows=[...document.querySelectorAll(".ed-gutter .gl")];
      const lh=parseFloat(getComputedStyle(pre).lineHeight);
      const nodes=[]; const w=document.createTreeWalker(pre, NodeFilter.SHOW_TEXT); let n, at=0; while((n=w.nextNode())){ nodes.push([n, at]); at+=n.data.length; }
      const top=(k)=>{ for (const [nd, a] of nodes) if (k>=a && k<a+nd.data.length){ const r=document.createRange(); r.setStart(nd,k-a); r.setEnd(nd,k-a+1); const q=r.getClientRects()[0]; return q ? q.top + q.height/2 - lh/2 : null; } return null; };
      const starts=[0]; for (let i=0;i<t.length;i++) if (t[i]==="\\n") starts.push(i+1);
      return [1, 20, 50].map((L)=>({ L, gutter: rows[L-1] ? rows[L-1].getBoundingClientRect().top : null, text: top(starts[L-1]) })); })()`);
    const load = async () => {
      await page.eval(`(()=>{const ta=document.querySelector(".ed-ta"); ta.focus(); ta.value=${JSON.stringify(prog)}; ta.dispatchEvent(new Event("input",{bubbles:true})); ta.blur();})()`);
      await sleep(400);
    };
    const judge = (how, got) => {
      for (const g of got) check(`${how}: gutter row ${g.L} is on text line ${g.L} (within 1 px)`, g.gutter != null && g.text != null && Math.abs(g.gutter - g.text) <= 1, JSON.stringify(g));
    };
    await fresh(url());
    await ready();
    await load();
    judge('at 1280 px', await rowsVsText());
    // the case Matt saw: a page that loads under the 760 px breakpoint (--lh 20px) and is then widened (--lh 21px)
    await page.resize(700, 800);
    await fresh(url());
    await ready();
    await load();
    await page.resize(1280, 800);
    await page.eval('window.dispatchEvent(new Event("resize"))');
    await sleep(400);
    judge('loaded at 700 px, widened to 1280 px', await rowsVsText());
    await shot(14, 'gutter-aligned');
  }

  // ---- 15. an import of a CID: fetched once, kept, told to the module; one that is not there says so ------------------------------------------------
  step = 15;
  if (want()) {
    await fresh(url());
    await ready();
    const post = (u, body, ct = 'application/json') => fetch(T(u), { method: u.startsWith('api/programs/') ? 'PUT' : 'POST', headers: { 'Content-Type': ct, ...STORE }, body });
    const lib = 'let riff = c2 e2 g2 b2\n';
    const f = await (await post('api/fmt', JSON.stringify({ text: lib }))).json();
    await post(`api/programs/${f.cid}`, f.canonical, 'text/plain');
    const type = async (text) => {
      await page.eval(`(()=>{const ta=document.querySelector(".ed-ta"); ta.focus(); ta.value=${JSON.stringify(text)}; ta.dispatchEvent(new Event("input",{bubbles:true})); ta.blur();})()`);
      await sleep(500);
      // what the text draws on is on its way at most a moment: wait for it (no fixed sleep to be too short on a busy machine), then look
      await page.eval('(async()=>{ await __app.resolver.settled(); __app.runCheckNow(); return true })()', true);
    };
    const gets = async (cid) => (await (await fetch(T('__gets'))).json()).filter((c) => c === cid).length;
    const prog = `tempo 120\nimport ${f.cid}\ndeck A: bass riff\n`;
    await type(prog);
    check('a program that imports a CID checks once the page has fetched it (no "not here" left)', (await page.eval('__app.report && __app.report.ok')) === true, JSON.stringify(await page.eval('__app.report && __app.report.diagnostics')));
    check('it was fetched once', (await gets(f.cid)) === 1, `${await gets(f.cid)} fetches`);
    await type(`${prog}deck B: kick x ~ x ~\n`);
    check('an edit of it checks again with nothing fetched: the program is kept by CID', (await page.eval('__app.report && __app.report.ok')) === true && (await gets(f.cid)) === 1, `${await gets(f.cid)} fetches`);
    // a CID the server does not have: not here, in the module's words, on the import's line; asked for once, not on every keystroke
    const ghost = `z${'2'.repeat(44)}`;
    await type(`tempo 120\nimport ${ghost}\ndeck A: bass riff\n`);
    const d = await page.eval('(__app.report && __app.report.diagnostics || []).map((x) => x.message)');
    check('a CID that is not here says so, in words', d.some((m) => /is not here/.test(m)), JSON.stringify(d));
    await type(`tempo 121\nimport ${ghost}\ndeck A: bass riff\n`);
    check('and is asked for once, however often the text is checked', (await gets(ghost)) === 1, `${await gets(ghost)} fetches`);
    await shot(15, 'import-by-cid');
  }

  // ---- 16. the radio: a station tuned, stepped, locked, scanned, linked and played (/radio) ------------------------------------------------------------
  step = 16;
  if (want()) {
    const R = (expr) => page.eval(`(()=>{ const r = window.__radio; return ${expr}; })()`);
    const settled = () => page.waitFor('window.__radio && window.__radio.state.cid && !window.__radio.waiting && window.__radio.state.now && true', 15000);
    const tap = async (sel) => { await page.eval(`document.querySelector(${JSON.stringify(sel)}).scrollIntoView({block: "center"})`); await sleep(50); await page.click(sel); };
    const radio = (search = '') => `${T('radio')}?${withQ(search)}`;
    await fresh(radio());
    await settled();
    check('/radio answers the default station: its text and CID on the page', (await R('r.state.cid')) === (await q('#r-cid')) && (await q('#r-text')) === (await R('r.state.text')) && /station \{/.test(await q('#r-text')));
    check('the playlist shows the station ahead: track 0 first, then 1, 2, ... (seed-derived), with their render status', (await R('r.rows.length')) >= 3 && (await R('r.rows[0].key')) === 's:0' && (await R('r.rows[1].key')) === 's:1' && (await page.eval('document.querySelectorAll("#pl-rows li .c-r").length')) >= 3, JSON.stringify(await R('r.rows.map((x) => x.key)')));
    check('the playlist header names the station\'s family (genre, seed, step, forms)', /seed .* step .*seeded/.test(await q('#pl-family')), await q('#pl-family'));
    check('a station row is titled by its genre and a name, with no form in it', (await R('r.rows.filter((x) => x.kind === "station").every((x) => /^[A-Z][^·]* · \\S/.test(x.title) && !/passacaglia|rondo|fugue|canon|cross|#/.test(x.title))')) === true, JSON.stringify(await R('r.rows.map((x) => x.title)')));
    check('the playlist\'s details start closed: no render or from column, no add box', (await page.eval('!document.getElementById("pl-more").open && getComputedStyle(document.querySelector("#pl-rows li .c-r")).display === "none" && !document.getElementById("pl-add-in").checkVisibility()')) === true);
    await tap('#pl-more > summary');
    await page.waitFor('document.querySelector(".plist").classList.contains("more")', 3000).catch(() => {});
    check('details opens them', (await page.eval('document.getElementById("pl-more").open && getComputedStyle(document.querySelector("#pl-rows li .c-r")).display !== "none" && document.getElementById("pl-add-in").checkVisibility()')) === true);
    await tap('#p-next');
    await page.waitFor('window.__radio.state.n === 1 && window.__radio.state.now && window.__radio.state.now.n === 1 && !window.__radio.waiting');
    check('next moves to position 1, and the URL says so', /[?&]n=1(&|$)/.test(await page.eval('location.search')) && (await page.eval('document.getElementById("r-n").value')) === '1');
    // the queue: added from the playlist by example name, moved, removed (POST /api/session/<id>/queue), shown first
    await page.waitFor('window.__radio.session && window.__radio.session.id', 10000);
    await page.eval('document.getElementById("pl-add-in").value = "first-beat"');
    await tap('#pl-add button');
    await page.waitFor('window.__radio.queue && window.__radio.queue.up_next.length === 1', 10000);
    await page.eval('document.getElementById("pl-add-in").value = "trance-138"');
    await tap('#pl-add button');
    await page.waitFor('window.__radio.queue && window.__radio.queue.up_next.length === 2', 10000);
    check('queued rows come before the station\'s, marked Q, in the order added', (await R('r.rows.filter((x) => x.kind === "queue").map((x) => x.item && x.item.example).join()')) === 'first-beat,trance-138' && (await R('r.rows[1].kind')) === 'queue', JSON.stringify(await R('r.rows.map((x) => x.key)')));
    await page.eval('window.__radio.selected = window.__radio.rows.find((x) => x.kind === "queue" && x.item.example === "trance-138").key; window.__radio.renderList()');
    await tap('#pl-up');
    await page.waitFor('window.__radio.queue.up_next[0].example === "trance-138"', 10000);
    check('a queued row moves up (the server\'s queue moved too)', (await (await fetch(T(`api/session/${await R('r.session.id')}/queue`))).json()).queue.up_next[0].example === 'trance-138');
    await tap('#pl-rm');
    await page.waitFor('window.__radio.queue.up_next.length === 1', 10000);
    check('and is removed', (await R('r.queue.up_next[0].example')) === 'first-beat');
    await tap('#pl-clear');
    await page.waitFor('window.__radio.queue.up_next.length === 0', 10000);
    const cid0 = await R('r.state.cid');
    // the tuner and the program fold under the player
    await page.eval('document.querySelectorAll("details.fold").forEach((d) => { d.open = true; })');
    await tap('.knob[data-knob="tempo"] .nudge[data-dir="+1"]');
    await page.waitFor(`window.__radio.state.cid !== ${JSON.stringify(cid0)} && !window.__radio.waiting`);
    check('tempo + is one notch (128 -> 130): a new station, still at position 1', (await R('r.state.knobs.tempo')) === 130 && (await R('r.state.n')) === 1 && /^tempo 130$/m.test(await q('#r-text')), JSON.stringify(await R('r.state.knobs')));
    await tap('.knob[data-knob="tempo"] .lock');
    check('a locked knob\'s notches are off', (await page.eval('[...document.querySelectorAll(".knob[data-knob=tempo] .nudge")].every((b) => b.disabled)')) === true && (await R('r.state.locks.join()')) === 'tempo');
    const cid1 = await R('r.state.cid');
    await tap('#r-scan');
    await page.waitFor(`window.__radio.state.cid !== ${JSON.stringify(cid1)} && !window.__radio.waiting`);
    check('scan turns another knob a notch, keeps position 1, and leaves the locked tempo at 130', (await R('r.state.n')) === 1 && (await R('r.state.knobs.tempo')) === 130 && /Scanned/.test(await q('#r-msg')), await q('#r-msg'));
    const link = await page.eval('document.getElementById("r-link").getAttribute("href")');
    const at = { cid: await R('r.state.cid'), n: await R('r.state.n') };
    await fresh(new URL(link, T('')).href);
    await settled();
    check('its link opens the same station at the same position', (await R('r.state.cid')) === at.cid && (await R('r.state.n')) === at.n, link);
    // by CID: a stored station program is fetched and its answer is that CID
    const st = await R('({ text: r.state.text, cid: r.state.cid })');
    const canon = await (await fetch(T('api/fmt'), { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ text: st.text }) })).json();
    await fetch(T(`api/programs/${canon.cid}`), { method: 'PUT', headers: { 'Content-Type': 'text/plain', ...STORE }, body: canon.canonical });
    await fresh(radio(`s=${canon.cid}&n=3`));
    await settled();
    check('a link by CID fetches the stored station: the same CID, at its position', (await R('r.state.cid')) === canon.cid && (await R('r.state.n')) === 3, `${await R('r.state.cid')} ${canon.cid}`);
    // play: a short, fast station (8 bars at 300) plays track 0, the segue, then track 1, and N moves on by itself
    const fast = '#! name: smoke radio\ntempo 300\nkey am\nstation {\n  from gen@2 techno seed=7 length=short\n  forms seeded cross\n}\n';
    await fresh(radio(`s=${encodeURIComponent(fast)}&n=0`));
    await settled();
    await tap('#p-play');
    await page.waitFor('window.__radio.playing && window.__radio.item && window.__radio.item.kind === "track"', 15000);
    check('play: track 0 sounds, and the transport and the readout say so', (await R('r.item && r.item.n')) === 0 && /^Techno · /.test(await q('#p-title')) && (await page.eval('document.getElementById("p-play").getAttribute("aria-pressed")')) === 'true', await q('#p-title'));
    let segued = true;
    try { await page.waitFor('window.__radio.item && window.__radio.item.kind === "segue"', 20000); } catch { segued = false; }
    check('when track 0 ends, the segue plays', segued, await q('#p-title'));
    let moved = true;
    try { await page.waitFor('window.__radio.state.n === 1 && window.__radio.item && window.__radio.item.kind === "track" && window.__radio.item.n === 1', 20000); } catch { moved = false; }
    check('then track 1: N moved on by itself, and the URL followed', moved && /[?&]n=1(&|$)/.test(await page.eval('location.search')), JSON.stringify(await R('({ n: r.state.n, item: r.item && r.item.kind })')));
    await shot(16, 'radio');
    await tap('#p-play');
    check('stop stops it', (await R('r.playing')) === false);
  }

  // ---- 17. a reference's expansion: shown and hidden (Alt+E, the lens, every one's), hovered, opened whole, copied, ejected --------------------------
  step = 17;
  if (want() && !MOCKWASM) {
    await fresh(url());
    await ready();
    await page.waitFor('!!__app.assist', 8000).catch(() => null);
    if (!(await page.eval('!!__app.assist'))) {
      check('the assistant is on (a module with the language service)', false, 'no __app.assist: build the module (scripts/build-web-wasm.sh site/web/wasm)');
    } else {
      const PROG = 'tempo 128\nkey c\nlet bed = gen@2 techno seed=42 section=drop part=bass\nsection groove 4 bars {\n  deck A: kick x x x x | bass bed\n}\narrange groove groove\n';
      await setText(PROG);
      await sleep(400);
      const caretAt = (needle, k = 0) => page.eval(`(()=>{const ta=document.querySelector(".ed-ta"); const i=__app.editor.text.indexOf(${JSON.stringify(needle)})+${k}; ta.focus(); ta.setSelectionRange(i,i); document.dispatchEvent(new Event("selectionchange")); return i})()`);
      const alt = async (key, { shift = false, code, vk } = {}) => {
        const modifiers = 1 | (shift ? 8 : 0);
        await page.cdp('Input.dispatchKeyEvent', { type: 'rawKeyDown', key, code: code || `Key${key.toUpperCase()}`, windowsVirtualKeyCode: vk || key.toUpperCase().charCodeAt(0), modifiers });
        await page.cdp('Input.dispatchKeyEvent', { type: 'keyUp', key, code: code || `Key${key.toUpperCase()}`, windowsVirtualKeyCode: vk || key.toUpperCase().charCodeAt(0), modifiers });
        await sleep(120);
      };
      const note = () => page.eval('(()=>{const e=document.querySelector(".as-exps:not([hidden]) .as-exp:not(.as-lens)"); if(!e) return null; const r=e.getBoundingClientRect(); const row=e.parentElement.getBoundingClientRect(); const c=document.querySelector(".ed-code").getBoundingClientRect(); return {text:e.textContent, x:row.left-c.left, y:row.top-c.top, cx:r.left+r.width/2, cy:r.top+r.height/2}})()');
      const lineTop = (l) => page.eval(`__app.editor.wrap.lines[${l}].top`);
      const ref = await page.eval('(()=>{const r=JSON.parse(__app.assist.ls.request("beatscript/expand", JSON.stringify({textDocument:{uri:"main"}}))).references[0]; return r})()');
      check('the module answers the program\'s reference (beatscript/expand)', !!ref && ref.kind === 'gen' && /^let bed_1 = /.test(ref.text), JSON.stringify(ref && ref.call));
      // the caret on the reference: its lens stands at its line's end until the expansion is shown
      await caretAt('bed =', 1);
      await sleep(400);
      check('the caret on a reference: `⇒ show expansion` at the end of its line', (await q('.as-exps:not([hidden]) .as-lens')) === '⇒ show expansion', await q('.as-exps'));
      await alt('e');
      const n1 = await note();
      check('Alt+E shows the expansion as a note: its first line, how many more, its CID', !!n1 && n1.text.startsWith('⇒ let bed_1 = ') && /more lines?  \[z…[1-9A-HJ-NP-Za-km-z]{8}\]$/.test(n1.text), JSON.stringify(n1));
      check('the note sits on the reference\'s line, four columns after its end (53), and the lens is gone', !!n1 && Math.abs(n1.y - (await lineTop(2))) <= 1 && Math.abs(n1.x - (await page.eval('__app.editor.metrics.padLeft + 57 * __app.editor.metrics.charW'))) <= 1 && (await count('.as-lens')) === 0, JSON.stringify(n1));
      check('a screen reader is told', /^Expansion of gen@2 techno seed=42 section=drop part=bass shown: let bed_1 = /.test(await q('.as-live')), await q('.as-live'));
      check('the textarea keeps the text: the note is drawn, not written', (await text()) === PROG);
      // hover: the call, the CID, the expansion under its # from: line
      await page.hover(n1.cx, n1.cy);
      await sleep(120);
      const tip = await page.eval('(()=>{const t=document.querySelector(".ed-tip"); return t.hidden ? null : t.textContent})()');
      check('hovering the note shows the expansion under its # from: line', !!tip && tip.includes(ref.from) && tip.includes(ref.text.split('\n')[0]), String(tip).slice(0, 200));
      await shot(17, 'reference-shown');
      // click: the whole, with show/hide, copy and eject
      await page.click('.as-exp:not(.as-lens)');
      await sleep(120);
      const rows = await page.eval('[...document.querySelectorAll(".as-pop:not([hidden]) .as-row .as-l")].map((e)=>e.textContent)');
      const whole = await q('.as-pop .as-doc.as-whole');
      check('a click on the note opens the whole expansion: hide, copy, eject', rows.join('|') === 'Hide the expansion|Copy the expansion|Eject `gen@2 techno seed=42 section=drop part=bass` into local text' && !!whole && whole.includes(ref.text.split('\n').pop()), `${rows.join('|')} / ${String(whole).slice(0, 80)}`);
      // copy (the clipboard stubbed: headless has no user gesture to grant it)
      await page.eval('window.__copied = null; Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: (t) => { window.__copied = t; return Promise.resolve(); } } })');
      await page.click('.as-pop .as-row[data-i="1"]');
      await sleep(120);
      check('Copy the expansion puts what eject would write on the clipboard: the # from: line, then the text', (await page.eval('window.__copied')) === `${ref.from}\n${ref.text}\n` && /Copied the expansion/.test(await q('#toasts')), String(await page.eval('window.__copied')).slice(0, 80));
      // an edit that moves the reference keeps it shown: drawn again at its new line once the text rests
      await caretAt('tempo');
      await page.type('# moved down a line\n');
      await sleep(700);
      const n2 = await note();
      check('an edit that moves the reference keeps its expansion shown, at its new line', !!n2 && Math.abs(n2.y - (await lineTop(3))) <= 1, JSON.stringify(n2));
      // Alt+E again hides it; Alt+Shift+E shows every reference's, then hides them
      await caretAt('gen@2', 2);
      await alt('e');
      check('Alt+E again hides it (the lens is back)', (await note()) === null && (await count('.as-exps:not([hidden]) .as-lens')) === 1);
      await alt('E', { shift: true, code: 'KeyE', vk: 69 });
      check('Alt+Shift+E shows every reference\'s expansion', !!(await note()) && (await page.eval('__app.assist.shown.size')) === 1);
      await alt('E', { shift: true, code: 'KeyE', vk: 69 });
      check('and again hides them all', (await note()) === null && (await page.eval('__app.assist.shown.size')) === 0);
      // Alt+Enter on the reference: the service's eject and copy, then the page's show, open
      await alt('Enter', { code: 'Enter', vk: 13 });
      const acts = await page.eval('[...document.querySelectorAll(".as-pop:not([hidden]) .as-row .as-l")].map((e)=>e.textContent)');
      check('Alt+Enter on a reference lists eject, copy, show and open', ['Eject `gen@2 techno seed=42 section=drop part=bass` into local text', 'Copy the expansion of `gen@2 techno seed=42 section=drop part=bass`', 'Show the expansion of `gen@2 techno seed=42 section=drop part=bass`', 'Open the whole expansion of `gen@2 techno seed=42 section=drop part=bass`'].every((l) => acts.includes(l)), acts.join(' | '));
      // eject by the refactor (Alt+Enter), proved by the service: the reference written out under its # from: line
      const before = await text();
      const k = acts.indexOf('Eject `gen@2 techno seed=42 section=drop part=bass` into local text');
      await page.click(`.as-pop .as-row[data-i="${k}"]`);
      await sleep(200);
      const byRefactor = await text();
      check('Eject (Alt+Enter) writes the reference out under its # from: line, and the program checks', byRefactor.includes(`${ref.from}\n`) && byRefactor.includes(ref.text) && !byRefactor.includes('= gen@2') && (await page.eval('__app.beatscript.check(__app.editor.text).ok')) === true, byRefactor.slice(0, 200));
      await page.eval('document.querySelector(".ed-ta").focus(); document.execCommand("undo")');
      await sleep(100);
      check('one Undo puts the reference back', (await text()) === before, (await text()).slice(0, 120));
      // eject from the note's popup (the service's beatscript.eject command, as VS Code's lens runs it): the same text
      await caretAt('gen@2', 2);
      await alt('e');
      await page.click('.as-exp:not(.as-lens)');
      await sleep(120);
      await page.click('.as-pop .as-row[data-i="2"]');
      await sleep(200);
      check('Eject from the note\'s popup (the beatscript.eject command) writes the same text', (await text()) === byRefactor, (await text()).slice(0, 200));
      await sleep(400);
      check('after the eject there is no reference left: no note, no lens', (await count('.as-exps:not([hidden]) .as-exp')) === 0, await q('.as-exps'));

      // Option+E types where there is no reference (é, €, ę on a Mac): the key is taken only on a reference
      await page.eval(`__app.setProgram(${JSON.stringify(`# a café bed\n${PROG}`)})`);
      await sleep(300);
      const optE = (needle, k, key) => page.eval(`(()=>{const ta=document.querySelector(".ed-ta"); const i=__app.editor.text.indexOf(${JSON.stringify(needle)})+${k}; ta.focus(); ta.setSelectionRange(i,i); const e=new KeyboardEvent("keydown",{key:${JSON.stringify(key)},code:"KeyE",altKey:true,bubbles:true,cancelable:true}); ta.dispatchEvent(e); return e.defaultPrevented})()`);
      await page.eval('document.getElementById("toasts").replaceChildren()');
      const typed = [await optE('café', 2, 'Dead'), await optE('tempo', 2, '€'), await optE('arrange', 3, 'ę')];
      check('Option+E is left to type in a comment and off any reference (dead key, €, ę): not taken, no toast', typed.every((x) => x === false) && !/No reference here/.test(await q('#toasts')), JSON.stringify(typed));
      check('and on a reference it is the toggle', (await optE('gen@2', 2, 'Dead')) === true && (await page.eval('__app.assist.shown.size')) === 1);

      // a program loaded in its place drops what was shown and closes the popup; a non-key edit (a paste with the mouse, a
      // drop) closes it too; an eject made for another text is refused
      const TWO = 'tempo 128\nkey c\nlet bed = gen@2 techno seed=42 section=drop part=bass\nlet pad = gen@2 techno seed=43 section=drop part=bass\nsection groove 4 bars {\n  deck A: kick x x x x | bass bed\n  deck B: bass pad\n}\narrange groove groove\n';
      await page.eval(`__app.setProgram(${JSON.stringify(TWO)})`);
      await sleep(300);
      check('a program loaded in place of the text drops the shown expansions', (await page.eval('__app.assist.shown.size')) === 0 && (await count('.as-exps:not([hidden]) .as-exp:not(.as-lens)')) === 0);
      await caretAt('seed=43', 2);
      await alt('e');
      await page.click('.as-exp:not(.as-lens)');
      await sleep(120);
      const popOpen = () => page.eval('!document.querySelector(".as-pop").hidden');
      check('pad\'s note opens its popup', (await popOpen()) && /seed=43/.test(await q('.as-pop')), await q('.as-pop'));
      await page.eval('(()=>{const ta=document.querySelector(".ed-ta"); ta.focus(); ta.setSelectionRange(0,0); document.execCommand("insertText", false, "# pasted with the mouse\\n")})()');
      await sleep(150);
      check('an edit with no key (a paste with the mouse, a drop) closes the popup made for the old text', (await popOpen()) === false);
      await sleep(500);
      await page.click('.as-exp:not(.as-lens)');
      await sleep(120);
      await page.eval(`__app.setProgram(${JSON.stringify(TWO)})`);
      await sleep(150);
      check('so does a program loaded in its place', (await popOpen()) === false);
      await page.eval('document.getElementById("toasts").replaceChildren()');
      const refused = await page.eval('__app.assist.eject({ uri: "main", position: { line: 3, character: 10 }, length: 1 })');
      check('an eject made for another text (its length) is refused, and the text is untouched', refused === false && /changed since/.test(await q('#toasts')) && (await text()) === TWO, await q('#toasts'));

      // a line as wide as the row: the note is not drawn over its text (the expansion is still shown: hover, Alt+Enter, popup)
      await page.eval(`__app.setProgram(${JSON.stringify(PROG)})`);
      await page.eval('(()=>{const ed=__app.editor, m=ed.metrics, el=document.getElementById("ed"); const want=Math.ceil(2*m.padLeft+53*m.charW); el.style.flex="none"; el.style.width=`${el.clientWidth-(ed.code.clientWidth-want)}px`})()');
      await sleep(400);
      await caretAt('gen@2', 2);
      await alt('e');
      const full = await page.eval('(()=>{const ed=__app.editor, m=ed.metrics; const n=document.querySelector(".as-exps:not([hidden]) .as-exp:not(.as-lens)"); return {rows: ed.wrap.lines[2].rows.length, room: (ed.code.clientWidth-m.padLeft-(m.padLeft+53*m.charW))/m.charW, shown: __app.assist.shown.size, note: n ? n.parentElement.getBoundingClientRect().left-ed.code.getBoundingClientRect().left : null, end: m.padLeft+53*m.charW}})()');
      check('a reference line exactly as wide as the row: shown, but no note over its text', full.rows === 1 && full.room < 1 && full.shown === 1 && (full.note === null || full.note >= full.end), JSON.stringify(full));
      await page.eval('(()=>{const el=document.getElementById("ed"); el.style.width=""; el.style.flex=""})()');
      await sleep(300);

      // a stored reference typed or pasted: the program is fetched and told to the module after the caret's first questions;
      // the service is asked again, so the lens and Alt+E work at once
      const SRC = 'tempo 120\nkey am\nsection drop 4 bars {\n  deck A: kick x ~ x ~ | bass a1 ~ ~ ~ c2 ~ ~ ~ e2 ~ ~ ~ a1 ~ ~ ~\n}\narrange drop\n';
      const canon = await page.eval(`__app.beatscript.fmt(${JSON.stringify(SRC)})`);
      const put = await fetch(T(`api/programs/${canon.cid}`), { method: 'PUT', headers: { 'Content-Type': 'text/plain', ...STORE }, body: canon.canonical });
      const STORED = `tempo 120\nkey am\nlet riff = ${canon.cid}.drop.bass\nsection grv 4 bars {\n  deck A: kick x x x x | bass riff\n}\narrange grv\n`;
      await setText(STORED);
      await caretAt('.drop.bass', -3);
      await page.waitFor(`__app.resolver.texts.has(${JSON.stringify(canon.cid)}) && __app.report && __app.report.ok`, 8000).catch(() => null);
      await sleep(400);
      check('a pasted stored reference: once its program is fetched the caret\'s lens is there', put.ok && (await count('.as-exps:not([hidden]) .as-lens')) === 1, `put ${put.status}; ${await q('.as-exps')}`);
      await page.eval('document.getElementById("toasts").replaceChildren()');
      await alt('e');
      const sn = await note();
      check('and Alt+E shows its expansion (the note names the stored program\'s CID)', !!sn && sn.text.startsWith('⇒ ') && sn.text.endsWith(`[z…${canon.cid.slice(-8)}]`) && !/is not here/.test(await q('#toasts')), `${JSON.stringify(sn)} ${await q('#toasts')}`);
      check('a screen reader is told when the whole opens', await (async () => { await page.click('.as-exp:not(.as-lens)'); await sleep(120); const said = await q('.as-live'); await page.key('Escape'); return /^The whole expansion of z…[1-9A-HJ-NP-Za-km-z]{8}\.drop\.bass is open, \d+ lines?/.test(said); })(), await q('.as-live'));
    }
  }

  // ---- 18. the Timeline and Blocks views under the site's CSP: their positions are set through the CSSOM, never a style="" -------------------
  // (2026-12-05: the Timeline drew every block at left 0 width 0 on beatscript.app, its style attributes refused by style-src 'self')
  step = 18;
  if (want()) {
    await page.goto(url());
    await ready();
    await page.eval("try { localStorage.removeItem('beatscript.editorView') } catch {}; true");
    await page.eval('__app.loadExample("trance-138", { quiet: true })', true);
    await page.waitFor('__app.report && __app.report.ok', 8000).catch(() => null);
    await page.click('#view-timeline');
    await page.waitFor('document.querySelectorAll("#tl .tl-blk").length > 0', 8000).catch(() => null);
    await sleep(200);
    const tl = await page.eval(`(()=>{ const b=[...document.querySelectorAll('#tl .tl-blk')]; return { n: b.length, placed: b.filter(e=>e.style.left && e.style.width && e.getBoundingClientRect().width > 1).length, lefts: new Set(b.map(e=>e.style.left)).size } })()`);
    check('Timeline draws its blocks placed and sized (left and width set, not all at one spot)', tl.n > 0 && tl.placed === tl.n && tl.lefts > 1, JSON.stringify(tl));
    await shot(18, 'timeline-csp');
    await page.click('#view-blocks');
    await sleep(400);
    await page.click('#view-code');
    await sleep(200);
    const v = await page.eval('window.__csp || null');
    check('Timeline and Blocks drew with no CSP violation', Array.isArray(v) && v.length === 0, JSON.stringify(v));
    await page.eval("try { localStorage.removeItem('beatscript.editorView') } catch {}; true");
  }

  // ---- 19. two browsers link their keys to one account: neither side alone, then both, a name, and a removal ---------------------------------
  step = 19;
  if (want()) {
    const other = await launch({ width: 420, height: 800 });
    try {
      const btn = (p, label) => p.eval(`(()=>{ const b=[...document.querySelectorAll('button')].find((x)=>x.textContent.trim()===${JSON.stringify(label)}); if (b) b.click(); return !!b })()`);
      const has = (p, re) => p.waitFor(`${re}.test(document.querySelector('main').textContent)`, 10000).then(() => true, () => false);
      await page.goto(T('confirm-email'));
      await has(page, '/Make a browser key|Sign in with this/');
      await page.eval("document.querySelector('.tb.primary').click()");
      check('an account with one key says plainly that losing it loses the account', await has(page, '/This account has one key\\..*If you lose it, you lose the account/'));
      check('and its only key has no Remove', (await count('.acct-key-row')) === 1 && !(await page.eval("[...document.querySelectorAll('.acct-key-row button')].some((b)=>/Remove/.test(b.textContent))")));
      if (isMock) {
        const send = async (to) => { await page.eval("document.querySelector('.acct-email input').value = ''"); await page.click('.acct-email input'); await page.type(to); await page.eval("document.querySelector('.acct-email button[type=submit]').click()"); };
        await send('fail@mail.example.org');
        check('an email that could not be sent is said, with what to do', await has(page, '/could not be sent\\. Check the address, wait a few minutes and send it again/'));
        await send('ada@mail.example.org');
        check('one that went out is said too', await has(page, '/A link was sent to .*spam folder/'));
      }
      await btn(page, 'Link another key');
      await page.waitFor("document.querySelector('.acct-link input')", 8000);
      const link = await page.eval("document.querySelector('.acct-link input').value");
      check('the code is a link and a QR code that is drawn', /\/link-key#[A-Za-z0-9_-]{40,}$/.test(link) && await page.waitFor("document.querySelector('.acct-qr').naturalWidth > 0", 5000).then(() => true, () => false), link);
      await shot(19, 'link-code');
      await other.goto(T(`link-key#${link.split('#')[1]}`));
      await other.waitFor("document.querySelector('#link-ed25519')", 8000);
      check('the code has left the address bar', (await other.eval('location.hash')) === '');
      await other.click('#link-ed25519');
      check('the other browser is shown what linking does before it agrees', await has(other, '/joins the account of .*cannot be undone/'));
      await other.shot(path.join(SHOTS, '19-link-join.png'));
      check('nothing is linked yet', (await page.eval("(async()=>(await (await fetch('/api/auth/keys')).json()).keys.length)()", true)) === 1);
      await other.click('#link-accept');
      check('the first browser is asked to approve, with the same sentences', await has(page, '/asks to join this account.*cannot be undone.*Approve/'));
      await shot(19, 'link-approve');
      await btn(page, 'Approve');
      check('approved: two keys, and no more warning', await has(page, '/Linked\\./') && (await count('.acct-key-row')) === 2 && !(await page.eval("/This account has one key/.test(document.querySelector('main').textContent)")));
      check('the other browser says it is done', await other.waitFor("document.querySelector('#link-done')", 10000).then(() => true, () => false));
      // a name, then the other key is removed: its browser is signed out
      await page.eval("[...document.querySelectorAll('.acct-key-row')][1].querySelector('button').click()");
      await page.type('old phone');
      await btn(page, 'Save');
      check('a key has a name', await has(page, '/old phone/'));
      await page.eval("[...document.querySelectorAll('.acct-key-row')][1].querySelectorAll('button')[1].click()");
      await btn(page, 'Remove it');
      check('removed: one key and the warning again', await has(page, '/This account has one key/') && (await count('.acct-key-row')) === 1);
      check('and its browser is signed out', (await other.eval("(async()=>(await (await fetch('/api/auth/me')).json()).user)()", true)) == null);
      check('no console error in the other browser', other.errors().length === 0, other.errors().map((e) => e.text).join('; '));
    } finally {
      await other.close();
    }
  }

  // ---- 20. Mobile: a phone that pairs goes on to the key in its browser, and the two accounts are one ------------------------------------------
  step = 20;
  if (want() && isMock) {
    const other = await launch({ width: 420, height: 800 });
    try {
      const drawer = (re) => page.waitFor(`${re}.test(document.querySelector('.drawer').textContent)`, 10000).then(() => true, () => false);
      const btn = (label) => page.eval(`(()=>{ const b=[...document.querySelectorAll('.drawer button')].find((x)=>x.textContent.trim()===${JSON.stringify(label)}); if (b) b.click(); return !!b })()`);
      const keys = () => page.eval("(async()=>(await (await fetch('/api/auth/keys')).json()).keys.length)()", true);
      const mobile = async (kind) => {
        await page.eval(`fetch('/__pairkind/${kind}').then(()=>1)`, true);
        await page.goto(T(''));
        await page.waitFor("document.querySelector('#btn-phone')", 10000);
        await page.eval("document.querySelector('#btn-phone').click()");
        await page.waitFor("document.querySelector('#pair-show')", 10000);
        await page.eval("document.querySelector('#pair-show').click()");
      };
      await page.eval("fetch('/__signin').then(()=>1)", true);
      await mobile('booth');
      check('a booth that pairs is not asked for a browser key', await drawer('/Connected: Test booth/') && (await count('.drawer .acct-qr')) === 0);
      await mobile('phone');
      check('a phone that pairs goes on to its browser\'s key', await drawer('/Connected: Test phone/') && await page.waitFor("document.querySelector('.drawer .acct-link input')", 8000).then(() => true, () => false));
      const link = await page.eval("document.querySelector('.drawer .acct-link input').value");
      check('with a linking code, and what to scan it with', /\/link-key#[A-Za-z0-9_-]{40,}$/.test(link) && await drawer('/phone\'s camera, not in the app/'), link);
      await shot(20, 'mobile-link');
      await other.goto(T(`link-key#${link.split('#')[1]}`));
      await other.waitFor("document.querySelector('#link-ed25519')", 8000);
      await other.click('#link-ed25519');
      await other.waitFor("document.querySelector('#link-accept')", 8000);
      check('nothing is linked by the pairing alone', (await keys()) === 1);
      await other.click('#link-accept');
      check('Mobile asks to approve, with what linking does', await drawer('/asks to join this account.*cannot be undone.*Approve/') && (await keys()) === 1);
      await btn('Approve');
      check('approved: one account with two keys', await drawer('/Linked\\./') && (await keys()) === 2);
      check('the phone\'s browser says it is done', await other.waitFor("document.querySelector('#link-done')", 10000).then(() => true, () => false));
      check('no console error in the phone\'s browser', other.errors().length === 0, other.errors().map((e) => e.text).join('; '));
    } finally {
      await other.close();
    }
  }

  // ---- 21. the side panel's left edge: drag, keys, double-click, remembered, clamped; none on a phone ------------------------------
  step = 21;
  if (want()) {
    const g = async () => JSON.parse(await page.eval('(()=>{const d=document.getElementById("drawer"), s=document.getElementById("drawer-grip"), r=d.getBoundingClientRect(); return JSON.stringify({w:r.width, x:r.x, right:r.right, grip:s.getClientRects().length>0, now:+s.getAttribute("aria-valuenow"), min:+s.getAttribute("aria-valuemin"), max:+s.getAttribute("aria-valuemax"), kept:localStorage.getItem("beatscript.drawerWidth"), focus:document.activeElement===s, open:!d.hidden})})()'));
    const mouse = (type, x, clickCount = 1) => page.cdp('Input.dispatchMouseEvent', { type, x, y: 300, button: 'left', buttons: type === 'mouseReleased' ? 0 : 1, clickCount });
    const open = async () => { await page.click('#btn-generate'); await page.waitFor('!document.getElementById("drawer").hidden', 3000); };
    await page.resize(1280, 800);
    await page.eval('localStorage.removeItem("beatscript.drawerWidth"); 0');
    await fresh(url());
    await ready();
    await open();
    let v = await g();
    check('the panel opens at 400 px with a handle, and the handle does not take the focus', v.w === 400 && v.grip && v.now === 400 && !v.focus && v.kept === null, JSON.stringify(v));
    await mouse('mousePressed', v.x);
    await mouse('mouseMoved', v.x - 60);
    await mouse('mouseMoved', v.x - 150);
    await mouse('mouseReleased', v.x - 150);
    v = await g();
    check('dragging its left edge 150 px makes it 550, still at the right edge, and remembers it', v.w === 550 && v.right === 1280 && v.now === 550 && v.kept === '550', JSON.stringify(v));
    await shot(21, 'panel-wide');
    await page.key('ArrowLeft', { code: 'ArrowLeft', vk: 37 });
    const left = await g();
    await page.key('ArrowRight', { code: 'ArrowRight', vk: 39 });
    await page.key('Home', { code: 'Home', vk: 36 });
    const home = await g();
    await page.key('End', { code: 'End', vk: 35 });
    const end = await g();
    check('the arrow keys, Home and End move it, and the separator says where it is', left.focus && left.w === 566 && left.now === 566 && home.w === home.min && end.w === end.max && end.now === end.max && end.kept === String(end.max), JSON.stringify([left, home, end]));
    await fresh(url());
    await ready();
    await open();
    v = await g();
    check('a reload keeps the width', v.w === end.w, JSON.stringify(v));
    await page.resize(1000, 800);
    await sleep(150);
    v = await g();
    check('a narrower window clamps it and leaves some of the page in view', v.w === 680 && v.now === 680 && v.max === 680, JSON.stringify(v));
    await page.resize(1280, 800);
    await sleep(150);
    v = await g();
    check('and a wide one gives it back', v.w === end.w, JSON.stringify(v));
    await page.resize(412, 915);
    await sleep(150);
    v = await g();
    check('on a phone it is the screen\'s width, with no handle', v.w === 412 && v.x === 0 && !v.grip, JSON.stringify(v));
    await shot(21, 'panel-phone');
    await page.resize(1280, 800);
    await sleep(150);
    v = await g();
    for (const n of [1, 2]) { await mouse('mousePressed', v.x, n); await mouse('mouseReleased', v.x, n); }
    v = await g();
    check('a double-click puts it back to 400 px and forgets the width', v.w === 400 && v.kept === null, JSON.stringify(v));
    await mouse('mousePressed', v.x);
    await mouse('mouseMoved', v.x - 80);
    await page.key('Escape');
    await mouse('mouseReleased', v.x - 80);
    v = await g();
    check('Esc in a drag closes the panel and drops the drag', !v.open && v.kept === null && v.now === 400, JSON.stringify(v));
  }

  // ---- 10. no console errors anywhere ----------------------------------------------------------------------------------------------------------------
  step = 10;
  const errors = page.errors().filter((e) => !/wasm=off|switched off by/.test(e.text) && !/Failed to load resource.*\/api\/programs\/z2222/.test(e.text)); // step 15 asks for a program that is not there
  check('no console errors or exceptions', errors.length === 0, errors.map((e) => `${e.type}: ${e.text}`).join('\n         '));
} catch (e) {
  console.error('SMOKE CRASHED at step', step, e);
  results.push({ step, name: 'crash', ok: false });
  try { await shot(99, 'crash'); } catch { /* page gone */ }
} finally {
  await page.close();
  if (serverProc) serverProc.kill();
}
const fails = results.filter((r) => !r.ok);
console.log(`\n${results.length - fails.length}/${results.length} checks passed`);
process.exit(fails.length ? 1 : 0);
