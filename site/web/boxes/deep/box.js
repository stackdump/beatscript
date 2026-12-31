"use strict";
/* Deep forever. ../shell/shell.js is loaded first (Shell). */
const $=i=>document.getElementById(i),NS="http://www.w3.org/2000/svg";
/* ---------- music: a seed decides everything. bar(n) is a pure function of the seed and n, forever ---------- */
const rng=a=>()=>{a=a+0x6D2B79F5|0;let t=Math.imul(a^a>>>15,1|a);t=t+Math.imul(t^t>>>7,61|t)^t;return((t^t>>>14)>>>0)/4294967296};
/* Everything below is written by hand; the seed only chooses. Nothing is picked note by note.
   VAMPS: the root of the chord in each of four bars, in semitones above home. Every chord is minor, as when one sampled chord is
   played up and down a keyboard. */
const VAMPS=[[0,0,5,5],[0,5,0,5],[0,0,10,10],[0,0,3,3],[0,0,7,7],[0,3,5,3],[0,10,5,7],[0,5,3,10],[0,0,3,5],[0,0,5,7],[0,5,7,5],[0,3,10,5]];
/* the same minor chord held five ways, in semitones above its root: 7th, 9th, 9th with the 9 next to the 3, 11th, open 11th */
const SHAPES=[[7,10,12,15],[3,7,10,14],[10,14,15,19],[3,10,14,17],[10,15,17,19]];
/* STABS: two bars of [step,length,level]; off the beat, hardly ever on it. DUBS: one filtered chord every two bars, left to the echo. */
const STABS=[[[[2,1,.8],[7,2,1],[10,3,.85]],[[2,1,.8],[7,2,1],[13,2,.8]]],[[[3,2,1],[10,4,.9]],[[3,2,1],[10,2,.9],[13,2,.7]]],[[[2,1,.9],[6,1,.7],[11,3,1]],[[2,1,.9],[6,1,.7],[9,1,.75],[14,2,.9]]],
 [[[3,1,.8],[6,2,1],[14,2,.8]],[[3,1,.8],[6,2,1],[11,2,.85]]],[[[2,2,1],[5,1,.7],[10,2,.95],[13,1,.7]],[[2,2,1],[5,1,.7],[10,3,.95]]],[[[1,2,.8],[6,3,1],[13,2,.75]],[[1,2,.8],[6,3,1],[11,1,.7],[14,1,.8]]],[[[2,1,.85],[5,3,1],[14,1,.7]],[[2,1,.85],[5,3,1],[11,2,.85]]]];
const DUBS=[[[[10,3]],[]],[[],[[3,3]]],[[[6,3]],[]],[[],[[11,3]]],[[[15,1]],[]]];
/* BASSES: two bars of [step,length,semitones above the chord's root]. Never on a kick: it answers the kick. */
const BASSES=[[[[2,1.8,0],[7,.8,0],[10,1.7,7],[13,1.6,10]],[[2,1.8,0],[7,.8,0],[10,1.7,12],[14,1.6,10]]],[[[3,.8,0],[6,1.8,0],[11,.8,12],[14,1.6,0]],[[3,.8,0],[6,1.8,0],[10,.8,7],[11,.8,10],[14,1.6,0]]],
 [[[2,.8,0],[3,.9,0],[9,.8,-2],[10,1.8,0]],[[2,.8,0],[3,.9,0],[9,.8,-2],[10,1.8,0],[14,.8,3],[15,.8,5]]],[[[2,1.8,0],[6,1.7,0],[11,.8,10],[14,1.6,7]],[[2,1.8,0],[6,1.7,0],[11,.8,10],[14,1.6,12]]],
 [[[1,.8,0],[2,1.8,0],[11,.8,0],[13,2.4,3]],[[1,.8,0],[2,1.8,0],[10,1.7,10],[13,2.4,7]]],[[[3,.9,0],[7,.8,12],[9,.8,10],[11,.9,7]],[[3,.9,0],[7,.8,12],[9,.8,10],[14,1.6,0]]],[[[2,1.8,0],[5,.8,0],[10,1.8,0],[15,.8,-2]],[[2,1.8,0],[5,.8,0],[10,1.8,3],[13,.8,5],[14,1.6,7]]]];
/* MOTIFS: a few notes, [step,length,semitones above home], and the note the second time ends on */
const MOTIFS=[[[6,1,7],[9,1,5],[11,3,3],0],[[10,1,0],[11,1,3],[14,2,7],5],[[7,2,10],[13,3,7],5],[[3,1,12],[6,1,10],[9,3,7],5],[[5,1,0],[6,1,0],[11,2,3],[14,2,0],-2],[[11,1,7],[13,1,10],[14,2,12],7],
 [[2,1,5],[5,1,3],[7,3,0],-2],[[9,2,3],[13,3,5],0],[[6,2,12],[14,2,10],5],[[7,1,0],[9,1,0],[10,3,-2],-5],[[3,1,7],[7,1,7],[10,3,5],0],[[2,2,10],[9,1,7],[11,3,5],0]];
/* drums: levels 0 to 9 for each sixteenth */
const HATS=["4206420642064226","5013501350135023","3406340634063426","4025402540254035"],SHAKES=["3172317231723174","2153215321532154","4162316241623164"];
const RIMS=[[[3,.9],[7,.5],[10,.9],[15,.4]],[[6,.9],[9,.45],[14,.8]],[[3,.8],[6,.9],[11,.6]],[[7,.9],[10,.6],[13,.5]]];
const CONGAS=[[[6,0],[7,1],[14,2],[15,1]],[[2,1],[5,0],[11,1],[14,0]],[[3,2],[6,1],[10,0],[13,1]]];
/* The record, in blocks of eight bars. k kick, c clap, h closed hats and shaker, o open hat, p rim and congas, b bass, e chords,
   d dub chord, m motif, s soft held chord, r a second, brighter shaker. Then how open the filter is, at its start and its end. */
