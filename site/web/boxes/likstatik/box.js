"use strict";
/* Likstatik forever. The music is in score.js, the words in lines.txt, the robot in voice.js, the instruments in sound.js, the picture in tv.js.
   Here: the face, the knobs, and the clock. */
const $=i=>document.getElementById(i),NS="http://www.w3.org/2000/svg",BASE=new URL(".",document.currentScript.src).pathname;
let ctx,bus,rig,ep,text,nb=0,st=0,B=null,nextT=0,timer,live=false,q=[],raf=0,shown=null,upNext=null; /* nb, st: the next bar and step to book; B: that bar; shown: the bar being heard */
const val={lick:.5,static:.35};
const el=(n,a,p)=>{const e=document.createElementNS(NS,n);for(const k in a)e.setAttribute(k,a[k]);p.append(e);return e};
const leds=Array.from({length:16},(_,i)=>el("circle",{class:"led",cx:(294.5+i*20.7).toFixed(1),cy:515,r:6},$("leds")));
const blocks=TV.cells.map(c=>el("rect",{x:c.x,y:c.y,width:TV.S+.4,height:TV.S+.4,fill:"none"},$("blocks")));
const feel=()=>{if(rig)rig.set(val.lick,val.static)};
const turn={},KN={lick:[325,362],static:[575,362]};
for(const id in KN){const g=$(id),[x,y]=KN[id],p=g.querySelector(".p");
  const set=turn[id]=v=>{val[id]=v=Math.min(1,Math.max(0,v));p.setAttribute("transform",`rotate(${-135+270*v} ${x} ${y})`);g.setAttribute("aria-valuenow",Math.round(v*100));feel()};
  let y0,v0,x0,pid=null; /* the one finger that holds this knob; another can hold the other */
  g.onpointerdown=e=>{if(pid!==null||e.button)return;pid=e.pointerId;try{g.setPointerCapture(pid)}catch(_){}y0=e.clientY;x0=e.clientX;v0=val[id]};
  g.onpointermove=e=>{if(e.pointerId===pid)set(v0+(y0-e.clientY+e.clientX-x0)/220)};
  g.onpointerup=g.onpointercancel=g.onlostpointercapture=e=>{if(e.pointerId===pid)pid=null};
  /* Safari ignores touch-action on SVG shapes, so refuse the scroll and pull-to-refresh by hand as well. */
  for(const t of["touchstart","touchmove"])g.addEventListener(t,e=>{if(e.cancelable)e.preventDefault()},{passive:false});
  g.addEventListener("wheel",e=>{e.preventDefault();set(val[id]-Math.sign(e.deltaY)*.03)},{passive:false});
  g.onkeydown=e=>{const d={ArrowUp:.03,ArrowRight:.03,ArrowDown:-.03,ArrowLeft:-.03,PageUp:.15,PageDown:-.15}[e.key];
    if(d){e.preventDefault();set(val[id]+d)}else if(e.key==="Home"||e.key==="End"){e.preventDefault();set(e.key==="End"?1:0)}}}
const mm=t=>`${t/60|0}:${String(t%60|0).padStart(2,"0")}`;
let listed=null;
function say(){const e=shown?shown.ep:ep;Shell.state({live,seed:e?e.seed.toString(36):"",line:e?`episode ${e.number}, “${e.title}”${shown?", "+shown.b.seg.name:""}.`:""});
  if(!e)return;if(listed!==e){listed=e;$("ep-t").textContent=`Episode ${e.number}: ${e.title}`;$("parts").replaceChildren(...e.segs.map(s=>{const l=document.createElement("li");l.textContent=`${mm(s.at)} ${s.name}`;return l}))}
  [...$("parts").children].forEach((l,i)=>{if(live&&shown&&i===shown.b.seg.i)l.setAttribute("aria-current","true");else l.removeAttribute("aria-current")})}
/* ---------- playing ---------- */
const fresh=()=>crypto.getRandomValues(new Uint32Array(1))[0]||1;
/* The address holds the episode, to send to somebody. Once it has played, the address is marked as the box's own: a reload then gives a
   new episode. A link, or an address typed by hand, has no mark and opens its episode. */
