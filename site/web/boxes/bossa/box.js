"use strict";
/* Bossa forever. ../shell/shell.js (Shell), score.js (Score) and sound.js (Sound) are loaded first. */
const $=i=>document.getElementById(i),NS="http://www.w3.org/2000/svg",{NAMES,PACE}=Score;
/* The music is in score.js, the instruments in sound.js. Here: the face, the knobs, and the clock. */
let ctx,bus,rig,song,st=0,nb=0,nextT=0,timer,live=false,held=false,q=[],raf=0,beat=-9,tick=-9,heard=0; /* nb, st: the next cell and step to book; heard: which song of the seed is playing now */
const val={breeze:.5,warmth:.5,pace:.5,spice:.5};
const el=(n,a,p)=>{const e=document.createElementNS(NS,n);for(const k in a)e.setAttribute(k,a[k]);p.append(e);return e};
/* sixteen stones along the wave */
const leds=Array.from({length:16},(_,i)=>{const w=76.5,x=60+i*37.33,u=(x-34)/w,k=u|0,f=u-k,y=538+(k&1?1:-1)*52*f*(1-f);return el("circle",{class:"led",cx:x.toFixed(1),cy:y.toFixed(1),r:i%4?10.5:13},$("leds"))});
const bpm=()=>PACE.lo+Math.round(val.pace*(PACE.hi-PACE.lo));
const KN={breeze:[212,214,1],warmth:[468,214,1],pace:[212,392,0],spice:[468,392,0]};
const feel=()=>{if(rig){rig.set(val.breeze,val.warmth);rig.pace(bpm())}};
const turn={};
for(const id in KN){const g=$(id),[x,y,big]=KN[id],R=big?70:34;
  el("circle",{cx:x,cy:y,r:big?86:52,fill:"transparent"},g);el("circle",{cx:x,cy:y+(big?6:4),r:R+1,fill:"#5e2716"},g);
  el("circle",{class:"f",cx:x,cy:y,r:R,fill:"#f6ead2"},g);
  for(let i=0;i<=10;i++){const a=(-135+27*i)*Math.PI/180,r=big?58:27;el("circle",{cx:(x+Math.sin(a)*r).toFixed(1),cy:(y-Math.cos(a)*r).toFixed(1),r:big?(i%5?3:5):(i%5?1.800:3),fill:i%5?"#8a7a62":"#a03f22"},g)}
  if(big)el("circle",{cx:x,cy:y,r:47,fill:"#174a3b"},g);
  const p=el("g",{},g);
  if(big){el("circle",{cx:x,cy:y,r:23,fill:"#1b1714"},p);el("rect",{x:x-7,y:y-40,width:14,height:46,rx:7,fill:"#f6ead2"},p)}
  else{el("path",{d:`M${x-5} ${y+4}L${x} ${y-22}L${x+5} ${y+4}Z`,fill:"#1b1714",stroke:"#1b1714","stroke-width":3,"stroke-linejoin":"round"},p);el("circle",{cx:x,cy:y,r:8,fill:"#1b1714"},p)}
  const set=turn[id]=v=>{val[id]=v=Math.min(1,Math.max(0,v));p.setAttribute("transform",`rotate(${-135+270*v} ${x} ${y})`);const b=bpm();g.setAttribute("aria-valuenow",id==="pace"?b:Math.round(v*100));if(id==="pace"){g.setAttribute("aria-valuetext",b+" beats a minute");if(live)say()}feel()};
  let y0,v0,x0,pid=null; /* the one finger that holds this knob; other fingers can hold the others */
  g.onpointerdown=e=>{if(pid!==null||e.button)return;pid=e.pointerId;try{g.setPointerCapture(pid)}catch(_){}y0=e.clientY;x0=e.clientX;v0=val[id]};
  g.onpointermove=e=>{if(e.pointerId===pid)set(v0+(y0-e.clientY+e.clientX-x0)/220)};
  g.onpointerup=g.onpointercancel=g.onlostpointercapture=e=>{if(e.pointerId===pid)pid=null};
  /* Safari ignores touch-action on SVG shapes, so refuse the scroll and pull-to-refresh by hand as well. */
  for(const t of["touchstart","touchmove"])g.addEventListener(t,e=>{if(e.cancelable)e.preventDefault()},{passive:false});
  const s=id==="pace"?1/25:.03;g.addEventListener("wheel",e=>{e.preventDefault();set(val[id]-Math.sign(e.deltaY)*s)},{passive:false});
  g.onkeydown=e=>{const d={ArrowUp:s,ArrowRight:s,ArrowDown:-s,ArrowLeft:-s,PageUp:5*s,PageDown:-5*s}[e.key];
    if(d){e.preventDefault();set(val[id]+d)}else if(e.key==="Home"||e.key==="End"){e.preventDefault();set(e.key==="End"?1:0)}}}
