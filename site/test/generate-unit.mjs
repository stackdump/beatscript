// Unit tests for the ✦generate panel's pure parts (site/web/js/generate-model.js). No npm: node:test.
//   node --test site/test/generate-unit.mjs
// Where the real wasm is built (site/web/wasm) the roles and the structure are also read off real generated programs.

import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const web = path.join(here, '..', 'web');
const M = await import(pathToFileURL(path.join(web, 'js', 'generate-model.js')).href);
const { LATEST_GENERATOR } = await import(pathToFileURL(path.join(web, 'js', 'station-model.js')).href);

let wasm = null;
{
  const glue = path.join(web, 'wasm', 'beatscript.js');
  if (fs.existsSync(glue) && !process.env.BEATSCRIPT_MOCK_WASM) {
    const m = await import(pathToFileURL(glue).href);
    m.initSync({ module: fs.readFileSync(path.join(web, 'wasm', 'beatscript_bg.wasm')) });
    if (typeof m.beatscript_generate === 'function') wasm = m;
  }
}

test('generate: a seed value is the number itself, or the FNV-1a hash of the word (beatscript-api::generate::seed_value)', () => {
  assert.equal(M.seedValue('42'), 42);
  assert.equal(M.seedValue(' 42 '), 42);
  assert.equal(M.seedValue('4294967296'), 0); // the low 32 bits, as the Rust masks a u64
  assert.equal(M.seedValue('4294967338'), 42);
  // FNV-1a 32 of "a" is 0xe40c292c; a word is trimmed and lower-cased first
  assert.equal(M.seedValue('a'), 0xe40c292c);
  assert.equal(M.seedValue(' A '), 0xe40c292c);
  assert.equal(M.seedValue('sunrise'), M.seedValue('SunRise'));
});

test('generate: the seed steps to its neighbour, wrapping in 32 bits; a word steps from its hash', () => {
  assert.equal(M.stepSeed('42', 1), '43');
  assert.equal(M.stepSeed('42', -1), '41');
  assert.equal(M.stepSeed('0', -1), '4294967295');
  assert.equal(M.stepSeed('4294967295', 1), '0');
  assert.equal(M.stepSeed('a', 1), String(0xe40c292c + 1));
  assert.equal(M.stepSeed('', 1), '2'); // an empty seed is the generator's default, 1
});

test('generate: a random seed is a whole number under 100000', () => {
  assert.equal(M.randomSeed(() => 0), '0');
  assert.equal(M.randomSeed(() => 0.999999), '99999');
  assert.match(M.randomSeed(), /^\d{1,5}$/);
});

test('generate: Generate & play rolls a new seed each press, unless the seed was typed or stepped since the last one', () => {
  const r = () => 0.4821;
  assert.equal(M.seedToUse({ seed: '42', pinned: false }, r), '48210', 'not pinned: a fresh random seed, whatever the box says');
  assert.equal(M.seedToUse({ seed: '42', pinned: true }, r), '42', 'typed or stepped: that seed');
  assert.equal(M.seedToUse({ seed: ' sunrise ', pinned: true }, r), 'sunrise', 'a word is a seed too');
  assert.equal(M.seedToUse({ seed: '  ', pinned: true }, r), '48210', 'an empty box is not a seed');
  assert.equal(M.seedToUse({}, r), '48210');
  assert.match(M.seedToUse({ pinned: false }), /^\d{1,5}$/);
});

test('generate: the panel\'s genre follows the program playing (the landing\'s picker), and a pick in the panel stays until it changes', () => {
  const g = ['techno', 'house', 'trance'];
  // a new program in a genre the generator has: the panel takes it
  assert.deepEqual(M.followGenre({ genre: 'techno', fromProgram: '' }, 'trance', g), { genre: 'trance', fromProgram: 'trance' });
  assert.deepEqual(M.followGenre({ genre: 'techno', fromProgram: '' }, 'Trance', g), { genre: 'trance', fromProgram: 'trance' });
  // the same program's genre again: a genre picked in the panel since stays
  assert.deepEqual(M.followGenre({ genre: 'house', fromProgram: 'trance' }, 'trance', g), { genre: 'house', fromProgram: 'trance' });
  // the program changes genre (the landing generated a techno track): the panel follows
  assert.deepEqual(M.followGenre({ genre: 'house', fromProgram: 'trance' }, 'techno', g), { genre: 'techno', fromProgram: 'techno' });
  // no genre, or one the generator does not have: the panel keeps its own, and follows the next one that comes
  assert.deepEqual(M.followGenre({ genre: 'house', fromProgram: 'trance' }, '', g), { genre: 'house', fromProgram: '' });
  assert.deepEqual(M.followGenre({ genre: 'house', fromProgram: 'trance' }, 'polka', g), { genre: 'house', fromProgram: '' });
  assert.deepEqual(M.followGenre({ genre: 'house', fromProgram: '' }, 'trance', g), { genre: 'trance', fromProgram: 'trance' });
});

