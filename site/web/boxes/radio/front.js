// The radio's front: the owl. It holds no radio of its own: it turns the knobs and presses the buttons of the page's Radio
// (js/station.js, window.__radio) and shows what that says. The moon is the power; the beak starts, and then plays the next track
// (held: the genre stays); the left eye is the genre and the right eye the tempo; the sign on its chest opens every genre, and the
// right wing the EQ.
import { TEMPO_MIN, TEMPO_MAX, genreLabel } from '/js/station-model.js';
import { eqIsFlat, listenerEq, listenerEqControls } from '/js/listener-eq.js';

const $ = (i) => document.getElementById(i);
const NS = 'http://www.w3.org/2000/svg';
const el = (n, a, p) => { const e = document.createElementNS(NS, n); for (const k in a) e.setAttribute(k, a[k]); p.append(e); return e; };
const { Shell, Embed } = globalThis.BeatScriptBox;
const radio = window.__radio;
const calm = matchMedia('(prefers-reduced-motion:reduce)');
/** How long a dial rests before the station is retuned: a turn passes many genres and only the last one is meant. */
const SETTLE_MS = 450;
const deg = (a) => a * Math.PI / 180;

// ---- the drawing's repeated parts: the feathers of the chest are the lights, sixteen of them, in two rows ----------------
const leds = Array.from({ length: 16 }, (_, i) => {
  const row = i >> 3, x = 340 + ((i & 7) - 3.5) * (row ? 34 : 38), y = row ? 424 : 396;
  return el('path', { class: 'led', d: 'M-15 -9H15V0A15 15 0 0 1 -15 0Z', transform: `translate(${x} ${y})` }, $('leds'));
});

// ---- the two dials ----------------------------------------------------------------------------------------------------------
/** A dial: `steps` places from left to right. `put` is called with a place once the dial has rested. */
function dial(id, x, y, { say, put }) {
  const g = $(id);
  const d = { at: 0, steps: 2, turning: false, timer: 0 };
  el('circle', { cx: x, cy: y, r: 92, fill: 'transparent' }, g);
  el('circle', { class: 'f', cx: x, cy: y, r: 80, fill: 'url(#brass)', stroke: '#3a2417', 'stroke-width': 3 }, g);
  el('circle', { cx: x, cy: y, r: 66, fill: '#1c110b' }, g);
  el('circle', { class: 'eye', cx: x, cy: y, r: 66, fill: 'url(#iris)' }, g);
  for (let i = 0; i <= 20; i++) {
    const a = deg(-135 + 13.5 * i), r0 = i % 5 ? 55 : 49;
    el('path', { d: `M${(x + Math.sin(a) * r0).toFixed(1)} ${(y - Math.cos(a) * r0).toFixed(1)}L${(x + Math.sin(a) * 61).toFixed(1)} ${(y - Math.cos(a) * 61).toFixed(1)}`, stroke: '#3a2008', 'stroke-width': i % 5 ? 2 : 4, 'stroke-linecap': 'round' }, g);
  }
  const p = el('g', {}, g);
  el('path', { d: `M${x - 7} ${y + 8}L${x - 3} ${y - 54}Q${x} ${y - 60} ${x + 3} ${y - 54}L${x + 7} ${y + 8}Z`, fill: '#d9482b', stroke: '#3a1208', 'stroke-width': 2, 'stroke-linejoin': 'round' }, p);
  el('circle', { cx: x, cy: y, r: 25, fill: '#140b08' }, g);
  el('circle', { cx: x - 8, cy: y - 9, r: 7, fill: '#fff' }, g);
  const draw = () => {
    p.setAttribute('transform', `rotate(${(-135 + 270 * d.at / Math.max(1, d.steps - 1)).toFixed(1)} ${x} ${y})`);
    g.setAttribute('aria-valuenow', String(say(d.at).now)); g.setAttribute('aria-valuetext', say(d.at).text);
  };
  const off = () => g.getAttribute('aria-disabled') === 'true';
  const settle = (ms) => { clearTimeout(d.timer); d.timer = setTimeout(async () => { const v = d.at; try { await put(v); } finally { d.turning = false; sync(); } }, ms); };
  const turn = (to) => {
    if (off()) return;
    const v = Math.min(d.steps - 1, Math.max(0, to));
    if (v === d.at) return;
    d.at = v; d.turning = true; draw(); large(say(v).text); settle(SETTLE_MS);
  };
  /** Where the station has it, unless a hand is on it. */
  d.set = (at, steps, stuck) => {
    g.setAttribute('aria-disabled', String(stuck));
    if (d.turning || (at === d.at && steps === d.steps && g.hasAttribute('aria-valuetext'))) return;
    d.at = at; d.steps = steps; draw();
  };
  let y0, x0, v0, pid = null;
  g.addEventListener('pointerdown', (e) => { if (pid !== null || e.button) return; pid = e.pointerId; try { g.setPointerCapture(pid); } catch { /* gone */ } y0 = e.clientY; x0 = e.clientX; v0 = d.at; if (off()) Shell.say(say(d.at).stuck); });
  g.addEventListener('pointermove', (e) => { if (e.pointerId === pid) turn(v0 + Math.round((y0 - e.clientY + e.clientX - x0) / 220 * (d.steps - 1))); });
  for (const t of ['pointerup', 'pointercancel', 'lostpointercapture']) g.addEventListener(t, (e) => { if (e.pointerId === pid) pid = null; });
  // Safari ignores touch-action on SVG shapes, so refuse the scroll by hand as well
  for (const t of ['touchstart', 'touchmove']) g.addEventListener(t, (e) => { if (e.cancelable) e.preventDefault(); }, { passive: false });
  g.addEventListener('wheel', (e) => { e.preventDefault(); turn(d.at - Math.sign(e.deltaY)); }, { passive: false });
  g.addEventListener('keydown', (e) => {
    const s = { ArrowUp: 1, ArrowRight: 1, ArrowDown: -1, ArrowLeft: -1, PageUp: 5, PageDown: -5, Home: -1e6, End: 1e6 }[e.key];
    if (s) { e.preventDefault(); turn(d.at + s); }
  });
  return d;
}

