// Unit tests for spoken samples in the page (no browser, no model): node --test site/test/speech-unit.mjs
//   speech.js (when to load, when to ask), speech-voices.js (the worklet's player), speech-worker.js (recipe, key, resample),
//   engine-calls.js (`speech` as a worklet op; the vocoder route skipped).

import test from 'node:test';
import assert from 'node:assert/strict';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const J = (f) => import(pathToFileURL(path.join(here, '..', 'web', 'js', f)).href);
const { mentions, shouldAsk, Speech } = await J('speech.js');
const { SpeechVoices } = await J('speech-voices.js');
const { recipe, resample } = await J('speech-worker.js');
const { mapCall } = await J('engine-calls.js');

test('speech: only a program that says `from say "` is looked at', () => {
  assert.equal(mentions('sample hands from say "hands up" voice=easton\n'), true);
  assert.equal(mentions('tempo 128\ndeck A: kick x ~ x ~\n'), false);
  assert.equal(mentions('sample k from "sha256:00"\n'), false);
  assert.equal(mentions('deck A: sing "say it" on melody\n'), false);
  assert.equal(mentions(null), false);
});

test('speech: a 64.5 MB download is asked for on data saver, 2g/3g and small devices, not elsewhere', () => {
  assert.equal(shouldAsk({ connection: { saveData: true } }), true);
  assert.equal(shouldAsk({ connection: { effectiveType: 'slow-2g' } }), true);
  assert.equal(shouldAsk({ connection: { effectiveType: '3g' } }), true);
  assert.equal(shouldAsk({ deviceMemory: 2 }), true);
  assert.equal(shouldAsk({ connection: { effectiveType: '4g' }, deviceMemory: 8 }), false);
  assert.equal(shouldAsk({}), false);
});

test('speech: a program without spoken samples costs nothing (no worker, no list)', async () => {
  let listed = 0;
  const s = new Speech({ listClips: () => { listed++; return '{"ok":true,"clips":[]}'; }, workerUrl: 'nope' });
  assert.deepEqual(await s.prepare('tempo 120\ndeck A: kick x ~\n', 48000, null), { clips: 0 });
  assert.equal(listed, 0);
  assert.equal(s.worker, null);
});

test('speech: declined once, not asked again; a failure plays without the clips and says why once', async () => {
  const notes = [];
  const s = new Speech({ listClips: () => '{"ok":true,"clips":[{"name":"h","text":"hi","voice":"easton","voice_id":"x","voice_sha256":"y","seed":1}]}', ui: { ask: async () => false, note: (m) => notes.push(m) } });
  s.ask = async (m) => (m.type === 'probe' ? { missing: 1, modelCached: false, modelBytes: 64794953 } : null);
  const nav = globalThis.navigator;
  Object.defineProperty(globalThis, 'navigator', { value: { connection: { saveData: true } }, configurable: true });
  try {
    assert.equal((await s.prepare('sample h from say "hi"', 48000, null)).skipped, 'declined');
    assert.equal((await s.prepare('sample h from say "hi"', 48000, null)).skipped, 'declined');
  } finally {
    Object.defineProperty(globalThis, 'navigator', { value: nav, configurable: true });
  }
  const f = new Speech({ listClips: () => '{"ok":true,"clips":[{"name":"h","text":"hi","voice":"easton","voice_id":"x","voice_sha256":"y","seed":1}]}', ui: { note: (m) => notes.push(m) } });
  f.ask = async () => { throw new Error('model.q8.gguf: HTTP 404'); };
  const r = await f.prepare('sample h from say "hi"', 48000, null);
  assert.equal(r.clips, 0);
  assert.match(notes.at(-1), /could not load \(model\.q8\.gguf: HTTP 404\), so this program plays without them/);
  assert.equal((await f.prepare('sample h from say "hi"', 48000, null)).clips, 0);
  assert.equal(notes.length, 1);
});

test('speech-worker: the clip key covers the runtime, model, voice file, seed and text', () => {
  const c = { name: 'h', text: 'hands up', voice: 'easton', voice_sha256: 'ab', seed: 1 };
  const r = recipe(c);
  for (const want of ['runtime=phonon-tts-0.8.1/wasm-simd128/1-thread/cpu', 'model=gradium/phonon-31m-en@8f7a37c9', 'voice_sha256=ab', 'seed=1', 'temperature=0.3', 'text=hands up']) assert.ok(r.includes(want), want);
  assert.notEqual(recipe({ ...c, seed: 2 }), r);
  assert.notEqual(recipe({ ...c, text: 'hands down' }), r);
  assert.equal(recipe({ ...c, name: 'other' }), r);
});

