"use strict";
/* Acid forever. ../shell/shell.js is loaded first (Shell). */
const $=i=>document.getElementById(i),NS="http://www.w3.org/2000/svg";
/* ---------- music: a seed decides everything, bar by bar, forever ---------- */
const rng=a=>()=>{a=a+0x6D2B79F5|0;let t=Math.imul(a^a>>>15,1|a);t=t+Math.imul(t^t>>>7,61|t)^t;return((t^t>>>14)>>>0)/4294967296};
const SCALES=[[0,0,0,3,5,7,10],[0,0,0,1,3,7,8,10],[0,0,0,3,6,7,10],[0,0,0,2,3,7,10]];
function Song(seed){
  const r=rng(seed),scale=SCALES[r()*4|0],root=31+(r()*9|0),bpm=126+(r()*15|0),wave=r()<.65?"sawtooth":"square";
  const dens=.62+r()*.25,step=(q)=>({on:q()<dens,n:scale[q()*scale.length|0]+(q()<.2?12:q()<.12?-12:0),ac:q()<.3,sl:q()<.24});
  const riff=q=>{const p=Array.from({length:16},()=>step(q));p[0].on=true;p[0].n=0;return p};
  let pat=riff(r),alt=riff(r),bar=0,last=null;
  return{seed,bpm,wave,root,next(hold){
    if(hold&&last){bar++;return{...last,fill:false}}
    const q=rng(seed^Math.imul(bar+1,0x9E3779B1)),sec=bar>>3,inS=bar&7,e=sec===0?1:[2,3,3,1,3,2,3,0][(sec-1)%8];
    if(bar&&bar%32===0){pat=alt;alt=riff(q)}
    else if(bar&&bar%4===0)for(let i=0,m=1+q()*3|0;i<m;i++){const s=1+(q()*15|0);pat=pat.slice();pat[s]=step(q)}
    const fill=inS===7,drift=Math.sin(bar/16*Math.PI*2+seed%7)*.6+Math.sin(bar/7)*.3;
    bar++;
    return last={pat,e,fill,drift,kick:e>0&&!(fill&&e>1&&q()<.6),hat:e>1,ohat:e>0,clap:e>1,roll:fill&&q()<.55,crash:inS===0&&e===3};
  }}
}
/* ---------- sound ---------- */
function Rig(ctx){
  const G=(v,to)=>{const g=ctx.createGain();g.gain.value=v;if(to)g.connect(to);return g};
  const lim=ctx.createDynamicsCompressor();lim.threshold.value=-9;lim.ratio.value=8;lim.attack.value=.002;lim.release.value=.12;
  const out=G(.62,ctx.destination);lim.connect(out);
  const duck=G(1,lim),drums=G(.95,lim);
  const dl=ctx.createDelay(1),fb=G(.38),wet=G(.2,duck);dl.connect(fb);fb.connect(dl);dl.connect(wet);
  const sh=ctx.createWaveShaper(),c=new Float32Array(1025);for(let i=0;i<1025;i++)c[i]=Math.tanh((i/512-1)*2.6);sh.curve=c;sh.oversample="2x";
  const post=G(.42,duck);sh.connect(post);post.connect(dl);
  const f2=ctx.createBiquadFilter(),f1=ctx.createBiquadFilter();f1.type=f2.type="lowpass";f1.Q.value=0;f1.connect(f2);f2.connect(sh);
  const amp=G(0,f1),osc=ctx.createOscillator();osc.connect(amp);osc.start();
  const nb=ctx.createBuffer(1,ctx.sampleRate,ctx.sampleRate),d=nb.getChannelData(0),nr=rng(7);for(let i=0;i<d.length;i++)d[i]=nr()*2-1;
  const noise=(t,type,hz,q,v,len)=>{const s=ctx.createBufferSource(),f=ctx.createBiquadFilter(),g=G(v,drums);s.buffer=nb;f.type=type;f.frequency.value=hz;f.Q.value=q;
    s.connect(f);f.connect(g);g.gain.setValueAtTime(v,t);g.gain.exponentialRampToValueAtTime(.0008,t+len);s.start(t,(t*7.3)%.5);s.stop(t+len+.02)};
  const kick=t=>{const o=ctx.createOscillator(),g=G(0,drums);o.connect(g);o.frequency.setValueAtTime(190,t);o.frequency.exponentialRampToValueAtTime(48,t+.09);
    g.gain.setValueAtTime(.95,t);g.gain.exponentialRampToValueAtTime(.001,t+.32);o.start(t);o.stop(t+.34);
    duck.gain.setValueAtTime(.45,t);duck.gain.linearRampToValueAtTime(1,t+.16)};
  let cut=.45,res=.65,drift=0,slid=false;
  const tone=(t,tc)=>{const x=Math.min(1,Math.max(0,cut+drift*.13));for(const f of[f1,f2])f.frequency.setTargetAtTime(90*Math.pow(38,x),t,tc);f2.Q.setTargetAtTime(1+res*21,t,tc);sh&&post.gain.setTargetAtTime(.46-res*.12,t,tc)};
  return{set(c,r){cut=c;res=r;tone(ctx.currentTime,.012)},
   song(s){osc.type=s.wave;dl.delayTime.value=60/s.bpm*.75},
   off(t){amp.gain.cancelScheduledValues(t);amp.gain.setTargetAtTime(0,t,.02)},
   step(b,i,t,len,root){
    if(i===0){drift=b.drift;tone(t,.3);if(b.crash)noise(t,"highpass",5200,.4,.22,1.1)}
    const n=b.pat[i],nx=b.pat[(i+1)%16];
    if(n.on){const hz=440*Math.pow(2,(root+n.n-69)/12),v=n.ac?.95:.62,up=n.ac?4100:2500;
      if(slid)osc.frequency.setTargetAtTime(hz,t,.022);else{osc.frequency.setValueAtTime(hz,t);amp.gain.setTargetAtTime(v,t,.0025);
       for(const f of[f1,f2]){f.detune.cancelScheduledValues(t);f.detune.setValueAtTime(up*(.6+res*.4),t);f.detune.setTargetAtTime(0,t+.004,n.ac?.055:.1)}}
      slid=n.sl&&nx.on;if(!slid)amp.gain.setTargetAtTime(0,t+len*.55,.012)}
    if(i%4===0&&b.kick)kick(t);
    if(i%4===2&&b.ohat)noise(t,"highpass",7600,.7,.3,.13);
    if(b.hat)noise(t,"highpass",9200,.7,i%4===0?.05:.11,.035);
    if((i===4||i===12)&&b.clap)for(const o of[0,.011,.023])noise(t+o,"bandpass",1500,1.1,.5,o?.13:.03);
    if(b.roll&&i>7)noise(t,"bandpass",1900,.8,.12+(i-8)*.045,.09);
   }}
}
/* ---------- the box ---------- */
let ctx,bus,rig,song,bar,st=0,nextT=0,timer,live=false,held=false,q=[],bump=0,glow=0,raf=0;
const val={cut:.45,res:.65},cx={cut:142,res:348};
const el=(n,a,p)=>{const e=document.createElementNS(NS,n);for(const k in a)e.setAttribute(k,a[k]);p.append(e);return e};
const leds=[];for(let i=0;i<16;i++){const t=.02+i/15*.96,u=1-t;leds.push(el("circle",{class:"led",r:8.2,cx:u*u*72+2*u*t*245+t*t*418,cy:u*u*318+2*u*t*470+t*t*318},$("leds")))}
const turn={};
for(const id in cx){const g=$(id),x=cx[id];
  el("circle",{cx:x,cy:180,r:88,fill:"transparent"},g);
  for(let i=0;i<=10;i++){const a=(-135+27*i)*Math.PI/180;el("line",{x1:x+Math.sin(a)*78,y1:180-Math.cos(a)*78,x2:x+Math.sin(a)*86,y2:180-Math.cos(a)*86,stroke:"#1b1a17","stroke-width":3.5,"stroke-linecap":"round"},g)}
  el("circle",{class:"f",cx:x,cy:180,r:66,fill:"#1b1a17"},g);
  const p=el("g",{},g);el("circle",{cx:x,cy:180,r:52,fill:"#2e2c27"},p);el("circle",{cx:x,cy:146,r:13,fill:"#fff"},p);
  const set=turn[id]=v=>{val[id]=v=Math.min(1,Math.max(0,v));p.setAttribute("transform",`rotate(${-135+270*v} ${x} 180)`);g.setAttribute("aria-valuenow",Math.round(v*100));rig&&rig.set(val.cut,val.res)};
  let y0,v0,x0,pid=null; /* pid: the one finger that holds this knob; another finger can hold the other knob */
  g.onpointerdown=e=>{if(pid!==null||e.button)return;pid=e.pointerId;try{g.setPointerCapture(pid)}catch(_){}y0=e.clientY;x0=e.clientX;v0=val[id]};
  g.onpointermove=e=>{if(e.pointerId===pid)set(v0+(y0-e.clientY+e.clientX-x0)/220)};
  g.onpointerup=g.onpointercancel=g.onlostpointercapture=e=>{if(e.pointerId===pid)pid=null};
  /* Safari ignores touch-action on SVG shapes, so refuse the scroll, pull-to-refresh and pinch by hand as well. */
  for(const t of["touchstart","touchmove"])g.addEventListener(t,e=>{if(e.cancelable)e.preventDefault()},{passive:false});
  g.addEventListener("wheel",e=>{e.preventDefault();set(val[id]-Math.sign(e.deltaY)*.03)},{passive:false});
  g.onkeydown=e=>{const d={ArrowUp:.03,ArrowRight:.03,ArrowDown:-.03,ArrowLeft:-.03,PageUp:.15,PageDown:-.15}[e.key];
    if(d){e.preventDefault();set(val[id]+d)}else if(e.key==="Home"||e.key==="End"){e.preventDefault();set(e.key==="End"?1:0)}};
  set(val[id]);
}
/* what plays now, for the panel behind the "?" */
function say(){Shell.state({live,held,seed:live?song.seed.toString(36):"",line:live?`${song.bpm} BPM`:"",kept:"Keeping this one. Hold again to let it wander."})}
/* Until the first press, the tongue wiggles now and then. A timer, not an endless animation: the page rests in between. */
const calm=matchMedia("(prefers-reduced-motion:reduce)");let invite=setInterval(()=>{if(!calm.matches&&!document.hidden)$("lick").animate([0,5,-5,3,-2,0].map(d=>({transform:`rotate(${d}deg)`,easing:"ease-in-out"})),1000)},3000);
function flick(){if(!calm.matches)$("lick").animate([{transform:"none"},{transform:"translateY(26px) scaleX(.93)",offset:.35,easing:"ease-in-out"},{transform:"none"}],{duration:380,easing:"ease-out"})}
function load(seed){clearInterval(invite);invite=0;flick();song=Song(seed>>>0);rig.song(song);st=0;bar=null;held=false;document.body.classList.remove("held");try{history.replaceState(null,"","#"+song.seed.toString(36))}catch(e){}say()}
const fresh=()=>crypto.getRandomValues(new Uint32Array(1))[0];
/* Notes are booked on the audio clock, so a late tick never moves one. The ticks come from a worker: a hidden page's own timer
   drops to once a second and, after five minutes, once a minute. Hidden, notes are also booked further ahead. */
