#!/usr/bin/env node
// boxes-cards.mjs: draws the pictures of the boxes that come from their own pages. They are committed: run it again when the art changes.
//   - og.png (1200x630) of each box and of the shelf: the page itself, switched on, with its name beside it
//   - the radio's install icons, from boxes/radio/icons/icon.svg and maskable.svg
// The other boxes' install icons are drawings of their own and are not made here.
//
//   node site/scripts/boxes-cards.mjs [name ...]     (CHROME=/path/to/chrome; python3 with Pillow makes the files smaller)
//
// The names are set in the machine's own sans serif: no font file is used or published. Then run boxes-stamp.mjs.
import { execFileSync, spawn } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { launch, sleep } from '../test/cdp.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const boxes = path.join(here, '../web/boxes');
const PORT = Number(process.env.PORT || 18951);
const FONT = 'font-family:"Noto Sans",system-ui,sans-serif';
const BASE = `*{transition:none!important;animation:none!important}#help,#note,#panel,#heard{display:none!important}#say{${FONT};font-weight:800;letter-spacing:-.03em;line-height:.98}#say small{display:block;font-weight:700;line-height:1.3;letter-spacing:0}`;
const say = (html) => `const d=document.createElement('div');d.id='say';d.innerHTML=${JSON.stringify(html)};document.body.append(d);`;
const live = (lit) => `document.body.classList.add('live','started');const lit=${JSON.stringify(lit.split(','))};document.querySelectorAll('#leds .led').forEach((l,i)=>l.setAttribute('class','led '+lit[i%16]));`;