const FIRST=[["open","kchobe",.5,.6],["groove","kchobep",.58,.68],["groove","kchobepm",.68,.74],["groove","kchobepmd",.72,.82],["dip","khped",.6,.8],["groove","kchobepd",.76,.84],["full","kchobepmds",.84,.92],["full","kchobepmds",.92,.86],
 ["break","eds",.72,.46],["break","edsmh",.44,.86],["return","kchobepmdsr",.94,1],["full","kchobepmdr",1,.86]];
const FORM=[["blend","khoped",.5,.62],["groove","kchobep",.6,.7],["groove","kchobepm",.7,.78],["full","kchobepmds",.8,.9],["dip","khped",.62,.8],["groove","kchobepmd",.78,.86],["full","kchobepmds",.86,.94],["break","eds",.72,.46],
 ["break","edsmh",.44,.86],["return","kchobepmdsr",.94,1],["full","kchobepmdsr",1,.92],["groove","kchobepd",.9,.7]];
const OK=[0,2,3,5,7,10]; /* what may sound over a minor chord: its 7th, 9th and 11th */
function where(n){const trip=n/96|0,p=n%96,block=p>>3,[sec,lay,o0,o1]=(trip?FORM:FIRST)[block];return{trip,block,pos:p%8,sec,lay,open:o0+(o1-o0)*(p%8)/8,to:o0+(o1-o0)*(p%8+1)/8}}
function Song(seed){
  const R=rng(seed),of=(q,l)=>l[q()*l.length|0],key=R()*12|0,bpm=119+(R()*5|0),swing=+(.13+R()*.09).toFixed(3),hat=of(R,HATS),shk=of(R,SHAKES),rim=of(R,RIMS),cga=of(R,CONGAS);
  const sub=(...k)=>{let h=seed|0;for(const x of k)h=Math.imul(h^x+0x51ED,0x9E3779B1)^h>>>13;return rng(h)};
  const home=64+((key-64)%12+12)%12,low=r=>31+((key+r-31)%12+12)%12;
  /* one shape for every chord, moved in parallel, or the nearest shape each time; always around the middle of the piano */
  const place=(r,sh)=>{const root=(key+r)%12,v=SHAPES[sh];let b=48+root;while(b+v[0]<55)b+=12;while(b+v[0]>66)b-=12;return v.map(x=>x+b)};
  const memo={},trip=c=>memo[c]||(memo[c]=(()=>{
    const q=sub(1,c),vamp=of(q,VAMPS),sh=1+(q()*4|0),glide=q()<.5,voi=[];let was=place(0,sh);
    for(const r of vamp){let best=null;const near=l=>{for(const s of l)for(const o of[-12,0]){const v=place(r,s).map(x=>x+o);if(v[0]<53)continue;const c=v.reduce((a,m,i)=>a+Math.abs(m-was[i]),0);if(!best||c<best.c)best={c,v}}};near(glide?[1,2,3,4,0]:[sh]);voi.push(was=best.v)}
    /* the motif: twice in eight bars, or four times where the chords allow it; always over a chord it belongs to */
    const fits=(m,p)=>[m[m.length-1],...m.slice(0,-1).map(x=>x[2])].every(d=>OK.includes(((d-vamp[p])%12+12)%12)),ways=[];MOTIFS.forEach((m,i)=>{for(let p=0;p<4;p++)if(fits(m,p))ways.push([i,p,p<2&&fits(m,p+2)])});
    const four=ways.filter(w=>w[2]),[mi,at,twice]=four.length&&q()<.6?of(q,four):of(q,ways);
    return{vamp,voi,stab:of(q,STABS),bas:of(q,BASSES),dub:of(q,DUBS),motif:MOTIFS[mi],home:home+(MOTIFS[mi].slice(0,-1).reduce((a,x)=>a+x[2],0)/(MOTIFS[mi].length-1)+home<72?12:0),at,twice,voice:q()<.62?"ep":"org",tone:q()<.5?"bell":"mute"}})());
  function bar(n){
    const w=where(n),T=trip(w.trip),q=sub(2,n),{sec,pos,lay}=w,b4=pos%4,b2=pos%2,has=l=>lay.includes(l),ev=Array.from({length:16},()=>[]),last=pos===7,turn=last&&(w.block&1)===1;
    /* a note: step, instrument, pitch or pitches, length, level, and how many ms late it is played */
    const add=(s,i,m,d,v,late)=>{ev[s].push([i,m,d,+Math.min(1,v).toFixed(3),+(late||0).toFixed(1)])},feel=(a,b)=>a+q()*(b-a);
    const next=where(n+1),brk=sec==="break",calm=sec==="open"||sec==="blend"||sec==="dip",lift=sec==="return",gone=!next.lay.includes("k"); /* gone: the drums stop after this bar */
    const kick=has("k"),v4=T.voi[b4],root=low(T.vamp[b4]);
    /* drums */
    if(kick)for(let s=0;s<16;s+=4)if(!(turn&&s===12&&!gone))add(s,"kick",0,1,s?.96:1);
    if(has("c")){for(const s of[4,12])add(s,"clap",0,1,calm?.85:1,feel(4,9));add(b2?15:9,"snap",0,1,.16*feel(.8,1.1),feel(0,5))}
    if(has("o")&&(sec!=="open"||pos>=4))for(const s of[2,6,10,14])add(s,"open",0,turn&&s===14?2:1,(calm?.72:.9)*feel(.93,1.04));
    if(has("h"))for(let s=0;s<16;s++){if(brk&&pos<4&&s%2)continue;const h=+hat[s],k=+shk[s];if(h&&!brk)add(s,"hat",0,1,h/7*feel(.82,1.1)*(calm?.8:1),feel(0,3));if(k)add(s,"shk",0,1,k/7*feel(.85,1.1)*(brk?.6:calm?.75:1),feel(0,5))}
    if(has("r"))for(const s of[0,2,4,6,8,10,12,14])add(s,"tick",0,1,(s%4===2?.9:.5)*feel(.9,1.08),feel(0,3));
    if(has("p")){for(const[s,v]of rim)if(!(last&&s>11))add(s,"rim",0,1,v*(calm?.8:.95)*feel(.88,1.06),feel(0,6));if(sec!=="groove"||w.block>1)for(const[s,h]of cga)if(!(last&&s>(turn?10:11)))add(s,"conga",h,1,(s%4?.75:.55)*feel(.8,1.08),feel(0,8))}
    /* small fills: a hand on the congas every eight bars, one more clap every sixteen. Never a roll. */
    if(last&&has("p"))for(const[s,h]of turn?[[11,1],[13,2],[14,0],[15,1]]:[[13,1],[15,0]])add(s,"conga",h,1,.7+.02*s-.2,feel(0,6));if(turn&&has("c")&&!gone)add(15,"clap",0,1,.42,feel(0,6));
    /* chords: the same two bars all record long. In the last bar before a break the last one is thrown into the echo. */
    const cv=calm?.86:lift?1:brk?.92:.94;if(has("e"))T.stab[b2].forEach(([s,d,v],i,l)=>{if(brk&&pos>5&&w.lay.includes("m")&&i&&last)return;add(s,T.voice,v4,brk?d*1.5:d,v*cv*feel(.95,1.03),feel(0,5))});
    if(has("d"))for(const[s,d]of T.dub[b2])add(s,"dub",v4,d,(brk?1:.85)*feel(.95,1.03),feel(0,4));
    if(has("s")&&(b4===0||T.vamp[b4]!==T.vamp[b4-1])){let k=1;while(b4+k<4&&T.vamp[b4+k]===T.vamp[b4])k++;add(0,"pad",v4,16*k,brk?1:.6)}
    /* bass: a riff in two bars, moved with the chord; it rests at the end of a sixteen to let the kick back in */
    if(has("b"))T.bas[b2].forEach(([s,d,k])=>{if(turn&&s>11)return;add(s,"bass",root+k,d,(sec==="open"&&pos<4?.88:1)*(k===0?1:.88)*feel(.97,1.02),feel(0,2))});
    /* the motif, and its other ending the second time round */
    if(has("m")&&(b4===T.at||T.twice&&b4===T.at+2)){const m=T.motif,alt=T.twice?b4===T.at+2:pos>3;m.slice(0,-1).forEach(([s,d,k],i,l)=>add(s,T.tone,T.home+(alt&&i===l.length-1?m[m.length-1]:k),d,(i?.86:1)*(brk?.95:lift?1:.85),feel(0,5)))}
    /* seams: a breath of noise into the return, a soft wash where the drums come back */
    if(brk&&pos===6&&where(n+2).lay.includes("k"))add(0,"air",0,32,1);if(pos===0&&n&&(lift||brk&&where(n-1).sec!=="break"))add(0,"wash",0,16,lift?1:.6);
    return{n,...w,ev,root:T.vamp[b4],kick,thrown:last&&gone}}
  return{seed,bpm,key,swing,home,bar,where,trip}}
