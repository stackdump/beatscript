// boxes-embed.mjs: <beatscript-box> on another site's page, in a real (headless) Chrome (site/BOXES.md "On another site").
//
//   node site/test/boxes-embed.mjs [part ...] [--base <url>] [--only desk|phone] [--shots <dir>]
//
// Parts, each a Chrome of its own (default: all, one after another; they share nothing, so they can also be run side by side):
// acid, tropical, deep, dnb, bossa, likstatik, radio (the box in a frame), many and turns (several on a page), keys (no mouse, less motion), attrs (attributes
// changed), nonsense (values that are none), sizes, blocked (site data blocked), refuse (what may not be framed), copy-made and copy-radio
// (the code in a box's panel, put on a page), docs (/boxes/embed/), cost.
//
// The site is on 127.0.0.1 and the host page on localhost: another origin and another site, so Chrome gives each frame a process of its
// own and calls its storage third-party. The host's policy allows the site in script-src and frame-src and nothing else, and Chrome's
// own autoplay rule is on. --base tests a server that is already up; without it, a mock-server.mjs under the server's policy.
import { spawn } from 'node:child_process';
import http from 'node:http';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { launch, sleep } from './cdp.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const opt = (k) => { const i = process.argv.indexOf(`--${k}`); return i < 0 ? null : process.argv[i + 1]; };
const SHOTS = opt('shots'), ONLY = opt('only');
const MADE = ['acid', 'tropical', 'deep', 'dnb', 'bossa', 'likstatik'];
const KINDS = [['desk', [1280, 800]], ['phone', [390, 844]]].filter(([k]) => !ONLY || k === ONLY);

let bad = 0;
const check = (name, ok, got) => { if (!ok) bad++; console.log(`${ok ? '  ok  ' : '  FAIL'} ${name}${ok || got === undefined ? '' : `: ${JSON.stringify(got)}`}`); };

// ---- the two servers ------------------------------------------------------------------------------------------------------------
const freePort = () => new Promise((ok) => { const s = http.createServer().listen(0, '127.0.0.1', () => { const { port } = s.address(); s.close(() => ok(port)); }); });
let mock = null, BASE = opt('base');
if (!BASE) {
  const port = await freePort();
  mock = spawn('node', [path.join(here, 'mock-server.mjs'), '--port', String(port), '--csp', 'strict'], { stdio: 'ignore' });
  process.on('exit', () => mock.kill());
  BASE = `http://127.0.0.1:${port}`;
  for (let i = 0; i < 100; i++) { try { await fetch(`${BASE}/healthz`); break; } catch { await sleep(100); } }
}
const pages = []; // a page's HTML, by its address: several are open at once
const violations = [];
const host = http.createServer((q, r) => {
  if (q.url === '/csp') { let t = ''; q.on('data', (d) => { t += d; }); q.on('end', () => { violations.push(t); r.end(); }); return; }
  if (q.url === '/favicon.ico') { r.writeHead(204); r.end(); return; }
  r.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8', 'Content-Security-Policy': `default-src 'none'; script-src ${BASE}; frame-src ${BASE}; img-src ${BASE}; base-uri 'none'; form-action 'none'; report-uri /csp` });
  r.end(`<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>Another site</title><h1>Another site</h1>${pages[Number(q.url.slice(1))] || ''}`);
});
await new Promise((ok) => host.listen(0, 'localhost', ok));
const HOST = `http://localhost:${host.address().port}`;
const TAG = `<script type="module" src="${BASE}/js/box.js"></script>`;

