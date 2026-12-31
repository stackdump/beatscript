// boxes-browser.mjs: the music boxes in a real (headless) Chrome under the server's strict policy (site/BOXES.md).
//
//   node site/test/boxes-browser.mjs [part ...] [--base <url>] [--only desk|phone] [--shots <dir>]
//
// Parts, each a Chrome of its own (default: all): shelf, acid, tropical, deep, dnb, bossa, radio, links (old /radio links), offline.
// --base tests a server that is already up (beatscript-serve on localhost: a service worker needs a secure context); without it
// the parts share a mock-server.mjs, and offline has one of its own, which it stops. CHROME as in cdp.mjs; on a machine with no
// sound card BEATSCRIPT_CHROME_ARGS="--disable-audio-output". What a box sounds like is not tested, only that it does sound.
import { spawn } from 'node:child_process';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { launch, sleep } from './cdp.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const opt = (k) => { const i = process.argv.indexOf(`--${k}`); return i < 0 ? null : process.argv[i + 1]; };
const BASE = opt('base');
const SHOTS = opt('shots');
const ONLY = opt('only');
const MADE = ['acid', 'tropical', 'deep', 'dnb', 'bossa'];
const PARTS = ['shelf', ...MADE, 'radio', 'links', 'offline'];
const named = process.argv.slice(2).filter((a) => PARTS.includes(a));
const PHONE = [390, 844], DESK = [1280, 800];
const KINDS = [['desk', DESK], ['phone', PHONE]].filter(([k]) => !ONLY || k === ONLY);
const SIZES = [[320, 568], [360, 640], [375, 667], PHONE, [412, 915], [844, 390], [768, 1024], [1024, 768], DESK, [1920, 1080]];

let bad = 0;
const check = (name, ok, got) => { if (!ok) bad++; console.log(`${ok ? '  ok  ' : '  FAIL'} ${name}${ok || got === undefined ? '' : `: ${JSON.stringify(got)}`}`); };
const serve = async (port) => { const p = spawn('node', [path.join(here, 'mock-server.mjs'), '--port', String(port), '--csp', 'strict'], { stdio: 'ignore' }); for (let i = 0; i < 100; i++) { try { await fetch(`http://127.0.0.1:${port}/boxes/`); break; } catch { await sleep(100); } } return p; };

/** A page that notes what it asks the network for, and records every block of what a box puts out. */
async function open(url, [w, h] = DESK) {
  const page = await launch({ width: w, height: h });
  page.asked = [];
  page.listen((d) => { if (d.method === 'Network.requestWillBeSent') page.asked.push(d.params.request.url); });
  await page.cdp('Network.enable');
  await page.resize(w, h);
  await page.goto(url);
  return page;
}
/** The recorder: [time, peak] for each block of the node `from`, in window.__rec. */
const record = (from, ctx) => `(()=>{const n=${ctx}.createScriptProcessor(1024,2,1);window.__rec=[];window.__rn=n;n.onaudioprocess=(e)=>{let m=0;for(let c=0;c<2;c++)for(const v of e.inputBuffer.getChannelData(c))m=Math.max(m,Math.abs(v));__rec.push([e.playbackTime,m])};${from}.connect(n);n.connect(${ctx}.destination)})()`;
/** The longest silence (under -60 dBFS) in the record, in seconds, and how long the record is. */
const holes = (page) => page.eval('(()=>{let w=0,r=0,a=__rec;for(let i=1;i<a.length;i++){r=a[i][1]<1e-3?r+a[i][0]-a[i-1][0]:0;w=Math.max(w,r)}return{hole:+w.toFixed(3),secs:a.length?+(a[a.length-1][0]-a[0][0]).toFixed(2):0,peak:+Math.max(0,...a.map((x)=>x[1])).toFixed(3)}})()');
const press = async (page, sel, ms = 30) => { const r = await page.rect(sel); const at = { x: r.x + r.w / 2, y: r.y + r.h / 2, button: 'left', clickCount: 1 }; await page.cdp('Input.dispatchMouseEvent', { type: 'mousePressed', ...at }); await sleep(ms); await page.cdp('Input.dispatchMouseEvent', { type: 'mouseReleased', ...at }); };
const drag = async (page, sel, dy) => { const r = await page.rect(sel); const x = r.x + r.w / 2, y = r.y + r.h / 2; await page.cdp('Input.dispatchMouseEvent', { type: 'mousePressed', x, y, button: 'left', clickCount: 1 }); for (let i = 1; i <= 5; i++) await page.cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y: y + dy * i / 5, button: 'left', buttons: 1 }); await page.cdp('Input.dispatchMouseEvent', { type: 'mouseReleased', x, y: y + dy, button: 'left', clickCount: 1 }); };
const arrow = async (page, key, vk) => page.key(key, { code: key, vk });
const shot = async (page, name) => { if (SHOTS) await page.shot(path.join(SHOTS, `${name}.png`)); };

