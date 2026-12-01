// The top bar's mode tabs (generate, compose, radio) are one group with one active state, with no DOM (app.js applies it;
// unit-tested in site/test/unit.mjs). Generate and compose open the drawer on this page; radio is the page /radio. The
// drawer's open panel is the active mode, else the page's own (radio on /radio): never two at once.

export const MODE_TABS = { generate: 'btn-generate', compose: 'btn-compose', radio: 'lnk-radio' };

/** The active mode for the open drawer panel (or null) and the page's path: 'generate' | 'compose' | 'radio' | null. */
export function activeMode(panel, pathname) {
  if (panel && Object.prototype.hasOwnProperty.call(MODE_TABS, panel)) return panel;
  return /^\/radio(\/|$)/.test(pathname || '') ? 'radio' : null;
}

/** The tabs' state for a mode: {tabId: 'true' | 'false'} for aria-expanded (the drawer's) and aria-current (a page's). */
export function modeStates(mode) {
  const out = {};
  for (const [m, id] of Object.entries(MODE_TABS)) out[id] = m === mode;
  return out;
}