const locked = (k) => radio.state.locks.includes(k);
/** What was chosen last, though it may not sound yet, or what sounds. */
const chosen = () => (radio.coming || radio.sign).genre;
const genre = dial('eye-genre', 236, 204, {
  say: (i) => { const g = radio.genres()[i]; return { now: i, text: genreLabel(g) || 'Tuning in', stuck: locked('genre') ? 'It stays in this genre. Hold the beak to let it go, or press the sign.' : 'The station is still tuning in.' }; },
  put: (i) => radio.pickGenre(radio.genres()[i]),
});
const TEMPOS = Math.floor((TEMPO_MAX - TEMPO_MIN) / 2) + 1;
const tempo = dial('eye-tempo', 444, 204, {
  say: (i) => { const b = TEMPO_MIN + 2 * i; return { now: b, text: `${b} bpm`, stuck: 'The station is still tuning in.' }; },
  put: (i) => { const b = TEMPO_MIN + 2 * i, k = radio.state.knobs; return k && Math.abs((k.tempo || 0) - b) > 1 ? radio.tune({ tempo: b }) : null; },
});
$('eye-tempo').setAttribute('aria-valuemin', String(TEMPO_MIN));
$('eye-tempo').setAttribute('aria-valuemax', String(TEMPO_MAX));

// ---- the sign, and every genre behind it ------------------------------------------------------------------------------------
const clip = (s, n) => (s.length > n ? `${s.slice(0, n - 1).trimEnd()}…` : s);
/** A line of the sign, made smaller when it is too long for it. */
function put(id, text, size, room) {
  const e = $(id), key = `${text}|${size}`;
  if (e.dataset.key === key) return;
  e.dataset.key = key; e.textContent = text; e.setAttribute('font-size', size);
  const long = e.getComputedTextLength();
  if (long > room) e.setAttribute('font-size', (size * room / long).toFixed(1));
}
/** While an eye turns, what it comes to is the whole sign. */
function large(text) { document.body.classList.add('turning'); $('shown').setAttribute('y', '360'); put('shown', text, 40, 324); put('shown2', '', 18, 1); }
function small(a, b) { document.body.classList.remove('turning'); $('shown').setAttribute('y', '343'); put('shown', a, 27, 262); put('shown2', b, 18, 326); }

/** A shape of the drawing that is a button. */
function press(id, fn) {
  const g = $(id);
  g.addEventListener('click', fn);
  g.addEventListener('keydown', (e) => { if (e.key === ' ' || e.key === 'Enter') { e.preventDefault(); e.stopPropagation(); if (!e.repeat) fn(); } });
}
const list = $('genre-list');
const picker = Shell.sheet($('genres'), $('genres-x'));
function fill() {
  const all = radio.genres(), key = all.join();
  if (list.dataset.key !== key) {
    list.dataset.key = key;
    list.replaceChildren(...all.map((g) => { const b = document.createElement('button'); b.type = 'button'; b.value = g; b.textContent = genreLabel(g); return b; }));
  }
  for (const b of list.children) b.setAttribute('aria-pressed', String(b.value === chosen()));
}
press('sign', () => {
  fill(); picker.open();
  const on = list.querySelector('[aria-pressed=true]');
  if (on) { on.focus({ preventScroll: true }); on.scrollIntoView({ block: 'nearest' }); }
});
list.addEventListener('click', (e) => {
  const b = e.target.closest('button');
  if (!b) return;
  picker.close();
  if (b.value === chosen()) return;
  if (locked('genre')) radio.toggleLockOf('genre'); // a genre chosen by name is a change of mind
  $('heard').textContent = `${genreLabel(b.value)} is next.`;
  radio.pickGenre(b.value);
});