// ---- a page with frames that are pages of their own ---------------------------------------------------------------------------------
/** The host page with `html` in it. `page.frames()`: a connection to each box's frame, in the order they came. */
async function open(html, [w, h] = [1280, 800], more = {}) {
  const url = `${HOST}/${pages.push(html) - 1}`;
  const page = await launch({ width: w, height: h, args: ['--autoplay-policy=document-user-activation-required', ...(more.args || [])], prefs: more.prefs });
  await page.resize(w, h);
  const known = new Map();
  page.frames = async (n = 1, ms = 15000) => {
    for (const t0 = Date.now(); ;) {
      const list = (await (await fetch(`http://127.0.0.1:${page.port}/json/list`)).json()).filter((t) => t.type === 'iframe' && t.url.startsWith(BASE));
      for (const t of list) if (!known.has(t.id)) known.set(t.id, await attach(t));
      const up = list.map((t) => known.get(t.id));
      if (up.length >= n) return up;
      if (Date.now() - t0 > ms) throw new Error(`${up.length} frames of ${n}`);
      await sleep(100);
    }
  };
  page.all = () => [...known.values()];
  await page.goto(url);
  return page;
}
async function attach(t, ready = "document.readyState==='complete'&&typeof Embed==='object'") {
  const ws = new WebSocket(t.webSocketDebuggerUrl);
  await new Promise((ok, no) => { ws.onopen = ok; ws.onerror = no; });
  const wait = new Map(), f = { url: t.url, logs: [], asked: [] };
  let id = 0;
  ws.onmessage = (m) => {
    const d = JSON.parse(m.data);
    if (d.id) { wait.get(d.id)?.(d); wait.delete(d.id); }
    if (d.method === 'Runtime.exceptionThrown') f.logs.push(d.params.exceptionDetails.exception?.description || d.params.exceptionDetails.text);
    if (d.method === 'Runtime.consoleAPICalled' && ['error', 'warning', 'assert'].includes(d.params.type)) f.logs.push(d.params.args.map((a) => a.value ?? a.description).join(' '));
    if (d.method === 'Log.entryAdded' && ['error', 'warning'].includes(d.params.entry.level)) f.logs.push(`${d.params.entry.text} ${d.params.entry.url || ''}`);
    if (d.method === 'Network.requestWillBeSent') f.asked.push({ method: d.params.request.method, url: d.params.request.url, id: d.params.requestId });
    if (d.method === 'Network.requestWillBeSentExtraInfo') { const c = Object.keys(d.params.headers).find((k) => /^cookie$/i.test(k)); if (c) f.cookies = (f.cookies || 0) + 1; }
  };
  f.cdp = (method, params = {}) => new Promise((ok, no) => {
    const n = ++id, late = setTimeout(() => no(new Error(`the frame ${t.url.slice(0, 80)} did not answer ${method} ${String(params.expression || '').slice(0, 80)}`)), 10000);
    wait.set(n, (d) => { clearTimeout(late); if (d.error) no(new Error(d.error.message)); else ok(d.result); });
    ws.send(JSON.stringify({ id: n, method, params }));
  });
  f.eval = async (expression, awaitPromise = false) => { const r = await f.cdp('Runtime.evaluate', { expression, awaitPromise, returnByValue: true }); if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text); return r.result.value; };
  f.waitFor = async (e, ms = 15000) => { for (const t0 = Date.now(); ;) { let v = false; try { v = await f.eval(e); } catch { /* not yet */ } if (v) return v; if (Date.now() - t0 > ms) throw new Error(`the frame: ${e}`); await sleep(100); } };
  for (const m of ['Runtime.enable', 'Log.enable', 'Network.enable']) await f.cdp(m);
  await f.waitFor(ready);
  return f;
}
/** Where `sel` in the frame of the `i`-th box is on the host page; its middle. */
async function at(page, f, i, sel) {
  await page.eval(`document.querySelectorAll('beatscript-box,iframe')[${i}].scrollIntoView({block:'center'})`); await sleep(120);
  const o = await page.eval(`(()=>{const e=document.querySelectorAll('beatscript-box,iframe')[${i}],r=(e.shadowRoot?e.shadowRoot.querySelector('iframe'):e).getBoundingClientRect();return{x:r.x,y:r.y}})()`);
  const r = await f.eval(`(()=>{const r=document.querySelector(${JSON.stringify(sel)}).getBoundingClientRect();return{x:r.x+r.width/2,y:r.y+r.height/2}})()`);
  return { x: o.x + r.x, y: o.y + r.y };
}
async function press(page, f, i, sel, touch = false) {
  const p = await at(page, f, i, sel);
  // Chrome sends input to a frame of another process only once it has drawn it. A mouse that moves is no gesture and starts nothing: when the
  // frame has seen one, the one press below must do its work
  await f.eval("window.moved=0;addEventListener('mousemove',()=>{window.moved++},{capture:true,once:true})");
  for (const t0 = Date.now(); !(await f.eval('window.moved'));) {
    if (Date.now() - t0 > 15000) throw new Error(`the frame sees no mouse at ${sel}`);
    await page.cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x: p.x + Math.random(), y: p.y }); await sleep(60);
  }
  if (touch) { await page.cdp('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [p] }); await sleep(40); await page.cdp('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] }); return; }
  for (const type of ['mousePressed', 'mouseReleased']) { await page.cdp('Input.dispatchMouseEvent', { type, ...p, button: 'left', clickCount: 1 }); await sleep(30); }
}
const R = 'window.__radio';
const LIVE = (b) => (b === 'radio' ? `!!(${R}.playing&&${R}.analyser)` : "live&&ctx.state==='running'");
/** The loudest sample the box puts out over a second. */
const peak = (f, b) => f.eval(`(async()=>{const c=${b === 'radio' ? `${R}.ctx` : 'ctx'},a=c.createAnalyser(),v=new Float32Array(2048);a.fftSize=2048;${b === 'radio' ? `${R}.mix` : 'bus'}.connect(a);let m=0;for(let i=0;i<25;i++){await new Promise((k)=>setTimeout(k,40));a.getFloatTimeDomainData(v);for(const x of v)m=Math.max(m,Math.abs(x))}a.disconnect();return m})()`, true);
const knobs = (f) => f.eval("Object.fromEntries([...document.querySelectorAll('[data-knob]')].map((e)=>[e.dataset.knob,+e.getAttribute('aria-valuenow')]))");
const shot = async (page, name) => { if (SHOTS) await page.shot(path.join(SHOTS, `${name}.png`)); };
function clean(page, name) {
  // the radio's first track can be slow to sound in a headless Chrome, on /radio as in a frame: it says so and starts it again
  const slow = /^beatscript radio: .* has not started on the live engine after 5000 ms$/;
  const said = [...page.errors().map((l) => l.text), ...page.all().flatMap((f) => f.logs)], all = said.filter((l) => !slow.test(l));
  if (all.length < said.length) console.log(`  note ${name}: ${said.find((l) => slow.test(l))}`);
  check(`${name}: no console error, on the page or in a frame, and nothing the policies refused`, !all.length && !violations.length, [...all, ...violations].slice(0, 5));
  violations.length = 0;
}

