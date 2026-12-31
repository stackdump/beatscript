// The mode tabs (generate in the bar, radio in the menu) are one group with one active state, with no DOM (app.js applies it;
// unit-tested in site/test/unit.mjs). Generate opens the drawer on this page; radio is the page /radio. The drawer's open
// panel is the active mode, else the page's own (radio on /radio, and on /boxes/radio/, which is the same page): never two at once. (Compose was a third: it is generate's
// Advanced now.)

export const MODE_TABS = { generate: 'btn-generate', radio: 'lnk-radio' };

/** The active mode for the open drawer panel (or null) and the page's path: 'generate' | 'radio' | null. */
export function activeMode(panel, pathname) {
  if (panel && Object.prototype.hasOwnProperty.call(MODE_TABS, panel)) return panel;
  return /^(\/boxes)?\/radio(\/|$)/.test(pathname || '') ? 'radio' : null;
}

/** The tabs' state for a mode: {tabId: 'true' | 'false'} for aria-expanded (the drawer's) and aria-current (a page's). */
export function modeStates(mode) {
  const out = {};
  for (const [m, id] of Object.entries(MODE_TABS)) out[id] = m === mode;
  return out;
}