/** The help panel: the same checks on every box, while it plays. */
async function help(page, name, playing) {
  const isOpen = () => page.eval("document.getElementById('panel').open");
  const focus = () => page.eval('document.activeElement && document.activeElement.id');
  check(`${name}: ? is a named button and the panel is shut`, await page.eval("(()=>{const h=document.getElementById('help');return h.tagName==='BUTTON'&&/^Help/.test(h.getAttribute('aria-label'))&&!document.getElementById('panel').open})()"));
  const n0 = await page.eval('__rec.length');
  await press(page, '#help'); await sleep(250);
  check(`${name}: ? opens the panel, with its name, start, knobs and links`, await page.eval("(()=>{const p=document.getElementById('panel'),t=p.innerText;return p.open&&p.matches(':modal')&&/Start/.test(t)&&/Knobs/.test(t)&&/hold to keep/.test(t)&&!!p.querySelector('a[href=\"/boxes/\"]')&&document.getElementById(p.getAttribute('aria-labelledby')).innerText.length>0})()"));
  check(`${name}: the focus is in the panel`, await page.eval("document.getElementById('panel').contains(document.activeElement)"));
  check(`${name}: it says what plays`, /^Playing now/.test(await page.eval("document.getElementById('now').innerText")), await page.eval("document.getElementById('now').innerText"));
  await page.key('Escape'); await sleep(150);
  check(`${name}: Escape closes it and gives the focus back to ?`, !(await isOpen()) && (await focus()) === 'help', await focus());
  await page.key('Enter'); await sleep(150);
  check(`${name}: Enter on ? opens it`, await isOpen());
  await press(page, '#panel-x'); await sleep(150);
  check(`${name}: × closes it`, !(await isOpen()));
  await press(page, '#help'); await sleep(150);
  const r = await page.rect('#panel');
  const out = r.y > 8 ? { x: r.x + r.w / 2, y: r.y / 2 } : { x: r.x / 2, y: r.y + r.h / 2 };
  for (const type of ['mousePressed', 'mouseReleased']) await page.cdp('Input.dispatchMouseEvent', { type, ...out, button: 'left', clickCount: 1 });
  await sleep(150);
  check(`${name}: a tap outside closes it`, !(await isOpen()));
  check(`${name}: the music went on through all of it`, (await page.eval(playing)) && (await page.eval('__rec.length')) > n0 + 20);
}
/** ? never lies on a control, at any size; and the pulse is there until the first start only. */
async function layout(page, name, box) {
  const over = [];
  for (const [w, h] of SIZES) {
    await page.resize(w, h); await sleep(60);
    const o = await page.eval(`(()=>{const a=document.getElementById('help').getBoundingClientRect(),hit=[];if(a.right>innerWidth||a.left<0||a.width<44||a.height<44)hit.push('off the page or small');for(const e of document.querySelectorAll('#box [role=slider],#box [role=button],#box [role=switch]')){const b=e.getBoundingClientRect();if(b.left<a.right&&b.right>a.left&&b.top<a.bottom&&b.bottom>a.top)hit.push(e.id)}if(document.documentElement.scrollWidth>innerWidth+1)hit.push('scrolls sideways');return hit})()`);
    if (o.length) over.push([`${w}x${h}`, o]);
  }
  check(`${name}: ? covers no control at ${SIZES.length} sizes`, !over.length, over);
  await page.resize(...box);
}
const pulse = (page) => page.eval("getComputedStyle(document.getElementById('btn')).animationName");
/** Acid's start button is a tongue, which wiggles every three seconds instead: does it, in the next four? */
const wiggles = (page) => page.eval("new Promise((ok)=>{const t=performance.now();(function f(){if(document.getElementById('lick').getAnimations().length)ok(true);else if(performance.now()-t>4000)ok(false);else requestAnimationFrame(f)})()})", true);
// (the radio asks whether a track is rendered: beatscript-serve's answer for one that is not is a 404, which Chrome logs)
const clean = (page, name) => { const e = page.errors().filter((l) => !/404.*\/api\/render\/\w+\/status/.test(l.text)); check(`${name}: no console or policy error`, !e.length, e.slice(0, 4)); };