// ---- one box ------------------------------------------------------------------------------------------------------------------------
const GIVEN = { acid: { cutoff: 71, resonance: 22 }, tropical: { sun: 80, tide: 10, pace: 104, pluck: 33 }, deep: { depth: 20, haze: 77, pace: 123, swing: 15 }, dnb: { roll: 90, growl: 12, pace: 173, swing: 66 }, bossa: { breeze: 85, warmth: 30, pace: 141, spice: 64 }, likstatik: { lick: 80, static: 15 } };
const STATION = '#! name: far away\ntempo 124\nkey dm\nstation {\n  from gen@2 house seed=7\n  next seed=+1\n}\n';
const esc = (s) => s.replace(/"/g, '&quot;').replace(/\n/g, '&#10;');
const tag = (b, more = '') => `<beatscript-box name="${b}" ${b === 'radio' ? `station="${esc(STATION)}" n="4"` : `seed="k3x9q" ${Object.entries(GIVEN[b]).map(([k, v]) => `${k}="${v}"`).join(' ')}`} ${more}></beatscript-box>`;

async function one(b) {
  for (const [kind, size] of KINDS) {
    const name = `${b} ${kind}`, phone = kind === 'phone';
    const page = await open(`${TAG}<p>Before.</p>${tag(b)}<p>After.</p>`, size);
    try {
      if (phone) await page.cdp('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 1 });
      const [f] = await page.frames();
      const el = await page.eval("(()=>{const e=document.querySelector('beatscript-box'),i=e.shadowRoot.querySelector('iframe');return{title:i.title,sandbox:i.getAttribute('sandbox'),loading:i.loading,w:Math.round(i.getBoundingClientRect().width),h:Math.round(i.getBoundingClientRect().height),wide:document.documentElement.scrollWidth>innerWidth}})()");
      check(`${name}: a titled, sandboxed, lazy frame, no wider than the page`, /music box, BeatScript$/.test(el.title) && /^allow-scripts allow-same-origin allow-popups/.test(el.sandbox) && el.loading === 'lazy' && el.w > 200 && el.w <= 360 && !el.wide, el);
      check(`${name}: it is another origin to the page`, await page.eval("(()=>{const w=document.querySelector('beatscript-box').shadowRoot.querySelector('iframe').contentWindow;try{return !w.document}catch(e){return e.name==='SecurityError'}})()"));
      if (b === 'radio') await f.waitFor(`${R}.state.now`);
      const has = await f.eval("({manifest:!!document.querySelector('link[rel=manifest]'),links:[...document.querySelectorAll('a')].filter((a)=>a.offsetParent&&(a.target!=='_blank'||a.rel!=='noopener')).length,full:document.getElementById('full').textContent,help:!document.getElementById('panel').open,scroll:document.documentElement.scrollHeight>innerHeight+1})");
      check(`${name}: no app to install, links that open a tab, the ? shut, nothing cut off`, !has.manifest && !has.links && has.full === 'Open the full box' && has.help && !has.scroll, has);
      check(`${name}: no worker registered, no cookie`, (await f.eval('navigator.serviceWorker.getRegistrations().then((l)=>l.length)', true)) === 0 && !(await f.eval('document.cookie')) && !f.cookies);
      const quiet = await f.eval(b === 'radio' ? `!${R}.ctx&&!${R}.beatscriptP` : "typeof ctx==='undefined'||!ctx");
      check(`${name}: no sound, and no engine, before a press`, quiet);
      if (b !== 'radio') check(`${name}: the knobs are as the tag says`, JSON.stringify(await knobs(f)) === JSON.stringify(GIVEN[b]), await knobs(f));
      else check(`${name}: the station is as the tag says`, (await f.eval(`${R}.state.n+':'+${R}.state.knobs.genre`)) === '4:house', await f.eval(`${R}.state.n+':'+${R}.state.knobs.genre`));
      await shot(page, `${b}-embed-${kind}`);
      await press(page, f, 0, '#btn', phone);
      await f.waitFor(LIVE(b), 30000);
      if (b === 'radio') await sleep(2500);
      const p = await peak(f, b);
      check(`${name}: a ${phone ? 'tap' : 'press'} in the frame starts it, and it sounds (peak ${p.toFixed(3)})`, p > 0.01, p);
      if (b !== 'radio') {
        check(`${name}: the song is the tag's, and the knobs stay`, (await f.eval(`${b === 'likstatik' ? 'ep' : 'song'}.seed.toString(36)`)) === 'k3x9q' && JSON.stringify(await knobs(f)) === JSON.stringify(GIVEN[b]), await knobs(f));
        await page.cdp('Input.dispatchMouseEvent', { type: 'mouseWheel', ...await at(page, f, 0, '[data-knob]'), deltaX: 0, deltaY: 60 }); await sleep(150);
        check(`${name}: a wheel over a knob does not turn it`, JSON.stringify(await knobs(f)) === JSON.stringify(GIVEN[b]), await knobs(f));
        await f.eval("document.querySelector('[data-knob]').focus()"); await page.cdp('Page.bringToFront');
        const k0 = await knobs(f), k = Object.keys(k0)[0], e = { key: 'ArrowUp', code: 'ArrowUp', windowsVirtualKeyCode: 38 };
        for (const type of ['rawKeyDown', 'keyUp']) await f.cdp('Input.dispatchKeyEvent', { type, ...e }).catch(() => page.cdp('Input.dispatchKeyEvent', { type, ...e }));
        await sleep(100);
        check(`${name}: an arrow key does`, (await knobs(f))[k] > k0[k], [k0, await knobs(f)]);
      } else {
        const asked = f.asked.filter((u) => /\/api\/(session|me|email|render|auth|programs)/.test(u.url) || (u.method !== 'GET' && !/\/api\/station$/.test(u.url)));
        check(`${name}: no session, account, render or write is asked for`, !asked.length && !f.cookies, asked);
        await press(page, f, 0, '#sign', phone); await f.waitFor("document.getElementById('genres').open", 3000).catch(() => {});
        const genres = await f.eval("(()=>{const d=document.getElementById('genres'),r=d.getBoundingClientRect(),n=d.querySelectorAll('button[value]').length,open=d.open;d.close();return{open,n,at:[r.left,r.top,r.right,r.bottom,innerWidth,innerHeight].map(Math.round)}})()");
        check(`${name}: it is the owl, and the sign opens the genres inside the frame`, genres.open && genres.n >= 23 && genres.at[0] >= 0 && genres.at[1] >= 0 && genres.at[2] <= genres.at[4] && genres.at[3] <= genres.at[5], genres);
      }
      await press(page, f, 0, '#help', phone); await sleep(250);
      const pan = await f.eval("(()=>{const p=document.getElementById('panel'),r=p.getBoundingClientRect();return{open:p.open,fits:r.left>=0&&r.top>=0&&r.right<=innerWidth&&r.bottom<=innerHeight,code:!!p.querySelector('#embed-code'),under:(()=>{const x=p.querySelector('button').getBoundingClientRect(),g=document.createRange();g.selectNodeContents(document.getElementById('now'));return[...g.getClientRects()].some((q)=>q.right>x.left&&q.left<x.right&&q.top<x.bottom&&q.bottom>x.top)})(),below:[...p.querySelectorAll('.below')].some((e)=>e.offsetParent)}})()");
      check(`${name}: ? opens the panel inside the frame, with no code to copy there, no text under its close button and nothing about what a frame leaves out`, pan.open && pan.fits && !pan.code && !pan.under && !pan.below, pan);
      await shot(page, `${b}-embed-${kind}-help`);
      await f.eval("document.getElementById('panel').close()");
      await f.eval("document.getElementById('full').dispatchEvent(new Event('focus'))");
      const full = await f.eval("document.getElementById('full').href");
      check(`${name}: the link goes to the full box at the same ${b === 'radio' ? 'station' : 'song and knobs'}`, b === 'radio' ? /\/boxes\/radio\/\?s=.*house.*&n=\d+$/.test(full) : new RegExp(`/boxes/${b}/\\?.*#k3x9q$`).test(full), full);
      clean(page, name);
    } finally { await page.close(); }
  }
}

// ---- several ------------------------------------------------------------------------------------------------------------------------
async function many() {
  const page = await open(`${TAG}${['acid', 'deep', 'dnb'].map((b) => tag(b, 'size="small"')).join('')}`, [1280, 1400]);
  try {
    await page.frames(3);
    const fs = page.all(), by = (b) => fs.find((f) => f.url.includes(`/${b}/`));
    const lives = async () => (await Promise.all(['acid', 'deep', 'dnb'].map((b) => by(b).eval('live')))).map(Number).join('');
    await press(page, by('acid'), 0, '#btn'); await by('acid').waitFor(LIVE('acid')); await sleep(200);
    check('many: the first plays alone', (await lives()) === '100', await lives());
    await press(page, by('deep'), 1, '#btn'); await by('deep').waitFor(LIVE('deep')); await by('acid').waitFor('!live', 3000).catch(() => {});
    check('many: starting the second stops the first', (await lives()) === '010', await lives());
    await press(page, by('dnb'), 2, '#btn'); await by('dnb').waitFor(LIVE('dnb')); await by('deep').waitFor('!live', 3000).catch(() => {});
    check('many: and the third the second', (await lives()) === '001', await lives());
    await press(page, by('acid'), 0, '#btn'); await by('acid').waitFor(LIVE('acid')); await by('dnb').waitFor('!live', 3000).catch(() => {});
    check('many: and back again', (await lives()) === '100', await lives());
    // what the page may say to a box, and what it may not make the script do
    const post = (m) => page.eval(`document.querySelector('beatscript-box').shadowRoot.querySelector('iframe').contentWindow.postMessage(${m},'*')`);
    for (const m of ["'stop'", 'null', "{type:'beatscript-box'}", "{type:'beatscript-box',command:'play'}", "{type:'other',command:'stop'}", "{type:'beatscript-box',event:'play'}", '[1]']) await post(m);
    await sleep(200);
    check('many: other words from the page do nothing', (await lives()) === '100', await lives());
    await page.eval("postMessage({type:'beatscript-box',event:'play'},'*')"); await sleep(200);
    check('many: a "play" that is not from a box stops nothing', (await lives()) === '100', await lives());
    await post("{type:'beatscript-box',command:'stop'}"); await sleep(300);
    check('many: "stop" stops it', (await lives()) === '000', await lives());
    await shot(page, 'many');
    clean(page, 'many');
  } finally { await page.close(); }
}

/** The radio among the others: it loads its engine at the first press and sounds seconds later, so who plays is settled by the press. */
async function turns() {
  const page = await open(`${TAG}${tag('acid', 'size="small"')}${tag('radio', 'size="small"')}`, [1280, 900]);
  try {
    const fs = await page.frames(2), acid = fs.find((f) => f.url.includes('/acid/')), radio = fs.find((f) => f.url.includes('/radio/'));
    const on = async () => [await acid.eval('live'), await radio.eval(`!!${R}.playing`)].map(Number).join('');
    await radio.waitFor(`${R}.state.now`);
    await press(page, acid, 0, '#btn'); await acid.waitFor(LIVE('acid'));
    let t = Date.now();
    await press(page, radio, 1, '#btn'); await acid.waitFor('!live', 8000).catch(() => {});
    const gone = Date.now() - t;
    check(`turns: a press on the radio stops Acid at once (${gone} ms), before the radio sounds`, (await on()) === '00' && gone < 2500, [await on(), gone]);
    t = Date.now();
    await press(page, acid, 0, '#btn'); await acid.waitFor(LIVE('acid'));
    const both = [];
    for (const t0 = Date.now(); Date.now() - t0 < 12000; await sleep(200)) if (await radio.eval(`!!${R}.playing`)) both.push(Date.now() - t0);
    check('turns: Acid pressed while the radio still loads: the radio never comes up over it', !both.length && (await on()) === '10', [both.slice(0, 3), await on()]);
    await press(page, radio, 1, '#btn'); await radio.waitFor(LIVE('radio'), 30000); await sleep(1500);
    check('turns: the radio still starts after that, alone', (await on()) === '01' && (await peak(radio, 'radio')) > 0.01, await on());
    const track = `${R}.handoff.current&&${R}.handoff.current.desc.kind!=='bridge'&&${R}.handoff.current.desc.title`, was = await radio.eval(track);
    await press(page, radio, 1, '#btn'); await radio.waitFor(`(${track})&&(${track})!==${JSON.stringify(was)}`, 20000).catch(() => {}); await sleep(1500);
    const asked = radio.asked.filter((u) => /\/api\/(session|me|email|render|auth|programs)/.test(u.url) || (u.method !== 'GET' && !/\/api\/station$/.test(u.url)));
    check('turns: its next track too asks for no session, account or render, and writes nothing', !!was && (await radio.eval(track)) !== was && !asked.length && !radio.cookies, [was, await radio.eval(track), asked]);
    await press(page, acid, 0, '#btn'); await acid.waitFor(LIVE('acid')); await radio.waitFor(`!${R}.playing`, 4000).catch(() => {});
    check('turns: Acid stops a radio that plays', (await on()) === '10', await on());
    clean(page, 'turns');
  } finally { await page.close(); }
}

/** Without a mouse: Tab goes from the page into the box, Enter starts it, Tab goes out again. And a listener who asks for less motion gets a still box. */
async function keys() {
  const boxes = [...MADE, 'radio'];
  const page = await open(`${TAG}<a href="#a" id="before">before</a>${boxes.map((b) => `<beatscript-box name="${b}" size="small"></beatscript-box>`).join('')}<a href="#b" id="after">after</a>`, [1280, 2000]);
  try {
    const fs = await page.frames(boxes.length), by = (b) => fs.find((f) => f.url.includes(`/${b}/`));
    await page.cdp('Page.bringToFront'); await page.eval("document.getElementById('before').focus()");
    const seen = Object.fromEntries(boxes.map((b) => [b, []]));
    for (let i = 0; i < 80; i++) {
      await page.key('Tab'); await sleep(40);
      if (await page.eval("document.activeElement.id==='after'")) { seen.out = true; break; }
      const on = await page.eval("[...document.querySelectorAll('beatscript-box')].indexOf(document.activeElement)");
      if (on >= 0) seen[boxes[on]].push(await by(boxes[on]).eval("document.activeElement.id||document.activeElement.tagName"));
    }
    for (const b of boxes) check(`keys: ${b}: Tab reaches its button, its ? and its link`, ['btn', 'help', 'full'].every((k) => seen[b].includes(k)) && !seen[b].includes('BODY'), seen[b]);
    check('keys: and leaves the last box for the page', seen.out === true);
    // Acid's tongue wiggles every three seconds: one that is under way may end, then nothing moves for longer than that
    await Promise.all(boxes.map(async (b) => {
      await by(b).cdp('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-motion', value: 'reduce' }] }); await sleep(1500);
      const got = await by(b).eval("(async()=>{const m=new Set();for(const t=performance.now();performance.now()-t<4000;await new Promise((k)=>setTimeout(k,40)))for(const a of document.getAnimations())if(a.playState==='running'&&a.effect.getComputedTiming().duration>20)m.add(a.effect.target.id||a.effect.target.tagName);return{asked:matchMedia('(prefers-reduced-motion: reduce)').matches,moved:[...m]}})()", true);
      check(`keys: ${b}: less motion asked for, nothing in the waiting box moves for four seconds`, got.asked && !got.moved.length, got);
    }));
    const f = by('acid');
    await page.eval("document.querySelector('beatscript-box').shadowRoot.querySelector('iframe').focus()"); await f.eval("document.getElementById('btn').focus()");
    await page.key('Enter'); await f.waitFor(LIVE('acid'), 8000).catch(() => {});
    check('keys: Enter on the button starts it', await f.eval(LIVE('acid')));
  } finally { await page.close(); }
}

