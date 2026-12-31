"use strict";
/* DNB forever. ../shell/shell.js is loaded first (Shell). */
const $=i=>document.getElementById(i),NS="http://www.w3.org/2000/svg";
/* ---------- music: a seed decides everything. bar(n) is a pure function of the seed and n, forever ---------- */
const rng=a=>()=>{a=a+0x6D2B79F5|0;let t=Math.imul(a^a>>>15,1|a);t=t+Math.imul(t^t>>>7,61|t)^t;return((t^t>>>14)>>>0)/4294967296};
/* Everything below is written by hand; the seed only chooses. Nothing is picked note by note.
   Chords last two bars, four to a phrase: [semitones above home, shape]. Shapes are semitones above the chord's own root. */
const SHAPES={m9:[3,7,10,14],m11:[3,10,14,17],m7:[3,7,10,12],M9:[4,7,11,14],s9:[5,7,10,14]};
const VAMPS={
 liquid:[[[0,"m9"],[8,"M9"],[3,"M9"],[10,"s9"]],[[0,"m9"],[5,"m9"],[8,"M9"],[7,"m7"]],[[8,"M9"],[10,"s9"],[0,"m9"],[0,"m11"]],[[5,"m9"],[7,"m7"],[0,"m9"],[0,"m11"]],[[0,"m9"],[3,"M9"],[5,"m9"],[8,"M9"]],[[8,"M9"],[7,"m7"],[5,"m9"],[0,"m9"]]],
 roller:[[[0,"m9"],[0,"m9"],[8,"M9"],[7,"m7"]],[[0,"m11"],[0,"m11"],[5,"m9"],[5,"m9"]],[[0,"m7"],[0,"m7"],[1,"M9"],[0,"m7"]],[[0,"m9"],[0,"m9"],[3,"M9"],[10,"s9"]],[[0,"m11"],[0,"m9"],[8,"M9"],[8,"M9"]]]};
/* HOOKS: a call, an answer, the call again and an ending, two bars each: [step,length,semitones above home] */
const HOOKS={
 liquid:[[[[0,3,7],[3,3,10],[6,6,12],[16,3,10],[19,3,7],[22,8,5]],[[0,3,3],[3,3,5],[6,10,7]],[[0,3,3],[3,3,5],[6,3,3],[10,12,0]]],
  [[[2,2,12],[6,2,10],[10,6,7],[18,2,12],[22,2,10],[26,5,15]],[[2,2,12],[6,2,10],[10,14,7]],[[2,2,10],[6,2,7],[10,3,5],[14,14,3]]],
  [[[0,4,0],[6,4,3],[12,8,7],[24,6,5]],[[0,4,3],[6,4,5],[12,14,10]],[[0,4,7],[6,4,5],[12,14,3]]],
  [[[4,2,15],[7,2,12],[10,8,10]],[[4,2,12],[7,2,10],[10,8,7],[22,6,5]],[[4,2,10],[7,2,7],[10,16,5]]],
  [[[0,2,7],[3,2,7],[6,2,10],[10,6,7],[19,2,5],[22,6,3]],[[0,2,7],[3,2,7],[6,2,10],[10,14,12]],[[0,2,5],[3,2,5],[6,2,7],[10,14,3]]],
  [[[6,2,12],[8,2,14],[10,10,15]],[[6,2,15],[8,2,14],[10,10,10]],[[6,2,12],[8,2,10],[10,14,7]]],
  [[[0,6,12],[8,3,10],[12,12,7]],[[0,6,10],[8,3,7],[12,12,5]],[[0,6,7],[8,3,5],[12,14,0]]]],
 roller:[[[[0,2,0],[14,2,3],[16,8,0]],[[0,2,0],[14,2,-2],[16,8,-5]],[[0,2,0],[14,2,5],[16,10,3]]],
  [[[6,2,7],[10,2,5],[13,8,3]],[[6,2,7],[10,2,5],[13,10,0]],[[6,2,3],[10,2,5],[13,10,7]]],
  [[[3,2,12],[6,2,12],[11,6,10]],[[3,2,12],[6,2,12],[11,10,7]],[[3,2,10],[6,2,7],[11,12,5]]],
  [[[8,2,0],[11,2,3],[14,8,7]],[[8,2,0],[11,2,3],[14,8,5]],[[8,2,3],[11,2,0],[14,10,-2]]]]};
/* BASSES: a call and a response, two bars each: [step,length,degree,voice]. Degrees sit on the chord's root and take its own third and
   seventh. Voice 0 is the clean sub, 1 the reese opening slowly, 2 a short bark, 3 the reese closing. Long notes against the fast drums. */
const BASSES={
 liquid:[[[[0,5,0,1],[6,3,0,0],[10,5,7,0],[18,3,0,0],[22,5,0,1],[28,3,10,0]],[[0,5,0,1],[6,3,0,0],[11,4,12,3],[16,3,10,0],[20,3,7,0],[24,6,0,1]]],
  [[[0,9,0,1],[10,3,0,0],[14,8,0,3],[26,5,7,0]],[[0,9,0,1],[10,3,0,0],[14,5,3,0],[20,3,7,0],[24,7,12,3]]],
  [[[0,3,0,0],[3,6,0,1],[11,4,7,0],[16,3,0,0],[19,6,0,1],[27,4,-2,0]],[[0,3,0,0],[3,6,0,1],[11,4,12,0],[16,3,10,0],[19,9,7,3]]],
  [[[0,7,0,1],[8,2,0,0],[11,6,0,3],[22,3,-2,0],[26,5,0,0]],[[0,7,0,1],[8,2,0,0],[11,6,7,0],[18,5,3,0],[24,7,0,3]]]],
 roller:[[[[0,7,0,1],[10,2,0,2],[13,2,3,2],[16,4,0,0],[22,2,0,0],[26,5,-2,1]],[[0,3,0,0],[6,2,0,0],[10,2,12,2],[13,3,0,2],[18,2,0,2],[21,2,0,2],[24,7,0,3]]],
  [[[0,10,0,1],[11,2,0,2],[14,2,0,2],[16,7,-2,1],[26,4,0,0]],[[0,2,0,2],[3,2,0,2],[6,5,0,3],[14,2,3,2],[16,5,0,0],[22,2,7,2],[25,6,0,3]]],
  [[[0,2,0,2],[3,5,0,1],[10,2,0,0],[13,3,0,0],[16,2,0,2],[19,5,0,1],[27,3,3,0]],[[0,2,0,2],[3,5,0,3],[10,2,-2,2],[13,3,0,2],[16,14,0,1]]],
  [[[0,5,0,3],[6,2,0,0],[8,2,0,0],[11,2,0,2],[14,6,-2,1],[22,2,0,0],[24,2,0,0]],[[0,5,0,3],[6,2,0,0],[8,2,0,0],[11,4,7,2],[16,3,3,2],[20,3,0,2],[24,7,-2,1]]]]};
