// The mode tabs in the bar, with no DOM (app.js applies it; unit-tested in site/test/unit.mjs). Generate is the one there is: it opens the
// drawer on this page, and its tab is active while that panel is open. (Compose is generate's Advanced now, and the radio is the owl, a music box.)

export const MODE_TABS = { generate: 'btn-generate' };

/** The active mode for the open drawer panel (or null): 'generate' | null. */
export function activeMode(panel) {
  return panel && Object.prototype.hasOwnProperty.call(MODE_TABS, panel) ? panel : null;
}

/** The tabs' state for a mode: {tabId: true | false}. */
export function modeStates(mode) {
  const out = {};
  for (const [m, id] of Object.entries(MODE_TABS)) out[id] = m === mode;
  return out;
}