const CARDS = {
  acid: {
    css: 'body{display:block;padding:0;margin:0;overflow:hidden}svg{display:block;width:1200px!important;height:630px;max-width:none!important;min-width:0!important;margin:0}svg text{font-family:"Noto Sans",system-ui,sans-serif;fill:#1b1a17;font-weight:800}.line{font-weight:700}',
    js: `(()=>{const g=(i)=>document.getElementById(i).outerHTML.replace(/ (id|class)="(cut|res|k|b|f|tongue|lick)"/g,'');
      const lit=[2,0,1,1,0,1,2,0,1,0,1,2,0,1,1,0],col=['#4a1510','#ff5a36','#ffe9c9'];
      const leds=lit.map((c,i)=>{const t=.02+i/15*.96,u=1-t;return '<circle cx="'+(u*u*72+2*u*t*245+t*t*418)+'" cy="'+(u*u*318+2*u*t*470+t*t*318)+'" r="9" fill="'+col[c]+'"/>'}).join('');
      document.body.innerHTML='<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="630" viewBox="0 0 1200 630"><defs><linearGradient id="bg" x2="0" y2="1"><stop stop-color="#262118"/><stop offset="1" stop-color="#0e0c09"/></linearGradient><filter id="soft" x="-20%" y="-30%" width="140%" height="160%"><feGaussianBlur stdDeviation="26"/></filter></defs><rect width="1200" height="630" fill="url(#bg)"/>'
      +'<rect x="60" y="58" width="1080" height="530" rx="80" fill="#ffc414" opacity=".5" filter="url(#soft)"/><rect x="52" y="50" width="1096" height="546" rx="62" fill="#d9a900"/><rect x="52" y="36" width="1096" height="546" rx="62" fill="#ffd60a"/>'
      +'<g transform="translate(18 38) scale(1.4)">'+g('sw')+'</g><text x="92" y="288" font-size="132" letter-spacing="-4">acid</text><text x="92" y="410" font-size="132" letter-spacing="-4">forever</text><text class="line" x="98" y="478" font-size="32">endless acid house,</text><text class="line" x="98" y="518" font-size="32">made on your device</text>'
      +'<g transform="translate(562 -38) scale(1.2)">'+g('cut')+g('res')+g('btn')+document.querySelector('#btn + path').outerHTML+leds+'</g></svg>'})()`,
    colours: 256,
  },
  tropical: {
    css: 'body{display:block;padding:0;height:630px;min-height:0;overflow:hidden}#box#box{position:absolute;right:20px;top:14px;width:600px;min-width:0}#scene{--h:372!important;--sx:-76!important;--lx:-668!important;--ly:16!important;--rx:640!important;--ry:-10!important}#wire{stroke-width:5}#say{position:absolute;left:62px;top:158px;color:#fff3dc;font-size:104px;text-shadow:0 3px 0 #3a1540,0 0 24px #3a1540}#say small{font-size:35px;margin-top:30px;text-shadow:0 2px 0 #3a1540,0 0 14px #3a1540}',
    js: `document.getElementById('sw').setAttribute('aria-checked','true');place();${live('on,,n,ac,,n,on,,n,,ac,n,,on,n,')}${say('tropical<br>forever<small>endless tropical house,<br>made on your device</small>')}`,
    colours: 256,
  },
  deep: {
    css: 'body{display:block;padding:0;height:630px;overflow:hidden}.water{display:none!important}#box#box{position:absolute;right:34px;top:26px;width:706px;filter:drop-shadow(0 14px 0 #050b1766)}#say{position:absolute;left:64px;top:158px;color:#f8dc98;font-size:112px}#say small{color:#f3dfb8;font-size:35px;margin-top:30px}',
    js: `document.getElementById('halo').style.opacity=1;${live('n,,n,on,,n,,n,ac,,n,,n,,on,n')}${say('deep<br>forever<small>endless deep house,<br>made on your device</small>')}`,
  },
  dnb: {
    css: 'body{display:block;padding:0;height:630px;overflow:hidden}.beams{display:none!important}#box#box{position:absolute;right:26px;top:30px;width:690px}#say{position:absolute;left:62px;top:138px;color:#fff;font-size:128px}#say b{color:#ff5cab;font-size:80px;letter-spacing:-.01em}#say small{color:#dcecf7;font-size:35px;margin-top:30px}',
    js: `document.getElementById('halo').style.opacity=.8;${live('ac,,,n,,,n,,,,on,,n,,n,')}${say('DNB<br><b>FOREVER</b><small>endless drum and bass,<br>made on your device</small>')}`,
  },
  bossa: {
    css: 'body{display:block;padding:0;height:630px;overflow:hidden}.walk{height:112px}#box#box{position:absolute;right:20px;top:18px;width:676px}#say{position:absolute;left:62px;top:122px;color:#f6ead2;font-size:132px}#say b{color:#f3a06d;font-size:80px;letter-spacing:-.01em}#say small{color:#f6ead2;font-size:35px;margin-top:30px}',
    js: `${live('n,,n,,,n,,n,,,on,,n,,,n')}${say('BOSSA<br><b>FOREVER</b><small>endless bossa nova,<br>made on your device</small>')}`,
  },
  likstatik: {
    css: 'body{display:block;padding:0;height:630px;overflow:hidden}#box#box{position:absolute;right:16px;top:8px;width:604px;max-width:none}#say{position:absolute;left:58px;top:148px;color:#ece7dc;font-size:104px}#say b{color:#ff4b3e}#say small{color:#ece7dc;font-size:35px;margin-top:30px}',
    // the page stops drawing: the picture is one still frame of the bars
    js: `cancelAnimationFrame(raf);draw=()=>{};document.querySelectorAll('.tip').forEach((t)=>t.classList.add('on'));TV.cells.forEach((c,i)=>blocks[i].setAttribute('fill',TV.cell(c,8,'bars',.8)||'none'));document.getElementById('ch').textContent='CH 03';${live('n,,n,n,,,n,n,on,,n,n,n,,n,')}${say('likstatik<br><b>forever</b><small>endless acid television,<br>made on your device</small>')}`,
  },
  radio: {
    css: 'body>*:not(#card){position:fixed!important;left:-9999px!important}#card{position:fixed;inset:0;color:#f6e6cf;background:radial-gradient(circle at 8% 14%,#fff9 0 2px,#0000 3px),radial-gradient(circle at 30% 10%,#fff7 0 1.5px,#0000 2.5px),radial-gradient(circle at 38% 78%,#fff6 0 1.5px,#0000 2.5px),radial-gradient(circle at 5% 84%,#fff7 0 2px,#0000 3px),radial-gradient(circle at 96% 60%,#fff7 0 2px,#0000 3px),radial-gradient(circle at 45% 34%,#fff5 0 1.5px,#0000 2.5px),linear-gradient(#141230,#2c2350 78%,#3b2a52)}#card #box{position:absolute;right:8px;top:62px;width:752px;max-width:none}#say{position:absolute;left:62px;top:156px;color:#ffd58a;font-size:124px}#say small{color:#f6e6cf;font-size:44px;margin-top:30px}',
    // a copy, which the page's own script does not keep up to date
    js: `{const c=document.createElement('div');c.id='card';c.className='live';c.append(document.getElementById('box').cloneNode(true));document.body.append(c);const q=(k)=>c.querySelector(k);
      const lit='on,n,on,,n,on,n,,n,on,,n,on,n,,n'.split(',');c.querySelectorAll('.led').forEach((l,i)=>l.setAttribute('class','led '+lit[i]));
      q('#shown').textContent='Deep house';q('#shown2').textContent='Slow Lantern · 122 bpm · am';${say('radio<small>the wise one:<br>knows every genre</small>')}c.append(d)}`,
  },
};
const SHELF = {
  css: 'body{padding:0;height:630px;overflow:hidden}footer{display:none}header{padding:18px 0 0}h1{font-family:"Noto Sans",system-ui,sans-serif;font-size:70px;font-weight:800;letter-spacing:-.025em;margin:0}header p{font-family:"Noto Sans",system-ui,sans-serif;font-size:26px;font-weight:600}main{position:absolute;left:0;right:0;bottom:0}#shelf#shelf#shelf{--cols:4;--max:262px;--gap:26px;margin:0;padding:0 20px}#shelf li{padding:20px 0 46px}',
  colours: 256,
};