const STABS=[[[6,2,1],[14,1,.7]],[[3,2,.9],[11,2,1]],[[2,1,.8],[8,3,1]],[[6,3,1]],[[11,1,.8],[14,2,1]]];
/* drums, two bars, levels 0 to 9 a sixteenth. The snare is always on 2 and 4. k: 9 is the step, less is what a rolling break adds.
   g: ghost snares. The step has kicks a beat and a half apart, never one on every beat. */
const GROOVES=[
 {k:["9000000000900000","9000000000900400"],g:["0000000502000002","0000000502000043"]},
 {k:["9004000000900000","9000000500900000"],g:["0020000503000004","0000003002000305"]},
 {k:["9000000500900000","9000005000900500"],g:["0030000003000203","0020000304000030"]},
 {k:["9000000000090000","9050000000900000"],g:["0000000504000204","0000002050000035"]},
 {k:["9050000000900000","9000000004090000"],g:["0000003052000003","0030000502000044"]}];
const HATS=["7254726372547263","6373527363735273","8052715280527152","7353625473536254"],SHAKES=["3152416331524163","2415361524153615","4132514241325142"];
const RIMS=[[[3,.8],[6,.6],[11,.9]],[[7,.8],[14,.7]],[[2,.6],[9,.9],[15,.6]],[[6,.9],[13,.5]]];
/* The record, in blocks of eight bars. d drums, t only the light tops, b bass, r the reese in it, p pad, e chord stabs, m hook,
   x a ride on top. Then how open the pad is, at the block's start and end. The first record starts at block 1; every later one starts
   at block 0, where the last record's drums and bass are still playing. */
const FORM=[["mix","dbp",.3,.5],["intro","dbpm",.5,.65],["build","pmv",.5,1],
 ["drop","dbrp",.6,.65],["drop","dbrpem",.65,.75],["drop","dbrpex",.65,.7],["drop","dbrpemx",.75,.9],
 ["break","pm",.7,.45],["break","pmet",.45,.8],["build","pmev",.6,1],
 ["second","dbrpx",.65,.7],["second","dbrpemx",.7,.85],["second","dbrpex",.7,.75],["second","dbrpemx",.8,.95]],LONG=FORM.length*8;