function pump(){if(!live||ctx.state!=="running")return;const ahead=document.hidden?1.6:.14;
  if(nextT<ctx.currentTime)nextT=ctx.currentTime+.05;
  while(nextT<ctx.currentTime+ahead){if(st===0)bar=song.next(held);const len=15/song.bpm;rig.step(bar,st,nextT,len,song.root);
    q.push({t:nextT,i:st,pat:bar.pat,k:bar.kick&&st%4===0});if(q.length>64)q.shift();nextT+=len;st=(st+1)%16}}
let clock;try{clock=new Worker("/boxes/acid/clock.js");clock.onmessage=pump}catch(e){}
/* A phone lets a page play on behind the lock screen, with controls, when a media element is playing. Web Audio alone does not
   count, so this one loops ten seconds of silence. The music itself goes straight to the speaker, once. */
const idle=(()=>{const n=80000,b=new DataView(new ArrayBuffer(44+n*2)),w=(o,t)=>{for(let i=0;i<4;i++)b.setUint8(o+i,t.charCodeAt(i))};
  w(0,"RIFF");b.setUint32(4,36+n*2,true);w(8,"WAVE");w(12,"fmt ");b.setUint32(16,16,true);b.setUint16(20,1,true);b.setUint16(22,1,true);
  b.setUint32(24,8000,true);b.setUint32(28,16000,true);b.setUint16(32,2,true);b.setUint16(34,16,true);w(36,"data");b.setUint32(40,n*2,true);
  const a=new Audio();a.loop=true;a.preload="auto";a.src=URL.createObjectURL(new Blob([b],{type:"audio/wav"}));a.ontimeupdate=pump;return a})(); /* its clock ticks too, should the worker fail */
