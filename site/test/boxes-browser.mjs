// boxes-browser.mjs: the music boxes in a real (headless) Chrome under the server's strict policy (site/BOXES.md).
//
//   node site/test/boxes-browser.mjs [part ...] [--base <url>] [--only desk|phone] [--shots <dir>]
//
// Parts, each a Chrome of its own (default: all): shelf, acid, tropical, deep, dnb, bossa, likstatik, radio, genres (every way to change it, with no silence), eq (the radio's wing), links (old /radio links), offline.
// --base tests a server that is already up (beatscript-serve on localhost: a service worker needs a secure context); without it
// the parts share a mock-server.mjs, and offline has one of its own, which it stops. CHROME as in cdp.mjs; on a machine with no
// sound card BEATSCRIPT_CHROME_ARGS="--disable-audio-output". What a box sounds like is not tested, only that it does sound.
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { launch, sleep } from './cdp.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const opt = (k) => { const i = process.argv.indexOf(`--${k}`); return i < 0 ? null : process.argv[i + 1]; };
const BASE = opt('base');
const SHOTS = opt('shots');
const ONLY = opt('only');
const MADE = ['acid', 'tropical', 'deep', 'dnb', 'bossa', 'likstatik'];
const PARTS = ['shelf', ...MADE, 'radio', 'genres', 'eq', 'links', 'offline'];
const named = process.argv.slice(2).filter((a) => PARTS.includes(a));
const LIST = JSON.parse(fs.readFileSync(path.join(here, '../web/boxes/boxes.json'), 'utf8'));
const PHONE = [390, 844], DESK = [1280, 800];
const KINDS = [['desk', DESK], ['phone', PHONE]].filter(([k]) => !ONLY || k === ONLY);
const SIZES = [[320, 568], [568, 320], [667, 375], [360, 640], [375, 667], PHONE, [412, 915], [844, 390], [768, 1024], [1024, 768], DESK, [1920, 1080]];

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
async function help(page, name, playing, says = '/Knobs/.test(t)&&/hold (to keep|for a new)/.test(t)') {
  const isOpen = () => page.eval("document.getElementById('panel').open");
  const focus = () => page.eval('document.activeElement && document.activeElement.id');
  check(`${name}: ? is a named button and the panel is shut`, await page.eval("(()=>{const h=document.getElementById('help');return h.tagName==='BUTTON'&&/^Help/.test(h.getAttribute('aria-label'))&&!document.getElementById('panel').open})()"));
  const n0 = await page.eval('__rec.length');
  await press(page, '#help'); await sleep(250);
  check(`${name}: ? opens the panel, with its name, start, knobs and links`, await page.eval(`(()=>{const p=document.getElementById('panel'),t=p.innerText;return p.open&&p.matches(':modal')&&/Start/.test(t)&&${says}&&!!p.querySelector('a[href="/boxes/"]')&&document.getElementById(p.getAttribute('aria-labelledby')).innerText.length>0})()`));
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
/** The menu, opposite the ?: every box of the list, this one marked, while the music goes on. */
async function menu(page, name, playing) {
  const isOpen = () => page.eval("document.getElementById('boxes').open");
  const focus = () => page.eval('document.activeElement && document.activeElement.id');
  const n0 = await page.eval('__rec.length');
  check(`${name}: the menu is a named button, as large as the ? and level with it`, await page.eval("(()=>{const m=document.getElementById('menu'),a=m.getBoundingClientRect(),b=document.getElementById('help').getBoundingClientRect();const i=m.querySelector('svg').getBoundingClientRect();return m.getAttribute('aria-label')==='Other boxes'&&i.width<a.width&&Math.abs(i.left+i.right-a.left-a.right)<2&&Math.abs(i.top+i.bottom-a.top-a.bottom)<2&&a.width===b.width&&a.height===b.height&&a.top===b.top&&Math.abs(a.left-(document.documentElement.clientWidth-b.right))<1&&!document.getElementById('boxes').open})()"));
  await press(page, '#menu'); await page.waitFor(`document.querySelectorAll('#boxes-list a').length===${LIST.length}`, 5000).catch(() => {});
  // the pictures come after the list, from the network: wait until none is still on its way, not a fixed time (on the live site six
  // of seven were not there after 400 ms). One that fails to load is taken out by the page, so it is still missing below
  await page.waitFor("[...document.querySelectorAll('#boxes-list img')].every((i)=>i.complete)", 15000).catch(() => {}); await sleep(400);
  const got = await page.eval("(()=>{const d=document.getElementById('boxes'),l=[...d.querySelectorAll('#boxes-list a')];return{modal:d.matches(':modal'),names:l.map((a)=>a.querySelector('b').textContent),to:l.map((a)=>new URL(a.href).pathname),here:l.filter((a)=>a.getAttribute('aria-current')).map((a)=>new URL(a.href).pathname),faces:l.filter((a)=>{const i=a.querySelector('img');return i&&i.naturalWidth}).length,small:l.filter((a)=>{const r=a.getBoundingClientRect();return r.width<44||r.height<44}).length,links:[...d.querySelectorAll('.links a')].map((a)=>new URL(a.href).pathname),wide:d.scrollWidth>d.clientWidth}})()");
  check(`${name}: it has every box of the shelf with its face, and the shelf and BeatScript`, got.modal && got.names.join() === LIST.map((b) => b.name).join() && got.to.join() === LIST.map((b) => b.url).join() && got.faces === LIST.length && !got.small && !got.wide && got.links.join() === '/boxes/,/', got);
  check(`${name}: this box is the one marked`, got.here.join() === `/boxes/${name.split(' ')[0]}/`, got.here);
  await shot(page, `${name.replace(' ', '-')}-menu`);
  await press(page, '#boxes-list a[aria-current]'); await sleep(150);
  check(`${name}: a press on this box closes it, and the box plays on`, !(await isOpen()) && (await page.eval(playing)));
  await page.eval("document.getElementById('menu').focus()"); await page.key('Enter'); await sleep(150);
  check(`${name}: Enter opens the menu`, await isOpen());
  await page.key('Escape'); await sleep(150);
  check(`${name}: Escape closes it and gives the focus back`, !(await isOpen()) && (await focus()) === 'menu', await focus());
  await press(page, '#menu'); await sleep(150); await press(page, '#boxes-x'); await sleep(150);
  check(`${name}: × closes it too`, !(await isOpen()) && (await focus()) === 'menu');
  await press(page, '#menu'); await sleep(150);
  const r = await page.rect('#boxes'), out = r.y > 8 ? { x: r.x + r.w / 2, y: r.y / 2 } : { x: r.x / 2, y: r.y + r.h / 2 };
  for (const type of ['mousePressed', 'mouseReleased']) await page.cdp('Input.dispatchMouseEvent', { type, ...out, button: 'left', clickCount: 1 });
  await sleep(150);
  check(`${name}: and a tap outside`, !(await isOpen()));
  check(`${name}: only one panel is open at a time`, await page.eval("(()=>{const g=(i)=>document.getElementById(i);g('menu').click();const a=g('boxes').open;g('help').click();const b=!g('boxes').open&&g('panel').open;g('menu').click();const c=g('boxes').open&&!g('panel').open;g('boxes-x').click();return a&&b&&c&&!document.querySelector('dialog[open]')})()"));
  check(`${name}: the music went on behind the menu`, (await page.eval(playing)) && (await page.eval('__rec.length')) > n0 + 20);
}
/** ? and the menu never lie on a control, at any size; and the pulse is there until the first start only. */
async function layout(page, name, box) {
  const over = [];
  for (const [w, h] of SIZES) {
    await page.resize(w, h); await sleep(60);
    const o = await page.eval(`(()=>{const hit=[];for(const i of ['help','menu']){const a=document.getElementById(i).getBoundingClientRect();if(a.right>innerWidth||a.left<0||a.width<44||a.height<44)hit.push(i+' is off the page or small');for(const e of document.querySelectorAll('#box [role=slider],#box [role=button],#box [role=switch]')){const b=e.getBoundingClientRect();if(b.left<a.right&&b.right>a.left&&b.top<a.bottom&&b.bottom>a.top)hit.push(i+' on '+e.id)}}if(document.documentElement.scrollWidth>innerWidth+1)hit.push('scrolls sideways');return hit})()`);
    if (o.length) over.push([`${w}x${h}`, o]);
  }
  check(`${name}: ? and the menu cover no control at ${SIZES.length} sizes`, !over.length, over);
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
      const tv = b === 'likstatik', now = tv ? 'ep.seed+":"+B.seg.i' : 'song.seed'; // the TV's button goes to the next part of its episode
      const seed = await page.eval(now);
      await press(page, '#btn'); await sleep(2500);
      check(`${name}: a press while it plays is a new ${tv ? 'part' : 'song'}`, (await page.eval(now)) !== seed);
      const h = await holes(page);
      check(`${name}: it sounds, and the change of song is not silent (longest silence ${h.hole} s of ${h.secs} s)`, h.peak > 0.02 && h.hole < 0.6 && h.secs > 4, h);
      if (tv) {
        const e = await page.eval('ep.seed');
        await press(page, '#btn', 800);
        check(`${name}: held, it is a new episode, and says so`, (await page.eval('ep.seed')) !== e && /^Episode/.test(await page.eval("document.getElementById('note').textContent")) && (await page.eval('live')));
        const two = await open(`${at}#snow`, size); // another tab: a link opens its episode, a reload after it played and a hold give a new one
        try {
          const ready = () => two.waitFor('!!text', 8000), seed = () => two.eval("live&&ctx.state==='running'&&ep.seed.toString(36)");
          await ready(); await press(two, '#btn'); await sleep(400);
          check(`${name}: a link opens its episode`, (await seed()) === 'snow', await seed());
          await two.eval('location.reload()'); await sleep(800); await ready(); await press(two, '#btn'); await sleep(400);
          const again = await seed();
          check(`${name}: a reload after it played is a new one`, again && again !== 'snow', again);
          await two.eval("location.hash='snow'"); await sleep(300);
          check(`${name}: another address in the same tab opens it`, (await seed()) === 'snow', await seed());
          await press(two, '#sw'); await sleep(200); await press(two, '#btn', 800); await sleep(300);
          const held = await seed();
          check(`${name}: held while off, it starts with a new episode`, held && held !== 'snow', held);
        } finally { await two.close(); }
      } else {
        await press(page, '#btn', 600);
        check(`${name}: held, it stays, and says so`, (await page.eval('held')) && (await page.eval("document.getElementById('note').textContent")).length > 10);
        await press(page, '#btn', 600);
        check(`${name}: held again, it goes on`, !(await page.eval('held')));
      }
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
      await press(page, '#help'); await sleep(300); await shot(page, `${b}-${kind}-help`); await page.key('Escape'); await sleep(150);
      await menu(page, name, 'live');
      if (kind === 'desk') await hidden(page, name, base, 'live');
      await press(page, '#sw'); await sleep(200);
      check(`${name}: the switch turns it off`, !(await page.eval('live')));
      const own = [`${base}/boxes/${b}/`, `${base}/boxes/shell/`, 'blob:', 'data:'];
      const menus = [`${base}/boxes/boxes.json`, ...LIST.map((x) => `${base}${x.url}icons/icon-192.png`)];
      const strays = page.asked.filter((u) => !own.some((o) => u.startsWith(o)) && !menus.includes(u));
      check(`${name}: it asks for its own files, the shell's and the menu's only`, !strays.length, strays);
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
      await page.waitFor("document.querySelectorAll('#shelf .has-pic').length===7"); await sleep(500);
      check(`${name}: /boxes goes to /boxes/`, (await page.eval('location.pathname')) === '/boxes/');
      check(`${name}: seven boxes, in order, each a link with its picture`, (await page.eval("[...document.querySelectorAll('#shelf a')].map((a)=>a.getAttribute('href')).join()")) === '/boxes/radio/,/boxes/acid/,/boxes/tropical/,/boxes/deep/,/boxes/dnb/,/boxes/bossa/,/boxes/likstatik/');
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
      check(`${name}: the eyes are the station's genre and tempo`, await page.eval(`(()=>{const k=${R}.state.knobs,g=document.getElementById('eye-genre').getAttribute('aria-valuetext'),t=+document.getElementById('eye-tempo').getAttribute('aria-valuenow');return g.toLowerCase()===k.genre&&(!k.tempo||Math.abs(t-k.tempo)<=1)})()`));
      check(`${name}: the owl is the whole page: no header, no player, nothing to scroll`, await page.eval("!document.querySelector('header,table,main select,.plist,#p-play')&&document.documentElement.scrollHeight<=innerHeight+1&&document.documentElement.scrollWidth<=innerWidth+1"));
      check(`${name}: in the middle`, await page.eval("(()=>{const r=document.getElementById('sign').getBoundingClientRect();return Math.abs(r.x+r.width/2-innerWidth/2)<2})()"));
      await shot(page, `radio-${kind}`);
      await press(page, '#btn');
      await page.waitFor(`${R}.playing&&${R}.analyser&&${R}.handoff.current`, 30000);
      await page.eval(record(`${R}.analyser`, `${R}.ctx`)); await sleep(2500);
      check(`${name}: the beak starts it`, (await holes(page)).peak > 0.01, await holes(page));
      check(`${name}: no more pulse, and the moon is on`, (await pulse(page)) === 'none' && (await page.eval("document.getElementById('sw').getAttribute('aria-checked')")) === 'true');
      const was = await page.eval(`${R}.handoff.current.desc.key||${R}.handoff.current.desc.title`);
      await press(page, '#btn');
      await page.waitFor(`(${R}.handoff.current.desc.key||${R}.handoff.current.desc.title)!==${JSON.stringify(was)}`, 40000); await sleep(1500);
      check(`${name}: the beak again is the next track`, await page.eval(`${R}.playing`));
      await press(page, '#btn', 600); await sleep(300);
      check(`${name}: held, the genre is locked, and the sign says so`, (await page.eval(`${R}.state.locks.includes('genre')`)) && (await page.eval("document.getElementById('eye-genre').getAttribute('aria-disabled')")) === 'true' && /staying/.test(await page.eval("document.getElementById('shown').textContent")));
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
      await help(page, name, `${R}.playing`, '/Genres/.test(t)&&/hold to stay/.test(t)&&/^http.*#z/.test(document.getElementById("open").href)');
      await press(page, '#help'); await sleep(300); await shot(page, `radio-${kind}-help`); await page.key('Escape'); await sleep(200);
      await menu(page, name, `${R}.playing`);
      if (kind === 'desk') await hidden(page, name, base, `${R}.playing`);
      await press(page, '#sw'); await sleep(300);
      check(`${name}: the moon turns it off`, !(await page.eval(`${R}.playing`)));
      clean(page, name);
    } finally { await page.close(); }
  }
}