/* what plays, for the help panel and for those who listen to the page */
function say(){const t=live&&song.trip(heard);Shell.state({live,held,seed:live?song.seed.toString(36):"",line:live?`${bpm()} BPM, ${NAMES[t.key]} ${t.mode}`:"",kept:"Staying on this part. Hold again to go on."})}
/* ---------- playing ---------- */
function load(seed){song=Score.Song(seed>>>0);nb=0;st=0;held=false;heard=0;document.body.classList.remove("held");turn.pace((song.bpm-PACE.lo)/(PACE.hi-PACE.lo));if(rig)rig.warm(song.cell(0,val.spice),true);try{history.replaceState(null,"","#"+song.seed.toString(36))}catch(e){}say()}
const fresh=()=>crypto.getRandomValues(new Uint32Array(1))[0];
/* held: go round the part of the song we are in */
const after=n=>{const w=Score.where(n);return held&&w.pos===w.cells-1?w.from:n+1};
/* the spice knob picks the chords, so a cell is written again when it moves; the next note already has the new ones */
let had={};const cellNow=()=>{const sp=Math.round(val.spice*10)/10;if(had.s!==song||had.n!==nb||had.sp!==sp)had={s:song,n:nb,sp,c:song.cell(nb,sp)};return had.c};
/* Notes are booked on the audio clock, so a late tick never moves one. The ticks come from a worker: a hidden page's own timer
   drops to once a second and, after five minutes, once a minute. Hidden, notes are also booked further ahead. */
function pump(){if(!live||ctx.state!=="running")return;const ahead=document.hidden?1.6:.16;
  if(nextT<ctx.currentTime)nextT=ctx.currentTime+.05;
  while(nextT<ctx.currentTime+ahead){const c=cellNow();if(st===2){const s=song,n=after(nb);setTimeout(()=>{if(s===song)rig.warm(s.cell(n,val.spice))},60)}rig.step(c,st,nextT);
    q.push({t:nextT,i:st,c});if(q.length>64)q.shift();nextT+=30/bpm();if(++st===16){st=0;nb=after(nb)}}}
let clock;try{clock=new Worker("/boxes/bossa/clock.js");clock.onmessage=pump}catch(e){}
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
if(MS){try{MS.metadata=new MediaMetadata({title:"Bossa forever",artist:"BeatScript",artwork:[192,512].map(n=>({src:`/boxes/bossa/icons/icon-${n}.png`,sizes:`${n}x${n}`,type:"image/png"}))})}catch(e){}
  const on=(a,f)=>{try{MS.setActionHandler(a,f)}catch(e){}};
  on("play",()=>power(true));on("pause",()=>power(false));on("stop",()=>power(false));on("nexttrack",()=>{if(!live)power(true);load(fresh())})}
function engine(){if(ctx)return;ctx=new(window.AudioContext||webkitAudioContext)();
  /* Rig() plays into ctx.destination. Give it a gain in front of the real one, so switching off also silences what is already booked. */
  bus=ctx.createGain();bus.connect(ctx.destination);Object.defineProperty(ctx,"destination",{value:bus});
  ctx.onstatechange=()=>{if(ctx.state==="interrupted")broke=true;else if(ctx.state==="running"){broke=false;pump()}};rig=Sound.Rig(ctx);feel()}
function power(on){
  if(on===live)return;live=on;parked=false;document.body.classList.toggle("live",on);$("sw").setAttribute("aria-checked",on);if(MS)MS.playbackState=on?"playing":"paused";
  clearTimeout(off);
  if(on){try{if(navigator.audioSession)navigator.audioSession.type="playback"}catch(e){}
    engine();wake();if(!song){const h=parseInt(location.hash.slice(1),36);load(h>0&&h<=4294967295?h:fresh())}
    /* start after anything booked before the last switch-off, and open the gate there */
    nextT=Math.max(nextT,ctx.currentTime+.06);q=[];bus.gain.cancelScheduledValues(0);bus.gain.setValueAtTime(1,nextT-.005);
    if(clock)clock.postMessage(1);clearInterval(timer);timer=setInterval(pump,30);pump();if(!raf)raf=requestAnimationFrame(draw);Shell.sound(ctx,()=>live)}
  else{if(clock)clock.postMessage(0);clearInterval(timer);const t=ctx.currentTime;bus.gain.cancelScheduledValues(0);bus.gain.setTargetAtTime(0,t,.05);idle.pause();
    q=[];off=setTimeout(()=>{if(!live)ctx.suspend()},Math.max(0,nextT-t)*1000+1300);leds.forEach(l=>l.setAttribute("class","led"));rest()}
  say()}