function where(n){const g=n+8,trip=g/LONG|0,p=g%LONG,block=p>>3,[sec,lay,o0,o1]=FORM[block];return{trip,block,pos:p%8,sec,lay,open:o0+(o1-o0)*(p%8)/8,to:o0+(o1-o0)*(p%8+1)/8}}
function Song(seed){
  const R=rng(seed),of=(q,l)=>l[q()*l.length|0],key0=R()*12|0,bpm=172+(R()*5|0),swing=+(.07+R()*.08).toFixed(3);
  const sub=(...k)=>{let h=seed|0;for(const x of k)h=Math.imul(h^x+0x51ED,0x9E3779B1)^h>>>13;return rng(h)};
  const low=r=>29+((r-29)%12+12)%12,pc=x=>(x%12+12)%12;
  /* every turn-over of a shape near the middle of the piano; the next chord takes the one that moves least */
  const ways=(key,[r,s])=>{const l=[];let v=SHAPES[s].map(x=>key+r+x);for(let i=0;i<4;i++){for(let o=36;o<84;o+=12){const w=v.map(x=>x+o);if(w[0]>=54&&w[3]<=78)l.push(w)}v=[...v.slice(1),v[0]+12]}return l};
  /* a held hook note may not rub a semitone above a note of the chord */
  const rub=(k,[r,s])=>{const c=[0,...SHAPES[s]].map(x=>pc(r+x));return!c.includes(pc(k))&&c.some(x=>pc(k-x)===1)};
  const fits=(h,V)=>[h[0],h[1],h[0],h[2]].every((c,i)=>c.every(([,d,k])=>d<3||!rub(k,V[i])));
  const memo={},trip=c=>memo[c]||(memo[c]=(()=>{
    const q=sub(1,c),P=c?trip(c-1):null,style=(P?q()<.3?P.style==="roller":P.style!=="roller":q()<.5)?"liquid":"roller",key=P?(P.key+of(q,[0,5,7]))%12:key0,vamp=of(q,VAMPS[style]);
    const voi=[];let was=[60,63,67,70];for(const h of vamp){let best=null;for(const v of ways(key,h)){const d=v.reduce((a,m,i)=>a+Math.abs(m-was[i]),0);if(!best||d<best.d)best={d,v}}voi.push(was=best.v)}
    /* the first chord of a blend belongs to both records: the old one's home chord */
    const from=P?P.key-key:0,pivot=P?ways(key,[pc(from),"m7"]).sort((a,b)=>Math.abs(a[0]-voi[0][0])-Math.abs(b[0]-voi[0][0]))[0]:voi[0];
    const two=l=>{const a=q()*l.length|0;return[l[a],l[(a+1+(q()*(l.length-1)|0))%l.length]]},hooks=HOOKS[style].filter(h=>fits(h,vamp));
    return{style,key,vamp,voi,pivot,hook:of(q,hooks),basses:two(BASSES[style]),grooves:two(GROOVES),hats:two(HATS),shake:of(q,SHAKES),rim:of(q,RIMS),stab:two(STABS),kit:q()*3|0,
      home:64+pc(key-64)+(style==="roller"?0:0),voice:style==="liquid"?of(q,["piano","piano","bell","pluck"]):of(q,["bell","pluck"])}})());
  function bar(n){
    const w=where(n),T=trip(w.trip),q=sub(2,n),{sec,pos,lay,block}=w,b2=pos&1,b4=pos&3,has=l=>lay.includes(l),ev=Array.from({length:16},()=>[]),last=pos===7,turn=last&&(block===4||block===6||block===11||block===13||block===1);
    const drop=sec==="drop"||sec==="second",two=sec==="second"?1:0,mix=sec==="mix",old=mix?trip(w.trip-1):null;
    /* a note: step, instrument, pitch or pitches, length, level, how many ms late, and how far the roll knob has to be up for it */
    const add=(s,i,m,d,v,late,tier)=>{if(v>.02)ev[s].push([i,m,d,+Math.min(1,v).toFixed(3),+(late||0).toFixed(1),tier||0])},feel=(a,b)=>a+q()*(b-a);
    const D=mix?old:T,G=D.grooves[mix?1:two],H=D.hats[mix?1:two],lv=drop?1:mix?.92:.8;
    /* ---- drums ---- */
    if(has("d")){
      [...G.k[b2]].forEach((c,s)=>{if(!+c||turn&&s>9)return;add(s,"kick",D.kit,1,(c==="9"?s?.95:1:.62)*(drop?1:.92),0,c==="9"?0:.5)});
      for(const s of[4,12])add(s,"snare",D.kit,1,lv*(s===4?1:.97)*feel(.96,1.02),feel(0,2));
      /* ghosts: leaning on some, letting some go, as a hand does */
      [...G.g[b2]].forEach((c,s)=>{if(!+c||last&&s>12)return;const x=+c;if(q()<.12&&x<4)return;add(s,"ghost",of(q,[.96,1,1.05]),1,x/9*lv*feel(.8,1.15),feel(0,7),x>4?.12:x>2?.36:.55)});
      for(let s=0;s<16;s++){const h=+H[s];if(h&&s!==4&&s!==12)add(s,"hat",of(q,[.97,1,1.04]),1,h/8*lv*feel(.8,1.1),feel(0,4),s&1?.3:0);const k=+T.shake[s];if(k&&(drop||pos>3))add(s,"shk",1,1,k/7*lv*feel(.8,1.1),feel(0,5),s&1?.72:.55)}
      add(b2?6:14,"open",1,1,.62*lv*feel(.9,1.05),feel(0,3),.2);
      if(has("x"))for(let s=0;s<16;s+=2)add(s,"ride",1,1,(s%4?.75:.5)*feel(.9,1.08),feel(0,3),.25);
      if(drop&&b4!==3)for(const[s,v]of T.rim)add(s,"rim",1,1,v*.7*feel(.8,1.1),feel(0,6),.7);
      /* what the last bars of a phrase do: a drag every four bars, a run into the next block every eight */
      if(b4===3&&!last){add(14,"ghost",1,1,.5*lv,0,.4);add(15,"ghost",1.04,1,.62*lv,0,.4)}
      if(last)for(const[s,v,l]of turn?[[10,.7,0],[11,.45,0],[13,.55,0],[14,.72,0],[15,.8,0],[15,.6,43]]:[[13,.42,0],[14,.6,0],[15,.45,0],[15,.55,43]])add(s,s===10?"snare":"ghost",s===10?D.kit:1+(s-13)*.03,1,v*lv,l,l?.55:.15);
      /* right up, a second break rolls along under the first, tuned higher, with drags between its strokes */
      if(!last){const O=T.grooves[two?0:1];[...O.g[b2]].forEach((c,s)=>{if(+c&&!+G.g[b2][s])add(s,"ghost",1.22,1,(.3+c*.06)*lv*feel(.85,1.1),feel(0,5),.74)});for(const[s,v]of b2?[[6,.4],[7,.5],[10,.42]]:[[2,.4],[9,.5]])add(s,"ghost",1.12,1,v*lv,43,.88)}}
    if(has("t"))for(let s=0;s<16;s++){const h=+T.hats[0][s];if(h&&(pos>3||!(s&1)))add(s,"hat",1,1,h/9*.6*feel(.85,1.1)*(.6+pos*.06),feel(0,4),s&1?.3:0);if(pos>3&&(s===4||s===12))add(s,"rim",1,1,.8)}
    if(mix&&pos>3)for(let s=0;s<16;s+=2)add(s,"ride",1,1,.4*(pos-2)/5*feel(.9,1.05),0,.1);
    /* a build: the kick goes, the snare comes closer and closer, then a beat of nothing but echo */
    if(has("v")){const S=pos<4?[4,12]:pos<6?[0,4,8,12]:pos<7?[0,2,4,6,8,10,12,14]:[0,1,2,3,4,5,6,7,8,9,10,11];
      S.forEach((s,i)=>add(s,pos<4?"snare":"roll",T.kit,1,pos<4?.72:(.3+.06*(pos-4)*2+(pos===7?i*.03:0))*(s%4?.8:1)));
      if(pos<7)for(let s=0;s<16;s++){const h=+T.hats[0][s];if(h)add(s,"hat",1,1,h/9*(.55+pos*.05)*feel(.85,1.1),feel(0,4),s&1?.3:0)}
      if(pos<4)[...T.grooves[0].g[b2]].forEach((c,s)=>+c&&add(s,"ghost",1,1,c/9*.8*feel(.8,1.1),feel(0,6),.3));
      if(pos===4)add(0,"rise",0,60,1)}
    /* ---- chords: two bars each ---- */
    const at=pos>>1,H4=T.vamp[at],v4=mix?T.pivot:T.voi[at];
    if(has("p")){if(mix?pos===0||pos===4:!b2){const same=mix;add(0,"pad",v4,same?64:last-pos<0?32:32,(drop?T.style==="liquid"?.74:.78:sec==="break"?1:.85)*(mix&&pos<4?.6:1))}}
    if(has("e")&&!(last&&has("v")))T.stab[two].forEach(([s,d,v])=>add(s,"ep",v4,d,v*(T.style==="liquid"?1:.75)*(drop?.85:1)*feel(.94,1.03),feel(0,5)));
    /* ---- bass: call, response. It rests where a build leaves the floor. ---- */
    if(has("b")&&!(sec==="intro"&&pos<2&&!w.trip)){const B=(mix?old:T),riff=B.basses[mix?1:two],cell=riff[at&1],root=mix?low(old.key):low(T.key+H4[0]),third=mix?3:SHAPES[H4[1]][0]===4?4:H4[1]==="s9"?5:3,sev=!mix&&H4[1]==="M9"?11:10,deg=k=>k===3?third:k===10?sev:k===-2?sev-12:k;
      for(const[s0,d,k,voice]of cell){const s=s0-b2*16;if(s<0||s>15||turn&&s>11)continue;if(mix&&pos>5&&s>3)continue;let m=root+deg(k);if(m<28)m+=12;add(s,"bass",m,last&&s+d>16?16-s:d,(k===0?1:.92)*(drop?1:.86)*feel(.98,1.01),0,0);const e=ev[s][ev[s].length-1];e[6]=has("r")?voice:voice===2?0:voice?4:0}}
    /* ---- the hook ---- */
    if(has("m")&&!(sec==="intro"&&pos<4&&T.style==="roller")&&!(has("v")&&pos>5)){const c=T.hook[[0,1,0,2][at]];for(const[s0,d,k]of c){const s=s0-b2*16;if(s<0||s>15)continue;add(s,T.voice,T.home+k+(T.home+k<67?12:0),d,(sec==="break"?.95:drop?T.style==="liquid"?.95:1:.8)*feel(.93,1.03),feel(0,6))}}
    /* ---- seams ---- */
    if(pos===0&&(block===3||block===10)){add(0,"crash",1,1,1);add(0,"fall",0,16,1)}else if(pos===0&&n&&(block===1||block===5||block===7||block===12))add(0,"crash",1,1,.55);
    return{n,...w,ev,root:mix?0:H4[0],kick:ev.some(l=>l.some(e=>e[0]==="kick")),style:mix?old.style:T.style,thrown:last&&(has("v")||turn),two}}
  return{seed,bpm,key:key0,swing,bar,where,trip,style:trip(0).style}}