test('speech-worker: resampling 24 kHz to 48 kHz doubles the length and keeps a tone', () => {
  const pcm = Float32Array.from({ length: 2400 }, (_, i) => Math.sin((2 * Math.PI * 440 * i) / 24000));
  const up = resample(pcm, 24000, 48000);
  assert.equal(up.length, 4800);
  for (let i = 1000; i < 3800; i += 97) assert.ok(Math.abs(up[i] - Math.sin((2 * Math.PI * 440 * i) / 48000)) < 1e-3);
  assert.deepEqual(resample(pcm, 24000, 24000), pcm);
});

/** Render `quanta` quanta of 128 frames and give the frames where the speech starts sounding (silence before). */
function onsets(v, quanta) {
  const L = new Float32Array(128), R = new Float32Array(128);
  const out = [];
  let prev = 0;
  for (let q = 0; q < quanta; q++) {
    L.fill(0); R.fill(0);
    v.renderAdd(L, R, null);
    for (let j = 0; j < 128; j++) {
      if (Math.abs(L[j]) > 0.01 && Math.abs(prev) <= 0.01) out.push(q * 128 + j);
      prev = L[j];
    }
  }
  return out;
}

test('speech-voices: a play with no pattern hits once, on the line\'s bar line', () => {
  const v = new SpeechVoices(48000);
  v.setClips({ a: new Float32Array(4800).fill(0.25) });
  assert.equal(v.call({ action: 'play', sample: 'a' }, { pos: 0, bpm: 120 }), null);
  assert.deepEqual(onsets(v, 1000), [0]);
  assert.equal(v.busy, false);
});

test('speech-voices: a pattern hits on every hit of its bars, bar after bar (120 BPM: a bar is 96000 frames)', () => {
  const v = new SpeechVoices(48000);
  v.setClips({ a: new Float32Array(4800).fill(0.25) });
  v.call({ action: 'play', sample: 'a', bars: [[0, 0.5], [0.25]] }, { pos: 0, bpm: 120 });
  assert.deepEqual(onsets(v, 2300), [0, 48000, 96000 + 24000, 192000, 240000]);
  v.call({ action: 'stop', sample: 'a' }, null);
  onsets(v, 4);
  assert.equal(v.busy, false);
});

test('speech-voices: a call that comes a little late starts that far into the clip, on the grid; a late one waits for the bar', () => {
  const v = new SpeechVoices(48000);
  const pcm = Float32Array.from({ length: 48000 }, (_, i) => (i < 3000 ? 0 : 0.25)); // silent for the first 3000 frames
  v.setClips({ a: pcm });
  v.call({ action: 'play', sample: 'a' }, { pos: 0.5, bpm: 120 }); // half a tick late: 3000 frames at 120 BPM
  assert.deepEqual(onsets(v, 4), [0]);
  const w = new SpeechVoices(48000);
  w.setClips({ a: new Float32Array(4800).fill(0.25) });
  w.call({ action: 'play', sample: 'a' }, { pos: 8, bpm: 120 }); // half a bar in: the next bar line, 8 ticks on
  assert.deepEqual(onsets(w, 400), [48000]);
});

test('speech-voices: a crop plays beats of the clip at the program\'s tempo; an unknown clip is a note', () => {
  const v = new SpeechVoices(48000);
  v.setClips({ a: new Float32Array(96000).fill(0.25) });
  assert.match(v.call({ action: 'play', sample: 'nope' }, null), /not ready/);
  v.call({ action: 'play', sample: 'a', crop: [0, 1] }, { pos: 0, bpm: 120 }); // one beat: 24000 frames
  const L = new Float32Array(128), R = new Float32Array(128);
  let last = -1;
  for (let q = 0; q < 300; q++) { L.fill(0); R.fill(0); v.renderAdd(L, R, null); for (let j = 0; j < 128; j++) if (Math.abs(L[j]) > 1e-6) last = q * 128 + j; }
  assert.ok(last >= 23900 && last < 24000, String(last));
});

test('engine-calls: `speech` play and stop are worklet ops; routed to a vocoder they are skipped, and so is that vocoder', () => {
  assert.deepEqual(mapCall('speech', { action: 'play', sample: 'h', text: 'hi', voice: 'easton', seed: 1 }).ops, [{ type: 'speech', params: { action: 'play', sample: 'h', text: 'hi', voice: 'easton', seed: 1 } }]);
  assert.equal(mapCall('speech', { action: 'stop', sample: 'h' }).ops[0].type, 'speech');
  assert.equal(mapCall('speech', { action: 'play', sample: 'h', route: 0 }).ignored, 'speech route=vocoder');
  assert.equal(mapCall('vocoder', { action: 'set', instance: 0, modulator: 'input:speech-vox', on: true }).ignored, 'vocoder modulator=input:speech-vox');
  assert.equal(mapCall('vocoder', { action: 'set', carrier: 'B', modulator: 'A', on: true }).ops.length, 1);
});
