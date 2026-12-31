// The radio's box front: the owl. It holds no radio of its own: it turns the knobs and presses the buttons of the page's Radio
// (js/station.js, window.__radio) and shows what that says. The moon is the power, the beak starts and then skips to the next
// track (held: the genre stays), the left eye is the genre and the right eye the tempo.
import { TEMPO_MIN, TEMPO_MAX } from '/js/station-model.js';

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
    d.at = v; d.turning = true; draw(); show(say(v).text, ''); settle(SETTLE_MS);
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

const genres = () => (radio.pGenre ? [...radio.pGenre.options].map((o) => o.value) : []);
const locked = (k) => radio.state.locks.includes(k);
/** What a dial did not do is the radio's to say: its own line is in the tuner, which may be closed. */
const refused = () => { const m = $('r-msg'); if (m.classList.contains('err')) Shell.say(m.textContent); };
const genre = dial('eye-genre', 236, 204, {
  say: (i) => { const g = genres()[i] || 'tuning in'; return { now: i, text: g, stuck: locked('genre') ? 'The genre is locked. Hold the beak to let it go.' : 'The station is still tuning in.' }; },
  put: async (i) => { const g = genres()[i]; if (g && radio.state.knobs && g !== radio.state.knobs.genre) { await radio.pickGenre(g); refused(); } },
});
const TEMPOS = Math.floor((TEMPO_MAX - TEMPO_MIN) / 2) + 1;
const tempo = dial('eye-tempo', 444, 204, {
  say: (i) => { const b = TEMPO_MIN + 2 * i; return { now: b, text: `${b} beats a minute`, stuck: locked('tempo') ? 'The tempo is locked. Unlock it in the playlist below.' : 'The station is still tuning in.' }; },
  put: async (i) => { const b = TEMPO_MIN + 2 * i, k = radio.state.knobs; if (k && Math.abs((k.tempo || 0) - b) > 1) { await radio.tune({ tempo: b }, 'Tempo'); refused(); } },
});
$('eye-tempo').setAttribute('aria-valuemin', String(TEMPO_MIN));
$('eye-tempo').setAttribute('aria-valuemax', String(TEMPO_MAX));

// ---- what it shows ------------------------------------------------------------------------------------------------------------
const clip = (s, n) => (s.length > n ? `${s.slice(0, n - 1).trimEnd()}…` : s);
function show(a, b) { for (const [id, t, n] of [['shown', a, 25], ['shown2', b, 38]]) { const e = $(id), v = clip(t, n); if (e.textContent !== v) e.textContent = v; } }
let last = '', raf = 0;
function sync() {
  const k = radio.state.knobs, live = radio.playing, held = locked('genre'), list = genres();
  document.body.classList.toggle('live', live);
  document.body.classList.toggle('held', held);
  $('sw').setAttribute('aria-checked', String(live));
  if (list.length) $('eye-genre').setAttribute('aria-valuemax', String(list.length - 1));
  genre.set(Math.max(0, list.indexOf(k && k.genre)), Math.max(2, list.length), !k || held);
  tempo.set(k && k.tempo ? Math.round((k.tempo - TEMPO_MIN) / 2) : 0, TEMPOS, !k || locked('tempo'));
  const facts = [$('p-bpm').textContent, $('p-key').textContent].filter(Boolean).join(' · ');
  const title = $('p-title').textContent.replace(/ · press play$/, '');
  if (!genre.turning && !tempo.turning) show(title, live || !k ? facts : 'press the beak to start');
  const c = radio.handoff.current, line = live ? `${(c && c.desc.title) || title}${facts ? `, ${facts}` : ''}` : '';
  const sign = `${live}|${held}|${line}`;
  if (sign !== last) { last = sign; Shell.state({ live, held, line, kept: `Staying with ${(k && k.genre) || 'this genre'}. Hold again to let it change.` }); }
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

// on another site there is no player under the owl, so what the player's banner says (loading, a station that does not play, "Still
// listening?") is said on the box's own line
if (Embed.on) {
  const banner = $('p-banner');
  new MutationObserver(() => Shell.say(banner.hidden ? '' : banner.firstChild.textContent, true)).observe(banner, { childList: true, attributes: true, attributeFilter: ['hidden'] });
}
Embed.ready({ stop: () => { if (radio.isPlaying() || radio.starting) { radio.stopAll(); sync(); } }, station: () => ({ text: radio.state.text, n: radio.state.n }) });
setInterval(sync, 200);
sync();
document.addEventListener('visibilitychange', sync);
// installed from the shelf: its own small worker, for this address only (the same page at /radio has none)
if (!Embed.on && location.pathname.startsWith('/boxes/radio/') && 'serviceWorker' in navigator && isSecureContext) navigator.serviceWorker.register('/boxes/radio/sw.js', { updateViaCache: 'none' }).catch(() => {});