// ---- the right wing: the EQ ---------------------------------------------------------------------------------------------------
const tuned = (v) => { const flat = eqIsFlat(v); document.body.classList.toggle('tuned', !flat); $('wing').setAttribute('aria-label', flat ? 'EQ, flat' : 'EQ, on'); };
const eq = listenerEqControls($('listener-eq'), (v) => { tuned(v); if (radio.eqStage) radio.eqStage.set(v); });
$('listener-eq').querySelector('.leq-reset').textContent = 'Flat';
radio.onNoEq = () => eq.unavailable();
tuned(listenerEq());
press('wing', Shell.sheet($('eq'), $('eq-x')).open);

// ---- the "?" panel: what plays, in the editor; a link; and what was queued ------------------------------------------------------
$('copy').addEventListener('click', async (e) => {
  const url = new URL(radio.href(), location.href).href, b = e.currentTarget;
  try { await navigator.clipboard.writeText(url); b.textContent = 'Copied'; } catch { b.textContent = 'Copy it from the address bar'; }
  setTimeout(() => { b.textContent = 'Copy a link to this station'; }, 4000);
});
$('queue-clear').addEventListener('click', () => radio.clearQueue());
let opened = '', waiting = '';
function panel() {
  const text = radio.sign.text, bs = radio.beatscript;
  if (bs && text && text !== opened) {
    opened = text;
    let to = null;
    try { to = bs.share(text); } catch { /* no link */ }
    $('open').hidden = !(to && to.ok);
    if (to && to.ok) $('open').href = to.url;
  }
  const q = radio.queued, key = q.join('\n');
  if (key !== waiting) {
    waiting = key;
    $('queued').hidden = !q.length;
    $('queue').replaceChildren(...q.map((t) => { const li = document.createElement('li'); li.textContent = t; return li; }));
  }
}
$('help').addEventListener('click', panel);

// ---- what it shows ------------------------------------------------------------------------------------------------------------
let last = '', raf = 0;
function sync() {
  const k = radio.state.knobs, live = radio.playing, held = locked('genre'), all = radio.genres(), s = radio.sign, coming = radio.coming;
  document.body.classList.toggle('live', live);
  document.body.classList.toggle('held', held);
  $('sw').setAttribute('aria-checked', String(live));
  $('eye-genre').setAttribute('aria-valuemax', String(all.length - 1));
  genre.set(Math.max(0, all.indexOf(chosen())), all.length, !k || held);
  const bpm = (coming || {}).tempo || s.tempo || (k && k.tempo);
  tempo.set(bpm ? Math.min(TEMPOS - 1, Math.max(0, Math.round((bpm - TEMPO_MIN) / 2))) : 0, TEMPOS, !k);
  const facts = [bpm && `${Math.round(bpm)} bpm`, s.key].filter(Boolean).join(' · ');
  const name = genreLabel(chosen()) || clip(s.title, 26) || 'Radio';
  if (!genre.turning && !tempo.turning) {
    small(held ? `${name} · staying` : name,
      !k ? 'tuning in…' : radio.starting ? 'waking up…' : coming && live ? 'coming in on the bar' : live ? [genreLabel(chosen()) && clip(s.name, 26), facts].filter(Boolean).join(' · ')
        : radio.handoff.paused ? 'press the beak to go on' : 'press the beak to start');
  }
  $('sign').setAttribute('aria-label', `Choose a genre. ${name}${held ? ', staying' : ''}`);
  const line = live && !coming ? `${s.title || name}${facts ? `, ${facts}` : ''}` : live ? `${name} is next` : '';
  const now = `${live}|${held}|${line}`;
  if (now !== last) {
    last = now;
    Shell.state({ live, held, line, kept: `It stays in ${name}. Hold the beak again to let go.` });
    if ('mediaSession' in navigator && globalThis.MediaMetadata) {
      navigator.mediaSession.playbackState = live ? 'playing' : 'none';
      navigator.mediaSession.metadata = live ? new MediaMetadata({ title: s.title || name, artist: 'BeatScript radio', artwork: [{ src: '/boxes/radio/icons/icon-512.png', sizes: '512x512', type: 'image/png' }] }) : null;
    }
  }
  if ($('panel').open) panel();
  if (live && !raf && !document.hidden) raf = requestAnimationFrame(draw);
}
/** The chest lights and the eyes follow what sounds: the page's own analyser on the output. */
const spectrum = new Uint8Array(128);
let lit = [];
function draw() {
  raf = 0;
  const on = radio.playing && radio.analyser && !document.hidden;
  if (on) radio.analyser.getByteFrequencyData(spectrum);
  const now = leds.map((_, i) => { if (!on) return ''; const a = Math.floor((i / 16) ** 1.6 * 100), b = Math.max(a + 1, Math.floor(((i + 1) / 16) ** 1.6 * 100)); let m = 0; for (let j = a; j < b; j++) m = Math.max(m, spectrum[j]); return m > 170 ? ' on' : m > 90 ? ' n' : ''; });
  if (!(calm.matches && on && lit.some(Boolean))) now.forEach((v, i) => { if (v !== lit[i]) leds[i].setAttribute('class', `led${v}`); });
  lit = now;
  if (on) raf = requestAnimationFrame(draw);
}