async function attrs() {
  const page = await open(`${TAG}${tag('acid')}<beatscript-box name="nope"><b>inside</b></beatscript-box><beatscript-box></beatscript-box>`);
  try {
    const src = () => page.eval("document.querySelector('beatscript-box').shadowRoot.querySelector('iframe').getAttribute('src')");
    await page.frames(1);
    check('attrs: a name that is no box is a link to the boxes', await page.eval("[...document.querySelectorAll('beatscript-box')].slice(1).every((e)=>e.shadowRoot.querySelector('a').getAttribute('href').endsWith('/boxes/')&&!e.shadowRoot.querySelector('iframe'))"));
    const loads = await page.eval("new Promise((ok)=>{const e=document.querySelector('beatscript-box');let n=0;new MutationObserver((l)=>{n+=l.filter((m)=>m.addedNodes.length).length}).observe(e.shadowRoot,{childList:true});e.setAttribute('name','deep');e.setAttribute('seed','b7q2');e.setAttribute('depth','5');e.removeAttribute('swing');setTimeout(()=>ok(n),400)})", true);
    check('attrs: four changes at once are one load', loads === 1 && /\/boxes\/deep\/embed\?seed=b7q2&depth=5$/.test(await src()), [loads, await src()]);
    const f = (await (async () => { for (;;) { const l = await page.frames(1); const g = l.find((x) => x.url.includes('/deep/')); if (g) return g; await sleep(100); } })());
    check('attrs: the new box has the new knobs', (await knobs(f)).depth === 5, await knobs(f));
    await page.eval("document.querySelector('beatscript-box').setAttribute('size','large')"); await sleep(200);
    check('attrs: a new size does not load it again', (await page.eval("Math.round(document.querySelector('beatscript-box').getBoundingClientRect().width)")) === 520 && (await f.eval('1')) === 1);
    await page.eval("document.querySelector('beatscript-box').setAttribute('depth','99999')"); await sleep(200);
    check('attrs: a number that is too large is left out or brought in', !/99999/.test(await src()), await src());
    await page.eval("document.querySelector('beatscript-box').remove()"); await sleep(200);
    const e = page.errors().filter((l) => !/name is one of/.test(l.text));
    check('attrs: taken off the page, no error', !e.length, e);
  } finally { await page.close(); }
}

