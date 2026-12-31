// The ✦generate panel: the seeded generator (no model, no sign-in). In view: Genre, Length, a dice and one big Generate & play.
// Generate & play writes a whole track into the editor and plays it, with a fresh random seed on every press unless the seed
// was typed or stepped under Advanced since the last one (then that seed); the dice rolls a new seed and plays it too. Then
// one line says what plays: `Playing: Trance, seed 4821`.
//
// Advanced (a closed <details>) has the rest: the seed with -1/+1 (and [ ], or Up/Down in the seed box), which step to the
// neighbouring seed while it plays, like turning a knob; BPM and key (empty: the genre's); the ending; the structure; the CID;
// and "Insert as reference", which puts the `gen@N ...` call for one section's part at the caret instead.
//
// The genre follows the program playing (the landing's genre picker, a generated track's `#! genre:`), so the panel and the
// landing (landing.js) are in step, and both generate through generateAndPlay below.
//
// The pure parts (the request, the call, the seed policy, stepping, the structure and the roles of a generated program) are in
// generate-model.js; this file is the DOM. The panel's state lives on the Panels object, and its genre, length and ending in
// localStorage, so closing and reopening keeps them.

import { h, shortCid } from './util.js';
import { describeError } from './errors.js';
import { SEEDED_GENRES } from './station-model.js';
import { GEN_LENGTHS, genRequest, genCall, stepSeed, randomSeed, seedToUse, followGenre, structureOf, rolesIn, loadGenState, saveGenState } from './generate-model.js';
import { headerOf, genreLabel } from './landing-model.js';

/**
 * The seeded generator, into the editor, playing: the one path for this panel and the landing's Another one and genre picker.
 * Generates `req` in the language module (else POST /api/generate, on a module that predates it), puts the program in the
 * editor and plays it. `stepping`: a seed step while it plays, an edit (on the engine it lands on the next bar); anything else
 * is a new track, which starts at its first bar (what played stops first, never a reload into the running song). `answer`:
 * the module's answer for `req` when the caller has it already. `onProgram(r)`: called once the program is in the editor,
 * at once (in the same turn as setProgram, before the play is awaited). Returns the generator's answer (`ok` false: it does
 * not check, so it was not played; `superseded`: a stop or a newer play came while the module or the server was on its
 * way, so it was neither put in the editor nor played); throws on a refusal. A play still starting (a stream's first byte)
 * gives way to this one: the newest press wins (app.js play).
 */
export async function generateAndPlay(app, req, { stepping = false, answer = null, onProgram = null } = {}) {
  app.ensureAudio(); // in the press's own turn: the browser lets a gesture start the sound
  const seq = app.playSeq; // a stop or a play after this press moves it on (app.js)
  if (!app.beatscript && app.wasmOk !== false && app.wasmReady) await app.wasmReady;
  let r = answer && answer.text ? answer : app.beatscript && app.beatscript.generate ? app.beatscript.generate(req) : null;
  if (!r) r = await app.api.generate(req);
  if (!r || (!r.ok && !r.text)) throw new Error((r && r.error) || 'the generator refused the request');
  if (app.playSeq !== seq) return { ...r, superseded: true };
  const knob = stepping && app.isPlaying();
  if (!knob && (app.isPlaying() || app.isStarting())) app.stop();
  app.setProgram(r.text, { name: r.name || `${req.genre} ${req.seed}`, cid: r.cid });
  if (onProgram) onProgram(r);
  if (r.ok) await app.play(knob ? 'eval' : 'load');
  return r;
}

/** The genre of the program in the editor (its `#! genre:` line), '' for none. */
function programGenre(app) {
  return (headerOf(app.editor ? app.editor.text : '').genre || '').toLowerCase();
}