/* ---------- sound ---------- */
/* Chords and motif notes are worked out once, as sums of dying partials, then played from memory: one chord is one sound, so a phone has
   little to do. No recordings anywhere. [ratio, level, seconds to fall by 1/e] */
const BODY={
 /* electric piano: a tine with a little bark in the second partial, and a bell that is gone at once */
 ep:{len:1.5,p:[[1,1,.62],[2,.34,.3],[3,.13,.16],[4,.07,.1],[5.02,.04,.07],[7.13,.07,.045],[14.2,.02,.02]],hit:[.05,.004,1200],low:.45,wide:.0007,roll:.004},
 /* organ: drawbars, and the short knock of the third one */
 org:{len:1.2,p:[[1,1,1.1],[2,.62,1],[3,.16,.9],[3,.42,.09],[4,.2,.8],[6,.07,.6],[8,.05,.5]],hit:[.035,.003,1800],low:.1,wide:.0011,roll:0},
 bell:{len:1.4,p:[[1,1,.42],[2.004,.22,.3],[3.01,.16,.12],[5.43,.12,.07],[8.6,.03,.03]],hit:[0,.004,1500],low:.3,wide:.0008,roll:0},
 mute:{len:.8,p:[[1,1,.16],[2,.45,.08],[3,.2,.05],[4,.08,.035],[7.1,.05,.02]],hit:[.12,.005,1100],low:.3,wide:.0006,roll:0},
 cga:{len:.4,p:[[1,1,.09],[1.6,.3,.04],[2.2,.18,.028]],hit:[.4,.006,1700],low:0,wide:.001,roll:0}};
const hz=m=>440*Math.pow(2,(m-69)/12);
/* adds one note to a two-channel sound; the channels are a hair apart in tune and strike, so it has width */
function strike(sr,b,f,out,at,r){for(let c=0;c<2;c++){const d=out[c],n=d.length;
    for(const[k,a,tau]of b.p){const w=2*Math.PI*f*k*(1+(c?1:-1)*b.wide)/sr;if(w>2.2)continue;const T=tau*Math.pow(330/f,b.low),N=Math.min(n-at,sr*T*7|0),g=Math.exp(-1/(sr*T)),m=2*g*Math.cos(w),h=c?.9:0;let y1=-a*Math.sin(w-h)/g,y2=-a*Math.sin(2*w-h)/g/g;
      for(let i=0;i<N;i++){const y=m*y1-g*g*y2;d[at+i]+=i<90?y*i/90:y;y2=y1;y1=y}}
    const[a,tau,cut]=b.hit,q=1-Math.exp(-2*Math.PI*cut/sr);let z=0;if(a)for(let i=0;i<sr*tau*7;i++){z+=q*(r()*2-1-z);d[at+i]+=a*6*z*Math.exp(-i/(sr*tau))*Math.min(1,i/40)}}}