/* ---------- sound ---------- */
/* Every drum is worked out once from tones and noise when the box is switched on, and every struck note once when it is first needed;
   then they play from memory, so a phone has little to do at this speed. No recordings anywhere. [ratio, level, seconds to fall by 1/e] */
const BODY={
 piano:{len:1.9,p:[[1,1,.7],[2.002,.5,.5],[3.006,.26,.34],[4.013,.16,.24],[5.02,.09,.16],[6.04,.06,.1],[8.09,.03,.06]],hit:[.07,.004,2600],low:.5,wide:.0009,roll:0},
 bell:{len:1.8,p:[[1,1,.6],[2.001,.18,.4],[2.76,.22,.26],[5.4,.13,.12],[8.93,.05,.05]],hit:[0,.004,1500],low:.35,wide:.0011,roll:0},
 pluck:{len:1,p:[[1,1,.2],[2,.55,.13],[3,.34,.09],[4,.2,.06],[5,.13,.045],[7,.07,.03]],hit:[.08,.004,3000],low:.3,wide:.0013,roll:0},
 ep:{len:1.2,p:[[1,1,.5],[2,.34,.26],[3,.13,.14],[4,.07,.09],[5.02,.04,.06],[7.13,.07,.04]],hit:[.05,.004,1200],low:.45,wide:.0009,roll:.003}};
const hz=m=>440*Math.pow(2,(m-69)/12);
/* adds one note to a two-channel sound; the channels are a hair apart in tune and strike, so it has width */
function strike(sr,b,f,out,at,r){for(let c=0;c<2;c++){const d=out[c],n=d.length;
    for(const[k,a,tau]of b.p){const w=2*Math.PI*f*k*(1+(c?1:-1)*b.wide)/sr;if(w>2.2)continue;const T=tau*Math.pow(330/f,b.low),N=Math.min(n-at,sr*T*7|0),g=Math.exp(-1/(sr*T)),m=2*g*Math.cos(w),h=c?.9:0;let y1=-a*Math.sin(w-h)/g,y2=-a*Math.sin(2*w-h)/g/g;
      for(let i=0;i<N;i++){const y=m*y1-g*g*y2;d[at+i]+=i<90?y*i/90:y;y2=y1;y1=y}}
    const[a,tau,cut]=b.hit,q=1-Math.exp(-2*Math.PI*cut/sr);let z=0;if(a)for(let i=0;i<sr*tau*7;i++){z+=q*(r()*2-1-z);d[at+i]+=a*6*z*Math.exp(-i/(sr*tau))*Math.min(1,i/40)}}}
function even(x,sr){let e=0;const n=sr*.12|0,t=x[0].length,dn=sr*.05|0;for(const d of x){for(let i=0;i<n;i++)e+=d[i]*d[i];for(let i=0;i<dn;i++)d[t-1-i]*=i/dn}const k=.5/Math.sqrt(e/n/2+1e-9);for(const d of x)for(let i=0;i<t;i++)d[i]*=k} /* everything equally loud over its first eighth of a second */
/* the drums. Three kits: how deep the kick, how high and how long the snare. */
const KITS=[{k:49,s:192,l:.085,n:3100},{k:46,s:178,l:.105,n:2600},{k:52,s:212,l:.075,n:3700}];
function filt(d,sr,type,f,Q){const w=2*Math.PI*Math.min(f,sr*.45)/sr,a=Math.sin(w)/2/Q,c=Math.cos(w),b=type==="hp"?[(1+c)/2,-1-c,(1+c)/2]:type==="lp"?[(1-c)/2,1-c,(1-c)/2]:[a,0,-a],n=1+a;let x1=0,x2=0,y1=0,y2=0;
  for(let i=0;i<d.length;i++){const x=d[i],y=(b[0]*x+b[1]*x1+b[2]*x2+2*c*y1-(1-a)*y2)/n;x2=x1;x1=x;y2=y1;y1=y;d[i]=y}return d}
function drum(sr,name,kit){const K=KITS[kit]||KITS[0],r=rng(name.length*977+kit*31+name.charCodeAt(1)),N=s=>new Float32Array(sr*s|0),noise=(s,tau,at)=>{const d=N(s),a=at||.0006;for(let i=0;i<d.length;i++){const t=i/sr;d[i]=(r()*2-1)*Math.exp(-t/tau)*Math.min(1,t/a)}return d},
   sine=(s,f0,f1,ft,tau,v)=>{const d=N(s);let p=0;for(let i=0;i<d.length;i++){const t=i/sr;p+=2*Math.PI*(f1+(f0-f1)*Math.exp(-t/ft))/sr;d[i]=v*Math.sin(p)*Math.exp(-t/tau)*Math.min(1,t/.0008)}return d},
   sum=(s,...l)=>{const d=N(s);for(const[x,v]of l)for(let i=0;i<x.length&&i<d.length;i++)d[i]+=v*x[i];return d},hard=(d,k)=>{for(let i=0;i<d.length;i++)d[i]=Math.tanh(d[i]*k);return d},
   /* metal: six tones that share no octave, with noise */
   metal=(s,tau,hp,v)=>{const d=noise(s,tau),F=[3170,4210,5330,6790,8230,9710].map(f=>f*(1+r()*.02)*2*Math.PI/sr);for(let i=0;i<d.length;i++){let y=0;for(const w of F)y+=Math.sin(w*i)>0?1:-1;d[i]=.75*d[i]+v*y/6*Math.exp(-i/sr/tau)}return filt(filt(d,sr,"hp",hp,.7),sr,"hp",hp,.7)};
  let L,R;
  if(name==="kick"){const d=hard(sum(.26,[sine(.26,210,K.k,.017,.075,1.25),1],[filt(noise(.02,.003),sr,"bp",3400,.7),1.5]),1.35);for(let i=0;i<900;i++)d[d.length-1-i]*=i/900;L=R=d}
  else if(name==="snare"||name==="ghost"){const g=name==="ghost",s=g?.16:.34,f=g?K.s*1.12:K.s,q=g?.45:1; /* a shell, its second mode, wires, a crack, and the room it was struck in */
    const side=c=>{const wires=filt(filt(noise(s,K.l*(g?.42:1)),sr,"hp",g?1500:900,.6),sr,"lp",g?7500:11000,.6),crack=filt(noise(.03,.006),sr,"bp",K.n,.8),d=sum(s,[sine(s,f*1.7,f,.007,(g?.03:.062),1),g?.45:.72],[sine(s,f*2.6,f*1.78,.006,(g?.018:.034),1),.42],[wires,g?.5:.78],[crack,g?.7:1.5]);
      const room=filt(filt(noise(s,g?.05:.1,.012),sr,"lp",4200,.6),sr,"hp",350,.6);for(const[at,v]of[[.011+c*.004,.24],[.019-c*.003,.18],[.031+c*.005,.13]])for(let o=at*sr|0,i=d.length-1;i>=o;i--)d[i]+=v*d[i-o]*.7;return hard(sum(s,[d,1],[room,.42]),g?1:1.25)};
    const body=side(0),other=side(1);L=N(s);R=N(s);for(let i=0;i<L.length;i++){const m=(body[i]+other[i])/2,x=(body[i]-other[i])*.35,e=Math.min(1,(L.length-i)/700);L[i]=(m+x)*e;R[i]=(m-x)*e}}
  else if(name==="hat")L=metal(.07,.016,6800,.5),R=metal(.07,.016,6900,.5);
  else if(name==="open")L=metal(.22,.07,6200,.45),R=metal(.22,.07,6300,.45);
  else if(name==="ride")L=metal(.3,.06,5200,.9),R=metal(.3,.06,5300,.9);
  else if(name==="shk")L=filt(noise(.09,.022,.014),sr,"bp",5600,.9),R=filt(noise(.09,.022,.014),sr,"bp",5900,.9);
  else if(name==="rim")L=R=sum(.07,[sine(.07,1900,1240,.004,.012,1),.7],[sine(.07,820,640,.004,.014,1),.5],[filt(noise(.01,.002),sr,"bp",4000,.8),.8]);
  else if(name==="crash"){L=metal(1.9,.5,3600,.35);R=metal(1.9,.5,3700,.35)}
  return[L,R]}
