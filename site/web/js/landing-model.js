// The landing's pure parts (no DOM): whether a page load shows the hero (the player a new visitor sees in place of the
// editor), what the hero says of the program in the editor (its name, and a line with its genre, seed and tempo), where the
// song is while it plays, and the request "Another one" and the genre picker send the seeded generator. landing.js is the
// DOM; tested in site/test/landing-unit.mjs.

import { cleanName } from './util.js';
import { genRequest, randomSeed } from './generate-model.js';

/** The page's own paths (the server serves index.html at `/`; `/p` is a shared link's page, which opens in the code view). */
const HOME_PATHS = ['/', '/index.html'];

/** The query keys that open something in the editor: a stored program, an example, what was shared into the installed app. */
const OPENS = ['cid', 'example'];
const SHARED = ['share_url', 'share_text', 'share_title'];

/**
 * Whether this page load shows the hero. It does for a visitor on `/` with nothing to open (no `#link`, no `?cid=`, no
 * `?example=`, nothing shared into the installed app), not in record mode or the stage view, who has not opened the code view
 * (the `codeSeen` preference). A `?view=code|blocks|timeline` asks for the code view; `?wasm=off` has no sound to offer.
 *   pathname, search, hash  location's
 *   codeSeen                prefGet('codeSeen'): '1' once the code view was chosen
 *   record, stage           the page's mode (stage-model.js pageMode)
 */
export function heroShows({ pathname = '/', search = '', hash = '', codeSeen = null, record = false, stage = false } = {}) {
  if (record || stage) return false;
  if (!HOME_PATHS.includes(pathname || '/')) return false;
  if (String(hash || '').length > 1) return false;
  const q = new URLSearchParams(search || '');
  if (OPENS.some((k) => q.get(k))) return false;
  if (SHARED.some((k) => q.has(k))) return false;
  if (/^(code|blocks|timeline)$/.test(q.get('view') || '')) return false;
  if (q.get('wasm') === 'off') return false;
  return codeSeen !== '1';
}

/** A program's `#! key: value` header (the `#!` lines at its top), keys lower-cased: `{name, genre, seed, generator, ...}`. */
export function headerOf(text) {
  const out = {};
  for (const line of String(text || '').split('\n')) {
    if (!line.startsWith('#!')) break;
    const m = /^#!\s*([A-Za-z][\w-]*)\s*:\s*(.*?)\s*$/.exec(line);
    if (m && !(m[1].toLowerCase() in out)) out[m[1].toLowerCase()] = m[2];
  }
  return out;
}

/** Genres whose names are not a word to capitalise. */
const GENRE_WORDS = Object.freeze({ dnb: 'Drum and bass', edm: 'EDM', lofi: 'Lo-fi', bossa: 'Bossa nova' });

/** A genre as a person reads it: `trance` -> `Trance`, `dnb` -> `Drum and bass`; '' for none. */
export function genreLabel(genre) {
  const g = cleanName(genre, 40).toLowerCase();
  if (!g) return '';
  return GENRE_WORDS[g] || g[0].toUpperCase() + g.slice(1);
}

/** A program's tempo: the check's (report.tempo) when there is one, else the text's first `tempo N` line; null if neither. */
export function tempoOf(text, report) {
  const t = report && Number(report.tempo);
  if (t > 0) return t;
  const m = /^\s*tempo\s+(\d+(?:\.\d+)?)\b/m.exec(String(text || ''));
  return m ? Number(m[1]) : null;
}

const sentence = (s) => (s ? s[0].toUpperCase() + s.slice(1) : s);
const reEscape = (s) => s.replace(/[.*+?^$()|[\]{}\\]/g, '\\$&');

/**
 * What the hero says of a program: `{title, line, genre, seed}`.
 *   text      the program
 *   title     an example's title, when the editor holds an example (`trance 138, radio edit`): the most readable name
 *   name      the name the page has for it otherwise (the generator's `trance · Phantom Drift`, a stored program's)
 *   tempo     its tempo (tempoOf)
 *   fallback  what to call it with no name at all (the page's programName)
 * The title: the example's, else the program's `#! name:`, else `name`, else `fallback`; with a leading `<genre> · ` taken off
 * (the line says the genre), a slug's dashes made spaces, and a capital first letter. The line: the genre, the seed when the
 * header has one (a generated track), and the tempo: `Trance · 138 BPM`, `Trance · seed 4821 · 140 BPM`.
 */
export function heroLabel({ text = '', title = '', name = '', tempo = null, fallback = '' } = {}) {
  const hd = headerOf(text);
  const genre = cleanName(hd.genre || '', 40).toLowerCase();
  const seed = cleanName(hd.seed || '', 24);
  let t = cleanName(title || hd.name || name || '') || '';
  if (genre) t = t.replace(new RegExp(`^${reEscape(genre)}\\s*·\\s*`, 'i'), '');
  if (t && !/\s/.test(t) && /[-_]/.test(t)) t = t.replace(/[-_]+/g, ' ').trim();
  if (!t) t = cleanName(fallback || '') || (genre ? `${genreLabel(genre)}${seed ? `, seed ${seed}` : ''}` : 'Untitled');
  const bpm = Number(tempo) > 0 ? `${Math.round(Number(tempo) * 10) / 10} BPM` : '';
  const line = [genreLabel(genre), seed ? `seed ${seed}` : '', bpm].filter(Boolean).join(' · ');
  return { title: sentence(t), line, genre, seed };
}

/** The genre the hero's picker shows: the program's own when the generator has it, else the last one picked, else trance. */
export function pickerGenre(programGenre, last, genres) {
  const list = Array.isArray(genres) ? genres : [];
  const g = String(programGenre || '').toLowerCase();
  if (list.includes(g)) return g;
  if (list.includes(last)) return last;
  return list.includes('trance') ? 'trance' : list[0] || 'trance';
}

/** "Another one" and a genre pick: the seeded generator's request for a fresh random seed in `genre`, standard length. */
export function anotherRequest(genre, rand = Math.random) {
  return genRequest({ genre, seed: randomSeed(rand), length: 'standard' });
}

/**
 * Where the song is, from the header's model (header-model.js headerModel) while it plays: `{text, fraction}`.
 * `drop · bar 3 of 72`; `bar 5` for a program with no song length; '' (and 0) when nothing plays.
 */
export function whereNow(hm) {
  if (!hm || !hm.running) return { text: '', fraction: 0 };
  const bar = hm.songBars && hm.songBar != null ? `bar ${hm.songBar} of ${hm.songBars}` : hm.bar != null ? `bar ${hm.bar}` : '';
  const text = [hm.section ? String(hm.section) : '', bar].filter(Boolean).join(' · ');
  const raw = hm.songBars && hm.songBar != null ? (hm.songBar - 1) / hm.songBars : Number(hm.progress) || 0;
  return { text, fraction: Math.min(1, Math.max(0, raw)) };
}