/* the dub chord starts as saws, two a note and side, read from one table; the filter in Rig() does the rest */
let TABLE;function saw(sr,f,out,r){if(!TABLE){TABLE=new Float32Array(2049);for(let i=0;i<2049;i++){let y=0;for(let k=1;k<=16;k++)y+=Math.sin(2*Math.PI*k*i/2048)/k*(1-k/18);TABLE[i]=y*.6}}
  for(let c=0;c<2;c++){const d=out[c],n=d.length;for(const cents of c?[-7,6]:[-6,7]){const w=f*Math.pow(2,cents/1200)*2048/sr;let p=r()*2048;for(let i=0;i<n;i++){const j=p|0;d[i]+=(TABLE[j]+(TABLE[j+1]-TABLE[j])*(p-j))*Math.exp(-i/(sr*.3));p+=w;if(p>=2048)p-=2048}}}}
function even(x,sr){let e=0;const n=sr*.12|0,t=x[0].length,dn=sr*.05|0;for(const d of x){for(let i=0;i<n;i++)e+=d[i]*d[i];for(let i=0;i<dn;i++)d[t-1-i]*=i/dn}const k=.5/Math.sqrt(e/n/2+1e-9);for(const d of x)for(let i=0;i<t;i++)d[i]*=k} /* everything equally loud over its first eighth of a second */
function Rig(ctx){
  const sr=ctx.sampleRate,G=(v,to)=>{const g=ctx.createGain();g.gain.value=v;if(to)g.connect(to);return g},F=(type,hz,q,to,gain)=>{const f=ctx.createBiquadFilter();f.type=type;f.frequency.value=hz;f.Q.value=q;if(gain!==undefined)f.gain.value=gain;if(to)f.connect(to);return f};
  const curve=(n,f)=>{const s=ctx.createWaveShaper(),c=new Float32Array(2049);for(let i=0;i<2049;i++)c[i]=f((i/1024-1)*n);s.curve=c;return s},pan=(p,to)=>{if(!ctx.createStereoPanner)return to;const n=ctx.createStereoPanner();n.pan.value=p;n.connect(to);return n};
  /* out: a slow glue, then a soft ceiling that cannot pass .95 */
  const ceil=curve(1.5,x=>{const a=Math.abs(x);return Math.sign(x)*(a<.6?a:.6+.33*Math.tanh((a-.6)/.33))});ceil.connect(ctx.destination);
  const pre=G(1/1.5,ceil),glue=ctx.createDynamicsCompressor();glue.threshold.value=-14;glue.knee.value=10;glue.ratio.value=2;glue.attack.value=.02;glue.release.value=.22;const trim=G(.7,pre);glue.connect(trim);
  const mix=G(1,glue),drums=G(1,mix),tops=F("lowpass",9000,.3,drums); /* tops: hats, claps, rim, congas; they go under with the depth knob too */
  /* music: depth = two filters over all of it, chords and echo alike; the dip keeps the low middle clear */
  const tilt=F("highshelf",800,0,mix,0),lp2=F("lowpass",9000,.6,tilt),lp1=F("lowpass",9000,.6,lp2),dip=F("peaking",330,.8,lp1,-3.5),low=G(1,mix),warm=curve(1,x=>Math.tanh(1.6*x)/1.6);warm.connect(low);const bassLp=F("lowpass",420,.7,warm);
  const duck=G(1,dip),soft=G(1,dip),air=G(1,lp1);
  /* the echo goes from side to side, three sixteenths at a time, darker each time, and wavers like tape; it breathes with the kick */
  const nr=rng(7),irl=sr*2.6|0,ir=ctx.createBuffer(2,irl,sr);for(let c=0;c<2;c++){const d=ir.getChannelData(c);let y=0;for(let i=0;i<irl;i++){const t=i/irl,x=(nr()*2-1)*Math.pow(1-t,3)*Math.min(1,i/(sr*.02)),a=.6-.45*t;y+=a*(x-y);d[i]=y}}
  const wet=G(.3,air),rev=ctx.createConvolver();rev.buffer=ir;rev.connect(wet);const rin=F("highpass",380,.4,rev);
  const echo=G(.4,air),dL=ctx.createDelay(1.5),dR=ctx.createDelay(1.5),fL=G(.45),fR=G(.45),dark=F("lowpass",2400,.4,dL),thin=F("highpass",330,.4,dark),toL=pan(-.85,echo),toR=pan(.85,echo);dL.connect(fL);fL.connect(dR);dR.connect(fR);fR.connect(thin);dL.connect(toL);dR.connect(toR);echo.connect(G(.35,rin));
  const lfo=(f,a,to)=>{const o=ctx.createOscillator(),g=G(a,to);o.frequency.value=f;o.connect(g);o.start();return g};lfo(.31,.0011,dL.delayTime);lfo(.23,.0013,dR.delayTime);
  const throwIn=G(1,thin),send=(from,r,d)=>{from.connect(G(r,rin));if(d)from.connect(G(d,throwIn))};
  /* chords: one filter that opens and shuts with the record, and a slow tremolo from side to side, as on a stage piano */
  const chd=G(1,duck),tl=pan(-.45,chd),tr=pan(.45,chd),chL=G(.8,tl),chR=G(.8,tr),split=ctx.createChannelSplitter(2);split.connect(chL,0);split.connect(chR,1);{const l=lfo(1.02,.2,chL.gain),r=G(-1,chR.gain);l.connect(r)}
  const stabHp=F("highpass",170,.5,split),stabLp=F("lowpass",1500,.9,stabHp);send(chd,.22,.3);
  const dub=G(1,soft);send(dub,.35,.75);const mot=G(1,soft),mP=pan(.3,mot);send(mot,.4,.5);
  const padG=G(1,duck),padLp=F("lowpass",700,.5,padG),pL=pan(-.7,padLp),pR=pan(.7,padLp);send(padG,.4);
  const cl=G(1,tops);send(cl,.1);const rimP=pan(-.35,tops),cgL=pan(-.5,tops),cgR=pan(.45,tops),shkP=pan(.4,tops),hatP=pan(-.22,tops);send(rimP,.14,.12);send(cgL,.14);
  const nb=ctx.createBuffer(2,sr*2,sr);for(const c of[0,1]){const d=nb.getChannelData(c),o=nb.getChannelData(0);for(let i=0;i<d.length;i++)d[i]=c?o[i]*.68+(nr()*2-1)*.73:nr()*2-1}
  /* a worn record, very quietly: a little rumble-free hiss and a few ticks, made here */
  {const n=sr*3.7|0,b=ctx.createBuffer(2,n,sr);for(const c of[0,1]){const d=b.getChannelData(c);let y=0;for(let i=0;i<n;i++){y+=.35*(nr()*2-1-y);d[i]=y*.05}for(let k=0;k<26;k++){const at=nr()*(n-400)|0,a=(.12+.5*nr()*nr())*(nr()<.5?-1:1),t=6+nr()*20;for(let i=0;i<300;i++)d[at+i]+=a*Math.exp(-i/t)*Math.cos(i*.35)}for(let i=0;i<800;i++){const k=i/800;d[i]=d[i]*k+d[n-800+i]*(1-k)}}
   const s=ctx.createBufferSource();s.buffer=b;s.loop=true;s.loopEnd=(n-800)/sr;s.connect(G(.05,tops));s.start()}
  const noise=(t,type,hz,q,v,at,len,to,off)=>{const s=ctx.createBufferSource(),f=ctx.createBiquadFilter(),g=G(0,to);s.buffer=nb;s.loop=true;f.type=type;f.frequency.value=hz;f.Q.value=q;s.connect(f);f.connect(g);
    g.gain.setValueAtTime(0,t);g.gain.linearRampToValueAtTime(v,t+at);g.gain.exponentialRampToValueAtTime(.0006,t+at+len);s.start(t,off===undefined?(t*7.3)%1.5:off);s.stop(t+at+len+.02);return{f,g,s}};
  /* sounds from memory. A chord is made one note at a time, so that a slow phone never stops for a whole one; the last 24 are kept. */
  const shelf=new Map(),name=(k,m)=>k+m,begin=(k,m)=>{const b=BODY[k],n=sr*(b?b.len:1.1)|0;return{k,l:[].concat(m),i:0,x:[new Float32Array(n),new Float32Array(n)],r:rng([].concat(m)[0])}};
  const work=j=>{const b=BODY[j.k],f=hz(j.l[j.i]);if(b)strike(sr,b,f,j.x,j.i*b.roll*sr|0,j.r);else saw(sr,f,j.x,j.r);if(++j.i<j.l.length)return false;even(j.x,sr);const o=ctx.createBuffer(2,j.x[0].length,sr);o.getChannelData(0).set(j.x[0]);o.getChannelData(1).set(j.x[1]);j.buf=o;j.x=null;return true};
  const body=(k,m)=>{const id=name(k,m);let j=shelf.get(id);if(!j)shelf.set(id,j=begin(k,m));else{shelf.delete(id);shelf.set(id,j)}while(!j.buf)work(j);if(shelf.size>24)shelf.delete(shelf.keys().next().value);return j.buf};
  const play=(k,m,t,v,to,L,rel)=>{const s=ctx.createBufferSource(),g=G(v,to);s.buffer=body(k,m);s.connect(g);s.start(t);if(L){g.gain.setValueAtTime(v,t+L);g.gain.setTargetAtTime(0,t+L,rel);s.stop(t+L+rel*7)}return g};
  let depthV=.6,hazeV=.4,step16=.124,open=.6;
  const set=(t,tc)=>{const x=depthV;for(const f of[lp1,lp2])f.frequency.setTargetAtTime(270*Math.pow(67,Math.pow(x,.85)),t,tc);tops.frequency.setTargetAtTime(800*Math.pow(24,Math.pow(x,.7)),t,tc);bassLp.frequency.setTargetAtTime(150+x*760,t,tc);
    const h=hazeV;tilt.gain.setTargetAtTime((x-.6)*20,t,tc);for(const f of[stabLp,padLp])f.detune.setTargetAtTime((x-.6)*3600,t,tc);wet.gain.setTargetAtTime(.03+Math.pow(h,1.5)*1.9,t,tc);echo.gain.setTargetAtTime(.03+Math.pow(h,.8)*1.6,t,tc);for(const f of[fL,fR])f.gain.setTargetAtTime(.22+h*.58,t,tc)};
  set(0,.001);
  const curves={},ease=lo=>{const k=lo.toFixed(2);if(!curves[k]){const c=curves[k]=new Float32Array(33);for(let i=0;i<33;i++){const x=i/32;c[i]=+k+(1-k)*x*x*(3-2*x)}}return curves[k]};
  const chord=(k,lv)=>(t,m,d,v)=>play(k,m,t,lv*v,stabLp,step16*(d+.6),k==="org"?.09:.18);
  const V={
   kick(t,m,d,v){const o=ctx.createOscillator(),g=G(0,drums);o.connect(g);o.frequency.setValueAtTime(118,t);o.frequency.exponentialRampToValueAtTime(47,t+.07);g.gain.setValueAtTime(0,t);g.gain.linearRampToValueAtTime(.58*v,t+.003);g.gain.setTargetAtTime(0,t+.075,.075);o.start(t);o.stop(t+.6);
     noise(t,"bandpass",1900,.6,.11*v,.001,.012,drums,.2);
     for(const[g,k]of[[duck,.36],[air,.4],[soft,.25],[low,.45]]){const lo=1-k*v;g.gain.cancelScheduledValues(t);g.gain.setValueAtTime(1,t);g.gain.linearRampToValueAtTime(lo,t+.012);g.gain.setValueCurveAtTime(ease(lo),t+.03,step16*2.6)}},
   clap(t,m,d,v){for(const o of[0,.012,.024])noise(t+o,"bandpass",1500,.8,1.05*v,.001,o>.02?.14:.012,cl)},
   snap(t,m,d,v){noise(t,"bandpass",1900,1.6,.8*v,.001,.05,cl,.1)},
   open(t,m,d,v){noise(t,"highpass",7000,.5,.3*v,.003,.13*d+.03,tops)},
   hat(t,m,d,v){noise(t,"highpass",7800,.6,.27*v,.001,.035,hatP)},
   shk(t,m,d,v){noise(t,"bandpass",4700,.8,.4*v,.014,.05,shkP)},
   tick(t,m,d,v){noise(t,"bandpass",9000,1.2,.24*v,.001,.06,tops)},
   rim(t,m,d,v){const o=ctx.createOscillator(),g=G(0,rimP);o.type="triangle";o.frequency.setValueAtTime(1720,t);o.frequency.exponentialRampToValueAtTime(1480,t+.02);o.connect(g);g.gain.setValueAtTime(0,t);g.gain.linearRampToValueAtTime(.2*v,t+.001);g.gain.exponentialRampToValueAtTime(.0006,t+.045);o.start(t);o.stop(t+.06)},
   conga(t,m,d,v){play("cga",[57,62,68][m],t,.12*v,m===2?cgR:cgL)},
   bass(t,m,d,v){const L=step16*d,f=hz(m);for(const[type,a,to]of[["sine",.245,low],["sawtooth",.3,bassLp]]){const o=ctx.createOscillator(),g=G(0,to);o.type=type;o.frequency.value=f;o.connect(g);g.gain.setValueAtTime(0,t);g.gain.linearRampToValueAtTime(a*v,t+.009);g.gain.setTargetAtTime(a*v*.72,t+.03,.12);g.gain.setTargetAtTime(0,t+L,.028);o.start(t);o.stop(t+L+.22)}},
   ep:chord("ep",.4),org:chord("org",.32),
   /* the filter snaps shut after each dub chord; how far it opens drifts over sixteen bars */
   dub(t,m,d,v){const f=F("lowpass",300,3.2,dub),c=(320+1500*open)*Math.pow(8,depthV-.6);f.frequency.setValueAtTime(c*.5,t);f.frequency.linearRampToValueAtTime(c*1.5,t+.012);f.frequency.setTargetAtTime(c*.35,t+.02,.11);play("dub",m,t,.32*v,f,step16*d,.09)},
   bell(t,m,d,v){play("bell",m,t,.15*v,mP)},
   mute(t,m,d,v){play("mute",m,t,.19*v,mP)},
   pad(t,m,d,v){const L=step16*d;m.forEach((n,i)=>{const o=ctx.createOscillator(),g=G(0,i&1?pL:pR);o.type="triangle";o.frequency.value=hz(n);o.detune.value=i&1?6:-6;o.connect(g);g.gain.setValueAtTime(0,t);g.gain.linearRampToValueAtTime(.045*v,t+Math.min(.7,L*.4));g.gain.setTargetAtTime(0,t+L-.25,.14);o.start(t);o.stop(t+L+.6)})},
   air(t,m,d,v){const L=step16*d,x=noise(t,"bandpass",400,.6,.0001,.01,L,cl,0);x.g.gain.cancelScheduledValues(t);x.g.gain.setValueAtTime(.0006,t);x.g.gain.exponentialRampToValueAtTime(.06*v,t+L*.94);x.g.gain.linearRampToValueAtTime(0,t+L);x.f.frequency.setValueAtTime(400,t);x.f.frequency.exponentialRampToValueAtTime(3200,t+L)},
   wash(t,m,d,v){noise(t,"highpass",5200,.4,.07*v,.006,1.8,cl)}};
  /* what follows the record: set at every bar line, so a skip or a held loop can never leave one behind */
  const shape=(b,t)=>{const L=16*step16,go=(p,a,z)=>{p.cancelScheduledValues(t);p.setValueAtTime(a,t);if(z!==a)p.exponentialRampToValueAtTime(z,t+L)},slow=n=>1+.22*Math.sin(n*Math.PI/8),c=o=>330*Math.pow(13,o);
    open=b.open*slow(b.n);go(stabLp.frequency,c(b.open)*slow(b.n),c(b.to)*slow(b.n+1));go(padLp.frequency,300+900*b.open,300+900*b.to);throwIn.gain.cancelScheduledValues(t);throwIn.gain.setTargetAtTime(b.thrown?1.8:b.sec==="break"?1.35:1,t,.05)};
  let jobs=[],busy=false;const next=()=>{let j;while((j=jobs[0])&&j.buf)jobs.shift();if(!j){busy=false;return}work(j);setTimeout(next,4)};
  return{only(k){for(const[n,x]of[["drums",drums],["bass",low],["other",tilt]])if(n!==k)x.disconnect()}, /* one part alone, for measuring */
   set(d,h){depthV=d;hazeV=h;set(ctx.currentTime,.02)},
   pace(b){step16=15/b;for(const d of[dL,dR])d.delayTime.setTargetAtTime(45/b,ctx.currentTime,.05)},
   /* work out a bar's sounds before it is due, one note at a time; what the first step needs at once */
   warm(b,first){b.ev.forEach((l,s)=>{for(const[i,m]of l){const k=i==="conga"?"cga":i;if(k!=="dub"&&!BODY[k])continue;const n=k==="cga"?[57,62,68][m]:m,id=name(k,n);if(first&&s<1)body(k,n);else if(!shelf.has(id)){const j=begin(k,n);shelf.set(id,j);jobs.push(j)}}});if(!busy&&jobs.length){busy=true;setTimeout(next,0)}},
   step(b,i,t,swing){const u=i&1?t+step16*swing:t;if(!i)shape(b,t);for(const[ins,m,d,v,late]of b.ev[i])V[ins](u+late/1000,m,d,v)}}}
