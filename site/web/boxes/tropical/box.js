"use strict";
/* Tropical forever. ../shell/shell.js is loaded first (Shell). */
const $=i=>document.getElementById(i),NS="http://www.w3.org/2000/svg";
/* ---------- music: a seed decides everything. bar(n) is a pure function of the seed and n, forever ---------- */
const rng=a=>()=>{a=a+0x6D2B79F5|0;let t=Math.imul(a^a>>>15,1|a);t=t+Math.imul(t^t>>>7,61|t)^t;return((t^t>>>14)>>>0)/4294967296};
const MAJOR=[0,2,4,5,7,9,11],PENTA=[0,2,4,7,9];
/* four chords, one a bar, as degrees of the major scale; and the colour each degree gets: add9, 7th or maj9 */
const PROGS=[[5,3,0,4],[0,4,5,3],[3,0,4,5],[3,5,0,4],[3,4,5,0],[0,5,3,4],[3,4,2,5],[5,3,4,0]];
const COLOUR=[[0,2,4,1],[0,2,4,6],[0,2,4,6],[0,2,4,6],[0,2,4,1],[0,2,4,6],[0,2,4,6]];
/* the chords and the bass share a rhythm that leans on 3+3+2; the last hit already belongs to the next chord */
const STABS=[[0,3,6,8,11,14],[0,3,6,10,14],[0,3,6,8,10,14],[0,3,6,11,14],[0,3,6,8,11,14]];
const BASSES=[[[0,2],[3,2],[6,2],[11,2],[14,2]],[[0,2],[3,2],[6,3],[10,2],[14,2]],[[0,2],[3,2],[6,2],[8,2],[11,2],[14,2]],[[0,3],[3,3],[6,2],[11,2],[14,2]]];
/* the hook. CALLS: the rhythm of its first bar, [step,length]. TAILS: how the second bar comes to rest. SHAPES: its line, in steps
   of the five-note scale. All written by hand to be hummed; the seed chooses and joins them. */
const CALLS=[[[0,3],[3,3],[6,2],[8,3],[11,4]],[[0,2],[3,2],[6,4],[10,2],[12,4]],[[0,3],[3,3],[6,4],[11,2],[14,2]],[[2,2],[4,3],[7,3],[10,2],[12,4]],[[0,2],[3,2],[6,2],[8,2],[11,2],[14,2]],[[0,2],[2,1],[3,3],[6,2],[8,3],[11,4]],[[0,3],[3,3],[6,2],[10,2],[12,2],[14,2]]];
const TAILS=[[[6,9]],[[6,2],[8,7]],[[6,3],[10,5]],[[6,2],[8,3],[11,4]]];
const SHAPES=[[0,0,1,2,1,0],[2,1,0,1,2,2],[0,2,1,0,1,-1],[0,1,2,4,2,1],[3,2,3,1,0,1],[0,0,0,2,1,0],[2,2,1,2,0,-1],[0,3,2,1,2,0],[1,0,1,3,2,1],[2,3,2,0,1,0]];
const OSTS=[[0,2,3,5,6,8,10,11,13,14],[0,1,3,4,6,8,9,11,12,14],[0,2,3,6,7,8,10,11,14,15],[0,3,4,6,7,10,11,12,14,15]],RUNS=[[0,2,1,3],[3,1,2,0],[0,1,2,3,2,1],[0,2,3,2]];
const CONGAS=[[[3,0],[6,1],[7,1],[10,0],[11,2],[14,1],[15,1]],[[2,1],[3,1],[6,0],[8,2],[10,1],[11,1],[14,0]],[[0,2],[3,1],[6,1],[7,0],[11,1],[12,2],[14,1],[15,0]]];
const FIRST=[["verse",8],["build",8],["drop",16],["break",8],["drop",16]],FORM=[["verse",16],["build",8],["drop",16],["break",8],["drop",16]];
function where(n){ /* section, bar in it, its length, trip round the form; the first trip has a short verse */
  if(n<8)return{sec:"intro",pos:n,len:8,trip:0,part:0};
  n-=8;const one=n<56,trip=one?0:1+(n-56>>6),form=one?FIRST:FORM;let p=one?n:(n-56)%64,part=1;for(const[sec,len]of form){if(p<len)return{sec,pos:p,len,trip,part};p-=len;part++}}
