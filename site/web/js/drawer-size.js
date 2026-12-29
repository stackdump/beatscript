// The side panel's width (every panel in the drawer: MCP, Account, Generate ...): its left edge is a handle to drag, a
// focusable separator (arrow keys, Home, End), and a double-click puts it back. The width chosen is remembered (prefs.js) and
// only ever applied within what the window has room for, so a window made narrow and wide again gets it back. At 760 px and
// under the panel is the screen's width and the style sheet hides the handle. No DOM at import time (unit-tested in site/test/unit.mjs).

import { clamp } from './util.js';
import { prefGet, prefSet, prefRemove } from './prefs.js';

export const DRAWER = Object.freeze({ dflt: 400, min: 300, max: 900, keep: 320, step: 16, bigStep: 64 });

/** The widest the panel may be in `room` px: `keep` px of the page stay in view beside it. */
export const drawerMax = (room) => clamp(room - DRAWER.keep, DRAWER.min, DRAWER.max);

/** A wanted width (a number, or the stored text) as the one to show in `room` px; the default for anything that is not a width. */
export function drawerWidth(want, room) {
  const n = Number(want);
  return Math.round(clamp(n > 0 && Number.isFinite(n) ? n : DRAWER.dflt, DRAWER.min, drawerMax(room)));
}

/** The width a key on the handle asks for (the edge moves the way the arrow points: left is wider), or null. */
export function drawerKey(key, width, room, big = false) {
  const d = big ? DRAWER.bigStep : DRAWER.step;
  const to = { ArrowLeft: width + d, ArrowRight: width - d, Home: DRAWER.min, End: drawerMax(room) }[key];
  return to === undefined ? null : drawerWidth(to, room);
}

export function wireDrawerSize(drawer, grip) {
  const room = () => drawer.parentElement.clientWidth;
  let want = prefGet('drawerWidth'); // what was chosen, or null: the default
  let width = DRAWER.dflt; // what is shown
  let drag = null;
  const show = (to) => {
    width = drawerWidth(to, room());
    drawer.style.setProperty('--drawer-w', `${width}px`);
    for (const [k, v] of [['now', width], ['min', DRAWER.min], ['max', drawerMax(room())], ['text', `${width} pixels`]]) grip.setAttribute(`aria-value${k}`, String(v));
  };
  const keep = () => { want = width; prefSet('drawerWidth', width); };
  const end = (cancel) => {
    if (!drag) return;
    const { moved } = drag;
    drag = null;
    grip.classList.remove('on');
    if (cancel) show(want);
    else if (moved) keep();
  };
  grip.addEventListener('pointerdown', (e) => {
    if (e.button !== 0 || drag) return;
    e.preventDefault(); // no text selection
    grip.focus({ preventScroll: true });
    grip.setPointerCapture(e.pointerId);
    grip.classList.add('on');
    drag = { id: e.pointerId, x: e.clientX, width, moved: false };
  });
  grip.addEventListener('pointermove', (e) => {
    if (!drag || e.pointerId !== drag.id || (!drag.moved && e.clientX === drag.x)) return;
    drag.moved = true;
    show(drag.width + drag.x - e.clientX);
  });
  grip.addEventListener('pointerup', (e) => { if (drag && e.pointerId === drag.id) end(drawer.hidden); }); // the panel closed under it (Esc): not kept
  // the system took the pointer
  for (const t of ['pointercancel', 'lostpointercapture']) grip.addEventListener(t, (e) => { if (drag && e.pointerId === drag.id) end(true); });
  grip.addEventListener('dblclick', () => { want = null; prefRemove('drawerWidth'); show(want); });
  grip.addEventListener('keydown', (e) => {
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    const to = drawerKey(e.key, width, room(), e.shiftKey);
    if (to == null) return;
    e.preventDefault();
    show(to);
    keep();
  });
  window.addEventListener('resize', () => { if (!drag) show(want); });
  show(want);
}
