// Your audio (js/local-audio*.js, js/audio-deck.js): the rules, the clock and the starts, with no browser.
//   node --test site/test/local-audio-unit.mjs
// The browser's half (it plays, on the grid, and nothing is sent) is site/test/local-audio-browser.mjs.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const js = path.join(path.dirname(fileURLToPath(import.meta.url)), '..', 'web', 'js');
const M = await import(path.join(js, 'local-audio-model.js'));
const D = await import(path.join(js, 'audio-deck.js'));
const U = await import(path.join(js, 'util.js'));
const { LocalAudio } = await import(path.join(js, 'local-audio.js'));
const { mapCall } = await import(path.join(js, 'engine-calls.js'));

const H = '0e5f0000000000000000000000000000000000000000000000000000000000aa';
const call = (action, more = {}, deck = 'A') => ({ op: 'call', noun: 'deck', params: { action, deck, ...more } });
const START = [call('file', { asset: `sha256:${H}` }), call('tempo', { bpm: 120 }), call('seek', { seconds: 0.5 }), call('play')];
const INFO = { ok: true, tempo: 120, files: [{ name: 'tape', kind: 'audio', sha256: H, bpm: 100 }] };

test('nothing in the feature can send: no api, fetch, beacon, socket or form in its files', () => {
  for (const f of ['local-audio.js', 'local-audio-model.js', 'audio-deck.js']) {
    const code = fs.readFileSync(path.join(js, f), 'utf8').replace(/\/\*[\s\S]*?\*\//g, '').replace(/^\s*\/\/.*$/gm, '').replace(/ \/\/ .*$/gm, '');
    assert.doesNotMatch(code, /\bfetch\b|XMLHttpRequest|sendBeacon|WebSocket|EventSource|\.api\b|api\.js|<form|localStorage/, f);
  }
});

test('a text that names a file is private whatever else is wrong with it', () => {
  assert.equal(U.namesAudio(`let a = audio "sha256:${H}"`), true);
  assert.equal(U.namesAudio(`let a = audio "sha256:${H}\nkcik x x`), true, 'half typed');
  assert.equal(U.namesAudio('let a = stems "'), true);
  assert.equal(U.namesAudio('deck A: kick x ~ x ~\n# audio is fun'), false);
});

test('limits: a phone takes less, and the words say how much would fit', () => {
  assert.equal(M.limitsFor({ mobile: true }), M.LIMITS.phone);
  assert.equal(M.limitsFor({ coarse: true, hover: false }), M.LIMITS.phone);
  assert.equal(M.limitsFor({ coarse: true, hover: true }), M.LIMITS.desktop, 'a laptop with a touch screen');
  assert.equal(M.limitsFor({ memory: 8 }), M.LIMITS.desktop);
  assert.equal(M.decodedBytes(60, 2, 48000), 23040000);
  assert.equal(M.tooLarge({ seconds: 180 }, M.LIMITS.phone), null, 'a three minute song fits a phone');
  assert.match(M.tooLarge({ seconds: 600 }, M.LIMITS.phone), /10:00 long and needs 220 MB.*most on this device is 96 MB, about 4:22 of it/);
  assert.equal(M.tooLarge({ seconds: 600 }, M.LIMITS.desktop), null);
  assert.match(M.tooLarge({ seconds: 600, held: 100 * 1024 * 1024 }, M.LIMITS.desktop), /other audio takes 100 MB/);
  assert.match(M.tooLarge({ size: 500 * 1024 * 1024 }, M.LIMITS.desktop), /500 MB/);
});

test('the line goes after the header, with `use restricted` once, and never with the file\'s name', () => {
  const text = '#! beatscript 2\n#! name: X\n\ntempo 120\ndeck A: kick x ~ x ~\n';
  const i = M.insertion(text, { hash: H, bpm: 100 });
  const out = text.slice(0, i.from) + i.text + text.slice(i.from);
  assert.equal(out, `#! beatscript 2\n#! name: X\n\ntempo 120\nuse restricted\nlet mytape = audio "sha256:${H}" bpm 100\ndeck A: kick x ~ x ~\n`);
  assert.equal(M.nameIn(out, H), 'mytape');
  const again = M.insertion(out, { hash: 'ab'.repeat(32) });
  assert.equal(again.name, 'mytape2');
  assert.doesNotMatch(again.text, /use restricted/);
  assert.equal(M.insertion('', { hash: H }).from, 0);
  const bare = M.insertion('tempo 120', { hash: H });
  assert.equal('tempo 120' + bare.text, `tempo 120\nuse restricted\nlet mytape = audio "sha256:${H}"\n`);
  assert.equal(M.freeDeck(text), 'B');
  assert.equal(M.freeDeck('deck A: kick x\ndeck B: kick x'), null);
});

test('a missing file is named plainly, and storage trouble is explained', () => {
  assert.match(M.missingWords([{ name: 'tape', sha256: H }]), /needs an audio file that is not in this browser: tape \(sha256 0e5f0000…\)\. The rest of the program plays without it\./);
  assert.match(M.missingWords([{ name: 'a', sha256: H }, { name: 'b', sha256: H }]), /needs 2 audio files.*without them/);
  assert.match(M.storageWords({ name: 'QuotaExceededError' }), /no room left.*until you close this tab/);
  assert.match(M.storageWords({ name: 'no-storage' }), /private window/);
});

test('mapCall: a file and a place are ops; a path, a stems set and a net\'s tempo are still not played', () => {
  assert.deepEqual(mapCall('deck', { action: 'file', deck: 'A', asset: `sha256:${H}` }).ops, [{ type: 'audio', deck: 'A', asset: `sha256:${H}` }]);
  assert.deepEqual(mapCall('deck', { action: 'seek', deck: 'B', seconds: 2 }).ops, [{ type: 'audio', deck: 'B', seconds: 2 }]);
  for (const p of [{ action: 'file', path: '/x.wav' }, { action: 'stems', asset: `sha256:${H}` }, { action: 'tempo', bpm: 1 }]) assert.ok(mapCall('deck', { deck: 'A', ...p }).ignored);
});

test('the calls of a pass become one start, at the program\'s tempo over the recording\'s', () => {
  const a = new D.AudioCalls();
  assert.equal(a.program(INFO), true);
  const net = { op: 'load_net', deck: 'B', envelope: {} };
  const g = a.gather([net, ...START]);
  assert.deepEqual(g.rest, [net]);
  assert.deepEqual(g.starts, [{ deck: 'A', on: true, id: H, seconds: 0.5, rate: 1.2 }]);
  assert.deepEqual(a.asked(g.starts, null)[0].at, null, 'with no clock yet: now');
  // the mixer's calls for that deck, and a net on it, go their old way
  const mix = { op: 'call', noun: 'mixer', params: { deck: 'A', volume: 0.5 } };
  assert.deepEqual(a.gather([mix]).rest, [mix]);
  a.gather([{ op: 'load_net', deck: 'A', envelope: {} }]);
  assert.deepEqual(a.gather([call('play')]).rest, [call('play')], 'a net\'s deck again');
});

test('a program with no recording is not touched', () => {
  const a = new D.AudioCalls();
  assert.equal(a.program({ files: [] }), false);
  assert.equal(a.concerns([call('play'), { op: 'play', deck: 'A', on: true }, { op: 'call', noun: 'mixer', params: { deck: 'A', volume: 1 } }]), false);
});

test('a line is armed a bar early, once, and the runtime\'s own word for it is not sent again', () => {
  const a = new D.AudioCalls();
  a.program(INFO);
  a.asked(a.gather(START).starts, null);
  const next = { bar: 2, calls: [call('seek', { seconds: 12 }), call('play')] };
  const armed = a.ahead(next, 5);
  assert.deepEqual(armed, [{ type: 'audioAt', at: 8, deck: 'A', on: true, id: H, seconds: 12, rate: 1.2 }]);
  assert.deepEqual(a.ahead(next, 6), [], 'said once');
  assert.deepEqual(a.asked(a.gather(next.calls).starts, 8.1), [], 'and not again when its line is crossed');
  // the page was held up for more than a bar: what was armed began on its line, and is not begun again on a later one
  const late = { bar: 3, calls: [call('seek', { seconds: 20 }), call('play')] };
  a.ahead(late, 9);
  assert.deepEqual(a.asked(a.gather(late.calls).starts, 16.5), []);
  // an edit is waiting: what was armed is taken back
  a.ahead({ bar: 3, calls: [call('pause')] }, 9);
  assert.deepEqual(a.ahead(null, 10), [{ type: 'audioCancel', deck: 'A' }]);
  // a call that was not armed goes with the beat of the line it is for
  assert.deepEqual(a.asked(a.gather([call('pause')]).starts, 12.3), [{ type: 'audioAt', at: 12, deck: 'A', on: false }]);
});

test('a net\'s last step is the one before its top, not the top', () => {
  assert.equal(D.netTicks({ tick: 0, position: 0 }), 0, 'not begun');
  assert.equal(D.netTicks({ tick: 1, position: 1.25 }), 0.25);
  assert.equal(D.netTicks({ tick: 31, position: 31.5 }), 30.5);
  assert.equal(D.netTicks({ tick: 0, position: 0.5 }), -0.5);
});

/** A Dj that writes down what it is asked, with the frame it was asked at. */
function rig({ net = () => null } = {}) {
  const log = [];
  let frame = 0;
  const dj = {
    render(l) { frame += l.length; },
    set_playing(d, on) { log.push([frame, d, on]); },
    audio_put() {},
    audio_start(d, s, r) { log.push([frame, d, +s.toFixed(6), r]); },
    audio_begin() {}, audio_write() {}, audio_finish() {}, audio_drop() {}, audio_bytes: () => 0, memory: () => 0,
  };
  const posted = [];
  const a = new D.AudioDecks(48000, { net: (d) => net(d, frame), post: (m) => posted.push(m) });
  const go = (frames) => { for (let i = 0; i < frames; i += 128) a.render(dj, new Float32Array(128), new Float32Array(128)); };
  a.message(dj, { type: 'audioClock', bpm: 120 });
  a.message(dj, { type: 'audioFinish', id: H, n: 1, frames: 48000 * 60 });
  return { a, dj, log, posted, go };
}

test('the audio thread starts and stops on the sample of the beat, inside a quantum', () => {
  const { a, dj, log, go } = rig();
  a.message(dj, { type: 'audioAt', at: null, deck: 'A', on: true, id: H, seconds: 0.5, rate: 1.2 });
  a.message(dj, { type: 'audioAt', at: 4, deck: 'A', on: false });
  go(100000);
  assert.deepEqual(log, [[0, 'A', 0.5, 1.2], [96000, 'A', false]], 'bar 1 at 120 BPM is 96000 samples in (and 96000 is a quantum\'s edge)');
  a.message(dj, { type: 'audioAt', at: 9, deck: 'A', on: true, id: H, seconds: 2, rate: 1 });
  go(200000);
  assert.deepEqual(log[2], [216000, 'A', 2, 1], 'beat 9: 216000 is 64 samples into its quantum');
});

test('a start that comes late begins as far into the recording as it is late, and goes round at the end', () => {
  const { a, dj, log, go } = rig();
  a.message(dj, { type: 'audioAt', at: null, deck: 'A', on: true, id: H, seconds: 0, rate: 1 });
  go(48000);
  const f = 48000 + (128 - (48000 % 128)) % 128;
  a.message(dj, { type: 'audioAt', at: 0, deck: 'A', on: true, id: H, seconds: 59.5, rate: 2 });
  assert.ok(Math.abs(log[1][2] - ((59.5 + (2 * f) / 48000) % 60)) < 1e-5, String(log[1]));
});

test('the clock follows the net that plays, never goes back, and runs on through a stretch with no net', () => {
  let on = true;
  // a net of two bars that goes round, at 120 BPM
  const { a, dj, go } = rig({ net: (d, frame) => (d === 'B' && on ? { pos: (((frame / 48000) * 2) % 8) * 4, bpm: 120 } : null) });
  let last = -1;
  for (let i = 0; i < 60; i++) { go(12800); const b = a.grid().beat; assert.ok(b >= last); last = b; }
  assert.ok(Math.abs(last - (60 * 12800) / 24000) < 0.02, `${last}`);
  assert.equal(a.grid().deck, 'B');
  on = false;
  go(48000);
  assert.ok(Math.abs(a.grid().beat - last - 2) < 0.02, 'a second more is two beats more');
  assert.equal(a.grid().deck, 'B', 'and it is still the same count');
  void dj;
});

test('a file that is not here keeps its place in silence, and comes in there when it is added', () => {
  const { a, dj, log, go } = rig();
  const other = 'ab'.repeat(32);
  a.message(dj, { type: 'audioAt', at: null, deck: 'A', on: true, id: other, seconds: 1, rate: 1 });
  go(48000);
  assert.deepEqual(log, []);
  assert.equal(a.state('A').playing, false, 'it does not say that it plays');
  assert.ok(a.grid().beat > 1.9, 'the program goes on');
  a.message(dj, { type: 'audioFinish', id: other, n: 1, frames: 48000 * 60 });
  assert.equal(log.length, 1);
  assert.ok(Math.abs(log[0][2] - 2) < 0.01, `a second later it is a second further: ${log[0][2]}`);
});

test('a program put on right after a stop does not take the old net for its clock', () => {
  const playing = { A: false, B: true };
  const { a, dj, go } = rig({ net: (d) => (playing[d] ? { pos: 5, bpm: 120 } : null) });
  dj.set_playing = (d, on) => { playing[d] = on; };
  a.message(dj, { type: 'audioEnd', turn: 1 });
  a.message(dj, { type: 'audioClock', bpm: 100, turn: 2, fresh: true });
  go(1280);
  assert.equal(a.grid(), null, 'no clock until something of the new program sounds');
  assert.equal(a.turn, 2);
  // but a recording added to a program that plays goes by the net that plays
  playing.B = true;
  a.message(dj, { type: 'audioClock', bpm: 100, turn: 3, fresh: false });
  go(1280);
  assert.ok(a.grid().beat >= 1.25);
});

test('the end of the program stops the recordings and the clock; a net that lands takes the deck back', () => {
  const { a, dj, log, go } = rig();
  a.message(dj, { type: 'audioAt', at: null, deck: 'A', on: true, id: H, seconds: 0, rate: 1 });
  a.message(dj, { type: 'audioAt', at: 40, deck: 'B', on: true, id: H, seconds: 0, rate: 1 });
  go(4800);
  a.leave('B');
  assert.equal(a.due.length, 0);
  a.message(dj, { type: 'audioEnd' });
  assert.deepEqual(log.at(-1).slice(1), ['A', false]);
  assert.equal(a.grid(), null);
  a.leave('A');
  assert.equal(a.has('A'), false);
});

// ---- the page's half, with a store and an engine that write down what they are given ------------------------------------------

const bytes = new TextEncoder().encode('not really audio').buffer;
const HASH = M.hex(await crypto.subtle.digest('SHA-256', bytes));

function page({ store, files = [{ name: 'tape', kind: 'audio', sha256: HASH, bpm: null }], decode } = {}) {
  const held = new Set();
  const engine = { sent: [], dropped: [], audioHeld: () => ({ ids: [...held] }), audioFile: async (id, ch) => { engine.sent.push([id, ch.length]); held.add(id); }, audioDrop: (id) => { held.delete(id); engine.dropped.push(id); } };
  const app = { ctx: { sampleRate: 48000 }, ensureAudio: () => null, engine, beatscript: { audio: () => ({ ok: true, tempo: 120, files }) }, emit() {} };
  const la = new LocalAudio(app, { store, limits: M.LIMITS.phone });
  la.decode = decode || (async () => ({ length: 48000, duration: 1, numberOfChannels: 2, getChannelData: () => new Float32Array(48000) }));
  la.duration = async () => 1;
  return { la, engine };
}
const memoryStore = () => {
  const f = new Map(), b = new Map();
  return { f, b, list: async () => [...f.values()], put: async (i, x) => { f.set(i.hash, i); b.set(i.hash, x); }, bytes: async (h) => b.get(h), remove: async (h) => { f.delete(h); b.delete(h); } };
};
const file = { name: 'My Secret Demo.wav', size: bytes.byteLength, arrayBuffer: async () => bytes.slice(0) };

test('add, play, remove: found again by its hash, and asked for once it is gone', async () => {
  const store = memoryStore();
  const { la, engine } = page({ store });
  assert.deepEqual((await la.prepare('', engine)).missing, [{ name: 'tape', sha256: HASH }]);
  const r = await la.add(file);
  assert.equal(r.ok, true);
  assert.equal(r.file.hash, HASH);
  assert.deepEqual((await la.prepare('', engine)).missing, []);
  assert.deepEqual(engine.sent, [[HASH, 2]]);
  await la.prepare('', engine);
  assert.equal(engine.sent.length, 1, 'the engine has it: not decoded again');
  // the next visit
  const next = page({ store });
  assert.deepEqual((await next.la.prepare('', next.engine)).missing, []);
  assert.equal((await next.la.remove(HASH)).ok, true);
  assert.deepEqual(next.engine.dropped, [HASH]);
  assert.equal(store.b.size, 0);
  assert.equal((await next.la.prepare('', next.engine)).missing.length, 1);
});

test('bytes that are not what they were are not played: the file is asked for', async () => {
  const store = memoryStore();
  const { la, engine } = page({ store });
  await la.add(file);
  store.b.set(HASH, new ArrayBuffer(8));
  assert.equal((await la.prepare('', engine)).missing.length, 1);
  assert.equal(la.list().length, 0);
});

test('a browser that keeps nothing still plays the file in this tab, and says so', async () => {
  const no = () => Promise.reject(Object.assign(new Error('x'), { name: 'QuotaExceededError' }));
  const { la, engine } = page({ store: { list: no, put: no, bytes: no, remove: no } });
  const r = await la.add(file);
  assert.equal(r.ok, true);
  assert.match(r.note, /until you close this tab/);
  assert.deepEqual((await la.prepare('', engine)).missing, []);
});

test('a file too long for the device, or that will not decode, is refused in words and not kept', async () => {
  const store = memoryStore();
  const { la } = page({ store });
  la.duration = async () => 3600;
  assert.match((await la.add(file)).error, /60:00 long/);
  la.duration = async () => null; // the header does not say: the decoded length does
  la.decode = async () => ({ length: 1, duration: 3600, numberOfChannels: 2 });
  assert.match((await la.add(file)).error, /60:00 long/);
  la.decode = async () => { throw new Error('no'); };
  assert.match((await la.add(file)).error, /cannot play this file/);
  assert.equal(store.f.size, 0);
});