/* ---------- the box ---------- */
let ctx,bus,rig,song,bar,st=0,nb=0,nextT=0,timer,live=false,held=false,q=[],raf=0,beat=-9;
const val={depth:.6,haze:.4,pace:.5,swing:.5};
const el=(n,a,p)=>{const e=document.createElementNS(NS,n);for(const k in a)e.setAttribute(k,a[k]);p.append(e);return e};
/* sixteen fangs out of the lower jaw, no two neighbours alike */
const FANG=[30,40,28,46,34,42,30,48,36,44,30,47,33,42,29,38],leds=FANG.map((h,i)=>{const t=.075+i/15*.85,u=1-t,x=u*u*58+2*u*t*340+t*t*622,y=u*u*352+2*u*t*488+t*t*352,a=Math.atan2(2*u*136-2*t*136,564)*180/Math.PI;return el("path",{class:"led",d:`M-13 1Q-9 ${-h*.55} ${i&1?3:-3} ${-h}Q9 ${-h*.5} 13 1Z`,transform:`translate(${x.toFixed(1)} ${y.toFixed(1)}) rotate(${(a*.95).toFixed(1)})`},$("leds"))});
for(let i=0;i<9;i++){const a=(-62+i*15.5)*Math.PI/180;if(i!==4)el("circle",{cx:340+Math.sin(a)*246,cy:308-Math.cos(a)*190,r:4.2},$("rivets"))}
{const r=rng(5);for(let i=0;i<11;i++){const s=5+r()*13|0,b=document.createElement("i");b.style.cssText=`left:${(3+i*9+r()*5).toFixed(1)}%;width:${s}px;height:${s}px;animation-duration:${(16+r()*18).toFixed(1)}s;animation-delay:-${(r()*30).toFixed(1)}s`;document.querySelector(".water").append(b)}}
const bpm=()=>118+Math.round(val.pace*6);
const KN={depth:[186,226,1],haze:[494,226,1],pace:[172,484,0],swing:[508,484,0]};
const feel=()=>{if(rig){rig.set(val.depth,val.haze);rig.pace(bpm())}};
const loose=()=>val.swing/3; /* the late sixteenth: 0 is straight, a third of a step is a triplet */
const turn={};
for(const id in KN){const g=$(id),[x,y,big]=KN[id],R=big?72:33;
  el("circle",{cx:x,cy:y,r:big?92:52,fill:"transparent"},g);el("circle",{cx:x,cy:y+(big?7:4),r:R,fill:"#121a42","fill-opacity":.7},g);
  el("circle",{class:"f",cx:x,cy:y,r:R,fill:"url(#brass)"},g);
  if(big)for(let i=0;i<8;i++){const a=(22.5+45*i)*Math.PI/180;el("circle",{cx:x+Math.sin(a)*63.500,cy:y-Math.cos(a)*63.500,r:4.6,fill:"#8d5c1d",stroke:"#f8dc98","stroke-width":1.4},g)}
  el("circle",{cx:x,cy:y,r:big?54:26,fill:big?"url(#glass)":"#f6e8c8",stroke:"#6d4413","stroke-width":big?4:2.500},g);
  for(let i=0;i<=10;i++){const a=(-135+27*i)*Math.PI/180,r1=big?48:23,r0=r1-(big?i%5?7:11:i%5?3.500:6);el("path",{d:`M${(x+Math.sin(a)*r0).toFixed(1)} ${(y-Math.cos(a)*r0).toFixed(1)}L${(x+Math.sin(a)*r1).toFixed(1)} ${(y-Math.cos(a)*r1).toFixed(1)}`,stroke:big?"#f4d083":"#43204f","stroke-width":big?3:2,"stroke-linecap":"round"},g)}
  const p=el("g",{},g);
  if(big){el("circle",{cx:x,cy:y,r:27,fill:"#ffb547"},p);el("circle",{cx:x,cy:y,r:27,fill:"none",stroke:"#e8843c","stroke-width":4},p);el("path",{d:`M${x-7} ${y+12}L${x-4} ${y-38}Q${x} ${y-46} ${x+4} ${y-38}L${x+7} ${y+12}Q${x} ${y+20} ${x-7} ${y+12}Z`,fill:"#fff0c4",stroke:"#2a1636","stroke-width":4,"stroke-linejoin":"round"},p);el("path",{d:`M${x-34} ${y-24}a42 42 0 0 1 20 -16`,fill:"none",stroke:"#cfe6ff","stroke-opacity":.6,"stroke-width":6,"stroke-linecap":"round"},g)}
  else{el("path",{d:`M${x-3.500} ${y+5}L${x} ${y-20}L${x+3.500} ${y+5}Z`,fill:"#c2402a",stroke:"#c2402a","stroke-width":2.500,"stroke-linejoin":"round"},p);el("circle",{cx:x,cy:y,r:5.500,fill:"#43204f"},p)}
  const set=turn[id]=v=>{val[id]=v=Math.min(1,Math.max(0,v));p.setAttribute("transform",`rotate(${-135+270*v} ${x} ${y})`);const b=bpm();g.setAttribute("aria-valuenow",id==="pace"?b:Math.round(v*100));if(id==="pace"){g.setAttribute("aria-valuetext",b+" beats a minute");if(live)say()}feel()};
  let y0,v0,x0,pid=null; /* the one finger that holds this knob; other fingers can hold the others */
  g.onpointerdown=e=>{if(pid!==null||e.button)return;pid=e.pointerId;try{g.setPointerCapture(pid)}catch(_){}y0=e.clientY;x0=e.clientX;v0=val[id]};
  g.onpointermove=e=>{if(e.pointerId===pid)set(v0+(y0-e.clientY+e.clientX-x0)/220)};
  g.onpointerup=g.onpointercancel=g.onlostpointercapture=e=>{if(e.pointerId===pid)pid=null};
  /* Safari ignores touch-action on SVG shapes, so refuse the scroll and pull-to-refresh by hand as well. */
  for(const t of["touchstart","touchmove"])g.addEventListener(t,e=>{if(e.cancelable)e.preventDefault()},{passive:false});
  const s=id==="pace"?1/6:.03;g.addEventListener("wheel",e=>{e.preventDefault();set(val[id]-Math.sign(e.deltaY)*s)},{passive:false});
  g.onkeydown=e=>{const d={ArrowUp:s,ArrowRight:s,ArrowDown:-s,ArrowLeft:-s,PageUp:5*s,PageDown:-5*s}[e.key];
    if(d){e.preventDefault();set(val[id]+d)}else if(e.key==="Home"||e.key==="End"){e.preventDefault();set(e.key==="End"?1:0)}}}