let wild=false; /* a new episode was asked for before the words were here */
const address=()=>{try{history.replaceState(live?{own:1}:null,"","#"+ep.seed.toString(36))}catch(e){}};
function load(seed){ep=Score.Episode(seed,text);nb=0;st=0;B=ep.bar(0);if(rig)rig.warm(B,true);address();later()}
/* the bar after this one, made ready while there is time */
const after=()=>nb+1<ep.bars.length?{e:ep,n:nb+1}:{e:upNext&&upNext.seed===ep.next?upNext:upNext=Score.Episode(ep.next,text),n:0};
let ahead=null;const later=()=>{const f=ep,n=nb;setTimeout(()=>{if(!rig||ep!==f||nb!==n)return;const a=after();ahead={e:a.e,n:a.n,b:a.e.bar(a.n)};rig.warm(ahead.b);if(a.n+1<a.e.bars.length){const c=a.e.bar(a.n+1);if(c.say)rig.warm(c)}},40)};
/* Notes are booked on the audio clock, so a late tick never moves one. The ticks come from a worker: a hidden page's own timer
   drops to once a second and, after five minutes, once a minute. Hidden, notes are also booked further ahead. */
function pump(){if(!live||!ep||ctx.state!=="running")return;const far=document.hidden?1.6:.18;
  if(nextT<ctx.currentTime)nextT=ctx.currentTime+.05;
  while(nextT<ctx.currentTime+far){if(st===0)rig.bar(B,nextT);rig.step(B,st,nextT);q.push({t:nextT,i:st,b:B,ep});if(q.length>80)q.shift();nextT+=15/B.bpm;
    if(++st===16){st=0;const a=after(),same=ahead&&ahead.e===a.e&&ahead.n===a.n;B=same?ahead.b:a.e.bar(a.n);const over=a.e!==ep;ep=a.e;nb=a.n;if(over)address();later()}}}
/* the tongue: on to the next part, now, through a breath of static */
function skip(){const s=(shown&&shown.ep===ep?shown.b.seg:B.seg).i+1;const to=s<ep.segs.length?ep.segs[s].from:-1,t=ctx.currentTime+.02;q=[];if(to<0){load(ep.next)}else{nb=to;st=0;B=ep.bar(nb);rig.warm(B,true);later()}rig.jump(t);nextT=Math.max(ctx.currentTime,t)+.14;snowy=2;pump()}
function anew(){if(!text){wild=true;power(true);return}q=[];const old=rig;engine();if(old)rig.jump(ctx.currentTime+.02);load(fresh());shown=null;if(live){nextT=ctx.currentTime+.2;snowy=3;pump()}else power(true);say();Shell.say(`Episode ${ep.number}: ${ep.title}`)}
let clock;try{clock=new Worker("/boxes/likstatik/clock.js");clock.onmessage=pump}catch(e){}
/* A phone lets a page play on behind the lock screen, with controls, when a media element is playing. Web Audio alone does not
   count, so this one loops ten seconds of silence. The music itself goes straight to the speaker, once. */
const idle=(()=>{const n=80000,b=new DataView(new ArrayBuffer(44+n*2)),w=(o,t)=>{for(let i=0;i<4;i++)b.setUint8(o+i,t.charCodeAt(i))};
  w(0,"RIFF");b.setUint32(4,36+n*2,true);w(8,"WAVE");w(12,"fmt ");b.setUint32(16,16,true);b.setUint16(20,1,true);b.setUint16(22,1,true);
  b.setUint32(24,8000,true);b.setUint32(28,16000,true);b.setUint16(32,2,true);b.setUint16(34,16,true);w(36,"data");b.setUint32(40,n*2,true);
  const a=new Audio();a.loop=true;a.preload="auto";a.src=URL.createObjectURL(new Blob([b],{type:"audio/wav"}));a.ontimeupdate=pump;return a})();
let parked=false,broke=false,off=0; /* parked: the system stopped us (a call, another app), not the switch */
idle.onpause=()=>{if(live&&idle.paused){power(false);parked=true}};
idle.onplay=()=>{if(parked&&!live)power(true)};
function wake(){if(!live)return;if(ctx.state!=="running")ctx.resume().catch(()=>{});if(idle.paused)idle.play().catch(()=>{})}
for(const t of["pointerup","touchend","click","keydown"])addEventListener(t,wake,{capture:true,passive:true});
function back(){if(document.hidden)return;if(parked&&broke&&!live)power(true);if(!live)return;wake();
  const t=ctx.currentTime;setTimeout(()=>{if(live&&ctx.currentTime===t)ctx.suspend().then(()=>live&&ctx.resume()).catch(()=>{})},400)} /* iOS can come back "running" with a stopped clock */