test('generate: BPM and key (Advanced, what compose had) are sent only when given; empty is the genre\'s', () => {
  assert.deepEqual(M.genRequest({ genre: 'house', seed: '7', length: 'standard', bpm: '', key: '' }), { genre: 'house', seed: '7', length: 'standard' });
  assert.deepEqual(M.genRequest({ genre: 'house', seed: '7', length: 'standard', bpm: '124', key: ' am ' }), { genre: 'house', seed: '7', length: 'standard', bpm: 124, key: 'am' });
  assert.deepEqual(M.genRequest({ genre: 'house', seed: '7', bpm: 90.5 }), { genre: 'house', seed: '7', length: 'standard', bpm: 90.5 });
  assert.deepEqual(M.genRequest({ genre: 'house', seed: '7', bpm: 'fast' }), { genre: 'house', seed: '7', length: 'standard' }, 'not a number: the genre\'s');
  assert.deepEqual(M.genRequest({ genre: 'house', seed: '7', bpm: '0' }), { genre: 'house', seed: '7', length: 'standard' });
  // the call that names a part does not carry them: a reference is fitted to the program it is in
  assert.equal(M.genCall({ genre: 'house', seed: '7', section: 'drop', part: 'bass', bpm: '124', key: 'am' }), `${LATEST_GENERATOR} house seed=7 section=drop part=bass`);
});

test('generate: the request and the call say the same inputs; length is written only when not standard', () => {
  assert.deepEqual(M.genRequest({ genre: 'house', seed: ' 7 ', length: 'long' }), { genre: 'house', seed: '7', length: 'long' });
  assert.deepEqual(M.genRequest({ genre: '', seed: '', length: 'huge' }), { genre: 'techno', seed: '1', length: 'standard' });
  // the ending: `end` is the default and is not sent (the request, and so the program and its CID, are the old ones); `loop` is
  assert.deepEqual(M.genRequest({ genre: 'house', seed: '7', length: 'long', ending: 'end' }), { genre: 'house', seed: '7', length: 'long' });
  assert.deepEqual(M.genRequest({ genre: 'house', seed: '7', length: 'long', ending: 'loop' }), { genre: 'house', seed: '7', length: 'long', ending: 'loop' });
  assert.deepEqual(M.genRequest({ ending: 'forever' }), { genre: 'techno', seed: '1', length: 'standard' });
  assert.equal(M.genCall({ genre: 'techno', seed: '42', length: 'standard', section: 'drop', part: 'bass' }), `${LATEST_GENERATOR} techno seed=42 section=drop part=bass`);
  assert.equal(M.genCall({ genre: 'house', seed: '7', length: 'short', section: 'intro', part: 'kick' }), `${LATEST_GENERATOR} house seed=7 length=short section=intro part=kick`);
  // a NAME seed is written as it is; any other word as its number (the same track)
  assert.equal(M.genCall({ genre: 'techno', seed: 'sunrise' }), `${LATEST_GENERATOR} techno seed=sunrise`);
  assert.equal(M.genCall({ genre: 'techno', seed: 'two words' }), `${LATEST_GENERATOR} techno seed=${M.seedValue('two words')}`);
});

test('generate: the roles of a section come from its part lines and the defs it calls', () => {
  const text = [
    '#! generator: seeded@2',
    'def groove(k, h) {',
    '  deck A: kick $k | snare every(4, [fill], backbeat) | hihat $h vel=70..100',
    '}',
    'def band(m) {',
    '  deck B: bass bassline | harmony chords voice-lead=on | melody $m',
    '}',
    'section intro 8 bars {',
    '  master: filter lp 400 -> 2000 over 8 bars exp',
    '  deck A: kick pulse | hihat degrade(hats, 0.4, 3) vel=60..90',
    '}',
    'section drop 16 bars {',
    '  groove(pulse, hats)',
    '  band(lead)',
    '  evolve every 4 bars {',
    '    deck B: arp arps',
    '  }',
    '}',
    'section break 8 bars {',
    '  deck B: harmony chords | arp arps inst=pluck',
    '}',
  ].join('\n');
  assert.deepEqual(M.rolesIn(text, 'intro'), ['kick', 'hihat']);
  assert.deepEqual(M.rolesIn(text, 'drop'), ['kick', 'snare', 'hihat', 'bass', 'melody', 'harmony']);
  assert.deepEqual(M.rolesIn(text, 'break'), ['harmony', 'arp']);
  assert.deepEqual(M.rolesIn(text, 'nowhere'), []);
});