async function aBox(base, b) {
  for (const [kind, size] of KINDS) {
    const name = `${b} ${kind}`, at = `${base}/boxes/${b}/`;
    const page = await open(at, size);
    try {
      await sleep(500);
      if (kind === 'desk') await layout(page, name, size);
      if (b === 'acid') check(`${name}: the tongue wiggles before the first start`, (await pulse(page)) === 'none' && await wiggles(page));
      else check(`${name}: the start button pulses before the first start`, (await pulse(page)) === 'sh-pulse', await pulse(page));
      await page.cdp('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-motion', value: 'reduce' }] });
      check(`${name}: not with reduced motion`, (await pulse(page)) === 'none' && !(b === 'acid' && (await sleep(1200), await wiggles(page))));
      await page.cdp('Emulation.setEmulatedMedia', { features: [] });
      await sleep(300);
      await shot(page, `${b}-${kind}`);
      await press(page, '#btn'); await sleep(300);
      check(`${name}: the button starts it`, await page.eval("live&&ctx.state==='running'&&document.getElementById('sw').getAttribute('aria-checked')==='true'"));
      check(`${name}: and stops pulsing, with its next label`, (await pulse(page)) === 'none' && /^New /.test(await page.eval("document.getElementById('btn').getAttribute('aria-label')")));
      await page.eval(record('bus', 'ctx')); await sleep(2500);
      const seed = await page.eval('song.seed');
      await press(page, '#btn'); await sleep(2500);
      check(`${name}: a press while it plays is a new song`, (await page.eval('song.seed')) !== seed);
      const h = await holes(page);
      check(`${name}: it sounds, and the change of song is not silent (longest silence ${h.hole} s of ${h.secs} s)`, h.peak > 0.02 && h.hole < 0.6 && h.secs > 4, h);
      await press(page, '#btn', 600);
      check(`${name}: held, it stays, and says so`, (await page.eval('held')) && (await page.eval("document.getElementById('note').textContent")).length > 10);
      await press(page, '#btn', 600);
      check(`${name}: held again, it goes on`, !(await page.eval('held')));
      const moved = await page.eval("[...document.querySelectorAll('.k')].map((k)=>k.id)");
      for (const id of moved) {
        const v0 = await page.eval(`+document.getElementById('${id}').getAttribute('aria-valuenow')`);
        const high = await page.eval(`(()=>{const a=(k)=>+document.getElementById('${id}').getAttribute('aria-value'+k);return a('now')-a('min')>a('max')-a('now')})()`);
        await drag(page, `#${id}`, high ? 60 : -60);
        const v1 = await page.eval(`+document.getElementById('${id}').getAttribute('aria-valuenow')`);
        await page.eval(`document.getElementById('${id}').focus()`);
        for (let i = 0; i < 2; i++) await (high ? arrow(page, 'ArrowUp', 38) : arrow(page, 'ArrowDown', 40));
        const v2 = await page.eval(`+document.getElementById('${id}').getAttribute('aria-valuenow')`);
        check(`${name}: ${id} turns by drag and by key`, v1 !== v0 && v2 !== v1, [v0, v1, v2]);
      }
      if (b === 'tropical') {
        check(`${name}: the umbrella twirls at the drop, not before it`, await page.eval("(()=>{let i=0;while(song.bar(i).sec!=='drop')i++;const c=(n)=>{parasol.rest();mood(song.bar(n));return parasol.on};const ok=!c(0)&&c(i);parasol.rest();return ok})()"));
      }
      await help(page, name, 'live');
      await press(page, '#help'); await sleep(300); await shot(page, `${b}-${kind}-help`); await page.key('Escape');
      if (kind === 'desk') await hidden(page, name, base, 'live');
      await press(page, '#sw'); await sleep(200);
      check(`${name}: the switch turns it off`, !(await page.eval('live')));
      const own = [`${base}/boxes/${b}/`, `${base}/boxes/shell/`, 'blob:', 'data:'];
      const strays = page.asked.filter((u) => !own.some((o) => u.startsWith(o)));
      check(`${name}: it asks for its own files and the shell's only`, !strays.length, strays);
      clean(page, name);
    } finally { await page.close(); }
  }
}
/** Another tab in front: the page is hidden, its animation stops, and the sound goes on without a hole. */
async function hidden(page, name, base, playing, secs = 6) {
  const list = await (await fetch(`http://127.0.0.1:${page.port}/json/list`)).json();
  const me = list.find((t) => t.type === 'page' && t.url.startsWith(base)).id;
  const { targetId } = await page.cdp('Target.createTarget', { url: 'about:blank' });
  await page.cdp('Target.activateTarget', { targetId }); await sleep(1200);
  await page.eval('__rec.length=0'); await sleep(secs * 1000);
  const vis = await page.eval('document.visibilityState'), h = await holes(page);
  check(`${name}: hidden behind another tab for ${secs} s it goes on (longest silence ${h.hole} s of ${h.secs} s)`, vis === 'hidden' && (await page.eval(playing)) && h.hole < 1.5 && h.secs > secs - 1.5 && h.peak > 0.01, { vis, ...h });
  await page.cdp('Target.activateTarget', { targetId: me }); await page.cdp('Target.closeTarget', { targetId }); await sleep(500);
}

