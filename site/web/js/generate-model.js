// The ✦generate panel's pure parts (no DOM): the request the seeded generator takes, the `gen@N` call that names one
// part of what it prints, the seed a press uses (seedToUse) and stepping a seed to its neighbour, the genre kept in step with
// the program playing (followGenre), and reading a generated program's structure and roles.
// Tested in site/test/generate-unit.mjs.

import { LATEST_GENERATOR, LENGTHS } from './station-model.js';

export { LENGTHS };

/**
 * The lengths the generate panel offers: a station's (short, standard, long) and `loop`, a program made to repeat seamlessly
 * (the standard song's sections without intro or outro, each once, the arrange ending in `loop`). A station has no loop: its
 * tracks end, so the next can start.
 */
export const GEN_LENGTHS = [...LENGTHS, 'loop'];

/** The roles a generated part line can name (beatscript-api::generate's parts; the MCP generate tool's `part` enum). */
export const ROLES = ['kick', 'snare', 'hihat', 'clap', 'bass', 'melody', 'harmony', 'arp'];

const U32 = 0x1_0000_0000;

/**
 * A seed as given -> the generator's 32-bit seed, as beatscript-api::generate::seed_value computes it: a whole number is itself
 * (its low 32 bits), a word its FNV-1a hash (trimmed, lower-cased, over its UTF-8 bytes), so "sunrise" is one track.
 */
export function seedValue(seed) {
  const s = String(seed == null ? '' : seed).trim();
  if (/^\d+$/.test(s)) return Number(BigInt(s) & 0xffffffffn);
  let h = 0x811c9dc5;
  for (const b of new TextEncoder().encode(s.toLowerCase())) {
    h ^= b;
    h = Math.imul(h, 0x01000193) >>> 0;
  }
  return h >>> 0;
}

/** The neighbouring seed, `d` away: a number steps (wrapping in 32 bits); a word steps from its hash, which is the same track. */
export function stepSeed(seed, d) {
  const v = seedValue(String(seed).trim() || '1');
  return String((((v + d) % U32) + U32) % U32);
}

/** A random seed, 0 to 99999 (short enough to say aloud). */
export function randomSeed(rand = Math.random) {
  return String(Math.floor(rand() * 100000));
}

/**
 * The seed Generate & play uses: a fresh random one on every press, unless the seed was typed or stepped since the last
 * generation (`pinned`: the panel's Advanced seed box, its -1/+1, [ ] and Up/Down), then that one.
 */
export function seedToUse({ seed, pinned } = {}, rand = Math.random) {
  const s = String(seed == null ? '' : seed).trim();
  return pinned && s ? s : randomSeed(rand);
}

/**
 * The panel's genre, in step with the program playing (the landing's genre picker, a generated track's `#! genre:`): when the
 * program's genre is one the generator has and is not the one the panel last took from it (`fromProgram`), the panel takes it;
 * a genre picked in the panel stays until the program's genre changes. -> {genre, fromProgram}.
 */
export function followGenre({ genre, fromProgram = '' } = {}, programGenre, genres) {
  const g = String(programGenre || '').trim().toLowerCase();
  if (!Array.isArray(genres) || !genres.includes(g)) return { genre, fromProgram: '' };
  if (g === fromProgram) return { genre, fromProgram };
  return { genre: g, fromProgram: g };
}

/** The seed as a `gen@N` call can write it: a whole number or a NAME; any other word is written as its number (the same track). */
export function callSeed(seed) {
  const s = String(seed == null ? '' : seed).trim() || '1';
  if (/^\d+$/.test(s)) return String(seedValue(s));
  if (/^[A-Za-z_][A-Za-z0-9_]*$/.test(s)) return s;
  return String(seedValue(s));
}

/**
 * The request beatscript_generate / POST /api/generate take. `bpm` and `key` (the panel's Advanced; empty: the genre's) are sent
 * only when given, so a request without them, and its program, are the ones every earlier request made.
 */
export function genRequest({ genre, seed, length, ending, bpm, key }) {
  const r = { genre: genre || 'techno', seed: String(seed == null ? '' : seed).trim() || '1', length: GEN_LENGTHS.includes(length) ? length : 'standard' };
  // `end` (the default) is left out so the request, and the program, are the ones every earlier request made; a loop length
  // always loops, so it says no ending
  if (ending === 'loop' && r.length !== 'loop') r.ending = 'loop';
  const b = typeof bpm === 'string' ? (bpm.trim() ? Number(bpm) : NaN) : Number(bpm);
  if (bpm != null && Number.isFinite(b) && b > 0) r.bpm = b;
  const k = String(key == null ? '' : key).trim();
  if (k) r.key = k;
  return r;
}