let parked=false,broke=false,off=0; /* parked: the system stopped us (a call, another app), not the switch */
idle.onpause=()=>{if(live&&idle.paused){power(false);parked=true}};
idle.onplay=()=>{if(parked&&!live)power(true)};
function wake(){if(!live)return;if(ctx.state!=="running")ctx.resume().catch(()=>{});if(idle.paused)idle.play().catch(()=>{})}
for(const t of["pointerup","touchend","click","keydown"])addEventListener(t,wake,{capture:true,passive:true});
function back(){if(document.hidden)return;if(parked&&broke&&!live)power(true);if(!live)return;wake();
  const t=ctx.currentTime;setTimeout(()=>{if(live&&ctx.currentTime===t)ctx.suspend().then(()=>live&&ctx.resume()).catch(()=>{})},400)} /* iOS can come back "running" with a stopped clock */
document.addEventListener("visibilitychange",()=>{if(document.hidden)pump();else back()});addEventListener("pageshow",back);
const MS=navigator.mediaSession;
if(MS){try{MS.metadata=new MediaMetadata({title:"Acid forever",artist:"BeatScript",artwork:[192,512].map(n=>({src:`/boxes/acid/icons/icon-${n}.png`,sizes:`${n}x${n}`,type:"image/png"}))})}catch(e){}
  const on=(a,f)=>{try{MS.setActionHandler(a,f)}catch(e){}};
  on("play",()=>power(true));on("pause",()=>power(false));on("stop",()=>power(false));on("nexttrack",()=>{if(live)load(fresh());else{power(true);load(fresh())}})}