/** Values that make no sense: the box plays without them. */
async function nonsense() {
  const page = await open(`${TAG}<beatscript-box name="radio" station="this is no station {" n="-4" seed="&quot;&gt;"></beatscript-box><beatscript-box name="deep" seed="../x" depth="lots" pace="1" size="vast"></beatscript-box>`, [1280, 1000]);
  try {
    const fs = await page.frames(2), radio = fs.find((f) => f.url.includes('/radio/')), deep = fs.find((f) => f.url.includes('/deep/'));
    await radio.waitFor(`${R}.state.now`, 20000).catch(() => {});
    check('nonsense: the radio has its own station instead', await radio.eval(`!!${R}.state.now&&!!${R}.state.knobs.genre&&${R}.state.n===0`), await radio.eval(`[${R}.state.n,${R}.state.text]`));
    await press(page, radio, 0, '#btn'); await radio.waitFor(LIVE('radio'), 30000); await sleep(2500);
    check('nonsense: and plays it', (await peak(radio, 'radio')) > 0.01);
    await press(page, deep, 1, '#btn'); await deep.waitFor(LIVE('deep'));
    const k = await knobs(deep);
    check('nonsense: Deep starts with a song of its own, its slowest pace and its usual depth', k.pace === 118 && k.depth === 60 && (await deep.eval('song.seed')) > 0, k);
  } finally { await page.close(); }
}