function Rig(ctx){
  const sr=ctx.sampleRate,G=(v,to)=>{const g=ctx.createGain();g.gain.value=v;if(to)g.connect(to);return g},F=(type,hz,q,to,gain)=>{const f=ctx.createBiquadFilter();f.type=type;f.frequency.value=hz;f.Q.value=q;if(gain!==undefined)f.gain.value=gain;if(to)f.connect(to);return f};
  const curve=(n,f)=>{const s=ctx.createWaveShaper(),c=new Float32Array(2049);for(let i=0;i<2049;i++)c[i]=f((i/1024-1)*n);s.curve=c;return s},pan=(p,to)=>{if(!ctx.createStereoPanner)return to;const n=ctx.createStereoPanner();n.pan.value=p;n.connect(to);return n};
  /* out: a slow glue, then a soft ceiling that cannot pass .9 */
  const ceil=curve(2,x=>{const a=Math.abs(x);return Math.sign(x)*(a<.55?a:.55+.33*Math.tanh((a-.55)/.33))});ceil.connect(ctx.destination);
  const pre=G(.5,ceil),glue=ctx.createDynamicsCompressor();glue.threshold.value=-12;glue.knee.value=10;glue.ratio.value=2;glue.attack.value=.02;glue.release.value=.16;const trim=G(.8,pre);glue.connect(trim);
  const mix=G(.48,glue),bright=F("highshelf",3000,0,mix,4.5),drums=G(1.2,bright),tops=G(1,drums),music=G(1.75,mix),low=G(1,mix);
  /* rooms: a long one for the music, and a short crushed one for the drums, which is what makes them one break */
  const nr=rng(7),imp=(s,pw,a0,a1)=>{const n=sr*s|0,b=ctx.createBuffer(2,n,sr);for(let c=0;c<2;c++){const d=b.getChannelData(c);let y=0;for(let i=0;i<n;i++){const t=i/n,x=(nr()*2-1)*Math.pow(1-t,pw)*Math.min(1,i/(sr*.004));y+=(a0-(a0-a1)*t)*(x-y);d[i]=y}}return b};
  const air=G(1,music),wet=G(.5,air),rev=ctx.createConvolver();rev.buffer=imp(2.4,3,.65,.15);rev.connect(wet);const rin=F("highpass",360,.4,rev);
  const crushOut=G(.4,drums),crushHp=F("highpass",340,.5,crushOut),crushRoom=ctx.createConvolver();crushRoom.buffer=imp(.24,2.2,.8,.3);crushRoom.connect(crushHp);const crush=curve(2,x=>Math.tanh(3.2*x)*.5);crush.connect(crushRoom);const dryCrush=G(.35,crushHp);crush.connect(dryCrush);const crushIn=G(.5,crush);
  /* echo, from side to side, three sixteenths at a time */
  const echo=G(.5,air),dL=ctx.createDelay(1.5),dR=ctx.createDelay(1.5),fL=G(.46),fR=G(.46),dark=F("lowpass",3000,.4,dL),thin=F("highpass",380,.4,dark),toL=pan(-.8,echo),toR=pan(.8,echo);dL.connect(fL);fL.connect(dR);dR.connect(fR);fR.connect(thin);dL.connect(toL);dR.connect(toR);echo.connect(G(.3,rin));
  const lfo=(f,a,to)=>{const o=ctx.createOscillator(),g=G(a,to);o.frequency.value=f;o.connect(g);o.start();return g};
  const throwIn=G(1,thin),send=(from,r,d)=>{from.connect(G(r,rin));if(d)from.connect(G(d,throwIn))};
  const duck=G(1,music),soft=G(1,music);
  /* pads: soft saws, two a note, through one filter that opens with the record */
  const im=new Float32Array(15);for(let k=1;k<15;k++)im[k]=Math.pow(k,-1.25);const wave=ctx.createPeriodicWave(new Float32Array(15),im);
  const padG=G(1,duck),padHp=F("highpass",260,.5,padG),padLp=F("lowpass",900,.6,padHp),pL=pan(-.75,padLp),pR=pan(.75,padLp);send(padG,.45);
  const epG=G(1,duck);send(epG,.25,.4);const hookG=G(1,soft),hookHp=F("highpass",260,.5,hookG);send(hookG,.42,.42);
  /* bass: one voice that never stops, opened and shut by its notes. The clean low sine keeps the floor to itself, with a little warmth
     for small speakers; the reese is three saws a hair apart, an octave up, and has nothing below 160 Hz. */
  const lowDuck=G(1,low),subV=G(0),sub=ctx.createOscillator();sub.frequency.value=50;sub.connect(subV);sub.start();const subClean=F("lowpass",110,.5,lowDuck);subV.connect(subClean);
  const warmIn=G(2.8),warm=curve(2.2,x=>Math.tanh(1.7*x+.35)-Math.tanh(.35)),warmLp=F("lowpass",1300,.5),warmHp=F("highpass",170,.6),warmG=G(.3,lowDuck);subV.connect(warmIn);warmIn.connect(warm);warm.connect(warmLp);warmLp.connect(warmHp);warmHp.connect(warmG);
  const rDuck=G(1,low),rG=G(0,rDuck),rMid=F("peaking",1000,.7,rG,6),rHp2=F("highpass",165,.7,rMid),rHp=F("highpass",165,.7,rHp2),drive=curve(4,x=>Math.tanh(1.5*x)*.6),driveIn=G(1,drive),tone=F("lowpass",3600,.5,rHp);drive.connect(tone);const rLp=F("lowpass",400,2,driveIn),notch=F("peaking",700,1.3,rLp,-12),rV=G(0,notch);
  const saws=[[-14,-.45],[0,0],[13,.45]].map(([c,p])=>{const o=ctx.createOscillator();o.type="sawtooth";o.frequency.value=100;o.detune.value=c;o.connect(G(.33,pan(p,rV)));o.start();return o});lfo(.13,420,notch.frequency);lfo(.071,5,saws[0].detune);
  /* the kits */
  const hits={},hit=(name,kit)=>{const id=name+(name==="kick"||name==="snare"||name==="ghost"?kit:"");if(!hits[id]){const x=drum(sr,name,kit),b=ctx.createBuffer(2,x[0].length,sr);b.getChannelData(0).set(x[0]);b.getChannelData(1).set(x[1]);hits[id]=b}return hits[id]};
  let kitN=0;for(const n of["kick","snare","ghost","hat","open","ride","shk","rim","crash"])hit(n,0);
  const hatP=pan(-.18,tops),shkP=pan(.3,tops),rimP=pan(-.35,tops),rideP=pan(.15,tops);for(const x of[rimP])send(x,.2,.15);
  const play=(b,t,v,rate,...to)=>{const s=ctx.createBufferSource(),g=G(v);s.buffer=b;if(rate!==1)s.playbackRate.value=rate;s.connect(g);for(const x of to)g.connect(x);s.start(t);return{s,g}};
  const nb=ctx.createBuffer(2,sr*2,sr);for(const c of[0,1]){const d=nb.getChannelData(c);for(let i=0;i<d.length;i++)d[i]=nr()*2-1}
  /* notes from memory. A chord is made one note at a time, so that a slow phone never stops for a whole one; the last 30 are kept. */
  const shelf=new Map(),begin=(k,m)=>{const n=sr*BODY[k].len|0;return{k,l:[].concat(m),i:0,x:[new Float32Array(n),new Float32Array(n)],r:rng([].concat(m)[0])}};
  const work=j=>{const b=BODY[j.k];strike(sr,b,hz(j.l[j.i]),j.x,j.i*b.roll*sr|0,j.r);if(++j.i<j.l.length)return false;even(j.x,sr);const o=ctx.createBuffer(2,j.x[0].length,sr);o.getChannelData(0).set(j.x[0]);o.getChannelData(1).set(j.x[1]);j.buf=o;j.x=null;return true};
  const body=(k,m)=>{const id=k+m;let j=shelf.get(id);if(!j)shelf.set(id,j=begin(k,m));else{shelf.delete(id);shelf.set(id,j)}while(!j.buf)work(j);if(shelf.size>30)shelf.delete(shelf.keys().next().value);return j.buf};
  let rollV=.6,growlV=.45,step16=.0862,open=.6,style="liquid";
  const set=(t,tc)=>{const g=growlV,r=rollV;crushOut.gain.setTargetAtTime(.12+r*.62,t,tc);rG.gain.setTargetAtTime(1.5*Math.pow(g,.8)*(1-.48*g),t,tc);driveIn.gain.setTargetAtTime(.7+g*g*3.4,t,tc);rLp.Q.setTargetAtTime(1+g*7,t,tc);tone.frequency.setTargetAtTime(1500+g*5200,t,tc);warmG.gain.setTargetAtTime(.42+.3*Math.pow(1-g,4),t,tc)};
  set(0,.001);
  const dip=(p,t,lo,hold,back)=>{p.setTargetAtTime(lo,t,.003);p.setTargetAtTime(1,t+hold,back)};
  const key=(k,lv,to)=>(t,m,d,v)=>{const x=play(body(k,m),t,lv*v,1,to),L=step16*d+(k==="ep"?.05:.25);x.g.gain.setValueAtTime(lv*v,t+L);x.g.gain.setTargetAtTime(0,t+L,.12);x.s.stop(t+L+.8)};
  const V={
   kick(t,m,d,v){play(hit("kick",m),t,.74*v,1,drums,crushIn);dip(lowDuck.gain,t,1-.88*v,.05,.028);dip(rDuck.gain,t,1-.7*v,.045,.03);dip(duck.gain,t,1-.32*v,.05,.07)},
   snare(t,m,d,v){play(hit("snare",m),t,.62*v,1,drums,crushIn);dip(rDuck.gain,t,1-.5*v,.05,.04);dip(duck.gain,t,1-.3*v,.05,.07);kitN=m},
   roll(t,m,d,v){play(hit("snare",m),t,.46*v,1.06,drums);},
   ghost(t,m,d,v){play(hit("ghost",kitN),t,(.42+.42*rollV)*v,m,drums,crushIn)},
   hat(t,m,d,v){play(hit("hat"),t,.4*v,m,hatP,crushIn)},
   open(t,m,d,v){play(hit("open"),t,.26*v,m,tops)},
   shk(t,m,d,v){play(hit("shk"),t,.42*v,m,shkP)},
   ride(t,m,d,v){play(hit("ride"),t,.17*v,m,rideP)},
   rim(t,m,d,v){play(hit("rim"),t,.2*v,m,rimP)},
   crash(t,m,d,v){play(hit("crash"),t,.24*v,m,tops)},
   bass(t,m,d,v,kind){const L=step16*(d-.3),f=hz(m),u=t+.001,cut=Math.pow(2,(growlV-.45)*3.4)*(style==="liquid"?1.2:1.6),P=rLp.frequency;
     for(const p of[subV.gain,rV.gain,P,sub.frequency])p.cancelScheduledValues(t);sub.frequency.setTargetAtTime(f,t,.006);for(const o of saws){o.frequency.cancelScheduledValues(t);o.frequency.setTargetAtTime(f*2,t,.006)}
     subV.gain.setTargetAtTime(.36*v,u,.006);subV.gain.setTargetAtTime(0,t+L,.02);
     const a=kind===0||kind===undefined?.12:kind===4?.22:style==="liquid"?.62:1;rV.gain.setTargetAtTime(a*v,u,.007);rV.gain.setTargetAtTime(0,t+L,.022);
     const c=x=>Math.min(9000,Math.max(140,x*cut));
     if(kind===1){P.setTargetAtTime(c(300),u,.004);P.setTargetAtTime(c(1250),t+step16,step16*d*.38)}else if(kind===2){P.setTargetAtTime(c(1900),u,.004);P.setTargetAtTime(c(260),t+.035,.045)}else if(kind===3){P.setTargetAtTime(c(1700),u,.006);P.setTargetAtTime(c(280),t+.05,step16*d*.3)}else P.setTargetAtTime(c(380),u,.01);
     /* turned well up, the long notes talk: the filter shuts and opens again on written steps */
     if(growlV>.6&&(kind===1||kind===3))for(let s=3;s<d-1;s+=3){const x=t+s*step16;P.setTargetAtTime(c(300),x,.012);P.setTargetAtTime(c(kind===1?1500:900),x+step16,.03)}},
   piano:key("piano",.27,hookHp),bell:key("bell",.2,hookHp),pluck:key("pluck",.27,hookHp),ep:key("ep",.17,epG),
   pad(t,m,d,v){const L=step16*d;m.forEach((n,i)=>{for(const c of[-7,7]){const o=ctx.createOscillator(),g=G(0,(i&1)^(c>0)?pL:pR);o.setPeriodicWave(wave);o.frequency.value=hz(n);o.detune.value=c+i;o.connect(g);g.gain.setValueAtTime(0,t);g.gain.linearRampToValueAtTime(.066*v,t+.16);g.gain.setTargetAtTime(0,t+L-.06,.22);o.start(t);o.stop(t+L+1.3)}})},
   rise(t,m,d,v){const L=step16*d,s=ctx.createBufferSource(),f=F("bandpass",500,.9,tops),g=G(0,f);s.buffer=nb;s.loop=true;s.connect(g);send(f,.2);g.gain.setValueAtTime(.0008,t);g.gain.exponentialRampToValueAtTime(.2*v,t+L*.98);g.gain.linearRampToValueAtTime(0,t+L);f.frequency.setValueAtTime(500,t);f.frequency.exponentialRampToValueAtTime(7000,t+L);s.start(t);s.stop(t+L+.05)},
   fall(t,m,d,v){const L=step16*d,s=ctx.createBufferSource(),f=F("lowpass",6000,.7,tops),g=G(0,f);s.buffer=nb;s.loop=true;s.connect(g);g.gain.setValueAtTime(.09*v,t);g.gain.exponentialRampToValueAtTime(.0008,t+L);f.frequency.setValueAtTime(6000,t);f.frequency.exponentialRampToValueAtTime(400,t+L);s.start(t);s.stop(t+L)}};
  /* what follows the record: set at every bar line, so a skip or a held loop can never leave one behind */
  const shape=(b,t)=>{const L=16*step16,p=padLp.frequency,c=o=>(b.style==="liquid"?420:300)*Math.pow(b.style==="liquid"?14:9,o);style=b.style;p.cancelScheduledValues(t);p.setValueAtTime(c(b.open),t);p.exponentialRampToValueAtTime(c(b.to)+1,t+L);throwIn.gain.cancelScheduledValues(t);throwIn.gain.setTargetAtTime(b.thrown?1.9:b.sec==="break"?1.4:1,t,.05)};
  let jobs=[],busy=false;const next=()=>{let j;while((j=jobs[0])&&j.buf)jobs.shift();if(!j){busy=false;return}work(j);setTimeout(next,4)};
  return{only(k){for(const[n,x]of[["drums",drums],["bass",low],["other",music]])if(n!==k)x.disconnect()}, /* one part alone, for measuring */
   set(r,g){rollV=r;growlV=g;set(ctx.currentTime,.02)},
   pace(b){step16=15/b;for(const d of[dL,dR])d.delayTime.setTargetAtTime(45/b,ctx.currentTime,.05)},
   /* work out a bar's sounds before it is due, one note at a time; what the first step needs at once */
   warm(b,first){b.ev.forEach((l,s)=>{for(const[i,m]of l){if(i==="kick"||i==="snare"){hit(i,m);hit("ghost",m)}if(!BODY[i])continue;const id=i+m;if(first&&s<1)body(i,m);else if(!shelf.has(id)){const j=begin(i,m);shelf.set(id,j);jobs.push(j)}}});if(!busy&&jobs.length){busy=true;setTimeout(next,0)}},
   /* the roll knob: each drum has a point where it starts to come in, and is all there a little later */
   step(b,i,t,swing){const u=i&1?t+step16*swing:t;if(!i)shape(b,t);for(const[ins,m,d,v,late,tier,kind]of b.ev[i]){const k=tier?Math.min(1,(rollV-tier)/.16+.5):1;if(k<=0)continue;V[ins](u+late/1000,m,d,v*k,kind)}}}}