const only = process.argv.slice(2);
const want = (n) => !only.length || only.includes(n);
const smaller = (file, colours) => { try { execFileSync('python3', ['-c', 'import sys;from PIL import Image;f,n=sys.argv[1],int(sys.argv[2]);i=Image.open(f);i=i.convert("RGBA" if i.mode=="RGBA" and i.getextrema()[3][0]<255 else "RGB")\nif n: i=i.quantize(palette=i.quantize(n,kmeans=3),dither=Image.Dither.FLOYDSTEINBERG)\ni.save(f,optimize=True)', file, String(colours || 0)]); } catch { console.log(`  (python3 with Pillow is not here: ${path.basename(file)} stays large)`); } };

const server = spawn('node', [path.join(here, '../test/mock-server.mjs'), '--port', String(PORT), '--csp', 'strict'], { stdio: 'ignore' });
const page = await launch({ width: 1200, height: 630 });
const card = async (at, file, { css, js, colours }) => {
  await page.goto(`http://127.0.0.1:${PORT}${at}`);
  await sleep(700);
  // the site's policy refuses a <style>: a constructed sheet is the CSSOM's, which it allows
  await page.eval(`(()=>{const s=new CSSStyleSheet();s.replaceSync(${JSON.stringify(BASE + css)});document.adoptedStyleSheets=[s];${js || ''}})()`);
  await page.eval('Promise.all([...document.images].map((i)=>i.decode().catch(()=>{})))', true);
  await sleep(500);
  await page.shot(file);
  smaller(file, colours);
  console.log(path.relative(process.cwd(), file), fs.statSync(file).size, 'bytes');
};
let code = 0;
try {
  for (let i = 0; i < 100; i++) { try { await fetch(`http://127.0.0.1:${PORT}/healthz`); break; } catch { await sleep(100); } }
  if (want('radio')) {
    for (const [out, src, n] of [['icons/icon-192.png', 'icon', 192], ['icons/icon-512.png', 'icon', 512], ['icons/maskable-512.png', 'maskable', 512], ['apple-touch-icon.png', 'maskable', 180]]) {
      const svg = Buffer.from(fs.readFileSync(path.join(boxes, `radio/icons/${src}.svg`))).toString('base64');
      await page.cdp('Emulation.setDeviceMetricsOverride', { width: n, height: n, deviceScaleFactor: 1, mobile: false });
      await page.cdp('Emulation.setDefaultBackgroundColorOverride', { color: { r: 0, g: 0, b: 0, a: 0 } });
      await page.goto(`data:text/html;base64,${Buffer.from(`<!doctype html><style>*{margin:0}img{display:block;width:${n}px}</style><img src="data:image/svg+xml;base64,${svg}">`).toString('base64')}`);
      await page.shot(path.join(boxes, 'radio', out));
      smaller(path.join(boxes, 'radio', out), 0);
    }
    await page.cdp('Emulation.setDefaultBackgroundColorOverride', {});
    await page.resize(1200, 630);
  }
  for (const [name, c] of Object.entries(CARDS)) if (want(name)) await card(`/boxes/${name}/`, path.join(boxes, name, 'og.png'), c);
  if (want('shelf')) await card('/boxes/', path.join(boxes, 'og.png'), SHELF);
} catch (e) { console.error(e.message); code = 1; } finally { await page.close(); server.kill(); }
process.exit(code);