const NOTE="C C# D Eb E F F# G Ab A Bb B".split(" ");
/* what plays now, for the panel behind the "?" */
function say(){Shell.state({live,held,seed:live?song.seed.toString(36):"",line:live?`${bpm()} BPM, ${NOTE[song.key]} minor`:"",kept:"Staying down here. Hold again to drift on."})}
/* ---------- playing ---------- */
function load(seed){song=Song(seed>>>0);nb=0;st=0;bar=null;held=false;document.body.classList.remove("held");turn.pace((song.bpm-118)/6);turn.swing(song.swing*3);if(rig)rig.warm(song.bar(0),true);try{history.replaceState(null,"","#"+song.seed.toString(36))}catch(e){}say()}
const fresh=()=>crypto.getRandomValues(new Uint32Array(1))[0];
/* held: go round the eight bars we are in */
const after=n=>held&&(n+1)%8===0?n-7:n+1;
/* Notes are booked on the audio clock, so a late tick never moves one. The ticks come from a worker: a hidden page's own timer
   drops to once a second and, after five minutes, once a minute. Hidden, notes are also booked further ahead. */
function pump(){if(!live||ctx.state!=="running")return;const ahead=document.hidden?1.6:.16;
  if(nextT<ctx.currentTime)nextT=ctx.currentTime+.05;
  while(nextT<ctx.currentTime+ahead){if(st===0){bar=song.bar(nb);nb=after(nb);const s=song,n=nb;setTimeout(()=>{if(s===song)rig.warm(s.bar(n))},60)}const len=15/bpm();rig.step(bar,st,nextT,loose());
    q.push({t:nextT,i:st,bar});if(q.length>64)q.shift();nextT+=len;st=(st+1)%16}}