/* ---------- the box ---------- */
let ctx,bus,rig,song,bar,st=0,nb=0,nextT=0,timer,live=false,held=false,q=[],raf=0,beat=-9,clap=-9,heard=0; /* heard: which song of the seed is playing now */
const val={roll:.6,growl:.45,pace:.5,swing:.5};
const el=(n,a,p)=>{const e=document.createElementNS(NS,n);for(const k in a)e.setAttribute(k,a[k]);p.append(e);return e};
/* sixteen small teeth from the upper lip, two of them longer */
const leds=Array.from({length:16},(_,i)=>{const h=i===4||i===11?38:[17,20,22,23][Math.min(i,15-i)&3]+2,t=.07+i/15*.86,u=1-t,x=u*u*132+2*u*t*340+t*t*548,y=u*u*341+2*u*t*457+t*t*341,a=Math.atan2(2*u*116-2*t*116,416)*180/Math.PI;return el("path",{class:"led",d:`M-10 0Q-9 ${h*.6} 0 ${h}Q9 ${h*.6} 10 0Z`,transform:`translate(${x.toFixed(1)} ${y.toFixed(1)}) rotate(${(a*.7).toFixed(1)})`},$("leds"))});
const bpm=()=>172+Math.round(val.pace*4);
const KN={roll:[210,246,1],growl:[470,246,1],pace:[196,470,0],swing:[484,470,0]};
const feel=()=>{if(rig){rig.set(val.roll,val.growl);rig.pace(bpm())}};
const loose=()=>val.swing*.24; /* how late every second sixteenth is, as a share of a step */
const turn={};
for(const id in KN){const g=$(id),[x,y,big]=KN[id],R=big?72:33;
  el("circle",{cx:x,cy:y,r:big?92:52,fill:"transparent"},g);el("circle",{cx:x,cy:y+(big?7:4),r:R,fill:"#0d0e12","fill-opacity":.75},g);
  el("circle",{class:"f",cx:x,cy:y,r:R,fill:"url(#ice)"},g);
  if(big){el("circle",{cx:x,cy:y,r:59,fill:"#17181d"},g);for(let i=0;i<=10;i++){const a=(-135+27*i)*Math.PI/180;el("circle",{cx:(x+Math.sin(a)*51).toFixed(1),cy:(y-Math.cos(a)*51).toFixed(1),r:i%5?2.6:4,fill:i%5?"#93a9ba":"#ff5cab"},g)}}
  else for(let i=0;i<=10;i++){const a=(-135+27*i)*Math.PI/180,r0=i%5?25:21;el("path",{d:`M${(x+Math.sin(a)*r0).toFixed(1)} ${(y-Math.cos(a)*r0).toFixed(1)}L${(x+Math.sin(a)*29).toFixed(1)} ${(y-Math.cos(a)*29).toFixed(1)}`,stroke:"#343743","stroke-width":2,"stroke-linecap":"round"},g)}
  if(big){el("circle",{cx:x,cy:y,r:41,fill:"url(#skin)",stroke:"#5e0937","stroke-width":3},g);el("circle",{cx:x-20,cy:y-19,r:8,fill:"#fff","fill-opacity":.9},g)}
  const p=el("g",{},g);
  if(big){el("rect",{x:x-9,y:y-43,width:18,height:56,rx:9,fill:"#0d0e12"},p);el("rect",{x:x-3.5,y:y-39,width:7,height:22,rx:3.5,fill:"#fff"},p)}
  else{el("path",{d:`M${x-4} ${y+5}L${x} ${y-21}L${x+4} ${y+5}Z`,fill:"#d81b78",stroke:"#d81b78","stroke-width":3,"stroke-linejoin":"round"},p);el("circle",{cx:x,cy:y,r:6,fill:"#22242c"},p)}
  const set=turn[id]=v=>{val[id]=v=Math.min(1,Math.max(0,v));p.setAttribute("transform",`rotate(${-135+270*v} ${x} ${y})`);const b=bpm();g.setAttribute("aria-valuenow",id==="pace"?b:Math.round(v*100));if(id==="pace"){g.setAttribute("aria-valuetext",b+" beats a minute");if(live)say()}feel()};
  let y0,v0,x0,pid=null; /* the one finger that holds this knob; other fingers can hold the others */
  g.onpointerdown=e=>{if(pid!==null||e.button)return;pid=e.pointerId;try{g.setPointerCapture(pid)}catch(_){}y0=e.clientY;x0=e.clientX;v0=val[id]};
  g.onpointermove=e=>{if(e.pointerId===pid)set(v0+(y0-e.clientY+e.clientX-x0)/220)};
  g.onpointerup=g.onpointercancel=g.onlostpointercapture=e=>{if(e.pointerId===pid)pid=null};
  /* Safari ignores touch-action on SVG shapes, so refuse the scroll and pull-to-refresh by hand as well. */
  for(const t of["touchstart","touchmove"])g.addEventListener(t,e=>{if(e.cancelable)e.preventDefault()},{passive:false});
  const s=id==="pace"?1/4:.03;g.addEventListener("wheel",e=>{e.preventDefault();set(val[id]-Math.sign(e.deltaY)*s)},{passive:false});
  g.onkeydown=e=>{const d={ArrowUp:s,ArrowRight:s,ArrowDown:-s,ArrowLeft:-s,PageUp:5*s,PageDown:-5*s}[e.key];
    if(d){e.preventDefault();set(val[id]+d)}else if(e.key==="Home"||e.key==="End"){e.preventDefault();set(e.key==="End"?1:0)}}}