document.addEventListener("visibilitychange",()=>{if(document.hidden)pump();else back()});addEventListener("pageshow",back);
const MS=navigator.mediaSession;
if(MS){try{MS.metadata=new MediaMetadata({title:"Likstatik forever",artist:"Likstatik",artwork:[192,512].map(n=>({src:`${BASE}icons/icon-${n}.png`,sizes:`${n}x${n}`,type:"image/png"}))})}catch(e){}
  const on=(a,f)=>{try{MS.setActionHandler(a,f)}catch(e){}};
  on("play",()=>power(true));on("pause",()=>power(false));on("stop",()=>power(false));on("nexttrack",()=>{if(live)skip();else power(true)})}
function engine(){if(ctx)return;ctx=new(window.AudioContext||webkitAudioContext)();
  /* Rig() plays into ctx.destination. Give it a gain in front of the real one, so switching off also silences what is already booked. */
  bus=ctx.createGain();bus.connect(ctx.destination);Object.defineProperty(ctx,"destination",{value:bus});
  ctx.onstatechange=()=>{if(ctx.state==="interrupted")broke=true;else if(ctx.state==="running"){broke=false;pump()}};rig=Sound.Rig(ctx,Voice);feel()}
function start(){if(!live||!text)return;if(ep)address();else{const s=history.state,h=wild||s&&s.own?0:parseInt(location.hash.slice(1),36);load(h>0&&h<=4294967295?h:fresh())}
  /* start after anything booked before the last switch-off, and open the gate there */
  nextT=Math.max(nextT,ctx.currentTime+.06);q=[];bus.gain.cancelScheduledValues(0);bus.gain.setValueAtTime(1,nextT-.005);
  if(clock)clock.postMessage(1);clearInterval(timer);timer=setInterval(pump,30);pump();say()}
function power(on){
  if(on===live)return;live=on;parked=false;document.body.classList.toggle("live",on);$("sw").setAttribute("aria-checked",on);if(MS)MS.playbackState=on?"playing":"paused";
  clearTimeout(off);
  if(on){try{if(navigator.audioSession)navigator.audioSession.type="playback"}catch(e){}
    engine();wake();start();Shell.sound(ctx,()=>live)}
  else{if(clock)clock.postMessage(0);clearInterval(timer);const t=ctx.currentTime;bus.gain.cancelScheduledValues(0);bus.gain.setTargetAtTime(0,t,.05);idle.pause();
    q=[];off=setTimeout(()=>{if(!live)ctx.suspend()},Math.max(0,nextT-t)*1000+1300);leds.forEach(l=>l.setAttribute("class","led"));$("ch").textContent="";rest()}
  if(!raf)raf=requestAnimationFrame(draw);say()}
/* ---------- the picture ---------- */
const calm=matchMedia("(prefers-reduced-motion:reduce)"),sway=(i,v)=>{const e=$(i);if(v)e.setAttribute("transform",v);else e.removeAttribute("transform")};
function rest(){for(const i of["antL","antR"])sway(i);for(const t of document.querySelectorAll(".tip"))t.classList.remove("on")}
let frame=0,frameT=-9,snowy=0,beat=-9,lick=-9,lively=.5,blink=3,mode="";
/* one new picture, and never sooner than TV.GAP after the last one. With reduced motion there is one picture for on and one for off. */
function paint(now,force){const m=live&&!snowy?"bars":"snow";if(calm.matches){if(m===mode&&!force)return}else if(now-frameT<TV.GAP)return;frameT=now;mode=m;if(snowy)snowy--;frame++;TV.cells.forEach((c,i)=>{const f=TV.cell(c,calm.matches?8:frame,m,lively)||"none";if(blocks[i].f!==f){blocks[i].f=f;blocks[i].setAttribute("fill",f)}})}
function draw(ms){raf=0;const now=ms/1000;if(document.hidden)return;let c;
  if(live&&ctx){const at=ctx.currentTime-(ctx.outputLatency||0);while(q.length&&q[0].t<=at){c=q.shift();if(c.i%4===0){beat=now;c.beat=1}if(c.b.decks[c.b.decks.length-1].ev[c.i].some(e=>e[0]==="acid"&&e[5]&&e[5].ac))lick=now}
    if(c){const was=shown;shown=c;const d=c.b.decks[c.b.decks.length-1];if(!was||was.b.seg!==c.b.seg||was.ep!==c.ep)say();const t="CH "+String(c.b.ch).padStart(2,"0");if($("ch").textContent!==t){$("ch").textContent=t;if(was)snowy=Math.max(snowy,1)}
      lively=Math.min(1,d.has.length/8+.1);const on=i=>d.ev[i].some(e=>(e[0]==="acid"||e[0]==="wob")&&!(e[4]>val.lick));leds.forEach((l,i)=>l.setAttribute("class","led"+(i===c.i&&!calm.matches?" on":on(i)?" n":"")))}
    /* a new picture on the beat, or when the wait is over and there is no beat */
    if(c&&c.beat||now-frameT>.8)paint(now);
    if(!calm.matches){const b=Math.exp(-(now-beat)*5),a=Math.exp(-(now-lick)*6),s=Math.sin(now*.8)*1.5;sway("antL",`rotate(${(s-3*b).toFixed(2)} 440 200)`);sway("antR",`rotate(${(s*.8+3*b).toFixed(2)} 460 200)`);$("btn").style.translate=`0 ${(a*4).toFixed(1)}px`;const lit=now-beat<.2;for(const t of document.querySelectorAll(".tip"))t.classList.toggle("on",lit)}}
  else if(now-frameT>.5)paint(now);
  if(!calm.matches){if(now>blink){$("box").classList.add("shut");if(now>blink+.15){$("box").classList.remove("shut");blink=now+3+Math.random()*6}}}
  /* off, the snow needs two pictures a second and no more: let the phone sleep in between */
  if(live)raf=requestAnimationFrame(draw);else if(!calm.matches)setTimeout(()=>{if(!raf)raf=requestAnimationFrame(draw)},120)}