/**
 * `gen@8 techno seed=42 section=drop part=bass` (with ` length=L` unless it is standard): one part of one section, as a reference.
 * The version is the latest (station-model.js LATEST_GENERATOR), the one Generate makes its track with, so the call names a part of
 * the track the panel shows.
 * A loop's sections are the standard song's, so its parts are named by the standard song's call (no `length=`).
 */
export function genCall({ genre, seed, length, section, part }) {
  let s = `${LATEST_GENERATOR} ${genre || 'techno'} seed=${callSeed(seed)}`;
  if (length && length !== 'standard' && LENGTHS.includes(length)) s += ` length=${length}`;
  if (section) s += ` section=${section}`;
  if (part) s += ` part=${part}`;
  return s;
}

/** A check report -> {sections: [{name, bars}] in play order, bars: the song's bars}. */
export function structureOf(report) {
  const secs = (report && Array.isArray(report.sections) ? report.sections : []).map((x) => ({ name: String(x.name), bars: Number(x.bars) || 0 }));
  const bars = report && Number.isFinite(report.song_bars) ? report.song_bars : secs.reduce((a, x) => a + x.bars, 0);
  return { sections: secs, bars };
}

/** The roles a part line names: `deck A: kick pulse | snare backbeat` -> ['kick', 'snare']. */
function lineRoles(line) {
  const m = /^\s*deck\s+[AB]\s*:\s*(.*)$/.exec(line);
  if (!m) return [];
  return m[1].split('|').map((p) => p.trim().split(/\s+/)[0]).filter((r) => ROLES.includes(r));
}

/**
 * The roles that play in one section of a generated program, in ROLES order. A section's lines are part lines
 * (`deck A: ...`) and calls of the program's `def`s (`groove(pulse, hats)`), whose bodies are part lines.
 */
export function rolesIn(text, section) {
  const lines = String(text || '').split('\n');
  const defs = new Map();
  let cur = null; // {kind: 'def'|'section', name, depth}
  const found = new Set();
  for (const raw of lines) {
    const line = raw.replace(/#.*$/, '');
    if (!cur) {
      const d = /^def\s+([A-Za-z_][\w-]*)\s*\(/.exec(line);
      const s = /^section\s+([A-Za-z_][\w-]*)\b/.exec(line);
      if (d && line.includes('{')) { cur = { kind: 'def', name: d[1], depth: 1 }; defs.set(d[1], new Set()); continue; }
      if (s && line.includes('{')) { cur = { kind: 'section', name: s[1], depth: 1 }; continue; }
      continue;
    }
    const opens = (line.match(/\{/g) || []).length;
    const closes = (line.match(/\}/g) || []).length;
    if (cur.depth === 1) {
      if (cur.kind === 'def') for (const r of lineRoles(line)) defs.get(cur.name).add(r);
      else if (cur.name === section) {
        for (const r of lineRoles(line)) found.add(r);
        const call = /^\s*([A-Za-z_][\w-]*)\s*\(/.exec(line);
        if (call && defs.has(call[1])) for (const r of defs.get(call[1])) found.add(r);
      }
    }
    cur.depth += opens - closes;
    if (cur.depth <= 0) cur = null;
  }
  return ROLES.filter((r) => found.has(r));
}

/** The genre the panel opens on with nothing remembered and no genre in the program: the landing's (landing-model.js pickerGenre). */
export const DEFAULT_GENRE = 'trance';

/**
 * The panel's remembered inputs (localStorage `beatscript.gen`), each checked: a bad value takes the default. The seed is not
 * remembered: each visit starts on a random one (and Generate & play rolls a new one each press: seedToUse). BPM and key are
 * the page's only (empty: the genre's). `pinned`: the seed was typed or stepped since the last generation.
 */
export function loadGenState(store, genres) {
  let v = {};
  try { v = JSON.parse((store && store.getItem('beatscript.gen')) || '{}') || {}; } catch { v = {}; }
  return {
    genre: genres.includes(v.genre) ? v.genre : genres.includes(DEFAULT_GENRE) ? DEFAULT_GENRE : genres[0],
    seed: randomSeed(),
    pinned: false,
    length: GEN_LENGTHS.includes(v.length) ? v.length : 'standard',
    ending: v.ending === 'loop' ? 'loop' : 'end',
    bpm: '',
    key: '',
    section: typeof v.section === 'string' ? v.section : '',
    part: ROLES.includes(v.part) ? v.part : '',
    fromProgram: '',
  };
}

export function saveGenState(store, st) {
  try { if (store) store.setItem('beatscript.gen', JSON.stringify({ genre: st.genre, length: st.length, ending: st.ending, section: st.section, part: st.part })); } catch { /* private mode */ }
}