const NOTE="C C# D Eb E F F# G Ab A Bb B".split(" ");
/* what plays now, for the panel behind the "?" */
function say(){Shell.state({live,held,seed:live?song.seed.toString(36):"",line:live?`${bpm()} BPM, ${NOTE[song.trip(heard).key]} minor, ${song.trip(heard).style}`:"",kept:"Staying on these eight bars. Hold again to move on."})}
/* ---------- playing ---------- */
function load(seed){song=Song(seed>>>0);nb=0;st=0;bar=null;held=false;heard=0;document.body.classList.remove("held");turn.pace((song.bpm-172)/4);turn.swing(song.swing/.24);if(rig)rig.warm(song.bar(0),true);try{history.replaceState(null,"","#"+song.seed.toString(36))}catch(e){}say()}
const fresh=()=>crypto.getRandomValues(new Uint32Array(1))[0];
/* held: go round the eight bars we are in */
const after=n=>held&&(n+1)%8===0?n-7:n+1;
/* Notes are booked on the audio clock, so a late tick never moves one. The ticks come from a worker: a hidden page's own timer
   drops to once a second and, after five minutes, once a minute. Hidden, notes are also booked further ahead. */
function pump(){if(!live||ctx.state!=="running")return;const ahead=document.hidden?1.6:.16;
  if(nextT<ctx.currentTime)nextT=ctx.currentTime+.05;
  while(nextT<ctx.currentTime+ahead){if(st===0){bar=song.bar(nb);nb=after(nb);const s=song,n=nb;setTimeout(()=>{if(s===song)rig.warm(s.bar(n))},60)}const len=15/bpm();rig.step(bar,st,nextT,loose());
    q.push({t:nextT,i:st,bar});if(q.length>64)q.shift();nextT+=len;st=(st+1)%16}}
