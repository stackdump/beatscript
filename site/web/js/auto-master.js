// The listener's switch for the auto master (docs/beatscript/auto-master.md): one setting for the site (the editor's sound
// settings, which the radio follows; an embed has its own), on by default, kept in this browser. The program does not change: a live engine plays on
// without the stage at once (engine.js `autoMaster`), and a render made without it is a render of its own (api.js `renderUrl`).

import { prefGet, prefSet } from './prefs.js';

export const autoMasterOn = () => prefGet('autoMaster', 'on') !== 'off';

/** Wire a checkbox: it shows the setting, keeps it, and calls `onChange(on)`. */
export function autoMasterSwitch(box, onChange = () => {}) {
  if (!box) return;
  box.checked = autoMasterOn();
  box.addEventListener('change', () => {
    prefSet('autoMaster', box.checked ? 'on' : 'off');
    onChange(box.checked);
  });
}