/** At each width: the whole drawing, the ? and the link are in the frame, and neither lies on a control. */
async function sizes() {
  const boxes = [...MADE, 'radio'], widths = [200, 240, 360, 520, 800];
  await Promise.all(boxes.map(async (b) => {
    const page = await open(`${TAG}${widths.map((w) => `<beatscript-box name="${b}" size="${w}"></beatscript-box>`).join('')}`, [1000, 4600]);
    try {
      const fs = await page.frames(widths.length, 30000); await sleep(400);
      const wrong = fs.filter((f) => !f.url.includes(`/boxes/${b}/`)).map((f) => f.url);
      for (const f of page.all()) {
        const r = await f.eval("(()=>{const q=(s)=>document.querySelector(s).getBoundingClientRect(),hit=(a,b)=>a.left<b.right&&b.left<a.right&&a.top<b.bottom&&b.top<a.bottom,out=(r)=>r.left<-1||r.top<-1||r.right>innerWidth+1||r.bottom>innerHeight+1,h=q('#help'),l=q('#full'),bad=[];for(const s of ['#box','#help','#full'])if(out(q(s)))bad.push(s+' is cut');for(const e of document.querySelectorAll('#box [role=slider],#box [role=button],#box [role=switch]')){for(const [n,o] of [['?',h],['link',l]]){const x=(o.left+o.right)/2,y=(o.top+o.bottom)/2,r=o.width/2;for(let i=0;i<16;i++){const t=document.elementsFromPoint(n==='?'?x+Math.cos(i*Math.PI/8)*r*.95:o.left+o.width*i/15,n==='?'?y+Math.sin(i*Math.PI/8)*r*.95:y);if(t.some((z)=>e.contains(z))){bad.push(n+' on '+e.id);break}}}}if(h.width<30)bad.push('? is small');return{w:innerWidth,bad}})()");
        if (r.bad.length) wrong.push(r);
      }
      check(`sizes: ${b} at ${widths.join(', ')} pixels is whole, and ? and the link cover no control`, !wrong.length, wrong);
      await shot(page, `${b}-sizes`);
    } finally { await page.close(); }
  }));
}