const calm=matchMedia("(prefers-reduced-motion:reduce)"),hit=(c,n)=>c.c.ev[c.i].some(e=>e[0]===n&&!(e[5]>val.breeze)),sway=(i,v)=>$(i).setAttribute("transform",v);
function rest(){for(const i of["bird","earL","earR","leaves"])$(i).removeAttribute("transform")}
function draw(){raf=0;if(!live)return;const at=ctx.currentTime-(ctx.outputLatency||0);let c;while(q.length&&q[0].t<=at){c=q.shift();if(c.i%4===0)beat=c.t;if(hit(c,"stick")||c.c.sec==="B"&&hit(c,"gtr"))tick=c.t}
  if(c&&c.c.trip!==heard){heard=c.c.trip;say()}
  if(c)leds.forEach((l,i)=>l.setAttribute("class","led"+(i===c.i?" on":c.c.ev[i].some(e=>e[0]==="gtr"&&!(e[5]>val.breeze))?" n":"")));
  /* the bird bobs with the stick, the ears flick on the beat, the leaves move with the breeze: all of it small and slow */
  if(!calm.matches){const s=Math.exp(-(at-tick)*7),b=Math.exp(-(at-beat)*6);sway("bird",`rotate(${(-5*s).toFixed(2)} 340 104)`);sway("earL",`rotate(${(-6*b).toFixed(2)} 184 130)`);sway("earR",`rotate(${(6*b).toFixed(2)} 496 130)`);sway("leaves",`translate(0 ${(Math.sin(at*.9)*3*val.breeze).toFixed(2)})`)}
  raf=requestAnimationFrame(draw)}
/* the nose: tap = new song, hold = stay */
const B=$("btn");let hT,did,bp=null;
const down=()=>{B.classList.add("down");did=false;clearTimeout(hT);if(live)hT=setTimeout(()=>{did=true;held=!held;document.body.classList.toggle("held",held);say()},450)};
const up=()=>{if(!B.classList.contains("down"))return;B.classList.remove("down");clearTimeout(hT);if(did)return;if(!live)power(true);else load(fresh())};
const cancel=()=>{B.classList.remove("down");clearTimeout(hT)};
B.onpointerdown=e=>{if(bp!==null||e.button)return;bp=e.pointerId;try{B.setPointerCapture(bp)}catch(_){}down()};
B.onpointerup=e=>{if(e.pointerId===bp){bp=null;up()}};B.onpointercancel=B.onlostpointercapture=e=>{if(e.pointerId===bp){bp=null;cancel()}};
/* no scroll while pressing, no double-tap zoom on quick taps */
for(const t of["touchmove","touchend"])B.addEventListener(t,e=>{if(e.cancelable)e.preventDefault()},{passive:false});
$("box").oncontextmenu=e=>e.preventDefault();
B.onkeydown=e=>{if((e.key===" "||e.key==="Enter")){e.preventDefault();if(!e.repeat)down()}};B.onkeyup=e=>{if(e.key===" "||e.key==="Enter")up()};B.onblur=cancel;
$("sw").onclick=()=>power(!live);$("sw").onkeydown=e=>{if(e.key===" "||e.key==="Enter"){e.preventDefault();if(!e.repeat)power(!live)}};
for(const id in KN)turn[id](val[id]);
/* finding every shape a hand can make takes a moment, so it is done in small slices while nobody waits for it */
{const todo=Object.keys(Score.CHORDS).flatMap(n=>Array.from({length:12},(_,r)=>[r,n]));(function some(){const t=performance.now();while(todo.length&&performance.now()-t<5)Score.gripsFor(...todo.pop());if(todo.length)setTimeout(some,15)})()}
Embed.ready({knobs:turn,stop:()=>power(false)});
if(!Embed.on&&"serviceWorker"in navigator&&isSecureContext)navigator.serviceWorker.register("/boxes/bossa/sw.js",{updateViaCache:"none"}).catch(()=>{});
