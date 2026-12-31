// The page's preferences in localStorage, under their BeatScript names, each read from the key it had before the rename
// when the new one is not there yet, so no setting is lost across the deploy. (rename-to-beatscript: keep. This file
// spells the old keys on purpose.)
//
//   prefGet(name, dflt)   the new key; else the old key, copied to the new one; else dflt
//   prefSet(name, value)  the new key (the old one is left as it was: a rollback still finds the value it knew)
//   prefRemove(name)      both keys, so a cleared value does not come back from the old one
//
// The account key is not a preference and is not here: localStorage `btw-ed25519-v1` and IndexedDB `btw-keys` keep their
// names for good (auth.js).

/** name -> [the key, the key before the rename] */
export const PREFS = Object.freeze({
  follow: ['beatscript-follow', 'btw-follow'],
  level: ['beatscript-level', 'btw-level'],
  betaEmail: ['beatscript_beta_email', 'btw_beta_email'],
  source: ['beatscript-source', 'btw-source'],
  // the radio player's "Play from" (auto, render, live): new with the player, so its old key was never written
  radioMode: ['beatscript.radioMode', 'btw.radioMode'],
  // the editor's view, code or blocks (blocks.js): new with Blocks, so its old key was never written
  editorView: ['beatscript.editorView', 'btw.editorView'],
  // set once the first Blocks edit of a non-canonical text has said it reformats (blocks.js FORMAT_NOTE)
  blocksFormatNoted: ['beatscript.blocksFormatNoted', 'btw.blocksFormatNoted'],
  // the Blocks look (classic, a, b, c) and whether its landing sounds are on (blocks.js, blocks-theme.js): new with themes
  blocksTheme: ['beatscript.blocksTheme', 'btw.blocksTheme'],
  blocksSound: ['beatscript.blocksSound', 'btw.blocksSound'],
  // '1' once the code view was chosen over the landing's player (landing.js: See the code; hide code removes it): new with the
  // landing, so its old key was never written
  codeSeen: ['beatscript.codeSeen', 'btw.codeSeen'],
  // '1' once the page said that the server keeps a program it streams (app.js ensureStored: once per visitor): new with that
  // short toast, so its old key was never written
  storeNoted: ['beatscript.storeNoted', 'btw.storeNoted'],
  // the side panel's width in px, once it was dragged (drawer-size.js): new with its handle, so its old key was never written
  drawerWidth: ['beatscript.drawerWidth', 'btw.drawerWidth'],
  // the listener's auto master switch, 'on' or 'off' (auto-master.js): new with it, so its old key was never written
  autoMaster: ['beatscript.autoMaster', 'btw.autoMaster'],
  // the listener's EQ, "low,mid,high" in dB (listener-eq.js): new with it, so its old key was never written
  listenerEq: ['beatscript.listenerEq', 'btw.listenerEq'],
});

const local = () => { try { return globalThis.localStorage || null; } catch { return null; } };

function keys(name) {
  const k = PREFS[name];
  if (!k) throw new Error(`no preference ${name}`);
  return k;
}

export function prefGet(name, dflt = null, storage = local()) {
  const [key, legacy] = keys(name);
  if (!storage) return dflt;
  try {
    const v = storage.getItem(key);
    if (v != null) return v;
    const old = storage.getItem(legacy);
    if (old == null) return dflt;
    try { storage.setItem(key, old); } catch { /* full or private: the old key still answers */ }
    return old;
  } catch {
    return dflt;
  }
}

export function prefSet(name, value, storage = local()) {
  const [key] = keys(name);
  if (!storage) return;
  try { storage.setItem(key, String(value)); } catch { /* private window */ }
}

export function prefRemove(name, storage = local()) {
  if (!storage) return;
  for (const k of keys(name)) {
    try { storage.removeItem(k); } catch { /* private window */ }
  }
}