async function shelf(base) {
  for (const [kind, size] of KINDS) {
    const name = `shelf ${kind}`, page = await open(`${base}/boxes`, size);
    try {
      await page.waitFor("document.querySelectorAll('#shelf .has-pic').length===6"); await sleep(500);
      check(`${name}: /boxes goes to /boxes/`, (await page.eval('location.pathname')) === '/boxes/');
      check(`${name}: six boxes, in order, each a link with its picture`, (await page.eval("[...document.querySelectorAll('#shelf a')].map((a)=>a.getAttribute('href')).join()")) === '/boxes/radio/,/boxes/acid/,/boxes/tropical/,/boxes/deep/,/boxes/dnb/,/boxes/bossa/');
      check(`${name}: nothing wider than the page`, await page.eval('document.documentElement.scrollWidth<=innerWidth+1'));
      await shot(page, name.replace(' ', '-'));
      const strays = page.asked.filter((u) => !u.startsWith(`${base}/boxes`));
      check(`${name}: it asks for nothing outside /boxes/`, !strays.length, strays);
      await press(page, '#shelf li:nth-child(2) a'); await sleep(900);
      check(`${name}: a card opens its box`, (await page.eval('location.pathname')) === '/boxes/acid/');
      clean(page, name);
    } finally { await page.close(); }
  }
}