let clock;try{clock=new Worker("/boxes/dnb/clock.js");clock.onmessage=pump}catch(e){}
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
if(MS){try{MS.metadata=new MediaMetadata({title:"DNB forever",artist:"BeatScript",artwork:[192,512].map(n=>({src:`/boxes/dnb/icons/icon-${n}.png`,sizes:`${n}x${n}`,type:"image/png"}))})}catch(e){}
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
const calm=matchMedia("(prefers-reduced-motion:reduce)"),tune=["bass","ep","piano","bell","pluck"],woofs=[...document.querySelectorAll(".woof")],hit=(c,n)=>c.bar.ev[c.i].some(e=>e[0]===n);
function draw(){raf=0;if(!live)return;const now=ctx.currentTime-(ctx.outputLatency||0);let c;while(q.length&&q[0].t<=now){c=q.shift();if(hit(c,"kick"))beat=c.t;if(hit(c,"snare")||hit(c,"roll")&&c.i%8===4)clap=c.t}
  if(c&&c.bar.trip!==heard){heard=c.bar.trip;say()}
  if(c)leds.forEach((l,i)=>l.setAttribute("class","led"+(i===c.i?(hit(c,"kick")||hit(c,"snare")?" ac":" on"):c.bar.ev[i].some(e=>tune.includes(e[0]))?" n":"")));
  /* the ears and the lamp answer the snare, which comes three times in two seconds; the wings lift a little with every kick and snare */
  if(calm.matches)$("halo").style.opacity=.5;else{const s=Math.exp(-(now-clap)*8),k=Math.exp(-(now-Math.max(beat,clap))*9);$("halo").style.opacity=(.35+.3*s).toFixed(3);for(const w of woofs)w.setAttribute("transform",`scale(${(1+.09*s).toFixed(3)})`);$("wingL").setAttribute("transform",`rotate(${(2.2*k).toFixed(2)} 116 190)`)}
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
Embed.ready({knobs:turn,stop:()=>power(false)});
if(!Embed.on&&"serviceWorker"in navigator&&isSecureContext)navigator.serviceWorker.register("/boxes/dnb/sw.js",{updateViaCache:"none"}).catch(()=>{});
