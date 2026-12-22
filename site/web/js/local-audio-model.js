// Your audio, the rules (docs/beatscript/audio.md "In the browser"): the limits, the lines a program needs, and the words the page
// says. No DOM, no storage and no audio, so Node can test it (site/test/local-audio-unit.mjs). local-audio.js has the rest.
//
// THE RULE OF THIS FEATURE: a person's audio never leaves the browser. Nothing in local-audio*.js or audio-deck.js calls api.js, fetch or
// anything else that sends; site/test/local-audio-unit.mjs reads the files for it, and site/test/local-audio-browser.mjs watches a
// real browser's requests for the audio, its name and its hash.

/** Decoded sound is 32-bit floats: a minute of stereo at 48 kHz is 23 MB. What a program's recordings may take together. */
export const LIMITS = Object.freeze({
  desktop: Object.freeze({ decoded: 256 * 1024 * 1024, file: 400 * 1024 * 1024 }),
  phone: Object.freeze({ decoded: 96 * 1024 * 1024, file: 120 * 1024 * 1024 }),
});

/** A phone or a tablet: a page there is closed by the system, not slowed, when it takes too much. `env` is what the browser says. */
export function limitsFor(env = {}) {
  const small = env.mobile === true || (env.coarse === true && env.hover !== true) || (env.memory > 0 && env.memory <= 2);
  return small ? LIMITS.phone : LIMITS.desktop;
}

export function decodedBytes(seconds, channels, sampleRate) {
  return Math.ceil(seconds * sampleRate) * Math.min(2, Math.max(1, channels)) * 4;
}

const mb = (n) => `${Math.max(1, Math.round(n / (1024 * 1024)))} MB`;

/** `3:07` */
export function clockTime(seconds) {
  const s = Math.max(0, Math.round(seconds));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
}

/** Why a file will not do, or null. Say what to do about it: a trimmed loop always fits. `held`: bytes other recordings of the program take. */
export function tooLarge({ size = 0, seconds = 0, channels = 2, sampleRate = 48000, held = 0 }, limits) {
  if (size > limits.file) return `This file is ${mb(size)}. The most this device takes is ${mb(limits.file)}. Use a shorter file, or cut the part you want.`;
  const need = decodedBytes(seconds, channels, sampleRate);
  if (seconds > 0 && held + need > limits.decoded) {
    const most = Math.floor((limits.decoded - held) / decodedBytes(1, channels, sampleRate));
    return `This audio is ${clockTime(seconds)} long and needs ${mb(need)} of memory once it is unpacked. ${held ? `The program's other audio takes ${mb(held)}, and the` : 'The'} most on this device is ${mb(limits.decoded)}${most > 0 ? `, about ${clockTime(most)} of it` : ''}. Cut it to the part you want and add that.`;
  }
  return null;
}

/** Hex of a digest. */
export function hex(buffer) {
  return [...new Uint8Array(buffer)].map((b) => b.toString(16).padStart(2, '0')).join('');
}

/** The names a text already gives (`let NAME`, `section NAME`, `def NAME` ...), so that a new one is not theirs. */
function taken(text) {
  return new Set([...String(text).matchAll(/^\s*(?:let|def|section|sample|loop)\s+([A-Za-z][\w-]*)/gm)].map((m) => m[1]));
}

/**
 * A name for a recording in a program. Never the file's name: a program's text may be sent somewhere one day, and a file name can say more
 * than its owner means.
 */
export function freeName(text) {
  const has = taken(text);
  if (!has.has('mytape')) return 'mytape';
  let n = 2;
  while (has.has(`mytape${n}`)) n++;
  return `mytape${n}`;
}

/** The `let` line for a file, in the language's own syntax (docs/beatscript/audio.md "An audio value"). */
export function letLine({ name, hash, bpm = null, offset = null }) {
  return `let ${name} = audio "sha256:${hash}"${bpm > 0 ? ` bpm ${+(+bpm).toFixed(3)}` : ''}${offset > 0 ? ` offset ${+(+offset).toFixed(3)}s` : ''}`;
}

/** The name a program gives this file, or null when it does not name it. */
export function nameIn(text, hash) {
  const m = String(text).match(new RegExp(`^\\s*let\\s+([A-Za-z][\\w-]*)\\s*=\\s*audio\\s+"sha256:${hash}"`, 'mi'));
  return m ? m[1] : null;
}

/**
 * Where the lines go: {from, text, name}, one insertion. After the header, the tempo and the other `let`s, before what plays. `use
 * restricted` comes with it when the program does not say it: a recording with no licence is its owner's, and the program is private.
 */
export function insertion(text, { hash, bpm, offset }) {
  const src = String(text);
  const name = freeName(src);
  const lines = src.split('\n');
  let at = 0; // the line the insertion goes before
  for (let i = 0; i < lines.length; i++) {
    const l = lines[i].trim();
    if (/^(?:#!|use\b|tempo\b|swing\b|key\b|import\b|let\b|cue\b|sample\b)/.test(l)) at = i + 1;
    else if (l !== '' && !l.startsWith('#')) break;
  }
  const use = /^\s*use\s+restricted\b/m.test(src) ? '' : 'use restricted\n';
  const from = lines.slice(0, at).join('\n').length + (at > 0 ? 1 : 0);
  const past = from > src.length; // the text ends without a new line after the last header line
  return { from: past ? src.length : from, text: `${past ? '\n' : ''}${use}${letLine({ name, hash, bpm, offset })}\n`, name };
}

/** The free deck a recording could play on: one the program does not use, else null. */
export function freeDeck(text) {
  for (const d of ['B', 'A']) if (!new RegExp(`^\\s*(?:at .*?:\\s*)?deck\\s+${d}\\s*:`, 'm').test(text)) return d;
  return null;
}

const short = (hash) => `${hash.slice(0, 8)}…`;

/** The strip's words when a program's audio is not here. `missing`: [{name, sha256}]. */
export function missingWords(missing) {
  const names = missing.map((m) => `${m.name || 'audio'} (sha256 ${short(m.sha256)})`);
  return missing.length === 1
    ? `This program needs an audio file that is not in this browser: ${names[0]}. The rest of the program plays without it.`
    : `This program needs ${missing.length} audio files that are not in this browser: ${names.join(', ')}. The rest of the program plays without them.`;
}

/** What went wrong with the browser's storage, in words. */
export function storageWords(err) {
  const n = err && err.name;
  if (n === 'QuotaExceededError') return 'This browser has no room left to keep the file, so it is here until you close this tab. Remove audio you do not need, or free some space, and add it again.';
  if (n === 'no-storage' || n === 'SecurityError' || n === 'InvalidStateError') return 'This browser does not let the page keep files (a private window, or its settings), so the file is here until you close this tab.';
  return 'The browser could not keep the file, so it is here until you close this tab.';
}