document.addEventListener("visibilitychange",()=>{if(!document.hidden&&!raf)raf=requestAnimationFrame(draw)});
/* the tongue: tap = start, then skip; hold = a new episode, on or off. Off, it starts when the finger lifts: a browser lets sound start
   from a press or a release, not from a timer. The events' own times say which it was, so a slow phone does not take a tap for a hold. */
const K=$("btn"),HOLD=600;let hT,did,t0=0,bp=null;
const down=e=>{K.classList.add("down");did=false;t0=e.timeStamp;clearTimeout(hT);hT=setTimeout(()=>hT=setTimeout(held,80),HOLD-80)}; /* in two steps: a release that is waiting to be heard goes first */
const held=()=>{K.classList.add("hold");if(live){did=true;anew();setTimeout(()=>K.classList.remove("hold"),400)}};
const up=e=>{if(!K.classList.contains("down"))return;cancel();if(did)return;if(e.timeStamp-t0>=HOLD)anew();else if(!live)power(true);else if(ep)skip()};
const cancel=()=>{K.classList.remove("down");clearTimeout(hT);if(!did)K.classList.remove("hold")};
K.onpointerdown=e=>{if(bp!==null||e.button)return;bp=e.pointerId;try{K.setPointerCapture(bp)}catch(_){}down(e)};
K.onpointerup=e=>{if(e.pointerId===bp){bp=null;up(e)}};K.onpointercancel=K.onlostpointercapture=e=>{if(e.pointerId===bp){bp=null;cancel()}};
/* no scroll while pressing, no double-tap zoom on quick taps */
for(const t of["touchmove","touchend"])K.addEventListener(t,e=>{if(e.cancelable)e.preventDefault()},{passive:false});
$("box").oncontextmenu=e=>e.preventDefault();
K.onkeydown=e=>{if((e.key===" "||e.key==="Enter")){e.preventDefault();if(!e.repeat)down(e)}};K.onkeyup=e=>{if(e.key===" "||e.key==="Enter")up(e)};K.onblur=cancel;
$("sw").onclick=()=>power(!live);$("sw").onkeydown=e=>{if(e.key===" "||e.key==="Enter"){e.preventDefault();if(!e.repeat)power(!live)}};
/* somebody opened another episode's address in this tab */
addEventListener("hashchange",()=>{const h=parseInt(location.hash.slice(1),36);if(text&&h>0&&h<=4294967295&&(!ep||h!==ep.seed)){q=[];if(live)rig.jump(ctx.currentTime+.02);load(h);shown=null;if(live){nextT=ctx.currentTime+.2;pump()}say()}});
for(const id in KN)turn[id](val[id]);
const get=f=>fetch(BASE+f).then(r=>{if(!r.ok)throw Error(f);return r.text()});
Promise.all([get("lines.txt"),get("lexicon.txt")]).then(([a,b])=>{text={lines:Words.parseLines(a),lexicon:Words.parseLexicon(b)};start()}).catch(()=>Shell.say("The words did not load. Reload the page to try again.",true));
raf=requestAnimationFrame(draw);say();
Embed.ready({knobs:turn,stop:()=>power(false)});
if(!Embed.on&&"serviceWorker"in navigator&&isSecureContext)navigator.serviceWorker.register(BASE+"sw.js",{updateViaCache:"none"}).catch(()=>{});