function Song(seed){
  const R=rng(seed),key=[10,11,0,1,2,3,4,5,6,7][R()*10|0],bpm=102+(R()*9|0),swing=.1+R()*.1,kit=R()*CONGAS.length|0;
  const sub=(...k)=>{let h=seed|0;for(const x of k)h=Math.imul(h^x+0x51ED,0x9E3779B1)^h>>>13;return rng(h)};
  const scale=MAJOR.map(x=>(x+key)%12),of=(q,l)=>l[q()*l.length|0];
  /* chords near the middle of the piano, each as close as it gets to the one before */
  const voicings=pr=>{let was=[62,65,69,74];const one=d=>{const pcs=COLOUR[d].map(k=>scale[(d+k)%7]);let best=null;
      for(let lo=57;lo<67;lo++){const v=pcs.map(p=>lo+(p-lo%12+12)%12).sort((a,b)=>a-b),c=v.reduce((a,m,i)=>a+Math.abs(m-was[i]),0)+(v.some((m,i)=>i&&m-v[i-1]<2)?14:0);if(!best||c<best.c)best={c,v}}
      return was=best.v};pr.forEach(one);return pr.map(one)};
  /* eight bars: call, answer / call, second answer / call, answer / call a step up, home */
  const tune=(q,pr)=>{
    const call=of(q,CALLS),shape=of(q,SHAPES),t=[of(q,TAILS),of(q,TAILS)],base=q()*4|0,fall=q()<.5?0:-1,up=q()<.6?1:2,pc=j=>(PENTA[(j%5+5)%5]+key)%12;
    const tri=b=>[0,2,4].map(k=>scale[(pr[b%4]+k)%7]);
    const fit=(j,b,d)=>d>2&&(j%5+5)%5===0&&[2,4,6].includes(pr[b%4])?j+1:j; /* a held home note rubs against V and iii */
    const A=(b,k)=>call.map(([s,d],i)=>[s,d,fit(base+shape[i]+k,b,d)]);
    const Z=(b,tail,k,aim)=>{const o=call.filter(c=>c[0]<6).map(([s,d],i)=>[s,Math.min(d,6-s),fit(base+shape[i]+k,b,d)]),from=o[o.length-1][2];let to=null;for(let j=from-3;j<=from+3;j++)if(tri(b).includes(pc(j))&&(to===null||Math.abs(j-base-aim)<Math.abs(to-base-aim)))to=j;
      tail.forEach(([s,d],i)=>o.push([s,d,i===tail.length-1?to:to+(tail.length-1-i)*(from>=to?1:-1)]));return o};
    const eight=[A(0,0),Z(1,t[0],fall,1),A(2,0),Z(3,t[1],fall,-1),A(4,0),Z(5,t[0],fall,1),A(6,up),Z(7,t[1],0,0)],all=eight.flat().map(x=>x[2]),mid=all.reduce((a,b)=>a+b)/all.length;
    const at=(j,o)=>key+12*o+12*Math.floor(j/5)+PENTA[(j%5+5)%5];let o=5;while(at(Math.round(mid),o)<73)o++;while(at(Math.max(...all),o)>90)o--;
    return eight.map(b=>b.map(([s,d,j],i)=>[s,d,at(j,o),i]))};
  const memo={};
  const trip=c=>memo[c]||(memo[c]=(()=>{ /* what one trip round the form is made of */
    const q=sub(1,c),pr=of(q,PROGS),osts=of(q,OSTS);
    return{pr,voi:voicings(pr),hook:tune(q,pr),stab:of(q,STABS),bas:of(q,BASSES),run:of(q,RUNS),ost:osts.map(s=>[s,.32+.6*q()]),wood:q()<.6?"mar":"kal",steel:q()<.5,gtr:q()<.6}})());
  function bar(n){
    const w=where(n),T=trip(w.trip),q=sub(2,n),b4=w.pos%4,b8=w.pos%8,deg=T.pr[b4],voi=T.voi[b4],next=T.voi[(b4+1)%4],ev=Array.from({length:16},()=>[]);
    /* a note: step, instrument, pitch, length, level, the pluck setting it needs, and how many ms late it is played */
    const add=(s,i,m,d,v,k,late)=>{if(s>=0&&s<16)ev[s].push([i,m,d,+Math.min(1,v).toFixed(3),k===undefined?0:+k.toFixed(3),+(late||0).toFixed(1)])},feel=(a,b)=>a+q()*(b-a);
    const{sec,pos,len}=w,last=pos===len-1,half=pos>=len/2,drop=sec==="drop",intro=sec==="intro",brk=sec==="break",build=sec==="build",verse=sec==="verse",end=s=>build&&last&&s>=12; /* the held breath before a drop */
    /* drums */
    const kick=drop||verse||intro&&pos>=2||build&&pos<6;
    if(kick)for(let s=0;s<16;s+=4)if(!(b8===7&&s===12&&(drop||intro)))add(s,"kick",0,1,drop?1:intro?.55:build?.6:.5);
    if(drop||intro&&pos>=2||build&&pos<4)for(const s of[4,12])add(s,"clap",0,1,drop?.95:.6,0,feel(2,7));if(verse||drop||intro)for(const s of[4,12])add(s,"snap",0,1,drop?.5:.7,0,feel(0,4));
    if(drop||intro&&pos>=4||verse&&half||build&&pos<6)for(const s of[2,6,10,14])add(s,"hat",0,1,(drop?.9:.5)*feel(.9,1.05));
    if(!end(0))for(let s=0;s<16;s++)if(!end(s)&&!(brk&&pos<4&&s%2))add(s,"shk",0,1,(s%4===2?.95:s%4===0?.5:.32)*(drop?1:brk?.4:verse?.6:.75)*feel(.85,1.1),0,feel(0,6));
    if(drop||intro&&pos>=4||verse&&half||build&&pos<4)for(const[s,h]of CONGAS[kit])add(s,"conga",h,1,(drop?.8:.5)*(s%4===0?.7:1)*feel(.8,1.1),0,feel(0,9));
    /* small fills: every fourth bar the congas run on, every eighth the snaps do too */
    if((drop||intro||verse)&&b4===3){for(const s of b8===7?[12,13,14,15]:[13,14,15])add(s,"conga",s&1?2:0,1,.6+.1*(s-12));if(b8===7&&!verse)for(const s of[13,15])add(s,"snap",0,1,.5)}
    if(build&&pos>=4||brk&&pos>=6)for(let s=0,z=build?pos<6?4:pos<7?2:1:pos<7?4:2;s<16;s+=z)if(!end(s))add(s,"snap",0,1,.22+.6*((build?pos-4:pos-4)*16+s)/64);
    /* chords: short, off the beat, in the drop on the piano; the last hit leans into the next bar */
    const hits=brk?(pos<4?[0,6]:[0,6,11]):build&&pos>=6?[0,2,4,6,8,10,12,14]:T.stab,key4=verse&&T.gtr?"gtr":"key";
    hits.forEach((s,i)=>{if(end(s))return;const push=s===14&&!last,d=brk?(hits[i+1]||16)-s:Math.min(3,(hits[i+1]||16)-s),v=(drop?1:intro?.7:brk?.72:build?.48+pos*.05:.55)*(s===0?.85:s===3||s===6||s===14?1:.8)*feel(.92,1.04);
      (push?next:voi).forEach((m,j)=>add(s,key4,m,d,v*(j===3?1:.88),0,j*(brk?9:3)+feel(0,3)))});
    /* bass: the same rhythm, round and short */
    const low=d=>36+(scale[d]%12),lo=low(deg),up=low(T.pr[(b4+1)%4]);
    if(drop||intro&&pos>=2||verse&&pos>=(len>8?4:0)||build&&pos<6)T.bas.forEach(([s,d],i)=>{const v=s===0?.9:1;if(verse&&i===1&&!half)return;add(s,"bass",s===14?last&&!drop?lo:up:s>7&&s<14&&b4===3&&lo<42?lo+12:lo,d,(drop?1:intro?.58:verse?.55:.65)*v)});else if(brk)add(0,"bass",lo,7,.7);
    /* the hook. In the drop the flute has it and the wood doubles it an octave down; elsewhere the wood has it alone, muted. */
    const hook=T.hook[b8],wood=T.wood,top=drop&&T.steel&&half?"pan":wood,sung=new Set();
    const plays=intro||drop||build&&pos<6||brk||verse&&(half||b4<2);
    if(plays)for(const[s,d,m,i]of hook){if(end(s))continue;sung.add(s);add(s,top,m-(drop&&top!=="pan"?12:0),d,(intro?.85:drop?.8:brk?.85:.66)*(i?.92:1),.12+.02*i,feel(0,4))}
    if(build&&pos>=6)for(let s=0;s<16;s+=pos<7?2:1)if(!end(s)){const c=T.hook[0];add(s,wood,c[(s/(pos<7?2:1)|0)%Math.min(3,c.length)][2],1,.45+.025*s,.15);sung.add(s)}
    if(drop||intro&&pos>=4||brk&&pos>=4)for(const[s,d,m,i]of hook)add(s,"flute",m,d,drop?i?.95:1:intro?.55:.62);
    /* around it: one steady broken-chord figure, the same all song long; the pluck coconut lets more of it in */
    if(!(build&&pos>=6))T.ost.forEach(([s,k],i)=>{if(sung.has(s))return;const rest=hook[hook.length-1],calm=(b8&1)&&s>rest[0]+1; /* it answers while the hook holds its last note */
      add(s,wood,voi[T.run[i%T.run.length]]+12,1,(drop?.5:intro?.42:.46)*(s%4===2?1.1:.9),calm?k*.6:k,feel(0,5))});
    /* seams */
    if(build&&pos===4)add(0,"rise",0,60,1);if(brk&&pos===6)add(0,"rise",0,32,.6);if(pos===0&&(drop||brk||n===8))add(0,"wash",0,16,drop?1:.4);if(drop&&pos===8)add(0,"wash",0,16,.6);
    if((intro||brk)&&b4===0)add(0,"sea",0,64,1);if((intro||brk||verse)&&b4===(kit&1?1:2))for(let i=0;i<2;i++)add(3+7*i,"bird",84+key+PENTA[q()*5|0],1,feel(.5,1));
    return{n,...w,ev,chord:COLOUR[deg].map(k=>scale[(deg+k)%7]),kick,quiet:brk||intro}}
  return{seed,bpm,key,swing,scale,bar,where,trip}}
/* ---------- sound ---------- */
/* Struck and plucked notes are worked out once, here, as sums of dying partials, then played from memory: richer than live
   oscillators and far lighter on a phone. Still no recordings. [ratio, level, seconds to fall by 1/e]; the high notes die faster. */
const BODY={
 mar:{len:.75,p:[[1,1,.2],[3.98,.42,.055],[9.4,.12,.018],[2.01,.05,.12]],hit:[.5,.006,1800],low:.55},
 kal:{len:1,p:[[1,1,.3],[2.02,.12,.16],[5.4,.3,.05],[8.9,.07,.02]],hit:[.35,.004,3600],low:.4},
 pan:{len:1.1,p:[[1,.8,.32],[1.996,.5,.2],[2.008,.45,.26],[2.99,.34,.13],[3.02,.2,.1],[4.03,.26,.08],[5.1,.18,.05],[6.3,.14,.035],[8.2,.08,.02]],hit:[.7,.004,5200],low:.3,wide:.0004},
 /* a piano string dies twice: fast at first, then slowly; its top goes first and the hammer knocks */
 key:{len:1.5,p:Array.from({length:11},(_,i)=>i+1).flatMap(n=>{const f=n*Math.sqrt(1+.0003*n*n),a=Math.pow(n,-.85)*(.25+Math.abs(Math.sin(n*Math.PI/7.3)));return[[f,a*.8,.11/(1+.16*n)],[f*1.0006,a*.22,.6/(1+.35*n)]]}),hit:[1.1,.012,1300],low:.35,wide:.0003},
 cga:{len:.4,p:[[1,1,.085],[1.6,.35,.045],[2.2,.22,.03],[3.4,.1,.015]],hit:[.55,.006,2600],low:0}};