function power(on){
  if(on===live)return;live=on;parked=false;document.body.classList.toggle("live",on);$("sw").setAttribute("aria-checked",on);if(MS)MS.playbackState=on?"playing":"paused";
  clearTimeout(off);
  if(on){try{if(navigator.audioSession)navigator.audioSession.type="playback"}catch(e){}
    if(!ctx){ctx=new(window.AudioContext||webkitAudioContext)();
      /* Rig() plays into ctx.destination. Give it a gain in front of the real one, so switching off also silences what is already booked. */
      bus=ctx.createGain();bus.connect(ctx.destination);Object.defineProperty(ctx,"destination",{value:bus});
      ctx.onstatechange=()=>{if(ctx.state==="interrupted")broke=true;else if(ctx.state==="running"){broke=false;pump()}};
      rig=Rig(ctx);rig.set(val.cut,val.res)}
    wake();if(!song){const h=parseInt(location.hash.slice(1),36);load(h>0&&h<=4294967295?h:fresh())}
    /* start after anything booked before the last switch-off, and open the gate there */
    nextT=Math.max(nextT,ctx.currentTime+.06);q=[];bus.gain.cancelScheduledValues(0);bus.gain.setValueAtTime(1,nextT-.005);
    if(clock)clock.postMessage(1);clearInterval(timer);timer=setInterval(pump,30);pump();if(!raf)raf=requestAnimationFrame(draw);Shell.sound(ctx,()=>live)}
  else{if(clock)clock.postMessage(0);clearInterval(timer);const t=ctx.currentTime;rig.off(t);bus.gain.cancelScheduledValues(0);bus.gain.setTargetAtTime(0,t,.02);idle.pause();
    q=[];off=setTimeout(()=>{if(!live)ctx.suspend()},Math.max(0,nextT-t)*1000+1300);leds.forEach(l=>l.setAttribute("class","led"));glow=0;$("glow").style.opacity=""}
  say()}
function draw(){raf=0;if(!live)return;const now=ctx.currentTime-(ctx.outputLatency||0);let c;while(q.length&&q[0].t<=now)c=q.shift();
  if(c){leds.forEach((l,i)=>{const n=c.pat[i];l.setAttribute("class","led"+(i===c.i?(n.on&&n.ac?" ac":" on"):n.on?" n":""))});if(c.k)bump=1}
  bump*=.84;$("box").style.transform=calm.matches?"":`translateY(${(bump*5).toFixed(2)}px)`;
  glow+=(bump-glow)*.3;$("glow").style.opacity=calm.matches?"":(.7+glow*.45).toFixed(3);raf=requestAnimationFrame(draw)}
/* button: tap = new seed, hold = keep */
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
$("sw").onclick=()=>power(!live);$("sw").onkeydown=e=>{if(e.key===" "||e.key==="Enter"){e.preventDefault();power(!live)}};
Embed.ready({knobs:turn,stop:()=>power(false)});
if(!Embed.on&&"serviceWorker"in navigator&&isSecureContext)navigator.serviceWorker.register("/boxes/acid/sw.js",{updateViaCache:"none"}).catch(()=>{});