const R = 'window.__radio';
const READY = `!!(${R}&&${R}.state.knobs)`;
async function radio(base) {
  for (const [kind, size] of KINDS) {
    const name = `radio ${kind}`, page = await open(`${base}/boxes/radio/`, size);
    try {
      await page.waitFor(READY, 20000); await sleep(400);
      if (kind === 'desk') await layout(page, name, size);
      check(`${name}: the start button pulses`, (await pulse(page)) === 'sh-pulse');
      check(`${name}: the eyes are the station's genre and tempo`, await page.eval(`(()=>{const k=${R}.state.knobs,g=document.getElementById('eye-genre').getAttribute('aria-valuetext'),t=+document.getElementById('eye-tempo').getAttribute('aria-valuenow');return g===k.genre&&(!k.tempo||Math.abs(t-k.tempo)<=1)})()`));
      check(`${name}: the player under it is all there`, await page.eval("['p-genre','p-genre-lock','p-next','p-prev','p-play','p-stop','p-mode','p-auto-master','p-eq','p-peek','pl-rows','pl-like','pl-scan','pl-add','r-tune','r-scan','r-copy'].filter((i)=>!document.getElementById(i)).join()") === '', await page.eval("[...document.querySelectorAll('main [id]')].map((e)=>e.id).join()"));
      await shot(page, `radio-${kind}`);
      await press(page, '#btn');
      await page.waitFor(`${R}.playing&&${R}.analyser&&${R}.handoff.current`, 30000);
      await page.eval(record(`${R}.analyser`, `${R}.ctx`)); await sleep(2500);
      check(`${name}: the beak starts it`, (await holes(page)).peak > 0.01, await holes(page));
      check(`${name}: no more pulse, and the moon is on`, (await pulse(page)) === 'none' && (await page.eval("document.getElementById('sw').getAttribute('aria-checked')")) === 'true');
      const was = await page.eval(`${R}.handoff.current.desc.key||${R}.handoff.current.desc.title`);
      await press(page, '#btn');
      await page.waitFor(`(${R}.handoff.current.desc.key||${R}.handoff.current.desc.title)!==${JSON.stringify(was)}`, 40000); await sleep(1500);
      const h = await holes(page);
      check(`${name}: the beak again is the next track, with no dead air (longest silence ${h.hole} s of ${h.secs} s)`, h.hole < 0.6, h);
      await press(page, '#btn', 600); await sleep(300);
      check(`${name}: held, the genre is locked, on the player's own lock too`, (await page.eval(`${R}.state.locks.includes('genre')`)) && (await page.eval("document.getElementById('eye-genre').getAttribute('aria-disabled')")) === 'true');
      await press(page, '#btn', 600); await sleep(300);
      check(`${name}: held again, it is free`, !(await page.eval(`${R}.state.locks.includes('genre')`)));
      const g0 = await page.eval(`${R}.state.knobs.genre`);
      await page.eval("document.getElementById('eye-genre').focus()");
      await arrow(page, g0 === 'techno' ? 'ArrowRight' : 'ArrowLeft', 39); await page.waitFor(`${R}.state.knobs.genre!==${JSON.stringify(g0)}`, 8000).catch(() => {});
      check(`${name}: the left eye picks a genre`, (await page.eval(`${R}.state.knobs.genre`)) !== g0);
      const t0 = await page.eval(`${R}.state.knobs.tempo||0`);
      await drag(page, '#eye-tempo', -20); await page.waitFor(`(${R}.state.knobs.tempo||0)!==${t0}`, 8000).catch(() => {});
      check(`${name}: the right eye picks a tempo`, (await page.eval(`${R}.state.knobs.tempo||0`)) !== t0, t0);
      check(`${name}: its address stays under /boxes/radio/`, /^\/boxes\/radio\/\?s=/.test(await page.eval('location.pathname+location.search')), await page.eval('location.href'));
      await help(page, name, `${R}.playing`);
      await press(page, '#help'); await sleep(300); await shot(page, `radio-${kind}-help`); await page.key('Escape'); await sleep(200);
      if (kind === 'desk') await hidden(page, name, base, `${R}.playing`);
      await press(page, '#sw'); await sleep(300);
      check(`${name}: the moon turns it off`, !(await page.eval(`${R}.playing`)));
      clean(page, name);
    } finally { await page.close(); }
  }
}

/** Every form of radio link in use: at both addresses it opens the same station at the same position. */
async function links(base) {
  const page = await open(`${base}/radio`);
  try {
    await page.waitFor(READY, 20000);
    const text = '#! name: old link\nstation {\n  from gen@2 techno seed=42\n  next seed=+2\n}\n', s = encodeURIComponent(text);
    const state = () => page.eval(`(()=>{const s=${R}.state;return JSON.stringify([s.text,s.n])})()`);
    const plain = await state();
    const go = async (u) => { await page.goto(`${base}${u}`); await page.waitFor(READY, 20000); return state(); };
    check('links: /radio opens the default station, and its own address is as before', plain.length > 20 && !(await page.eval("location.pathname.startsWith('/boxes')")));
    check('links: /boxes/radio/ is the same', (await go('/boxes/radio/')) === plain);
    const want = JSON.stringify([text, 7]);
    for (const u of [`/radio?s=${s}&n=7`, `/radio/?s=${s}&n=7`, `/boxes/radio?s=${s}&n=7`, `/boxes/radio/?s=${s}&n=7`]) { const got = await go(u); check(`links: ${u.split('?')[0]}?s=…&n=7`, got === want, got); }
    await page.eval(`${R}.goto(8)`); await sleep(400);
    check('links: stepping keeps the box address', /^\/boxes\/radio\/\?s=.*&n=8$/.test(await page.eval('location.pathname+location.search')));
    await go(`/radio?s=${s}&n=7`); await page.eval(`${R}.goto(8)`); await sleep(400);
    check('links: at /radio it keeps /radio', /^\/radio\?s=.*&n=8$/.test(await page.eval('location.pathname+location.search')), await page.eval('location.href'));
    check('links: n alone', JSON.parse(await go('/radio?n=5'))[1] === 5);
    const cid = await page.eval("fetch('/api/examples').then((r)=>r.json()).then((l)=>((l.examples||l)[0]||{}).cid)", true);
    for (const at of ['/radio', '/boxes/radio/']) {
      await go(`${at}?queue=${cid}`);
      await page.waitFor(`((${R}.queue||{}).up_next||[]).some((x)=>x.cid==='${cid}')`, 8000).catch(() => {});
      check(`links: ${at}?queue=<cid> queues it`, await page.eval(`((${R}.queue||{}).up_next||[]).some((x)=>x.cid==='${cid}')`));
    }
    await page.goto(`${base}/`); await sleep(1000);
    const home = await page.eval("['lnk-boxes','lnk-radio'].map((i)=>document.getElementById(i).getAttribute('href')).join()");
    check('links: the home page links the shelf and the radio', home === '/boxes/,/radio', home);
  } finally { await page.close(); }
}