function struck(sr,b,f,r){ /* two channels, a hair apart in tune and strike, so the note has width */
  const n=sr*b.len|0,out=[];for(let c=0;c<2;c++){const d=new Float32Array(n);
    for(const[k,a,tau]of b.p){const w=2*Math.PI*f*k*(1+(c?1:-1)*(b.wide||.0012))/sr;if(w>2.6)continue;const T=tau*Math.pow(330/f,b.low),N=Math.min(n,sr*T*7.5|0),g=Math.exp(-1/(sr*T)),m=2*g*Math.cos(w),h=c?.9:0;let y1=-a*Math.sin(w-h)/g,y2=-a*Math.sin(2*w-h)/g/g; /* a dying sine, two multiplications a sample, until it is inaudible */
      for(let i=0;i<N;i++){const y=m*y1-g*g*y2;d[i]+=y;y2=y1;y1=y}}
    const[a,tau,hz]=b.hit,q=1-Math.exp(-2*Math.PI*hz/sr);let z=0;for(let i=0;i<sr*tau*7;i++){z+=q*(r()*2-1-z);d[i]+=a*1.6*z*Math.exp(-i/(sr*tau))}
    const up=sr*.0012|0,dn=sr*.05|0;for(let i=0;i<up;i++)d[i]*=i/up;for(let i=0;i<dn;i++)d[n-1-i]*=i/dn;out.push(d)}
  return out}
function string(sr,f,r){ /* a nylon string under the palm: a pluck going round a loop that loses its top and soon dies */
  const n=sr*.7|0,out=[];for(let c=0;c<2;c++){const d=new Float32Array(n),D=.4,L=sr/f-D,N=L|0,fr=L-N,pk=N*(c?.2:.14)|0,g=Math.exp(-1/(f*.2)),raw=new Float32Array(N+2);let z=0;for(let i=0;i<N;i++){z+=.75*(r()*2-1-z);raw[i]=z}
    for(let i=0;i<n;i++){let y=i<N?raw[i]-raw[(i+N-pk)%N]:0;if(i>N+1){const a=d[i-N]*(1-fr)+d[i-N-1]*fr,b=d[i-N-1]*(1-fr)+d[i-N-2]*fr;y+=g*((1-D)*a+D*b)}d[i]=y}
    for(let i=0;i<n;i++)d[i]*=Math.min(1,(n-i)/3000);out.push(d)}
  return out}
