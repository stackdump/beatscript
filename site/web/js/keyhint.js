// keyhint.js: the transport's "⌘↵ eval  Esc stop" hint on a touch screen. A finger has no ⌘ or Esc, so there the hint waits
// for a hardware keyboard to show itself: the first key pressed on one (not on the on-screen keyboard) shows the hint for the
// rest of the session. With a mouse the hint is always there, as before.

/** sessionStorage: a hardware key was seen this session ('1'). */
export const HW_KEY = 'beatscript.hwKeyboard';
/** An on-screen keyboard that is up takes at least this much (CSS px) off the visual viewport's height. */
export const SOFT_KB_MIN = 120;
/** The class on <html> that shows the hint on a touch screen (beatscript.css hides it there without it, from the first paint). */
export const SHOW_CLASS = 'kbd-hw';

/** Is the hint hidden? On a touch screen (`coarse`), until a hardware key has been seen this session. */
export function hintHidden(coarse, seen) {
  return !!coarse && !seen;
}

/**
 * Was this keydown made on a hardware keyboard? Not when it is part of an on-screen keyboard's composition (isComposing,
 * keyCode 229, key 'Unidentified', 'Process' or 'Dead'). A key an on-screen keyboard does not have (a chord with ⌘, Ctrl
 * or Alt, Escape, an arrow, a function key) is one. Any other key counts only when no on-screen keyboard is up: one that
 * is up takes SOFT_KB_MIN or more off the visual viewport. `vv`: {layoutH, visualH} (innerHeight, and the visual
 * viewport's height times its scale), or null when the browser has no visualViewport.
 */
export function hardwareKey(e, vv = null) {
  if (!e || e.isComposing || e.keyCode === 229) return false;
  const k = e.key;
  if (!k || k === 'Unidentified' || k === 'Process' || k === 'Dead') return false;
  if (e.metaKey || e.ctrlKey || e.altKey || k === 'Escape' || k === 'Meta' || k === 'Control' || /^Arrow/.test(k) || /^F\d{1,2}$/.test(k)) return true;
  if (vv && vv.layoutH > 0 && vv.visualH > 0) return vv.layoutH - vv.visualH < SOFT_KB_MIN;
  return true;
}

/**
 * Show the hint on a touch screen once a hardware key is pressed, and remember that for the session (the stylesheet hides
 * it there until then, so it never flashes at load). `root`: the element that takes SHOW_CLASS (<html>). Returns the
 * keydown listener (none with a mouse, or once a key was seen).
 */
export function installKeyHint(root, { win = globalThis.window, store = safeSession(win) } = {}) {
  if (!root || !win) return null;
  const coarse = typeof win.matchMedia === 'function' && win.matchMedia('(pointer: coarse)').matches;
  let seen = false;
  try { seen = !!store && store.getItem(HW_KEY) === '1'; } catch { /* storage refused */ }
  root.classList.toggle(SHOW_CLASS, !hintHidden(coarse, seen));
  if (!hintHidden(coarse, seen)) return null;
  const on = (e) => {
    const v = win.visualViewport;
    const vv = v ? { layoutH: win.innerHeight, visualH: v.height * (v.scale || 1) } : null;
    if (!hardwareKey(e, vv)) return;
    try { if (store) store.setItem(HW_KEY, '1'); } catch { /* storage refused: shown for this page only */ }
    root.classList.add(SHOW_CLASS);
    win.removeEventListener('keydown', on, true);
  };
  win.addEventListener('keydown', on, true);
  return on;
}

function safeSession(win) {
  try { return win && win.sessionStorage; } catch { return null; }
}