test('generate: the structure is the check report\'s sections in play order and its bars', () => {
  const s = M.structureOf({ sections: [{ name: 'intro', start: 0, bars: 8 }, { name: 'drop', start: 8, bars: 16 }], song_bars: 24 });
  assert.deepEqual(s, { sections: [{ name: 'intro', bars: 8 }, { name: 'drop', bars: 16 }], bars: 24 });
  assert.deepEqual(M.structureOf(null), { sections: [], bars: 0 });
});

test('generate: the loop length is offered, sends no ending, and names its parts by the standard song\'s call', () => {
  assert.deepEqual(M.GEN_LENGTHS, ['short', 'standard', 'long', 'loop']);
  assert.ok(!M.LENGTHS.includes('loop'), 'a station has no loop length');
  assert.deepEqual(M.genRequest({ genre: 'house', seed: '7', length: 'loop' }), { genre: 'house', seed: '7', length: 'loop' });
  assert.deepEqual(M.genRequest({ genre: 'house', seed: '7', length: 'loop', ending: 'loop' }), { genre: 'house', seed: '7', length: 'loop' });
  assert.equal(M.genCall({ genre: 'house', seed: '7', length: 'loop', section: 'chorus', part: 'bass' }), `${LATEST_GENERATOR} house seed=7 section=chorus part=bass`);
  const mem = (v) => ({ getItem: () => v, setItem() {} });
  assert.equal(M.loadGenState(mem('{"length":"loop"}'), ['techno']).length, 'loop');
});

test('generate: a loop from the real generator ends its arrange in loop, has no intro or outro, and is the same every time', { skip: !wasm }, () => {
  for (const [genre, seed] of [['techno', '42'], ['house', '7'], ['jazz', 'dusk'], ['dnb', '1234']]) {
    const req = JSON.stringify(M.genRequest({ genre, seed, length: 'loop' }));
    const r = JSON.parse(wasm.beatscript_generate(req));
    assert.ok(r.ok, `${genre} ${seed}: ${r.error || ''}`);
    assert.equal(r.length, 'loop');
    const lines = r.text.trimEnd().split('\n');
    assert.equal(lines.at(-1), 'loop', `${genre} ${seed}: ends in loop`);
    assert.match(lines.at(-2), /^arrange /);
    assert.ok(!/\b(intro|outro)\b/.test(lines.at(-2)), lines.at(-2));
    assert.ok(!lines.some((l) => l.trim() === 'end'), 'no end');
    assert.equal(JSON.parse(wasm.beatscript_generate(req)).cid, r.cid);
    // its parts' references are the standard song's, and they check
    for (const name of new Set(M.structureOf(r.check).sections.map((x) => x.name))) {
      for (const part of M.rolesIn(r.text, name)) {
        const call = M.genCall({ genre, seed, length: 'loop', section: name, part });
        const c = JSON.parse(wasm.beatscript_check(`tempo ${r.bpm}\nkey ${r.key}\nlet borrowed = ${call}\ndeck A: kick borrowed\n`));
        assert.equal((c.diagnostics || []).filter((d) => d.severity === 'error').length, 0, call);
      }
    }
  }
});

test('generate: the remembered inputs are checked, a bad one takes the default; the seed is a new random one each visit', () => {
  const mem = (v) => ({ getItem: () => v, setItem() {} });
  const g = ['techno', 'house', 'trance'];
  const st = M.loadGenState(mem(JSON.stringify({ genre: 'house', seed: '9', length: 'long', section: 'drop', part: 'bass' })), g);
  assert.match(st.seed, /^\d{1,5}$/);
  assert.deepEqual({ ...st, seed: 'x' }, { genre: 'house', seed: 'x', pinned: false, length: 'long', ending: 'end', bpm: '', key: '', section: 'drop', part: 'bass', fromProgram: '' });
  const bad = M.loadGenState(mem('{"genre":"polka","seed":"","length":"x","part":"tuba"}'), g);
  assert.equal(bad.genre, 'trance', 'the landing\'s genre');
  assert.equal(bad.length, 'standard');
  assert.equal(bad.part, '');
  assert.equal(bad.ending, 'end');
  assert.equal(bad.pinned, false);
  assert.match(bad.seed, /^\d+$/);
  assert.equal(M.loadGenState(mem('not json'), g).genre, 'trance');
  assert.equal(M.loadGenState(mem('{}'), ['techno', 'house']).genre, 'techno', 'no trance in the list: its first genre');
  assert.equal(M.DEFAULT_GENRE, 'trance');
  let saved = null;
  M.saveGenState({ setItem: (k, v) => { saved = [k, JSON.parse(v)]; } }, { genre: 'house', seed: '3', length: 'short', section: 'intro', part: 'kick', bpm: '120', key: 'am' });
  assert.deepEqual(saved, ['beatscript.gen', { genre: 'house', length: 'short', section: 'intro', part: 'kick' }], 'no seed, BPM or key: those are the page\'s');
});