function even(x,sr){let e=0;const n=sr*.1|0;for(const d of x)for(let i=0;i<n;i++)e+=d[i]*d[i];const k=.5/Math.sqrt(e/n/2);for(const d of x)for(let i=0;i<d.length;i++)d[i]*=k;return x} /* every note equally loud over its first tenth of a second */
function Rig(ctx){
  const G=(v,to)=>{const g=ctx.createGain();g.gain.value=v;if(to)g.connect(to);return g},F=(type,hz,q,to,gain)=>{const f=ctx.createBiquadFilter();f.type=type;f.frequency.value=hz;f.Q.value=q;if(gain!==undefined)f.gain.value=gain;if(to)f.connect(to);return f};
  /* out: a slow glue, then a soft ceiling that cannot pass .95 */
  const ceil=ctx.createWaveShaper(),cv=new Float32Array(2049);for(let i=0;i<2049;i++){const x=(i/1024-1)*1.5,a=Math.abs(x);cv[i]=Math.sign(x)*(a<.6?a:.6+.33*Math.tanh((a-.6)/.33))}ceil.curve=cv;ceil.connect(ctx.destination);
  const pre=G(1/1.5,ceil),glue=ctx.createDynamicsCompressor();glue.threshold.value=-13;glue.knee.value=10;glue.ratio.value=2;glue.attack.value=.015;glue.release.value=.2;const trim=G(.72,pre);glue.connect(trim);
  const mix=G(1,glue),drums=G(.9,mix),tops=F("lowpass",9000,.3,drums); /* tops: hats, shaker, claps, congas; they follow the sun too */
  /* music: sun = one filter over all of it; the dip keeps the low middle clear; hp opens the build out from below */
  const shelf=F("highshelf",3200,0,mix,0),lp2=F("lowpass",16000,.3,shelf),lp1=F("lowpass",16000,.5,lp2),dip=F("peaking",330,.8,lp1,-3),hp=F("highpass",20,.5,dip),low=G(1,mix),bassLp=F("lowpass",900,.3,low);
  const duck=G(1,hp),soft=G(1,hp),lead=G(1,soft),plk=G(1,soft),open=F("lowpass",9000,.6,plk); /* duck: chords, deep; soft: tunes, less; open: the wood is muffled in the verse */
  /* space; the reverb breathes with the kick as well */
  const nr=rng(7),sr=ctx.sampleRate,irl=sr*2.4|0,ir=ctx.createBuffer(2,irl,sr);for(let c=0;c<2;c++){const d=ir.getChannelData(c);let y=0;for(let i=0;i<irl;i++){const t=i/irl,x=(nr()*2-1)*Math.pow(1-t,3.2)*Math.min(1,i/(sr*.012)),a=.8-.55*t;y+=a*(x-y);d[i]=y}}
  const air=G(1,lp1),wet=G(.3,air),rev=ctx.createConvolver();rev.buffer=ir;rev.connect(wet);const rin=F("highpass",420,.4,rev),dl=ctx.createDelay(1.5),fb=G(.36),echo=G(.25,air),dhp=F("highpass",500,.4,dl);dl.connect(fb);fb.connect(dhp);dl.connect(echo);echo.connect(rin);
  const send=(from,r,d)=>{from.connect(G(r,rin));if(d)from.connect(G(d,dhp))};send(plk,.3,.3);send(lead,.55,.5);send(duck,.2);
  const cl=G(2.6,tops);send(cl,.16);
  const nb=ctx.createBuffer(2,sr*2,sr);for(const c of[0,1]){const d=nb.getChannelData(c),o=nb.getChannelData(0);for(let i=0;i<d.length;i++)d[i]=c?o[i]*.35+(nr()*2-1)*.94:nr()*2-1} /* nearly two separate noises: wide hats, claps and air */
  const pan=(p,to)=>{if(!ctx.createStereoPanner)return to;const n=ctx.createStereoPanner();n.pan.value=p;n.connect(to);return n};
  const chd=G(1,duck),stabHp=F("highpass",200,.5,chd),stabLp=F("lowpass",3600,.5,stabHp),mL=pan(-.75,open),mR=pan(.75,open),mC=pan(-.2,open),shkP=pan(.4,tops),cgL=pan(-.5,tops),cgR=pan(.3,tops),chL=pan(-.7,stabLp),chR=pan(.7,stabLp);send(cgL,.2);
  const noise=(t,type,hz,q,v,at,len,to,off)=>{const s=ctx.createBufferSource(),f=ctx.createBiquadFilter(),g=G(0,to);s.buffer=nb;s.loop=true;f.type=type;f.frequency.value=hz;f.Q.value=q;s.connect(f);f.connect(g);
    g.gain.setValueAtTime(0,t);g.gain.linearRampToValueAtTime(v,t+at);g.gain.exponentialRampToValueAtTime(.0006,t+at+len);s.start(t,off===undefined?(t*7.3)%1.5:off);s.stop(t+at+len+.02);return{f,g,s}};
  const hz=m=>440*Math.pow(2,(m-69)/12);
  /* a note from memory: one is made for every three semitones and shifted by at most one */
  const shelfOf={},body=(k,m)=>{const z=Math.round(m/3)*3,id=k+z;let b=shelfOf[id];if(!b){const x=even(k==="gtr"?string(sr,hz(z),rng(z)):struck(sr,BODY[k],hz(z),rng(z)),sr);b=shelfOf[id]=ctx.createBuffer(2,x[0].length,sr);b.getChannelData(0).set(x[0]);b.getChannelData(1).set(x[1])}return[b,Math.pow(2,(m-z)/12)]};
  const play=(k,m,t,v,to,L,rel)=>{const[b,r]=body(k,m),s=ctx.createBufferSource(),g=G(v,to);s.buffer=b;s.playbackRate.value=r;s.connect(g);s.start(t);if(L){g.gain.setValueAtTime(v,t+L);g.gain.setTargetAtTime(0,t+L,rel);s.stop(t+L+rel*7)}return g};
  let sunV=.62,tideV=.45,step16=.139,lastFl=0,wave;
  const set=(t,tc)=>{const x=Math.pow(sunV,.6);for(const f of[lp1,lp2])f.frequency.setTargetAtTime(300*Math.pow(70,x),t,tc);tops.frequency.setTargetAtTime(1100*Math.pow(17,x),t,tc);stabLp.frequency.setTargetAtTime(800*Math.pow(16,x),t,tc);shelf.gain.setTargetAtTime((sunV-.5)*13,t,tc);
    bassLp.frequency.setTargetAtTime(260+sunV*1100,t,tc);wet.gain.setTargetAtTime(.06+tideV*tideV*.95,t,tc);echo.gain.setTargetAtTime(.05+tideV*.42,t,tc);fb.gain.setTargetAtTime(.2+tideV*.38,t,tc)};
  set(0,.001);
  const V={
   kick(t,m,d,v){const o=ctx.createOscillator(),g=G(0,drums);o.connect(g);o.frequency.setValueAtTime(130,t);o.frequency.exponentialRampToValueAtTime(48,t+.08);g.gain.setValueAtTime(0,t);g.gain.linearRampToValueAtTime(.62*v,t+.003);g.gain.setTargetAtTime(0,t+.08,.08);o.start(t);o.stop(t+.55);
     noise(t,"bandpass",2600,.7,.07*v,.001,.016,drums,.2);
     const dp=(.12+tideV*.83)*(.55+.45*v),rel=step16*(2.2+tideV*1.1);for(const[g,k]of[[duck,1],[air,.9],[soft,.5],[low,.75]]){const lo=Math.max(.04,1-dp*k);g.gain.cancelScheduledValues(t);g.gain.setValueAtTime(1,t);g.gain.linearRampToValueAtTime(lo,t+.012);g.gain.setValueCurveAtTime(ease(lo),t+.03,rel)}},
   snap(t,m,d,v){noise(t,"bandpass",2500,1.5,.62*v,.001,.05,cl,.1);noise(t+.004,"bandpass",1250,3,.16*v,.001,.03,cl,.4)},
   clap(t,m,d,v){for(const o of[0,.011,.021])noise(t+o,"bandpass",1650,1,.62*v,.001,o>.02?.14:.012,cl)},
   hat(t,m,d,v){noise(t,"highpass",7600,.5,.5*v,.003,.17,tops)},
   shk(t,m,d,v){noise(t,"bandpass",5400,.8,.5*v,.02,.05,shkP)},
   conga(t,m,d,v){play("cga",[60,66,72][m],t,.2*v,m===2?cgR:cgL)},
   bass(t,m,d,v){const L=step16*d*.8,f=hz(m);for(const[type,r,a,len,to]of[["sine",1,.33,L,low],["triangle",2,.085,Math.min(L,.17),bassLp]]){const o=ctx.createOscillator(),g=G(0,to);o.type=type;o.frequency.value=f*r;o.connect(g);g.gain.setValueAtTime(0,t);g.gain.linearRampToValueAtTime(a*v,t+.006);g.gain.setTargetAtTime(a*v*.6,t+.02,.1);g.gain.setTargetAtTime(0,t+len,.03);o.start(t);o.stop(t+len+.25)}},
   key(t,m,d,v){play("key",m,t,.115*v,m%2?chL:chR,step16*d*.95,.11)},
   gtr(t,m,d,v){play("gtr",m,t,.15*v,m%2?chL:chR,step16*d,.09)},
   mar(t,m,d,v,s){play("mar",m,t,.31*v,d>1?mC:s&1?mR:mL)},
   kal(t,m,d,v,s){play("kal",m,t,.29*v,d>1?mC:s&1?mR:mL)},
   pan(t,m,d,v,s){play("pan",m,t,.2*v,d>1?mR:mL)},
   /* pan pipe: a puff of air, a note that scoops up into place, breath all through it, and vibrato once it is held */
   flute(t,m,d,v){const f=hz(m),L=step16*d*.93,k=.12*v*Math.pow(700/f,.35),o=ctx.createOscillator(),g=G(0,lead);if(!wave)wave=ctx.createPeriodicWave(new Float32Array(7),new Float32Array([0,1,.12,.26,.05,.09,.02]));o.setPeriodicWave(wave);o.connect(g);
     const slide=lastFl&&Math.abs(m-lastFl)<6&&lastFl!==m?(lastFl-m)*28:-75;lastFl=m;o.frequency.value=f;o.detune.setValueAtTime(slide,t);o.detune.setTargetAtTime(0,t+.012,.022);
     g.gain.setValueAtTime(0,t);g.gain.linearRampToValueAtTime(k*1.12,t+.014);g.gain.setTargetAtTime(k*.8,t+.03,.07);g.gain.setTargetAtTime(0,t+L,.035);o.start(t);o.stop(t+L+.3);
     if(d>2){const l=ctx.createOscillator(),w=G(0,o.detune);l.frequency.value=5.3;l.connect(w);w.gain.setValueAtTime(0,t+.15);w.gain.linearRampToValueAtTime(22,t+.42);l.start(t);l.stop(t+L+.3)}
     noise(t,"bandpass",Math.min(9000,f*3),1.4,k*.95,.003,.05,lead);const b=noise(t,"bandpass",f*2,1.6,k*.3,.03,L+.1,lead);b.g.gain.cancelScheduledValues(t);b.g.gain.setValueAtTime(0,t);b.g.gain.linearRampToValueAtTime(k*.3,t+.03);b.g.gain.setTargetAtTime(0,t+L,.04)},
   rise(t,m,d,v){const L=step16*d,x=noise(t,"bandpass",500,.8,.0001,.01,L,cl,0);x.g.gain.cancelScheduledValues(t);x.g.gain.setValueAtTime(.0006,t);x.g.gain.exponentialRampToValueAtTime(.08*v,t+L*.95);x.g.gain.linearRampToValueAtTime(0,t+L);x.f.frequency.setValueAtTime(500,t);x.f.frequency.exponentialRampToValueAtTime(7500,t+L)},
   wash(t,m,d,v){noise(t,"highpass",4600,.4,.1*v,.004,1.9,cl)},
   sea(t,m,d,v){const L=step16*d*.96,x=noise(t,"bandpass",620,.35,.0001,.01,L,mix,.3);x.g.gain.cancelScheduledValues(t);x.g.gain.setValueAtTime(0,t);x.g.gain.linearRampToValueAtTime(.045*v,t+L*.42);x.g.gain.linearRampToValueAtTime(0,t+L);x.f.frequency.setValueAtTime(500,t);x.f.frequency.linearRampToValueAtTime(1500,t+L*.42);x.f.frequency.linearRampToValueAtTime(420,t+L)},
   bird(t,m,d,v){const o=ctx.createOscillator(),g=G(0,cgR),f=hz(m);o.connect(g);for(let i=0;i<3;i++){const u=t+i*.085;o.frequency.setValueAtTime(f*1.5,u);o.frequency.exponentialRampToValueAtTime(f*(1.9-.2*i),u+.05);g.gain.setValueAtTime(0,u);g.gain.linearRampToValueAtTime(.012*v,u+.012);g.gain.linearRampToValueAtTime(0,u+.06)}o.start(t);o.stop(t+.3)}};
  const curves={},ease=lo=>{const k=lo.toFixed(2);if(!curves[k]){const c=curves[k]=new Float32Array(33);for(let i=0;i<33;i++){const x=i/32;c[i]=+k+(1-k)*x*x*(3-2*x)}}return curves[k]};
  /* the two filters that follow the form: set at every bar line, so a skip or a held loop can never leave one behind */
  const shape=(b,t)=>{const L=16*step16,go=(p,a,z,k)=>{p.cancelScheduledValues(t);p.setValueAtTime(a,t);if(z!==a)p.exponentialRampToValueAtTime(z,t+L*(k||1))},up=x=>1100*Math.pow(9,x/8),hi=x=>x<4?30:30*Math.pow(16,(x-4)/4);
    if(b.sec==="build"){go(open.frequency,up(b.pos),up(b.pos+1));go(hp.frequency,hi(b.pos),hi(b.pos+1),b.pos===7?.75:1)}else{const o=b.sec==="verse"?b.pos<b.len/2?1300:2200:b.sec==="break"?4500:9500;go(open.frequency,o,o);go(hp.frequency,20,20)}};
  return{set(s,d){sunV=s;tideV=d;set(ctx.currentTime,.02)},
   pace(b){step16=15/b;dl.delayTime.setTargetAtTime(45/b,ctx.currentTime,.05)},
   /* work out a bar's notes before it is due, one at a time, so a slow phone never stops for them; the first few at once */
   warm(b,first){const todo=[];b.ev.forEach((l,s)=>{for(const[i,m]of l)if(i==="gtr"||BODY[i])if(first&&s<1)body(i,m);else todo.push([i,m])});
     const next=()=>{let n;while(n=todo.shift())if(!shelfOf[n[0]+Math.round(n[1]/3)*3]){body(...n);setTimeout(next,4);return}};setTimeout(next,0)},
   step(b,i,t,dens,swing){const u=i&1?t+step16*swing:t;if(!i)shape(b,t);for(const[ins,m,d,v,w,late]of b.ev[i])if(w<=dens)V[ins](u+late/1000,m,d,v,i)}}}
