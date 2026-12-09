// Unit tests for the landing's pure parts (site/web/js/landing-model.js), the track it plays (landing-track.js) and the
// examples picker's groups (examples-model.js). No npm: node:test.
//   node --test site/test/landing-unit.mjs
// Where the real wasm is built (site/web/wasm) the curated track is also checked by it, and a generated track named by it.

import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const web = path.join(here, '..', 'web');
const examplesDir = path.join(here, '..', 'examples');
const J = (f) => import(pathToFileURL(path.join(web, 'js', f)).href);
const L = await J('landing-model.js');
const { LANDING_TRACK } = await J('landing-track.js');
const E = await J('examples-model.js');
const { SEEDED_GENRES } = await J('station-model.js');

let wasm = null;
{
  const glue = path.join(web, 'wasm', 'beatscript.js');
  if (fs.existsSync(glue) && !process.env.BEATSCRIPT_MOCK_WASM) {
    const m = await import(pathToFileURL(glue).href);
    m.initSync({ module: fs.readFileSync(path.join(web, 'wasm', 'beatscript_bg.wasm')) });
    wasm = m;
  }
}

// ---- the curated track ---------------------------------------------------------------------------------------------------

test('landing: the track in the page is site/examples/trance-138-radio-edit.beatscript, byte for byte', () => {
  const file = fs.readFileSync(path.join(examplesDir, 'trance-138-radio-edit.beatscript'));
  assert.equal(LANDING_TRACK.name, 'trance-138-radio-edit');
  assert.ok(Buffer.from(LANDING_TRACK.text, 'utf8').equals(file), 'landing-track.js and the example file differ: change the two together');
  // its title is the examples index's; the index keeps arrange-in-eight-lines first (deploy/live-checks.sh pins /api/examples'
  // first entry: the teaching example an assistant reads first), the picker's order is examples-model.js's
  const index = JSON.parse(fs.readFileSync(path.join(examplesDir, 'index.json'), 'utf8'));
  const entry = index.find((e) => e.name === LANDING_TRACK.name);
  assert.ok(entry, 'the examples index lists the curated track');
  assert.equal(entry.title, LANDING_TRACK.title);
  assert.equal(index[0].name, 'arrange-in-eight-lines');
  // BeatScript 2, opening on the drop (the engine cannot seek: the hook-first arrange is how it starts there)
  assert.match(LANDING_TRACK.text, /^#! beatscript 2\n/);
  assert.match(LANDING_TRACK.text, /^arrange drop breakdown drop outro$/m);
  assert.ok(Object.isFrozen(LANDING_TRACK));
});

test('landing: app.js opens a visitor with no link on the curated track, not the first example that matches a genre word', () => {
  const app = fs.readFileSync(path.join(web, 'js', 'app.js'), 'utf8');
  assert.doesNotMatch(app, /dubstep\|matrix\|trance/);
  assert.match(app, /import \{ LANDING_TRACK \} from '\.\/landing-track\.js';/);
  assert.match(app, /if \(!this\.record\) this\.loadLanding\(\);/);
  // the code view's way back to the player is in the header, hidden until the code view shows
  const html = fs.readFileSync(path.join(web, 'index.html'), 'utf8');
  assert.match(html, /<button type="button" class="tb tb-sm" id="btn-hide-code" hidden [^>]*aria-label="Hide code"[^>]*>.*<span class="lbl">hide code<\/span><\/button>/);
});

test('landing: the curated track checks with no errors and no warnings', { skip: !wasm && 'needs the built wasm (site/web/wasm)' }, () => {
  const r = JSON.parse(wasm.beatscript_check(LANDING_TRACK.text));
  assert.equal(r.ok, true);
  assert.equal(r.errors, 0);
  assert.equal(r.warnings, 0);
  assert.equal(r.tempo, 138);
  assert.equal(r.song_bars, 72);
  assert.equal(r.sections[0].name, 'drop', 'it opens on its drop');
  assert.deepEqual(L.heroLabel({ text: LANDING_TRACK.text, title: LANDING_TRACK.title, tempo: L.tempoOf(LANDING_TRACK.text, r) }), { title: 'Trance 138, radio edit', line: 'Trance · 138 BPM', genre: 'trance', seed: '' });
});

// ---- whether the hero shows ----------------------------------------------------------------------------------------------

test('landing: the hero shows on / with nothing to open, for a visitor who has not chosen the code view', () => {
  const show = (o = {}) => L.heroShows({ pathname: '/', search: '', hash: '', codeSeen: null, record: false, stage: false, ...o });
  assert.equal(show(), true);
  assert.equal(L.heroShows(), true, 'the defaults are a first visit to /');
  assert.equal(show({ pathname: '/index.html' }), true);
  // queries that open nothing leave it
  for (const s of ['?keepalive=0', '?perf=1', '?latency=balanced', '?mock=1', '?view=editor']) assert.equal(show({ search: s }), true, s);
  // the code view was chosen (See the code), once: not again
  assert.equal(show({ codeSeen: '1' }), false);
  assert.equal(show({ codeSeen: '0' }), true);
  // something to open goes straight to the code view
  for (const s of ['?cid=z4EBG9jGh12cVoK8FLKoAhabPrdvFrUpJArcSY4WvE48MsfAj8b', '?example=first-beat', '?share_url=https%3A%2F%2Fx', '?share_text=tempo%20120', '?share_title=', '?view=code', '?view=blocks', '?view=timeline', '?wasm=off']) {
    assert.equal(show({ search: s }), false, s);
  }
  assert.equal(show({ search: '?example=' }), true, 'an empty ?example= opens nothing');
  for (const hash of ['#z4EBG9j.abc', '#bar=12', '#zQm']) assert.equal(show({ hash }), false, hash);
  assert.equal(show({ hash: '#' }), true, 'a bare # names nothing');
  // a shared link's page, record mode and the stage view never show it
  assert.equal(show({ pathname: '/p' }), false);
  assert.equal(show({ pathname: '/radio' }), false);
  assert.equal(show({ record: true }), false);
  assert.equal(show({ stage: true }), false);
});

// ---- what the hero says --------------------------------------------------------------------------------------------------

const GENERATED = '#! beatscript 2\n#! name: trance · Phantom Drift\n#! generator: seeded@4\n#! seed: 4821\n#! genre: trance\n#! length: standard\ntempo 140\nkey am\n';

test('landing: a program\'s #! header is read from its top lines only', () => {
  assert.deepEqual(L.headerOf(GENERATED), { name: 'trance · Phantom Drift', generator: 'seeded@4', seed: '4821', genre: 'trance', length: 'standard' });
  assert.deepEqual(L.headerOf(LANDING_TRACK.text), { name: 'trance-138-radio-edit', genre: 'trance', license: 'CC0-1.0', visibility: 'public' });
  assert.deepEqual(L.headerOf('tempo 120\n#! name: late\n'), {}, 'a #! line after the code is not the header');
  assert.deepEqual(L.headerOf('#! Name: A\n#! name: B\n'), { name: 'A' }, 'keys are lower-cased; the first wins');
  assert.deepEqual(L.headerOf(''), {});
  assert.deepEqual(L.headerOf(null), {});
});

test('landing: genres read as words, tempo from the check or the text', () => {
  assert.equal(L.genreLabel('trance'), 'Trance');
  assert.equal(L.genreLabel('DnB'), 'Drum and bass');
  assert.equal(L.genreLabel('edm'), 'EDM');
  assert.equal(L.genreLabel('lofi'), 'Lo-fi');
  assert.equal(L.genreLabel('bossa'), 'Bossa nova');
  assert.equal(L.genreLabel(''), '');
  assert.equal(L.genreLabel(undefined), '');
  for (const g of SEEDED_GENRES) assert.match(L.genreLabel(g), /^[A-Z][A-Za-z -]+$/, g);
  assert.equal(L.tempoOf('tempo 120\n', { tempo: 138 }), 138, 'the check wins');
  assert.equal(L.tempoOf('# x\ntempo 126.5\nkey am', null), 126.5);
  assert.equal(L.tempoOf('key am', {}), null);
});

test('landing: the hero names the curated track and a generated one in plain words', () => {
  // the curated track: its title (from the examples index), its genre and tempo
  assert.deepEqual(L.heroLabel({ text: LANDING_TRACK.text, title: LANDING_TRACK.title, tempo: 138 }), { title: 'Trance 138, radio edit', line: 'Trance · 138 BPM', genre: 'trance', seed: '' });
  // without the title, its #! name: slug reads as words
  assert.equal(L.heroLabel({ text: LANDING_TRACK.text, tempo: 138 }).title, 'Trance 138 radio edit');
  // a generated track: the generator's name without the genre (the line has it), the seed, the tempo
  assert.deepEqual(L.heroLabel({ text: GENERATED, name: 'trance · Phantom Drift', tempo: 140 }), { title: 'Phantom Drift', line: 'Trance · seed 4821 · 140 BPM', genre: 'trance', seed: '4821' });
  // a word seed is said as it is
  assert.equal(L.heroLabel({ text: GENERATED.replace('4821', 'sunrise'), tempo: 140 }).line, 'Trance · seed sunrise · 140 BPM');
  // no name at all: the page's fallback; nothing at all: the genre and seed, else Untitled
  assert.equal(L.heroLabel({ text: 'tempo 120\n', fallback: 'my track', tempo: 120 }).title, 'My track');
  assert.deepEqual(L.heroLabel({ text: '#! genre: house\n#! seed: 7\n#! name: house · \ntempo 124\n' }), { title: 'House, seed 7', line: 'House · seed 7', genre: 'house', seed: '7' });
  assert.equal(L.heroLabel({ text: '' }).title, 'Untitled');
  assert.equal(L.heroLabel({ text: '' }).line, '');
  // a hostile name is text: control and bidirectional marks dropped, white space one space
  const t = L.heroLabel({ text: '#! name: a‮\u0000b   c\n' }).title;
  assert.equal(t, 'A b c');
  // a genre with regex characters in it is matched as text
  assert.equal(L.heroLabel({ text: '#! genre: d(n)b\n#! name: d(n)b · Low End\n' }).title, 'Low End');
});

test('landing: the picker starts on the program\'s genre when the generator has it, else the last pick, else trance', () => {
  assert.equal(L.pickerGenre('trance', 'house', SEEDED_GENRES), 'trance');
  assert.equal(L.pickerGenre('Techno', 'house', SEEDED_GENRES), 'techno');
  assert.equal(L.pickerGenre('psytrance', 'house', SEEDED_GENRES), 'house', 'a genre the generator has not got');
  assert.equal(L.pickerGenre('', 'nonesuch', SEEDED_GENRES), 'trance');
  assert.equal(L.pickerGenre('', null, ['house']), 'house');
});

test('landing: Another one asks the seeded generator for a random seed in the genre, at the standard length', () => {
  const r = L.anotherRequest('dubstep', () => 0.048215);
  assert.deepEqual(r, { genre: 'dubstep', seed: '4821', length: 'standard' });
  const seeds = new Set(Array.from({ length: 20 }, () => L.anotherRequest('trance').seed));
  assert.ok(seeds.size > 1, 'a fresh seed each time');
  for (const s of seeds) assert.match(s, /^\d{1,5}$/);
});

test('landing: where the song is, from the header\'s model', () => {
  assert.deepEqual(L.whereNow(null), { text: '', fraction: 0 });
  assert.deepEqual(L.whereNow({ running: false, songBar: 3, songBars: 72 }), { text: '', fraction: 0 });
  assert.deepEqual(L.whereNow({ running: true, section: 'drop', songBar: 1, songBars: 72, bar: 1 }), { text: 'drop · bar 1 of 72', fraction: 0 });
  const w = L.whereNow({ running: true, section: 'outro', songBar: 72, songBars: 72 });
  assert.equal(w.text, 'outro · bar 72 of 72');
  assert.ok(Math.abs(w.fraction - 71 / 72) < 1e-9);
  // a program with no song length (a loop): the bar, the section's progress
  assert.deepEqual(L.whereNow({ running: true, section: null, songBar: null, songBars: null, bar: 5, progress: 0.25 }), { text: 'bar 5', fraction: 0.25 });
  assert.equal(L.whereNow({ running: true, songBars: 8, songBar: 99 }).fraction, 1, 'held to 0..1');
});

test('landing-unit is in the CI unit run', () => {
  const ci = fs.readFileSync(path.join(here, '..', '..', '.github', 'workflows', 'ci.yml'), 'utf8');
  assert.match(ci, /node --test [^\n]*site\/test\/landing-unit\.mjs/);
});

test('landing: a generated track as the real generator names it', { skip: !(wasm && wasm.beatscript_generate) && 'needs the built wasm with beatscript_generate' }, () => {
  const g = JSON.parse(wasm.beatscript_generate(JSON.stringify(L.anotherRequest('trance', () => 0.048215))));
  assert.equal(g.ok, true);
  const lab = L.heroLabel({ text: g.text, name: g.name, tempo: L.tempoOf(g.text, g.check) });
  assert.equal(lab.genre, 'trance');
  assert.equal(lab.seed, '4821');
  assert.match(lab.line, /^Trance · seed 4821 · \d+ BPM$/);
  assert.doesNotMatch(lab.title, /^trance\b/i, 'the genre is the line\'s, not the title\'s');
  assert.ok(lab.title.length > 0 && lab.title[0] === lab.title[0].toUpperCase());
});

// ---- the examples picker's groups ----------------------------------------------------------------------------------------

test('examples: the picker has Tracks, then Learn the language, each in its order', () => {
  const index = JSON.parse(fs.readFileSync(path.join(examplesDir, 'index.json'), 'utf8'));
  const g = E.groupExamples(index);
  assert.deepEqual(g.map((x) => x.label), ['Tracks', 'Learn the language']);
  assert.deepEqual(g[0].items.map((e) => e.name), ['trance-138-radio-edit', 'trance-138', 'matrix-130', 'hand-dubstep-140-v4', 'hand-dubstep-140-v2', 'such-stuff-as-dreams-122', 'assyrian-122']);
  assert.deepEqual(g[1].items.map((e) => e.name), ['first-beat', 'arrange-in-eight-lines', 'acid-line', 'trap-expression', 'vocals', 'pattern-sugar', 'evolve-demo', 'arrange-mutations', 'commit-message-122', 'markers-demo']);
  // every shipped example is in one of the two, once
  assert.equal(g[0].items.length + g[1].items.length, index.length);
  for (const f of fs.readdirSync(examplesDir).filter((n) => n.endsWith('.beatscript'))) {
    const name = f.replace(/\.beatscript$/, '');
    assert.ok(E.TRACKS.includes(name) !== E.LEARN.includes(name), `${name} is named in exactly one group`);
  }
});

test('examples: the picker names each example with a capital first letter, as the landing does; the index is left as it is', () => {
  assert.equal(E.exampleLabel({ name: 'trance-138-radio-edit', title: 'trance 138, radio edit' }), 'Trance 138, radio edit');
  assert.equal(E.exampleLabel({ name: 'assyrian-122', title: 'the Assyrian, 122' }), 'The Assyrian, 122');
  assert.equal(E.exampleLabel({ name: 'hand-dubstep-140-v2', title: 'hand-dubstep 140, v2' }), 'Hand-dubstep 140, v2');
  assert.equal(E.exampleLabel({ name: 'first-beat' }), 'First-beat', 'no title: the name');
  assert.equal(E.exampleLabel({ name: 'x', title: 'Already Capital' }), 'Already Capital');
  for (const v of [{}, null, undefined, { title: '' }]) assert.equal(E.exampleLabel(v), '');
  // the curated track: the picker's label is the landing's title (landing-track.js)
  const index = JSON.parse(fs.readFileSync(path.join(examplesDir, 'index.json'), 'utf8'));
  const radio = index.find((e) => e.name === 'trance-138-radio-edit');
  assert.equal(radio.title, 'trance 138, radio edit', 'index.json keeps its lower-case title');
  assert.equal(E.exampleLabel(radio), 'Trance 138, radio edit');
  for (const e of index) assert.match(E.exampleLabel(e), /^[^a-z]/, e.name);
});

test('examples: an example neither list names is a lesson, after the named ones; empty groups and nameless entries are left out', () => {
  const g = E.groupExamples([{ name: 'new-one' }, { name: 'vocals' }, { name: 'trance-138' }, { name: 'another-new' }, { name: 'first-beat' }, { title: 'no name' }, null]);
  assert.deepEqual(g.map((x) => [x.id, x.items.map((e) => e.name)]), [['tracks', ['trance-138']], ['learn', ['first-beat', 'vocals', 'new-one', 'another-new']]]);
  assert.deepEqual(E.groupExamples([{ name: 'first-beat' }]).map((x) => x.id), ['learn']);
  assert.deepEqual(E.groupExamples([]), []);
  assert.deepEqual(E.groupExamples(undefined), []);
  assert.equal(E.exampleGroup('matrix-130'), 'tracks');
  assert.equal(E.exampleGroup('markers-demo'), 'learn');
  assert.equal(E.exampleGroup('unknown'), 'learn');
});