let clock;try{clock=new Worker("/boxes/deep/clock.js");clock.onmessage=pump}catch(e){}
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
if(MS){try{MS.metadata=new MediaMetadata({title:"Deep forever",artist:"BeatScript",artwork:[192,512].map(n=>({src:`/boxes/deep/icons/icon-${n}.png`,sizes:`${n}x${n}`,type:"image/png"}))})}catch(e){}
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
    q=[];off=setTimeout(()=>{if(!live)ctx.suspend()},Math.max(0,nextT-t)*1000+1300);leds.forEach(l=>l.setAttribute("class","led"));$("halo").style.opacity=0}
  say()}
const calm=matchMedia("(prefers-reduced-motion:reduce)"),tune=["ep","org","dub","bell","mute"];
function draw(){raf=0;if(!live)return;const now=ctx.currentTime-(ctx.outputLatency||0);let c;while(q.length&&q[0].t<=now)c=q.shift();
  if(c){leds.forEach((l,i)=>l.setAttribute("class","led"+(i===c.i?(c.bar.kick&&i%4===0?" ac":" on"):c.bar.ev[i].some(e=>tune.includes(e[0]))?" n":"")));if(c.bar.kick&&c.i%4===0)beat=c.t}
  /* the lamp breathes with the kick, and slowly by itself when there is none */
  $("halo").style.opacity=calm.matches?.6:(now-beat<.8?.35+.65*Math.exp(-(now-beat)*5.500):.45+.15*Math.sin(now*1.6)).toFixed(3);raf=requestAnimationFrame(draw)}
/* the hatch: tap = new song, hold = stay */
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
Embed.ready({knobs:turn,stop:()=>power(false)});
if(!Embed.on&&"serviceWorker"in navigator&&isSecureContext)navigator.serviceWorker.register("/boxes/deep/sw.js",{updateViaCache:"none"}).catch(()=>{});