/* ---------- the box ---------- */
let ctx,bus,rig,song,bar,st=0,nb=0,nextT=0,timer,live=false,held=false,q=[],raf=0;
const val={sun:.62,tide:.45,pace:.5,pluck:.6};
const el=(n,a,p)=>{const e=document.createElementNS(NS,n);for(const k in a)e.setAttribute(k,a[k]);p.append(e);return e};
const xy=(r,a)=>`${(Math.sin(a)*r).toFixed(1)} ${(-Math.cos(a)*r).toFixed(1)}`,TAU=2*Math.PI;
/* sixteen bulbs on the wire; each is a light, a cap and the glass */
const leds=Array.from({length:16},(_,i)=>{const t=.022+i/15*.956,u=1-t,x=680*t,y=u*u*14+2*u*t*66+t*t*14,g=el("g",{class:"led",transform:`translate(${x.toFixed(1)} ${y.toFixed(1)})`},$("leds"));
  el("circle",{class:"w",cy:20,r:56,fill:"url(#light)"},g);el("rect",{x:-5,y:-3,width:10,height:11,rx:2,fill:"#1d1030"},g);el("path",{class:"g",d:"M-5 7C-14 15 -12 32 0 33C12 32 14 15 5 7Z"},g);el("path",{d:"M-6 16q-1 5 1 9",fill:"none",stroke:"#fff","stroke-opacity":.6,"stroke-width":2.5,"stroke-linecap":"round"},g);return g});
/* ---------- the scene, drawn once from fixed seeds ---------- */
{const r=rng(3),W=1000;let d="";
  for(let i=0;i<26;i++)el("circle",{cx:(r()*100).toFixed(1)+"%",cy:(r()*r()*100).toFixed(1)+"%",r:(.6+r()*.9).toFixed(1),fill:"#fff",opacity:(.35+r()*.5).toFixed(2)},$("stars"));
  /* the sun's path on the water, and quieter lines either side */
  d="";for(let i=0;i<20;i++){const y=5+i*i*.7+i*3,w=54-i*.6+i*4*r(),x=(r()-.5)*(14+i*5);const e=2.2+i*.17;d+=`M${(x-w/2).toFixed(1)} ${y.toFixed(1)}q${(w/2).toFixed(1)} ${-e} ${w.toFixed(1)} 0q${(-w/2).toFixed(1)} ${e} ${-w.toFixed(1)} 0z`;if(i>3)for(const m of[-1,1]){const u=w*(.2+r()*.25),v=x+m*(w*.5+u*(.8+r()));d+=`M${(v-u/2).toFixed(1)} ${(y+3).toFixed(1)}q${(u/2).toFixed(1)} -2.4 ${u.toFixed(1)} 0q${(-u/2).toFixed(1)} 2.4 ${-u.toFixed(1)} 0z`}}el("path",{d,fill:"#ffdb8c",stroke:"#ffdb8c","stroke-width":1.4,"stroke-linejoin":"round"},$("glit"));
  d="";for(let i=0;i<110;i++){const y=8+Math.pow(r(),1.4)*330,x=(r()-.5)*2600;d+=`M${x.toFixed(0)} ${y.toFixed(0)}q${(10+y*.09).toFixed(0)} ${-2-y*.012|0} ${(24+y*.2).toFixed(0)} 0`}el("path",{d,fill:"none",stroke:"#ffb7a0","stroke-opacity":.32,"stroke-width":3,"stroke-linecap":"round"},$("waves"));
  /* a palm: a leaning trunk and eleven fronds, each a rib with leaves hanging from it */
  for(const[id,k,lean]of[["pl",1,-60],["pr",1.15,50]]){const g=$(id),c="#1f1036";el("path",{d:`M12 8C${20+lean*.2} 160 ${20+lean*.5} 300 ${4+lean} 560Q${20+lean} 548 ${44+lean} 560C${36+lean*.6} 300 ${34+lean*.2} 160 28 8Z`,fill:c},g);let d="",e="";
    for(const a of[-112,-84,-52,-22,14,46,78,108]){const A=a*Math.PI/180,L=(150+r()*50)*k,x1=20+Math.sin(A)*L*.6,y1=6-Math.cos(A)*L*.62,x2=20+Math.sin(A)*L*1.08,y2=6-Math.cos(A)*L*.5+L*.42;d+=`M20 6Q${x1.toFixed(0)} ${y1.toFixed(0)} ${x2.toFixed(0)} ${y2.toFixed(0)}`;
      for(let j=1;j<=22;j++){const t=j/22,u=1-t,x=u*u*20+2*u*t*x1+t*t*x2,y=u*u*6+2*u*t*y1+t*t*y2,dx=2*u*(x1-20)+2*t*(x2-x1),dy=2*u*(y1-6)+2*t*(y2-y1),n=Math.hypot(dx,dy),l=(46*Math.sin(Math.PI*(.1+.78*t))+14)*k*(.85+r()*.3);for(const s of[1,-1]){const px=dx/n*1.25-s*dy/n*.8,py=dy/n*1.25+s*dx/n*.8+.5,m=Math.hypot(px,py),bx=dx/n*4.5,by=dy/n*4.5;e+=`M${(x-bx).toFixed(1)} ${(y-by).toFixed(1)}Q${(x+px/m*l*.55-s*dy/n*3).toFixed(1)} ${(y+py/m*l*.55+s*dx/n*3).toFixed(1)} ${(x+px/m*l).toFixed(1)} ${(y+py/m*l+l*.12).toFixed(1)}L${(x+bx).toFixed(1)} ${(y+by).toFixed(1)}Z`}}}
    el("path",{d,fill:"none",stroke:c,"stroke-width":5,"stroke-linecap":"round"},g);el("path",{d:e,fill:c},g);for(const[x,y]of[[10,20],[28,24],[20,30]])el("circle",{cx:x,cy:y,r:10,fill:"#2e1640"},g)}
  /* the bar: planks that widen towards you, worn grain */
  let y=0;d="";let gl="",gd="";for(let i=0;i<9;i++){const h=20+i*15;d+=`M0 ${y+h}H1000`;for(let j=0;j<11+i*2;j++){const yy=(y+4+r()*(h-8)).toFixed(1),x=r()*W-60,w=40+r()*190,s=`M${x.toFixed(0)} ${yy}q${(w/2).toFixed(0)} ${((r()-.5)*5).toFixed(1)} ${w.toFixed(0)} 0`;if(r()<.4)gl+=s;else gd+=s}y+=h}
  const G=$("grain"),line=(d,c,w,o)=>el("path",{d,fill:"none",stroke:c,"stroke-width":w,"stroke-opacity":o,"vector-effect":"non-scaling-stroke","stroke-linecap":"round"},G);line("M0 1H1000","#ffb36b",3,.85);line(gd,"#1f0d16",1.5,.45);line(gl,"#d98a55",1.2,.3);line(d,"#190a14",3,.75)}