/** Chrome set to keep no site data at all: every storage call in the frame throws. */
async function blocked() {
  await Promise.all(['acid', 'radio'].map(async (b) => {
    const page = await open(`${TAG}${tag(b)}`, [1280, 800], { prefs: { profile: { default_content_setting_values: { cookies: 2 } } } });
    try {
      const [f] = await page.frames();
      check(`blocked: ${b}: storage does throw in the frame`, f.url.includes(`/boxes/${b}/`) && await f.eval("(()=>{try{localStorage.getItem('x');return false}catch(e){return e.name==='SecurityError'}})()"));
      if (b === 'radio') await f.waitFor(`${R}.state.now`);
      await press(page, f, 0, '#btn'); await f.waitFor(LIVE(b), 30000);
      if (b === 'radio') await sleep(2500);
      check(`blocked: ${b} still plays`, (await peak(f, b)) > 0.01);
      clean(page, `blocked: ${b}`);
    } finally { await page.close(); }
  }));
}

async function refuse() {
  const no = ['/', '/radio', '/boxes/', '/boxes/acid/', '/boxes/radio/', '/boxes/embed/'];
  for (const p of [...no, '/boxes/acid/embed']) {
    const r = await fetch(`${BASE}${p}`), csp = r.headers.get('content-security-policy') || '', x = r.headers.get('x-frame-options');
    const may = p.endsWith('/acid/embed');
    check(`refuse: ${p} says ${may ? 'any site may' : 'no site may'} frame it`, may ? csp.endsWith('frame-ancestors *') && !x : csp.endsWith("frame-ancestors 'none'") && x === 'DENY', [csp.slice(-24), x]);
  }
  const page = await open(no.map((p) => `<iframe src="${BASE}${p}" width="300" height="200"></iframe>`).join(''));
  try {
    await sleep(1500);
    const list = (await (await fetch(`http://127.0.0.1:${page.port}/json/list`)).json()).filter((t) => t.type === 'iframe');
    const refused = page.logs.filter((l) => /frame-ancestors|X-Frame-Options|refused to connect|Refused to display|Framing/i.test(l.text)).length;
    // a refused frame is still listed under the address it asked for; what it holds is Chrome's own error page
    const holds = await Promise.all(list.map(async (t) => (await attach(t, "document.readyState==='complete'")).eval('location.href')));
    check('refuse: and Chrome shows none of them in a frame', refused >= no.length && holds.length === no.length && holds.every((u) => u.startsWith('chrome-error:')), [refused, holds]);
  } finally { await page.close(); }
}

/** The code in the full box's panel, put on another page as it is, is the same box. */
async function copy(b) {
  const full = await launch({});
  let got;
  try {
    await full.goto(`${BASE}/boxes/${b}/?${b === 'radio' ? `s=${encodeURIComponent(STATION)}&n=4` : 'growl=12&roll=90#k3x9q'}`); await sleep(500);
    if (b === 'radio') await full.waitFor(`${R}.state.now`, 20000);
    await full.click('#btn'); await full.waitFor(b === 'radio' ? `${R}.playing` : 'live', 30000);
    if (b !== 'radio') await full.eval("turn.pace(.25)");
    await full.click('#help'); await sleep(200);
    const seen = (sel) => full.eval(`document.querySelector('${sel}').scrollIntoView({block:'center'})`);
    await seen('.sh-embed summary'); await full.click('.sh-embed summary'); await sleep(200);
    got = {};
    for (const k of ['tag', 'iframe', 'picture']) { got[k] = await full.eval(`(()=>{const s=document.getElementById('embed-kind');s.value='${k}';s.dispatchEvent(new Event('change'));return document.getElementById('embed-code').value})()`); }
    got.knobs = b === 'radio' ? null : await full.eval("Object.fromEntries([...document.querySelectorAll('[data-knob]')].map((e)=>[e.dataset.knob,+e.getAttribute('aria-valuenow')]))");
    await full.cdp('Browser.grantPermissions', { permissions: ['clipboardReadWrite', 'clipboardSanitizedWrite'] }).catch(() => {});
    await seen('#embed-copy'); await full.click('#embed-copy'); await sleep(200);
    const said = await full.eval("document.getElementById('embed-said').textContent");
    check(`copy: ${b}: the button says what it did`, /^(Copied\.|Selected: copy it from here\.)$/.test(said), said);
    await shot(full, `${b}-copy`);
    const e = full.errors().filter((l) => !/404.*\/api\/render\/\w+\/status/.test(l.text));
    check(`copy: ${b}: no error on the full box`, !e.length, e.slice(0, 3));
  } finally { await full.close(); }
  if (SHOTS) console.log(`${got.tag}\n${got.iframe}\n${got.picture}`);
  for (const k of ['tag', 'iframe']) {
    const page = await open(got[k]);
    try {
      const [f] = await page.frames();
      if (b === 'radio') { await f.waitFor(`${R}.state.now`); check(`copy: ${b}: its ${k} is the same station and position`, (await f.eval(`${R}.state.text`)).includes('gen@2 house seed=7') && (await f.eval(`${R}.state.n`)) >= 4, await f.eval(`${R}.state.n`)); continue; }
      await press(page, f, 0, '#btn'); await f.waitFor('live');
      check(`copy: ${b}: its ${k} is the same song and knobs`, (await f.eval(`${b === 'likstatik' ? 'ep' : 'song'}.seed.toString(36)`)) === 'k3x9q' && JSON.stringify(await knobs(f)) === JSON.stringify(got.knobs), [await knobs(f), got.knobs]);
    } finally { await page.close(); }
  }
  {
    const page = await open(got.picture);
    try { await sleep(800); check(`copy: ${b}: its picture shows and is a link`, await page.eval(`(()=>{const i=document.querySelector('a[href*="/boxes/${b}/"] img');return i.complete&&i.naturalWidth===1200&&i.alt.length>10})()`)); } finally { await page.close(); }
  }
}