// ---- power, and the beak ----------------------------------------------------------------------------------------------------
const start = () => { if (radio.playing) return; Embed.pressed(); radio.toggle(); if (radio.ctx) Shell.sound(radio.ctx, () => radio.isPlaying()); sync(); };
const power = () => { if (radio.isPlaying()) { radio.stopAll(); sync(); } else start(); };
$('sw').addEventListener('click', power);
$('sw').addEventListener('keydown', (e) => { if (e.key === ' ' || e.key === 'Enter') { e.preventDefault(); e.stopPropagation(); if (!e.repeat) power(); } });
const B = $('btn');
const HOLD_MS = 450;
let holding = 0, did = false, pid = null, since = 0;
const keep = () => { did = true; radio.toggleLockOf('genre'); sync(); };
const down = (at) => { B.classList.add('down'); did = false; since = at; clearTimeout(holding); if (radio.playing) holding = setTimeout(keep, HOLD_MS); };
// the page can be busy rendering the next track when the hold is due: then the release comes first, and its own time tells
const up = (at) => { if (!B.classList.contains('down')) return; B.classList.remove('down'); clearTimeout(holding); if (did) return; if (radio.playing && at - since >= HOLD_MS) keep(); else if (radio.playing) radio.skip(); else start(); sync(); };
const cancel = () => { B.classList.remove('down'); clearTimeout(holding); };
B.addEventListener('pointerdown', (e) => { if (pid !== null || e.button) return; pid = e.pointerId; try { B.setPointerCapture(pid); } catch { /* gone */ } down(e.timeStamp); });
B.addEventListener('pointerup', (e) => { if (e.pointerId === pid) { pid = null; up(e.timeStamp); } });
for (const t of ['pointercancel', 'lostpointercapture']) B.addEventListener(t, (e) => { if (e.pointerId === pid) { pid = null; cancel(); } });
for (const t of ['touchmove', 'touchend']) B.addEventListener(t, (e) => { if (e.cancelable) e.preventDefault(); }, { passive: false });
B.addEventListener('keydown', (e) => { if (e.key === ' ' || e.key === 'Enter') { e.preventDefault(); e.stopPropagation(); if (!e.repeat) down(e.timeStamp); } });
B.addEventListener('keyup', (e) => { if (e.key === ' ' || e.key === 'Enter') up(e.timeStamp); });
B.addEventListener('blur', cancel);
$('box').addEventListener('contextmenu', (e) => e.preventDefault());

// what the radio has to say (loading, a station that does not play, "Still listening?")
radio.onSay = (text, stay) => Shell.say(text, stay);
if (radio.notice) Shell.say(radio.notice.text, radio.notice.stay);
radio.onChange = sync;
Embed.ready({ stop: () => { if (radio.isPlaying() || radio.starting) { radio.stopAll(); sync(); } }, station: () => ({ text: radio.state.text, n: radio.state.n }) });
setInterval(sync, 200);
sync();
document.addEventListener('visibilitychange', sync);
// installed from the shelf: its own small worker, for this address only (the same page at /radio has none)
if (!Embed.on && location.pathname.startsWith('/boxes/radio/') && 'serviceWorker' in navigator && isSecureContext) navigator.serviceWorker.register('/boxes/radio/sw.js', { updateViaCache: 'none' }).catch(() => {});