/* ---------- the drink ---------- */
{const r=rng(11);let a="",b="",c="",f="";
  /* fibres run from the rim down to the foot */
  for(let i=0;i<330;i++){const k=r()*2-1,t=.04+r()*.8,l=.04+r()*.12,p=t=>{const w=312*Math.pow(1-Math.pow(t,2.6),.5);return[340+k*w,222+64*Math.sqrt(Math.max(0,1-k*k))*(1-t)+t*416]},[x,y]=p(t),[u,v]=p(Math.min(.99,t+l)),s=`M${x.toFixed(0)} ${y.toFixed(0)}Q${((x+u)/2+(r()-.5)*9).toFixed(0)} ${((y+v)/2).toFixed(0)} ${u.toFixed(0)} ${v.toFixed(0)}`;if(r()<.5)a+=s;else if(k<.35&&r()<.75)c+=s;else b+=s}
  const F=$("fibre"),st=(d,s,w,o)=>el("path",{d,fill:"none",stroke:s,"stroke-width":w,"stroke-opacity":o,"stroke-linecap":"round"},F);st(a,"#3a1a16",3,.5);st(b,"#a7683c",2.500,.45);st(c,"#e6a663",2.500,.55);
  for(let i=0;i<170;i++){const t=.04+r()*.9,u=1-t,m=r()<.5,x=u*u*u*28+3*u*u*t*28+3*u*t*t*92+t*t*t*340,y=u*u*u*222+3*u*u*t*474+3*u*t*t*638+t*t*t*638,q=(4+r()*7)*(1-t*.3);f+=`M${(m?x:680-x).toFixed(0)} ${y.toFixed(0)}l${((m?-1:1)*q*(1-t)).toFixed(1)} ${(q*(.4+t*.4)).toFixed(1)}`}$("fuzz").setAttribute("d",f);
  let d="";for(let i=0;i<22;i++){const a=(-88+i*8.4)*Math.PI/180;d+=`M${(340+Math.sin(a)*130-4).toFixed(0)} ${(631+Math.cos(a)*17-5).toFixed(0)}l8 9`}$("rope").setAttribute("d",d)}
/* ice: three big cubes, each a lit top and two sides */
for(const[x,y,k,a]of[[184,218,1.5,-14],[296,227,1.38,10],[398,208,1.2,8]]){const g=el("g",{transform:`translate(${x} ${y}) rotate(${a}) scale(${k})`},$("ice"));
  el("path",{d:"M-32 -10L2 -26L34 -10L30 14L0 26L-28 14Z",fill:"#bff3ee","fill-opacity":.85,stroke:"#fff","stroke-opacity":.7,"stroke-width":3,"stroke-linejoin":"round"},g);el("path",{d:"M-32 -10L2 -26L34 -10L0 6Z",fill:"#fff","fill-opacity":.9},g);el("path",{d:"M0 6L34 -10L30 14L0 26Z",fill:"#55bcc0","fill-opacity":.6},g)}
/* the paper umbrella: a shallow pleated cone seen from slightly above. at(u,s) is a point on it: u in pleats along the rim that shows,
   from the right (0) round the front to the left (16), s from the point (0) to the rim (1). */
const parasol=(()=>{const N=16,RX=142,RY=46,H=74,A=-Math.asin(RY/H),D=(Math.PI-2*A)/N,INK="#5b1f3d",g=$("canopy"),TURN=9,MS=2200;
  const xy=(u,s)=>[RX*s*Math.cos(A+u*D),-H*(1-s)+RY*s*Math.sin(A+u*D)],at=(u,s)=>xy(u,s).map(v=>v.toFixed(1)).join(" ");
  /* the scallops along s, there or back */
  const rim=(s,back)=>{let d="";for(let i=0;i<N;i++){const u=back?N-i:i;d+=`Q${at(back?u-.5:u+.5,s*(s>.97?.965:.99))} ${at(back?u-1:u+1,s)}`}return d};
  const cone=`M0 ${-H}L${at(0,1)}${rim(1)}Z`,wood=[["#5b1f3d",5.4],["#e0a95f",2.6]].map(([c,w])=>el("path",{stroke:c,"stroke-width":w,"stroke-linecap":"round"},g));
  el("path",{d:cone,fill:"#ff6f73"},g);for(const[a,b,c]of[[0,.24,"#ffd15c"],[.24,.31,"#fff1d6"],[.8,.87,"#fff1d6"],[.87,1,"#1fb0a2"]])el("path",{d:`M${at(0,a)}${rim(a)}L${at(N,b)}${rim(b,1)}Z`,fill:c},g);
  el("path",{d:cone},el("clipPath",{id:"cone"},g));const print=el("g",{"clip-path":"url(#cone)"},g),blossoms=Array.from({length:6},()=>{const b=el("g",{},print);el("path",{d:Array.from({length:5},(_,j)=>{const a=j*72*Math.PI/180,p=(x,y)=>`${(x*Math.cos(a)-y*Math.sin(a)).toFixed(1)} ${(x*Math.sin(a)+y*Math.cos(a)).toFixed(1)}`;return`M${p(0,-.4)}A5.6 7.6 ${j*72} 1 1 ${p(.1,-.4)}Z`}).join(""),fill:"#fff1d6"},b);el("circle",{r:4.2,fill:"#ffd15c"},b);return b});
  const folds=el("path",{fill:"url(#folds)"},g),ribs=el("path",{stroke:"#7a2a3c","stroke-width":1.5,"stroke-opacity":.6},g);
  el("path",{d:cone,fill:"url(#paper)"},g);el("path",{d:cone,stroke:INK,"stroke-width":3.6,"stroke-linejoin":"round"},g);
  el("path",{d:`M-3.4 ${2-H}L-2.6 ${-H-19}L0 ${-H-29}L2.6 ${-H-19}L3.4 ${2-H}Z`,fill:"#e0a95f",stroke:INK,"stroke-width":2.6,"stroke-linejoin":"round"},g);
  el("path",{d:`M-11 ${7-H}Q0 ${13-H} 11 ${7-H}L6 ${-H-6}Q0 ${-H-3} -6 ${-H-6}Z`,fill:"#fff1d6",stroke:INK,"stroke-width":2.8,"stroke-linejoin":"round"},g);
  /* what goes round the stick, k pleats on from rest: ribs, their wooden tips, the shaded side of each pleat, the blossoms. Behind is not drawn. */
  const pose=k=>{let r="",t="",f="";const o=k-Math.floor(k);
    for(let i=-1;i<=N;i++){const u=i+o;if(u>=0&&u<=N){r+=`M${at(u,.06)}L${at(u,1)}`;t+=`M${at(u,.95)}L${at(u,1.045)}`}const a=Math.max(0,u),b=Math.min(N,u+1);if(b-a>.02)f+=`M0 ${-H}L${at(a,1)}L${at((a+b)/2,.968)}Z`}
    ribs.setAttribute("d",r);for(const w of wood)w.setAttribute("d",t);folds.setAttribute("d",f);
    blossoms.forEach((b,i)=>{const u=(2.5+3*i+k)%18,q=Math.sin(A+u*D),v=Math.max(0,Math.min(1,u-.3,14.3-u)),[x,y]=xy(u,.57);b.setAttribute("opacity",v.toFixed(2));b.setAttribute("transform",`translate(${x.toFixed(1)} ${y.toFixed(1)}) scale(${(1.15*(.55+.45*Math.abs(q))).toFixed(3)} ${(1.15*(.62+.3*Math.max(0,q))).toFixed(3)})`)})};
  let t0=0;pose(0);
  /* twirl: nine pleats on, fast and then easing to rest, where it looks as it did. frame: called for every picture while the box plays. */
  return{pose,twirl(){t0=performance.now()},rest(){if(t0){t0=0;pose(0)}},frame(){if(!t0)return;const x=(performance.now()-t0)/MS;if(x>=1)this.rest();else pose(TURN*(1-(1-x)**3))},get on(){return!!t0}}})();