async function docs() {
  for (const [kind, size] of KINDS) {
    const page = await launch({ width: size[0], height: size[1] });
    try {
      await page.resize(...size); await page.goto(`${BASE}/boxes/embed/`); await sleep(800);
      const r = await page.eval("({n:[...document.querySelectorAll('beatscript-box')].filter((e)=>e.shadowRoot&&e.shadowRoot.querySelector('iframe')).length,wide:document.documentElement.scrollWidth>innerWidth})");
      check(`docs ${kind}: seven live boxes, nothing wider than the page`, r.n === 7 && !r.wide, r);
      await shot(page, `docs-${kind}`);
      const e = page.errors();
      check(`docs ${kind}: no console or policy error`, !e.length, e.slice(0, 3));
    } finally { await page.close(); }
  }
}

/** What the tag asks for: the script alone until a box comes near the window, and each box's own files then. */
async function cost() {
  const page = await launch({});
  try {
    const got = [];
    const sizes = new Map();
    page.listen((d) => {
      if (d.method === 'Network.responseReceived') sizes.set(d.params.requestId, d.params.response.url);
      if (d.method === 'Network.loadingFinished' && sizes.has(d.params.requestId)) got.push([sizes.get(d.params.requestId), d.params.encodedDataLength]);
    });
    await page.cdp('Network.enable');
    pages.push(`${TAG}<div id="far"></div>${'<p>text</p>'.repeat(400)}<beatscript-box name="acid"></beatscript-box>`);
    await page.goto(`${HOST}/${pages.length - 1}`); await sleep(1500);
    const mine = got.filter(([u]) => u.startsWith(BASE));
    const frames = (await (await fetch(`http://127.0.0.1:${page.port}/json/list`)).json()).filter((t) => t.type === 'iframe' && t.url.startsWith(BASE));
    check(`cost: with the box far down the page, only box.js is asked for (${mine.map(([, n]) => n).join()} bytes with its headers)`, mine.length === 1 && mine[0][0].endsWith('/js/box.js') && !frames.length, [mine, frames.length]);
  } finally { await page.close(); }
  for (const b of [...MADE, 'radio']) {
    const p = await launch({});
    try {
      const ids = new Map(), n = { files: 0, bytes: 0 };
      p.listen((d) => { if (d.method === 'Network.responseReceived') ids.set(d.params.requestId, d.params.response.url); if (d.method === 'Network.loadingFinished' && ids.has(d.params.requestId)) { n.files++; n.bytes += d.params.encodedDataLength; } });
      await p.cdp('Network.enable'); await p.goto(`${BASE}/boxes/${b}/embed`); await sleep(900);
      const wasm = [...ids.values()].some((u) => /\.wasm/.test(u));
      check(`cost: ${b} opens with ${n.files} requests, ${Math.round(n.bytes / 1024)} KB, and no engine`, !wasm && n.files > 3 && n.bytes < 1.5e6, n);
    } finally { await p.close(); }
  }
}

const PARTS = { acid: () => one('acid'), tropical: () => one('tropical'), deep: () => one('deep'), dnb: () => one('dnb'), bossa: () => one('bossa'), likstatik: () => one('likstatik'), radio: () => one('radio'), many, turns, keys, attrs, nonsense, sizes, blocked, refuse, 'copy-made': () => copy('dnb'), 'copy-radio': () => copy('radio'), docs, cost };
const named = process.argv.slice(2).filter((a) => PARTS[a]);
const unknown = process.argv.slice(2).find((a, i, l) => !PARTS[a] && !a.startsWith('--') && !(l[i - 1] || '').startsWith('--'));
if (unknown) { console.error(`no part ${unknown}: ${Object.keys(PARTS).join(', ')}`); process.exit(2); }
for (const p of named.length ? named : Object.keys(PARTS)) {
  try { await PARTS[p](); } catch (e) { check(`${p}: ran to its end`, false, String((e && e.stack) || e).slice(0, 400)); }
}
console.log(bad ? `${bad} failed` : 'all ok');
process.exit(bad ? 1 : 0);