/** The network gone: a box that was opened plays, the shelf stands, the radio says it cannot, and the site's own worker is unharmed. */
async function offline(base, server) {
  const page = await open(`${base}/`);
  try {
    await sleep(1500);
    for (const b of ['', ...MADE.map((x) => `${x}/`), 'radio/']) { await page.goto(`${base}/boxes/${b}`); await page.waitFor(`navigator.serviceWorker.controller&&navigator.serviceWorker.controller.scriptURL.endsWith('/boxes/${b}sw.js')&&navigator.serviceWorker.controller.state==='activated'`, 15000).catch(() => {}); check(`offline: /boxes/${b} is its own worker's`, await page.eval(`!!navigator.serviceWorker.controller&&navigator.serviceWorker.controller.scriptURL.endsWith('/boxes/${b}sw.js')`)); }
    await page.goto(`${base}/radio`); await sleep(800);
    check('offline: /radio is not the radio box’s worker’s', await page.eval("!(navigator.serviceWorker.controller&&/boxes/.test(navigator.serviceWorker.controller.scriptURL))"));
    const keys = await page.eval('caches.keys()', true);
    check('offline: one cache each', ['shelf', ...MADE, 'radio'].every((b) => keys.filter((k) => k.startsWith(`box-${b}-`)).length === 1), keys);
    const scopes = await page.eval('navigator.serviceWorker.getRegistrations().then((l)=>l.map((r)=>new URL(r.scope).pathname).sort())', true);
    check('offline: one worker for each scope, and the site’s own', scopes.join() === ['/', '/boxes/', ...['acid', 'bossa', 'deep', 'dnb', 'radio', 'tropical'].map((b) => `/boxes/${b}/`)].join(), scopes);
    if (!server) return;
    server.kill(); await sleep(300);
    await page.goto(`${base}/boxes/`); await sleep(800);
    check('offline: the shelf stands, with its six pictures', (await page.eval("document.querySelectorAll('#shelf .has-pic').length")) === 6);
    for (const b of MADE) {
      await page.goto(`${base}/boxes/${b}/`); await sleep(500);
      await press(page, '#btn'); await sleep(200); await page.eval(record('bus', 'ctx')); await sleep(1800);
      const h = await holes(page);
      check(`offline: ${b} plays`, h.peak > 0.01 && (await page.eval('live')), h);
    }
    await page.goto(`${base}/boxes/radio/?n=3`); await sleep(500);
    check('offline: the radio says there is no connection', /No connection/.test(await page.eval('document.body.innerText')));
  } finally { await page.close(); }
}

const RUN = { shelf, radio, links, ...Object.fromEntries(MADE.map((b) => [b, (base) => aBox(base, b)])) };
const PORT = 18900 + (process.pid % 40) * 2;
let mock = null;
const base = BASE || `http://127.0.0.1:${PORT}`;
try {
  if (!BASE && named.join() !== 'offline') mock = await serve(PORT);
  for (const p of named.length ? named : PARTS) {
    try {
      if (p !== 'offline') await RUN[p](base);
      else if (BASE) await offline(BASE, null);
      else { const own = await serve(PORT + 1); try { await offline(`http://127.0.0.1:${PORT + 1}`, own); } finally { own.kill(); } }
    } catch (e) { check(`${p}: ran to the end`, false, e.message); }
  }
} finally { if (mock) mock.kill(); }
console.log(bad ? `${bad} FAILED` : 'all passed');
process.exit(bad ? 1 : 0);