for(let i=0;i<5;i++){const c=el("g",{transform:`rotate(${i*72+36})`},$("petals"));el("path",{d:"M0 -10C-34 -24 -36 -58 -14 -66C-8 -61 -4 -68 2 -66C8 -68 10 -61 16 -65C36 -56 32 -24 0 -10Z",fill:i&1?"#ff5f86":"#ff7a99",stroke:"#8f1740","stroke-width":2.500},c);el("path",{d:"M0 -38V-56M-9 -38L-15 -54M9 -38L15 -54",stroke:"#c92558","stroke-width":2.500,"stroke-linecap":"round"},c)}
/* condensation */
for(const[x,y,s]of[[52,318,.9],[247,298,.75],[430,306,.85],[442,322,.5],[618,318,1],[612,424,.8],[170,570,.8],[300,606,.9],[388,612,.7],[556,540,.9]]){const g=el("g",{transform:`translate(${x} ${y}) scale(${s})`},$("drops"));el("path",{d:"M0 -11C6 -3 8 2 7 6C5 12 -5 12 -7 6C-8 2 -6 -3 0 -11Z",fill:"#1d0a12","fill-opacity":.35,transform:"translate(2 3)"},g);el("path",{d:"M0 -11C6 -3 8 2 7 6C5 12 -5 12 -7 6C-8 2 -6 -3 0 -11Z",fill:"#ffd9a8","fill-opacity":.4,stroke:"#ffe9cf","stroke-opacity":.75,"stroke-width":1.500},g);el("circle",{cx:-2.500,cy:3,r:2.4,fill:"#fff"},g)}
const bpm=()=>100+Math.round(val.pace*15);
const KN={sun:[150,380,1],tide:[340,402,1],pace:[222,524,0],pluck:[458,524,0]};
const feel=()=>{if(rig){rig.set(val.sun,val.tide);rig.pace(bpm())}};
/* the slices: rind, pith, flesh, and how many segments */
const FRUIT={sun:["#f58a1f","#a94a10","#fff0cc","#ffa62b","#ffd27a",10],tide:["#4fa83a","#23602a","#f2fbd2","#9bd444","#d9f59a",9],pace:["#e8a81c","#8a5210","#fff3b0","#ffd034","#fff3a0",5],pluck:["#e0387c","#8d164f","#ffd9e6","#fff7f4","#fff",0]};
const wedge=(n,r0,r1,pad)=>Array.from({length:n},(_,i)=>{const a=i/n*TAU+pad,b=(i+1)/n*TAU-pad;return`M${xy(r0,(a+b)/2)}L${xy(r1,a)}A${r1} ${r1} 0 0 1 ${xy(r1,b)}Z`}).join("");
const turn={};
for(const id in KN){const g=$(id),[x,y,big]=KN[id],[rind,dark,pith,flesh,pale,n]=FRUIT[id],R=big?74:35,S=$("sockets");
  /* a polished hollow in the husk, with a lit lower lip */
  el("circle",{cx:x+1,cy:y+4,r:R+(big?20:16),fill:"#d08a50"},S);el("circle",{cx:x,cy:y,r:R+(big?20:16),fill:"url(#socket)"},S);
  el("circle",{cx:x,cy:y,r:big?92:53,fill:"transparent"},g);
  {let d="";for(let i=0;i<=10;i++){const a=(-135+27*i)*Math.PI/180,q=R+(big?8:6);d+=`M${xy(q,a)}L${xy(q+(i%5?big?5:4:big?9:7),a)}`}el("path",{d,transform:`translate(${x} ${y})`,stroke:"#ffe9c9","stroke-width":big?4:3,"stroke-linecap":"round"},g)}
  const at=el("g",{transform:`translate(${x} ${y})`},g);el("circle",{cy:big?7:4,r:R,fill:dark},at);el("circle",{class:"f",r:R,fill:rind},at);const p=el("g",{},at);
  if(n){const h=rng(x);let d="";for(let i=0;i<(big?40:14);i++)d+=`M${xy(R-3.5+h()*1.5,h()*TAU)}h.1`;el("path",{d,stroke:dark,"stroke-opacity":.6,"stroke-width":2.4,"stroke-linecap":"round"},p)}
  if(big){el("circle",{r:R-7,fill:pith},p);el("path",{d:wedge(n,12,R-13,.075),fill:flesh,stroke:flesh,"stroke-width":5,"stroke-linejoin":"round"},p);const h=rng(x+1);let d="";for(let i=0;i<n;i++)for(let j=0;j<5;j++){const a=(i+.24+.13*j)/n*TAU,q=26+h()*20;d+=`M${xy(q,a)}L${xy(q+7+h()*8,a)}`}el("path",{d,stroke:pale,"stroke-width":3.200,"stroke-linecap":"round",fill:"none"},p)}
  else if(n){el("circle",{r:R-4,fill:"#fff6cf"},p);el("path",{d:Array.from({length:10},(_,i)=>(i?"L":"M")+xy(i&1?15:R-5,i/10*TAU)).join("")+"Z",fill:flesh,stroke:"#c98a12","stroke-width":2.5,"stroke-linejoin":"round"},p)}
  else{el("circle",{r:R-5,fill:flesh},p);const h=rng(5);let d="";for(let i=0;i<34;i++)d+=`M${xy(9+h()*18,h()*TAU)}h.1`;el("path",{d,stroke:"#3b1230","stroke-width":2.800,"stroke-linecap":"round"},p)}
  el("circle",{r:R,fill:"url(#shine)"},at);el("path",{d:`M${xy(R-3,-1.75)}A${R-3} ${R-3} 0 0 1 ${xy(R-3,-.1)}`,fill:"none",stroke:"#fff","stroke-opacity":.6,"stroke-width":big?4:2.500,"stroke-linecap":"round"},at);
  const q=el("g",{},at),L=big?R-9:R-4,w=big?8:5.5;el("path",{d:`M${-w} 4L${-w*.55} ${-L}Q0 ${-L-w} ${w*.55} ${-L}L${w} 4Z`,fill:"#3a1030",stroke:"#fff6e0","stroke-width":big?5:3.500,"stroke-linejoin":"round","paint-order":"stroke"},q);el("circle",{r:big?13:8,fill:"#3a1030",stroke:"#fff6e0","stroke-width":big?3:2},q);el("circle",{cx:big?-4:-2,cy:big?-4:-2,r:big?3.5:2,fill:"#ffc56e"},at);
  const set=turn[id]=v=>{val[id]=v=Math.min(1,Math.max(0,v));for(const z of[p,q])z.setAttribute("transform",`rotate(${-135+270*v})`);const b=bpm();g.setAttribute("aria-valuenow",id==="pace"?b:Math.round(v*100));if(id==="pace"){g.setAttribute("aria-valuetext",b+" beats a minute");if(live)say()}if(big)tint();feel()};
  let y0,v0,x0,pid=null; /* the one finger that holds this knob; other fingers can hold the others */
  g.onpointerdown=e=>{if(pid!==null||e.button)return;pid=e.pointerId;try{g.setPointerCapture(pid)}catch(_){}y0=e.clientY;x0=e.clientX;v0=val[id]};
  g.onpointermove=e=>{if(e.pointerId===pid)set(v0+(y0-e.clientY+e.clientX-x0)/220)};
  g.onpointerup=g.onpointercancel=g.onlostpointercapture=e=>{if(e.pointerId===pid)pid=null};
  /* Safari ignores touch-action on SVG shapes, so refuse the scroll and pull-to-refresh by hand as well. */
  for(const t of["touchstart","touchmove"])g.addEventListener(t,e=>{if(e.cancelable)e.preventDefault()},{passive:false});
  g.addEventListener("wheel",e=>{e.preventDefault();set(val[id]-Math.sign(e.deltaY)*(id==="pace"?1/15:.03))},{passive:false});
  const s=id==="pace"?1/15:.03;g.onkeydown=e=>{const d={ArrowUp:s,ArrowRight:s,ArrowDown:-s,ArrowLeft:-s,PageUp:5*s,PageDown:-5*s}[e.key];
    if(d){e.preventDefault();set(val[id]+d)}else if(e.key==="Home"||e.key==="End"){e.preventDefault();set(e.key==="End"?1:0)}}}