/**
 * The genre, by the picker (a click, a tap, the keyboard) and by the left eye: chosen at once on the sign, in on a bar line, and
 * never silent. The meter is a worklet, which hears every sample however busy the page is; the policy is set aside to load it.
 */
async function genres(base) {
  for (const [kind, size] of KINDS) {
    const name = `genres ${kind}`, touch = kind === 'phone', page = await open('about:blank', size);
    const tap = async (sel) => {
      if (!touch) return press(page, sel);
      const r = await page.rect(sel);
      await page.cdp('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x: r.x + r.w / 2, y: r.y + r.h / 2 }] }); await page.cdp('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
    };
    const shut = () => page.eval("!document.getElementById('genres').open");
    const sign = () => page.eval("document.getElementById('shown').textContent+'|'+document.getElementById('shown2').textContent");
    try {
      if (touch) await page.cdp('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 });
      await page.cdp('Page.setBypassCSP', { enabled: true });
      await page.goto(`${base}/boxes/radio/`); await page.waitFor(READY, 20000); await sleep(400);
      await tap('#sign'); await sleep(250);
      const all = await page.eval(`${R}.genres()`);
      check(`${name}: the sign opens every genre the engine has (${all.length}), the current one lit and in focus`, all.length >= 23 && await page.eval(`(()=>{const b=[...document.querySelectorAll('#genre-list button')],on=b.filter((x)=>x.getAttribute('aria-pressed')==='true');return b.map((x)=>x.value).join()===${R}.genres().join()&&on.length===1&&on[0].value===${R}.sign.genre&&document.activeElement===on[0]})()`));
      check(`${name}: big enough to press, and none cut off`, await page.eval("[...document.querySelectorAll('#genre-list button')].every((b)=>{const r=b.getBoundingClientRect();return r.height>=44&&r.width>=90&&b.scrollWidth<=b.clientWidth+1})"));
      await shot(page, `radio-${kind}-genres`);
      await page.key('Escape'); await sleep(150);
      check(`${name}: Escape closes it`, await shut());
      await tap('#sign'); await sleep(150); await tap('#genres-x'); await sleep(150);
      check(`${name}: × closes it`, await shut());
      await tap('#sign'); await sleep(150);
      const box = await page.rect('#genres');
      for (const type of ['mousePressed', 'mouseReleased']) await page.cdp('Input.dispatchMouseEvent', { type, x: size[0] / 2, y: box.y / 2, button: 'left', clickCount: 1 });
      await sleep(150);
      check(`${name}: a tap outside closes it`, await shut());
      await tap('#btn'); await page.waitFor(`${R}.playing&&${R}.mix&&${R}.handoff.current`, 30000); await sleep(1500);
      await page.eval(`(async()=>{const src="registerProcessor('meter',class extends AudioWorkletProcessor{constructor(){super();this.r=this.w=0;this.port.onmessage=()=>{this.port.postMessage(this.w/sampleRate);this.w=0}}process(i){for(let k=0;k<128;k++){let a=0;for(const c of i[0])a=Math.max(a,Math.abs(c[k]));this.r=a<1e-4?this.r+1:0;if(this.r>this.w)this.w=this.r}return true}})",c=${R}.ctx;await c.audioWorklet.addModule(URL.createObjectURL(new Blob([src],{type:'text/javascript'})));const n=new AudioWorkletNode(c,'meter',{numberOfOutputs:0});${R}.mix.connect(n);window.__hole=()=>new Promise((r)=>{n.port.onmessage=(e)=>r(e.data);n.port.postMessage(0)});
const h=${R}.handoff,p=h.play.bind(h);window.__in=[];h.play=(d,x)=>{const s=${R}.driver&&${R}.driver.last;__in.push([d.genre,s&&s.marks?s.marks.bar%1:null]);return p(d,x)};return true})()`, true);
      await page.waitFor(`${R}.liveWatch===null||${R}.liveWatch.heard`, 30000); await sleep(1500); // (it has begun to sound: before that is no hole)
      await page.eval('__hole()', true);
      const landed = async (g, said, how) => {
        await page.waitFor(`${R}.sign.genre===${JSON.stringify(g)}&&__in.length`, 15000).catch(() => {}); await sleep(1500);
        const [at] = (await page.eval('__in')).slice(-1), hole = await page.eval('__hole()', true);
        check(`${name}: ${g} by ${how}: the sign says so at once, it comes in on a bar line, longest silence ${(hole * 1000).toFixed(1)} ms`, said && !!at && at[0] === g && (at[1] === null || at[1] < 0.05) && hole < 0.005, { said, at, hole });
        await page.eval('__in.length=0');
      };
      const label = (g) => page.eval(`import('/js/station-model.js').then((m)=>m.genreLabel(${JSON.stringify(g)}))`, true);
      for (const g of ['house', 'acid', 'ambient', 'dnb']) {
        await tap('#sign'); await sleep(200); await page.eval(`document.querySelector('#genre-list button[value=${g}]').scrollIntoView({block:'nearest'})`); await sleep(80);
        await tap(`#genre-list button[value=${g}]`); await sleep(80);
        await landed(g, (await shut()) && (await sign()).startsWith(await label(g)), touch ? 'tap' : 'click');
      }
      await page.eval("document.getElementById('sign').focus()"); await page.key('Enter'); await sleep(200); await page.key('Tab'); await page.key('Enter'); await sleep(80);
      const byKey = await page.eval(`(${R}.coming||${R}.sign).genre`);
      await landed(byKey, byKey === all[all.indexOf('dnb') + 1] && await shut(), 'the keyboard');
      for (const key of ['ArrowDown', 'ArrowDown', 'ArrowUp']) {
        const to = all[all.indexOf(await page.eval(`${R}.sign.genre`)) + (key === 'ArrowUp' ? 1 : -1)];
        await page.eval("document.getElementById('eye-genre').focus()"); await arrow(page, key, key === 'ArrowUp' ? 38 : 40); await sleep(60);
        await landed(to, (await sign()) === `${await label(to)}|`, 'the left eye');
      }
      // three in a row: only the last one plays
      for (const g of ['jazz', 'trance', 'funk']) { await tap('#sign'); await sleep(120); await page.eval(`document.querySelector('#genre-list button[value=${g}]').click()`); await sleep(150); }
      await landed('funk', true, 'three quick choices');
      const was = await page.eval(`${R}.handoff.current.desc.key`);
      await tap('#btn'); await page.waitFor(`${R}.handoff.current.desc.key!==${JSON.stringify(was)}&&${R}.handoff.current.desc.kind!=='bridge'`, 30000).catch(() => {}); await sleep(1500);
      const hole = await page.eval('__hole()', true);
      check(`${name}: the beak goes on to what is next, longest silence ${(hole * 1000).toFixed(1)} ms`, hole < 0.005 && (await page.eval(`${R}.handoff.current.desc.key`)) !== was);
      const e = page.errors(); check(`${name}: no console error`, !e.length, e.slice(0, 4));
    } finally { await page.close(); }
  }
}

/** The right wing: the listener's EQ, kept, and seen when it is not flat. */
async function eq(base) {
  for (const [kind, size] of KINDS) {
    const name = `eq ${kind}`, page = await open(`${base}/boxes/radio/`, size);
    const tuned = () => page.eval("document.body.classList.contains('tuned')+'|'+document.getElementById('wing').getAttribute('aria-label')");
    const isOpen = () => page.eval("document.getElementById('eq').open");
    try {
      await page.waitFor(READY, 20000); await sleep(300);
      check(`${name}: flat, the wing is dark`, (await tuned()) === 'false|EQ, flat', await tuned());
      await press(page, '#wing'); await sleep(200);
      check(`${name}: the wing opens it: low, mid, high and Flat, each named`, (await isOpen()) && await page.eval("(()=>{const i=[...document.querySelectorAll('#listener-eq input[type=range]')];return i.length===3&&i.every((x)=>x.labels.length||x.getAttribute('aria-label')||x.getAttribute('aria-labelledby'))&&document.querySelector('.leq-reset').textContent==='Flat'})()"));
      await shot(page, `radio-${kind}-eq`);
      await page.eval("document.querySelector('#listener-eq input').focus()"); for (let i = 0; i < 4; i++) await arrow(page, 'ArrowRight', 39);
      await page.key('Escape'); await sleep(150);
      check(`${name}: turned up and shut by Escape, the wing glows and says so`, !(await isOpen()) && (await tuned()) === 'true|EQ, on', await tuned());
      await shot(page, `radio-${kind}-tuned`);
      await page.goto(`${base}/radio`); await page.waitFor(READY, 20000); await sleep(300);
      check(`${name}: it is kept`, (await tuned()) === 'true|EQ, on');
      await press(page, '#btn'); await page.waitFor(`${R}.isPlaying()&&${R}.eqStage&&${R}.eqStage.connected`, 30000).catch(() => {});
      check(`${name}: the music goes through it`, await page.eval(`!!(${R}.eqStage&&${R}.eqStage.connected&&!${R}.eqStage.failed)`));
      await page.eval("document.getElementById('wing').focus()"); await page.key('Enter'); await sleep(200);
      check(`${name}: Enter opens it too`, await isOpen());
      await press(page, '.leq-reset'); await press(page, '#eq-x'); await sleep(150);
      check(`${name}: Flat makes it dark again`, !(await isOpen()) && (await tuned()) === 'false|EQ, flat', await tuned());
      clean(page, name);
    } finally { await page.close(); }
  }
}

/** Every form of radio link in use: at both addresses it opens the same station at the same position. */
async function links(base) {
  let page = await open(`${base}/radio`);
  try {
    await page.waitFor(READY, 20000);
    const text = '#! name: old link\nstation {\n  from gen@2 techno seed=42\n  next seed=+2\n}\n', s = encodeURIComponent(text);
    const answered = (ms) => page.waitFor(`${R}&&${R}.state.now&&!${R}.waiting`, ms);
    const state = async () => { await answered(20000); await sleep(300); return now(); };
    const now = () => page.eval(`(()=>{const s=${R}.state;return JSON.stringify([s.text,s.n])})()`);
    const plain = await state();
    // a browser of its own for each: the event streams of the pages before can hold all six of its connections to a plain http server
    const go = async (u) => { await page.close(); page = await open(`${base}${u}`); await page.waitFor(READY, 20000); return state(); };
    check('links: /radio opens the default station, on the owl', plain.length > 20 && (await page.eval('location.pathname')) === '/boxes/radio/', await page.eval('location.href'));
    check('links: /boxes/radio/ is the same', (await go('/boxes/radio/')) === plain);
    const want = JSON.stringify([text.slice(text.indexOf('station')), 7]); // the station's answer leaves its header out
    for (const u of [`/radio?s=${s}&n=7`, `/radio/?s=${s}&n=7`, `/boxes/radio?s=${s}&n=7`, `/boxes/radio/?s=${s}&n=7`]) { const got = await go(u); check(`links: ${u.split('?')[0]}?s=…&n=7`, got === want, got); }
    await page.eval(`${R}.goto(8)`); await sleep(400);
    check('links: stepping keeps the box address', /^\/boxes\/radio\/\?s=.*&n=8$/.test(await page.eval('location.pathname+location.search')));
    // behind the site's own worker too, and a fragment stays (this page writes its own address once the station answers: read it before)
    await page.close(); page = await open(`${base}/`); await page.waitFor("navigator.serviceWorker.getRegistration('/').then((r)=>!!(r&&r.active))", 15000).catch(() => {});
    await page.eval(`fetch('/radio?n=7').then((r)=>r.redirected&&new URL(r.url).pathname+new URL(r.url).search)`, true).then((at) => check('links: /radio redirects with its query', at === '/boxes/radio/?n=7', at));
    await page.goto(`${base}/radio?n=7#keep`); await page.waitFor(READY, 20000);
    check('links: /radio keeps the fragment', /#keep$/.test(await page.eval("performance.getEntriesByType('navigation')[0].name")) || (await page.eval('location.hash')) === '#keep', await page.eval('location.href'));
    check('links: n alone', JSON.parse(await go('/radio?n=5'))[1] === 5);
    const cid = await page.eval("fetch('/api/examples').then((r)=>r.json()).then((l)=>((l.examples||l)[0]||{}).cid)", true);
    for (const at of ['/radio', '/boxes/radio/']) {
      await go(`${at}?queue=${cid}`);
      await page.waitFor(`((${R}.queue||{}).up_next||[]).some((x)=>x.cid==='${cid}')`, 8000).catch(() => {});
      check(`links: ${at}?queue=<cid> queues it`, await page.eval(`((${R}.queue||{}).up_next||[]).some((x)=>x.cid==='${cid}')`));
    }
    await page.goto(`${base}/`); await sleep(1000);
    const home = await page.eval("['lnk-boxes','lnk-likstatik'].map((i)=>document.getElementById(i).getAttribute('href')).join()");
    check('links: the home page links the shelf and Likstatik', home === '/boxes/,/boxes/likstatik/', home);
  } finally { await page.close(); }
}

/** The network gone: a box that was opened plays, the shelf stands, the radio says it cannot, and the site's own worker is unharmed. */
async function offline(base, server) {
  const page = await open(`${base}/`);
  try {
    await sleep(1500);
    for (const b of ['', ...MADE.map((x) => `${x}/`), 'radio/']) { await page.goto(`${base}/boxes/${b}`); await page.waitFor(`navigator.serviceWorker.controller&&navigator.serviceWorker.controller.scriptURL.endsWith('/boxes/${b}sw.js')&&navigator.serviceWorker.controller.state==='activated'`, 15000).catch(() => {}); check(`offline: /boxes/${b} is its own worker's`, await page.eval(`!!navigator.serviceWorker.controller&&navigator.serviceWorker.controller.scriptURL.endsWith('/boxes/${b}sw.js')`)); }
    const keys = await page.eval('caches.keys()', true);
    check('offline: one cache each', ['shelf', ...MADE, 'radio'].every((b) => keys.filter((k) => k.startsWith(`box-${b}-`)).length === 1), keys);
    const scopes = await page.eval('navigator.serviceWorker.getRegistrations().then((l)=>l.map((r)=>new URL(r.scope).pathname).sort())', true);
    check('offline: one worker for each scope, and the site’s own', scopes.join() === ['/', '/boxes/', ...['acid', 'bossa', 'deep', 'dnb', 'likstatik', 'radio', 'tropical'].map((b) => `/boxes/${b}/`)].join(), scopes);
    if (!server) return;
    server.kill(); await sleep(300);
    await page.goto(`${base}/boxes/`); await sleep(800);
    check('offline: the shelf stands, with its seven pictures', (await page.eval("document.querySelectorAll('#shelf .has-pic').length")) === 7);
    for (const b of MADE) {
      await page.goto(`${base}/boxes/${b}/`); await sleep(500);
      await press(page, '#btn'); await sleep(200); await page.eval(record('bus', 'ctx')); await sleep(1800);
      const h = await holes(page);
      check(`offline: ${b} plays`, h.peak > 0.01 && (await page.eval('live')), h);
      if (b !== 'acid') continue;
      await page.cdp('Network.emulateNetworkConditions', { offline: true, latency: 0, downloadThroughput: -1, uploadThroughput: -1 });
      await press(page, '#menu'); await sleep(800);
      const m = await page.eval("(()=>{const l=[...document.querySelectorAll('#boxes-list a')];return{all:l.length,need:l.filter((a)=>/Needs the network/.test(a.innerText)&&a.getAttribute('aria-disabled')==='true').map((a)=>new URL(a.href).pathname),faces:l.filter((a)=>{const i=a.querySelector('img');return i&&i.naturalWidth}).length,says:document.getElementById('boxes-msg').textContent}})()");
      check('offline: the menu has every box and its face, and says which one needs the network', m.all === LIST.length && m.need.join() === '/boxes/radio/' && m.faces === LIST.length && /no network/.test(m.says), m);
      await shot(page, 'offline-menu');
      await press(page, '#boxes-list a[aria-disabled]'); await sleep(400);
      check('offline: a press on that one does not leave the music', (await page.eval('location.pathname')) === '/boxes/acid/' && (await page.eval('live')));
    }
    await page.goto(`${base}/boxes/radio/?n=3`); await sleep(500);
    check('offline: the radio says there is no connection', /No connection/.test(await page.eval('document.body.innerText')));
  } finally { await page.close(); }
}

const RUN = { shelf, radio, genres, eq, links, ...Object.fromEntries(MADE.map((b) => [b, (base) => aBox(base, b)])) };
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