test('generate: against the real generator, every section\'s roles make a gen@N call that checks', { skip: !wasm }, () => {
  for (const [genre, seed, length] of [['techno', '42', 'standard'], ['house', '7', 'short'], ['dnb', 'sunrise', 'long']]) {
    const r = JSON.parse(wasm.beatscript_generate(JSON.stringify(M.genRequest({ genre, seed, length }))));
    assert.ok(r.ok, `${genre} ${seed}: ${r.error || ''}`);
    const { sections } = M.structureOf(r.check);
    assert.ok(sections.length >= 2, `${genre} ${seed} has sections`);
    // the step to the neighbour is a different program
    const n = JSON.parse(wasm.beatscript_generate(JSON.stringify(M.genRequest({ genre, seed: M.stepSeed(seed, 1), length }))));
    assert.notEqual(n.cid, r.cid);
    let calls = 0;
    for (const name of new Set(sections.map((x) => x.name))) {
      const roles = M.rolesIn(r.text, name);
      for (const part of roles) {
        const call = M.genCall({ genre, seed, length, section: name, part });
        const prog = `tempo ${r.bpm}\nkey ${r.key}\nlet borrowed = ${call}\ndeck A: kick borrowed\n`;
        const c = JSON.parse(wasm.beatscript_check(prog));
        const errs = (c.diagnostics || []).filter((d) => d.severity === 'error');
        assert.equal(errs.length, 0, `${call}: ${errs.map((d) => d.message).join('; ')}`);
        calls++;
      }
    }
    assert.ok(calls > 0, `${genre} ${seed}: some part to reference`);
  }
});

// ---- no default of the page lags the generator (crates/beatscript-api/tests/default_generator.rs reads the sources; this calls them) ----

const js = (name) => import(pathToFileURL(path.join(web, 'js', name)).href);
/** Every generator version a text names, `gen@8` and `seeded@8` alike. */
const versionsIn = (text) => [...String(text).matchAll(/\b(?:gen|seeded)@(\d+)/g)].map((m) => `gen@${m[1]}`);

test('defaults: everything the page starts or writes for a visitor who chose nothing is on the latest generator', async () => {
  const sm = await js('station-model.js');
  const { GENERATOR_VERSION } = await js('generator-version.js');
  assert.equal(LATEST_GENERATOR, `gen@${GENERATOR_VERSION}`);
  // the radio: its default station, the same retuned by the page's own writer, and what a player with no station opens on
  assert.deepEqual(versionsIn(sm.DEFAULT_STATION), [LATEST_GENERATOR]);
  assert.deepEqual(versionsIn(sm.initialState().text), [LATEST_GENERATOR]);
  for (const genre of sm.SEEDED_GENRES) assert.deepEqual(versionsIn(sm.stationText({ ...sm.initialState().knobs, genre })), [LATEST_GENERATOR], genre);
  // Insert as reference, with everything set and with nothing
  for (const inputs of [{}, { genre: 'house', seed: '7', length: 'short', section: 'drop', part: 'bass' }]) assert.deepEqual(versionsIn(M.genCall(inputs)), [LATEST_GENERATOR]);
  // Generate and Another one name no version: the module (and POST /api/generate) then use the latest
  const landing = await js('landing-model.js');
  for (const r of [M.genRequest({}), landing.anotherRequest('trance')]) assert.ok(!('generator' in r) && !versionsIn(JSON.stringify(r)).length, JSON.stringify(r));
  // the two first tracks are hand-written: no version to lag
  assert.deepEqual(versionsIn((await js('landing-track.js')).LANDING_TRACK.text), []);
  assert.deepEqual(versionsIn((await js('starter.js')).STARTER), []);
});

test('defaults: a station that says its version keeps it', async () => {
  const sm = await js('station-model.js');
  const old = sm.DEFAULT_STATION.replace(LATEST_GENERATOR, 'gen@2');
  assert.deepEqual(versionsIn(sm.initialState({ text: old }).text), ['gen@2']);
  assert.equal(sm.parseStation(old).generator, 'gen@2');
});

test('defaults: against the real generator, Generate is on the latest and the reference names a part of that same track', { skip: !wasm }, () => {
  const r = JSON.parse(wasm.beatscript_generate(JSON.stringify(M.genRequest({ genre: 'house', seed: '7' }))));
  assert.deepEqual([...new Set(versionsIn(r.generator))], [LATEST_GENERATOR]);
  // house seed 7 has a `groove` section on the latest and none on gen@2, where the reference was an error (2026-12-31)
  const c = JSON.parse(wasm.beatscript_check(`tempo ${r.bpm}\nkey ${r.key}\nlet bed = ${M.genCall({ genre: 'house', seed: '7', section: 'groove', part: 'bass' })}\ndeck A: bass bed\n`));
  assert.equal(c.ok, true, JSON.stringify(c.diagnostics));
});