/* sun warms and brightens the sky; tide brings up the glitter on the sea (and the ripple in the cup, in draw) */
function tint(){$("hot").style.opacity=(.12+.8*val.sun).toFixed(3);$("glow").style.opacity=(.35+.65*val.sun).toFixed(3);$("glit").style.opacity=(.25+.75*val.tide).toFixed(3)}
/* the sun follows the record: down through the build, a flare at the drop, up again in the break. The umbrella twirls at the drop. */
let mooded="";
function mood(b){const k=(b.pos+1)/b.len,down=b.sec==="build"?k:b.sec==="drop"?.7:b.sec==="break"?.7*(1-k):0,m=down.toFixed(2);
  if(m!==mooded){mooded=m;$("disc").style.transform=`translateY(calc(${m}*52*var(--s)))`}
  if(b.sec==="drop"&&b.pos===0){const g=$("glow");g.classList.remove("flare");void g.offsetWidth;g.classList.add("flare");if(!calm.matches)parasol.twirl()}}
/* where the box is, for the scene behind it */
function place(){const r=$("box").getBoundingClientRect(),s=$("scene").style;s.setProperty("--x",r.left+scrollX+"px");s.setProperty("--y",r.top+scrollY+"px");s.setProperty("--s",r.width/680+"px")}
const NOTE="C C# D Eb E F F# G Ab A Bb B".split(" ");
/* what plays now, for the panel behind the "?" */
function say(){Shell.state({live,held,seed:live?song.seed.toString(36):"",line:live?`${bpm()} BPM, ${NOTE[song.key]} major`:"",kept:"Going round this bit. Hold again to let it drift on."})}
/* ---------- playing ---------- */
function load(seed){song=Song(seed>>>0);nb=0;st=0;bar=null;held=false;document.body.classList.remove("held");turn.pace((song.bpm-100)/15);if(rig)rig.warm(song.bar(0),true);try{history.replaceState(null,"","#"+song.seed.toString(36))}catch(e){}say()}
const fresh=()=>crypto.getRandomValues(new Uint32Array(1))[0];
/* held: go round the eight bars we are in */
const after=n=>held&&(n+1)%8===0?n-7:n+1;
/* Notes are booked on the audio clock, so a late tick never moves one. The ticks come from a worker: a hidden page's own timer
   drops to once a second and, after five minutes, once a minute. Hidden, notes are also booked further ahead. */
function pump(){if(!live||ctx.state!=="running")return;const ahead=document.hidden?1.6:.16;
  if(nextT<ctx.currentTime)nextT=ctx.currentTime+.05;
  while(nextT<ctx.currentTime+ahead){if(st===0){bar=song.bar(nb);nb=after(nb);const s=song,n=nb;setTimeout(()=>{if(s===song)rig.warm(s.bar(n))},60)}const len=15/bpm();rig.step(bar,st,nextT,val.pluck,song.swing);
    q.push({t:nextT,i:st,bar});if(q.length>64)q.shift();nextT+=len;st=(st+1)%16}}
let clock;try{clock=new Worker("/boxes/tropical/clock.js");clock.onmessage=pump}catch(e){}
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
if(MS){try{MS.metadata=new MediaMetadata({title:"Tropical forever",artist:"BeatScript",artwork:[192,512].map(n=>({src:`/boxes/tropical/icons/icon-${n}.png`,sizes:`${n}x${n}`,type:"image/png"}))})}catch(e){}
  const on=(a,f)=>{try{MS.setActionHandler(a,f)}catch(e){}};
  on("play",()=>power(true));on("pause",()=>power(false));on("stop",()=>power(false));on("nexttrack",()=>{if(!live)power(true);load(fresh())})}
function engine(){if(ctx)return;ctx=new(window.AudioContext||webkitAudioContext)();
  /* Rig() plays into ctx.destination. Give it a gain in front of the real one, so switching off also silences what is already booked. */
  bus=ctx.createGain();bus.connect(ctx.destination);Object.defineProperty(ctx,"destination",{value:bus});
  ctx.onstatechange=()=>{if(ctx.state==="interrupted")broke=true;else if(ctx.state==="running"){broke=false;pump()}};rig=Rig(ctx);feel()}
function power(on){
  if(on===live)return;live=on;parked=false;document.body.classList.toggle("live",on);$("sw").setAttribute("aria-checked",on);if(MS)MS.playbackState=on?"playing":"paused";
  clearTimeout(off);
  if(on){try{if(navigator.audioSession)navigator.audioSession.type="playback"}catch(e){}
    engine();wake();if(!song){const h=parseInt(location.hash.slice(1),36);load(h>0&&h<=4294967295?h:fresh())}
    /* start after anything booked before the last switch-off, and open the gate there */
    nextT=Math.max(nextT,ctx.currentTime+.06);q=[];bus.gain.cancelScheduledValues(0);bus.gain.setValueAtTime(1,nextT-.005);
    if(clock)clock.postMessage(1);clearInterval(timer);timer=setInterval(pump,30);pump();if(!raf)raf=requestAnimationFrame(draw);Shell.sound(ctx,()=>live)}
  else{if(clock)clock.postMessage(0);clearInterval(timer);const t=ctx.currentTime;bus.gain.cancelScheduledValues(0);bus.gain.setTargetAtTime(0,t,.05);idle.pause();
    q=[];off=setTimeout(()=>{if(!live)ctx.suspend()},Math.max(0,nextT-t)*1000+1300);leds.forEach((l,i)=>{l.setAttribute("class","led");shown[i]=""});for(const m of moves)m.cancel();seen=null;parasol.rest()}
  say()}
const calm=matchMedia("(prefers-reduced-motion:reduce)"),shown=Array(16).fill("");let seen=null,moves=[];
function draw(){raf=0;if(!live)return;const now=ctx.currentTime-(ctx.outputLatency||0);let c;while(q.length&&q[0].t<=now)c=q.shift();
  if(c){for(let i=0;i<16;i++){const k=i===c.i?(c.bar.kick&&i%4===0?" ac":" on"):c.bar.ev[i].some(e=>e[4]&&e[4]<=val.pluck||e[0]==="flute")?" n":"";if(k!==shown[i])leds[i].setAttribute("class","led"+(shown[i]=k))}
    if(c.bar!==seen)mood(seen=c.bar);if(c.bar.kick&&c.i%4===0&&!calm.matches)kick(now-c.t)}
  parasol.frame();raf=requestAnimationFrame(draw)}
/* The drink ripples and the lantern swells with each kick. Started once a beat and then left to the compositor: nothing to do per frame. */
function kick(late){if(!$("halo").animate)return;for(const m of moves)m.cancel();const a=.3+.7*val.tide,go=(id,k,d)=>{const m=$(id).animate(k,{duration:d,easing:"cubic-bezier(.1,.6,.4,1)"});m.currentTime=Math.max(0,late*1000);return m};
  moves=[go("ripple",[{transform:"scale(.3)",opacity:0},{transform:"scale(.5)",opacity:a,offset:.14},{transform:"scale(1.02)",opacity:0}],1000),go("halo",[{opacity:1},{opacity:.6}],560)]}
/* the flower: tap = new song, hold = stay */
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
place();{const o=new ResizeObserver(place);for(const e of[$("box"),$("note"),document.body])o.observe(e)}addEventListener("resize",place);
Embed.ready({knobs:turn,stop:()=>power(false)});
if(!Embed.on&&"serviceWorker"in navigator&&isSecureContext)navigator.serviceWorker.register("/boxes/tropical/sw.js",{updateViaCache:"none"}).catch(()=>{});