/** The panel's body. `panels` keeps the state across renders (panels.gen). */
export function generateBody(panels) {
  const app = panels.app;
  const st = panels.gen || (panels.gen = loadGenState(safeStore(), SEEDED_GENRES));
  const save = () => saveGenState(safeStore(), st);
  Object.assign(st, followGenre(st, programGenre(app), SEEDED_GENRES));

  // ---- in view: genre, length, the dice and Generate & play --------------------------------------------------------------
  const genre = h('select', { id: 'gen-genre', 'aria-label': 'Genre' }, ...SEEDED_GENRES.map((g) => h('option', { value: g }, genreLabel(g))));
  genre.value = st.genre;
  // `loop` is a program made to repeat: no intro or outro, each section once, the arrange ending in `loop`
  const len = h('select', { id: 'gen-length', 'aria-label': 'Length', title: 'loop: a track made to repeat, with no intro or outro' }, ...GEN_LENGTHS.map((v) => h('option', { value: v }, v)));
  len.value = st.length;
  const dice = h('button', { type: 'button', class: 'tb gen-dice', id: 'gen-random', title: 'Roll the dice: a new track, played at once', 'aria-label': 'Roll the dice: a new track' }, '🎲');
  const go = h('button', { type: 'button', class: 'tb primary gen-go', id: 'gen-go', title: 'Write a new track into the editor and play it' }, 'Generate & play');
  const status = h('div', { role: 'status', id: 'gen-status', class: 'gen-status' });

  // ---- Advanced: the seed, BPM, key, ending, the structure, the CID and Insert as reference --------------------------------
  const seed = h('input', { type: 'text', id: 'gen-seed', inputmode: 'numeric', autocomplete: 'off', spellcheck: 'false', 'aria-label': 'Seed', 'aria-describedby': 'gen-seed-help', placeholder: 'a number or a word' });
  seed.value = st.seed;
  const prev = h('button', { type: 'button', class: 'tb', id: 'gen-prev', title: 'The previous seed ([, or Down in the seed box)', 'aria-label': 'Previous seed' }, '−1');
  const next = h('button', { type: 'button', class: 'tb', id: 'gen-next', title: 'The next seed (], or Up in the seed box)', 'aria-label': 'Next seed' }, '+1');
  const bpm = h('input', { type: 'number', id: 'gen-bpm', min: '40', max: '300', step: '1', inputmode: 'numeric', placeholder: 'the genre\'s', 'aria-label': 'BPM' });
  bpm.value = st.bpm;
  const key = h('input', { type: 'text', id: 'gen-key', autocomplete: 'off', spellcheck: 'false', placeholder: 'the genre\'s, e.g. am', 'aria-label': 'Key' });
  key.value = st.key;
  // how the song ends: `end` after its last section (the default) or `loop`, which starts it again
  const ending = h('select', { id: 'gen-ending', 'aria-label': 'Ending' }, h('option', { value: 'end' }, 'end'), h('option', { value: 'loop' }, 'loop'));
  ending.value = st.ending;
  const structure = h('p', { class: 'note', id: 'gen-structure', 'aria-live': 'polite' });
  const made = h('p', { class: 'note', id: 'gen-made' });
  const section = h('select', { id: 'gen-section', 'aria-label': 'Section' });
  const part = h('select', { id: 'gen-part', 'aria-label': 'Part' });
  const call = h('code', { id: 'gen-call' });
  const insert = h('button', { type: 'button', class: 'tb', id: 'gen-insert', title: 'Put this generator call at the editor\'s caret' }, 'Insert as reference');

  let preview = null; // the generated answer for the current inputs (not yet in the editor)
  // a Generate & play (or the dice) on its way, until its track plays: the two say so (aria-disabled, never `disabled`, which
  // would drop a keyboard user's focus to the page) and take no second press
  let going = false;
  const setGoing = (on) => { going = on; for (const b of [go, dice]) b.setAttribute('aria-disabled', String(on)); };

  // a loop length always loops: the Ending select shows it and is off
  const syncEnding = () => {
    const loopLen = len.value === 'loop';
    ending.disabled = loopLen;
    ending.value = loopLen ? 'loop' : st.ending === 'loop' ? 'loop' : 'end';
    ending.title = loopLen ? 'A loop length always ends in loop' : '';
  };
  syncEnding();

  const req = () => genRequest({ genre: genre.value, seed: seed.value, length: len.value, ending: ending.value, bpm: bpm.value, key: key.value });

  /** Generate for the current inputs without touching the editor: the structure line and the section and part lists. */
  const refresh = () => {
    st.genre = genre.value; st.seed = seed.value.trim() || '1'; st.length = len.value; st.bpm = bpm.value; st.key = key.value;
    if (len.value !== 'loop') st.ending = ending.value;
    syncEnding();
    save();
    preview = null;
    try { preview = app.beatscript && app.beatscript.generate ? app.beatscript.generate(req()) : null; } catch (e) { console.warn('beatscript: generate preview', e); }
    if (!preview) {
      structure.textContent = app.beatscript ? 'The structure shows once generated (this module generates on the server).' : 'Loading the language module...';
    } else if (!preview.ok && !preview.text) {
      structure.textContent = preview.error || 'the generator refused these inputs';
    } else {
      const s = structureOf(preview.check);
      structure.textContent = s.sections.length ? `Structure: ${s.sections.map((x) => `${x.name} ${x.bars}`).join(' · ')} (${s.bars} bars)` : '';
    }
    const secs = preview && preview.check ? [...new Set(structureOf(preview.check).sections.map((x) => x.name))] : [];
    const keepSec = section.value || st.section;
    section.replaceChildren(...secs.map((n) => h('option', { value: n }, n)));
    if (secs.includes(keepSec)) section.value = keepSec;
    else { const d = secs.find((n) => /drop|chorus/.test(n)); if (d) section.value = d; }
    refreshParts();
  };
  const refreshParts = () => {
    const roles = preview && preview.text ? rolesIn(preview.text, section.value) : [];
    const keep = part.value || st.part;
    part.replaceChildren(...roles.map((r) => h('option', { value: r }, r)));
    if (roles.includes(keep)) part.value = keep;
    st.section = section.value; st.part = part.value;
    save();
    const c = genCall({ genre: genre.value, seed: seed.value, length: len.value, section: section.value, part: part.value });
    call.textContent = c;
    insert.disabled = !section.value || !part.value;
  };

  /** What the last generation made: one line in view, its CID under Advanced (kept on st, shown again while it is the program). */
  const showMade = () => {
    const m = st.made;
    const ours = !!m && app.cid === m.cid;
    status.replaceChildren(...(ours ? [m.ok ? h('p', { class: 'gen-now' }, `${m.playing ? 'Playing' : 'Generated'}: ${genreLabel(m.genre)}, seed ${m.seed}`) : h('div', { class: 'err' }, 'That track does not check, so it does not play. Roll the dice for another one.')] : []));
    made.replaceChildren(...(ours ? ['CID ', h('code', { id: 'gen-cid', title: m.cid || '' }, shortCid(m.cid || '', 8, 8)), ` · ${m.generator} · seed ${m.seed} · CC0-1.0 · share stores it`] : []));
  };

  /** Write the program for the current inputs into the editor and play it. `stepping`: a seed step while it plays. */
  const generate = async ({ stepping = false } = {}) => {
    const r0 = req();
    // this generation takes the seed: the next press rolls a new one unless the seed is typed or stepped again, also while
    // this one is still on its way
    st.pinned = false;
    setGoing(true);
    const noteMade = (r, playing) => {
      st.made = { cid: r.cid, ok: !!r.ok, genre: r0.genre, seed: r.seed || r0.seed, generator: r.generator || 'seeded', playing };
      showMade();
    };
    try {
      // the line is written in the same turn as the program (setProgram's genFollow has just cleared the old one), not once the
      // sound has started: a line that came back later pushed Advanced down under a pointer on its way to +1 or Insert
      const r = await generateAndPlay(app, r0, { stepping, answer: preview, onProgram: (p) => noteMade(p, !!p.ok) });
      if (!r.superseded) noteMade(r, app.isPlaying() || !!app.pendingPlayer); // a newer press owns the line
    } catch (e) {
      const d = describeError(e);
      status.replaceChildren(h('div', { class: 'err' }, d.title, ...(d.lines.length ? [h('pre', {}, d.lines.join('\n'))] : [])));
    } finally {
      setGoing(false);
    }
  };

  const step = (d) => {
    seed.value = stepSeed(seed.value, d);
    st.pinned = true;
    refresh();
    // the knob: while something plays, the neighbouring seed takes over at once
    if (app.isPlaying()) generate({ stepping: true });
  };

  genre.addEventListener('change', refresh);
  len.addEventListener('change', refresh);
  ending.addEventListener('change', refresh);
  bpm.addEventListener('change', refresh);
  key.addEventListener('change', refresh);
  seed.addEventListener('input', () => { st.pinned = true; });
  seed.addEventListener('change', refresh);
  seed.addEventListener('keydown', (e) => {
    if (e.key === 'ArrowUp' || e.key === 'ArrowDown') { e.preventDefault(); step(e.key === 'ArrowUp' ? 1 : -1); }
    else if (e.key === 'Enter') { e.preventDefault(); if (going) return; st.pinned = true; refresh(); generate(); }
  });
  prev.addEventListener('click', () => step(-1));
  next.addEventListener('click', () => step(1));
  dice.addEventListener('click', () => { if (going) return; seed.value = randomSeed(); st.pinned = false; refresh(); generate(); });
  go.addEventListener('click', () => { if (going) return; seed.value = seedToUse({ seed: seed.value, pinned: st.pinned }); refresh(); generate(); });
  section.addEventListener('change', refreshParts);
  part.addEventListener('change', refreshParts);
  insert.addEventListener('click', () => {
    const ed = app.editor;
    const ta = ed.ta;
    const text = call.textContent;
    if (!text) return;
    ed.applyEdit(ta.selectionStart, ta.selectionEnd, text);
    app.toast(`Inserted ${text}`, 'ok');
  });

  const adv = h('details', { class: 'gen-adv', id: 'gen-adv' },
    h('summary', {}, 'Advanced'),
    h('div', { class: 'gen-adv-body' },
      h('p', { class: 'note' }, 'Every track comes from a seed: the same genre, seed and length always make the same track and the same CID, so a seed is a way back to one. No model and no sign-in. Length loop makes a track that repeats, with no intro or outro.'),
      h('fieldset', { class: 'plain' },
        h('div', { class: 'row gen-seed' }, h('label', {}, 'Seed', seed), prev, next),
        h('p', { class: 'note', id: 'gen-seed-help' }, 'Step the seed while it plays: −1 / +1, the [ and ] keys, or Up / Down in the seed box.'),
        h('div', { class: 'row' }, h('label', {}, 'BPM', bpm), h('label', {}, 'Key', key), h('label', {}, 'Ending', ending)),
        structure,
        made),
      h('h3', {}, 'Insert as reference'),
      h('p', { class: 'note' }, 'One part of one section, as a call your program keeps: it is generated in your program\'s key and tempo, and pinned by its CID.'),
      h('fieldset', { class: 'plain' },
        h('div', { class: 'row' }, h('label', {}, 'Section', section), h('label', {}, 'Part', part)),
        h('p', { class: 'note' }, call),
        insert)));
  // open or closed as it was left (a newcomer's panel opens with it closed)
  adv.open = !!st.advOpen;
  adv.addEventListener('toggle', () => { st.advOpen = adv.open; });

  const body = h('div', { class: 'gen-panel', id: 'gen' }, // (not `gen`: that is the editor's own marker, markers.js)
    h('p', { class: 'note' }, 'A new track in the genre you pick, played at once.'),
    h('fieldset', { class: 'plain' },
      h('div', { class: 'row' }, h('label', {}, 'Genre', genre), h('label', {}, 'Length', len)),
      h('div', { class: 'row gen-act' }, dice, go)),
    status,
    adv);
  // [ and ] step the seed from anywhere in the panel but a text box
  body.addEventListener('keydown', (e) => {
    const t = e.target;
    if (t && (t.tagName === 'INPUT' || t.tagName === 'TEXTAREA') || e.metaKey || e.ctrlKey || e.altKey) return;
    if (e.key === '[' || e.key === ']') { e.preventDefault(); step(e.key === ']' ? 1 : -1); }
  });
  // the program changed while the panel is open (the landing's genre picker, Another one, an example): the genre follows it,
  // and the line about the last generation goes when that is no longer the program
  panels.genFollow = () => {
    const f = followGenre(st, programGenre(app), SEEDED_GENRES);
    st.fromProgram = f.fromProgram;
    if (f.genre !== genre.value) { genre.value = f.genre; refresh(); }
    showMade();
  };
  refresh();
  showMade();
  return [body];
}

function safeStore() {
  try { return window.localStorage; } catch { return null; }
}
