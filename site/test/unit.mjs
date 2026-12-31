// Unit tests for the page's pure JavaScript (no npm: node:test and node:assert).
//   node --test site/test/unit.mjs
// Where the real wasm is built (site/web/wasm, which is never in git) the follow-scroll, the markers and the
// highlighter are tested against the real runtime; without it those tests run on the page's JS mock.

import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const web = path.join(here, '..', 'web');
const J = (f) => import(pathToFileURL(path.join(web, 'js', f)).href);

const { WavStream, wavHeader } = await J('wav.js');
const { spansToHtml, plainSpans, normClass } = await J('highlight.js');
const geo = await J('geometry.js');
const { Follow, SCROLL_SECS, PAUSE_SECS, blockEnd } = await J('follow.js');
const { deriveModel, fade, lampStyle, COLORS } = await J('markers-model.js');
const errs = await J('errors.js');
const { headerModel, sectionIndex, programName, arrangePlay, arrangeLabel } = await J('header-model.js');
const { chooseSource, renderEndedMessage } = await J('source-model.js');
const { parseProgramLd, readProgramView } = await J('program-ld.js');
const { StreamPlayer } = await J('stream-player.js');
const { mapCaret } = await J('util.js');
const { parseMixer, reportedMixer } = await J('mixer-model.js');
const { makeFacade } = await J('wasm.js');
const { SHARE_RIGHTS, AUTHORSHIP_PATH } = await J('rights.js');
const { mapCall, MoveScheduler } = await J('engine-calls.js');
const { SpeechVoices } = await J('speech-voices.js');
const { DeckClock } = await J('deck-clock.js');
const mockMod = (await J('wasm-mock.js')).mockModule();

// the real wasm when it is built, else the mock. BEATSCRIPT_REQUIRE_WASM=1 (a build host's run) makes a missing module a
// failure instead (the test below), so a run that should test the real module cannot pass on the mock by skipping.
let realWasm = false;
let realMod = null;
let facade;
{
  const glue = path.join(web, 'wasm', 'beatscript.js');
  if (fs.existsSync(glue) && !process.env.BEATSCRIPT_MOCK_WASM) {
    const m = await import(pathToFileURL(glue).href);
    m.initSync({ module: fs.readFileSync(path.join(web, 'wasm', 'beatscript_bg.wasm')) });
    facade = makeFacade(m);
    realMod = m;
    realWasm = true;
  } else facade = makeFacade(mockMod);
}
console.log(`# markers/follow tests run on the ${realWasm ? 'REAL wasm' : 'JS mock'}`);

// ---------------------------------------------------------------------------------------------------------------
// the streaming WAV parser
// ---------------------------------------------------------------------------------------------------------------

function pcm16(frames, ch = 2, seed = 1) {
  const b = new Uint8Array(frames * ch * 2);
  const dv = new DataView(b.buffer);
  let x = seed;
  for (let i = 0; i < frames * ch; i++) {
    x = (x * 1103515245 + 12345) & 0x7fffffff;
    dv.setInt16(i * 2, (x % 65536) - 32768, true);
  }
  return b;
}
const cat = (...a) => { const o = new Uint8Array(a.reduce((n, x) => n + x.length, 0)); let p = 0; for (const x of a) { o.set(x, p); p += x.length; } return o; };

test('wav: a whole stream in one chunk', () => {
  const body = pcm16(1000);
  const w = new WavStream();
  const out = w.push(cat(wavHeader(), body));
  assert.equal(out.frames, 1000);
  assert.equal(w.header.sampleRate, 44100);
  assert.equal(w.header.channels, 2);
  assert.equal(w.header.dataSize, null, 'unknown size 0xFFFFFFFF is a stream');
  const dv = new DataView(body.buffer);
  assert.equal(out.channels[0][0], dv.getInt16(0, true) / 32768);
  assert.equal(out.channels[1][999], dv.getInt16(999 * 4 + 2, true) / 32768);
});

test('wav: any chunking gives the same samples (header split, half frames, one byte at a time)', () => {
  const body = pcm16(5000);
  const stream = cat(wavHeader(), body);
  const whole = new WavStream().push(stream);
  for (const sizes of [[1], [3], [7, 5, 11], [44], [45], [4410], [100000]]) {
    const w = new WavStream();
    const parts = [[], []];
    let pos = 0;
    let i = 0;
    while (pos < stream.length) {
      const n = Math.min(sizes[i++ % sizes.length], stream.length - pos);
      const o = w.push(stream.subarray(pos, pos + n));
      pos += n;
      if (o) o.channels.forEach((c, k) => parts[k].push(c));
    }
    for (let k = 0; k < 2; k++) {
      const all = new Float32Array(parts[k].reduce((n, x) => n + x.length, 0));
      let p = 0;
      for (const x of parts[k]) { all.set(x, p); p += x.length; }
      assert.deepEqual(all, whole.channels[k], `sizes ${sizes}`);
    }
    assert.equal(w.seconds, 5000 / 44100);
  }
});

test('wav: a finite data size stops at it; extra chunks before data are skipped; 32-bit float works', () => {
  const body = pcm16(100);
  const w = new WavStream();
  const o = w.push(cat(wavHeader({ dataSize: 100 * 4 }), body, new Uint8Array(40)));
  assert.equal(o.frames, 100, 'bytes after the data chunk are ignored');
  // a LIST chunk between fmt and data
  const h = wavHeader();
  const list = new Uint8Array(8 + 6);
  list.set([0x4c, 0x49, 0x53, 0x54], 0);
  new DataView(list.buffer).setUint32(4, 6, true);
  const w2 = new WavStream();
  const o2 = w2.push(cat(h.subarray(0, 36), list, h.subarray(36), pcm16(10)));
  assert.equal(o2.frames, 10);
  // float32
  const f = new Float32Array([0.5, -0.25, 1, -1]);
  const w3 = new WavStream();
  const o3 = w3.push(cat(wavHeader({ format: 3, bits: 32 }), new Uint8Array(f.buffer)));
  assert.deepEqual([...o3.channels[0]], [0.5, 1]);
  assert.deepEqual([...o3.channels[1]], [-0.25, -1]);
});

test('wav: not a WAV, or a format it cannot read, is refused in words', () => {
  assert.throws(() => new WavStream().push(new TextEncoder().encode('<html>not audio at all</html>')), /not a WAV/);
  assert.throws(() => new WavStream().push(wavHeader({ bits: 24 })), /not supported/);
});

// ---------------------------------------------------------------------------------------------------------------
// highlight overlay mapping + geometry
// ---------------------------------------------------------------------------------------------------------------

test('highlight: spans become classed html, text is escaped, gaps stay plain, overlaps do not duplicate text', () => {
  const t = 'a<b & "c"\n';
  const html = spansToHtml(t, [[0, 1, 'word'], [1, 2, 'operator'], [2, 3, 'bogus-class'], [6, 9, 'string']]);
  assert.match(html, /<span class="c-word">a<\/span>/);
  assert.match(html, /<span class="c-op">&lt;<\/span>/);
  assert.match(html, /<span class="c-word">b<\/span>/, 'an unknown class falls back to plain');
  assert.match(html, /&amp; /);
  assert.ok(html.endsWith(' '), 'a text ending in a newline gets a trailing space so the last line keeps its height');
  // text content survives every shape of spans
  const strip = (s) => s.replace(/<[^>]+>/g, '').replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&quot;/g, '"').replace(/&amp;/g, '&').replace(/&#39;/g, "'");
  for (const spans of [[], [[0, 3, 'word'], [2, 5, 'number']], [[5, 99, 'word'], [0, 0, 'word']], [[4, 2, 'word']]]) {
    assert.equal(strip(spansToHtml(t, spans)).replace(/ $/, ''), t.replace(/\n$/, '\n'), JSON.stringify(spans));
  }
  assert.equal(normClass('Operator'), 'op');
  assert.equal(normClass('generator'), 'generator');
});

test('highlight: the plain fallback colours only comments, and not a sharp inside a word', () => {
  const t = 'key f#m # a comment\nbass a#2 x\n# whole line\n';
  const spans = plainSpans(t);
  assert.deepEqual(spans.map(([a, b]) => t.slice(a, b)), ['# a comment', '# whole line']);
});

test('highlight: the real beatscript_highlight covers the text exactly and speaks only the 14 classes', { skip: !realWasm }, () => {
  const text = fs.readFileSync(path.join(here, '..', 'examples', 'markers-demo.beatscript'), 'utf8');
  const spans = facade.highlight(text);
  assert.ok(spans.length > 50);
  const known = new Set(['comment', 'keyword', 'role', 'action', 'deck', 'number', 'step', 'rest', 'generator', 'param', 'operator', 'word', 'string', 'error']);
  let prev = 0;
  for (const [a, b, c] of spans) {
    assert.ok(known.has(c), `class ${c}`);
    assert.ok(a >= prev && b > a && b <= text.length, `span ${a}..${b}`);
    prev = b;
  }
  const strip = (s) => s.replace(/<[^>]+>/g, '').replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&quot;/g, '"').replace(/&#39;/g, "'").replace(/&amp;/g, '&');
  assert.equal(strip(spansToHtml(text, spans)), `${text} `);
  // the keyword span for "tempo" starts at the text's "tempo"
  const tempo = text.indexOf('tempo');
  assert.ok(spans.some(([a, b, c]) => a === tempo && b === tempo + 5 && c === 'keyword'));
});

test('geometry: lines, visual columns with tabs, and rectangles for one-line and many-line spans', () => {
  const t = 'ab\n\tcd ef\n  gh {\n    x\n  }\n';
  const st = geo.lineStarts(t);
  assert.deepEqual(st, [0, 3, 10, 17, 23, 27]);
  assert.equal(geo.lineOf(st, 0), 0);
  assert.equal(geo.lineOf(st, 3), 1);
  assert.equal(geo.lineOf(st, 9), 1);
  assert.equal(geo.lineOf(st, 10), 2);
  assert.equal(geo.visualCol(t, 3, 4), 2, 'a tab is two columns');
  assert.equal(geo.visualCol(t, 3, 5), 3);
  assert.equal(geo.maxCols(t), 7);
  assert.deepEqual(geo.rectsForSpan(t, st, 4, 6), [{ line: 1, c0: 2, c1: 4 }]);
  // a block from the `{` on line 2 to the `}` on line 4
  const open = t.indexOf('{');
  const close = t.lastIndexOf('}') + 1;
  assert.deepEqual(geo.rectsForSpan(t, st, open, close), [{ line: 2, c0: 5, c1: 6 }, { line: 3, c0: 4, c1: 5 }, { line: 4, c0: 2, c1: 3 }]);
  assert.deepEqual(geo.rectsForSpan(t, st, 1, 1), [{ line: 0, c0: 1, c1: 2 }], 'an empty span still shows one cell');
  assert.equal(geo.offsetOfLineCol(t, st, 2, 3), 5);
  assert.deepEqual(geo.lineColOf(t, st, 5), { line: 2, col: 3 });
});

test('geometry: UTF-8 byte offsets become UTF-16 offsets (the runtime counts bytes, JS counts code units)', () => {
  const t = 'é # ☃ x 😀 y\n';
  const m = geo.makeByteMapper(t);
  const enc = new TextEncoder();
  for (const ch of ['x', 'y', '#']) {
    const i = t.indexOf(ch);
    const byte = enc.encode(t.slice(0, i)).length;
    assert.equal(m(byte), i, ch);
  }
  assert.equal(geo.makeByteMapper('plain')(3), 3, 'ASCII text is the identity');
  assert.deepEqual(geo.spanRange({ start: 1, end: 2, start16: 7, end16: 9 }, (x) => x), [7, 9], 'start16/end16 win when present');
  assert.deepEqual(geo.spanRange({ start: 1, end: 2 }, m), [m(1), m(2)]);
  // a column in code points: the emoji is one column but two code units
  const st = geo.lineStarts(t);
  assert.equal(geo.visualCol(t, 0, t.indexOf('y')), 10);
});

// ---------------------------------------------------------------------------------------------------------------
// the follow-scroll rules, on a program and a fake clock (the desktop's tests, ported)
// ---------------------------------------------------------------------------------------------------------------

const LINE_H = 20;
const VIEW_H = 200;

function program(pad) {
  let t = 'tempo 124\nkey am\nsection one 4 bars {\n  deck A: kick x ~ ~ ~ x ~ ~ ~\n}\n';
  for (let i = 0; i < pad; i++) t += `# pad ${i}\n`;
  t += 'section two 4 bars {\n  deck A: kick x ~ x ~\n  master: filter lp 300 -> 2800 over 4 bars\n  at bar 2: master: reverb 0.3\n}\n';
  t += 'section three 4 bars {\n  deck A: kick x x x x\n}\narrange one two three\n';
  for (let i = 0; i < 40; i++) t += `# tail ${i}\n`;
  return t;
}
const layoutOf = (text, viewH) => {
  const n = text.split('\n').length - 1;
  return { lineTops: Array.from({ length: n }, (_, i) => i * LINE_H), lineH: LINE_H, viewH, contentH: n * LINE_H };
};
const lineIdx = (text, starts) => text.split('\n').findIndex((l) => l.trimStart().startsWith(starts));

class Run {
  constructor(text) {
    this.run = facade.newRun();
    this.text = text;
    const ev = this.run.eval(text);
    assert.ok(ev.ok, JSON.stringify(ev.diagnostics));
    this.beat = 8;
    this.playing = { A: false, B: false };
    this.step(0); // the start commands
  }
  step(db = 0.25) {
    this.beat += db;
    const cmds = this.run.service({ deck: 'A', beat: this.beat, bpm: 124, playing: { ...this.playing } });
    for (const c of cmds) if (c.op === 'play') this.playing[c.deck] = !!c.on;
    return (this.beat * 60) / 124;
  }
  marks() { return this.run.marks(); }
  headerStart() { const h = this.marks().header; return h ? (h.span.start16 ?? h.span.start) : null; }
  until(name) {
    const at = this.text.indexOf(`section ${name}`);
    for (let i = 0; i < 4000; i++) {
      const t = this.step();
      if (this.headerStart() === at) return t;
    }
    throw new Error(`never reached section ${name}`);
  }
}

/** One editor frame: the follow's answer applied to the offset, as the scroller would. */
function frame(f, run, layout, st, now) {
  const marks = run.marks();
  const fr = { marks, text: run.text, layout, offset: st.offset, fresh: true, now };
  const v = f.update(fr);
  if (v != null) { st.offset = v; f.observe(v, now); } else f.observe(st.offset, now);
  return v;
}

test('follow: a new section scrolls so its header sits near the top, in about 300 ms, and then leaves the scroll alone', () => {
  const text = program(20);
  const layout = layoutOf(text, VIEW_H);
  const run = new Run(text);
  const f = new Follow();
  const st = { offset: 0 };
  let now = run.until('one');
  frame(f, run, layout, st, now);
  assert.equal(st.offset, 0);
  now = run.until('two');
  const header = lineIdx(text, 'section two');
  const want = header * LINE_H - LINE_H;
  const first = frame(f, run, layout, st, now);
  assert.ok(first != null && first >= 0 && first < want, `it starts moving, not jumping: ${first} of ${want}`);
  const mid = frame(f, run, layout, st, now + SCROLL_SECS / 2);
  assert.ok(mid > first && mid < want, `halfway: ${mid}`);
  const end = frame(f, run, layout, st, now + SCROLL_SECS + 0.01);
  assert.ok(Math.abs(end - want) < 0.01, `${end} vs ${want}`);
  assert.equal(frame(f, run, layout, st, now + 0.5), null);
  assert.ok((header + 4) * LINE_H + LINE_H <= st.offset + VIEW_H, 'the whole block is in view');
  const t3 = run.until('three');
  frame(f, run, layout, st, t3);
  const there = frame(f, run, layout, st, t3 + SCROLL_SECS + 0.01);
  assert.ok(Math.abs(there - (lineIdx(text, 'section three') * LINE_H - LINE_H)) < 0.01);
});

test('follow: a manual scroll pauses for eight seconds or until the next section; within a section the pause holds', () => {
  const text = program(20);
  const layout = layoutOf(text, VIEW_H);
  const run = new Run(text);
  const f = new Follow();
  const st = { offset: 0 };
  const now = run.until('two');
  frame(f, run, layout, st, now);
  frame(f, run, layout, st, now + SCROLL_SECS + 0.01);
  const followed = st.offset;
  const t = now + 1;
  st.offset = followed + 150;
  assert.equal(f.observe(st.offset, t), true, 'a scroll the follow did not make is the user\'s');
  assert.ok(f.paused(t + PAUSE_SECS - 0.1) && !f.paused(t + PAUSE_SECS + 0.1));
  const t3 = run.until('three');
  assert.ok(t3 < t + PAUSE_SECS, 'the third section starts inside the pause');
  assert.notEqual(frame(f, run, layout, st, t3), null, 'the next section lifts the pause and scrolls');
  const again = t3 + 1;
  f.observe(st.offset + 90, again);
  const held = { offset: st.offset + 90 };
  assert.equal(frame(f, run, layout, held, again + 0.5), null);
  assert.equal(held.offset, st.offset + 90);
});

test('follow: nothing scrolls while the text differs from the evaluated text or follow is off; switching on goes to the playing section', () => {
  const text = program(20);
  const layout = layoutOf(text, VIEW_H);
  const run = new Run(text);
  const f = new Follow();
  const st = { offset: 0 };
  const now = run.until('two');
  const marks = run.marks();
  const edited = `${text}# a thought\n`;
  const fr = { marks, text: edited, layout, offset: 0, fresh: false, now };
  assert.equal(f.update(fr), null);
  assert.deepEqual(f.edges(fr), []);
  assert.deepEqual(f.defFlash(fr), []);
  f.setOn(false);
  assert.equal(frame(f, run, layout, st, now), null);
  f.setOn(true);
  assert.notEqual(frame(f, run, layout, st, now + 1), null);
});

test('follow: a section taller than the view follows the lines firing now', () => {
  const text = program(20);
  const layout = layoutOf(text, 3 * LINE_H);
  const run = new Run(text);
  const f = new Follow();
  const st = { offset: 0 };
  const now = run.until('two');
  frame(f, run, layout, st, now);
  frame(f, run, layout, st, now + SCROLL_SECS + 0.01);
  const first = lineIdx(text, 'section two');
  const top = first * LINE_H - LINE_H;
  const bottom = (first + 4) * LINE_H + LINE_H;
  assert.ok(st.offset >= top - 0.01 && st.offset + 3 * LINE_H <= bottom + 0.01, `${st.offset} within ${top}..${bottom}`);
  const kick = (first + 1) * LINE_H;
  assert.ok(run.marks().fires.length > 0, 'something fired');
  assert.ok(kick >= st.offset - 0.01 && kick < st.offset + 3 * LINE_H + 0.01, `the kick line at ${kick}, view ${st.offset}..${st.offset + 3 * LINE_H}`);
});

test('follow: a ramp or timed line that fires off-screen gets an edge arrow with its line number, up or down', () => {
  const text = program(20);
  const layout = layoutOf(text, VIEW_H);
  const run = new Run(text);
  const f = new Follow();
  run.until('two');
  const marks = run.marks();
  const fr = { marks, text, layout, offset: 0, fresh: true, now: 0 };
  const filter = lineIdx(text, 'master: filter') + 1;
  assert.ok(f.edges(fr).some((e) => e.line === filter && e.above === false), JSON.stringify(f.edges(fr)));
  assert.deepEqual(f.edges({ ...fr, offset: (lineIdx(text, 'section two') - 1) * LINE_H }), []);
  assert.ok(f.edges({ ...fr, offset: lineIdx(text, 'section three') * LINE_H }).some((e) => e.line === filter && e.above === true));
});

test('follow: a def body playing out of reach flashes its header (and an arrow names it)', () => {
  const text = `tempo 124\nkey am\ndef groove(deck) {\n  deck $deck: kick x ~ x ~\n}\n${'# pad\n'.repeat(30)}section one 8 bars {\n  groove(A)\n}\narrange one\n`;
  const layout = layoutOf(text, VIEW_H);
  const run = new Run(text);
  const f = new Follow();
  run.until('one');
  let flashed = false;
  for (let i = 0; i < 16 && !flashed; i++) {
    run.step();
    const fr = { marks: run.marks(), text, layout, offset: 0, fresh: true, now: 0 };
    if (JSON.stringify(f.defFlash(fr)) === '[2]') {
      flashed = true;
      const low = { ...fr, offset: lineIdx(text, 'section one') * LINE_H };
      assert.ok(f.edges(low).some((e) => e.line === 3 && e.above), JSON.stringify(f.edges(low)));
    }
  }
  assert.ok(flashed, "the def's header (line 3) flashes while its body plays");
});

test('follow: blockEnd finds the closing brace of nested blocks', () => {
  const t = 'section a 4 bars {\n  repeat 2 {\n    x\n  }\n}\nnext\n';
  const st = geo.lineStarts(t);
  assert.equal(blockEnd(t, st, 0), 4);
  assert.equal(blockEnd(t, st, 5), 5, 'a line with no block is its own end');
});

// ---------------------------------------------------------------------------------------------------------------
// markers: a pure function of (marks, text, time)
// ---------------------------------------------------------------------------------------------------------------

test('markers: the gutter dots follow the desktop rules (later draws win: control > fire > playing; red for held)', () => {
  const text = 'a x\nb y\nc z\nd w\ne v\n';
  const sp = (start, end) => ({ start, end, start16: start, end16: end });
  const line = (n) => sp(n * 4, n * 4 + 3);
  const marks = {
    header: { span: line(0), progress: 0.25 },
    active_lines: [line(1), line(2), line(3)],
    fires: [{ deck: 'A', role: 'kick', age_beats: 0.25, spans: [sp(6, 7), line(1)], call_sites: [] }],
    controls: [{ line: 'ramp', span: line(2), via: [], age_beats: 0.5, progress: 0.4, held: false }, { line: 'held', span: line(3), via: [], age_beats: null, progress: null, held: true }],
    generation: null, generation_flash_beats: null, evolve_spans: [],
  };
  const m = deriveModel(marks, text, { now: 0 });
  assert.equal(m.gutter.get(1).kind, 'fire');
  assert.equal(m.gutter.get(1).k, 0.75);
  assert.equal(m.gutter.get(2).kind, 'ramp', 'a ramping control line is teal');
  assert.equal(m.gutter.get(3).kind, 'held', 'a line holding something changed is red');
  assert.equal(m.gutter.get(4), undefined);
  assert.equal(m.header.line, 0);
  const bars = Object.fromEntries(m.bars.map((b) => [b.kind, b]));
  assert.equal(bars.section.frac, 0.25);
  assert.equal(bars.ramp.frac, 0.4);
  assert.equal(bars.ramp.line, 2);
  // a token lamp at the token, brighter when younger
  const tok = m.lamps.find((l) => l.kind === 'tok');
  assert.deepEqual([tok.line, tok.c0, tok.c1, tok.k, tok.text], [1, 2, 3, 0.75, 'y']);
  // the control line's glow: fades over two beats
  const glow = m.lamps.find((l) => l.kind === 'ctl');
  assert.ok(Math.abs(glow.k - 0.75 * 0.42) < 1e-9);
});

test('markers: intensity is f(age): fade over one beat for a token, two for a control line, six for a generation', () => {
  assert.equal(fade(0, 1), 1);
  assert.equal(fade(0.5, 1), 0.5);
  assert.equal(fade(1, 1), 0);
  assert.equal(fade(3, 2), 0);
  assert.equal(fade(null, 2), 0);
  assert.equal(fade(3, 6), 0.5);
  const dim = lampStyle(0.1);
  const bright = lampStyle(1);
  assert.notEqual(dim.background, bright.background);
  assert.equal(bright.background, `rgb(${COLORS.amber.join(',')})`);
});

test('markers: the same marks and time give the identical model; reduced motion softens and never strobes', () => {
  const text = 'tempo 120\nkick x\n';
  const sp = (start, end) => ({ start, end, start16: start, end16: end });
  const marks = { header: null, active_lines: [], fires: [{ deck: 'A', role: 'kick', age_beats: 0.1, spans: [sp(15, 16), sp(10, 16)], call_sites: [] }], controls: [], generation: 2, generation_flash_beats: 1, evolve_spans: [sp(10, 16)] };
  assert.deepEqual(deriveModel(marks, text, { now: 3.5, defFlash: [1] }), deriveModel(marks, text, { now: 3.5, defFlash: [1] }));
  const full = deriveModel(marks, text, { reduced: false, now: 0 });
  const soft = deriveModel(marks, text, { reduced: true, now: 0 });
  assert.ok(full.lamps.find((l) => l.kind === 'tok').k > soft.lamps.find((l) => l.kind === 'tok').k, 'softer peak');
  assert.equal(full.gen.n, 2);
  // the pulse of a def flash is a function of time (so a fake clock can step it), and constant when reduced
  const a = deriveModel(marks, text, { reduced: false, now: 0.1, defFlash: [0] }).gutter.get(0).k;
  const b = deriveModel(marks, text, { reduced: false, now: 0.3, defFlash: [0] }).gutter.get(0).k;
  assert.notEqual(a, b);
  assert.equal(deriveModel(marks, text, { reduced: true, now: 0.1, defFlash: [0] }).gutter.get(0).k, deriveModel(marks, text, { reduced: true, now: 9, defFlash: [0] }).gutter.get(0).k);
});

test('markers: against the real runtime on a fake clock, token lamps and dots appear on the lines that play', () => {
  const text = program(0).replace(/(# tail \d+\n)+/, '');
  const run = new Run(text);
  run.until('one');
  let lit = 0;
  let dots = 0;
  for (let i = 0; i < 24; i++) {
    run.step(0.25);
    const m = deriveModel(run.marks(), text, { now: i });
    lit += m.lamps.filter((l) => l.kind === 'tok').length;
    dots += m.gutter.size;
    for (const l of m.lamps) assert.ok(l.line >= 0 && l.line < text.split('\n').length && l.c1 > l.c0, JSON.stringify(l));
  }
  assert.ok(lit > 0, 'a kick sounded in 6 beats, so a token lamp lit');
  assert.ok(dots > 0);
});

// ---------------------------------------------------------------------------------------------------------------
// words for errors, the header row, small helpers
// ---------------------------------------------------------------------------------------------------------------

test('errors: the API error shape becomes the sentences the page shows', () => {
  const E = (status, code, extra = {}) => errs.apiErrorFrom(status, { error: { code, message: 'm', ...extra } }, null);
  assert.equal(errs.describeError(E(429, 'rate_limited', { retry_after: 37.2 })).title, 'rate limited, try again in 38 s');
  assert.equal(errs.describeError(errs.apiErrorFrom(429, { error: { code: 'rate_limited' } }, '12')).title, 'rate limited, try again in 12 s', 'Retry-After header counts');
  assert.match(errs.describeError(E(401, 'auth_required')).title, /^signed-in only/);
  assert.equal(errs.describeError(E(503, 'not_configured')).title, 'm', 'not_configured says what the server said');
  assert.equal(errs.describeError(errs.apiErrorFrom(503, { error: { code: 'not_configured' } }, null)).title, 'not available on this server');
  assert.match(errs.describeError(E(429, 'busy', { retry_after: 5 })).title, /render slots are busy, try again in 5 s/);
  assert.equal(errs.describeError(new Error('boom')).kind, 'error');
});

test('errors: diagnostics read as line:col, the message, "expected: ..." and the help', () => {
  const d = { severity: 'error', line: 1, col: 14, message: '`kick` has no pattern', expected: ['`x`', '`~`'], found: '`|`', help: 'kick x ~ x ~' };
  assert.equal(errs.diagLine(d), '1:14 error: `kick` has no pattern');
  // a template to copy is help; "did you mean" is for what can be put in its place
  assert.deepEqual(errs.diagDetails(d), ['expected: `x`, `~`', 'found: `|`', 'help: kick x ~ x ~']);
  assert.equal(errs.summary({ errors: 2, warnings: 1 }), '2 errors, 1 warning');
  assert.equal(errs.summary({ errors: 0, warnings: 0 }), 'no problems');
  assert.equal(errs.summary({ errors: 1, warnings: 0 }), '1 error');
});

test('errors: "did you mean" is said only of a suggestion the page can put there; anything else is help', () => {
  const line = (help) => errs.diagDetails({ message: 'm', help })[0];
  assert.equal(line('did you mean `kick`?'), 'did you mean `kick`?', 'the checker says it itself');
  assert.equal(line('snare'), 'did you mean: snare');
  assert.equal(line('`snare`, `clap`'), 'did you mean: `snare`, `clap`');
  for (const h of ['it checks, and `render`, `listen` and the BeatScript app (the booth) play it; here the line does nothing', 'a pumping duck is 3db to 12db', 'decks are A and B', 'bars=8']) assert.equal(line(h), `help: ${h}`);
});

test('errors: the same finding at the same place is listed and counted once, with how often and in which sections', () => {
  const w = { severity: 'warning', line: 14, col: 1, end_col: 55, message: 'the browser does not play this: the delay insert', expected: [], found: '', help: 'it checks' };
  const r = { ok: true, errors: 0, warnings: 3, infos: 0, diagnostics: [{ ...w, section: 'night' }, { ...w, section: 'spot' }, { ...w, line: 15 }], cid: 'z1' };
  const c = errs.collapse(r);
  assert.deepEqual(c.diagnostics.map((d) => [d.line, d.count, d.sections]), [[14, 2, ['night', 'spot']], [15, undefined, undefined]]);
  assert.deepEqual([c.warnings, c.cid, errs.summary(c), errs.problemBadge(c).label], [2, 'z1', '2 warnings', '2 problems']);
  assert.equal(r.diagnostics.length, 3, 'the report given is as it was');
  const said = (n) => errs.diagMessage(errs.collapse({ diagnostics: n.map((section) => ({ ...w, message: 'm', section })) }).diagnostics[0]);
  assert.equal(said(['night', 'spot']), 'm (2 times, in sections night and spot)');
  assert.equal(said(['a', 'b', 'a', 'c']), 'm (4 times, in sections a, b and c)');
  assert.equal(said(['night', 'night']), 'm (2 times, in section night)');
  assert.equal(said([undefined, undefined]), 'm (2 times)');
  assert.equal(said(['night']), 'm');
  // another severity, place, message or help is another finding
  const each = { ...r, diagnostics: [w, { ...w, severity: 'error' }, { ...w, col: 2 }, { ...w, message: 'x' }, { ...w, help: 'y' }] };
  assert.equal(errs.collapse(each), each);
  for (const none of [null, undefined, {}, { diagnostics: [] }]) assert.equal(errs.collapse(none), none);
  // one row, and its fix is the one there was
  const text = 'deck A: kikc x';
  const e = { severity: 'error', line: 1, col: 9, end_col: 13, message: 'no part `kikc`', found: '`kikc`', help: 'did you mean `kick`?' };
  const [d] = errs.collapse({ diagnostics: [{ ...e, section: 'a' }, { ...e, section: 'b' }] }).diagnostics;
  assert.deepEqual(sg.suggestionsFor(d, text), sg.suggestionsFor(e, text));
  assert.equal(sg.suggestionsFor(d, text)[0].replacement, 'kick');
});

test('errors: only errors and warnings are problems; info, note, hint and style are notes, counted apart and never red', () => {
  for (const s of ['info', 'note', 'hint', 'style', 'INFO', 'information']) assert.equal(errs.severityKind(s), 'info', s);
  assert.equal(errs.severityKind('warning'), 'warning');
  assert.equal(errs.severityKind('error'), 'error');
  assert.equal(errs.severityKind(undefined), 'error', 'no severity is an error, as before');
  assert.equal(errs.severityKind('fatal'), 'error', 'a severity the page does not know is an error');
  assert.equal(errs.isProblem({ severity: 'info' }), false);
  assert.equal(errs.isProblem({ severity: 'warning' }), true);
  // a generated track: three of the generator's notes (the ontology's kick rhythm, ...), nothing wrong
  const gen = { ok: true, errors: 0, warnings: 0, infos: 3, diagnostics: [1, 2, 3].map((i) => ({ severity: 'info', line: 4 + i, col: 5, message: 'e(4,16): the ontology\'s kick rhythm of ...' })) };
  assert.deepEqual(errs.countKinds(gen.diagnostics), { errors: 0, warnings: 0, infos: 3 });
  assert.deepEqual(errs.problemBadge(gen), { count: 0, label: '', dot: '' }, 'no red dot, no count');
  assert.equal(errs.summary(gen), 'no problems');
  assert.equal(errs.summary({ diagnostics: gen.diagnostics }), 'no problems', 'a report with no counts is counted by kind');
  // the count says what it counts, hidden at 0
  const one = { diagnostics: [{ severity: 'warning' }, { severity: 'info' }] };
  assert.deepEqual(errs.problemBadge(one), { count: 1, label: '1 problem', dot: 'warn' });
  const three = { diagnostics: [{ severity: 'error' }, { severity: 'warning' }, { severity: 'note' }] };
  assert.deepEqual(errs.problemBadge(three, 1), { count: 3, label: '3 problems', dot: 'error' }, 'a line the engine skipped is a problem');
  assert.deepEqual(errs.problemBadge(null), { count: 0, label: '', dot: '' });
  assert.deepEqual(errs.problemBadge(null, 2), { count: 2, label: '2 problems', dot: 'warn' });
});

test('errors: the page counts problems with severityKind everywhere it counts them (the strip, the editor, a settled report)', () => {
  const app = fs.readFileSync(path.join(web, 'js', 'app.js'), 'utf8');
  const editor = fs.readFileSync(path.join(web, 'js', 'editor.js'), 'utf8');
  const closure = fs.readFileSync(path.join(web, 'js', 'closure.js'), 'utf8');
  for (const [f, src] of [['app.js', app], ['editor.js', editor], ['closure.js', closure]]) {
    assert.doesNotMatch(src, /severity !== 'warning'/, `${f} counts a note as an error`);
  }
  assert.match(app, /\^\(did you mean\|help:\)/, 'a help line is in the help colour, whichever way it begins');
  assert.match(app, /r = collapse\(r\);\n    this\.report = r;/, 'what the page lists, underlines and counts is one list');
  assert.match(app, /problemBadge\(r, notes\.length\)/);
  assert.match(editor, /sq-\$\{kind === 'warning' \? 'warn' : kind\}/);
});

test('errors: the real checker gives line, column and a line to copy for a broken part', { skip: !realWasm }, () => {
  const r = facade.check('deck A: kick | snare ~ x\n');
  assert.equal(r.ok, false);
  const d = r.diagnostics[0];
  assert.deepEqual([d.line, d.col, d.end_col], [1, 14, 15]);
  assert.equal(d.help, 'kick x ~ x ~');
  assert.ok(d.expected.length > 3);
});

test('header: section n/m, bar, phrase and generation from status, marks and the section list', () => {
  const sections = [{ name: 'intro', start: 0, bars: 8 }, { name: 'build', start: 8, bars: 8 }, { name: 'drop', start: 16, bars: 16 }];
  assert.equal(sectionIndex(sections, 0), 0);
  assert.equal(sectionIndex(sections, 8), 1);
  assert.equal(sectionIndex(sections, 31), 2);
  assert.equal(sectionIndex(sections, 32), -1);
  const h = headerModel({ running: true, bar: 20, song_bar: 21, song_bars: 32, section: 'drop', section_bar: 5, section_bars: 16, bar_in_phrase: 5, phrase: 3, generation: 2 }, { header: { progress: 0.25 } }, sections);
  assert.deepEqual([h.secN, h.secM, h.section, h.songBar, h.songBars, h.barInPhrase, h.gen, h.progress], [3, 3, 'drop', 21, 32, 5, 2, 0.25]);
  assert.equal(headerModel({ running: true, ended: true }, null, null).ended, true);
  assert.equal(headerModel({}, null, null).running, false);
  assert.equal(programName('#! name: night bus\ntempo 1\n', 'zQ1234567'), 'night bus');
  assert.equal(programName('tempo 120\n', 'z4EBG9jFNsEJ8p6Gr'), 'BeatScript J8p6Gr');
});

test('source: a load streams, an edit plays on the engine, a looping program goes to the engine when it is there', () => {
  const pick = (o) => chooseSource({ engine: true, stream: true, pref: 'auto', trigger: 'load', loops: false, ...o });
  assert.equal(pick({}), 'stream');
  assert.equal(pick({ trigger: 'eval' }), 'engine');
  // the stream is one pass: a loop on it would end (test/parity/loop.mjs)
  assert.equal(pick({ loops: true }), 'engine');
  assert.equal(pick({ loops: true, engine: false }), 'stream');
  assert.equal(pick({ engine: false, trigger: 'eval' }), 'stream');
  assert.equal(pick({ stream: false }), 'engine');
  assert.equal(pick({ engine: false, stream: false }), null);
  assert.equal(pick({ pref: 'stream', loops: true }), 'stream', 'a stated choice wins');
  assert.equal(pick({ pref: 'engine', engine: false }), null);
  assert.match(renderEndedMessage(true), /one pass of a looping program/);
  assert.equal(renderEndedMessage(false), 'The render ended.');
});

test('util: the caret keeps its place in the code when the text is replaced by its canonical form', () => {
  const old = 'tempo   140  # speed\ndeck A:  kick x ~ x ~\n';
  const neu = 'tempo 140\ndeck A: kick x ~ x ~\n';
  const caret = old.indexOf('kick') + 2; // between "ki" and "ck"
  const at = mapCaret(old, caret, neu);
  assert.equal(neu.slice(0, at), 'tempo 140\ndeck A: ki');
  assert.equal(mapCaret(old, 0, neu), 0);
  assert.equal(mapCaret(old, old.length, neu), neu.length);
});

test('util: the caret keeps its place when the formatted text keeps the header and the comments', () => {
  const old = '#! name: x\ntempo   140  # speed\n\n\ndeck A:  kick x ~ x ~  # four\n';
  const neu = '#! name: x\ntempo 140  # speed\n\ndeck A: kick x ~ x ~  # four\n';
  const caret = old.indexOf('kick') + 2;
  assert.equal(neu.slice(0, mapCaret(old, caret, neu)), '#! name: x\ntempo 140  # speed\n\ndeck A: ki');
  // a caret in a comment is where the code before it ends; one at the start is at the start
  assert.equal(neu.slice(0, mapCaret(old, old.indexOf('speed'), neu)), '#! name: x\ntempo 140');
  assert.equal(mapCaret(old, 0, neu), 0);
  assert.equal(mapCaret(old, old.length, neu), neu.length);
  // a long program (up to 16 KB) is one walk of each text
  const long = 'tempo  1\n'.repeat(3000);
  assert.ok(mapCaret(long, long.length - 3, 'tempo 1\n'.repeat(3000)) > 20000);
});

test('fmt: it upgrades to BeatScript 2, keeps the header lines, the comments and the blank lines between blocks, and formatting twice is formatting once', () => {
  const src = '#! btw 1\n#! name: loose\n# a track\ntempo   120   # fast\n\n\ndeck A:   kick x ~ x ~ | snare ~ x ~ x\n';
  const r = facade.fmt(src);
  assert.equal(r.ok, true);
  const want = '#! beatscript 2\n#! name: loose\n# a track\ntempo 120  # fast\n\ndeck A: kick x ~ x ~ | snare ~ x ~ x\n';
  assert.equal(r.text, want);
  assert.equal(r.version, 2);
  // the canonical text, which the CID is of: BeatScript 2's version line, then the statements, no comment
  assert.ok(r.canonical.startsWith('#! beatscript 2\n'), r.canonical);
  assert.ok(!r.canonical.slice('#! beatscript 2\n'.length).includes('#'));
  // upgraded: the same program under a new CID; from_cid is the one the text had
  assert.equal(r.from_cid, facade.check(src).cid);
  assert.notEqual(r.cid, r.from_cid);
  assert.equal(r.cid, facade.check(want).cid);
  // a BeatScript 2 text formats to its own CID: nothing to upgrade, nothing moves
  const again = facade.fmt(want);
  assert.equal(again.canonical, r.canonical);
  assert.equal(again.cid, r.cid);
  assert.equal(again.from_cid, undefined);
  assert.equal(again.text, r.text);
  // text that does not read is not formatted
  assert.equal(facade.fmt('tempo\n').ok, false);
});

// ---------------------------------------------------------------------------------------------------------------
// the stream player on a fake AudioContext and a fake fetch
// ---------------------------------------------------------------------------------------------------------------

class FakeCtx {
  constructor() { this.currentTime = 0; this.sampleRate = 44100; this.destination = {}; this.starts = []; this.outputLatency = 0; }
  createBuffer(ch, n, sr) { return { numberOfChannels: ch, length: n, sampleRate: sr, copyToChannel() {} }; }
  createBufferSource() {
    const ctx = this;
    return { buffer: null, onended: null, connect() {}, disconnect() {}, stop() { this.stopped = true; }, start(t) { ctx.starts.push({ t, n: this.buffer.length, sr: this.buffer.sampleRate }); } };
  }
}

function fakeFetch(chunks, headers = {}, { ok = true, status = 200, body = null } = {}) {
  return async () => ({
    ok, status,
    headers: { get: (k) => headers[k] ?? null },
    json: async () => body,
    body: { getReader() { let i = 0; return { read: async () => (i < chunks.length ? { done: false, value: chunks[i++] } : { done: true }), cancel: async () => {} }; } },
  });
}

async function settle(p) { for (let i = 0; i < 50; i++) await new Promise((r) => setTimeout(r, 2)); return p; }

test('stream: chunks are scheduled gaplessly, each starting where the one before ends; the grid follows the context clock', async () => {
  const ctx = new FakeCtx();
  const sr = 44100;
  const pieces = [wavHeader(), ...Array.from({ length: 12 }, (_, i) => pcm16(11025, 2, i + 1))]; // 12 x 250 ms
  const p = new StreamPlayer({ context: ctx, url: '/x', clock: tempoClock(120), fetchFn: fakeFetch(pieces, { 'X-Btw-Seconds': '3', 'X-Btw-Cid': 'zX' }) });
  await p.start();
  await settle();
  assert.ok(ctx.starts.length >= 2);
  for (let i = 1; i < ctx.starts.length; i++) {
    const a = ctx.starts[i - 1];
    assert.ok(Math.abs(ctx.starts[i].t - (a.t + a.n / sr)) < 1e-9, `buffer ${i} starts where ${i - 1} ends`);
  }
  assert.equal(p.info.seconds, 3);
  assert.equal(p.info.cid, 'zX', 'an X-Btw-* header (all an older server sends)');
  assert.equal(p.done, true);
  assert.ok(Math.abs(p.received - 3) < 1e-9);
  const t0 = ctx.starts[0].t;
  assert.equal(p.grid(), null, 'no clock until BeatscriptRun has played a deck: a grid before its play would put bar 0 one bar late');
  p.echo([{ op: 'play', deck: 'A', on: true }, { op: 'play', deck: 'B', on: false }]);
  assert.equal(p.grid().beat, 0, 'before the clock reaches the first sound the beat is 0');
  ctx.currentTime = t0 + 1;
  assert.ok(Math.abs(p.grid().beat - 2) < 1e-9, '120 bpm: one second is two beats');
  const bare = Object.assign(new StreamPlayer({ context: ctx, url: '/x', fetchFn: fakeFetch([]) }), { t0, playing: { A: true, B: false } });
  assert.equal(bare.grid(), null, 'sounding with no clock: no grid, never a guess at the tempo');
  assert.deepEqual(p.grid().playing, { A: true, B: false });
  assert.equal(p.state, 'playing');
  ctx.currentTime = t0 + 99;
  assert.equal(p.state, 'ended');
  assert.ok(Math.abs(p.mediaTime() - 3) < 1e-9, 'the media clock stops at the end of what arrived');
});

test('stream: the first buffer starts on a sample of the context, so the seams between buffers are not interpolated', async () => {
  const ctx = new FakeCtx();
  ctx.sampleRate = 48000;
  ctx.currentTime = 1.2345678;
  const pieces = [wavHeader({ sampleRate: 48000 }), ...Array.from({ length: 6 }, (_, i) => pcm16(12000, 2, i + 1))];
  const p = new StreamPlayer({ context: ctx, url: '/x', clock: tempoClock(120), fetchFn: fakeFetch(pieces) });
  await p.start();
  await settle();
  assert.ok(ctx.starts.length >= 2);
  for (const s of ctx.starts) {
    const frame = s.t * 48000;
    assert.ok(Math.abs(frame - Math.round(frame)) < 1e-6, `start ${s.t} is on the 48 kHz grid (frame ${frame})`);
  }
  assert.ok(ctx.starts[0].t >= 1.2345678 + 0.06 - 1e-9, 'not before the start delay');
});

test('driver: a program on a virtual clock counts its bars from 0 (the first grid the runtime sees comes after its play)', async () => {
  const { Driver, VirtualSource, ManualClock } = await J('driver.js');
  const text = program(0).replace(/(# tail \d+\n)+/, '');
  const d = new Driver(facade);
  const clock = new ManualClock(124);
  assert.ok(d.evaluate(text, new VirtualSource(clock, 'manual')).ok);
  assert.equal(clock.grid(), null, 'nothing plays yet: no clock');
  d.tick(); // service(null): the runtime queues load + play, the source echoes them
  assert.notEqual(clock.grid(), null);
  d.tick(); // the first grid, at beat 0
  const bars = [];
  for (let i = 0; i < 40; i++) {
    clock.setTime(i * 0.25 * 60 / 124 * 1);
    const f = d.tick();
    bars.push(f.status.bar);
  }
  // 10 beats at a quarter beat a step: bar 0 until beat 4 ... the runtime's bar is the clock's bar, not one behind
  assert.equal(bars[0], 0);
  const beat = (i) => (i * 0.25);
  const wantBar = (i) => Math.floor(beat(i) / 4);
  for (let i = 0; i < 40; i++) assert.equal(bars[i], wantBar(i), `step ${i} at beat ${beat(i)}`);
  assert.equal(d.last.status.section, 'one');
  assert.equal(d.last.status.song_bar, wantBar(39) + 1);
});

test('driver: the carried-forward status equals the real status() at every step (and asks the runtime for it rarely)', async () => {
  const { Driver, VirtualSource, ManualClock } = await J('driver.js');
  const text = program(0).replace(/(# tail \d+\n)+/, '');
  const d = new Driver(facade);
  const clock = new ManualClock(124);
  assert.ok(d.evaluate(text, new VirtualSource(clock, 'manual')).ok);
  let asked = 0;
  const run = d.run;
  const real = run.status.bind(run);
  run.status = () => { asked++; return real(); };
  d.tick();
  let ticks = 0;
  for (let i = 0; i < 230; i++) { // 57 beats: twelve bars, then the ending
    clock.setTime(i * 0.25 * 60 / 124);
    const f = d.tick();
    ticks++;
    const want = real();
    for (const k of ['running', 'ended', 'bar', 'bar_in_phrase', 'phrase', 'section', 'section_bar', 'section_bars', 'song_bar', 'song_bars', 'generation']) {
      assert.deepEqual(f.status[k], want[k], `step ${i} ${k}: ${f.status[k]} vs ${want[k]}`);
    }
  }
  assert.ok(asked < ticks / 8, `status() was asked ${asked} times in ${ticks} frames`);
});

/**
 * A source shaped like the engine (EngineSource over engine.js): grid() is the worklet's LAST REPORT, not the decks as
 * they are now. A stop lands at once but is only seen at the next report; a start waits for its nets to load, so it lands
 * one report later. report() is the worklet reporting.
 */
class LaggedEngineSource {
  constructor(bpm = 124) {
    this.kind = 'engine';
    this.bpm = bpm;
    this.decks = { A: false, B: false };
    this.starting = new Set();
    this.reported = null;
    this.beat = 0;
  }
  grid() { return this.reported ? { ...this.reported, playing: { ...this.reported.playing } } : null; }
  handle(cmds) {
    for (const c of cmds || []) {
      if (c.op !== 'play') continue;
      if (c.on) this.starting.add(c.deck);
      else { this.decks[c.deck] = false; this.starting.delete(c.deck); }
    }
  }
  report(beats = 0) {
    const on = this.decks.A || this.decks.B;
    this.beat = on ? this.beat + beats : 0;
    this.reported = on ? { deck: this.decks.A ? 'A' : 'B', beat: this.beat, bpm: this.bpm, playing: { ...this.decks } } : null;
    for (const d of this.starting) this.decks[d] = true;
    this.starting.clear();
  }
  stop() {}
}

test('driver: a run that replaces a playing one on the same engine starts (it is not shown the stale grid of the one stopped)', async () => {
  // The radio's stall (2026-11-24): station #2 came in after a live segue and sat at 0:00, "—", meters flat. The engine's
  // grid() still said both decks played (its report from before the stop), the new run took its decks for started and never
  // sent its own play, the stop landed, and nothing played again.
  const { Driver } = await J('driver.js');
  const text = program(0).replace(/(# tail \d+\n)+/, '');
  let now = 0;
  const d = new Driver(facade, { now: () => now });
  const src = new LaggedEngineSource();
  const prep = () => { const run = facade.newRun(); const res = run.eval(text); assert.ok(res.ok); return { run, res }; };
  const a = prep();
  d.adopt(a.run, text, a.res, src);
  d.tick(); // service(null): A's load and play
  for (let i = 0; i < 12; i++) { src.report(0.25); now += 25; d.tick(); }
  assert.ok(src.decks.A && src.grid(), 'the first run plays');
  const b = prep();
  const grids = [];
  const service = b.run.service.bind(b.run);
  b.run.service = (g) => { grids.push(g); return service(g); };
  d.adopt(b.run, text, b.res, src);
  assert.ok(src.grid() && src.grid().playing.A, 'the engine still reports the stopped run as playing');
  d.tick();
  assert.equal(grids[0], null, 'the new run is not shown the stale grid: it starts as on a cold start');
  for (let i = 0; i < 12; i++) { src.report(0.25); now += 25; d.tick(); }
  assert.ok(src.decks.A, 'the new run started its decks');
  assert.ok(grids.some((g) => g && g.playing.A), 'and is shown the grid once they play');
  assert.equal(d.hold, null, 'the hold ends when the engine has reported nothing playing');
  for (let i = 0; i < 80; i++) { src.report(0.25); now += 25; d.tick(); }
  assert.ok(d.last.status.bar >= 1, `its clock moves (bar ${d.last.status.bar})`);
});

test('driver: the hold on a swapped run ends after HOLD_MS even if the engine never reports nothing playing', async () => {
  const { Driver, HOLD_MS } = await J('driver.js');
  const text = program(0).replace(/(# tail \d+\n)+/, '');
  let now = 0;
  const d = new Driver(facade, { now: () => now });
  const playing = { deck: 'A', beat: 2, bpm: 124, playing: { A: true, B: false } };
  const src = { kind: 'engine', grid: () => playing, handle() {}, stop() {} };
  const r1 = facade.newRun(); const res1 = r1.eval(text);
  d.adopt(r1, text, res1, src);
  assert.equal(d.hold, null, 'a first run is not held');
  const r2 = facade.newRun(); const res2 = r2.eval(text);
  d.adopt(r2, text, res2, src);
  assert.ok(d.hold, 'a run that replaced one on the same source is held');
  d.tick();
  assert.equal(d.last.grid, null);
  now += HOLD_MS + 1;
  d.tick();
  assert.equal(d.hold, null);
  assert.notEqual(d.last.grid, null);
  d.stopSound();
});

test('stream: an underrun re-anchors the next chunk and takes the gap off the media clock', async () => {
  const ctx = new FakeCtx();
  const first = [wavHeader(), pcm16(44100)];
  let release;
  const gate = new Promise((r) => { release = r; });
  const chunks = [...first];
  const fetchFn = async () => ({
    ok: true, status: 200, headers: { get: () => null },
    body: { getReader() { let i = 0; return { read: async () => { if (i < chunks.length) return { done: false, value: chunks[i++] }; if (i === chunks.length) { i++; await gate; return { done: false, value: pcm16(44100, 2, 9) }; } return { done: true }; }, cancel: async () => {} }; } },
  });
  const p = new StreamPlayer({ context: ctx, url: '/x', clock: tempoClock(60), fetchFn });
  await p.start();
  await settle();
  const t0 = ctx.starts[0].t;
  assert.equal(p.state, 'playing');
  ctx.currentTime = t0 + 3; // the one second of audio ran out two seconds ago
  assert.equal(p.state, 'buffering');
  release();
  await settle();
  assert.equal(p.underruns, 1);
  const last = ctx.starts[ctx.starts.length - 1];
  assert.ok(last.t >= ctx.currentTime, 'the late chunk starts now, not in the past');
  assert.ok(p.stall > 1.9 && p.stall < 2.1, `stall ${p.stall}`);
  ctx.currentTime = last.t + 0.5;
  assert.ok(Math.abs(p.mediaTime() - 1.5) < 0.1, `media time ${p.mediaTime()} is 1 s of first chunk + 0.5 s of the second`);
});

test('stream: a refused render is an ApiError with its code and retry_after', async () => {
  const ctx = new FakeCtx();
  const p = new StreamPlayer({ context: ctx, url: '/x', fetchFn: fakeFetch([], { 'Retry-After': '7' }, { ok: false, status: 429, body: { error: { code: 'busy', message: 'all slots taken', retry_after: 7 } } }) });
  await assert.rejects(() => p.start(), (e) => e.code === 'busy' && e.retryAfter === 7 && e.status === 429);
});

// ---------------------------------------------------------------------------------------------------------------
// sign-in with a browser key
// ---------------------------------------------------------------------------------------------------------------

// a key store like the page's IndexedDB one: it keeps the very objects it is given (structured clone does the same for a CryptoKey)
function fakeKeyStore() {
  let rec = null;
  return { get: async () => rec, put: async (v) => { rec = v; }, del: async () => { rec = null; }, peek: () => rec };
}
const memLocalStorage = () => {
  const mem = new Map();
  globalThis.localStorage = { getItem: (k) => (mem.has(k) ? mem.get(k) : null), setItem: (k, v) => mem.set(k, v), removeItem: (k) => mem.delete(k) };
  return mem;
};
const CHAL = 'beatscript.app sign-in\nnonce: abc\nissued: now\nexpires: later';

test('auth: an Ed25519 browser key signs the challenge, is not extractable, and leaves no private key in localStorage', async () => {
  const mem = memLocalStorage();
  const auth = await J('auth.js');
  const { unhex } = await J('util.js');
  const ks = fakeKeyStore();
  auth.useKeyStore(ks);
  assert.equal(auth.localKeyInfo(), null);
  const s1 = await auth.signEd25519(CHAL);
  assert.equal(s1.type, 'ed25519');
  assert.equal(s1.address.length, 64);
  assert.equal(s1.signature.length, 128);
  // what is kept: the public half in localStorage, the CryptoKey in the key store, and nowhere a JWK
  assert.deepEqual(JSON.parse(mem.get('btw-ed25519-v1')), { publicKeyHex: s1.address });
  assert.equal(auth.localKeyInfo(), s1.address);
  const rec = ks.peek();
  assert.equal(rec.publicKeyHex, s1.address);
  assert.equal(rec.privateKey.extractable, false, 'the private key cannot be exported');
  await assert.rejects(() => crypto.subtle.exportKey('jwk', rec.privateKey));
  await assert.rejects(() => crypto.subtle.exportKey('pkcs8', rec.privateKey));
  assert.doesNotMatch(JSON.stringify([...mem.values()]), /"d"|privateKey/, 'no secret in localStorage');
  const pub = await crypto.subtle.importKey('raw', unhex(s1.address), { name: 'Ed25519' }, false, ['verify']);
  assert.equal(await crypto.subtle.verify({ name: 'Ed25519' }, pub, unhex(s1.signature), new TextEncoder().encode(CHAL)), true);
  // the same key again, also after the page forgets what it holds (a reload)
  auth.useKeyStore(ks);
  assert.equal((await auth.signEd25519(CHAL)).address, s1.address, 'the same key is used again');
  // two sign-ins at once make one key
  const ks2 = fakeKeyStore();
  auth.useKeyStore(ks2);
  const [a, b] = await Promise.all([auth.signEd25519(CHAL), auth.signEd25519(CHAL)]);
  assert.equal(a.address, b.address);
  // the whole flow against a fake API
  const calls = [];
  const api = { challenge: async () => ({ nonce: 'abc', message: CHAL }), login: async (b2) => { calls.push(b2); return { user: { id: `ed25519:${b2.address}` } }; } };
  const user = await auth.signIn(api, 'ed25519', { hosts: ['beatscript.app'] });
  assert.equal(calls[0].nonce, 'abc');
  assert.equal(calls[0].type, 'ed25519');
  assert.equal(user.id, `ed25519:${a.address}`);
  // forgetting wipes every copy
  await auth.resetLocalKey();
  assert.equal(auth.localKeyInfo(), null);
  assert.equal(ks2.peek(), null);
  assert.equal(mem.size, 0);
});

test('auth: a key an earlier version kept as a JWK in localStorage becomes a non-extractable key and the JWK goes', async () => {
  const mem = memLocalStorage();
  const auth = await J('auth.js');
  const { hex, unhex } = await J('util.js');
  const pair = await crypto.subtle.generateKey({ name: 'Ed25519' }, true, ['sign', 'verify']);
  const publicKeyHex = hex(new Uint8Array(await crypto.subtle.exportKey('raw', pair.publicKey)));
  mem.set('btw-ed25519-v1', JSON.stringify({ publicKeyHex, privateKeyJwk: await crypto.subtle.exportKey('jwk', pair.privateKey) }));
  const ks = fakeKeyStore();
  auth.useKeyStore(ks);
  const s = await auth.signEd25519(CHAL);
  assert.equal(s.address, publicKeyHex, 'the same account');
  assert.equal(ks.peek().privateKey.extractable, false);
  assert.deepEqual(JSON.parse(mem.get('btw-ed25519-v1')), { publicKeyHex }, 'the JWK left localStorage');
  const pub = await crypto.subtle.importKey('raw', unhex(publicKeyHex), { name: 'Ed25519' }, false, ['verify']);
  assert.equal(await crypto.subtle.verify({ name: 'Ed25519' }, pub, unhex(s.signature), new TextEncoder().encode(CHAL)), true);
  // where nothing can keep the key, the JWK stays (the account is not lost) and is still imported non-extractable for signing
  const mem2 = memLocalStorage();
  mem2.set('btw-ed25519-v1', JSON.stringify({ publicKeyHex, privateKeyJwk: await crypto.subtle.exportKey('jwk', pair.privateKey) }));
  auth.useKeyStore({ get: async () => null, put: async () => { throw new Error('no space'); }, del: async () => {} });
  assert.equal((await auth.signEd25519(CHAL)).address, publicKeyHex);
  assert.ok(JSON.parse(mem2.get('btw-ed25519-v1')).privateKeyJwk, 'still there, since the key store could not take it');
  await auth.resetLocalKey();
});

test('auth: with no key store the key lasts this page only and no secret is written anywhere', async () => {
  const mem = memLocalStorage();
  const auth = await J('auth.js');
  auth.useKeyStore(null);
  const s1 = await auth.signEd25519(CHAL);
  assert.equal(mem.size, 0, 'nothing in localStorage');
  assert.equal((await auth.signEd25519(CHAL)).address, s1.address, 'the page keeps it for itself');
  auth.useKeyStore(null);
  assert.notEqual((await auth.signEd25519(CHAL)).address, s1.address, 'and a new page has a new key');
});

test('auth: what localStorage says the key is cannot be anything but 64 hex characters', async () => {
  const mem = memLocalStorage();
  const auth = await J('auth.js');
  for (const bad of [{ publicKeyHex: 5 }, { publicKeyHex: 'zz' }, { publicKeyHex: { slice: 1 } }, 'x', 7, null, { publicKeyHex: 'A'.repeat(64) }]) {
    mem.set('btw-ed25519-v1', JSON.stringify(bad));
    assert.equal(auth.localKeyInfo(), null, JSON.stringify(bad));
  }
  mem.set('btw-ed25519-v1', '{not json');
  assert.equal(auth.localKeyInfo(), null);
  mem.set('btw-ed25519-v1', JSON.stringify({ publicKeyHex: 'ab'.repeat(32) }));
  assert.equal(auth.localKeyInfo(), 'ab'.repeat(32));
});

test('auth: only the site\'s own sign-in message is signed (no blind signing)', async () => {
  const auth = await J('auth.js');
  const ok = (m, nonce = 'abc', hosts = ['beatscript.app']) => auth.checkChallenge({ nonce, message: m }, { hosts });
  assert.equal(ok(CHAL), CHAL);
  assert.equal(ok('127.0.0.1:18097 sign-in\nnonce: n1\nissued: 1\nexpires: 2', 'n1', ['127.0.0.1:18097']), '127.0.0.1:18097 sign-in\nnonce: n1\nissued: 1\nexpires: 2');
  const bad = [
    ['another site', 'evil.example sign-in\nnonce: abc'],
    ['not a sign-in', 'transfer 10 ETH to 0xabc\nnonce: abc'],
    ['no nonce line', 'beatscript.app sign-in\nissued: now'],
    ['someone else\'s nonce', 'beatscript.app sign-in\nnonce: other'],
    ['control characters', 'beatscript.app sign-in\nnonce: abc\u0000'],
    ['a right-to-left mark', 'beatscript.app sign-in\nnonce: abc‮'],
    ['non-ASCII text', 'beatscript.app sign-in\nnonce: abc\nnote: café'],
    ['too long', `beatscript.app sign-in\nnonce: abc\n${'x'.repeat(600)}`],
    ['a first line that is more', 'beatscript.app sign-in please\nnonce: abc'],
  ];
  for (const [why, m] of bad) assert.throws(() => ok(m), (e) => e.code === 'bad_request' && /not signed/.test(e.message), why);
  for (const ch of [null, {}, { nonce: 'abc' }, { message: CHAL }, { nonce: '', message: CHAL }, { nonce: 5, message: CHAL }, { nonce: 'abc', message: { x: 1 } }]) assert.throws(() => auth.checkChallenge(ch, { hosts: ['beatscript.app'] }), (e) => e.code === 'bad_request');
  // a refused challenge reaches neither a wallet nor the key, and nothing is posted
  let signed = 0;
  const mem = memLocalStorage();
  globalThis.ethereum = { request: async () => { signed++; return []; } };
  auth.useKeyStore(fakeKeyStore());
  const posts = [];
  const api = { challenge: async () => ({ nonce: 'abc', message: 'evil.example sign-in\nnonce: abc' }), login: async (b) => { posts.push(b); return { user: {} }; } };
  for (const kind of ['eth', 'ed25519']) await assert.rejects(() => auth.signIn(api, kind, { hosts: ['beatscript.app'] }), /not for this site|not signed/);
  assert.equal(signed, 0);
  assert.equal(posts.length, 0);
  assert.equal(mem.size, 0, 'no key was made for a refused challenge');
  delete globalThis.ethereum;
});

test('auth: a wallet signs with personal_sign over the message and the lower-cased account', async () => {
  const seen = [];
  globalThis.ethereum = { request: async ({ method, params }) => { seen.push([method, params]); return method === 'eth_requestAccounts' ? ['0xABCDEF0000000000000000000000000000000001'] : '0xdeadbeef'; } };
  const auth = await J('auth.js');
  const r = await auth.signEth('hello');
  assert.deepEqual(r, { type: 'eth', address: '0xabcdef0000000000000000000000000000000001', signature: '0xdeadbeef' });
  assert.deepEqual(seen[1], ['personal_sign', ['hello', '0xabcdef0000000000000000000000000000000001']]);
  delete globalThis.ethereum;
  assert.equal(auth.hasWallet(), false);
});

// ---------------------------------------------------------------------------------------------------------------
// security: what a link, the server or an assistant can hand the page (DESIGN.md "The page"; the SEC-3 review)
// ---------------------------------------------------------------------------------------------------------------

test('security: hostile text is text, never markup, in the highlighted overlay (the page\'s one innerHTML)', () => {
  const evil = ['<img src=x onerror="window.__pwn=1">', '</pre><script>window.__pwn=1</script>', '"><svg/onload=alert(1)>', "' onmouseover='alert(1)", '&lt;b&gt; &#x3c;i&#x3e;', '<!--', ']]>', '  ', '<a href="javascript:alert(1)">x</a>'];
  for (const t of evil) {
    for (const spans of [[], [[0, t.length, 'word']], [[0, 3, 'string'], [1, t.length, 'comment']], [[0, t.length, '"><img src=x onerror=alert(1)>']], [[0, t.length, '__proto__']]]) {
      const html = spansToHtml(t, spans);
      // the only tags in the output are the page's own spans, with a class from the fixed list
      for (const tag of html.match(/<[^>]*>/g) || []) assert.match(tag, /^(<span class="c-[a-z]+">|<\/span>)$/, `${JSON.stringify(t)} ${JSON.stringify(spans)} -> ${tag}`);
      assert.doesNotMatch(html.replace(/<span class="c-[a-z]+">|<\/span>/g, ''), /[<>"']/, 'no raw markup characters outside the page\'s own spans');
    }
  }
});

test('security: a malformed percent escape in the address bar is a mangled link, not an exception', async () => {
  const { fragmentOf } = await J('link.js');
  assert.equal(fragmentOf('#%'), '%');
  assert.equal(fragmentOf('#%E0%A4%A'), '%E0%A4%A');
  assert.equal(fragmentOf('#%zz'), '%zz');
  assert.equal(fragmentOf(''), '');
  assert.equal(fragmentOf('#'), '');
  assert.equal(fragmentOf('#abc%20def'), 'abc def', 'a good escape is still decoded');
  assert.equal(fragmentOf('#z4EBG9j.K0nNLchXMDQy~abc'), 'z4EBG9j.K0nNLchXMDQy~abc');
});

test('security: a link that would inflate to a bomb is refused before the module sees it', async () => {
  const zlib = await import('node:zlib');
  const { guardLink, packedCandidates, b64uBytes, inflatedLength } = await J('link.js');
  const { MAX_LOAD_TEXT, MAX_LINK_CHARS } = await J('util.js');
  const cid = 'z4EBG9jB3vwMeCJNSp8WJLWDRM7ADEWxi23HyNSij5cHBL94r7v';
  const link = (bytes, extra = '') => `https://beatscript.app/#${cid}.${Buffer.from(bytes).toString('base64url')}${extra}`;
  // 1 MiB (the module's own limit), 64 and 128 MiB of 'a'
  for (const n of [1 << 20, 64 << 20, 128 << 20]) {
    const z = zlib.deflateRawSync(Buffer.alloc(n, 'a'), { level: 9 });
    const t0 = performance.now();
    const r = await guardLink(link(z));
    assert.equal(r.ok, false, `${n}`);
    assert.match(r.error, /larger than 32,768 bytes/);
    assert.ok(performance.now() - t0 < 1500, `refused in ${performance.now() - t0} ms without inflating it all`);
  }
  // in the notes part, and in the social /c/ form, and behind a signature
  const bomb = zlib.deflateRawSync(Buffer.alloc(8 << 20, 'a'), { level: 9 });
  const fine = zlib.deflateRawSync(Buffer.from('tempo 120\ndeck A: kick x ~ x ~\n'));
  assert.equal((await guardLink(`${link(fine)}~${Buffer.from(bomb).toString('base64url')}`)).ok, false, 'notes');
  assert.equal((await guardLink(`https://beatscript.app/c/${cid}.${Buffer.from(bomb).toString('base64url')}`)).ok, false, 'social form');
  assert.equal((await guardLink(`${cid}.${Buffer.from(bomb).toString('base64url')}.${'ab'.repeat(32)}`)).ok, false, 'with a signature');
  // what is fine stays fine: a real link, a bare CID, text just under the cap, a short or garbled run
  assert.deepEqual(await guardLink(link(fine)), { ok: true });
  assert.deepEqual(await guardLink(`#${cid}`), { ok: true });
  assert.deepEqual(await guardLink(link(zlib.deflateRawSync(Buffer.alloc(MAX_LOAD_TEXT, 'a')))), { ok: true });
  assert.equal((await guardLink(link(zlib.deflateRawSync(Buffer.alloc(MAX_LOAD_TEXT + 1, 'a'))))).ok, false, 'one byte over');
  assert.deepEqual(await guardLink(`#${cid}.${'A'.repeat(200)}`), { ok: true }, 'not deflate: the module will say so');
  assert.deepEqual(await guardLink(`#${cid}.${'!'.repeat(200)}`), { ok: true });
  // a link of absurd length is refused without being read
  assert.equal((await guardLink('x'.repeat(MAX_LINK_CHARS + 1))).ok, false);
  // helpers
  assert.deepEqual(packedCandidates(`#${cid}.${'a'.repeat(80)}~${'b'.repeat(70)}`), ['a'.repeat(80), 'b'.repeat(70)], 'the CID is not a candidate');
  assert.equal(b64uBytes('a'), null);
  assert.equal(b64uBytes('a b'), null);
  assert.deepEqual([...b64uBytes('AQID')], [1, 2, 3]);
  assert.equal(await inflatedLength(Buffer.from([0xff, 0xff, 0xff]), 100), null, 'not deflate');
});

test('security: what becomes part of a URL path is checked first (CID, example name, session id)', async () => {
  const { makeApi } = await J('api.js');
  const seen = [];
  const api = makeApi({ fetchFn: async (u, init) => { seen.push(`${init.method} ${u}`); return { ok: true, headers: new Headers({ 'Content-Type': 'application/json' }), json: async () => ({}) }; } });
  const cid = 'z4EBG9jB3vwMeCJNSp8WJLWDRM7ADEWxi23HyNSij5cHBL94r7v';
  await api.getProgram(cid);
  await api.putProgram(cid, 'tempo 120\n');
  await api.renderStatus(cid);
  await api.lineage(cid);
  await api.exampleText('hand-dubstep-140-v4');
  await api.report('PqjBDf8367OflXp4zG-TKQ', {});
  assert.deepEqual(seen, [`GET /api/programs/${cid}`, `PUT /api/programs/${cid}`, `GET /api/render/${cid}/status`, `GET /api/lineage/${cid}`, 'GET /examples/hand-dubstep-140-v4.beatscript', 'POST /api/session/PqjBDf8367OflXp4zG-TKQ/report']);
  assert.equal(api.renderUrl(cid), `/api/render/${cid}?format=wav&sr=44100&v=r10`);
  assert.equal(api.renderUrl(cid, 'opus'), `/api/render/${cid}?format=opus&v=r10`);
  assert.equal(api.renderUrl(cid, 'opus', 44100, false), `/api/render/${cid}?format=opus&v=r10&master=off`, 'the listener turned the auto master off: another file');
  assert.equal(api.renderUrl(cid, 'x&y=1', 7), `/api/render/${cid}?format=wav&sr=44100&v=r10`, 'format and rate are from a short list');
  assert.equal(api.exportUrl(cid), `/api/render/${cid}?format=midi&v=r10.x1`);
  assert.equal(api.exportUrl(cid, 'stems'), `/api/render/${cid}?format=stems&v=r10.x1`);
  assert.equal(api.exportUrl(cid, 'stems-opus'), `/api/render/${cid}?format=stems-opus&v=r10.x1`);
  assert.equal(api.exportUrl(cid, 'stems-dry'), `/api/render/${cid}?format=stems-dry&v=r10.x1`);
  assert.equal(api.exportUrl(cid, 'stems-dry-opus'), `/api/render/${cid}?format=stems-dry-opus&v=r10.x1`);
  assert.equal(api.exportUrl(cid, 'wav&x=1'), `/api/render/${cid}?format=midi&v=r10.x1`, 'an export format is from a short list');
  assert.equal(api.eventsUrl('PqjBDf8367OflXp4zG-TKQ'), '/api/session/PqjBDf8367OflXp4zG-TKQ/events');
  seen.length = 0;
  const badCids = ['', '../../api/info', `${cid}/../..`, `${cid}?x=1`, `${cid}#`, `${cid}%2f..`, 'zshort', `z${'1'.repeat(200)}`, 'a'.repeat(50), `${cid}\n`, '/etc/passwd', null, undefined, 5, { toString: () => cid }];
  for (const c of badCids) {
    for (const f of [() => api.getProgram(c), () => api.putProgram(c, 'x'), () => api.renderStatus(c), () => api.renderUrl(c), () => api.lineage(c)]) {
      await assert.rejects(async () => f(), (e) => e.code === 'bad_request', String(c));
    }
  }
  for (const n of ['', '..', '../../api/info', '..%2f..%2fapi%2finfo', '.hidden', 'a/b', 'a?b', 'a#b', 'x'.repeat(65), 'a b', null, 3]) await assert.rejects(() => api.exampleText(n), (e) => e.code === 'bad_request', String(n));
  for (const id of ['', 'a/b', '../x', 'short', 'x?y=1x', 'a'.repeat(65), null]) {
    await assert.rejects(() => api.report(id, {}), (e) => e.code === 'bad_request', String(id));
    assert.throws(() => api.eventsUrl(id), (e) => e.code === 'bad_request', String(id));
  }
  assert.deepEqual(seen, [], 'not one request was made for any of them');
});

test('security: names and messages from outside are cleaned and cut before they reach a title or a toast', async () => {
  const { cleanName, trunc, marksPrivate, isLoopbackHost, CID_RE, EXAMPLE_RE } = await J('util.js');
  assert.equal(cleanName('a‮b\u0000c​d\n  e'), 'a b c d e');
  assert.equal(cleanName('x'.repeat(500)).length, 80);
  assert.equal(cleanName('  '), '');
  assert.equal(cleanName(null), '');
  assert.equal(trunc('x'.repeat(1000)).length, 300);
  assert.equal(trunc('short'), 'short');
  assert.equal(programName('#! name: ' + 'long '.repeat(100) + '\ntempo 120\n', null).length <= 80, true);
  assert.equal(programName('#! name: ‮​\n', 'zabcdef123456'), 'BeatScript 123456', 'a name that is nothing but marks falls back');
  assert.equal(programName('#! name: <img src=x onerror=alert(1)>\n', null), '<img src=x onerror=alert(1)>', 'markup stays text (it is put in with textContent)');
  // private programs
  assert.equal(marksPrivate('#! btw 1\n#! visibility: private\ntempo 120\n'), true);
  assert.equal(marksPrivate('  #! Visibility:   PRIVATE\n'), false, 'the header starts the line');
  assert.equal(marksPrivate('#!visibility:private\n'), true);
  assert.equal(marksPrivate('#! visibility: public\n'), false);
  assert.equal(marksPrivate('# visibility: private (just a comment)\n'), false);
  assert.equal(marksPrivate(''), false);
  assert.equal(isLoopbackHost('127.0.0.1'), true);
  assert.equal(isLoopbackHost('localhost'), true);
  assert.equal(isLoopbackHost('[::1]'), true);
  assert.equal(isLoopbackHost('beatscript.app'), false);
  assert.equal(isLoopbackHost('127.0.0.1.evil.example'), false);
  assert.equal(isLoopbackHost('evil-localhost'), false);
  assert.equal(CID_RE.test('z4EBG9jB3vwMeCJNSp8WJLWDRM7ADEWxi23HyNSij5cHBL94r7v'), true);
  assert.equal(EXAMPLE_RE.test('hand-dubstep-140-v4'), true);
});

test('security: events an assistant pushes can set text, load a CID or an example, play and stop, and nothing else', async () => {
  const { SessionLink } = await J('session.js');
  const calls = [];
  const rec = (name) => async (...a) => { calls.push([name, ...a]); };
  const app = {
    api: { reply: async (...a) => calls.push(['reply', ...a]), report: async () => {}, eventsUrl: () => 'x', createSession: async () => ({ id: 'abcdefghij' }) },
    on() {}, emit() {}, user: null,
    setProgram: (...a) => { calls.push(['setProgram', ...a]); }, toast: (...a) => calls.push(['toast', ...a]), showError: (e) => calls.push(['error', e.message]),
    loadByCid: rec('loadByCid'), loadExample: rec('loadExample'), openAny: rec('openAny'), play: rec('play'), stop: () => calls.push(['stop']),
    isPlaying: () => false, reportState: () => ({ text: 'state' }),
  };
  const s = new SessionLink(app);
  s.id = 'abcdefghij';
  s.send = () => {};
  const ev = (type, o) => s.onEvent(type, JSON.stringify(o));
  const names = () => calls.map((c) => c[0]);
  await ev('eval', { text: 'tempo 120\n', play: true });
  assert.deepEqual(names(), ['setProgram', 'toast', 'play']);
  calls.length = 0;
  await ev('load', { cid: 'z4EBG9jB3vwMeCJNSp8WJLWDRM7ADEWxi23HyNSij5cHBL94r7v', play: true });
  assert.deepEqual(calls[0], ['loadByCid', 'z4EBG9jB3vwMeCJNSp8WJLWDRM7ADEWxi23HyNSij5cHBL94r7v']);
  calls.length = 0;
  await ev('load', { extra: { example: 'matrix-130' } });
  assert.deepEqual(calls[0], ['loadExample', 'matrix-130']);
  calls.length = 0;
  await ev('stop', {});
  assert.deepEqual(names(), ['stop']);
  calls.length = 0;
  await ev('get', { request_id: 'r1' });
  assert.deepEqual(calls[0], ['reply', 'abcdefghij', 'r1', { text: 'state' }]);
  // hostile shapes: nothing throws out of onEvent, nothing runs that was not asked for, nothing plays unless it is `true`
  calls.length = 0;
  const hostile = [
    ['eval', { text: { toString: 'x' }, play: 'yes' }], ['eval', { text: 5 }], ['eval', 'a string'], ['eval', [1, 2]], ['eval', null],
    ['load', { cid: ['z'], extra: 'oops' }], ['load', { extra: { example: { a: 1 }, url: 5 } }], ['load', { cid: 7 }], ['load', { extra: null }],
    ['get', { request_id: 'x'.repeat(5000) }], ['get', { request_id: { a: 1 } }], ['get', {}],
    ['stop', { cid: 'z' }],
  ];
  for (const [t, o] of hostile) await ev(t, o);
  assert.equal(await s.onEvent('eval', '{not json'), undefined);
  assert.ok(!names().includes('play'), 'play only for play === true');
  assert.ok(!names().includes('reply'), 'no reply to a missing or absurd request id');
  assert.ok(!names().includes('loadByCid') && !names().includes('loadExample') && !names().includes('openAny'), 'only strings are looked up');
  // and the editor takes only what setProgram lets in: too big a text is an error, not a freeze
});

// ---- the page in the background (js/background-model.js, js/background.js) ----------------------------------------------------------------
const bgm = await J('background-model.js');
const { Background } = await J('background.js');

test('background: who services the runtime (hidden, or the frame loop has stalled) and how often', () => {
  assert.equal(bgm.needsPump({ hidden: false, now: 1000, lastFrameAt: 990 }), false, 'a visible page with frames needs nothing');
  assert.equal(bgm.needsPump({ hidden: false, now: 1000, lastFrameAt: null }), false, 'before the first frame, nothing is stalled');
  assert.equal(bgm.needsPump({ hidden: false, now: 1000, lastFrameAt: 1000 - bgm.FRAME_STALE_MS - 1 }), true, 'frames that stopped (an occluded window) are replaced');
  assert.equal(bgm.needsPump({ hidden: true, now: 1000, lastFrameAt: 999 }), true, 'hidden: always');
  assert.equal(bgm.pumpDue({ now: 100, lastPumpAt: null }), true);
  assert.equal(bgm.pumpDue({ now: 100, lastPumpAt: 100 - bgm.PUMP_EVERY_MS + 1 }), false, 'the audio thread reports every ~25 ms: not every one is a pass');
  assert.equal(bgm.pumpDue({ now: 100, lastPumpAt: 100 - bgm.PUMP_EVERY_MS }), true);
});

test('background: the audio clock is "in step" within a quarter second and 5%', () => {
  assert.equal(bgm.clockKeptUp({ audioS: 30, wallS: 30 }), true);
  assert.equal(bgm.clockKeptUp({ audioS: 29.9, wallS: 30.2 }), true);
  assert.equal(bgm.clockKeptUp({ audioS: 0, wallS: 30 }), false, 'a suspended context');
  assert.equal(bgm.clockKeptUp({ audioS: 20, wallS: 30 }), false, 'a starved one');
});

test('background: the stream is offered after a long enough background, once, for a source that can fall behind', () => {
  const base = { hiddenMs: 30000, wasPlaying: true, source: 'engine', canStream: true, android: false, ctxState: 'running', degraded: false, offered: false };
  assert.equal(bgm.offerStream(base), null, 'a desktop engine that kept up: no offer');
  assert.match(bgm.offerStream({ ...base, ctxState: 'suspended' }), /paused the sound/);
  assert.match(bgm.offerStream({ ...base, degraded: true }), /fell behind/);
  assert.match(bgm.offerStream({ ...base, android: true }), /Phones/, 'on Android it is suggested whenever the engine played through a background');
  assert.equal(bgm.offerStream({ ...base, android: true, hiddenMs: 1500 }), null, 'a notification-shade blip is not a background');
  assert.equal(bgm.offerStream({ ...base, android: true, offered: true }), null, 'said once');
  assert.equal(bgm.offerStream({ ...base, android: true, source: 'stream' }), null, 'already on the stream');
  assert.equal(bgm.offerStream({ ...base, android: true, canStream: false }), null, 'a private program never goes to the server');
  assert.equal(bgm.offerStream({ ...base, android: true, wasPlaying: false }), null);
  assert.equal(bgm.isAndroid('Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 Chrome/126 Mobile Safari/537.36'), true);
  assert.equal(bgm.isAndroid('Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15'), false);
});

test('background: what the lock screen shows', () => {
  assert.deepEqual(bgm.mediaInfo({ name: ' hand-dubstep ', source: 'engine', tempo: 139.6 }), { title: 'hand-dubstep', artist: 'BeatScript', album: 'live engine · 140 bpm' });
  assert.equal(bgm.mediaInfo({ name: '', source: 'stream' }).title, 'BeatScript');
  assert.equal(bgm.mediaInfo({ name: 'x', source: 'stream' }).album, 'streamed render');
  assert.equal(bgm.mediaState({ playing: true, loaded: true }), 'playing');
  assert.equal(bgm.mediaState({ playing: false, loaded: true }), 'paused', 'the lock screen keeps a Play');
  assert.equal(bgm.mediaState({ playing: false, loaded: false }), 'none');
});

/** A page, an app and an engine that are just enough for Background. */
function bgRig({ hidden = false, ua = 'Linux; Android 14' } = {}) {
  let now = 0;
  const handlers = {};
  const doc = { hidden, addEventListener: (t, f) => { (handlers[t] ||= []).push(f); } };
  const fire = (t) => (handlers[t] || []).forEach((f) => f());
  const services = [];
  const banners = [];
  const actions = [];
  const app = {
    ctx: { currentTime: 0, state: 'running' }, driver: { kind: 'engine' }, report: { ok: true }, evalReport: { ok: true }, q: new URLSearchParams(), manual: false, record: false, sourcePref: 'auto',
    isPlaying: () => true, canStream: () => true, ensureAudio: () => actions.push('ensureAudio'), resync: () => actions.push('resync'),
    serviceOnly: () => services.push(now), banner: (b) => banners.push(b), setSourcePref: (s) => { app.sourcePref = s; },
  };
  const listeners = {};
  const engine = { on: (t, f) => { listeners[t] = f; } };
  const g = globalThis;
  const prevWin = g.window;
  g.window = { addEventListener() {} };
  const bg = new Background(app, { doc, nav: { userAgent: ua }, now: () => now });
  bg.start();
  clearInterval(bg.timer);
  g.window = prevWin;
  bg.attachEngine(engine);
  return { bg, app, doc, fire, engine, listeners, services, banners, actions, at: (t) => { now = t; } };
}

test('background: a hidden page is serviced from the engine\'s audio-thread reports, a visible one is left to the frame loop', () => {
  const r = bgRig({ hidden: true });
  r.at(100); r.listeners.grid();
  r.at(110); r.listeners.grid(); // too soon after the last pass
  r.at(140); r.listeners.grid();
  assert.deepEqual(r.services, [100, 140], 'a pass at most every PUMP_EVERY_MS');
  r.doc.hidden = false;
  r.bg.frame(); // a frame just ran
  r.at(200); r.listeners.grid();
  assert.deepEqual(r.services, [100, 140], 'visible and painting: the frame loop services the runtime');
  r.at(200 + bgm.FRAME_STALE_MS + 50); r.listeners.grid();
  assert.equal(r.services.length, 3, 'frames stopped (occluded window, screen off): the reports take over');
});

test('background: the fallback timer path services a hidden page whose source has no reports (the stream)', () => {
  const r = bgRig({ hidden: true });
  r.at(1000); assert.equal(r.bg.pump(), true);
  r.at(1010); assert.equal(r.bg.pump(), false);
  assert.equal(r.bg.stats.hiddenPumps, 1);
  const off = bgRig({ hidden: true });
  off.app.q = new URLSearchParams('pump=0');
  off.at(1000); assert.equal(off.bg.pump(), false, '?pump=0 is the test switch that turns it off');
});

test('background: coming back resyncs the page and, on Android after a long background, offers the stream once', () => {
  const r = bgRig({ hidden: false });
  r.at(1000); r.doc.hidden = true; r.fire('visibilitychange');
  r.at(1000 + 30000); r.app.ctx.currentTime = 30; r.doc.hidden = false; r.fire('visibilitychange');
  assert.ok(r.actions.includes('resync'));
  assert.equal(r.banners.length, 1);
  assert.match(r.banners[0].text, /streamed render keeps time/);
  assert.deepEqual(r.banners[0].actions.map((a) => a.label), ['Use stream', 'Dismiss']);
  r.banners[0].actions[0].run();
  assert.equal(r.app.sourcePref, 'stream');
  assert.equal(r.banners.at(-1), null, 'the banner is cleared');
  // a second background: not offered again
  r.at(40000); r.doc.hidden = true; r.fire('visibilitychange');
  r.at(80000); r.doc.hidden = false; r.fire('visibilitychange');
  assert.equal(r.banners.length, 2, 'only the clearing banner(null) was added');
  // a desktop that kept up is left alone; one whose context the browser suspended is offered it and its context is resumed
  const d = bgRig({ ua: 'Macintosh' });
  d.at(0); d.doc.hidden = true; d.fire('visibilitychange');
  d.at(20000); d.app.ctx.currentTime = 20; d.doc.hidden = false; d.fire('visibilitychange');
  assert.equal(d.banners.length, 0);
  const s = bgRig({ ua: 'Macintosh' });
  s.at(0); s.doc.hidden = true; s.fire('visibilitychange');
  s.at(20000); s.app.ctx.currentTime = 0.4; s.app.ctx.state = 'suspended'; s.doc.hidden = false; s.fire('visibilitychange');
  assert.ok(s.actions.includes('ensureAudio'), 'a suspended context is resumed');
  assert.match(s.banners[0].text, /paused the sound/);
});

const { AudioDecks } = await J('audio-deck.js');
// engine-worklet.js, without the wasm: the engine's crossfader starts at 0 (all deck A), so the worklet must centre it
// when it builds the Dj, or every part a program puts on deck B (melody, harmony, bass) is silent while deck A plays.
test('engine worklet centres the crossfader when it builds the Dj (deck B is audible)', async () => {
  let src = fs.readFileSync(path.join(web, 'js', 'engine-worklet.js'), 'utf8');
  src = src.replace(/^import .*$/gm, '').replace(/^export /gm, '');
  const calls = [];
  class Dj { constructor(sr) { calls.push(['new', sr]); this.crossfader = 0; } set_crossfader(v) { calls.push(['crossfader', v]); this.crossfader = v; } }
  let Proc;
  const glue = { initSync() {}, Dj, engine_version: () => 'test' };
  const posted = [];
  class AudioWorkletProcessor { constructor() { this.port = { postMessage: (m) => posted.push(m), onmessage: null }; } }
  const registerProcessor = (_n, c) => { Proc = c; };
  new Function('glue', 'AudioWorkletProcessor', 'registerProcessor', 'sampleRate', 'MoveScheduler', 'SpeechVoices', 'AudioDecks', 'DeckClock', src)(glue, AudioWorkletProcessor, registerProcessor, 48000, MoveScheduler, SpeechVoices, AudioDecks, DeckClock);
  assert.ok(Proc, 'the worklet registers its processor');
  const p = new Proc();
  p.up(new Uint8Array(0));
  const xf = calls.filter((c) => c[0] === 'crossfader');
  assert.ok(xf.length >= 1, 'set_crossfader is called when the engine comes up');
  assert.equal(p.dj.crossfader, 0.5, 'the crossfader is at the centre: both decks at full level');
  assert.ok(calls.findIndex((c) => c[0] === 'new') < calls.findIndex((c) => c[0] === 'crossfader'), 'centred after the Dj exists');
});

// ---- suggest.js: "did you mean" as one-click edits ----------------------------------------------------------
const sg = await J('suggest.js');

test('suggest: parseHelp reads single tokens, several candidates, and refuses prose and templates', () => {
  assert.deepEqual(sg.parseHelp('did you mean `kick`?'), ['kick']);
  assert.deepEqual(sg.parseHelp('did you mean: hihat'), ['hihat']);
  assert.deepEqual(sg.parseHelp('hihat'), ['hihat']);
  assert.deepEqual(sg.parseHelp("did you mean 'snare', `clap` or \"kick\"?"), ['snare', 'clap', 'kick']);
  assert.deepEqual(sg.parseHelp('did you mean: snare, clap or kick'), ['snare', 'clap', 'kick']);
  assert.deepEqual(sg.parseHelp('did you mean `hip-hop` or `hip-hop`'), ['hip-hop']);
  for (const no of [null, undefined, '', '   ', 'kick x ~ x ~', 'decks are A and B', '}', 'did you mean `a b`?', 'try `kick` instead of that', 'did you mean `x` or maybe something else', 'did you mean `kick x ~`'])
    assert.deepEqual(sg.parseHelp(no), [], String(no));
});

test('suggest: suggestionsFor computes the span from line/col/end_col, in code points, over UTF-16', () => {
  const d = { line: 2, col: 6, end_col: 10, found: '`kikc`', help: 'did you mean `kick`?', severity: 'error' };
  const text = 'tempo 120\ndeck kikc x ~ x ~';
  // "deck " is 5 chars, so col 6 is the k of kikc
  const [s] = sg.suggestionsFor(d, text);
  assert.equal(text.slice(s.from, s.to), 'kikc');
  assert.equal(s.replacement, 'kick');
  assert.equal(s.label, 'Replace `kikc` with `kick`');
  assert.deepEqual(sg.applySuggestion(text, s), { text: 'tempo 120\ndeck kick x ~ x ~', caret: s.from + 4 });
  // astral and multi-byte text before the span: columns count code points, offsets are UTF-16
  const t2 = 'é😀 sn4re x'; // é(1) 😀(1 col, 2 units) space(1) -> sn4re starts at col 4
  const d2 = { line: 1, col: 4, end_col: 9, found: 'sn4re', help: 'snare' };
  const [s2] = sg.suggestionsFor(d2, t2);
  assert.equal(t2.slice(s2.from, s2.to), 'sn4re');
  assert.equal(s2.from, 4);
  assert.equal(sg.applySuggestion(t2, s2).text, 'é😀 snare x');
  // the replacement itself may be multi-byte-free but the caret is a UTF-16 offset just after it
  assert.equal(sg.applySuggestion(t2, s2).caret, 4 + 5);
});

test('suggest: several candidates give one edit each; none, stale or ambiguous spans give none', () => {
  const text = 'deck A: snar x';
  const d = { line: 1, col: 9, end_col: 13, found: 'snar', help: 'did you mean `snare`, `snap` or `sonar`?' };
  const fx = sg.suggestionsFor(d, text);
  assert.deepEqual(fx.map((f) => f.replacement), ['snare', 'snap', 'sonar']);
  assert.ok(fx.every((f) => text.slice(f.from, f.to) === 'snar'));
  assert.deepEqual(sg.suggestionsFor({ ...d, help: null }, text), []);
  assert.deepEqual(sg.suggestionsFor({ ...d, help: 'kick x ~ x ~' }, text), []);
  assert.deepEqual(sg.suggestionsFor({ ...d, found: 'other' }, text), [], 'the text under the span is not what the checker found');
  assert.deepEqual(sg.suggestionsFor({ ...d, col: 8, end_col: 13 }, text), [], 'a span with a space in it is not one token');
  assert.deepEqual(sg.suggestionsFor({ ...d, line: 9 }, text), []);
  assert.deepEqual(sg.suggestionsFor({ ...d, help: 'snar' }, text), [], 'the suggestion equals the text: nothing to apply');
  assert.deepEqual(sg.suggestionsFor(null, text), []);
});

test('suggest: header terms (`#! genre:`) and a span clamped to its line', () => {
  const text = '#! genre: housee\ntempo 120';
  const d = { line: 1, col: 11, end_col: 17, found: 'housee', help: 'did you mean `house`?' };
  const [s] = sg.suggestionsFor(d, text);
  assert.equal(sg.applySuggestion(text, s).text, '#! genre: house\ntempo 120');
  const [c] = sg.suggestionsFor({ ...d, end_col: 99 }, text);
  assert.equal(text.slice(c.from, c.to), 'housee', 'end_col past the line never reaches the next line');
});

// ---------------------------------------------------------------------------------------------------------------
// the Share panel's QR code: what it holds, and when it falls back
// ---------------------------------------------------------------------------------------------------------------

const { qrChoice, appLink, QR_MAX_CHARS } = await J('qr-model.js');

test('qr: the app link is the self-sealing fragment under /p, with no notes', () => {
  const rep = { cid: 'zCID123456', url: 'https://beatscript.app/#zCID123456.abc_-DEF' };
  assert.equal(appLink(rep, 'https://beatscript.app'), 'https://beatscript.app/p#zCID123456.abc_-DEF');
  assert.equal(appLink({ url: 'https://x.test/#zCID123456.abc~bm90ZXM' }, 'https://x.test/'), 'https://x.test/p#zCID123456.abc', 'notes cut, trailing slash of the origin tolerated');
  assert.equal(appLink({ url: 'https://x.test/' }, 'https://x.test'), '');
  assert.equal(appLink({ url: 'https://x.test/#nodot' }, 'https://x.test'), '');
  assert.equal(appLink(null, 'https://x.test'), '');
});

test('qr: a link at or under the threshold is the self-sealing app link, signed in or not', () => {
  const origin = 'https://beatscript.app';
  const head = `${origin}/p#zCID123456.`;
  const rep = { cid: 'zCID123456', url: `${origin}/#zCID123456.${'A'.repeat(QR_MAX_CHARS - head.length)}` };
  for (const signedIn of [false, true]) {
    const c = qrChoice({ report: rep, origin, signedIn, shortStored: false });
    assert.equal(c.kind, 'self');
    assert.equal(c.link.length, QR_MAX_CHARS);
    assert.match(c.link, /^https:\/\/beatscript\.app\/p#zCID123456\./);
    assert.match(c.message, /Scan with your phone's camera to open it in BeatScript/);
  }
});

test('qr: over the threshold, signed in: the short link once it is stored, a prompt until then', () => {
  const origin = 'https://beatscript.app';
  const rep = { cid: 'zCID123456', url: `${origin}/#zCID123456.${'A'.repeat(QR_MAX_CHARS)}` };
  const pending = qrChoice({ report: rep, origin, signedIn: true, shortStored: false });
  assert.equal(pending.kind, 'short-pending');
  assert.equal(pending.link, undefined);
  assert.match(pending.message, /too long/);
  const stored = qrChoice({ report: rep, origin, signedIn: true, shortStored: true });
  assert.equal(stored.kind, 'short');
  assert.equal(stored.link, `${origin}/p/zCID123456`);
  assert.match(stored.message, /needs a connection/);
});

test('qr: over the threshold, signed out: no code, the copy links remain', () => {
  const origin = 'https://beatscript.app';
  const rep = { cid: 'zCID123456', url: `${origin}/#zCID123456.${'A'.repeat(QR_MAX_CHARS)}` };
  const c = qrChoice({ report: rep, origin, signedIn: false, shortStored: true });
  assert.equal(c.kind, 'toolong');
  assert.equal(c.link, undefined);
  assert.match(c.message, /too long for a QR code/);
  assert.match(c.message, /Copy the link/);
  // plain words: no character counts and no CID in what a newcomer reads (the share panel's Details has those)
  for (const m of [c.message, qrChoice({ report: rep, origin, signedIn: true, shortStored: false }).message]) assert.doesNotMatch(m, /characters|CID|\d/);
});

test('qr: the threshold is the same one the server accepts (a code drawn here is never refused there)', () => {
  assert.equal(QR_MAX_CHARS, 1200);
  assert.ok(QR_MAX_CHARS < 2000, 'under the server cap (maxQRLink)');
});

// ---- the mobile panel: the button says "mobile"; the Android beta link follows /api/info ---------------------------------------------------

test('the toolbar button and the panel title say "mobile" (the id stays #btn-phone)', async () => {
  const html = fs.readFileSync(path.join(web, 'index.html'), 'utf8');
  const btn = html.match(/<button[^>]*id="btn-phone"[^>]*>.*?<\/button>/s)[0];
  assert.match(btn, /<span class="lbl">mobile<\/span>/);
  assert.match(btn, /title="[^"]*BeatScript app on your phone[^"]*QR/);
  assert.doesNotMatch(btn, /djrust|>phone</i);
  const src = fs.readFileSync(path.join(web, 'js', 'panels.js'), 'utf8');
  assert.match(src, /phone: 'Mobile'/);
});

test('mobile panel: a beta line and button show only when /api/info says the sign-up is open', async () => {
  const mk = (tag) => { const e = { tag, attrs: {}, kids: [], className: '', append(...k) { this.kids.push(...k); }, setAttribute(k, v) { this.attrs[k] = v; }, addEventListener() {}, nodeType: 1 }; return e; };
  const prev = globalThis.document;
  globalThis.document = { createElement: mk, createTextNode: (t) => ({ nodeType: 3, text: t }) };
  try {
    const { Panels } = await J('panels.js');
    const walk = (n, f) => { if (!n || n.nodeType === 3) return; f(n); (n.kids || []).forEach((k) => walk(k, f)); };
    const beta = (info) => {
      const p = Object.create(Panels.prototype);
      p.app = { user: { id: 'u' }, info, api: { devices: async () => ({ devices: [] }) } };
      p.phoneList = () => {};
      let sentence = null; let btn = null;
      for (const n of p.phoneBody()) walk(n, (x) => { if (x.className === 'note pair-beta') { sentence = x.kids[0].text; btn = x.kids[1]; } });
      return { sentence, btn };
    };
    const on = beta({ android_beta: true });
    assert.equal(on.sentence, 'BeatScript for Android is in beta. ');
    assert.match(on.btn.kids.map((k) => k.text).join(''), /Join the Android beta/);
    assert.equal(beta({ android_beta: false }).sentence, null);
    assert.equal(beta({}).sentence, null);
    assert.equal(beta({ android_beta_url: 'https://play.google.com/apps/testing/app.beatscript' }).sentence, null); // the URL itself never turns it on
  } finally { globalThis.document = prev; }
});

test('beta panel: the form says what the email is for, and the api calls the three beta routes', async () => {
  const src = fs.readFileSync(path.join(web, 'js', 'panels.js'), 'utf8');
  assert.match(src, /Add me to the BeatScript Android beta\. My email is used only for this and can be removed any time\./);
  assert.doesNotMatch(src, /play\.google\.com/); // the link comes from the server, only for an added address
  const calls = [];
  const { makeApi } = await J('api.js');
  const api = makeApi({ fetchFn: async (u, init) => { calls.push([init.method, u, init.body]); return new Response('{}', { status: 200, headers: { 'content-type': 'application/json' } }); } });
  await api.betaSignup({ email: 'a@b.co', consent: true });
  await api.betaStatus('a@b.co');
  await api.betaRemove('a@b.co');
  assert.deepEqual(calls.map((c) => [c[0], c[1]]), [['POST', '/api/beta/signup'], ['POST', '/api/beta/status'], ['POST', '/api/beta/remove']]);
  assert.equal(JSON.parse(calls[0][2]).consent, true);
});

test('toolbar: the Android beta button is in the markup hidden, after mobile, and showBetaLink follows /api/info', async () => {
  const html = fs.readFileSync(path.join(web, 'index.html'), 'utf8');
  const a = html.match(/<button[^>]*id="btn-beta"[^>]*>/)[0];
  assert.match(a, /\shidden[\s>]/);
  assert.ok(html.indexOf('id="btn-phone"') < html.indexOf('id="btn-beta"'));
  assert.doesNotMatch(html, /play\.google\.com/);
  const { App } = await J('app.js');
  const el = { 'btn-beta': { hidden: true } };
  App.prototype.showBetaLink.call({ el, info: { android_beta: true } });
  assert.equal(el['btn-beta'].hidden, false);
  App.prototype.showBetaLink.call({ el, info: { android_beta: false } });
  assert.equal(el['btn-beta'].hidden, true);
  App.prototype.showBetaLink.call({ el, info: null });
  assert.equal(el['btn-beta'].hidden, true);
});

// ---------------------------------------------------------------------------------------------------------------
// the up-next queue (queue-model.js): presence, play length, the advance controller, on a fake clock
// ---------------------------------------------------------------------------------------------------------------

const Q = await J('queue-model.js');

function fakeWorld() {
  const w = { t: 1_000_000, doc: { visibilityState: 'visible', hasFocus: () => true }, audio: 'running' };
  w.presence = new Q.PresenceTracker({ now: () => w.t, doc: w.doc, audio: () => w.audio });
  w.min = (m) => { w.t += m * 60000; };
  return w;
}

test('queue: presence snapshot reports visibility, focus, audio and idle time on the page clock', () => {
  const w = fakeWorld();
  w.min(3);
  assert.deepEqual(w.presence.snapshot(), { visible: true, focused: true, audio: 'running', idle_ms: 180000 });
  w.presence.touch();
  w.doc.visibilityState = 'hidden';
  w.audio = 'suspended';
  assert.deepEqual(w.presence.snapshot(), { visible: false, focused: true, audio: 'suspended', idle_ms: 0 });
});

test('queue: presence listens for keys, pointers, touches and media keys', () => {
  const w = fakeWorld();
  const handlers = {};
  const media = {};
  const win = { addEventListener: (t, f) => { handlers[t] = f; }, removeEventListener: (t) => { delete handlers[t]; }, navigator: { mediaSession: { setActionHandler: (a, f) => { media[a] = f; } } } };
  const detach = w.presence.attach(win);
  for (const t of ['keydown', 'pointerdown', 'touchstart']) {
    w.min(10);
    handlers[t]();
    assert.equal(w.presence.snapshot().idle_ms, 0, t);
  }
  w.min(10);
  media.nexttrack();
  assert.equal(w.presence.snapshot().idle_ms, 0, 'media key');
  detach();
  assert.equal(handlers.keydown, undefined);
});

test('queue: pauseReason is the server rule (audio, hidden + idle, consecutive tracks)', () => {
  const p = (o) => ({ visible: true, focused: true, audio: 'running', idle_ms: 0, ...o });
  assert.equal(Q.pauseReason(null), Q.PAUSE.noReport);
  assert.equal(Q.pauseReason(p({ audio: 'suspended' })), Q.PAUSE.audioSuspended);
  assert.equal(Q.pauseReason(p({ audio: 'none' })), Q.PAUSE.audioSuspended);
  assert.equal(Q.pauseReason(p({ visible: false, idle_ms: 30 * 60000 })), Q.PAUSE.idleHidden);
  assert.equal(Q.pauseReason(p({ visible: false, idle_ms: 29 * 60000 })), '');
  assert.equal(Q.pauseReason(p({ visible: true, idle_ms: 300 * 60000 })), '', 'a visible tab is covered by the track cap, not the idle rule');
  assert.equal(Q.pauseReason(p({ visible: false, idle_ms: 5 * 60000 }), {}, { idleMinutes: 5 }), Q.PAUSE.idleHidden, 'configurable');
  assert.equal(Q.pauseReason(p(), { auto: 8 }), Q.PAUSE.maxAuto);
  assert.equal(Q.pauseReason(p(), { auto: 7 }), '');
  assert.equal(Q.pauseReason(p(), { auto: 8, interactedSinceAdvance: true }), '');
  assert.equal(Q.pauseReason(p(), { auto: 3 }, { maxAuto: 3 }), Q.PAUSE.maxAuto);
  assert.match(Q.pauseMessage(Q.PAUSE.maxAuto), /^Still listening\? Press play to continue/);
});

test('queue: play length: bars, minutes on a bar line, one pass of a loop, or the end', () => {
  const loop = { loops: true, tempo: 120, song_bars: 24 };
  assert.equal(Q.playBars({ bars: 16 }, loop), 16);
  assert.equal(Q.playBars({ minutes: 1 }, { tempo: 120 }, tempoClock(120)), 30, '1 minute at 120 = 30 bars of 2 s');
  assert.equal(Q.playBars({ minutes: 0.1 }, { tempo: 128 }, tempoClock(128)), 4, 'rounded up to a whole bar');
  // on the program's clock (the engine's: its barsFor), asked for only for an item of minutes
  let asked = 0;
  const lazy = () => { asked++; return { barsFor: (s) => (s === 12 ? 5 : NaN) }; };
  assert.equal(Q.playBars({ minutes: 0.2 }, { tempo: 120 }, lazy), 5, 'the clock says 12 s is bar 5\'s end (6 bars at the first tempo)');
  assert.equal(Q.playBars({ bars: 3 }, { tempo: 120 }, lazy), 3);
  assert.equal(asked, 1);
  // no clock: minutes are never a guess at a tempo; a loop plays a pass, else to the end
  assert.equal(Q.playBars({ minutes: 0.2 }, { tempo: 120 }), null);
  assert.equal(Q.playBars({ minutes: 0.2 }, { loops: true, song_bars: 24 }, () => null), 24);
  assert.equal(Q.barSeconds, undefined, 'no fixed-tempo copy of a bar\'s seconds: the engine\'s tempo map');
  assert.equal(Q.playBars({}, loop), 24, 'a loop plays one arrangement pass');
  assert.equal(Q.playBars({}, { loops: true, sections: [{ bars: 8 }, { bars: 4 }] }), 12);
  assert.equal(Q.playBars({}, { loops: true }), 32);
  assert.equal(Q.playBars({}, { loops: false, song_bars: 64 }), null, 'a program that ends plays to its end');
  assert.equal(Q.playBars(null, null), null);
});

function controller(w, answers) {
  const asked = [];
  const played = [];
  const pauses = [];
  const up = new Q.UpNext({
    presence: w.presence,
    request: async (body) => { asked.push(body); return answers.shift() || { item: null, queue: { up_next: [] } }; },
    play: async (item) => { played.push(item); },
    paused: (why) => { pauses.push(why); },
  });
  return { up, asked, played, pauses };
}
const view = (n, extra = {}) => ({ up_next: Array.from({ length: n }, (_, i) => ({ id: `q${i + 1}`, cid: `z${i}` })), auto_advanced: 0, ...extra });
const tick = () => new Promise((r) => setTimeout(r, 0));

test('queue: an ending program advances at its end; nothing queued, nothing asked', async () => {
  const w = fakeWorld();
  const c = controller(w, [{ item: { id: 'q1', cid: 'z0' }, queue: view(1) }]);
  c.up.startTrack(null, { loops: false });
  assert.equal(c.up.frame({ bar: 3 }), false, 'nothing queued');
  c.up.setView(view(2));
  assert.equal(c.up.frame({ bar: 100 }), false, 'no play length: it plays to its end');
  assert.equal(c.up.frame({ ended: true }), true);
  c.up.frame({ ended: true }); // the same end again: asked once
  await tick();
  assert.equal(c.asked.length, 1);
  assert.equal(c.asked[0].reason, 'ended');
  assert.deepEqual(Object.keys(c.asked[0].presence).sort(), ['audio', 'focused', 'idle_ms', 'visible']);
  assert.equal(c.played[0].id, 'q1');
});

test('queue: a loop advances on the bar line after its play length (one pass by default)', async () => {
  const w = fakeWorld();
  const c = controller(w, [{ item: { id: 'q1', cid: 'z0', bars: 4 }, queue: view(1) }, { item: { id: 'q2', cid: 'z1' }, queue: view(0) }]);
  c.up.setView(view(2));
  c.up.startTrack(null, { loops: true, song_bars: 8 }, 2);
  assert.equal(c.up.frame({ bar: 9 }), false, '7 bars in');
  assert.equal(c.up.frame({ bar: 10 }), true, '8 bars: the pass is over');
  await tick();
  assert.equal(c.asked[0].reason, 'length');
  c.up.startTrack(c.played[0], { loops: true, song_bars: 32 }, 0);
  assert.equal(c.up.frame({ bar: 3 }), false);
  assert.equal(c.up.frame({ bar: 4 }), true, "the item's bars win over the pass");
  await tick();
  assert.equal(c.played.length, 2);
});

test('queue: a pause from the server shows "Still listening?" and only an interaction resumes', async () => {
  const w = fakeWorld();
  const c = controller(w, [
    { item: null, queue: view(3, { paused_reason: Q.PAUSE.idleHidden }) },
    { item: { id: 'q1', cid: 'z0' }, queue: view(2) },
  ]);
  c.up.setView(view(3));
  w.doc.visibilityState = 'hidden';
  w.min(45);
  assert.equal(c.up.verdict(), Q.PAUSE.idleHidden, 'the page sees it coming');
  c.up.startTrack(null, {});
  c.up.frame({ ended: true });
  await tick();
  assert.deepEqual(c.pauses, [Q.PAUSE.idleHidden]);
  assert.equal(c.asked[0].presence.idle_ms, 45 * 60000, 'the server is told, so MCP can report paused_reason');
  assert.equal(c.up.pausedReason, Q.PAUSE.idleHidden);
  w.min(1);
  assert.equal(c.up.verdict(), Q.PAUSE.idleHidden, 'still paused without an interaction');
  // the person comes back and presses play
  w.doc.visibilityState = 'visible';
  w.min(1);
  c.up.resume();
  await tick();
  assert.equal(c.asked[1].reason, 'resume');
  assert.equal(c.asked[1].presence.idle_ms, 0, 'a fresh interaction travels with the resume');
  assert.equal(c.played[0].id, 'q1');
});

test('queue: after max_auto_advance tracks in a row the page pauses itself until someone interacts', async () => {
  const w = fakeWorld();
  const c = controller(w, []);
  c.up.setView(view(5, { auto_advanced: 8, max_auto_advance: 8 }));
  c.up.lastAdvanceAt = w.t;
  w.min(4);
  assert.equal(c.up.verdict(), Q.PAUSE.maxAuto);
  w.presence.touch();
  assert.equal(c.up.verdict(), '', 'an interaction since the last advance restarts the count');
  c.up.setView(view(5, { auto_advanced: 3, max_auto_advance: 3 }));
  c.up.lastAdvanceAt = w.t + 1;
  assert.equal(c.up.verdict(), Q.PAUSE.maxAuto, 'the server says the cap');
});

test('queue: an MCP skip is an ordinary advance (the server applies the same rules)', async () => {
  const w = fakeWorld();
  const c = controller(w, [{ item: null, queue: view(2, { paused_reason: Q.PAUSE.maxAuto }) }]);
  c.up.setView(view(2));
  c.up.advance('skip');
  await tick();
  assert.equal(c.asked[0].reason, 'skip');
  assert.equal(c.played.length, 0);
  assert.deepEqual(c.pauses, [Q.PAUSE.maxAuto]);
});

test('queue: a request that fails ends the track as before, and nothing is retried in a loop', async () => {
  const w = fakeWorld();
  let n = 0;
  const pauses = [];
  const up = new Q.UpNext({ presence: w.presence, request: async () => { n++; throw new Error('offline'); }, play: async () => {}, paused: (why) => pauses.push(why) });
  up.setView(view(2));
  up.startTrack(null, {});
  up.frame({ ended: true });
  await tick();
  up.frame({ ended: true });
  up.frame({ bar: 999 });
  await tick();
  assert.equal(n, 1);
  assert.deepEqual(pauses, ['']);
});

test('wrap-model: rows, cells, pieces and the hit test of a soft-wrapped line', async () => {
  const { buildLayout, cellXY, pieces, hit, lineTop, lineBottom, rowOf, rowsOf } = await J('wrap-model.js');
  const m = { lineH: 20, padTop: 10, padLeft: 10, charW: 10, hang: 4 };
  // line 0 fits; line 1 wraps at columns 30 and 55; line 2 fits
  const L = buildLayout([undefined, [0, 30, 55]], { ...m });
  const L3 = buildLayout([undefined, [0, 30, 55], undefined], { ...m });
  assert.equal(L.lines.length, 2);
  assert.equal(L3.height, 5 * 20);
  assert.deepEqual([lineTop(L3, 0), lineTop(L3, 1), lineTop(L3, 2)], [10, 30, 90]);
  assert.equal(lineBottom(L3, 1), 90);
  assert.deepEqual([rowsOf(L3, 0), rowsOf(L3, 1)], [1, 3]);
  assert.deepEqual([rowOf(L3, 1, 0), rowOf(L3, 1, 29), rowOf(L3, 1, 30), rowOf(L3, 1, 70)], [0, 0, 1, 2]);
  // a later row starts at the hanging indent
  assert.deepEqual(cellXY(L3, 1, 30), { x: 10 + 4 * 10, y: 50, row: 1 });
  assert.deepEqual(cellXY(L3, 1, 5), { x: 60, y: 30, row: 0 });
  // a span across a wrap is one piece per row
  assert.deepEqual(pieces(L3, 1, 25, 60).map((p) => [p.row, p.c0, p.c1, p.x, p.y, p.w]), [[0, 25, 30, 260, 30, 50], [1, 30, 55, 50, 50, 250], [2, 55, 60, 50, 70, 50]]);
  assert.deepEqual(pieces(L3, 0, 2, 4).map((p) => [p.row, p.x, p.y, p.w]), [[0, 30, 10, 20]]);
  assert.deepEqual(pieces(L3, 0, 4, 4), []);
  // the hit test inverts cellXY
  for (const [line, vcol] of [[0, 3], [1, 0], [1, 29], [1, 30], [1, 41], [1, 57], [2, 0]]) {
    const p = cellXY(L3, line, vcol);
    assert.deepEqual(hit(L3, p.x + 1, p.y + 1), { line, vcol }, `${line}:${vcol}`);
  }
  assert.equal(hit(L3, 50, 5), null);
  assert.equal(hit(L3, 50, 200), null);
  assert.deepEqual(hit(L3, 0, 55), { line: 1, vcol: 30 }, 'left of the hanging indent is the row start');
});

test('arrange mutations: the play under the playhead and its generations', () => {
  const arrange = {
    passes: 2,
    unbounded: false,
    plays: [
      { section: 'drop', name: 'drop', pass: 0, coda: false, start_bar: 0, bars: 4, reads: [{ pattern: 'acid_a', gen: 0, once: false, text: 'a2 ~ c3 e3' }] },
      { section: 'drop', name: 'drop@2', pass: 0, coda: false, start_bar: 4, bars: 4, reads: [{ pattern: 'acid_a', gen: 1, once: false, text: '~ a2 ~ c3' }, { pattern: 'hoov_b', gen: 0, once: true, text: '~ g4 ~ e4' }] },
      { section: 'outro', name: 'outro', pass: 1, coda: true, start_bar: 8, bars: 4, reads: [] },
    ],
  };
  assert.equal(arrangePlay(arrange, 1).name, 'drop');
  assert.equal(arrangePlay(arrange, 5).name, 'drop@2');
  assert.equal(arrangePlay(arrange, 13), null);
  assert.equal(arrangePlay(null, 1), null);
  const l = arrangeLabel(arrangePlay(arrange, 5), arrange);
  assert.equal(l.text, 'pass 1/2 · acid_a@1 · hoov_b@0+once');
  assert.equal(l.section, 'drop');
  assert.equal(l.title, 'acid_a@1 = ~ a2 ~ c3\nhoov_b@0 (this section only) = ~ g4 ~ e4');
  assert.equal(arrangeLabel(arrangePlay(arrange, 9), arrange).text, 'coda');
  assert.equal(arrangeLabel(null, arrange), null);
});

test('arrange mutations: a counted line says it fired at the play that first reads it', () => {
  const play = (name, pass, start, reads) => ({ section: 'drop', name, pass, coda: false, start_bar: start, bars: 4, reads });
  const arrange = {
    passes: 3,
    unbounded: false,
    plays: [play('drop', 0, 0, []), play('drop', 1, 4, []), play('drop@2', 2, 8, [{ pattern: 'acid', gen: 1, once: false, text: '~ a2' }, { pattern: 'kik', gen: 0, once: true, text: 'x x' }])],
    fires: [{ mutation: 0, every: 3, once: false, passes: [2], plays: [2] }, { mutation: 1, every: 3, once: true, passes: [2], plays: [2] }],
  };
  assert.equal(arrangeLabel(arrangePlay(arrange, 9), arrange).text, 'pass 3/3 · acid@1 · kik@0+once · ~3 fired · @3 fired');
  // the plays before it say nothing of it, and a program with no counted line has no `fires`
  assert.equal(arrangeLabel(arrangePlay(arrange, 5), arrange).text, 'pass 2/3');
  const plain = { ...arrange, fires: undefined };
  assert.equal(arrangeLabel(arrangePlay(plain, 9), plain).text, 'pass 3/3 · acid@1 · kik@0+once');
});

test('program-ld: the editor\'s program block is read from <beatscript-view data-editor>', () => {
  const doc = { '@context': ['https://beatscript.app/schema', 'https://schema.org'], '@type': ['Program', 'MusicComposition'], '@version': '1', '@id': 'z4EBG9jCtKY4ioQ3TEJCQQmTTJZjugJRihCNbBxNJrBaWr1adMi', name: 'night bus', license: 'https://creativecommons.org/publicdomain/zero/1.0/', licenseId: 'CC0-1.0', tempo: 128, key: 'am', text: 'tempo 128\nkey am\n', signature: '0xabc' };
  const p = parseProgramLd(JSON.stringify(doc));
  assert.deepEqual([p.cid, p.text, p.name, p.license, p.signature], [doc['@id'], doc.text, 'night bus', 'CC0-1.0', '0xabc']);
  assert.equal(p.licenseUri, 'https://creativecommons.org/publicdomain/zero/1.0/');
  // an older block with the id in license reads the same
  const old = parseProgramLd(JSON.stringify({ ...doc, license: 'CC-BY-4.0', licenseId: undefined }));
  assert.deepEqual([old.license, old.licenseUri], ['CC-BY-4.0', null]);
  // the server writes < > & as \u escapes inside the script: still the same JSON
  assert.equal(parseProgramLd(JSON.stringify({ ...doc, name: 'a</script>b' }).replace(/</g, '\\u003c')).name, 'a</script>b');
  for (const bad of ['nope', '[]', JSON.stringify({ ...doc, '@type': 'Thing' }), JSON.stringify({ ...doc, '@id': 'not a cid' }), JSON.stringify({ ...doc, text: '' })]) {
    assert.throws(() => parseProgramLd(bad), /program block/, bad);
  }
  // a BeatScript 2 block's @id is the program's page; the older page form and a dev server's origin read the same; the CID is bare
  const cid = doc['@id'];
  for (const id of [`https://beatscript.app/p/${cid}`, `https://beatscript.app/p/${cid}/`, `http://127.0.0.1:18097/p/${cid}`]) {
    assert.equal(parseProgramLd(JSON.stringify({ ...doc, '@id': id })).cid, cid, id);
  }
  for (const id of [`https://beatscript.app/c/${cid}`, `https://beatscript.app/p/${cid}/tree`, `https://beatscript.app/p/${cid}.jsonld`, `https://beatscript.app/p/not-a-cid`, `ftp://x/p/${cid}`, `https://beatscript.app/p/${cid}?x=1`, 7]) {
    assert.throws(() => parseProgramLd(JSON.stringify({ ...doc, '@id': id })), /no CID as its @id/, String(id));
  }
  const script = { textContent: JSON.stringify(doc) };
  const view = { querySelector: (q) => (q === 'script[type="application/ld+json"]' ? script : null) };
  assert.equal(readProgramView({ querySelector: (q) => (q === 'beatscript-view[data-editor]' ? view : null) }).cid, doc['@id']);
  assert.equal(readProgramView({ querySelector: () => null }), null);
  assert.equal(readProgramView({ querySelector: () => ({ querySelector: () => null }) }), null);
});

// ---- assist-model.js: the language service's pure side (positions, snippets, edits, markdown, outline) ---------------
const am = await J('assist-model.js');

test('assist: LSP positions over UTF-16, round trip, every kind of line break', () => {
  const t = 'ab\ncd\r\nef\rg 😀x';
  assert.deepEqual(am.lspPos(t, 4), { line: 1, character: 1 });
  assert.deepEqual(am.lspPos(t, 7), { line: 2, character: 0 });
  assert.deepEqual(am.lspPos(t, 10), { line: 3, character: 0 });
  // the emoji is two UTF-16 units: `x` is at character 4 of its line
  assert.deepEqual(am.lspPos(t, t.indexOf('x')), { line: 3, character: 4 });
  for (const at of [0, 1, 2, 3, 4, 5, 7, 8, 9, 10, 11, 12, t.indexOf('x'), t.length]) assert.equal(am.offsetOf(t, am.lspPos(t, at)), at, String(at));
  assert.equal(am.offsetOf(t, { line: 0, character: 99 }), 2, 'past the line end: the line end');
  assert.equal(am.offsetOf(t, { line: 9, character: 0 }), t.length);
});

test('assist: snippets expand to text and the first stop is selected', () => {
  assert.deepEqual(am.expandSnippet('e(${1:5}, ${2:8})'), { text: 'e(5, 8)', sel: [2, 3] });
  assert.deepEqual(am.expandSnippet('deck A: ${1|kick,snare|} $0'), { text: 'deck A: kick ', sel: [8, 12] });
  assert.deepEqual(am.expandSnippet('section ${1:name} ${2:16} bars {\n  $0\n}'), { text: 'section name 16 bars {\n  \n}', sel: [8, 12] });
  assert.deepEqual(am.expandSnippet('inst=$1'), { text: 'inst=', sel: [5, 5] });
  assert.deepEqual(am.expandSnippet('kick'), { text: 'kick', sel: [4, 4] });
});

test('assist: several edits are one replacement (one undo), in order', () => {
  const t = 'let riff = c2 ~\ndeck B: bass riff riff\n';
  const r = (l0, c0, l1, c1, newText) => ({ range: { start: { line: l0, character: c0 }, end: { line: l1, character: c1 } }, newText });
  const m = am.mergeEdits(t, [r(1, 18, 1, 22, '[c2 ~]'), r(0, 0, 0, 0, '# '), r(1, 13, 1, 17, '[c2 ~]')]);
  assert.equal(m.text, '# let riff = c2 ~\ndeck B: bass [c2 ~] [c2 ~]\n');
  assert.equal(t.slice(0, m.from) + m.insert + t.slice(m.to), m.text);
});

test('assist: hover markdown is escaped HTML with code', () => {
  const html = am.mdToHtml('```beatscript\nsection drop 16 bars\n```\n\n16 bars <b>, `x` & co');
  assert.equal(html, '<pre class="as-code">section drop 16 bars</pre><p>16 bars &lt;b&gt;, <code>x</code> &amp; co</p>');
});

test('assist: the outline flattens and filters', () => {
  const pos = (l) => ({ start: { line: l, character: 0 }, end: { line: l, character: 1 } });
  const tree = [{ name: 'intro', kind: 2, range: pos(3), selectionRange: pos(3), children: [{ name: 'kick', kind: 8, range: pos(4), selectionRange: pos(4) }] }, { name: 'riff', kind: 13, range: pos(1), selectionRange: pos(1) }];
  const rows = am.flattenSymbols(tree);
  assert.deepEqual(rows.map((r) => [r.name, r.depth, r.line]), [['intro', 0, 3], ['kick', 1, 4], ['riff', 0, 1]]);
  assert.deepEqual(am.filterRows(rows, 'ri').map((r) => r.name), ['riff']);
  assert.deepEqual(am.filterRows(rows, 'k').map((r) => r.name), ['kick']);
  assert.equal(am.offsetOfVcol('\tab', 0, 3), 2, 'a tab is two columns');
});

test('assist: the real module answers completion, hover and fixes (BeatscriptLs)', { skip: !realWasm || !facade.ls ? 'no built module with BeatscriptLs' : false }, () => {
  const ls = facade.ls();
  const text = 'tempo 120\nsection intro 8 bars {\n  deck A: kcik x ~ x ~\n}\narrange \n';
  const diags = JSON.parse(ls.open('main', text));
  assert.ok(Array.isArray(diags));
  const at = (l, c) => JSON.stringify({ textDocument: { uri: 'main' }, position: { line: l, character: c } });
  const comp = JSON.parse(ls.request('textDocument/completion', at(4, 8)));
  assert.equal(comp.items[0].label, 'intro', 'arrange offers the sections');
  const hov = JSON.parse(ls.request('textDocument/hover', at(1, 10)));
  assert.match(hov.contents.value, /section intro 8 bars/);
  JSON.parse(ls.check('main'));
  const acts = JSON.parse(ls.request('codeAction', '{}'));
  assert.ok(acts.error, 'an unknown method is an error, not a throw');
  const fix = JSON.parse(ls.request('textDocument/codeAction', JSON.stringify({ textDocument: { uri: 'main' }, range: { start: { line: 2, character: 10 }, end: { line: 2, character: 10 } }, context: { diagnostics: [] } })));
  assert.equal(fix[0].title, '`kcik` -> `kick`');
});

// ---- expansion-model.js: a reference's expansion shown or hidden, every one's, copied, ejected (assist.js draws it) -------
const xm = await J('expansion-model.js');

const CID1 = 'z4EBqPNxZm8nYzR3TK8kpSA1wW3a7cNquHRvjvF5Kq9pR9DU';
const rng = (l0, c0, l1, c1) => ({ start: { line: l0, character: c0 }, end: { line: l1, character: c1 } });
const xref = (o = {}) => ({
  range: rng(3, 10, 3, 53), replaced: rng(3, 0, 3, 53), kind: 'gen', half: 'engine', call: 'gen@2 techno seed=42 section=drop part=bass',
  resolved: CID1, generator: 'seeded@2', fitted: ['key', 'bpm'], place: 'let', name: 'bed', lines: 3,
  text: 'let bed_1 = a1 ~ ~ ~ c2 ~ ~ ~\nlet bed_2 = bed_1 inst=reese\nlet bed = bed_2', from: `# from: gen@2 techno seed=42 section=drop part=bass -> ${CID1}`, ...o,
});

test('expansion: the shown set is keyed by kind, call, place and name, so an edit that moves a reference keeps it shown', () => {
  const shown = new Set();
  const r = xref();
  assert.equal(xm.toggleOne(shown, r), true);
  assert.ok(shown.has(xm.refKey(xref({ range: rng(9, 10, 9, 53) }))), 'moved by an edit: the same reference');
  assert.ok(!shown.has(xm.refKey(xref({ name: 'pad' }))), 'another let: another reference');
  assert.ok(!shown.has(xm.refKey(xref({ call: 'gen@2 techno seed=43 section=drop part=bass' }))));
  assert.equal(xm.refKey(xref({ name: null })), xm.refKey(xref({ name: '' })));
  assert.equal(xm.toggleOne(shown, r), false);
  assert.equal(shown.size, 0);
});

test('expansion: every reference is shown, or all are hidden when any is', () => {
  const a = xref();
  const b = xref({ kind: 'seed', call: 'seed(trance, 42)[17..20]', place: 'part', name: 'arp' });
  const shown = new Set();
  assert.equal(xm.toggleAll(shown, [a, b]), true);
  assert.deepEqual([...shown], [xm.refKey(a), xm.refKey(b)]);
  xm.toggleOne(shown, a);
  assert.equal(xm.toggleAll(shown, [a, b]), false, 'one still shown: hide them all');
  assert.equal(shown.size, 0);
  shown.add('stale|key||');
  assert.equal(xm.toggleAll(shown, [a, b]), true, 'a key of a reference that is gone does not count as shown');
  assert.equal(xm.toggleAll(new Set(), []), false);
});

test('expansion: notes go at the end of the line a reference ends on, grouped by line, a lens only for a hidden one', () => {
  const text = 'tempo 128\nkey c\nsection groove 4 bars {\n  deck A: kick x x x x\n        | bass gen@2 techno seed=42 inst=reese\n  deck B: arp seed(trance, 42)[17..20] | pad seed(trance, 42).harmony\n}\n';
  const gen = xref({ range: rng(4, 15, 4, 42), place: 'part', name: 'bass' });
  const arp = xref({ kind: 'seed', call: 'seed(trance, 42)[17..20]', range: rng(5, 14, 5, 38), place: 'part', name: 'arp' });
  const pad = xref({ kind: 'seed', call: 'seed(trance, 42).harmony', range: rng(5, 45, 5, 69), place: 'part', name: 'pad' });
  const shown = new Set([xm.refKey(pad), xm.refKey(gen)]);
  const g = xm.decorations(text, [gen, arp, pad], shown);
  assert.deepEqual(g.map((x) => [x.line, x.end, x.items.map((i) => i.ref.name)]), [[4, text.indexOf('\n  deck B'), ['bass']], [5, text.indexOf('\n}'), ['pad']]]);
  // the caret on arp (hidden): its lens joins pad's line, in text order; on gen (shown): no lens
  const withLens = xm.decorations(text, [gen, arp, pad], shown, arp);
  assert.deepEqual(withLens[1].items.map((i) => [i.ref.name, i.lens]), [['arp', true], ['pad', false]]);
  assert.equal(xm.decorations(text, [gen, arp, pad], shown, gen).flatMap((x) => x.items).filter((i) => i.lens).length, 0);
  assert.deepEqual(xm.decorations(text, [], new Set(), arp).map((x) => x.line), [5], 'a lens with nothing shown');
});

test('expansion: the note says the first line, how many more and the CID, and is cut to fit', () => {
  const r = xref();
  assert.equal(xm.label(r), `⇒ let bed_1 = a1 ~ ~ ~ c2 ~ ~ ~  … 2 more lines  [z…Kq9pR9DU]`);
  assert.equal(xm.label(xref({ text: 'let bed = a1 ~', resolved: null })), '⇒ let bed = a1 ~', 'one line, no CID: just the line');
  assert.equal(xm.label(xref({ text: 'a\nb' })), '⇒ a  … 1 more line  [z…Kq9pR9DU]');
  const narrow = xm.label(r, 44);
  assert.equal([...narrow].length, 44);
  assert.equal(narrow, '⇒ let bed_1 =…  … 2 more lines  [z…Kq9pR9DU]', 'the first line is cut first');
  assert.equal(xm.label(r, 24), '⇒ 3 lines  [z…Kq9pR9DU]');
  assert.equal(xm.label(r, 12), '⇒ 3 lines');
  assert.equal(xm.label(r, 3), '⇒');
  assert.ok([...xm.label(xref({ text: 'x'.repeat(200) }))].length < 90, 'a long first line is cut at 72');
  assert.equal(xm.lensLabel(), '⇒ show expansion');
  assert.equal(xm.lensLabel(5), '⇒');
  assert.equal(xm.shortCid(CID1), 'z…Kq9pR9DU');
  assert.equal(xm.shortCid('zShort'), 'zShort');
  assert.equal(xm.shortCall(`${CID1}.drop.bass`), 'z…Kq9pR9DU.drop.bass');
  assert.equal(xm.shortCall('gen@2 techno seed=42'), 'gen@2 techno seed=42');
});

test('expansion: the hover is cut short with a count, the whole has everything, copy is what eject writes', () => {
  const long = xref({ text: Array.from({ length: 40 }, (_, i) => `let l${i} = c2 ~`).join('\n') });
  const md = xm.hoverMarkdown(long);
  assert.ok(md.startsWith(`\`${long.call}\` → \`${CID1}\` (gen, engine)`), md);
  assert.ok(md.includes(`\`\`\`\n${long.from}\nlet l0 = c2 ~\n`), md);
  assert.ok(md.includes('let l10 = c2 ~') && !md.includes('let l11 '), 'the from line and 11 more: 12 lines');
  assert.ok(md.includes('… 29 more lines (41 in all): click it to see the whole'), md);
  const short = xm.hoverMarkdown(xref());
  assert.ok(!short.includes('more line'), short);
  assert.ok(short.includes('Alt+E'));
  const whole = xm.wholeMarkdown(long);
  assert.ok(whole.includes('let l39 = c2 ~') && whole.includes(long.from));
  assert.equal(xm.copyText(xref()), `${xref().from}\n${xref().text}\n`);
  assert.deepEqual(xm.truncate('a\nbb\nccc', 9, 4), { text: 'a\nbb', left: 1, total: 3 });
  assert.deepEqual(xm.truncate('x'.repeat(50), 9, 4), { text: 'x'.repeat(50), left: 0, total: 1 }, 'one line at least');
  // the hover markdown is safe html (the expansion is text, never markup)
  assert.ok(!am.mdToHtml(xm.hoverMarkdown(xref({ text: '<img src=x onerror=alert(1)>' }))).includes('<img'));
  assert.equal(xm.spoken(xref()), 'Expansion of gen@2 techno seed=42 section=drop part=bass shown: let bed_1 = a1 ~ ~ ~ c2 ~ ~ ~, and 2 more lines.');
});

test('expansion: the service\'s commands route as the VS Code extension routes them (show/hide and copy the page\'s, eject the service\'s)', () => {
  const caret = { uri: 'main', position: { line: 3, character: 12 } };
  const lens = { uri: 'main', position: { line: 1, character: 4 }, length: 99 };
  assert.deepEqual(xm.route({ command: xm.TOGGLE, arguments: [lens] }, caret), { run: 'toggle', at: lens });
  assert.deepEqual(xm.route({ command: xm.COPY, arguments: [] }, caret), { run: 'copy', at: caret }, 'no argument: the caret');
  assert.deepEqual(xm.route({ command: xm.EJECT }, caret), { run: 'eject', at: caret });
  assert.deepEqual(xm.route({ command: 'beatscript.nope', arguments: [lens] }, caret), { run: null, at: null });
  assert.deepEqual(xm.route(null, caret), { run: null, at: null });
  assert.deepEqual([xm.TOGGLE, xm.COPY, xm.EJECT], ['beatscript.expand.toggle', 'beatscript.expand.copy', 'beatscript.eject'], 'the service\'s executeCommandProvider.commands (crates/beatscriptls/src/refs.rs COMMANDS)');
});

test('expansion: Alt+E is left to type in a quoted phrase or a comment (Option+E is é, € or ę on a Mac)', () => {
  const at = (t, needle, k = 0) => xm.inPhraseOrComment(t, t.indexOf(needle) + k);
  const t = 'tempo 120\nlet bed = gen@2 techno seed=42 section=drop part=bass  # the café bed\narrange from template(deep-house, "the café is open")\ndeck A: bass c#4 ~ | lead f#3\n';
  assert.equal(at(t, 'gen@2', 2), false, 'on the call');
  assert.equal(at(t, 'café bed', 2), true, 'in the trailing comment');
  assert.equal(at(t, 'café is', 2), true, 'in the template\'s quoted words');
  assert.equal(at(t, 'deep-house'), false, 'in the template call, outside its words');
  assert.equal(at(t, '")', 2), false, 'after the closing quote');
  assert.equal(at(t, '~ | lead'), false, 'a sharp in a note is not a comment');
  assert.equal(xm.inPhraseOrComment('# a whole comment line', 5), true);
  assert.equal(xm.inPhraseOrComment('a\r# old-style line end', 4), true, 'a lone \\r ends a line too');
});

test('expansion: the length a command carries is the UTF-8 length the service compares; a problem\'s range holds the caret', () => {
  assert.equal(xm.utf8Length('abc'), 3);
  assert.equal(xm.utf8Length('# é𝄞\n'), 2 + 2 + 4 + 1, 'é is two bytes, 𝄞 four (and two UTF-16 units)');
  const r = rng(3, 10, 3, 20);
  assert.ok(xm.rangeHolds(r, { line: 3, character: 10 }) && xm.rangeHolds(r, { line: 3, character: 20 }) && xm.rangeHolds(r, { line: 3, character: 15 }));
  assert.ok(!xm.rangeHolds(r, { line: 3, character: 9 }) && !xm.rangeHolds(r, { line: 3, character: 21 }) && !xm.rangeHolds(r, { line: 4, character: 0 }));
  assert.ok(xm.rangeHolds(rng(1, 5, 3, 2), { line: 2, character: 99 }), 'a line between the ends');
  const said = xm.spokenOpen(xref(), xm.popupRows(xref(), new Set()));
  assert.equal(said, 'The whole expansion of gen@2 techno seed=42 section=drop part=bass is open, 3 lines, first: let bed_1 = a1 ~ ~ ~ c2 ~ ~ ~. Up and Down pick show, copy, eject; Enter runs it; Escape closes it.');
});

test('expansion: the Alt+Enter rows and the popup rows follow what is shown', () => {
  const a = xref();
  const b = xref({ kind: 'stored', call: `${CID1}.drop.bass`, place: 'let', name: 'riff' });
  const shown = new Set();
  assert.deepEqual(xm.referenceRows(b, shown, [a, b]).map((r) => [r.id, r.label, r.detail]), [
    ['toggle', 'Show the expansion of `z…Kq9pR9DU.drop.bass`', 'Alt+E'],
    ['all', 'Show every reference\'s expansion', 'Alt+Shift+E'],
    ['open', 'Open the whole expansion of `z…Kq9pR9DU.drop.bass`', '3 lines'],
  ]);
  xm.toggleOne(shown, a);
  assert.deepEqual(xm.referenceRows(b, shown, [a, b]).map((r) => r.label.split(' ')[0]), ['Show', 'Hide', 'Open'], 'another one is shown: hide every one');
  assert.deepEqual(xm.referenceRows(a, shown, [a]).map((r) => r.id), ['toggle', 'open'], 'one reference: no "every"');
  assert.equal(xm.referenceRows(a, shown, [a])[0].label, `Hide the expansion of \`${a.call}\``);
  assert.deepEqual(xm.popupRows(a, shown).map((r) => r.id), ['toggle', 'copy', 'eject']);
  assert.equal(xm.popupRows(a, shown)[0].label, 'Hide the expansion');
  assert.equal(xm.popupRows(b, shown)[0].label, 'Show the expansion');
  assert.equal(xm.popupRows(b, shown)[2].label, 'Eject `z…Kq9pR9DU.drop.bass` into local text');
});

test('expansion: the real module answers beatscript/expand, and eject by command and by refactor write the same proved edit (BeatscriptLs)', { skip: !realWasm || !facade.ls ? 'no built module with BeatscriptLs' : false }, () => {
  const ls = facade.ls();
  // a comment whose characters count differently in UTF-8 and UTF-16 before the reference: the positions are UTF-16 (JS offsets)
  const text = '# é𝄞 a bed\ntempo 128\nkey c\nlet bed = gen@2 techno seed=42 section=drop part=bass\nsection groove 4 bars {\n  deck A: kick x x x x | bass bed\n}\narrange groove groove\n';
  ls.open('main', text);
  const req = (m, p) => JSON.parse(ls.request(m, JSON.stringify({ textDocument: { uri: 'main' }, ...p })));
  const refs = req('beatscript/expand', {}).references;
  assert.equal(refs.length, 1);
  const r = refs[0];
  assert.equal(r.kind, 'gen');
  assert.equal(am.offsetOf(text, r.range.start), text.indexOf('gen@2'));
  assert.equal(am.offsetOf(text, r.range.end), text.indexOf('\nsection'));
  const shown = new Set();
  xm.toggleOne(shown, r);
  assert.deepEqual(xm.decorations(text, refs, shown).map((g) => [g.line, g.end]), [[3, text.indexOf('\nsection')]]);
  assert.match(xm.label(r), /^⇒ let bed_1 = .*\[z…[1-9A-HJ-NP-Za-km-z]{8}\]$/);
  // the caret on the let's name: the same reference (its statement holds the caret)
  const at = req('beatscript/expand', { position: am.lspPos(text, text.indexOf('bed =')) }).references[0];
  assert.equal(xm.refKey(at), xm.refKey(r));
  assert.deepEqual(req('beatscript/expand', { position: am.lspPos(text, text.indexOf('kick')) }).references, [], 'nothing at a plain part');
  // copying, as the page does it out of beatscript/expand, is the service's copy command's text
  const copied = req('workspace/executeCommand', { command: xm.COPY, arguments: [{ uri: 'main', position: r.range.start }] });
  assert.equal(xm.copyText(r), `${copied.text}\n`);
  // eject as the note's popup does it (the command, the service proves it) and as Alt+Enter does (the refactor, resolved)
  // the length the page sends is the one the service compares (UTF-8 bytes, not JS's UTF-16 length): one off is refused
  const stale = req('workspace/executeCommand', { command: xm.EJECT, arguments: [{ uri: 'main', position: r.range.start, length: text.length }] });
  assert.match(stale.error.message, /changed since/, 'the text\'s UTF-16 length is not its byte length here (é𝄞)');
  const ej = req('workspace/executeCommand', { command: xm.EJECT, arguments: [{ uri: 'main', position: r.range.start, length: xm.utf8Length(text) }] });
  const out = am.mergeEdits(text, ej.edit.changes.main).text;
  assert.ok(out.includes(r.from) && out.includes(r.text) && !out.includes('= gen@2'), out);
  const acts = req('textDocument/codeAction', { range: { start: r.range.start, end: r.range.start }, context: { diagnostics: [] } });
  const copyAct = acts.find((a) => a.command && a.command.command === xm.COPY);
  assert.equal(xm.route(copyAct.command, null).run, 'copy', 'the copy action is the page\'s to carry out');
  const eject = acts.find((a) => a.data && a.data.refactor === 'eject');
  const resolved = JSON.parse(ls.request('codeAction/resolve', JSON.stringify(eject)));
  assert.equal(am.mergeEdits(text, resolved.edit.changes.main).text, out);
  // off a reference eject is refused with the reason; after the eject there is nothing left to expand
  const off = req('workspace/executeCommand', { command: xm.EJECT, arguments: [{ uri: 'main', position: am.lspPos(text, text.indexOf('kick')) }] });
  assert.match(off.error.message, /no reference here/);
  ls.change('main', out);
  assert.deepEqual(req('beatscript/expand', {}).references, []);
});

// ---- the radio peek's "show expanded": every reference ejected by the service, its # from lines kept --------------------
test('peek: ejectAll ejects every reference through the service\'s own eject, one at a time, and stops when none is left', () => {
  // a stand-in service: two references; each eject writes `# from: ...` and the expansion in place of the reference's line
  const calls = [];
  const fake = (refsOf) => ({
    doc: '',
    open(uri, t) { calls.push(['open', uri]); this.doc = t; },
    close(uri) { calls.push(['close', uri]); },
    request(method, json) {
      const p = JSON.parse(json);
      calls.push([method, p.command || '']);
      const refs = refsOf(this.doc);
      if (method === 'beatscript/expand') return JSON.stringify({ references: refs, errors: [] });
      const at = p.arguments[0];
      assert.equal(at.length, new TextEncoder().encode(this.doc).length, 'the eject says which text it was made for');
      const r = refs.find((x) => x.range.start.line === at.position.line);
      return JSON.stringify({ edit: { changes: { [at.uri]: [{ range: r.replaced, newText: `${r.from}\n${r.text}` }] } } });
    },
  });
  const short = '#! name: t\ntempo 120\nlet a = gen@2 techno seed=1\nlet b = gen@2 house seed=2\n';
  const refsOf = (doc) => doc.split('\n').flatMap((line, i) => {
    const m = line.match(/^let (\w) = (gen@2 \w+ seed=\d)$/);
    return m ? [{ range: rng(i, 8, i, line.length), replaced: rng(i, 0, i, line.length), kind: 'gen', call: m[2], from: `# from: ${m[2]} -> zX`, text: `let ${m[1]} = x ~ ~ ~` }] : [];
  });
  const r = xm.ejectAll(short, fake(refsOf));
  assert.equal(r.ok, true, r.error);
  assert.deepEqual(r.ejected, ['gen@2 techno seed=1', 'gen@2 house seed=2']);
  assert.equal(r.text, '#! name: t\ntempo 120\n# from: gen@2 techno seed=1 -> zX\nlet a = x ~ ~ ~\n# from: gen@2 house seed=2 -> zX\nlet b = x ~ ~ ~\n');
  assert.deepEqual(calls.filter((c) => c[0] === 'workspace/executeCommand').map((c) => c[1]), [xm.EJECT, xm.EJECT], 'the editor\'s eject command, once per reference');
  assert.deepEqual(calls.at(-1), ['close', 'peek']);
  // a text with no references: nothing to write out
  const none = xm.ejectAll('tempo 120\n', fake(() => []));
  assert.deepEqual(none, { ok: true, text: 'tempo 120\n', ejected: [] });
  // no service, a refused eject, a reference problem, a runaway: said, never thrown
  assert.equal(xm.ejectAll(short, null).ok, false);
  const refusing = { open() {}, close() {}, request: (m) => JSON.stringify(m === 'beatscript/expand' ? { references: refsOf(short) } : { error: { message: 'stale' } }) };
  const no = xm.ejectAll(short, refusing);
  assert.equal(no.ok, false);
  assert.match(no.error, /was not ejected: stale/);
  assert.equal(no.text, short);
  const broken = { open() {}, close() {}, request: () => JSON.stringify({ references: [], errors: [{ message: 'no such generator gen@9\nmore' }] }) };
  assert.deepEqual(xm.ejectAll(short, broken), { ok: false, error: 'no such generator gen@9', text: short, ejected: [] });
  const loop = { open() {}, close() {}, request: (m) => JSON.stringify(m === 'beatscript/expand' ? { references: refsOf(short) } : { edit: { changes: { peek: [{ range: rng(0, 0, 0, 0), newText: '' }] } } }) };
  assert.match(xm.ejectAll(short, loop, { max: 3 }).error, /stopped after 3/);
});

test('peek: the "show expanded" button says what it does, and waits while the written-out text has the listener\'s edits', () => {
  assert.deepEqual(xm.expandButton({ available: true }).label, 'show expanded');
  assert.equal(xm.expandButton({ available: true }).pressed, false);
  assert.equal(xm.expandButton({ available: true, expanded: true }).label, 'show short');
  assert.equal(xm.expandButton({ available: true, expanded: true }).pressed, true);
  assert.equal(xm.expandButton({ available: true, expanded: true }).disabled, false);
  assert.equal(xm.expandButton({ available: true, expanded: true, changed: true }).disabled, true);
  assert.match(xm.expandButton({ available: true, expanded: true, changed: true }).title, /apply or keep/);
  assert.equal(xm.expandButton({ available: false }).disabled, true);
});

test('peek: on the real module, a station track written out has no references left, keeps its # from lines and checks', { skip: !realWasm }, () => {
  const sm = { DEFAULT: `#! name: techno radio\n#! license: CC0-1.0\ntempo 128\nkey am\nstation {\n  from gen@2 techno seed=42\n  next seed=~\n  forms seeded passacaglia rondo fugue\n}\n` };
  const ans = JSON.parse(realMod.beatscript_station(JSON.stringify({ station: sm.DEFAULT, n: 0, count: 3 })));
  assert.equal(ans.ok, true, ans.error);
  const ls = new realMod.BeatscriptLs();
  for (const t of ans.tracks) {
    const r = xm.ejectAll(t.text, ls);
    assert.equal(r.ok, true, `track ${t.n}: ${r.error}`);
    assert.ok(r.ejected.length >= 1, `track ${t.n} has a reference`);
    for (const call of r.ejected) assert.ok(r.text.includes(`# from: ${call} -> z`), `track ${t.n}: the # from line of ${call} stays`);
    assert.ok(!/^arrange from (gen@|template\()/m.test(r.text), `track ${t.n}: no reference left`);
    assert.ok(r.text.startsWith(t.text.split('\n')[0]), 'the #! station line stays first');
    const c = JSON.parse(realMod.beatscript_check(r.text));
    assert.equal(c.ok, true, `track ${t.n} written out checks: ${JSON.stringify(c.diagnostics || c.errors || '').slice(0, 300)}`);
    assert.deepEqual(xm.ejectAll(r.text, ls).ejected, [], 'written out once is written out');
  }
});

// ---- scrub-model.js: number and range scrubbing (the pure side of scrub.js) ------------------------------------------
const sc = await J('scrub-model.js');

const info = (o) => ({ kind: 'number', label: 'n', value: 0, min: null, max: null, step: 1, decimals: 0, unit: '', integer: false, scale: 'linear', exact: true, range: { start: { line: 0, character: 0 }, end: { line: 0, character: 1 } }, ...o });

test('scrub: spell is the canonical number (no exponent, no -0, no trailing zeros)', () => {
  assert.equal(sc.spell(126, 0), '126');
  assert.equal(sc.spell(0.30000000000000004, 2), '0.3');
  assert.equal(sc.spell(-0.001, 2), '0');
  assert.equal(sc.spell(0.25, 2), '0.25');
  assert.equal(sc.spell(4294967295, 0), '4294967295');
  assert.equal(sc.spell(-1, 0), '-1');
});

test('scrub: values are held to the limits, whole for an integer, a cutoff moves by a ratio', () => {
  const tempo = info({ kind: 'tempo', value: 299, min: 40, max: 300, step: 1 });
  assert.equal(sc.stepValue(tempo, 299, 5), 300);
  assert.equal(sc.stepValue(tempo, 41, -10), 40);
  const vel = info({ kind: 'vel', min: 1, max: 127, integer: true });
  assert.equal(sc.clampValue(vel, 12.6), 13);
  const lvl = info({ kind: 'level', min: 0, max: 1, step: 0.01, decimals: 2 });
  assert.equal(sc.stepValue(lvl, 0.8, 3), 0.83);
  assert.equal(sc.stepValue(lvl, 0.99, 5), 1);
  const lp = info({ kind: 'cutoff-lp', min: 60, max: 20000, step: 1, integer: true, scale: 'log' });
  assert.equal(sc.stepValue(lp, 2000, 12), 4000, 'twelve steps an octave');
  assert.equal(sc.stepValue(lp, 2000, -12), 1000);
  assert.equal(sc.stepValue(lp, 19000, 12), 20000);
  assert.equal(sc.stepValue(lp, 60, -1), 60);
  assert.equal(sc.dragSteps(19), 3);
  assert.equal(sc.dragSteps(-13), -2);
  assert.equal(sc.dragSteps(13, { coarse: true }), 20);
  assert.equal(sc.wheelSteps(-100), 1);
  assert.equal(sc.wheelSteps(3, { coarse: true }), -10);
});

test('scrub: a drag changes only its literal, counted from where it started', () => {
  const text = 'tempo 124\ndeck A: kick x\n';
  const s = new sc.Scrub(text, info({ kind: 'tempo', value: 124, min: 40, max: 300, range: { start: { line: 0, character: 6 }, end: { line: 0, character: 9 } } }));
  s.move(2);
  s.move(5); // from the start, not from 126
  const r = s.result();
  assert.equal(r.text, 'tempo 129\ndeck A: kick x\n');
  assert.deepEqual(r.edit, { from: 6, to: 9, text: '129' });
  assert.deepEqual(r.caret, [6, 9]);
  assert.match(s.say(), /^n 129/);
  s.move(0);
  assert.equal(s.changed, false);
  s.move(-200);
  assert.equal(s.result().text, 'tempo 40\ndeck A: kick x\n', 'held at the minimum');
  // relative moves (keys, wheel) go on from the current value
  const k = new sc.Scrub(text, info({ value: 124, min: 40, max: 300, range: { start: { line: 0, character: 6 }, end: { line: 0, character: 9 } } }));
  k.move(1, { relative: true });
  k.move(1, { relative: true });
  assert.equal(k.result().text.slice(0, 9), 'tempo 126');
});

test('scrub: the ends of a range never cross; a ramp keeps its direction; the span keeps its width', () => {
  const text = 'deck A: kick x vel=90..110\n';
  const span = { op: '..', role: 'start', ordered: true, start: { start: { line: 0, character: 19 }, end: { line: 0, character: 21 } }, end: { start: { line: 0, character: 23 }, end: { line: 0, character: 26 } }, startValue: 90, endValue: 110 };
  const vel = info({ kind: 'vel', value: 90, min: 1, max: 127, integer: true, range: span.start, span });
  const s = new sc.Scrub(text, vel);
  s.move(50);
  assert.equal(s.result().text, 'deck A: kick x vel=110..110\n', 'the low end stops at the high end');
  s.move(-100);
  assert.equal(s.result().text, 'deck A: kick x vel=1..110\n');
  // the high end of the same range
  const hi = new sc.Scrub(text, { ...vel, value: 110, range: span.end, span: { ...span, role: 'end' } });
  hi.move(-40);
  assert.equal(hi.result().text, 'deck A: kick x vel=90..90\n');
  assert.deepEqual(hi.result().caret, [23, 25]);
  // the span moves both, and stops at the limit with its width kept
  const both = new sc.Scrub(text, vel);
  both.setEnds(120, 140, 'span');
  assert.equal(both.result().text, 'deck A: kick x vel=107..127\n');
  assert.match(both.say(), /107 to 127/);
  // a ramp written downward stays downward
  const rt = 'master: filter lp 8000 -> 2000 over 8 bars\n';
  const rs = { op: '->', role: 'start', ordered: false, start: { start: { line: 0, character: 18 }, end: { line: 0, character: 22 } }, end: { start: { line: 0, character: 26 }, end: { line: 0, character: 30 } }, startValue: 8000, endValue: 2000 };
  const ramp = new sc.Scrub(rt, info({ kind: 'cutoff-lp', value: 8000, min: 60, max: 20000, integer: true, scale: 'log', range: rs.start, span: rs }));
  ramp.move(-48);
  assert.equal(ramp.result().text, 'master: filter lp 2000 -> 2000 over 8 bars\n');
});

test('scrub: a note or a numeral moves through its choices', () => {
  const text = 'deck B: melody c4 ~\n';
  const n = info({ kind: 'note', value: 2, choices: ['a3', 'b3', 'c4', 'd4'], index: 2, range: { start: { line: 0, character: 15 }, end: { line: 0, character: 17 } } });
  const s = new sc.Scrub(text, n);
  s.move(1);
  assert.equal(s.result().text, 'deck B: melody d4 ~\n');
  s.move(9);
  assert.equal(s.result().text, 'deck B: melody d4 ~\n', 'held to the list');
  s.move(-2);
  assert.equal(s.say(), 'n a3');
});

test('scrub: a refused value is not kept, unless the program was refused before for no more reasons', () => {
  assert.equal(sc.acceptable({ ok: true }, null), true);
  assert.equal(sc.acceptable({ ok: false, errors: 1 }, { ok: true }), false);
  assert.equal(sc.acceptable({ ok: false, errors: 1 }, { ok: false, errors: 1 }), true);
  assert.equal(sc.acceptable({ ok: false, errors: 2 }, { ok: false, errors: 1 }), false);
  assert.equal(sc.acceptable(null, null), false);
  assert.equal(sc.firstHint({ diagnostics: [{ severity: 'warning', message: 'w' }, { severity: 'error', message: 'tempo is 40 to 300', help: 'tempo 126' }] }), 'tempo is 40 to 300 (tempo 126)');
});

test('scrub: the throttle calls at once, then at most once an interval with the newest value, and stretches for a slow call', () => {
  let t = 0;
  const timers = [];
  const got = [];
  const th = new sc.Throttle((v) => { got.push(v); t += v === 'slow' ? 400 : 0; }, 250, { now: () => t, setTimer: (f, ms) => { timers.push({ f, at: t + ms }); return timers.length; }, clearTimer: () => {} });
  th.call('a');
  th.call('b');
  th.call('c');
  assert.deepEqual(got, ['a'], 'the first at once');
  t = 250;
  timers.shift().f();
  assert.deepEqual(got, ['a', 'c'], 'the newest after the interval');
  t = 600;
  th.call('slow');
  assert.equal(th.ms, 800, 'twice what the slow call took');
  th.call('d');
  th.flush();
  assert.deepEqual(got, ['a', 'c', 'slow', 'd'], 'flush delivers the last');
  th.call('e');
  th.cancel();
  assert.deepEqual(got.at(-1), 'd');
});

test('scrub: the real module says what each literal is (beatscript/numberAt), and a scrub of each keeps the program checkable', { skip: !realWasm || !facade.ls ? 'no built module with BeatscriptLs' : false }, () => {
  const ls = facade.ls();
  const text = 'tempo 124\nswing 0.1\nkey am\ndeck A: kick e(5, 8, 2) vel=90..110 | hihat x*8?0.7 len=2\ndeck B: bass 1 ~ 3 5 oct=2 | melody c4 e4 g4 ~ | harmony i VI III VII\nat bar 16: master: filter lp 2000 -> 8000 over 8 bars\nmaster: delay 0.3\n';
  assert.ok(facade.check(text).ok);
  ls.open('main', text);
  const q = (at) => JSON.parse(ls.request('beatscript/numberAt', JSON.stringify({ textDocument: { uri: 'main' }, position: am.lspPos(text, at) })));
  const tempo = q(text.indexOf('124'));
  assert.equal(tempo.kind, 'tempo');
  assert.deepEqual([tempo.min, tempo.max, tempo.unit, tempo.integer], [40, 300, 'bpm', false]);
  const vel = q(text.indexOf('90..'));
  assert.equal(vel.span.op, '..');
  assert.equal(vel.span.endValue, 110);
  const note = q(text.indexOf('c4'));
  assert.equal(note.choices[note.index], 'c4');
  assert.equal(q(text.indexOf('deck A')), null);
  // every literal one step each way: only it changes, and the program still checks
  let n = 0;
  for (let at = 0; at < text.length; at++) {
    const i = q(at);
    if (!i) continue;
    const [from] = sc.rangeOffsets(text, i.range);
    if (from !== at) continue;
    for (const d of [-1, 1]) {
      const s = new sc.Scrub(text, i);
      s.move(d);
      const r = s.result();
      if (r.text === text) continue;
      assert.equal(r.text.slice(0, r.edit.from), text.slice(0, r.edit.from));
      assert.equal(r.text.slice(r.edit.from + r.edit.text.length), text.slice(r.edit.to));
      const rep = facade.check(r.text);
      assert.ok(rep.ok, `${i.kind} ${i.text} -> ${r.edit.text}: ${JSON.stringify(rep.diagnostics)}`);
      n++;
    }
  }
  assert.ok(n >= 30, String(n));
});

test('mixer: the engine\'s Dj.mixer() JSON is reported while the engine plays, null otherwise', () => {
  const json = '{"crossfader":0,"master":1,"decks":{"A":{"volume":0.8,"mute":false},"B":{"volume":0.8,"crossfade_gain":0}}}';
  const m = parseMixer(json);
  assert.equal(m.crossfader, 0);
  assert.equal(m.decks.B.crossfade_gain, 0);
  assert.equal(parseMixer(''), null);
  assert.equal(parseMixer('not json'), null);
  assert.equal(parseMixer('[1,2]'), null);
  assert.equal(parseMixer('{"crossfader":0}'), null, 'no decks: not a mixer');
  assert.equal(reportedMixer('engine', m), m);
  assert.equal(reportedMixer('stream', m), null, 'a stream has no mixer');
  assert.equal(reportedMixer('engine', null), null, 'an older wasm: null');
});

// ---------------------------------------------------------------------------------------------------------------
// the share dialog's rights line: one line, and the link to /authorship (the one text, beatscript-serve)
// ---------------------------------------------------------------------------------------------------------------

test('the share dialog says one line on rights and links /authorship', () => {
  assert.equal(AUTHORSHIP_PATH, '/authorship');
  assert.equal(SHARE_RIGHTS.href, '/authorship');
  // the approved text's first sentence (docs/AUTHORSHIP.md), not the whole of it
  assert.equal(SHARE_RIGHTS.text, 'Programs here are CC0: anyone can use them for anything.');
  assert.ok(SHARE_RIGHTS.link.length > 0 && !SHARE_RIGHTS.text.includes('\n'));
  const panels = fs.readFileSync(path.join(web, 'js', 'panels.js'), 'utf8');
  const share = panels.slice(panels.indexOf('  share() {'), panels.indexOf('  open() {'));
  assert.match(share, /SHARE_RIGHTS\.href/, 'the share dialog does not link /authorship');
  for (const page of ['index.html', 'privacy/index.html', 'delete-account/index.html']) {
    assert.match(fs.readFileSync(path.join(web, page), 'utf8'), /<a href="\/authorship">/, `${page} has no footer link to /authorship`);
  }
});

// ---------------------------------------------------------------------------------------------------------------
// the name is BeatScript: no page says "btw" where a person reads it (product imperative BeatScript #11). Code is
// exempt (`#! btw 1`, `.beatscript`, `btw_` tokens, data-beatscript, css/beatscript.css, btw.example.org): only prose, titles and meta.
// beatscript-serve's own pages have the same check (crates/beatscript-serve/src/docs.rs).
// ---------------------------------------------------------------------------------------------------------------

// a following '.' joins only a host or a file name (btw.example.org, beatscript.css), not a sentence's end
const STANDALONE_BTW = /(?<![A-Za-z0-9_./:#$`'-])btw(?![A-Za-z0-9_/:`'-]|\.[A-Za-z0-9])/gi;

/** What a person reads on a page: its title, its meta descriptions and its text, without code, scripts or styles. */
export function visibleText(html) {
  const meta = [...html.matchAll(/<meta\s+(?:name|property)="(?:description|og:title|og:description|twitter:title|twitter:description)"\s+content="([^"]*)"/gi)].map((m) => m[1]);
  const body = html
    .replace(/<!--[\s\S]*?-->/g, ' ')
    .replace(/<(script|style|pre|code|kbd|samp)\b[\s\S]*?<\/\1>/gi, ' ')
    .replace(/<[^>]+>/g, ' ')
    .replace(/&nbsp;/g, ' ').replace(/&amp;/g, '&').replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&#39;/g, "'").replace(/&quot;/g, '"');
  return [...meta, body].join('\n');
}

/** The same for markdown: no fenced blocks, inline code or link targets. */
export function visibleMarkdown(md) {
  return md.replace(/```[\s\S]*?```/g, ' ').replace(/`[^`\n]*`/g, ' ').replace(/\]\([^)]*\)/g, '] ').replace(/https?:\/\/\S+/g, ' ');
}

test('no page a person reads says "btw": the name is BeatScript', () => {
  const hits = [];
  const look = (where, text) => { for (const m of text.matchAll(STANDALONE_BTW)) hits.push(`${where}: …${text.slice(Math.max(0, m.index - 30), m.index + 33).replace(/\s+/g, ' ')}…`); };
  for (const page of ['index.html', 'privacy/index.html', 'delete-account/index.html', 'parity.html', 'engine-test.html']) {
    look(page, visibleText(fs.readFileSync(path.join(web, page), 'utf8')));
  }
  look('site/docs-src/api.md', visibleMarkdown(fs.readFileSync(path.join(here, '..', 'docs-src', 'api.md'), 'utf8')));
  assert.deepEqual(hits, []);
  // and the check itself sees what it should, and leaves code alone
  assert.equal([...visibleText('<title>btw</title><p>a <code>#! btw 1</code> line, <a href="css/btw.css">btw.css</a>, BTW.</p>').matchAll(STANDALONE_BTW)].length, 2);
  assert.equal([...visibleMarkdown('the `btw` CLI, `#! btw 1`, [link](https://btw.example.org/x)\n```\nbtw jsonld\n```').matchAll(STANDALONE_BTW)].length, 0);
});

test('engine-calls: the FX unit\'s drive is the engine\'s own `fx` action on a deck, on both for the master, and nothing else of the unit is played', () => {
  const op = (deck, value) => ({ type: 'perform', deck, json: JSON.stringify({ op: 'fx', param: 'drive', value }) });
  assert.deepEqual(mapCall('fx', { action: 'set', deck: 'A', param: 'drive', value: 0.6 }), { ops: [op('A', 0.6)] });
  assert.deepEqual(mapCall('fx', { action: 'set', param: 'drive', value: 0.25 }), { ops: [op('A', 0.25), op('B', 0.25)] }, 'no deck: both, as `master: drive` is');
  assert.deepEqual(mapCall('fx', { action: 'set', deck: 'B', param: 'drive', value: 0 }).ops, [op('B', 0)], '0 is sent as 0: the unit at neutral');
  assert.equal(mapCall('fx', { action: 'set', deck: 'A', param: 'drive', value: 2 }).ops[0].json, op('A', 1).json, 'held to 0..1');
  assert.match(mapCall('fx', { action: 'set', deck: 'A', param: 'crush', value: 0.5 }).ignored, /fx crush/);
  assert.match(mapCall('fx', { action: 'set', deck: 'L', param: 'drive', value: 0.5 }).ignored, /on L/);
  assert.match(mapCall('fx', { action: 'kill', deck: 'A' }).ignored, /fx kill/);
  for (const p of [null, undefined, 3, 'a', {}, { deck: 3 }, { action: 'set', param: 'drive' }]) mapCall('fx', p);
});

test('engine-calls: every wheel action is played: one op per call, in order, its params as the call gave them', () => {
  const one = (p) => mapCall('wheel', p);
  assert.deepEqual(one({ action: 'load', preset: 'cmaj7-hoop' }), { ops: [{ type: 'wheel', action: 'load', params: '{"action":"load","preset":"cmaj7-hoop"}' }] });
  assert.deepEqual(one({ action: 'motor', on: true, speed: 1.05 }).ops[0], { type: 'wheel', action: 'motor', params: '{"action":"motor","on":true,"speed":1.05}' });
  for (const action of ['key', 'sequence', 'brightness', 'play', 'pause', 'toggle', 'level', 'interval', 'sync', 'step', 'follow', 'pluck', 'trigger']) {
    const r = one({ action });
    assert.equal(r.ignored, undefined, action);
    assert.equal(r.ops.length, 1, action);
    assert.equal(r.ops[0].action, action);
  }
  assert.deepEqual(one({ action: 'status' }), { ops: [] }, 'a read plays nothing and is not "not played"');
  assert.deepEqual(one({ action: 'presets' }), { ops: [] });
  assert.deepEqual(one({ action: 'spin' }), { ops: [], ignored: 'wheel spin' });
  assert.deepEqual(one({}), { ops: [] }, 'no action: the noun default, status');
  for (const p of [null, undefined, 3, 'a', { action: 3 }]) mapCall('wheel', p);
});

test('engine-calls: the actions that wind are the composer\'s (WHEEL_WINDS), the rest the voice\'s', async () => {
  const { WHEEL_WINDS } = await J('engine-calls.js');
  assert.deepEqual([...WHEEL_WINDS].sort(), ['brightness', 'key', 'load', 'sequence']);
});

test('engine-calls: a macro line (effects fire / release) is the engine\'s own `effects` live op, as the booth and the phone fire it', () => {
  const op = (params) => ({ type: 'live', method: 'effects', params: JSON.stringify(params) });
  assert.deepEqual(mapCall('effects', { action: 'fire', target: 'A', id: 'riser', bars: 8 }), { ops: [op({ action: 'fire', bars: 8, id: 'riser', target: 'A' })] });
  assert.deepEqual(mapCall('effects', { action: 'fire', target: 'Master', id: 'pump', latch: true }), { ops: [op({ action: 'fire', id: 'pump', latch: true, target: 'Master' })] });
  assert.deepEqual(mapCall('effects', { action: 'fire', target: 'B', id: 'filter', bars: '2' }), { ops: [op({ action: 'fire', bars: 2, id: 'filter', target: 'B' })] }, 'bars as text');
  assert.deepEqual(mapCall('effects', { action: 'release', target: 'A', id: 'tape_stop', bars: 2 }), { ops: [op({ action: 'release', id: 'tape_stop', target: 'A' })] }, 'a release takes no length');
  assert.deepEqual(mapCall('effects', { action: 'fire', id: 'stutter' }), { ops: [op({ action: 'fire', id: 'stutter', target: 'A' })] }, 'no target: deck A');
  assert.deepEqual(mapCall('effects', { action: 'tap', id: 'riser' }), { ops: [], ignored: 'effects tap' });
  for (const p of [null, undefined, 3, {}, { action: 'fire' }, { action: 'fire', id: 3 }]) assert.equal(mapCall('effects', p).ops.length, 0);
});

test('engine-calls: `do trick` is the engine\'s own `trick` live op, quant and all, as the booth, the render and the phone fire it', () => {
  const op = (params) => ({ ops: [{ type: 'live', method: 'trick', params: JSON.stringify(params) }] });
  assert.deepEqual(mapCall('trick', { action: 'on', kind: 'riser', deck: 'b', bars: 4, amount: 0.2, quant: 'now' }), op({ action: 'on', amount: 0.2, bars: 4, deck: 'B', kind: 'riser', quant: 'now' }));
  assert.deepEqual(mapCall('trick', { action: 'off', kind: 'delay', deck: 'A' }), op({ action: 'off', deck: 'A', kind: 'delay' }));
  assert.deepEqual(mapCall('trick', { action: 'knob', deck: 'A', value: 0.3 }), op({ action: 'knob', deck: 'A', kind: 'filter', value: 0.3 }));
  // the pump: a `duck` line's calls, as the runtime makes them
  assert.deepEqual(mapCall('trick', { action: 'on', amount: 0.292, deck: 'B', div: 16, kind: 'pump', source: 'A' }), op({ action: 'on', amount: 0.292, deck: 'B', div: 16, kind: 'pump', source: 'A' }));
  assert.deepEqual(mapCall('trick', { action: 'off', deck: 'B', kind: 'pump' }), op({ action: 'off', deck: 'B', kind: 'pump' }));
  // the hardware's are not the page's; a reel's stems are not here (its seek is a recording's op, and engine.js says so where the
  // deck has none)
  assert.deepEqual(mapCall('trick', { action: 'on', kind: 'td3_slide', deck: 'A' }), { ops: [], ignored: 'trick td3_slide' });
  assert.deepEqual(mapCall('deck', { action: 'stem_level', deck: 'A', stem: 'vocals', value: 0 }), { ops: [], ignored: 'deck stem_level' });
  for (const p of [null, undefined, 3, {}, { action: 'on' }, { action: 'on', kind: 3 }]) assert.equal(mapCall('trick', p).ops.length, 0);
});

// ---------------------------------------------------------------------------------------------------------------
// the programs a program draws on (closure.js): fetched once by CID, kept, told to the module, never fetched by it
// ---------------------------------------------------------------------------------------------------------------

const CID_A = 'z4EBG9jB3vwMeCJNSp8WJLWDRM7ADEWxi23HyNSij5cHBL94r7v';
const CID_B = 'z4EBG9j7vEqQ8hLkYDPHmnk2wGvyJt3d1Fo9sUUe2mZ5aCqx6Rr';
const CID_C = 'z4EBG9jEdtQnCvXk8bRzhGfS5nJw2MqL9yUe4ArTx3PpV7oKcDa';

test('closure: the CIDs a program names are found in its code, each once, and a comment names nothing', async () => {
  const { cidsIn } = await J('closure.js');
  const text = `#! forked-from: ${CID_C}\n# credit ${CID_C}\nimport ${CID_A}\nimport "${CID_B}"\ndeck A: bass riff\nimport ${CID_A}\ndeck B: kick x # ${CID_C}\n`;
  assert.deepEqual(cidsIn(text), [CID_A, CID_B]);
  assert.deepEqual(cidsIn(''), []);
  assert.deepEqual(cidsIn(null), []);
  // not a CID: too short, or a longer word with one inside it
  assert.deepEqual(cidsIn('import zShort\nx_' + CID_A + '_y\n'), []);
  // a borrowed section or part names a CID too: `<cid>.drop`, `<cid>.drop.bass`
  assert.deepEqual(cidsIn(`section hook from ${CID_A}.drop\ndeck B: bass ${CID_B}.drop.bass inst=hoover | kick ${CID_A}\nlet riff = ${CID_C}.melody\n`), [CID_A, CID_B, CID_C]);
});

test('closure: a program is fetched once, kept by CID, told to the module, and what it draws on is fetched in turn', async () => {
  const { Resolver } = await J('closure.js');
  const texts = { [CID_A]: `import ${CID_B}\nlet riff = c2 e2\n`, [CID_B]: 'let low = a1 e2\n' };
  const fetched = [];
  const told = [];
  let changes = 0;
  const r = new Resolver({
    fetchProgram: async (cid) => { fetched.push(cid); if (!(cid in texts)) throw new Error('404'); return { text: texts[cid] }; },
    know: (cid, text) => { told.push(cid); return { ok: true }; },
    onChange: () => { changes++; },
  });
  assert.equal(r.on, true);
  assert.deepEqual(r.want(`tempo 120\nimport ${CID_A}\n`), [CID_A]);
  assert.deepEqual(r.want(`import ${CID_A}\n`), [], 'on its way: not asked for again');
  assert.deepEqual([...r.pending.keys()], [CID_A]);
  await r.settled();
  // A named B, so B was fetched too; the module was told B first (it needs it) is not required: both are told
  assert.deepEqual(fetched.sort(), [CID_A, CID_B].sort());
  assert.deepEqual(told.sort(), [CID_A, CID_B].sort());
  assert.equal(changes, 2);
  // kept: asking again fetches nothing
  assert.deepEqual(r.want(`import ${CID_A}\nimport ${CID_B}\n`), []);
  assert.equal(fetched.length, 2);
  // a report's `uses` (leaves first) is what a store takes, in that order
  assert.deepEqual(r.closureOf({ uses: [CID_B, CID_A, CID_C] }), [[CID_B, texts[CID_B]], [CID_A, texts[CID_A]]]);
});

test('closure: a program that is not there is asked for once, and its "not here" shows only once the fetch has failed', async () => {
  const { Resolver, isNotHere } = await J('closure.js');
  let release;
  const gate = new Promise((res) => { release = res; });
  let n = 0;
  const r = new Resolver({ fetchProgram: async () => { n++; await gate; throw new Error('no program here'); }, know: () => ({ ok: true }) });
  const text = `tempo 120\nimport ${CID_A}\n`;
  r.want(text);
  const at = text.indexOf(CID_A);
  const notHere = { severity: 'error', message: '`z…xxxxxxxx` is not here: this program draws on it, and `check` needs its text', start: at, end: at + CID_A.length };
  const other = { severity: 'error', message: 'expected a step', start: 0, end: 5 };
  const report = { ok: false, errors: 2, warnings: 0, diagnostics: [notHere, other] };
  assert.equal(isNotHere(notHere), true);
  assert.equal(isNotHere(other), false);
  // in flight: the "not here" waits, the other error stays, and the report says what it waits for
  const waiting = r.settle(report, text);
  assert.deepEqual(waiting.diagnostics, [other]);
  assert.equal(waiting.errors, 1);
  assert.deepEqual(waiting.waiting, [CID_A]);
  assert.equal(report.diagnostics.length, 2, 'the report itself is not changed');
  release();
  await r.settled();
  // failed: shown, and not asked for again
  assert.deepEqual(r.settle(report, text).diagnostics, [notHere, other]);
  assert.deepEqual(r.want(text), []);
  assert.equal(n, 1);
  assert.match(r.failed.get(CID_A), /no program here/);
});

test('closure: a program the module refuses is not kept, and a module without know() fetches nothing', async () => {
  const { Resolver } = await J('closure.js');
  const r = new Resolver({ fetchProgram: async () => ({ text: 'let a = c2\n' }), know: (cid) => (cid === CID_A ? { ok: false, error: 'the text is not the program it names: refused' } : { ok: true }) });
  r.want(`import ${CID_A}\nimport ${CID_B}\n`);
  await r.settled();
  assert.equal(r.texts.has(CID_A), false);
  assert.match(r.failed.get(CID_A), /not the program it names/);
  assert.equal(r.texts.has(CID_B), true);
  // a link's bundle is kept the same way, each re-hashed by the module; something that is not a CID or not text is skipped
  const told = [];
  const b = new Resolver({ fetchProgram: async () => { throw new Error('never'); }, know: (cid) => { told.push(cid); return { ok: true }; } });
  assert.equal(b.keepBundle({ [CID_A]: 'let a = c2\n', notACid: 'x', [CID_B]: 7 }), 1);
  assert.deepEqual(told, [CID_A]);
  assert.equal(b.keepBundle(null), 0);
  const off = new Resolver({ fetchProgram: async () => { throw new Error('never'); }, know: null });
  assert.equal(off.on, false);
  assert.deepEqual(off.want(`import ${CID_A}\n`), []);
  assert.equal(off.keep(CID_A, 'x'), true, 'nothing to tell: no error');
});

test('closure: the page never fetches more than it is allowed to', async () => {
  const { Resolver } = await J('closure.js');
  let n = 0;
  const r = new Resolver({ fetchProgram: async () => { n++; return { text: '' }; }, know: () => ({ ok: true }), max: 2 });
  r.want(`import ${CID_A}\nimport ${CID_B}\nimport ${CID_C}\n`);
  await r.settled();
  assert.equal(n, 2);
  assert.match(r.failed.get(CID_C), /at most 2/);
});

test('link: what a link carries after the * is bounded on its own, and the program in it on its own', async () => {
  const zlib = await import('node:zlib');
  const { guardLink } = await J('link.js');
  const { MAX_LINK_BUNDLE, MAX_LOAD_TEXT } = await J('util.js');
  const cid = CID_A;
  const b64 = (n) => Buffer.from(zlib.deflateRawSync(Buffer.alloc(n, 'a'), { level: 9 })).toString('base64url');
  const fine = Buffer.from(zlib.deflateRawSync(Buffer.from('tempo 120\ndeck A: kick x ~ x ~\n'))).toString('base64url');
  const link = (bundle) => `https://beatscript.app/p#${cid}.${fine}*${bundle}`;
  // programs together over what a program is (but within what a bundle may be): fine
  assert.deepEqual(await guardLink(link(b64(MAX_LOAD_TEXT * 2))), { ok: true });
  assert.deepEqual(await guardLink(link(b64(MAX_LINK_BUNDLE))), { ok: true });
  // past the bundle's bound, and a bomb: refused, in words about the programs it carries
  for (const n of [MAX_LINK_BUNDLE + 1, 64 << 20]) {
    const r = await guardLink(link(b64(n)));
    assert.equal(r.ok, false, `${n}`);
    assert.match(r.error, /programs this link carries are larger than 65,536 bytes/);
  }
  // the program in front of the * keeps its own bound
  const r = await guardLink(`https://beatscript.app/p#${cid}.${b64(MAX_LOAD_TEXT + 1)}*${fine}`);
  assert.equal(r.ok, false);
  assert.match(r.error, /larger than 32,768 bytes, and the page opens programs of at most that/);
});

test('wasm facade: know() tells the module a program, and an import of a CID it was not told is "not here" in the module\'s words', async () => {
  const wasm = await J('wasm-mock.js');
  const mod = wasm.mockModule();
  const f = makeFacade(mod);
  assert.equal(typeof f.know, 'function');
  wasm.mockForget();
  const text = `import ${CID_A}\ndeck A: kick x ~ x ~\n`;
  const before = f.check(text);
  assert.equal(before.ok, false);
  assert.match(before.diagnostics[0].message, /is not here: this program draws on it/);
  assert.equal(text.slice(before.diagnostics[0].start, before.diagnostics[0].end), CID_A);
  assert.deepEqual(f.know(CID_A, 'let a = c2\n'), { ok: true });
  assert.equal(f.check(text).ok, true);
  assert.equal(f.know('not a cid', 'x').ok, false);
  // a module that predates it has no know(): the facade says so, and the page fetches nothing
  assert.equal(makeFacade({ ...mod, beatscript_know: undefined }).know, null);
  assert.deepEqual(f.open('zNotALink').bundle ?? {}, {}, 'the mock hands no bundle back');
  wasm.mockForget();
});

test('real wasm: an import resolves from what it was told, refuses a text that is not the program, and a link carries it', { skip: !realWasm }, () => {
  const lib = 'let riff = c2 e2 g2 b2\n';
  const f = facade.fmt(lib);
  const text = `import ${f.cid}\ndeck A: bass riff\n`;
  const before = facade.check(text);
  assert.equal(before.ok, false);
  assert.match(before.diagnostics[0].message, /is not here/);
  assert.equal(facade.know(f.cid, 'let riff = c2\n').ok, false, 'not the program its CID names');
  assert.equal(facade.check(text).ok, false);
  assert.deepEqual(facade.know(f.cid, f.canonical), { ok: true });
  const after = facade.check(text);
  assert.equal(after.ok, true, JSON.stringify(after.diagnostics));
  assert.deepEqual(after.uses, [f.cid]);
  const shared = facade.share(text);
  assert.equal(shared.ok, true);
  assert.match(shared.url, /\*/, 'the link carries the program');
  const opened = facade.open(shared.url);
  assert.equal(opened.ok, true);
  assert.equal(opened.bundle[f.cid], f.canonical);
});

// ---------------------------------------------------------------------------------------------------------------
// the embed player's position line (embed-model.js; /embed/<CID>, beatscript-serve cards/embed.rs)
// ---------------------------------------------------------------------------------------------------------------

const embedModel = await J('embed-model.js');

test('embed: the position line names the section n/m and the bar in it, and says when nothing plays', () => {
  const secs = [{ name: 'intro', start: 0, bars: 4 }, { name: 'drop', start: 4, bars: 8 }];
  // the runtime's status: `bar` is the clock's line (0-based, never shown), `section_bar` 1-based in the section
  assert.deepEqual(embedModel.positionModel({ song_bar: 6, bar: 5, section_bar: 2, section_bars: 8, section: 'drop' }, secs, true), { sec: 'drop 2/2', bar: 'bar 2/8' });
  assert.deepEqual(embedModel.positionModel({ song_bar: 1, bar: 0, section_bar: 1, section_bars: 4 }, secs, true), { sec: 'intro 1/2', bar: 'bar 1/4' });
  assert.deepEqual(embedModel.positionModel({ bar: 3, section: 'loop' }, [], true), { sec: 'loop', bar: '' });
  assert.deepEqual(embedModel.positionModel({ song_bar: 3, song_bars: 12 }, [], true), { sec: 'playing', bar: 'bar 3/12' });
  assert.deepEqual(embedModel.positionModel({}, secs, true), { sec: 'playing', bar: '' });
  assert.deepEqual(embedModel.positionModel({ song_bar: 6 }, secs, false), { sec: 'not playing', bar: '' });
  assert.deepEqual(embedModel.positionModel(null, null, true), { sec: 'playing', bar: '' });
});

test('embed: the doc line is the playing section\'s doc comment, from the program block, and empty without one', () => {
  const secs = [{ name: 'intro', start: 0, bars: 4 }, { name: 'drop', start: 4, bars: 8 }];
  const docs = [{ name: 'drop', description: 'the kick and the bass' }];
  assert.equal(embedModel.sectionDoc({ song_bar: 6 }, secs, docs), 'the kick and the bass');
  assert.equal(embedModel.sectionDoc({ song_bar: 2 }, secs, docs), '', 'intro has no doc');
  assert.equal(embedModel.sectionDoc({ section: 'drop' }, [], docs), 'the kick and the bass', 'the runtime\'s section name, without the check\'s');
  assert.equal(embedModel.sectionDoc({ song_bar: 6 }, secs, null), '');
  assert.equal(embedModel.sectionDoc(null, null, docs), '');
  assert.equal(embedModel.sectionDoc({ section: 'drop' }, [], [{ name: 'drop' }]), '', 'a doc that is not text is none');
});

// ---------------------------------------------------------------------------------------------------------------
// the render (site/web/js/render-model.js: the editor's render source and the player's render mode): one pass, the caps, the WAV, the position line
// ---------------------------------------------------------------------------------------------------------------

const renderModel = await import(pathToFileURL(path.join(here, '..', 'web', 'js', 'render-model.js')).href);

/**
 * A clock of one tempo, for the tests of the page's own arithmetic that run without the module. The page's clock is the engine's
 * (BeatscriptClock, render-model.js clockOf): the tests with the module (needsWasm) check it, two tempos and a loop included.
 */
function tempoClock(bpm = 120) {
  const bar = 240 / bpm;
  return {
    secondsAt: (b) => b * bar, barAt: (s) => s / bar, barsIn: (s) => Math.floor(s / bar + 1e-9), runSeconds: (b) => b * bar,
    runBar: (s) => s / bar, runBeat: (s) => (s / bar) * 4, bpmAt: () => bpm, barsFor: (s) => Math.max(1, Math.ceil(s / bar - 1e-9)),
    statusAt: (s, bars) => ({ song_bar: Math.min(Math.floor(s / bar) + 1, bars || Infinity) }), free() {},
  };
}
const withWasm = !realWasm && 'needs the built wasm (site/web/wasm)';
/** The engine's clock of a text (BeatscriptTimeline.clock(): it outlives the Timeline). */
function engineClock(text) {
  const tl = facade.newTimeline(text);
  try { return tl.clock(); } finally { tl.free(); }
}
/** 4 bars at 120 (2 s a bar), then a section at 60 (4 s a bar); with `loop`, round again. */
const TWO_TEMPOS = 'tempo 120\nsection verse 4 bars {\n  deck A: kick x ~ x ~\n}\nsection ballad 4 bars {\n  tempo 60\n  deck A: kick x ~ x ~\n}\narrange verse ballad\n';

test('player render: one pass is beatscript render\'s plan (a song once, `end at bar N`, else 16), capped at 256 bars and 600 s', () => {
  const plan = (r, limits) => renderModel.renderPlan(r, limits, tempoClock(r.tempo || 120));
  assert.deepEqual([plan({ tempo: 120, arranged: true, song_bars: 32 }).bars, plan({ tempo: 120, arranged: true, song_bars: 32 }).cut], [32, null]);
  assert.equal(plan({ tempo: 120, arranged: true, song_bars: 32, end_bar: 10 }).bars, 10, 'an end cuts the song');
  assert.equal(plan({ tempo: 120, arranged: false, end_bar: 7 }).bars, 7);
  assert.equal(plan({ tempo: 120, arranged: false }).bars, 16, 'no end: 16 bars');
  assert.equal(plan({ arranged: false }).bpm, 120, 'no tempo: 120');
  const loop = plan({ tempo: 128, arranged: true, song_bars: 24, loops: true });
  assert.equal(loop.bars, 24);
  assert.equal(loop.loops, true, 'a looping song is rendered once and looped');
  const long = plan({ tempo: 174, arranged: true, song_bars: 400 });
  assert.deepEqual([long.bars, long.cut], [256, 'bars']);
  const slow = plan({ tempo: 60, arranged: true, song_bars: 200 });
  assert.deepEqual([slow.bars, slow.cut], [150, 'seconds'], '200 bars at 60 is 800 s: 600 s is 150 bars');
  assert.equal(plan({ tempo: 120, arranged: true, song_bars: 32 }, { maxBars: 8, maxSeconds: 600 }).bars, 8);
  assert.equal(slow.seconds, 600);
  // no plan without the program's clock: never a guess at its tempo (the one-tempo fallbacks are gone)
  assert.throws(() => renderModel.renderPlan({ tempo: 120, arranged: true, song_bars: 8 }), TypeError);
  for (const gone of ['constantSeconds', 'programClock', 'clockSeconds', 'clockBeat', 'clockBar', 'clockBpm', 'barsIn', 'barsFor']) {
    assert.equal(renderModel[gone], undefined, `render-model.js has no ${gone}: the engine's clock answers it`);
  }
});

test('player render: frames are beatscript\'s frame_of; 16-bit samples round half away from zero and clamp', () => {
  assert.equal(renderModel.framesOf(4, 120, 44100), 352800);
  assert.equal(renderModel.framesOf(4, 128, 44100), 330750);
  assert.equal(renderModel.framesOf(1, 140, 48000), Math.round((240 / 140) * 48000));
  assert.deepEqual([1, -1, 2, -2, 0.5, -0.5, 0, NaN].map(renderModel.s16), [32767, -32768, 32767, -32768, 16384, -16384, 0, 0]);
});

test('player render: the WAV is RIFF/WAVE, 16-bit stereo PCM, little-endian, the samples interleaved', () => {
  const L = new Float32Array([0, 1, -1]);
  const R = new Float32Array([0.5, -0.5, 0]);
  const w = renderModel.wav(L, R, 44100);
  const v = new DataView(w.buffer);
  const tag = (at) => String.fromCharCode(...w.subarray(at, at + 4));
  assert.equal(w.length, 44 + 3 * 4);
  assert.deepEqual([tag(0), tag(8), tag(12), tag(36)], ['RIFF', 'WAVE', 'fmt ', 'data']);
  assert.deepEqual([v.getUint32(4, true), v.getUint16(20, true), v.getUint16(22, true), v.getUint32(24, true), v.getUint32(28, true), v.getUint16(32, true), v.getUint16(34, true), v.getUint32(40, true)], [36 + 12, 1, 2, 44100, 176400, 4, 16, 12]);
  assert.deepEqual([0, 1, 2, 3, 4, 5].map((i) => v.getInt16(44 + 2 * i, true)), [0, 16384, 32767, -16384, -32768, 0]);
});

test('player render: the position line is the clock\'s status words at the render\'s second, held to the bars it holds', () => {
  const asked = [];
  const clock = { ...tempoClock(120), statusAt: (s, bars) => { asked.push([s, bars]); return { song_bar: 1 }; } };
  const plan = renderModel.renderPlan({ tempo: 120, arranged: true, song_bars: 12 }, renderModel.RENDER_LIMITS, clock);
  renderModel.statusAt(-3, plan);
  renderModel.statusAt(9.5, plan);
  assert.deepEqual(asked, [[0, 12], [9.5, 12]], 'the engine answers; nothing before the first bar');
  assert.equal(renderModel.clock(0), '0:00');
  assert.equal(renderModel.clock(125.9), '2:05');
});

test('player render: the plan, its cut and the position line are the engine\'s clock (a section\'s own tempo), not the first tempo\'s', { skip: withWasm }, () => {
  const report = facade.check(TWO_TEMPOS);
  const plan = renderModel.renderPlan(report, renderModel.RENDER_LIMITS, engineClock(TWO_TEMPOS));
  assert.deepEqual([plan.bars, plan.seconds, plan.cut], [8, 24, null], '4 x 2 s + 4 x 4 s, not 8 x 2 s');
  assert.equal(renderModel.framesAt(plan.seconds, 44100), 24 * 44100);
  const secs = report.sections;
  assert.deepEqual(renderModel.statusAt(0, plan), { song_bar: 1, section: 'verse', section_bar: 1, section_bars: 4 });
  assert.deepEqual(renderModel.statusAt(9.5, plan), { song_bar: 5, section: 'ballad', section_bar: 1, section_bars: 4 });
  assert.deepEqual(renderModel.statusAt(12, plan), { song_bar: 6, section: 'ballad', section_bar: 2, section_bars: 4 }, 'bar 6 starts at 12 s');
  assert.deepEqual(embedModel.positionModel(renderModel.statusAt(23.99, plan), secs, true), { sec: 'ballad 2/2', bar: 'bar 4/4' });
  // the clock, both ways: a bar's start is that bar, whatever the media clock rounded
  const c = plan.clock;
  assert.deepEqual([c.secondsAt(5), c.secondsAt(4.5), c.secondsAt(0)], [12, 10, 0]);
  assert.deepEqual([c.barAt(12), c.barAt(12 - 5e-5), c.barAt(10)], [5, 5, 4.5]);
  assert.deepEqual([c.bpmAt(1), c.bpmAt(10)], [120, 60]);
  // the cut at maxSeconds counts the clock's seconds: 10 s holds 4 bars here (the fifth ends at 12 s), not 5
  const cut = renderModel.renderPlan(report, { maxBars: 256, maxSeconds: 10 }, c);
  assert.deepEqual([cut.bars, cut.cut, cut.seconds], [4, 'seconds', 8]);
  // the whole bars a play of so many seconds takes: the first bar line at or past it
  assert.deepEqual([c.barsFor(8), c.barsFor(10), c.barsFor(0)], [4, 5, 1]);
  // a song that loops goes round its tempo map: the second pass starts at 24 s, at 120 again
  const round = engineClock(`${TWO_TEMPOS}loop\n`);
  assert.deepEqual([round.runSeconds(8), round.runBar(26), round.runBeat(26), round.bpmAt(26), round.runSeconds(9)], [24, 9, 36, 120, 26]);
  // a tempo that never moves: the clock is that tempo, exactly as before (frames, bars at a bar line)
  const fixedText = 'tempo 140\nsection groove 68 bars {\n  deck A: kick x ~ x ~\n}\narrange groove\n';
  const fixed = renderModel.renderPlan(facade.check(fixedText), renderModel.RENDER_LIMITS, engineClock(fixedText));
  assert.equal(fixed.seconds, (68 * 240) / 140);
  assert.equal(renderModel.framesAt(fixed.seconds, 44100), renderModel.framesOf(68, 140, 44100));
  assert.equal(fixed.clock.runBeat((40 * 240) / 140), 160, 'a seek to bar 41 is in bar 41 (not 159.99999999999997 beats)');
  assert.equal(fixed.clock.barAt((40 * 240) / 140 - 2e-5), 40);
});

// ---------------------------------------------------------------------------------------------------------------
// the editor's render source (render-player.js, source-model.js): the CID cache, the clock it gives BeatscriptRun, the switch
// ---------------------------------------------------------------------------------------------------------------

const renderPlayerMod = await import(pathToFileURL(path.join(here, '..', 'web', 'js', 'render-player.js')).href);
const sourceModel = await import(pathToFileURL(path.join(here, '..', 'web', 'js', 'source-model.js')).href);

/** An AudioContext with a hand-set clock: enough for render-client.js's Web Audio transport. */
function fakeCtx() {
  const ctx = {
    currentTime: 0, sampleRate: 44100, destination: {}, started: [],
    resume: async () => {},
    createBuffer(ch, frames, sr) { return { numberOfChannels: ch, length: frames, sampleRate: sr, duration: frames / sr, copyToChannel() {} }; },
    createBufferSource() {
      const src = { buffer: null, loop: false, onended: null, stopped: false, connect() {}, disconnect() {}, start(at, off) { src.off = off; ctx.started.push(src); }, stop() { src.stopped = true; } };
      return src;
    },
  };
  return ctx;
}
/** A render result: `bars` bars at `bpm`, silent (the clock is what is tested here, not the sound). */
function fakeResult(bars, bpm, sr = 1000) {
  const frames = Math.round(bars * (240 / bpm) * sr);
  return { left: new Float32Array(frames), right: new Float32Array(frames), sampleRate: sr, frames, bars, seconds: frames / sr, ms: 5, notes: [] };
}

test('render source: renders by CID, least recently used dropped first, and by bytes', () => {
  const c = new renderPlayerMod.RenderCache({ entries: 2, bytes: 1e9 });
  c.put('a', { frames: 10 });
  c.put('b', { frames: 10 });
  assert.ok(c.get('a'), 'a is kept and is now the newest');
  c.put('c', { frames: 10 });
  assert.deepEqual([c.has('a'), c.has('b'), c.has('c')], [true, false, true], 'b, the least recently used, went');
  const small = new renderPlayerMod.RenderCache({ entries: 4, bytes: 100 });
  small.put('x', { frames: 20 });
  small.put('y', { frames: 20 });
  assert.deepEqual([small.has('x'), small.has('y')], [false, true], '160 bytes do not fit in 100: the older goes');
  small.put('huge', { frames: 1000 });
  assert.ok(small.has('huge'), 'one render is always kept, however big');
});

test('render source: renders once a CID, then plays from the cache; Stop is silent at once and drops a render under way', async () => {
  const ctx = fakeCtx();
  const cache = new renderPlayerMod.RenderCache();
  let renders = 0;
  const render = async (_m, _t, { onProgress }) => { renders++; onProgress({ fraction: 0.5, bars: 2, totalBars: 4 }); return { result: fakeResult(4, 120), via: 'worker' }; };
  const report = { cid: 'zA', tempo: 120, arranged: true, song_bars: 4, ok: true };
  const seen = [];
  const p1 = new renderPlayerMod.RenderPlayer({ context: ctx, destination: {}, module: {}, text: 't', report, clock: tempoClock(120), cache, render, element: false, onChange: (s) => seen.push(s) });
  assert.equal(p1.state, 'rendering');
  await p1.start();
  assert.equal(renders, 1);
  assert.ok(seen.includes('progress'), 'progress is reported while it renders');
  assert.deepEqual([p1.state, p1.rendered.playback, p1.rendered.cached, p1.duration], ['playing', 'webaudio', false, 8]);
  const src = ctx.started.at(-1);
  p1.stop();
  assert.deepEqual([p1.state, src.stopped, p1.transport], ['stopped', true, null], 'Stop: the source is stopped there and then');
  const p2 = new renderPlayerMod.RenderPlayer({ context: ctx, destination: {}, module: {}, text: 't', report, clock: tempoClock(120), cache, render, element: false });
  await p2.start();
  assert.deepEqual([renders, p2.rendered.cached], [1, true], 'the same CID plays its cached render: no second render');
  p2.stop();
  // a new CID renders; a Stop while it renders aborts it and nothing plays
  let aborted = false;
  const slow = (_m, _t, { signal }) => new Promise((_res, rej) => signal.addEventListener('abort', () => { aborted = true; rej(Object.assign(new Error('stopped'), { name: 'AbortError' })); }));
  const p3 = new renderPlayerMod.RenderPlayer({ context: ctx, destination: {}, module: {}, clock: tempoClock(120), text: 'u', report: { ...report, cid: 'zB' }, cache, render: slow, element: false });
  const n = ctx.started.length;
  const going = p3.start();
  p3.stop();
  await going;
  assert.deepEqual([aborted, p3.state, ctx.started.length - n], [true, 'stopped', 0], 'the render is aborted and nothing starts');
});

test('render source: the clock BeatscriptRun runs on is the audio position; forward seeks count on, back restarts on a fresh run from bar 0', async () => {
  const ctx = fakeCtx();
  const report = { cid: 'zC', tempo: 120, arranged: true, song_bars: 8, ok: true };
  const p = new renderPlayerMod.RenderPlayer({ context: ctx, destination: {}, module: {}, text: 't', report, clock: tempoClock(120), render: async () => ({ result: fakeResult(8, 120), via: 'page' }), element: false });
  await p.start();
  assert.equal(p.grid(), null, 'no grid before the runtime has played a deck (its bar 0 is the first grid it sees)');
  p.echo([{ op: 'play', deck: 'A', on: true }]);
  ctx.currentTime = 3; // 3 s at 120 = 6 beats
  assert.equal(p.grid().beat, 0, "the run's first grid is bar 0 wherever the audio is: a run takes the first beat it is given for its start");
  assert.equal(p.grid().beat, 6);
  assert.equal(p.mediaTime(), 3);
  p.seek(10); // forward: no restart
  assert.deepEqual([p.epoch, p.grid().beat], [0, 20]);
  p.seek(2); // back: a fresh run
  assert.equal(p.epoch, 1);
  assert.equal(p.grid(), null, 'the fresh run has not played yet');
  p.echo([{ op: 'play', deck: 'A', on: true }]);
  assert.equal(p.grid().beat, 0, "the fresh run's first grid is bar 0");
  assert.equal(p.grid().beat, 4, 'then the position: the runtime counts the bars between');
  p.pause();
  const t = p.mediaTime();
  ctx.currentTime += 5;
  assert.deepEqual([p.state, p.mediaTime()], ['paused', t], 'paused: the position holds');
  await p.resume();
  assert.equal(p.state, 'playing');
  p.stop();
});

test('render source: a seek before the run has had a grid (a tap as the render comes in, paused or playing) still starts the run at bar 0, then counts on to the seek', async () => {
  const ctx = fakeCtx();
  const report = { cid: 'zS', tempo: 120, arranged: true, song_bars: 8, ok: true };
  const p = new renderPlayerMod.RenderPlayer({ context: ctx, destination: {}, module: {}, text: 't', report, clock: tempoClock(120), render: async () => ({ result: fakeResult(8, 120), via: 'page' }), element: false });
  await p.start();
  p.pause();
  p.seek(p.secondsAt(5)); // bar 6, before the runtime has sent its play
  assert.equal(p.epoch, 0, 'forward: no fresh run');
  assert.equal(p.grid(), null);
  p.echo([{ op: 'play', deck: 'A', on: true }]);
  assert.equal(p.grid().beat, 0, "bar 0 first: else the seek's beat would be the run's bar 0, and a paused render would hold it there");
  assert.equal(p.grid().beat, 20, 'then bar 6');
  p.stop();
});

test('render source: a looping song goes round with the audio; a song that does not loop restarts its run when the loop wraps', async () => {
  const mk = async (loops) => {
    const ctx = fakeCtx();
    const report = { cid: 'zL', tempo: 120, arranged: true, song_bars: 4, loops, ok: true };
    const p = new renderPlayerMod.RenderPlayer({ context: ctx, destination: {}, module: {}, text: 't', report, clock: tempoClock(120), render: async () => ({ result: fakeResult(4, 120), via: 'page' }), element: false });
    await p.start();
    p.echo([{ op: 'play', deck: 'A', on: true }]);
    p.grid(); // the run's first grid: bar 0
    return { ctx, p };
  };
  const a = await mk(true);
  assert.equal(a.p.loop, true, 'a looping song loops its render');
  a.ctx.currentTime = 7.9;
  assert.equal(a.p.grid().beat, 15.8);
  a.ctx.currentTime = 8.5; // 0.5 s into the second time round
  assert.equal(a.p.grid().beat, 17, 'the beat goes on counting: the runtime loops the arrangement itself');
  assert.equal(a.p.epoch, 0);
  const b = await mk(false);
  b.p.setLoop(true);
  b.ctx.currentTime = 7.9;
  b.p.grid();
  b.ctx.currentTime = 8.5;
  assert.equal(b.p.grid(), null);
  assert.equal(b.p.epoch, 1, 'the wrap starts a fresh run, from bar 0');
});

test('render source: the clock is the program\'s, the engine\'s (its tempo map): the beat, the tempo, a bar\'s second and how far it goes', { skip: withWasm }, async () => {
  const ctx = fakeCtx();
  const report = { ...facade.check(TWO_TEMPOS), cid: 'zT' };
  const result = { ...fakeResult(8, 120), seconds: 24, frames: 24000, left: new Float32Array(24000), right: new Float32Array(24000) };
  const p = new renderPlayerMod.RenderPlayer({ context: ctx, destination: {}, module: {}, text: TWO_TEMPOS, report, clock: engineClock(TWO_TEMPOS), render: async () => ({ result, via: 'page' }), element: false });
  assert.equal(p.secondsAt(5), null, 'nothing before it is rendered');
  assert.equal(p.plan.seconds, 24, 'the plan is the clock\'s');
  await p.start();
  p.echo([{ op: 'play', deck: 'A', on: true }]);
  p.grid(); // the run's first grid: bar 0
  ctx.currentTime = 3;
  assert.deepEqual([p.grid().beat, p.grid().bpm], [6, 120]);
  ctx.currentTime = 10; // 8 s for the 16 beats at 120, then 2 beats at 60
  assert.deepEqual([p.grid().beat, p.grid().bpm], [18, 60]);
  assert.deepEqual([p.secondsAt(5), p.secondsAt(4), p.renderedBars, p.duration], [12, 8, 8, 24]);
  p.seek(p.secondsAt(6));
  assert.equal(p.grid().beat, 24, 'a seek to bar 7 is bar 7 on the clock the runtime counts by');
  p.stop();
});

test('render source: a looping song on two tempos goes round the engine\'s clock with the audio', { skip: withWasm }, async () => {
  const ctx = fakeCtx();
  const text = `${TWO_TEMPOS}loop\n`;
  const report = { ...facade.check(text), cid: 'zR' };
  const result = { ...fakeResult(8, 120), seconds: 24, frames: 24000, left: new Float32Array(24000), right: new Float32Array(24000) };
  const p = new renderPlayerMod.RenderPlayer({ context: ctx, destination: {}, module: {}, text, report, clock: engineClock(text), render: async () => ({ result, via: 'page' }), element: false });
  await p.start();
  p.echo([{ op: 'play', deck: 'A', on: true }]);
  p.grid();
  ctx.currentTime = 23.5;
  assert.deepEqual([p.grid().beat, p.grid().bpm], [31.5, 60]);
  ctx.currentTime = 25; // 1 s into the second pass: back at 120
  assert.deepEqual([p.grid().beat, p.grid().bpm], [34, 120], 'the second pass is the song again, its first tempo');
  assert.equal(p.epoch, 0);
  p.stop();
});

test('stream: the grid is the engine\'s clock at the media second: a section\'s own tempo is where the music is', { skip: withWasm }, async () => {
  const ctx = new FakeCtx();
  const pieces = [wavHeader(), ...Array.from({ length: 12 }, (_, i) => pcm16(44100, 2, i + 1))]; // 12 x 1 s
  const p = new StreamPlayer({ context: ctx, url: '/x', clock: engineClock(TWO_TEMPOS), fetchFn: fakeFetch(pieces) });
  await p.start();
  await settle();
  const t0 = ctx.starts[0].t;
  p.echo([{ op: 'play', deck: 'A', on: true }]);
  ctx.currentTime = t0 + 3;
  assert.deepEqual([p.grid().beat, p.grid().bpm], [6, 120]);
  ctx.currentTime = t0 + 10; // 8 s for the 16 beats at 120, then 2 beats at 60 (the first tempo would say 20)
  assert.deepEqual([p.grid().beat, p.grid().bpm], [18, 60]);
  p.stop();
});

// ---- the clock off the page's thread (clock-client.js, clock-worker.js): Play never checks a program on the page's thread ----

test('stream: a clock that comes after the sound (made off the page\'s thread) gives the grid then: bar 0 first, then where the music is', async () => {
  const ctx = new FakeCtx();
  const pieces = [wavHeader(), ...Array.from({ length: 12 }, (_, i) => pcm16(44100, 2, i + 1))];
  const changes = [];
  const p = new StreamPlayer({ context: ctx, url: '/x', fetchFn: fakeFetch(pieces), onChange: (s) => changes.push(s) });
  await p.start();
  await settle();
  const t0 = ctx.starts[0].t;
  p.echo([{ op: 'play', deck: 'A', on: true }]);
  ctx.currentTime = t0 + 3;
  assert.equal(p.grid(), null, 'no clock yet: no grid, never a tempo of the page\'s own');
  assert.equal(p.state, 'playing', 'the sound did not wait for the clock');
  p.setClock(tempoClock(120));
  assert.ok(changes.includes('clock'), 'the page is told (its transport shows the tempo then)');
  ctx.currentTime = t0 + 5;
  assert.deepEqual([p.grid().beat, p.grid().bpm], [0, 120], 'the run\'s first grid is its bar 0 (a run takes the first beat it sees for its start)');
  assert.deepEqual([p.grid().beat, p.grid().bpm], [10, 120], 'then the music\'s place: the runtime counts the bars to it');
  p.setClock(tempoClock(60));
  assert.equal(p.grid().bpm, 120, 'a clock it has stays (the same program\'s)');
  p.stop();
  const q = new StreamPlayer({ context: ctx, url: '/x', fetchFn: fakeFetch(pieces) });
  q.stop();
  q.setClock(tempoClock(120));
  assert.equal(q.clock, null, 'a stopped stream takes no clock');
});

test('stream: a late engine clock, rebuilt from its data, runs the runtime to the engine\'s bar at the media second', { skip: withWasm }, async () => {
  const ctx = new FakeCtx();
  const pieces = [wavHeader(), ...Array.from({ length: 12 }, (_, i) => pcm16(44100, 2, i + 1))];
  const p = new StreamPlayer({ context: ctx, url: '/x', fetchFn: fakeFetch(pieces) });
  await p.start();
  await settle();
  const t0 = ctx.starts[0].t;
  p.echo([{ op: 'play', deck: 'A', on: true }]);
  const clock = facade.clockFromData(engineClock(TWO_TEMPOS).data());
  p.setClock(clock);
  ctx.currentTime = t0 + 10;
  assert.equal(p.grid().beat, 0);
  const g = p.grid();
  assert.deepEqual([g.beat, g.bpm], [18, 60], 'the engine\'s clock: 16 beats at 120, then 2 at 60');
  assert.equal(clock.runBar(p.mediaTime()), g.beat / 4, 'the playhead is the engine clock\'s runBar at the media second');
  p.stop();
});

test('render source: no clock given, the render brings it (its result\'s clockData, rebuilt by the page): the plan, the grid and a bar\'s second are on it', async () => {
  const ctx = fakeCtx();
  const report = { cid: 'zL', tempo: 120, arranged: true, song_bars: 8, ok: true };
  const asked = [];
  const clockFrom = (d) => { asked.push(d); return tempoClock(120); };
  const render = async () => ({ result: { ...fakeResult(8, 120), clockData: 'DATA' }, via: 'worker' });
  const p = new renderPlayerMod.RenderPlayer({ context: ctx, destination: {}, module: {}, text: 't', report, clockFrom, render, element: false });
  assert.deepEqual([p.clock, p.plan, p.duration, p.state], [null, null, 0, 'rendering'], 'nothing is checked here to make a player');
  await p.start();
  assert.deepEqual(asked, ['DATA'], 'the clock is the render\'s own, from its data');
  assert.deepEqual([p.plan.bars, p.plan.seconds, p.loops, p.secondsAt(4)], [8, 16, false, 8]);
  p.echo([{ op: 'play', deck: 'A', on: true }]);
  p.grid();
  ctx.currentTime = 3;
  assert.deepEqual([p.grid().beat, p.grid().bpm], [6, 120]);
  p.stop();
  // a render with no clock data (a worker from before it), or a page that cannot rebuild it: an error in words, nothing plays
  const n = ctx.started.length;
  const q = new renderPlayerMod.RenderPlayer({ context: ctx, destination: {}, module: {}, text: 't', report: { ...report, cid: 'zM' }, render: async () => ({ result: fakeResult(8, 120), via: 'worker' }), element: false });
  await assert.rejects(q.start(), /needs the program's clock, which this page could not have: the render brought none/);
  assert.equal(ctx.started.length, n);
  // a clock given wins: the render's data is not asked for
  const r = new renderPlayerMod.RenderPlayer({ context: ctx, destination: {}, module: {}, text: 't', report: { ...report, cid: 'zN' }, clock: tempoClock(120), clockFrom, render, element: false });
  assert.equal(r.plan.seconds, 16);
  await r.start();
  assert.deepEqual(asked, ['DATA'], 'the given clock is kept');
  r.stop();
});

test('render source: the render\'s clock data is the engine\'s clock: two tempos, rebuilt, give the engine\'s beat', { skip: withWasm }, async () => {
  const ctx = fakeCtx();
  const report = { ...facade.check(TWO_TEMPOS), cid: 'zTd' };
  const result = { ...fakeResult(8, 120), seconds: 24, frames: 24000, left: new Float32Array(24000), right: new Float32Array(24000), clockData: engineClock(TWO_TEMPOS).data() };
  const p = new renderPlayerMod.RenderPlayer({ context: ctx, destination: {}, module: {}, text: TWO_TEMPOS, report, clockFrom: facade.clockFromData, render: async () => ({ result, via: 'worker' }), element: false });
  await p.start();
  assert.equal(p.plan.seconds, 24);
  p.echo([{ op: 'play', deck: 'A', on: true }]);
  p.grid();
  ctx.currentTime = 10;
  assert.deepEqual([p.grid().beat, p.grid().bpm], [18, 60]);
  assert.deepEqual([p.secondsAt(5), p.duration], [12, 24]);
  p.stop();
});

test('the clock\'s data: the facade rebuilds the engine\'s clock from it (no check), every answer the same; tempo() and the beats a bar are the engine\'s', { skip: withWasm }, () => {
  assert.equal(typeof facade.clockFromData, 'function');
  assert.equal(facade.beatsPerBar, 4, 'djlive::runtime::BEATS_PER_BAR');
  const texts = [TWO_TEMPOS, `${TWO_TEMPOS}loop\n`, 'tempo 126\ndeck A: kick x ~ x ~\n', 'tempo 100 -> 130 over 6 bars s-curve\ndeck A: kick x ~ x ~\nend at bar 12\n'];
  for (const text of texts) {
    const k = engineClock(text);
    const d = k.data();
    assert.match(d, /^\{"schema":"beatscript\.clock\/1",/);
    const b = facade.clockFromData(d);
    assert.equal(b.data(), d, 'the same data back');
    for (let i = 0; i <= 60; i++) {
      const s = i * 0.7;
      const bar = i * 0.3;
      assert.deepEqual([b.runBeat(s), b.bpmAt(s), b.barAt(s), b.runBar(s), b.barsIn(s), b.secondsAt(bar), b.runSeconds(bar), b.barsFor(s)], [k.runBeat(s), k.bpmAt(s), k.barAt(s), k.runBar(s), k.barsIn(s), k.secondsAt(bar), k.runSeconds(bar), k.barsFor(s)], `${text.split('\n')[0]} at ${s} s / bar ${bar}`);
      assert.deepEqual(b.statusAt(s, 0), k.statusAt(s, 0));
    }
    assert.equal(b.tempo(), k.tempo());
    assert.equal(k.tempo(), facade.newTimeline(text).view().tempo, 'tempo() is the view\'s tempo');
  }
  assert.equal(engineClock(TWO_TEMPOS).tempo(), null, 'a tempo that moves has no one tempo');
  assert.equal(engineClock('tempo 126\ndeck A: kick x ~ x ~\n').tempo(), 126);
  assert.throws(() => facade.clockFromData('{}'), /schema|clock/);
  assert.throws(() => facade.clockFromData('not json'), /JSON/);
});

test('clock worker: it checks the text as the Timeline does, the programs it is told included, and posts the clock\'s data', { skip: withWasm }, async () => {
  const posted = [];
  const was = globalThis.self;
  globalThis.self = { postMessage: (m) => posted.push(m) };
  try {
    await import(pathToFileURL(path.join(web, 'js', 'clock-worker.js')).href);
    assert.deepEqual(posted.shift(), { type: 'ready' });
    const module = new WebAssembly.Module(fs.readFileSync(path.join(web, 'wasm', 'beatscript_bg.wasm')));
    self.onmessage({ data: { type: 'clock', id: 7, module, text: TWO_TEMPOS, known: [] } });
    const done = posted.shift();
    assert.deepEqual([done.type, done.id], ['done', 7]);
    assert.equal(done.clock, engineClock(TWO_TEMPOS).data(), 'the Timeline\'s clock, byte for byte');
    self.onmessage({ data: { type: 'clock', id: 8, module, text: 'tempo 120\ndeck A: kick x ~ ~ ~\n}', known: [] } });
    const bad = posted.shift();
    assert.deepEqual([bad.type, bad.id], ['failed', 8]);
    assert.match(bad.error, /\d+:\d+/, 'the engine\'s words, where');
  } finally {
    globalThis.self = was;
  }
});

/** A stand-in Worker: answers `clock` with `answer(text)` (data, or an Error), after `delay` ms. */
function fakeClockWorker({ answer = (t) => `D:${t}`, delay = 0, ready = true } = {}) {
  const w = { sent: [], terminated: false, onmessage: null, onerror: null };
  w.postMessage = (m) => {
    w.sent.push(m);
    setTimeout(() => {
      const a = answer(m.text);
      w.onmessage({ data: a instanceof Error ? { type: 'failed', id: m.id, error: a.message } : { type: 'done', id: m.id, clock: a } });
    }, delay);
  };
  w.terminate = () => { w.terminated = true; };
  if (ready) setTimeout(() => w.onmessage && w.onmessage({ data: { type: 'ready' } }), 0);
  return w;
}

test('clock source: a clock made in the Worker, rebuilt here from its data; asked once a text; have() never checks', async () => {
  const { ClockSource } = await J('clock-client.js');
  const w = fakeClockWorker({ answer: (t) => (t === 'bad' ? new Error('1:5: not a program') : `D:${t}`) });
  const built = [];
  const kept = [];
  const known = [['zK', 'kick text']];
  const cs = new ClockSource({ module: async () => 'MOD', fromData: (d) => ({ data: () => d }), known: () => known, build: (t) => built.push(t), onKeep: (t) => kept.push(t), spawn: () => w });
  assert.equal(cs.have('a'), null);
  const [c1, c2] = await Promise.all([cs.get('a'), cs.get('a')]);
  assert.equal(c1, c2, 'one ask for one text');
  assert.equal(c1.data(), 'D:a');
  assert.deepEqual(w.sent.map((m) => [m.type, m.text, m.module, m.known]), [['clock', 'a', 'MOD', known]], 'the module and the programs the page knows go with it');
  assert.equal(cs.have('a'), c1);
  assert.deepEqual(kept, ['a'], 'the page is told when one is here');
  assert.equal(await cs.get('bad'), null);
  assert.equal(cs.error('bad'), '1:5: not a program');
  assert.equal(await cs.get('bad'), null);
  assert.equal(w.sent.length, 2, 'a text that did not check is not asked again while the page knows the same programs');
  known.push(['zL', 'more']);
  await cs.get('bad');
  assert.equal(w.sent.length, 3, 'it is, once the page knows more');
  assert.deepEqual(built, [], 'with a Worker, nothing is built on this thread');
  cs.dispose();
  assert.equal(w.terminated, true);
});

test('clock source: prefetch asks ahead, one waiting behind the one on its way, the newest; no Worker: get builds when idle, prefetch never', async () => {
  const { ClockSource } = await J('clock-client.js');
  const w = fakeClockWorker({ delay: 5 });
  const cs = new ClockSource({ module: async () => 'MOD', fromData: (d) => ({ d }), spawn: () => w });
  cs.prefetch('a');
  await settle();
  cs.prefetch('a');
  cs.prefetch('b');
  cs.prefetch('c');
  cs.prefetch('d');
  await settle();
  await settle();
  // 'a' was asked before the Worker was up; b and c were dropped for d while 'b'... only the newest waits
  const asked = w.sent.map((m) => m.text);
  assert.deepEqual(asked.filter((t) => t === 'a').length, 1);
  assert.ok(asked.includes('d') && !asked.includes('c'), `the newest waits, the ones between are dropped: ${asked}`);
  assert.equal(cs.have('d').d, 'D:d');
  // no Worker: a get is built on this thread when the page is idle, a prefetch is not (it would check here)
  const built = [];
  const none = new ClockSource({ module: async () => 'MOD', fromData: (d) => d, build: (t) => { built.push(t); return { t }; }, spawn: () => null });
  none.prefetch('x');
  await settle();
  assert.deepEqual(built, [], 'ahead: nothing checked here');
  assert.deepEqual(await none.get('x'), { t: 'x' });
  assert.deepEqual(built, ['x']);
  // a module that cannot rebuild a clock (no BeatscriptClock.from_data): no Worker is started
  let spawned = 0;
  const old = new ClockSource({ module: async () => 'MOD', fromData: null, build: (t) => ({ t }), spawn: () => { spawned++; return w; } });
  assert.deepEqual(await old.get('y'), { t: 'y' });
  assert.equal(spawned, 0);
  // a Worker that never says it is ready is let go, and the page builds here
  const mute = fakeClockWorker({ ready: false });
  const slow = new ClockSource({ module: async () => 'MOD', fromData: (d) => d, build: (t) => ({ t }), spawn: () => mute, readyMs: 20 });
  assert.deepEqual(await slow.get('z'), { t: 'z' });
  assert.equal(mute.terminated, true);
});

test('transport tempo: playing, the runtime\'s; stopped, the loaded program\'s one tempo (the engine\'s), none when it moves or before its clock, never what played before', () => {
  const { transportTempo } = sourceModel;
  const steady = { tempo: () => 126 };
  const moving = { tempo: () => null };
  assert.equal(transportTempo({ playing: true, grid: { bpm: 138 }, clock: steady }), 138);
  assert.equal(transportTempo({ playing: true, grid: null, clock: steady }), null, 'no grid yet: no tempo, not a guess');
  assert.equal(transportTempo({ playing: false, grid: { bpm: 138 }, clock: steady }), 126, 'stopped: the program loaded, not the grid that played');
  assert.equal(transportTempo({ playing: false, grid: { bpm: 138 }, clock: moving }), null, 'a tempo that moves: none, as the view says');
  assert.equal(transportTempo({ playing: false, clock: null }), null, 'its clock not here yet: none');
  assert.equal(transportTempo(), null);
});

test('transport tempo: the engine\'s clock says it (one tempo, or none for one that moves)', { skip: withWasm }, () => {
  const { transportTempo } = sourceModel;
  assert.equal(transportTempo({ playing: false, grid: { bpm: 138 }, clock: engineClock('tempo 126\ndeck A: kick x ~ x ~\n') }), 126);
  assert.equal(transportTempo({ playing: false, grid: { bpm: 138 }, clock: engineClock(TWO_TEMPOS) }), null);
});

test('up next: an item of minutes counts on the program\'s clock once it comes; one of bars, or one that has asked, keeps its length', () => {
  const loop = { loops: true, song_bars: 24 };
  const up = new Q.UpNext({ request: async () => ({}), play: async () => {} });
  up.startTrack({ minutes: 1 }, loop, 0, null);
  assert.equal(up.track.target, 24, 'no clock yet: one pass of the loop');
  up.clockReady(tempoClock(120));
  assert.equal(up.track.target, 30, '1 minute at 120 = 30 bars of 2 s');
  up.startTrack({ bars: 8 }, loop, 0, null);
  up.clockReady(tempoClock(120));
  assert.equal(up.track.target, 8);
  up.startTrack({ minutes: 1 }, loop, 0, null);
  up.track.asked = true;
  up.clockReady(tempoClock(120));
  assert.equal(up.track.target, 24, 'it has asked for the next: the clock changes nothing');
  up.startTrack(null, loop, 0, null);
  up.clockReady(tempoClock(120));
  assert.equal(up.track.target, 24);
});

test('source switch: render as a choice, remembered per browser; the stutter hint', () => {
  const pick = (o) => sourceModel.chooseSource({ engine: true, stream: true, render: true, trigger: 'eval', loops: false, ...o });
  assert.equal(pick({ pref: 'render' }), 'render');
  assert.equal(pick({ pref: 'render', render: false }), null, 'render chosen but impossible here: nothing (the page says why)');
  assert.equal(pick({ pref: 'auto' }), 'engine', 'auto never picks render on its own');
  assert.equal(pick({ pref: 'auto', trigger: 'load' }), 'stream');
  assert.deepEqual(['render', 'engine', 'stream', 'auto', 'bogus', null].map(sourceModel.storedSource), ['render', 'engine', 'stream', 'auto', 'auto', 'auto']);
  const st = sourceModel.stuttering;
  assert.equal(st({ underruns: 3 }, { underruns: 1 }), true, 'two new underruns');
  assert.equal(st({ underruns: 2 }, { underruns: 1 }), false, 'one is not a stutter');
  assert.equal(st({ inline: 1 }, { inline: 0 }), true, 'a net compiled on the audio thread glitches');
  assert.equal(st({ slow: 3 }, {}), true);
  assert.equal(st({}, {}), false);
  assert.equal(sourceModel.STUTTER_HINT, 'Audio stuttering? Try render.');
});

test('transport: the status is one word (playing, loading, stopped); the detail is its title and the sound settings line', () => {
  const ts = (o) => sourceModel.transportStatus({ wasmOk: true, serverOk: true, engineState: 'idle', ...o });
  // stopped, and while the page starts
  assert.deepEqual(ts({}), { word: 'stopped', long: 'stopped', detail: 'stopped', kind: 'idle', busy: false });
  assert.equal(ts({ wasmOk: undefined }).word, 'loading');
  assert.equal(ts({ wasmOk: undefined }).busy, true);
  assert.equal(ts({ wasmOk: false }).word, 'no sound');
  assert.equal(ts({ serverOk: false }).word, 'offline');
  assert.equal(ts({ serverOk: false, engineState: 'ready' }).word, 'stopped', 'the engine plays without the server');
  // the engine loading behind a stopped page (the first click anywhere loads it) is not a loading the person asked for:
  // stopped, said in the detail; once Play is pressed it is (starting, below)
  assert.deepEqual([ts({ engineState: 'loading' }).word, ts({ engineState: 'loading' }).detail], ['stopped', 'stopped · the engine is loading']);
  // starting: Play pressed, nothing sounding yet (the program being stored, a stream's first byte not here): loading from the press
  assert.deepEqual(ts({ starting: true }), { word: 'loading', long: 'loading', detail: 'starting…', kind: 'idle', busy: true });
  assert.deepEqual([ts({ starting: true, engineState: 'loading' }).word, ts({ starting: true, engineState: 'loading' }).detail], ['loading', 'starting · the engine is loading']);
  assert.deepEqual([ts({ starting: true, startingStream: true }).word, ts({ starting: true, startingStream: true }).detail], ['loading', 'stream · rendering…']);
  assert.equal(ts({ starting: true, serverOk: false }).word, 'loading', 'pressed: loading, whatever the page was before');
  // what already plays is said while a newer press starts (an edit while a stream plays), and a render's progress is its own
  assert.equal(ts({ starting: true, stream: { state: 'playing', ahead: 3 } }).word, 'playing');
  assert.equal(ts({ starting: true, engine: true, sounding: true }).word, 'playing');
  assert.equal(ts({ starting: true, pending: { state: 'rendering', progress: { fraction: 0.5 } } }).long, 'loading 50%');
  assert.equal(ts({ starting: false }).word, 'stopped', 'a stop while it started: stopped at once');
  assert.match(ts({ engineState: 'failed', engineError: 'no worklet' }).detail, /engine did not load \(no worklet\), so tracks stream from the server/);
  // playing, on each source: the word is playing, the source and its numbers are the detail
  const st = ts({ stream: { state: 'playing', ahead: 8.27 } });
  assert.deepEqual([st.word, st.detail, st.kind], ['playing', 'stream · 8.3 s ahead', 'live']);
  assert.deepEqual([ts({ stream: { state: 'connecting' } }).word, ts({ stream: { state: 'connecting' } }).busy], ['loading', true]);
  assert.equal(ts({ stream: { state: 'buffering' } }).detail, 'stream · buffering…');
  assert.deepEqual([ts({ stream: { state: 'error', error: { message: 'gone' } } }).word, ts({ stream: { state: 'error', error: { message: 'gone' } } }).detail], ['error', 'stream error: gone']);
  assert.deepEqual([ts({ engine: true, sounding: true }).word, ts({ engine: true, sounding: true }).detail], ['playing', 'engine · live: edits land on the next bar']);
  assert.deepEqual([ts({ engine: true, sounding: false }).word, ts({ engine: true, sounding: false }).busy], ['loading', true]);
  // a render: its progress is the long form only, the word stays loading; paused and ended are said
  const rr = ts({ pending: { state: 'rendering', progress: { fraction: 0.425, bars: 7, totalBars: 16 } } });
  assert.deepEqual([rr.word, rr.long, rr.detail, rr.busy], ['loading', 'loading 42%', 'render · rendering 42% · bar 7/16', true]);
  assert.equal(ts({ render: { state: 'playing', rendered: { ms: 2140 } } }).detail, 'render · rendered audio in 2.1 s');
  assert.equal(ts({ render: { state: 'playing', rendered: { cached: true } } }).word, 'playing');
  assert.equal(ts({ render: { state: 'paused' } }).word, 'paused');
  assert.equal(ts({ render: { state: 'ended' } }).word, 'ended');
  assert.equal(ts({ record: true, progName: 'demo' }).word, 'demo', 'record mode shows the name');
  // every word fits a phone's bar (mobile.mjs holds it to ten characters)
  for (const o of [{}, { wasmOk: false }, { serverOk: false }, { stream: { state: 'playing', ahead: 1 } }, { render: { state: 'paused' } }]) assert.ok(ts(o).word.length <= 10, ts(o).word);
  // the settings' line on the choice, auto first
  assert.match(sourceModel.sourceNote('auto'), /^Auto: a track starts on the stream/);
  assert.match(sourceModel.sourceNote('bogus'), /^Auto:/);
  for (const k of ['engine', 'stream', 'render']) assert.match(sourceModel.sourceNote(k), new RegExp(`^${k[0].toUpperCase()}${k.slice(1)}:`));
});

test('transport: the source is behind a gear (auto, engine, stream, render), not in the bar', () => {
  const html = fs.readFileSync(path.join(web, 'index.html'), 'utf8');
  const bar = html.slice(html.indexOf('<footer class="transport"'), html.indexOf('</footer>'));
  assert.match(bar, /<button[^>]*id="btn-sound"[^>]*aria-controls="t-set"[^>]*aria-label="Sound settings"/);
  const set = bar.slice(bar.indexOf('id="t-set"'));
  assert.match(bar, /<span class="t-set" id="t-set"[^>]*hidden>/, 'closed until the gear opens it');
  assert.deepEqual([...set.matchAll(/data-src="([a-z]+)"/g)].map((m) => m[1]), ['auto', 'engine', 'stream', 'render']);
  assert.ok(!/t-source-sel|t-source-pick/.test(html), 'no dropdown copy of the choice');
  assert.ok(bar.indexOf('id="t-status"') < bar.indexOf('id="btn-sound"'), 'the gear sits after the status');
});

// ---------------------------------------------------------------------------------------------------------------
// <beatscript-player> (embed.js): a classic script, run here in a vm with just enough of a DOM
// ---------------------------------------------------------------------------------------------------------------

{
  const vm = await import('node:vm');
  const src = fs.readFileSync(path.join(web, 'embed.js'), 'utf8');
  const el = (tag) => {
    const a = new Map();
    return {
      tag, style: {}, children: [], textContent: '',
      setAttribute(k, v) { a.set(k, String(v)); },
      getAttribute(k) { return a.has(k) ? a.get(k) : null; },
      hasAttribute(k) { return a.has(k); },
    };
  };
  const defined = new Map();
  class FakeHTMLElement {
    constructor() {
      Object.assign(this, el('beatscript-player'));
      this.isConnected = true;
      this.shadowRoot = null;
    }
    attachShadow({ mode }) {
      const root = { mode, children: [], replaceChildren(...c) { this.children = c; }, querySelector(s) { return this.children.find((c) => c.tag === s) || null; } };
      this.shadowRoot = root;
      return root;
    }
  }
  const ctx = {
    URL, HTMLElement: FakeHTMLElement,
    document: { currentScript: { src: 'https://beatscript.app/embed.js' }, createElement: el },
    customElements: { define: (n, c) => defined.set(n, c), get: (n) => defined.get(n) },
  };
  ctx.globalThis = ctx;
  vm.runInNewContext(src, ctx);
  const api = ctx.BeatscriptPlayer;
  const CIDX = 'z4EBG9j9Y9qUpRxjvhRAxx9vWtN8X6xNp6Ci1wAXsQabD7BVmNM';

  test('embed.js: <beatscript-player> is defined and renders a sandboxed iframe of /embed/<CID>, no autoplay', () => {
    const P = defined.get('beatscript-player');
    assert.ok(P, 'defined');
    const p = new P();
    p.setAttribute('cid', CIDX);
    p.connectedCallback();
    const f = p.shadowRoot.children[0];
    assert.equal(f.tag, 'iframe');
    assert.equal(f.getAttribute('src'), `https://beatscript.app/embed/${CIDX}`);
    assert.equal(f.getAttribute('sandbox'), 'allow-scripts allow-same-origin allow-popups allow-popups-to-escape-sandbox');
    assert.equal(f.getAttribute('height'), '152');
    assert.equal(f.getAttribute('allow'), null, 'no autoplay (or anything else) is delegated');
    assert.equal(f.getAttribute('loading'), 'lazy');
    assert.equal(f.style.border, '0', 'styled through the CSSOM, never a style attribute');
    assert.equal(f.getAttribute('style'), null);
    // compact and light: the query, and an 80 px frame
    p.setAttribute('compact', '');
    p.setAttribute('theme', 'light');
    p.attributeChangedCallback();
    const g = p.shadowRoot.children[0];
    assert.equal(g.getAttribute('src'), `https://beatscript.app/embed/${CIDX}?compact=1&theme=light`);
    assert.equal(g.getAttribute('height'), '80');
    // nothing to play: a line of text, no frame
    const q = new P();
    q.setAttribute('cid', 'nope');
    q.connectedCallback();
    assert.equal(q.shadowRoot.children[0].tag, 'p');
  });

  test('embed.js: a link names its program: /p/, /c/ (with its packed text), the editor\'s ?cid= and #fragment', () => {
    const s = (link) => api.embedSrc({ link }, 'https://beatscript.app');
    assert.equal(s(`https://beatscript.app/p/${CIDX}`), `https://beatscript.app/embed/${CIDX}`);
    assert.equal(s(`https://beatscript.app/p/${CIDX}.jsonld`), `https://beatscript.app/embed/${CIDX}`);
    // the program's text: .beatscript, and .btw, as a link made before the rename has it
    assert.equal(s(`https://beatscript.app/p/${CIDX}.beatscript`), `https://beatscript.app/embed/${CIDX}`);
    assert.equal(s(`https://beatscript.app/p/${CIDX}.btw`), `https://beatscript.app/embed/${CIDX}`);
    assert.equal(s(`https://beatscript.app/c/${CIDX}.eJwrSS0u`), `https://beatscript.app/embed/${CIDX}.eJwrSS0u`);
    assert.equal(s(`https://beatscript.app/?cid=${CIDX}`), `https://beatscript.app/embed/${CIDX}`);
    assert.equal(s(`https://beatscript.app/#${CIDX}.eJwrSS0u~notes`), `https://beatscript.app/embed/${CIDX}.eJwrSS0u`);
    assert.equal(s('https://beatscript.app/docs/'), null);
    assert.equal(s('not a url at all %%%'), null);
    assert.equal(api.embedSrc({ cid: CIDX, link: 'https://x.example/' }, 'https://beatscript.app'), `https://beatscript.app/embed/${CIDX}`, 'cid wins');
    assert.equal(api.origin, 'https://beatscript.app', 'the frame comes from where the script came from');
  });
}

// ---------------------------------------------------------------------------------------------------------------
// the radio: station-model.js (pure) and the mock's station answer (wasm-mock.js mockStation, the stand-in for
// beatscript_station and POST /api/station)
// ---------------------------------------------------------------------------------------------------------------

{
  const sm = await J('station-model.js');
  const { mockStation, mockCheck } = await J('wasm-mock.js');
  const cidOf = (t) => mockCheck(t).cid;
  const answered = (req) => {
    const a = mockStation(req);
    assert.equal(a.ok, true, a.error);
    return a;
  };
  const tuned = (text = sm.DEFAULT_STATION, n = 0, extra = {}) => sm.applyAnswer({ ...sm.initialState({ text, n }), ...extra }, answered(sm.stationRequest({ ...sm.initialState({ text, n }), ...extra }))).state;

  test('radio: a station program reads into its knobs, with the defaults filled in and the refusals at their line', () => {
    const p = sm.parseStation(sm.DEFAULT_STATION);
    assert.equal(p.ok, true, JSON.stringify(p.errors));
    assert.deepEqual(p.knobs, { genre: 'techno', seed: '42', step: '~', forms: ['seeded', 'passacaglia', 'rondo', 'fugue'], tempo: 128, key: 'am', length: 'standard' });
    assert.equal(p.generator, sm.LATEST_GENERATOR, 'the radio opens on the latest generator');
    assert.match(sm.DEFAULT_STATION, /\n  from gen@\d+ techno seed=42\n/, 'and says which version it is');
    assert.equal(sm.parseStation(sm.stationText({ ...p.knobs, genre: 'house' })).generator, sm.LATEST_GENERATOR, 'so does any station the page writes');
    assert.equal(sm.parseStation(sm.stationText(p.knobs, { generator: 'gen@2' })).generator, 'gen@2', 'a station that names a version keeps it');
    assert.deepEqual(p.header, ['#! name: techno radio', '#! license: CC0-1.0']);
    const bare = sm.parseStation('station {\n  from gen@2 house seed=sunrise length=long\n}\n');
    assert.deepEqual(bare.knobs, { genre: 'house', seed: 'sunrise', step: '+1', forms: ['seeded'], tempo: null, key: null, length: 'long' }, 'step +1, forms seeded; tempo and key are the from call\'s own');
    const refused = (text, re, line) => {
      const r = sm.parseStation(text);
      assert.equal(r.ok, false, text);
      assert.match(r.errors[0].message, re);
      if (line) assert.equal(r.errors[0].line, line);
    };
    for (const k of ['bpm=128', 'key=am', 'section=drop', 'part=bass']) refused(`station {\n  from gen@2 techno seed=1 ${k}\n}\n`, /takes no/, 2);
    refused('#! stations: v2\nstation {\n  from gen@2 techno seed=1\n}\n', /v1 is the only version/, 1);
    refused('station {\n  next seed=+2\n}\n', /needs a `from`/);
    refused('station {\n  from gen@2 techno seed=1\n  forms gen rondo\n}\n', /`gen` is not a form/, 3);
    refused('station {\n  from gen@2 techno seed=1\n  next seed=+0\n}\n', /next seed=\+N/, 3);
    refused('tempo 128\ndeck A: kick x\nstation {\n  from gen@2 techno seed=1\n}\n', /nothing else/, 2);
    refused('station {\n  from gen@2 techno seed=1\n', /never closed/);
    // what it prints back is the same station (the #! header kept; it is not in the CID)
    const again = sm.parseStation(sm.stationText(p.knobs, { header: p.header }));
    assert.deepEqual(again.knobs, p.knobs);
    assert.equal(cidOf(sm.stationText(p.knobs)), cidOf(sm.stationText(p.knobs, { header: ['#! name: another name'] })), 'the header is not in the CID');
  });

  test('radio: the notch rules: seed +-1, tempo +-2 in 40..300, key round the circle of fifths, step +1 <-> ~, forms rotated, length a step, genre never', () => {
    assert.equal(sm.notch('seed', '42', 1), '43');
    assert.equal(sm.notch('seed', '42', -1), '41');
    assert.equal(sm.notch('seed', '0', -1), '4294967295', 'the seed wraps round 2^32');
    assert.equal(sm.notch('seed', '4294967295', 1), '0');
    assert.equal(sm.notch('seed', 'sunrise', 1), String(sm.seedValue('sunrise') + 1), 'a word seed counts from its hash');
    assert.equal(sm.seedValue('Sunrise'), sm.fnv1a32('sunrise'), 'a word is hashed lower-cased');
    assert.equal(sm.seedValue('4294967297'), 1, 'a number is itself mod 2^32');
    assert.equal(sm.notch('tempo', 128, 1), 130);
    assert.equal(sm.notch('tempo', 128, -1), 126);
    assert.equal(sm.notch('tempo', 300, 1), null, 'no neighbour past 300');
    assert.equal(sm.notch('tempo', 40, -1), null, 'none below 40');
    assert.equal(sm.notch('tempo', 299, 1), null, 'a notch is exactly 2');
    assert.equal(sm.notch('key', 'am', 1), 'em');
    assert.equal(sm.notch('key', 'am', -1), 'dm');
    assert.equal(sm.notch('key', 'c', 1), 'g');
    assert.equal(sm.notch('key', 'c', -1), 'f');
    assert.equal(sm.notch('key', 'f', -1), 'bb');
    assert.equal(sm.notch('key', 'bm', 1), 'f#m');
    assert.equal(sm.notch('key', 'd:dorian', 1), 'a:dorian', 'in its mode');
    assert.equal(sm.notch('key', 'd:dorian', -1), 'g:dorian');
    let k = 'am';
    for (let i = 0; i < 12; i++) k = sm.notch('key', k, 1);
    assert.equal(k, 'am', 'twelve fifths are the way round');
    assert.equal(sm.notch('step', '+1', 1), '~');
    assert.equal(sm.notch('step', '~', -1), '+1');
    assert.deepEqual(sm.notch('forms', ['seeded', 'rondo', 'fugue'], 1), ['rondo', 'fugue', 'seeded']);
    assert.deepEqual(sm.notch('forms', ['seeded', 'rondo', 'fugue'], -1), ['fugue', 'seeded', 'rondo']);
    assert.deepEqual(sm.notch('forms', ['seeded'], 1), ['passacaglia'], 'one form steps through the seven, in their order');
    assert.deepEqual(sm.notch('forms', ['seeded'], -1), ['cross'], 'and back, round');
    assert.deepEqual(sm.notch('forms', ['cross'], 1), ['seeded']);
    assert.deepEqual(sm.notch('forms', ['rondo'], -1), ['canon']);
    let f = ['seeded'];
    for (let i = 0; i < sm.FORMS.length; i++) f = sm.notch('forms', f, 1);
    assert.deepEqual(f, ['seeded'], 'seven notches are the way round');
    assert.deepEqual(sm.FORMS, ['seeded', 'passacaglia', 'canon', 'rondo', 'fugue', 'theme-and-variations', 'cross']);
    assert.equal(sm.notch('length', 'standard', 1), 'long');
    assert.equal(sm.notch('length', 'standard', -1), 'short');
    assert.equal(sm.notch('length', 'long', 1), null);
    assert.equal(sm.notch('genre', 'techno', 1), null, 'genre is never a notch in phase 1');
    const knobs = sm.parseStation(sm.DEFAULT_STATION).knobs;
    const opts = sm.neighbourOptions(knobs);
    assert.deepEqual(opts.map((o) => `${o.knob}${o.dir}`), ['seed+1', 'seed-1', 'step+1', 'forms+1', 'forms-1', 'tempo+1', 'tempo-1', 'key+1', 'key-1', 'length+1', 'length-1']);
    const one = sm.neighbourOptions({ ...knobs, forms: ['seeded'] }).filter((o) => o.knob === 'forms');
    assert.deepEqual(one.map((o) => o.value), [['passacaglia'], ['cross']], 'a station without a forms line has forms neighbours too (nudges, Scan)');
    const two = sm.neighbourOptions({ ...knobs, forms: ['seeded', 'cross'], length: 'long' });
    assert.equal(two.filter((o) => o.knob === 'forms').length, 1, 'two forms rotate the same way either way: one neighbour');
    assert.deepEqual(two.filter((o) => o.knob === 'length').map((o) => o.value), ['standard'], 'long has one neighbour');
  });

  test('radio: a lock holds a knob: retuning it is refused, here and in the answer, and no neighbour or scan turns it', () => {
    const knobs = sm.parseStation(sm.DEFAULT_STATION).knobs;
    const r = sm.retune(knobs, { tempo: '+1' }, ['tempo']);
    assert.equal(r.ok, false);
    assert.match(r.error, /tempo is locked/);
    assert.equal(sm.retune(knobs, { tempo: 140 }, ['tempo']).ok, false, 'a value too');
    assert.deepEqual(sm.retune(knobs, { tempo: '+1' }, ['key']).knobs.tempo, 130, 'another knob\'s lock does not hold it');
    assert.equal(sm.retune(knobs, { genre: '+1' }).ok, false, 'genre by a notch is refused');
    assert.equal(sm.retune(knobs, { genre: 'house' }).knobs.genre, 'house', 'genre by a value is a retune');
    assert.equal(sm.retune(knobs, { genre: 'polka' }).ok, false, 'a genre is one of the generator\'s');
    // an explicit step is `seed=+N` or `~`; "+1" is a notch, which on a +3 station toggles to ~
    const plus3 = { ...knobs, step: '+3' };
    assert.equal(sm.retune(plus3, { step: '+1' }).knobs.step, '~');
    assert.equal(sm.retune(plus3, { step: 'seed=+1' }).knobs.step, '+1');
    assert.equal(sm.retune(knobs, { step: 'seed=+3' }).knobs.step, '+3');
    assert.equal(sm.retune(plus3, { step: '~' }).knobs.step, '~');
    assert.equal(sm.retune(plus3, { step: 'seed=~' }).knobs.step, '~');
    assert.equal(sm.retune(knobs, { step: '+3' }).ok, false, 'a bare +3 is neither a notch nor a value');
    assert.equal(sm.retune(knobs, { step: 'seed=+0' }).ok, false);
    assert.equal(sm.stepRetuneValue('+3'), 'seed=+3');
    assert.equal(sm.stepRetuneValue('+1'), 'seed=+1');
    assert.equal(sm.stepRetuneValue('~'), '~');
    assert.equal(sm.retune(knobs, { tempo: 301 }).ok, false);
    assert.equal(sm.retune(knobs, { forms: ['seeded', 'gen'] }).ok, false, '`gen` is not a form name (seeded is)');
    assert.equal(sm.retune(knobs, { wobble: 1 }).ok, false);
    const opts = sm.neighbourOptions(knobs, ['tempo', 'key', 'seed']);
    assert.ok(opts.length > 0 && opts.every((o) => !['tempo', 'key', 'seed', 'genre'].includes(o.knob)), JSON.stringify(opts));
    const st = tuned(sm.DEFAULT_STATION, 5, { locks: ['tempo'] });
    assert.deepEqual(sm.retuneRequest(st, { tempo: '-1' }).ok, false, 'the page refuses before it asks');
    const a = mockStation({ station: st.text, n: 5, retune: { tempo: '-1' }, locks: ['tempo'] });
    assert.equal(a.ok, false, 'and the answer refuses it too');
    assert.match(a.error, /locked/);
    const nb = answered({ station: st.text, n: 5, locks: ['tempo', 'key'], neighbours: true }).neighbours;
    assert.ok(nb.length && nb.every((x) => x.knob !== 'tempo' && x.knob !== 'key' && x.knob !== 'genre'), nb.map((x) => x.knob).join());
    for (const x of nb) assert.equal(x.track.n, 5, 'each neighbour comes with its track at n');
    assert.deepEqual(sm.toggleLock(['key'], 'tempo'), ['tempo', 'key'], 'the locks, in the knobs\' order');
    assert.deepEqual(sm.toggleLock(['tempo', 'key'], 'tempo'), ['key']);
    let all = { ...st, locks: [] };
    for (const k of sm.KNOBS) all = { ...all, locks: sm.toggleLock(all.locks, k) };
    assert.deepEqual(all.locks, sm.KNOBS);
    assert.equal(sm.scanRequest(all).ok, false, 'with every knob locked there is nothing to scan');
  });

  test('radio: the request JSON, and applying an answer: now playing is track N, up next N+1, the segue between', () => {
    const s0 = sm.initialState({ n: 7 });
    assert.deepEqual(sm.stationRequest(s0), { station: sm.DEFAULT_STATION, n: 7, count: 2, segue: true, check: false });
    // a `~` station reaches position 10000: the count never asks past it; a +N station has any position
    assert.equal(sm.MAX_N_WALK, 10000);
    assert.equal(sm.stationRequest({ ...s0, n: 9999 }).count, 2);
    assert.equal(sm.stationRequest({ ...s0, n: 10000 }).count, 1);
    assert.equal(sm.stationRequest({ ...s0, knobs: { ...s0.knobs, step: '+1' }, n: 10000 }).count, 2);
    assert.equal(sm.retuneRequest({ ...s0, knobs: { ...s0.knobs, step: '+1' }, n: 10000 }, { step: '~' }).request.count, 1, 'the step a retune makes counts');
    assert.equal(mockStation({ station: sm.DEFAULT_STATION, n: 10000, count: 2 }).ok, false, 'past 10000 is refused');
    const last = answered({ station: sm.DEFAULT_STATION, n: 10000, count: 1, segue: true });
    assert.deepEqual([last.tracks.length, last.segues.length], [1, 0], 'the last position has no segue out of it');
    assert.deepEqual(sm.stationRequest({ ...s0, segues: false, locks: ['key'] }, { retune: { tempo: 130 }, neighbours: true, check: true, count: 1 }),
      { station: sm.DEFAULT_STATION, n: 7, count: 1, segue: false, check: true, retune: { tempo: 130 }, locks: ['key'], neighbours: true });
    const ans = answered(sm.stationRequest(s0));
    assert.equal(ans.version, 'stations/1');
    assert.equal(ans.station.version, 'stations/1');
    assert.deepEqual(ans.station.forms, ['seeded', 'passacaglia', 'rondo', 'fugue']);
    assert.ok(sm.validValue('key', ans.station.key) && ans.station.start_cid, 'the station object says its key and where the walk starts');
    const { state, error } = sm.applyAnswer(s0, ans);
    assert.equal(error, null);
    assert.equal(state.n, 7);
    assert.equal(state.cid, ans.station.cid);
    assert.equal(state.now.n, 7);
    assert.equal(state.now.form, 'fugue', 'track 7 plays forms[7 mod 4]');
    assert.equal(state.next.n, 8);
    assert.equal(state.next.form, 'seeded');
    assert.equal(state.next.parent, state.now.cid, 'a track names the one before it');
    assert.deepEqual([state.segue.from, state.segue.to, state.segue.form], [7, 8, 'cross']);
    assert.match(state.segue.text, /arrange from template\(cross, @\w+, a=gen@(\d+) techno seed=\d+, b=gen@\1 techno seed=\d+\)/);
    assert.match(state.segue.phrase, /^@/);
    // an error answer leaves the station as it was, and says why at the line
    const bad = sm.applyAnswer(state, mockStation({ station: 'station {\n  from gen@2 techno seed=1 bpm=90\n}\n' }));
    assert.equal(bad.state.cid, state.cid);
    assert.equal(bad.state.now, state.now);
    assert.match(bad.error.message, /takes no `bpm=`/);
    assert.equal(bad.error.diagnostics[0].line, 2);
    assert.match(sm.applyAnswer(state, null).error.message, /not one/);
    // stepping: forward, back, never below 0, a `~` station no further than its walk
    assert.equal(sm.stepBy(state, 1).n, 8);
    assert.equal(sm.stepBy(state, -1).n, 6);
    assert.equal(sm.stepTo(state, -3).n, 0);
    assert.equal(sm.stepTo(state, 10 ** 9).n, sm.MAX_N_WALK);
    assert.equal(sm.stepTo(state, 7), state, 'the same position is the same state');
    assert.equal(sm.stepBy(state, 1).now, null, 'a new position is asked for again');
    const adv = sm.advance(state);
    assert.equal(adv.n, 8);
    assert.equal(adv.now, state.next, 'what was up next is now playing');
    // the locks are the page's: a lock toggled while a request was out is not undone by its answer
    const asked = sm.stationRequest(state);
    const toggled = { ...state, locks: sm.toggleLock(state.locks, 'key') };
    assert.deepEqual(sm.applyAnswer(toggled, answered(asked)).state.locks, ['key']);
    assert.deepEqual(sm.applyAnswer({ ...state, locks: [] }, answered({ ...asked, locks: ['tempo'] })).state.locks, []);
  });

  test('radio: a retune keeps N: the new station\'s track N plays, and its text and CID are the new station\'s', () => {
    const st = tuned(sm.DEFAULT_STATION, 9);
    for (const [changes, knob, want] of [[{ tempo: '+1' }, 'tempo', 130], [{ key: '-1' }, 'key', 'dm'], [{ genre: 'house' }, 'genre', 'house'], [{ seed: '-1' }, 'seed', '41'], [{ step: '+1' }, 'step', '+1'], [{ forms: '+1' }, 'forms', ['passacaglia', 'rondo', 'fugue', 'seeded']], [{ length: 'short' }, 'length', 'short']]) {
      const r = sm.retuneRequest(st, changes);
      assert.equal(r.ok, true, r.error);
      assert.equal(r.request.n, 9, 'the request asks at the same n');
      assert.deepEqual(r.request.retune, changes);
      assert.deepEqual(r.knobs[knob], want, knob);
      const next = sm.applyAnswer(st, answered(r.request)).state;
      assert.equal(next.n, 9, `${knob}: N is kept`);
      assert.equal(next.now.n, 9);
      assert.deepEqual(next.knobs[knob], want, `${knob}: the answer's station is retuned`);
      assert.notEqual(next.cid, st.cid, `${knob}: a new station, a new CID`);
      assert.ok(sm.parseStation(next.text).ok, 'its text is a station');
    }
    // tempo and key: the station's, on every track (the from call's own when the text does not say them)
    const plain = tuned('station {\n  from gen@2 house seed=7\n}\n', 3);
    assert.equal(plain.knobs.tempo, 124);
    assert.match(plain.now.text, /\ntempo 124\nkey c\narrange from gen@2 house seed=10\n/);
    const up = sm.applyAnswer(plain, answered(sm.retuneRequest(plain, { tempo: '+1' }).request)).state;
    assert.match(up.text, /^tempo 126$/m, 'a notch on an unsaid tempo writes it');
    assert.doesNotMatch(up.text, /^key /m, 'and leaves the key unsaid');
  });

  test('radio: the walk: +n counts on in O(1), ~ draws each seed from the CID of the track before\'s generator call', () => {
    const k = { genre: 'techno', seed: '4294967290', step: '+3', forms: ['seeded'], tempo: null, key: null, length: 'standard' };
    assert.equal(sm.seedAt(k, 'gen@2', 0, cidOf), '4294967290');
    assert.equal(sm.seedAt(k, 'gen@2', 2, cidOf), '0', 's_N = (s_0 + n N) mod 2^32');
    assert.equal(sm.seedAt({ ...k, seed: 'sunrise' }, 'gen@2', 0, cidOf), 'sunrise', 'track 0 keeps the word');
    assert.equal(sm.seedAt({ ...k, seed: 'sunrise' }, 'gen@2', 1, cidOf), String((sm.seedValue('sunrise') + 3) % 2 ** 32));
    const w = { ...k, seed: '42', step: '~' };
    const s1 = sm.seedAt(w, 'gen@2', 1, cidOf);
    assert.equal(s1, String(sm.fnv1a32(cidOf('arrange from gen@2 techno seed=42\n'))));
    const memo = [];
    assert.equal(sm.seedAt(w, 'gen@2', 3, cidOf, memo), String(sm.fnv1a32(cidOf(`arrange from gen@2 techno seed=${sm.seedAt(w, 'gen@2', 2, cidOf)}\n`))));
    assert.equal(memo.length, 4, 'the walk is kept');
    assert.notEqual(sm.seedAt({ ...w, length: 'long' }, 'gen@2', 1, cidOf), s1, 'the length is in the walk\'s call');
    assert.equal(sm.seedAt({ ...w, forms: ['cross', 'fugue'] }, 'gen@2', 1, cidOf), s1, 'the forms are not');
    assert.throws(() => sm.seedAt(w, 'gen@2', sm.MAX_N_WALK + 1, cidOf), /at most/);
    // the forms in turn; the theme is the chapter's first seed; the sparse genres' bindings say part=melody
    const st = tuned('station {\n  from gen@2 jazz seed=5\n  forms seeded rondo cross\n}\n', 4, {});
    assert.equal(st.now.form, 'rondo', 'track 4 plays forms[4 mod 3]');
    assert.equal(st.now.theme, 8, 'chapter 1 begins at track 3: its theme is s_3');
    assert.match(st.now.text, /template\(rondo, @\w+, refrain=gen@2 jazz seed=8, episodes=gen@2 jazz seed=9 part=melody\)/);
    assert.match(st.next.text, /template\(cross, @\w+, a=gen@2 jazz seed=8 part=melody, b=gen@2 jazz seed=10 part=melody\)/);
    assert.match(st.now.text, /^#! station: z\w+ track 4\n#! from: next\(z\w+\) seed=\+1\n/, 'the provenance header');
    // canon writes its roles subject first; the phrase is line s_N mod 46
    const env = { generator: 'gen@2', genre: 'techno', length: 'standard' };
    assert.equal(sm.formCall('canon', env, '1', '2', '@p'), 'template(canon, @p, subject=gen@2 techno seed=2, ground=gen@2 techno seed=1)');
    assert.equal(sm.formCall('passacaglia', env, '1', '2', '@p'), 'template(passacaglia, @p, ground=gen@2 techno seed=1, upper=gen@2 techno seed=2)');
    assert.equal(sm.PHRASES, 46);
    assert.equal(sm.phraseIndex('46'), 0);
    assert.equal(sm.phraseIndex('47'), 1);
    // what the mock answers plays in the mock: one section, so a track ends
    for (const t of [st.now, st.next, st.segue]) {
      const c = mockCheck(t.text);
      assert.equal(c.ok, true, t.text);
      assert.ok(c.song_bars > 0 && c.sections.length === 1, JSON.stringify(c.sections));
    }
  });

  test('radio: the genre picker shows the station\'s genre, its lock, and a "next genre" picked from the CID and N', () => {
    const st = tuned(sm.DEFAULT_STATION, 7);
    const rnd = Math.random;
    Math.random = () => { throw new Error('next genre used Math.random'); };
    try {
      const g = sm.genreBar(st);
      assert.equal(g.value, 'techno');
      assert.equal(g.label, 'techno');
      assert.deepEqual(g.options, sm.SEEDED_GENRES, 'the seeded generator\'s genres');
      assert.equal(g.locked, false);
      assert.equal(g.disabled, false);
      assert.equal(g.lockLabel, 'Lock genre');
      assert.ok(sm.SEEDED_GENRES.includes(g.next) && g.next !== 'techno', g.next);
      assert.equal(g.next, sm.nextGenre('techno', st.cid, 7), 'the same station at the same position goes to the same genre');
      assert.match(g.nextTitle, new RegExp(`^Next genre: ${g.next}`));
      // a genre the generator gained later (acid) is reached, and moves only the picks that go to it
      const founding = sm.SEEDED_GENRES.slice(0, sm.FIRST_GENRES);
      const later = sm.SEEDED_GENRES.slice(sm.FIRST_GENRES);
      assert.equal(founding.at(-1), 'metal', 'the 19 genres next genre began with: a new one goes last');
      assert.ok(later.includes('acid') && sm.validValue('genre', 'acid') && g.options.includes('acid'));
      const picks = Array.from({ length: 2000 }, (_, n) => [sm.nextGenre('techno', st.cid, n), sm.nextGenre('techno', st.cid, n, founding)]);
      for (const x of sm.SEEDED_GENRES) if (x !== 'techno') assert.ok(picks.some(([p]) => p === x), `next genre reaches ${x}`);
      for (const [p, before] of picks) assert.ok(p === before || later.includes(p), `${before} became ${p}`);
      // pinned, with the Android app's StationGenreTest
      const cid = 'z4EBG9j79FsQaBchMGcKHL55KLeH6FjsjLQ7V1AE9oj2PencNUE';
      assert.deepEqual([0, 1, 2, 7, 41].map((n) => sm.nextGenre('techno', cid, n)), ['garage', 'trap', 'bossa', 'synthwave', 'acid']);
      assert.deepEqual([0, 7].map((n) => sm.nextGenre('acid', cid, n)), ['electro', 'metal']);
      const nexts = new Set(Array.from({ length: 40 }, (_, n) => sm.nextGenre('techno', st.cid, n)));
      assert.ok(nexts.size > 4, `N moves the pick about (${nexts.size} different)`);
      assert.ok(!nexts.has('techno'), 'never the genre it is on');
      // the pick is a retune by value that keeps N and needs no Tune press: the request the page sends
      const r = sm.retuneRequest(st, { genre: g.next });
      assert.equal(r.ok, true, r.error);
      assert.deepEqual(r.request.retune, { genre: g.next });
      assert.equal(r.request.n, 7);
      const after = sm.applyAnswer(st, answered(r.request)).state;
      assert.equal(after.knobs.genre, g.next);
      assert.equal(after.n, 7, 'the position stays');
      assert.equal(sm.genreBar(after).value, g.next);
      // locked: nothing can be picked, and the lock says how to undo it
      const held = sm.genreBar({ ...st, locks: ['genre'] });
      assert.equal(held.locked, true);
      assert.equal(held.disabled, true);
      assert.equal(held.nextDisabled, true);
      assert.match(held.why, /locked/);
      assert.equal(held.lockLabel, 'Unlock genre');
      assert.equal(sm.retuneRequest({ ...st, locks: ['genre'] }, { genre: 'house' }).ok, false, 'and the page refuses it too');
      // before the first answer, and while a retune is out
      assert.equal(sm.genreBar(sm.initialState()).disabled, true);
      assert.equal(sm.genreBar(sm.initialState()).label, 'techno', 'the text\'s genre, before the answer');
      assert.equal(sm.genreBar(st, { waiting: true }).disabled, true);
      // a station on a genre the list does not have still shows it, first
      const odd = sm.genreBar({ ...st, knobs: { ...st.knobs, genre: 'polka' } });
      assert.equal(odd.options[0], 'polka');
      assert.equal(odd.options.length, sm.SEEDED_GENRES.length + 1);
      assert.equal(sm.nextGenre('techno', 'x', 0, ['techno']), null, 'nothing else left');
    } finally {
      Math.random = rnd;
    }
  });

  test('radio: scan is a notch along an unlocked knob, picked from the station\'s CID and N, never Math.random', () => {
    const st = tuned(sm.DEFAULT_STATION, 11);
    const rnd = Math.random;
    Math.random = () => { throw new Error('scan used Math.random'); };
    try {
      const a = sm.scanRequest(st);
      const b = sm.scanRequest(st);
      assert.equal(a.ok, true, a.error);
      assert.deepEqual(a, b, 'the same station at the same position scans the same way');
      assert.equal(a.request.n, 11, 'and keeps N');
      const opts = sm.neighbourOptions(st.knobs, st.locks);
      assert.ok(opts.some((o) => o.knob === a.pick.knob && o.dir === a.pick.dir));
      assert.deepEqual(a.request.retune, { [a.pick.knob]: a.pick.dir });
      assert.equal(sm.scanPick(st.cid, 11, opts), opts[sm.fnv1a32(`${st.cid}#11`) % opts.length]);
      const picks = new Set(Array.from({ length: 40 }, (_, n) => JSON.stringify(sm.scanPick(st.cid, n, opts))));
      assert.ok(picks.size > 3, `N moves the pick about (${picks.size} different)`);
      const locked = sm.scanRequest({ ...st, locks: ['seed', 'tempo', 'key'] });
      assert.ok(!['seed', 'tempo', 'key', 'genre'].includes(locked.pick.knob), locked.pick.knob);
      const next = sm.applyAnswer(st, answered(a.request)).state;
      assert.equal(next.n, 11);
      assert.notEqual(next.cid, st.cid);
    } finally {
      Math.random = rnd;
    }
  });

  test('radio: the share URL /radio?s=<text or CID>&n=N goes round', () => {
    const st = tuned(sm.DEFAULT_STATION, 12);
    const u = sm.shareUrl(st);
    assert.match(u, /^\/radio\?s=[^&]+&n=12$/);
    const back = sm.parseShare(new URL(u, 'http://127.0.0.1').search);
    assert.equal(back.text, st.text, 'the text, newlines, `#!`, `+`, `~` and all');
    assert.equal(back.n, 12);
    assert.equal(sm.initialState(back).n, 12);
    const tricky = { ...st, text: '#! name: a+b & c=d # e\nstation {\n  from gen@2 techno seed=1\n  next seed=+2\n}\n', n: 0 };
    assert.equal(sm.parseShare(new URL(sm.shareUrl(tricky), 'http://x').search).text, tricky.text);
    const byCid = sm.shareUrl(st, { byCid: true });
    assert.equal(byCid, `/radio?s=${st.cid}&n=12`);
    assert.deepEqual(sm.parseShare(byCid.slice('/radio'.length)), { cid: st.cid, n: 12 });
    assert.deepEqual(sm.parseShare('?n=-4'), { n: 0 }, 'no station: the page plays its default');
    assert.deepEqual(sm.parseShare('s=&n=x'), { n: 0 });
    assert.equal(sm.parseShare(new URLSearchParams({ s: 'x'.repeat(40000), n: '1' })).text, undefined, 'a text past the bound is not taken');
  });

  test('radio: the facade\'s station is the module\'s beatscript_station (the mock\'s here), and the mock answers the contract', () => {
    const f = makeFacade(mockMod);
    assert.equal(typeof f.station, 'function');
    assert.equal(makeFacade({ ...mockMod, beatscript_station: undefined }).station, null, 'a module without it: the page asks the server');
    const req = { station: sm.DEFAULT_STATION, n: 2, count: 3, segue: true, check: true, neighbours: true };
    const a = f.station(req);
    assert.deepEqual(a, mockStation(req), 'deterministic');
    assert.deepEqual(Object.keys(a), ['ok', 'version', 'station', 'n', 'tracks', 'segues', 'neighbours', 'retuned', 'locks', 'diagnostics']);
    assert.deepEqual(Object.keys(a.station), ['text', 'cid', 'version', 'genre', 'generator', 'seed', 'step', 'forms', 'tempo', 'key', 'length', 'start_cid']);
    assert.deepEqual(a.tracks.map((t) => t.n), [2, 3, 4]);
    assert.deepEqual(a.segues.map((s) => [s.from, s.to]), [[2, 3], [3, 4], [4, 5]]);
    for (const t of a.tracks) {
      assert.deepEqual(Object.keys(t), ['n', 'seed', 'theme', 'form', 'phrase', 'text', 'cid', 'parent', 'check']);
      assert.deepEqual(Object.keys(t.check), ['ok', 'expanded_cid', 'bars', 'seconds', 'errors']);
      assert.equal(t.cid, cidOf(t.text), 'a track\'s CID is its text\'s');
      assert.equal(t.check.ok, true);
    }
    assert.equal(mockStation({ station: sm.DEFAULT_STATION, n: 0 }).tracks[0].parent, undefined, 'track 0 has no parent');
    for (const bad of [{ station: sm.DEFAULT_STATION, n: -1 }, { station: sm.DEFAULT_STATION, count: 17 }, { station: sm.DEFAULT_STATION, locks: ['wobble'] }, { station: sm.DEFAULT_STATION, n: sm.MAX_N_WALK + 1 }, '{not json']) {
      const r = mockStation(bad);
      assert.equal(r.ok, false, JSON.stringify(bad));
      assert.equal(typeof r.error, 'string');
      assert.ok(Array.isArray(r.diagnostics));
    }
  });
}

// ---------------------------------------------------------------------------------------------------------------
// the rename (btw -> beatscript) and BeatScript 2: the module's names (and the old ones, for a release), the legacy shim
// wasm/btw.js, the preference keys, window.__beatscript, the version line of what the page writes
// (rename-to-beatscript: keep. These tests name the old names on purpose.)
// ---------------------------------------------------------------------------------------------------------------

const repo = path.join(here, '..', '..');
const { FEATURES, LEGACY, featuresOf, exportOf } = await J('wasm.js');

/** What djweb exports to JS (crates/djweb/src/lib.rs: each `#[wasm_bindgen] pub fn` and `pub struct`), the module's names. */
function djwebExports() {
  const src = fs.readFileSync(path.join(repo, 'crates', 'djweb', 'src', 'lib.rs'), 'utf8');
  return [...src.matchAll(/#\[wasm_bindgen\]\s*pub (?:fn|struct) ([A-Za-z0-9_]+)/g)].map((m) => m[1]);
}

/** The exports of the module the release before the rename shipped (djweb at c943a28): what a tab left open calls. */
const OLD_EXPORTS = ['btw_check', 'btw_fmt', 'btw_expand', 'btw_generate', 'btw_know', 'btw_instruments', 'btw_open', 'btw_share', 'btw_generation', 'btw_highlight', 'btw_cheatsheet', 'btw_build_info', 'BtwRun', 'BtwLs'];

test('rename: djweb exports only the new names, and each had an old one the facade and the shim know', () => {
  const names = djwebExports();
  assert.ok(names.length >= 14, names.join(' '));
  assert.ok(names.every((n) => /^(beatscript_|Beatscript)/.test(n)), `djweb's own exports are all beatscript_* / Beatscript*: ${names.join(' ')}`);
  // every old export is a new one under LEGACY, and back
  for (const old of OLD_EXPORTS) {
    const now = Object.keys(LEGACY).find((k) => LEGACY[k] === old);
    assert.ok(now && names.includes(now), `${old} is ${now}, which djweb exports`);
  }
  // an export added after the rename has no old name (the legacy shim's tab predates it)
  const AFTER_RENAME = ['beatscript_write_eq', 'beatscript_speech', 'beatscript_audio', 'beatscript_timeline_view', 'beatscript_ruler_step', 'beatscript_snap_bar', 'beatscript_bar_seconds', 'BeatscriptTimeline', 'BeatscriptClock', 'beatscript_beats_per_bar'];
  for (const n of names) assert.ok(LEGACY[n] || AFTER_RENAME.includes(n), `${n} has its old name in LEGACY`);
});

test('wasm facade: every feature the page looks for is found in the module djweb builds; a required one missing is an error at load', () => {
  const names = djwebExports();
  const stub = Object.fromEntries(names.map((n) => [n, n.startsWith('Beatscript') ? class {} : () => '{}']));
  const f = featuresOf(stub);
  // every feature, the radio's station too (djweb exports beatscript_station): anything missing is a feature turned off
  assert.deepEqual(f.missing, []);
  assert.deepEqual(f.missingRequired, []);
  for (const [feature, [name]] of Object.entries(FEATURES)) assert.ok(names.includes(name), `${feature}: djweb exports ${name}`);
  const facade2 = makeFacade(stub);
  for (const k of ['know', 'generate', 'ls']) assert.equal(typeof facade2[k], 'function', `${k} is on`);
  assert.equal(typeof facade2.station, 'function');
  // a module whose Timeline predates the engine's clock (its JS and wasm deployed apart) says so, in words, never a tempo of ours
  assert.throws(() => facade2.newTimeline('tempo 120\n').clock(), /predates the engine's clock \(BeatscriptClock\): reload/);
  // the module of the release before, under its old names: the same features
  // (less those added after the rename: an old module has no beatscript_speech, and the page plays without them; nor the
  // Timeline's view, and the Timeline says to reload)
  const added = ['speech', 'audio', 'writeEq', 'timelineView', 'rulerStep', 'snapBar', 'barSeconds', 'newTimeline', 'clockFromData', 'beatsPerBar'];
  const old = Object.fromEntries(names.filter((n) => LEGACY[n]).map((n) => [LEGACY[n], stub[n]]));
  assert.deepEqual(featuresOf(old).found, f.found.filter((k) => !added.includes(k)));
  for (const k of added) assert.equal(FEATURES[k][1], false, `${k} is optional: a module from before it still loads`);
  assert.equal(exportOf(old, 'beatscript_check'), stub.beatscript_check);
  // a module without a required export is refused, by name, never a page that quietly cannot check
  assert.throws(() => makeFacade({ ...stub, beatscript_check: undefined }), /lacks check \(beatscript_check\)/);
  assert.throws(() => makeFacade({}), /lacks check \(beatscript_check\), fmt/);
});

test('real wasm: the built module has every feature the page looks for', { skip: !realWasm }, () => {
  const f = featuresOf(realMod);
  assert.deepEqual(f.missing, []);
  for (const old of OLD_EXPORTS) assert.equal(realMod[old], undefined, `the module itself has no ${old} (the shim has)`);
});

test('the build host must test the real module: BEATSCRIPT_REQUIRE_WASM=1 and no site/web/wasm/beatscript.js is a failure, not a skip', () => {
  if (process.env.BEATSCRIPT_REQUIRE_WASM === '1') assert.ok(realWasm, 'BEATSCRIPT_REQUIRE_WASM=1 but site/web/wasm/beatscript.js is not built: scripts/build-web-wasm.sh site/web/wasm');
  // a build from before the rename (btw.js + btw_bg.wasm, no beatscript.js) is a stale directory, not a reason to fall back to the mock
  const dir = path.join(web, 'wasm');
  const stale = fs.existsSync(path.join(dir, 'btw_bg.wasm')) && !fs.existsSync(path.join(dir, 'beatscript_bg.wasm'));
  assert.ok(!stale, 'site/web/wasm holds the module under its old names (btw_bg.wasm) and not beatscript_bg.wasm: rebuild it with scripts/build-web-wasm.sh site/web/wasm');
});

/** site/web/wasm-legacy/btw.js beside a stand-in beatscript.js that exports djweb's names (and the engine's), in a scratch dir. */
async function legacyShim() {
  // (the real path: on macOS the temp dir is a symlink, /var -> /private/var, and a module URL is resolved through it)
  const dir = fs.realpathSync(fs.mkdtempSync(path.join((await import('node:os')).tmpdir(), 'beatscript-shim-')));
  const names = djwebExports();
  const lines = [
    'export const calls = [];',
    'export default async function init(arg) { calls.push(["init", arg]); return "init"; }',
    'export function initSync(arg) { calls.push(["initSync", arg]); return "initSync"; }',
    // the engine's exports never said btw: they pass through as they are
    'export class Dj {}', 'export class DjComposer {}', 'export function engine_version() { return "e"; }',
    ...names.map((n) => (n.startsWith('Beatscript') ? `export class ${n} {}` : `export function ${n}() { return ${JSON.stringify(n)}; }`)),
  ];
  fs.writeFileSync(path.join(dir, 'beatscript.js'), lines.join('\n') + '\n');
  fs.copyFileSync(path.join(web, 'wasm-legacy', 'btw.js'), path.join(dir, 'btw.js'));
  const shim = await import(pathToFileURL(path.join(dir, 'btw.js')).href);
  const now = await import(pathToFileURL(path.join(dir, 'beatscript.js')).href);
  return { dir, shim, now };
}

test('legacy shim: wasm/btw.js exports every old name as the new export, passes the engine\'s through, and makes a working facade', async () => {
  const { shim, now } = await legacyShim();
  for (const old of OLD_EXPORTS) {
    const name = Object.keys(LEGACY).find((k) => LEGACY[k] === old);
    assert.equal(shim[old], now[name], `btw.js ${old} is beatscript.js ${name}`);
  }
  for (const n of djwebExports()) assert.equal(shim[n], now[n], `${n} too, under its own name`);
  for (const n of ['Dj', 'DjComposer', 'engine_version']) assert.equal(shim[n], now[n]);
  // the page's facade over the shim finds what it found over the module
  assert.deepEqual(featuresOf(shim).found, featuresOf(now).found);
  // the shim's alias list is LEGACY's (one list of old names, spelled twice: keep them equal)
  const src = fs.readFileSync(path.join(web, 'wasm-legacy', 'btw.js'), 'utf8');
  const aliases = Object.fromEntries([...src.matchAll(/^\s*(\w+) as (\w+),$/gm)].map((m) => [m[1], m[2]]));
  const { beatscript_station: _station, ...known } = LEGACY;
  assert.deepEqual(aliases, known);
  assert.match(src, /rename-to-beatscript: keep/);
});

test('legacy shim: init loads beatscript_bg.wasm in place of the old file, and passes anything else through; initSync passes a module through', async () => {
  const { dir, shim, now } = await legacyShim();
  const fresh = pathToFileURL(path.join(dir, 'beatscript_bg.wasm')).href;
  const last = () => now.calls[now.calls.length - 1];
  // the old page: `default({ module_or_path: '<site>/wasm/btw_bg.wasm' })`
  assert.equal(await shim.default({ module_or_path: 'https://beatscript.app/wasm/btw_bg.wasm' }), 'init');
  assert.equal(String(last()[1].module_or_path), fresh);
  await shim.default(new URL('https://beatscript.app/wasm/btw_bg.wasm?v=2'));
  assert.equal(String(last()[1].module_or_path), fresh, 'a URL object, with a query: still the old file');
  await shim.default('../wasm/btw_bg.wasm');
  assert.equal(String(last()[1].module_or_path), fresh);
  await shim.default();
  assert.equal(String(last()[1].module_or_path), fresh, 'no argument: the module beside the shim');
  await shim.default({ module_or_path: 'https://beatscript.app/wasm/beatscript_bg.wasm' });
  assert.equal(last()[1].module_or_path, 'https://beatscript.app/wasm/beatscript_bg.wasm');
  // initSync: a compiled module of this build goes through (a tiny valid module stands in)
  const tiny = new WebAssembly.Module(new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0]));
  assert.equal(shim.initSync({ module: tiny }), 'initSync');
  assert.equal(last()[1].module, tiny);
  // a module of the old build (it exports btw_check) is said to be one, not handed to glue it does not fit
  const oldBuild = new WebAssembly.Module(new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0, 1, 4, 1, 96, 0, 0, 3, 2, 1, 0, 7, 13, 1, 9, 98, 116, 119, 95, 99, 104, 101, 99, 107, 0, 0, 10, 4, 1, 2, 0, 11]));
  assert.deepEqual(WebAssembly.Module.exports(oldBuild).map((e) => e.name), ['btw_check']);
  assert.throws(() => shim.initSync({ module: oldBuild }), /before the rename.*reload/);
  await shim.default({ module_or_path: oldBuild });
  assert.equal(String(last()[1].module_or_path), fresh, 'init swaps an old module for the new file');
});

test('prefs: a preference is read under its BeatScript key, else under its key before the rename (copied over); none is lost', async () => {
  const prefs = await J('prefs.js');
  const mem = new Map();
  const st = { getItem: (k) => (mem.has(k) ? mem.get(k) : null), setItem: (k, v) => mem.set(k, String(v)), removeItem: (k) => mem.delete(k) };
  assert.deepEqual(JSON.parse(JSON.stringify(prefs.PREFS)), {
    follow: ['beatscript-follow', 'btw-follow'], level: ['beatscript-level', 'btw-level'],
    betaEmail: ['beatscript_beta_email', 'btw_beta_email'],
    source: ['beatscript-source', 'btw-source'], autoMaster: ['beatscript.autoMaster', 'btw.autoMaster'], listenerEq: ['beatscript.listenerEq', 'btw.listenerEq'], radioMode: ['beatscript.radioMode', 'btw.radioMode'],
    editorView: ['beatscript.editorView', 'btw.editorView'],
    blocksFormatNoted: ['beatscript.blocksFormatNoted', 'btw.blocksFormatNoted'],
    blocksTheme: ['beatscript.blocksTheme', 'btw.blocksTheme'], blocksSound: ['beatscript.blocksSound', 'btw.blocksSound'],
    codeSeen: ['beatscript.codeSeen', 'btw.codeSeen'],
    storeNoted: ['beatscript.storeNoted', 'btw.storeNoted'],
    drawerWidth: ['beatscript.drawerWidth', 'btw.drawerWidth'],
  });
  // only the old key (a browser that used the page before the deploy): read, copied to the new key, the old one left
  for (const [name, [key, legacy]] of Object.entries(prefs.PREFS)) {
    mem.clear();
    mem.set(legacy, `v-${name}`);
    assert.equal(prefs.prefGet(name, 'dflt', st), `v-${name}`);
    assert.equal(mem.get(key), `v-${name}`, `${name}: written under ${key}`);
    assert.equal(mem.get(legacy), `v-${name}`, `${name}: ${legacy} is left (a rollback still finds it)`);
    // a later change is the new key's, and the new key wins
    prefs.prefSet(name, 'later', st);
    assert.equal(prefs.prefGet(name, 'dflt', st), 'later');
    assert.equal(mem.get(legacy), `v-${name}`);
  }
  // neither: the default, and nothing written
  mem.clear();
  assert.equal(prefs.prefGet('level', '0.8', st), '0.8');
  assert.equal(mem.size, 0);
  // removing clears both, so a cleared value does not come back from the old key
  mem.set('btw_beta_email', 'a@b.c');
  assert.equal(prefs.prefGet('betaEmail', '', st), 'a@b.c');
  prefs.prefRemove('betaEmail', st);
  assert.equal(prefs.prefGet('betaEmail', '', st), '');
  // a storage that throws (a private window) gives the default; no storage at all, too
  const broken = { getItem() { throw new Error('denied'); }, setItem() { throw new Error('denied'); }, removeItem() { throw new Error('denied'); } };
  assert.equal(prefs.prefGet('follow', '1', broken), '1');
  prefs.prefSet('follow', '0', broken);
  prefs.prefRemove('follow', broken);
  assert.equal(prefs.prefGet('follow', '1', null), '1');
  assert.throws(() => prefs.prefGet('nonesuch', null, st), /no preference nonesuch/);
  // the account key is not a preference: it keeps its name for good
  const auth = await J('auth.js');
  assert.equal(auth.ED_KEY, 'btw-ed25519-v1');
  assert.ok(!Object.values(prefs.PREFS).flat().includes(auth.ED_KEY));
  assert.match(fs.readFileSync(path.join(web, 'js', 'auth.js'), 'utf8'), /const IDB_NAME = 'btw-keys';/);
  // and no other file names a localStorage key of its own: every preference goes through prefs.js
  for (const f of fs.readdirSync(path.join(web, 'js')).filter((f) => f.endsWith('.js') && !['prefs.js', 'auth.js'].includes(f))) {
    const src = fs.readFileSync(path.join(web, 'js', f), 'utf8');
    assert.ok(!/localStorage\.(getItem|setItem|removeItem)\(/.test(src), `${f} reads or writes localStorage itself: go through prefs.js`);
  }
});

test('record: window.__beatscript is window.__btw, one object (the tools and the MCP record tool use __btw)', async () => {
  const had = Object.prototype.hasOwnProperty.call(globalThis, 'window');
  const saved = globalThis.window;
  globalThis.window = {};
  try {
    const { early } = await J('record.js');
    const api = early({ clock: null });
    assert.equal(globalThis.window.__beatscript, api);
    assert.equal(globalThis.window.__btw, api);
    assert.equal(typeof api.ready.then, 'function');
  } finally {
    if (had) globalThis.window = saved;
    else delete globalThis.window;
  }
});

// the stage view (?view=stage): stage-model.js, and record mode (?record=1) unchanged by it
test('stage: ?record=1 is record mode exactly as before; ?view=stage is the same chrome-less mode plus the stage; record wins', async () => {
  const { pageMode, htmlClasses } = await J('stage-model.js');
  const q = (s) => new URLSearchParams(s);
  // record mode, every URL the demo-video renderer and the MCP record tool use: the flags it always had, no stage
  for (const u of ['record=1&cid=zABC', 'record=1&example=matrix-130', 'record=1&clock=manual&cid=zABC', 'record=1&clock=manual&example=x']) {
    assert.deepEqual(pageMode(q(u)), { record: true, stage: false, manual: /clock=manual/.test(u) }, u);
    assert.deepEqual(htmlClasses(pageMode(q(u))), ['record'], u);
  }
  // the stage view
  assert.deepEqual(pageMode(q('view=stage&cid=zABC')), { record: true, stage: true, manual: false });
  assert.deepEqual(htmlClasses(pageMode(q('view=stage'))), ['record', 'stage']);
  // a renderer's URL never changes behaviour: with both, it is record mode
  assert.deepEqual(pageMode(q('record=1&view=stage&cid=zABC')), { record: true, stage: false, manual: false });
  // the editor
  for (const u of ['', 'cid=zABC', 'view=editor', 'record=0', 'view=STAGE']) {
    assert.deepEqual(pageMode(q(u)), { record: false, stage: false, manual: false }, u);
    assert.deepEqual(htmlClasses(pageMode(q(u))), [], u);
  }
  // app.js reads the mode from stage-model.js, and installs the stage only in the stage view; record.js knows nothing of it
  const app = fs.readFileSync(path.join(web, 'js', 'app.js'), 'utf8');
  assert.match(app, /const mode = pageMode\(q\);\n\s+this\.record = mode\.record;\n\s+this\.stage = mode\.stage;\n\s+this\.manual = mode\.manual;/);
  assert.match(app, /if \(this\.stage\) installStage\(this\);/);
  assert.match(app, /document\.documentElement\.classList\.toggle\('record', this\.record\);/);
  assert.ok(!/stage/.test(fs.readFileSync(path.join(web, 'js', 'record.js'), 'utf8')), 'record.js is untouched by the stage view');
  // every stage rule in the sheet is under html.stage (or a stage-only element), so none of them reaches record mode's frames
  const css = fs.readFileSync(path.join(web, 'css', 'beatscript.css'), 'utf8');
  const start = css.indexOf('/* ---- the stage view');
  const end = css.indexOf('button.link {', start);
  assert.ok(start > 0 && end > start);
  const block = css.slice(start, end).replace(/\/\*[\s\S]*?\*\//g, '');
  for (const rule of block.split('}').map((r) => r.trim()).filter((r) => r && !r.startsWith('@media'))) {
    const sel = rule.replace(/^@media[^{]*\{/, '').split('{')[0].trim();
    if (!sel) continue;
    for (const one of sel.split(',')) assert.match(one.trim(), /^(html\.stage\b|\.stage-(tl|fs|hint)\b)/, `a stage rule that could reach record mode: ${one.trim()}`);
  }
});

test('the notch at every width: each rule that pads the top bar, the header, the transport or the problems strip sideways keeps the safe area', () => {
  const css = fs.readFileSync(path.join(web, 'css', 'beatscript.css'), 'utf8').replace(/\/\*[\s\S]*?\*\//g, '');
  const seen = { base: 0, all: 0 };
  const bars = ['.top', '.hdr', '.transport', '.pr-sum', '.pr-row', '.pr-fixes'];
  const based = new Set();
  // every rule whose selector is the bar itself, in a media query or not; a base rule starts its line (the sheet indents nested ones)
  for (const m of css.matchAll(/(^|[{};])([ \t]*)(\.top|\.hdr|\.transport|\.pr-sum|\.pr-row|\.pr-fixes)\s*\{([^}]*)\}/gm)) {
    const base = m[1] === '' && m[2] === '';
    for (const d of m[4].split(';')) {
      const i = d.indexOf(':');
      const k = d.slice(0, i).trim();
      const v = d.slice(i + 1);
      if (!/^padding(-left|-right)?$/.test(k)) continue;
      seen.all++;
      if (base) { seen.base++; based.add(m[3]); }
      if (k !== 'padding-right') assert.match(v, /safe-area-inset-left/, `${m[3]} ${k}: ${v.trim()}`);
      if (k !== 'padding-left') assert.match(v, /safe-area-inset-right/, `${m[3]} ${k}: ${v.trim()}`);
    }
  }
  // the problems strip is a full-width row under the code like the bars: its text and its fixes clear the notch too
  assert.deepEqual(bars.filter((b) => !based.has(b)), [], `the base rules of each (outside any @media) pad for the notch: ${JSON.stringify(seen)}`);
  // and the bar clears the home indicator wherever it is padded
  for (const m of css.matchAll(/(^|[{}])\s*\.transport\s*\{([^}]*)\}/g)) if (/(^|;)\s*padding\s*:/.test(m[2])) assert.match(m[2], /padding:[^;]*safe-area-inset-bottom/);
});

test('stage: record mode\'s lamps are the pixels they were (lampStyle with no palette); the stage\'s light ground lights out of white', async () => {
  const { lampPalette, STAGE } = await J('stage-model.js');
  // pinned: the demo video's over-lamp colours at a few intensities (markers-model.js before the stage view)
  assert.deepEqual(lampStyle(0), { background: 'rgb(11,13,18)', color: 'rgb(216,220,230)' });
  assert.deepEqual(lampStyle(0.5), { background: 'rgb(133,107,49)', color: 'rgb(91,93,99)' });
  assert.deepEqual(lampStyle(1), { background: 'rgb(255,200,80)', color: 'rgb(16,16,20)' });
  assert.deepEqual(lampStyle(0.5, null), lampStyle(0.5));
  const light = lampPalette('light');
  assert.deepEqual(lampStyle(0, light), { background: 'rgb(255,255,255)', color: 'rgb(16,18,24)' });
  assert.equal(lampStyle(1, light).background, 'rgb(255,200,80)', 'the amber at full is the same on either ground');
  assert.deepEqual(lampPalette('dark').stage, STAGE.ground.dark);
  assert.deepEqual(lampPalette('anything').stage, STAGE.ground.dark);
});

test('stage: the type scale is whole pixels from the width, held between its bounds', async () => {
  const { stageType, STAGE } = await J('stage-model.js');
  assert.deepEqual(stageType(1920), { fs: 32, lh: 44, gut: 147 });
  assert.deepEqual(stageType(1280), { fs: 21, lh: 29, gut: 97 });
  assert.equal(stageType(320).fs, STAGE.minPx);
  assert.equal(stageType(7680).fs, STAGE.maxPx);
  assert.equal(stageType(0).fs, 21, 'no width: as a 1280 px window');
  for (const w of [360, 768, 1024, 1366, 2560, 3840]) {
    const t = stageType(w);
    for (const v of Object.values(t)) assert.ok(Number.isInteger(v), `${w}: ${JSON.stringify(t)}`);
  }
});

test('stage: the tracklist of a set, from its text and check; where the set is, from the section; the line it reads as', async () => {
  const { setTracks, trackOfSection, sectionAt, setPosition, tracklistLine } = await J('stage-model.js');
  const CID = 'zQmYwAPJzv5CZsnAzt8auVTLpG1bG6dkprdFM5ocTyBCQb3';
  const text = `#! beatscript 2\nset {\n  play gen@2 techno seed=42\n  mix 8 bars with crossfade\n  next seed=+1\n  # a comment { with a brace }\n  play "my track" until 20m\n  mix 16 bars with echo_out, tempo 128 -> 124\n  play ${CID}\n}\nend\n`;
  const report = { diagnostics: [{ severity: 'info', line: 5, message: 'next: gen@2 techno seed=43 -> z4EBG9j8eo (seeded@2)' }] };
  const tracks = setTracks(text, report);
  assert.deepEqual(tracks.map((t) => [t.n, t.line, t.label]), [[1, 2, 'gen@2 techno seed=42'], [2, 4, 'gen@2 techno seed=43'], [3, 6, 'my track'], [4, 8, 'zQmYwA…CQb3']]);
  assert.equal(setTracks(text, null)[1].label, 'next seed=+1', 'without the check, the line as written');
  assert.deepEqual(setTracks('#! beatscript 2\ndeck A: kick x ~ x ~\n', null), [], 'not a set');
  assert.deepEqual(setTracks('', null), []);
  // the set's sections, as the compiler names them (djlive set.rs)
  assert.deepEqual(trackOfSection('2. buildup'), { n: 2 });
  assert.deepEqual(trackOfSection('mix 1→2'), { n: 1, to: 2 });
  assert.equal(trackOfSection('drop'), null);
  const sections = [{ name: '1. intro', start: 0, bars: 112 }, { name: 'mix 1→2', start: 112, bars: 8 }, { name: '2. buildup', start: 120, bars: 96 }];
  assert.equal(sectionAt(sections, 1), '1. intro');
  assert.equal(sectionAt(sections, 113), 'mix 1→2');
  assert.equal(sectionAt(sections, 121), '2. buildup');
  assert.equal(sectionAt(sections, 0), null);
  assert.equal(sectionAt(sections, 9999), null);
  const p1 = setPosition(tracks, { songBar: 5, sections });
  assert.deepEqual(p1, { n: 1, total: 4, now: 'gen@2 techno seed=42', next: 'gen@2 techno seed=43', to: null, line: 2 });
  assert.equal(tracklistLine(p1), '1/4  now gen@2 techno seed=42  ·  next gen@2 techno seed=43');
  const mx = setPosition(tracks, { section: 'mix 1→2' });
  assert.equal(tracklistLine(mx), 'mix 1→2  gen@2 techno seed=42 → gen@2 techno seed=43');
  const last = setPosition(tracks, { section: '4. outro' });
  assert.equal(tracklistLine(last), `4/4  now zQmYwA…CQb3  ·  last`);
  assert.equal(setPosition(tracks, { section: '9. x' }), null, 'a section past the tracks');
  assert.equal(setPosition([], { section: '1. x' }), null);
  assert.equal(tracklistLine(null), '');
});

test('stage: the set\'s tracklist against the real module: the sections check names are the ones the stage reads', { skip: !realWasm }, async () => {
  const { setTracks, setPosition, tracklistLine } = await J('stage-model.js');
  const text = '#! beatscript 2\nset {\n  play gen@2 techno seed=42\n  mix 8 bars with crossfade\n  next seed=+1\n  mix 8 bars with echo_out\n  play gen@2 house seed=7\n}\nend\n';
  const c = facade.check(text);
  assert.equal(c.ok, true, JSON.stringify(c.diagnostics));
  const tracks = setTracks(text, c);
  assert.deepEqual(tracks.map((t) => t.label), ['gen@2 techno seed=42', 'gen@2 techno seed=43', 'gen@2 house seed=7']);
  const mix = c.sections.find((s) => /^mix 1→2/.test(s.name));
  assert.ok(mix, JSON.stringify(c.sections));
  assert.match(tracklistLine(setPosition(tracks, { songBar: 1, sections: c.sections })), /^1\/3  now gen@2 techno seed=42  ·  next gen@2 techno seed=43$/);
  assert.match(tracklistLine(setPosition(tracks, { songBar: mix.start + 1, sections: c.sections })), /^mix 1→2 /);
  const s3 = c.sections.find((s) => /^3\. /.test(s.name));
  assert.match(tracklistLine(setPosition(tracks, { songBar: s3.start + 1, sections: c.sections })), /^3\/3  now gen@2 house seed=7  ·  last$/);
});

test('stage: full screen with Safari\'s prefixes, and none where the element cannot go full screen (an iPhone)', async () => {
  const { fullscreenOf, stageKey, exitHint } = await J('stage-model.js');
  const calls = [];
  const std = { fullscreenEnabled: true, fullscreenElement: null, onfullscreenchange: null, exitFullscreen() { calls.push('exit'); }, documentElement: { requestFullscreen(o) { calls.push(['req', o]); } } };
  const f = fullscreenOf(std);
  assert.equal(f.native, true);
  assert.equal(f.event, 'fullscreenchange');
  assert.equal(f.active(), false);
  await f.request();
  await f.exit();
  assert.deepEqual(calls, [['req', { navigationUI: 'hide' }], 'exit']);
  const wk = { webkitFullscreenEnabled: true, webkitFullscreenElement: {}, webkitExitFullscreen() {}, documentElement: { webkitRequestFullscreen() {} } };
  const g = fullscreenOf(wk);
  assert.equal(g.native, true);
  assert.equal(g.event, 'webkitfullscreenchange');
  assert.equal(g.active(), true);
  const phone = { documentElement: {} };
  const p = fullscreenOf(phone);
  assert.equal(p.native, false);
  await assert.rejects(p.request());
  await p.exit();
  assert.equal(fullscreenOf({ fullscreenEnabled: false, exitFullscreen() {}, documentElement: { requestFullscreen() {} } }).native, false, 'disabled (an iframe without allow=fullscreen)');
  // the keys: F toggles, Esc leaves, G (an editing panel) is blocked, modifiers are the page's
  assert.equal(stageKey({ key: 'f' }), 'fullscreen');
  assert.equal(stageKey({ key: 'F' }), 'fullscreen');
  assert.equal(stageKey({ key: 'Escape' }), 'exit');
  assert.equal(stageKey({ key: 'g' }), 'block');
  assert.equal(stageKey({ key: 'f', metaKey: true }), null);
  assert.equal(stageKey({ key: 'l' }), null, 'L still toggles the follow');
  assert.match(exitHint(true, false), /F or Esc/);
  assert.match(exitHint(false, true), /Add to Home Screen/);
  assert.doesNotMatch(exitHint(false, false), /Home Screen/);
});

test('starter: a fresh editor opens on a BeatScript 2 program, its version line first, and it checks', async () => {
  const { STARTER } = await J('starter.js');
  const v = await J('version.js');
  assert.ok(STARTER.startsWith('#! beatscript 2\n'), STARTER.slice(0, 40));
  assert.equal(v.versionOf(STARTER), 2);
  const c = facade.check(STARTER);
  assert.equal(c.ok, true, JSON.stringify(c.diagnostics));
  assert.equal(c.version, 2);
  assert.ok(c.canonical.startsWith('#! beatscript 2\n'));
  // the page opens with it, and has no other program text of its own
  const app = fs.readFileSync(path.join(web, 'js', 'app.js'), 'utf8');
  assert.match(app, /import \{ STARTER \} from '\.\/starter\.js';/);
  assert.match(app, /this\.setProgram\(STARTER, /);
  assert.ok(!/const STARTER\b/.test(app));
});

test('version.js says what djlive::version says (its unit tests, in JS)', async () => {
  const v = await J('version.js');
  assert.equal(v.versionOf('tempo 120\n'), 1);
  assert.equal(v.versionOf('#! btw 1\ntempo 120\n'), 1);
  assert.equal(v.versionOf('#! beatscript 2\ntempo 120\n'), 2);
  assert.equal(v.versionOf('#! name: a\n#! beatscript 2\ntempo 120\n'), 2);
  assert.equal(v.versionOf('tempo 120\n#! beatscript 2\n'), 1, 'only the header block counts');
  assert.equal(v.versionOf('#! beatscript: 2\ntempo 120\n'), 1, 'a key: line is not a version line');
  for (const bad of ['#! beatscript 3\n', '#! btw 2\n', '#! beatscript\n', '#! beatscript 1\n', '#! btw 1\n#! beatscript 2\n']) assert.ok(v.findVersionLine(bad).error, bad);
  assert.equal(v.findVersionLine('#! hello there\ntempo 1\n'), null);
  assert.equal(v.upgradeSource('tempo 120\n'), '#! beatscript 2\ntempo 120\n');
  assert.equal(v.upgradeSource('#! btw 1\n#! name: x\n# a\ntempo 120\n'), '#! beatscript 2\n#! name: x\n# a\ntempo 120\n');
  assert.equal(v.upgradeSource('#! name: x\n#! btw 1\ntempo 120\n'), '#! name: x\n#! beatscript 2\ntempo 120\n');
  assert.equal(v.upgradeSource('#! beatscript 2\ntempo 120\n'), '#! beatscript 2\ntempo 120\n');
  assert.equal(v.upgradeSource(v.upgradeSource('tempo 1\n')), v.upgradeSource('tempo 1\n'));
  if (realWasm) {
    // and the module agrees, on the same texts
    for (const t of ['tempo 120\n', '#! btw 1\ntempo 120\n', '#! beatscript 2\ntempo 120\n', '#! name: a\n#! beatscript 2\ntempo 120\n']) assert.equal(facade.check(t).version, v.versionOf(t), t);
    assert.equal(facade.check('#! beatscript 3\ntempo 120\n').ok, false);
  }
});

test('mock: a link opens to the formatted program (comments kept), and a share link carries it; the mock fmt upgrades', () => {
  const m = mockMod;
  const text = '#! name: x\n# a riff\ntempo   120\ndeck A: kick x ~ x ~\n';
  const sh = JSON.parse(m.beatscript_share(text, null, false));
  assert.equal(sh.ok, true);
  const op = JSON.parse(m.beatscript_open(sh.url));
  assert.equal(op.verified, true);
  assert.equal(op.text, '#! name: x\n# a riff\ntempo 120\ndeck A: kick x ~ x ~\n');
  assert.equal(op.cid, sh.cid);
  assert.ok(!op.canonical.includes('#'));
  const f = JSON.parse(m.beatscript_fmt(text));
  assert.equal(f.version, 2);
  assert.ok(f.text.startsWith('#! beatscript 2\n#! name: x\n'));
  assert.equal(f.from_cid, sh.cid);
  const c = JSON.parse(m.beatscript_check(text));
  assert.equal(c.version, 1);
  assert.equal(c.renamed_cid, f.cid, 'its BeatScript 2 CID is what fmt makes of it');
  assert.equal(JSON.parse(m.beatscript_check('#! beatscript 3\ntempo 1\n')).ok, false);
});

test('stream: X-Beatscript-* headers are read first, the X-Btw-* an older server sends after', async () => {
  const ctx = new FakeCtx();
  const p = new StreamPlayer({ context: ctx, url: '/x', fetchFn: fakeFetch([wavHeader(), pcm16(4410)], { 'X-Beatscript-Cid': 'zNew', 'X-Btw-Cid': 'zOld', 'X-Btw-Seconds': '2', 'X-Beatscript-Bpm': '128' }) });
  await p.start();
  await settle();
  assert.deepEqual([p.info.cid, p.info.seconds, p.info.bpm], ['zNew', 2, 128]);
  p.stop();
});

test('docs.js and docs.css read the old data-btw blocks beside data-beatscript ones', () => {
  const js = fs.readFileSync(path.join(here, '..', 'docs-src', 'assets', 'docs.js'), 'utf8');
  assert.ok(js.includes("$$('figure.code[data-beatscript] code, figure.code[data-btw] code')"));
  const css = fs.readFileSync(path.join(here, '..', 'docs-src', 'assets', 'docs.css'), 'utf8');
  assert.ok(css.includes('.code[data-beatscript] .lang, .code[data-btw] .lang'));
});

const { provenanceLine, provenanceLines, lineageLines, storedText: provenanceStoredText } = await J('provenance-model.js');

test('provenance: a stored program carries its lineage header lines in its header block, and no other header line', () => {
  const a = 'z4EBG9j9np3XWihrjc8J6Pm3UaJtbMRqxCyT5QtXK87KVFexdQh';
  const stem = `sha256:${'b'.repeat(64)}`;
  const text = `#! beatscript 2\n#! name: my secret plan\n#!   root:   ace prompt="dusty breakbeat" seed=7\n#! from: ${stem} kind=split stem=drums\n#! station: ${a} track 2\n#! from: next(${a}) seed=+1\n#! from: ${a} kind=cut contributes=parts\n#! variety: night\n#! verdict: star\n#! genre: techno\ntempo 124\n#! root: ${a}\n`;
  assert.deepEqual(lineageLines(text), [
    '#! root: ace prompt="dusty breakbeat" seed=7',
    `#! from: ${stem} kind=split stem=drums`,
    `#! from: ${a} kind=cut contributes=parts`,
    '#! variety: night',
    '#! verdict: star',
  ], 'the header block only: not a station line, not the root line below the program');
  const canonical = '#! beatscript 2\ntempo 124\n';
  const sent = provenanceStoredText(canonical, [], text);
  assert.equal(sent, `#! beatscript 2\n${lineageLines(text).join('\n')}\ntempo 124\n`, 'after the version line, which stays first');
  assert.ok(!sent.includes('secret') && !sent.includes('techno') && !sent.includes('station'), 'no other header line leaves the page');
  // a BeatScript 1 canonical text has no version line: the lines open it
  assert.equal(provenanceStoredText('tempo 124\n', [], '#! variety: night\ntempo 124\n'), '#! variety: night\ntempo 124\n');
  assert.equal(provenanceStoredText(canonical, [], '#! name: x\ntempo 124\n'), canonical, 'no lineage: the canonical text alone');
  assert.deepEqual(lineageLines(undefined), []);
  // the licence: a parent's license= rides on its from: line, and `#! distribution: none` is sent, so the server can refuse it
  const lic = `#! beatscript 2\n#! from: ${stem} kind=take license=CC-BY-4.0\n#! distribution: none\ntempo 124\n`;
  assert.deepEqual(lineageLines(lic), [`#! from: ${stem} kind=take license=CC-BY-4.0`, '#! distribution: none']);
});

test('util: a program not for distribution plays in the page', async () => {
  const { notForDistribution } = await J('util.js');
  assert.equal(notForDistribution('#! beatscript 2\n#! distribution: none\ntempo 120\n'), true);
  assert.equal(notForDistribution('#!distribution:none\n'), true);
  assert.equal(notForDistribution('#! beatscript 2\ntempo 120\n', { license: { state: 'cc0', may_share: true } }), false);
  assert.equal(notForDistribution('tempo 120\n', { license: { state: 'unknown', may_share: false } }), true);
  assert.equal(notForDistribution('tempo 120\n', { license: { state: 'licensed', may_share: true } }), false);
  assert.equal(notForDistribution('tempo 120\n', {}), false);
  assert.equal(notForDistribution(undefined, undefined), false);
});

test('provenance: a stored program is its canonical text and its pinned `# from:` lines, no other comment (refs::pinned)', () => {
  const pin = 'z4EBG9jBATRr9XWGL7beKXF7dm5Je1rPzaSymt6pvg12kd1nqHf';
  const other = 'z4EBG9j9np3XWihrjc8J6Pm3UaJtbMRqxCyT5QtXK87KVFexdQh';
  const call = 'gen@2 techno seed=42 section=drop part=bass';
  // fmt's comments: each comment's text, its `#` marks stripped and trimmed
  assert.equal(provenanceLine(`from: ${call} -> ${pin}`), `${call} -> ${pin}`);
  assert.equal(provenanceLine(`from:   ${call}   ->   ${pin}`), `${call} -> ${pin}`);
  assert.equal(provenanceLine(`from ${pin}.drop`), `${pin}.drop -> ${pin}`, "expand's line over a borrowed section names its pin");
  assert.equal(provenanceLine(`from ${pin}.drop.bass`), `${pin}.drop.bass -> ${pin}`);
  for (const n of [`from: ${call}`, `from: ${call} -> zNOTaCID`, "from: an idea of Ann's", 'from seed(techno, 42)[17..20]', `! from: ${call} -> ${pin}`, 'from:',
    `from: ${pin}.drop -> ${other}`, `from: ${pin} -> ${other}`, `from ${pin}`, `from ${pin}.drop and more`, 'drop: the kick and the bass', '! name: secret plan']) {
    assert.equal(provenanceLine(n), null, n);
  }
  const comments = ['! name: my secret plan', 'intro: only I know why', `from: ${call} -> ${pin}`, 'from: no pin', `from: ${call} -> ${pin}`, `from ${other}.drop`];
  assert.deepEqual(provenanceLines(comments), [`${call} -> ${pin}`, `${other}.drop -> ${other}`]);
  const canonical = 'tempo 124\nkey am\ndeck A: kick x ~ x ~\n';
  const sent = provenanceStoredText(canonical, comments);
  assert.equal(sent, `${canonical}# from: ${call} -> ${pin}\n# from: ${other}.drop -> ${other}\n`);
  assert.ok(!sent.includes('secret') && !sent.includes('only I know'), 'no other comment leaves the page');
  assert.equal(provenanceStoredText(canonical, ['a comment', '! name: x']), canonical, 'no provenance: the canonical text alone');
  assert.equal(provenanceStoredText('tempo 120', [`from: ${call} -> ${pin}`]), `tempo 120\n# from: ${call} -> ${pin}\n`);
  assert.deepEqual(provenanceLines(undefined), []);
});

test('provenance: the real module keeps the CID of the text it stores', { skip: !realWasm }, () => {
  const pin = 'z4EBG9jBATRr9XWGL7beKXF7dm5Je1rPzaSymt6pvg12kd1nqHf';
  const text = `#! name: kept\n# the intro: a private note\ntempo 124\n# from: gen@2 techno seed=42 section=drop part=bass -> ${pin}\ndeck A: kick x ~ x ~\n`;
  const f = facade.fmt(text);
  assert.ok(f.ok, JSON.stringify(f));
  const sent = provenanceStoredText(f.canonical, f.comments);
  // BeatScript 2: the version line is the canonical text's first line (it is in the CID), so it goes first; no other `#!` line goes
  assert.ok(sent.startsWith('#! beatscript 2\n') && sent.endsWith(`# from: gen@2 techno seed=42 section=drop part=bass -> ${pin}\n`), sent);
  assert.ok(!sent.includes('private note') && !sent.includes('#! name'), sent);
  assert.equal(facade.fmt(sent).cid, f.cid, 'the same program');
});

// ---- engine-calls.js: the moves (a port of djhost perform.rs `Moves`) ----------------------------------------------------

test('engine-calls: every move the booth plays is a move op or the phrased vocoder swap; a phrase sync that steps a seed is not played', () => {
  for (const kind of ['filter_exit', 'echo_out', 'loop_roll', 'bass_swap']) {
    const r = mapCall('moves', { action: 'arm', kind, deck: 'A', bars: 4 });
    assert.equal(r.ignored, undefined, kind);
    assert.deepEqual(r.ops, [{ type: 'move', action: 'arm', kind, deck: 'A', bars: 4, do: undefined }], kind);
  }
  // no `over`: the move's own default, as Moves::arm reads a 0
  assert.equal(mapCall('moves', { action: 'arm', kind: 'loop_roll', deck: 'B' }).ops[0].bars, 1);
  assert.equal(mapCall('moves', { action: 'arm', kind: 'bass_swap', deck: 'B' }).ops[0].bars, 8);
  assert.equal(mapCall('moves', { action: 'arm', kind: 'filter_exit', deck: 'b', bars: 500 }).ops[0].bars, 64, 'at most 64 bars, and b is B');
  assert.equal(mapCall('moves', { action: 'arm', kind: 'phrase_sync', deck: 'B', do: 'cut' }).ops[0].bars, 16);
  assert.match(mapCall('moves', { action: 'arm', kind: 'phrase_sync', deck: 'B' }).ignored, /phrase_sync seed/);
  assert.match(mapCall('moves', { action: 'arm', kind: 'loop_roll', deck: 'L' }).ignored, /deck L/);
  const v = mapCall('moves', { action: 'arm', kind: 'vocoder_handoff', deck: 'A' }).ops[0];
  assert.equal(v.type, 'live');
  assert.deepEqual(v.phrase, { deck: 'A', bars: 8 });
  assert.deepEqual(mapCall('moves', { action: 'cancel', kind: 'loop_roll', deck: 'A' }).ops, [{ type: 'move', action: 'cancel', kind: 'loop_roll', deck: 'A' }]);
  assert.deepEqual(mapCall('moves', { action: 'cancel_all' }).ops, [{ type: 'move', action: 'cancel_all' }]);
  assert.ok(mapCall('moves', { action: 'status' }).ignored);
});

/** A fake engine for the MoveScheduler: two decks on a clock of `bpm`, 16 ticks to the bar, and a log of what was done. */
function fakeDecks(bpm = 120) {
  const d = { A: { pos: 0, playing: true }, B: { pos: 0, playing: true } };
  const log = [];
  const eq = { A: 0.5, B: 0.5 };
  const bar = (deck) => Math.floor(d[deck].pos / 16 + 1e-9) + 1;
  const host = {
    position: (k) => (d[k].playing ? d[k].pos : null),
    bpm: (k) => (d[k].playing ? bpm : 0),
    eqLow: (k) => eq[k],
    setEqLow: (k, v) => { eq[k] = v; log.push(`${k} low ${v} @${bar(k)}`); },
    setMute: (k, on) => log.push(`${k} mute ${on} @${bar(k)}`),
    trick: (k, kind, on, args) => log.push(`${k} ${kind} ${on}${args ? ` ${JSON.stringify(args)}` : ''} @${bar(k)}`),
    loopBeats: (k, b) => log.push(`${k} loop ${b} @${bar(k)}`),
    loopHalve: (k) => log.push(`${k} halve @${bar(k)}`),
    exitLoop: (k) => log.push(`${k} exit @${bar(k)}`),
    crossfadeTo: (k) => log.push(`xfade ${k} @${bar('A')}`),
  };
  const m = new MoveScheduler(host);
  // advance both decks by `ticks` in quanta of a 32nd (a tick is a 16th: 1/8 beat a step)
  const run = (ticks) => {
    const step = 0.5;
    for (let t = 0; t < ticks; t += step) {
      for (const k of ['A', 'B']) if (d[k].playing) d[k].pos += step;
      m.service((step / 4) * (60 / bpm));
    }
  };
  return { d, log, eq, m, run };
}

test('moves: a filter exit sweeps from the next bar line and cuts the deck `bars` bars later, as the booth does', () => {
  const f = fakeDecks();
  f.d.A.pos = 6; // in bar 1
  f.m.apply({ action: 'arm', kind: 'filter_exit', deck: 'A', bars: 2 });
  f.run(16 * 4);
  assert.deepEqual(f.log, ['A filter true {"amount":0.9,"bars":2} @2', 'A mute true @4', 'A filter false @4']);
  assert.ok(!f.m.busy);
});

test('moves: an echo out washes on the bar line and cuts after its tail; a stopped deck is cut at once', () => {
  const f = fakeDecks();
  f.m.apply({ action: 'arm', kind: 'echo_out', deck: 'B', bars: 1 });
  f.run(16 * 3);
  assert.deepEqual(f.log, ['B wash true {"beats":0.25,"amount":1} @2', 'B mute true @3', 'B wash false @3']);
  const g = fakeDecks();
  g.d.B.playing = false;
  g.m.apply({ action: 'arm', kind: 'echo_out', deck: 'B', bars: 4 });
  g.run(1);
  assert.deepEqual(g.log.map((l) => l.replace(/ @.*/, '')), ['B wash true {"beats":0.25,"amount":1}', 'B mute true', 'B wash false']);
});

test('moves: a loop roll loops 4 beats on the bar line, halves every `bars` bars (4 -> 2 -> 1 -> 1/2) and lets go on the drop', () => {
  const f = fakeDecks(140);
  f.d.A.pos = 3;
  f.m.apply({ action: 'arm', kind: 'loop_roll', deck: 'A', bars: 2 });
  f.run(16 * 12);
  // the roll keeps its own beats, so the fake's place (which does not loop) reads where each stage falls
  assert.deepEqual(f.log, ['A loop 4 @2', 'A halve @4', 'A halve @6', 'A halve @8', 'A exit @10']);
  assert.match(f.m.last['loop_roll:A'], /released on the drop/);
  const s = fakeDecks();
  s.d.A.playing = false;
  s.m.apply({ action: 'arm', kind: 'loop_roll', deck: 'A' });
  s.run(1);
  assert.deepEqual(s.log, []);
  assert.match(s.m.last['loop_roll:A'], /not playing/);
});

test('moves: a bass swap cuts the incoming lows at once and swaps them on the outgoing deck\'s phrase line', () => {
  const f = fakeDecks();
  f.d.A.pos = 16 * 3; // bar 4 of the outgoing deck
  f.eq.B = 0.7;
  f.m.apply({ action: 'arm', kind: 'bass_swap', deck: 'B', bars: 8 });
  assert.deepEqual(f.log, ['B low 0 @1']);
  f.run(16 * 6);
  assert.deepEqual(f.log.slice(1), ['B low 0.7 @6', 'A low 0 @9']);
  assert.ok(!f.m.busy);
  // cancelled while it waits: the incoming lows come back
  const c = fakeDecks();
  c.m.apply({ action: 'arm', kind: 'bass_swap', deck: 'B' });
  c.m.apply({ action: 'cancel', kind: 'bass_swap' });
  assert.deepEqual(c.log, ['B low 0 @1', 'B low 0.5 @1']);
});

test('moves: a phrase sync cut moves the crossfader on the phrase line of the deck playing out', () => {
  const f = fakeDecks();
  f.d.A.pos = 16 * 2;
  f.m.apply({ action: 'arm', kind: 'phrase_sync', deck: 'B', bars: 8, do: 'cut' });
  f.run(16 * 8);
  assert.deepEqual(f.log, ['xfade B @9']);
});

test('moves: arming again replaces the move in flight; a running roll cancelled is released; cancel_all lets everything go', () => {
  const f = fakeDecks();
  f.m.apply({ action: 'arm', kind: 'loop_roll', deck: 'A', bars: 1 });
  f.run(20);
  assert.deepEqual(f.log, ['A loop 4 @2']);
  f.m.apply({ action: 'arm', kind: 'loop_roll', deck: 'A', bars: 1 });
  assert.equal(f.log.at(-1), 'A exit @2', 'the running one is let go first');
  f.m.apply({ action: 'arm', kind: 'filter_exit', deck: 'B', bars: 4 });
  f.run(16);
  f.m.apply({ action: 'cancel_all' });
  assert.ok(f.log.includes('B filter false @3'), f.log.join('\n'));
  assert.ok(!f.m.busy);
  // toggle: arms, and a second toggle cancels
  f.m.apply({ action: 'toggle', kind: 'echo_out', deck: 'A' });
  assert.ok(f.m.busy);
  f.m.apply({ action: 'toggle', kind: 'echo_out', deck: 'A' });
  assert.ok(!f.m.busy);
});

test('moves: a new net landing on a bar line (the deck place wraps to 0) is a line', () => {
  const f = fakeDecks();
  f.d.A.pos = 40; // bar 3 of a 4-bar net
  f.m.apply({ action: 'arm', kind: 'echo_out', deck: 'A', bars: 1 });
  f.run(4);
  f.d.A.pos = 0; // the next section's net, on its first bar line
  f.run(1);
  assert.equal(f.log[0], 'A wash true {"beats":0.25,"amount":1} @1');
});

test('engine worklet: a move op arms the MoveScheduler, which acts through the Dj (trick, loop_beats, loop halve / exit, set_param)', () => {
  let src = fs.readFileSync(path.join(web, 'js', 'engine-worklet.js'), 'utf8');
  src = src.replace(/^import .*$/gm, '').replace(/^export /gm, '');
  const calls = [];
  const st = { A: { playing: true, tick: 1, position: 1, tempo: 120 }, B: { playing: false, tick: 0, position: 0, tempo: 120 } };
  class Dj {
    set_crossfader(v) { calls.push(`xfade ${v}`); }
    state(d) { return JSON.stringify(st[d]); }
    set_param(d, n, v) { calls.push(`param ${d} ${n} ${v}`); }
    live_op(m, p) { calls.push(`live ${m} ${p}`); }
    perform(d, j) { calls.push(`perform ${d} ${j}`); return 'done'; }
    render() {} tick() {} installing() { return false; }
  }
  let Proc;
  const glue = { initSync() {}, Dj, engine_version: () => 'test' };
  class AudioWorkletProcessor { constructor() { this.port = { postMessage: () => {}, onmessage: null }; } }
  new Function('glue', 'AudioWorkletProcessor', 'registerProcessor', 'sampleRate', 'currentTime', 'MoveScheduler', 'SpeechVoices', 'AudioDecks', 'DeckClock', src)(glue, AudioWorkletProcessor, (_n, c) => { Proc = c; }, 48000, 0, MoveScheduler, SpeechVoices, AudioDecks, DeckClock);
  const p = new Proc();
  p.up(new Uint8Array(0));
  calls.length = 0;
  p.onMessage({ type: 'move', action: 'arm', kind: 'loop_roll', deck: 'A', bars: 1 });
  const out = [[new Float32Array(128)], [new Float32Array(128)]];
  const quantum = () => p.process([], [[out[0][0], out[1][0]]]);
  quantum();
  assert.deepEqual(calls, [], 'nothing before the bar line');
  st.A.tick = 17; st.A.position = 17.2; // past the bar line
  quantum();
  assert.deepEqual(calls, ['live loop_beats {"deck":"A","beats":4}']);
  // a bar of beats at 120 bpm is 2 s: 750 quanta of 128 frames at 48 kHz
  for (let i = 0; i < 760; i++) quantum();
  assert.equal(calls.at(-1), 'perform A {"op":"loop","loop":"halve"}');
  p.onMessage({ type: 'move', action: 'cancel_all' });
  assert.equal(calls.at(-1), 'perform A {"op":"loop","loop":"exit"}');
  // a bass swap on a stopped outgoing deck acts at once, through the strips' low EQ
  calls.length = 0;
  p.onMessage({ type: 'param', deck: 'A', name: 'eqLow', value: 0.6 });
  p.onMessage({ type: 'move', action: 'arm', kind: 'bass_swap', deck: 'A', bars: 8 });
  st.A.playing = false;
  quantum();
  assert.deepEqual(calls, ['param A eqLow 0.6', 'param A eqLow 0', 'param A eqLow 0.6', 'param B eqLow 0']);
});

// ---------------------------------------------------------------------------------------------------------------
// drafts and marks (library-model.js, library.js; docs/MARKS.md): the phone's rules, the account sync
// ---------------------------------------------------------------------------------------------------------------

const LM = await J('library-model.js');
const CA = 'z4EBG9j6QXgY1YzgWMp8tdV3cWznt6reFvfEE5WVF5pA5Nm9G3R';
const CB = 'z4EBG9j2S47J8ducGMzvAUXbt7cL8JNj8r5WiCi1DxupYtRtvK4';
const CC = 'z4EBG9jGQynCTG74PKpp7FVKPg6rKBuA6JzPSYrD7ShfuFnbQ6G';
const mk = (cid, bar, beat, at, extra = {}) => ({ cid, title: 't', bar, beat, at, source: 'engine', via: 'web', ...extra });

test('library: a draft reads its program as the phone does (name, genre, tempo, key; untitled by short CID)', () => {
  const d = LM.makeDraft('#! beatscript 2\n#! name: night drive\n#! genre: Techno\ntempo 128\nkey Am:dorian\ndeck A: kick x\n', CA, 5);
  assert.deepEqual(d, { cid: CA, title: 'night drive', genre: 'techno', key: 'am:dorian', at: 5, bpm: 128 });
  const u = LM.makeDraft('deck A: gen@1 dubstep seed=3\n', CB, 6);
  assert.equal(u.title, `untitled ${CB.slice(0, 8)}…${CB.slice(-4)}`);
  assert.equal(u.genre, 'dubstep');
  assert.equal(u.bpm, undefined);
});

test('library: one draft per title (the newest version), untitled per CID, newest first, at most 40', () => {
  let ds = [];
  ds = LM.addDraft(ds, { cid: CA, title: 'a', at: 1 });
  ds = LM.addDraft(ds, { cid: CB, title: 'a', at: 2 }); // the same title, a new version
  assert.deepEqual(ds.map((d) => d.cid), [CB]);
  ds = LM.addDraft(ds, { cid: CA, title: 'untitled x', at: 3 });
  ds = LM.addDraft(ds, { cid: CC, title: 'untitled x', at: 4 }); // untitled: per CID, so both stay
  assert.deepEqual(ds.map((d) => d.cid), [CC, CA, CB]);
  // from the account, an older draft of a slot is ignored, whatever order they come in
  assert.deepEqual(LM.addDraft(ds, { cid: CA, title: 'a', at: 1 }, 40, { onlyNewer: true }), ds);
  let many = [];
  for (let i = 0; i < 50; i++) many = LM.addDraft(many, { cid: `${CA.slice(0, -2)}${String.fromCharCode(65 + (i % 26))}${String.fromCharCode(97 + Math.floor(i / 26))}`, title: `t${i}`, at: i });
  assert.equal(many.length, LM.KEEP_DRAFTS);
  assert.equal(many[0].title, 't49');
});

test('library: a mark is named by (cid, bar, beat to a hundredth, at); the same mark twice is one; at most 500', () => {
  let ms = LM.addMark([], mk(CA, 3, 2.5, 10));
  ms = LM.addMark(ms, mk(CA, 3, 2.501, 10)); // the same to a hundredth
  assert.equal(ms.length, 1);
  ms = LM.addMark(ms, mk(CA, 3, 2.5, 11));
  assert.deepEqual(ms.map((m) => m.at), [11, 10]);
  let many = [];
  for (let i = 0; i < 520; i++) many = LM.addMark(many, mk(CA, 1, 1, i));
  assert.equal(many.length, LM.KEEP_MARKS);
  assert.equal(many[0].at, 519);
});

test('library: where the listener is (1-based bar and beat as the header shows it), the label, the link', () => {
  assert.deepEqual(LM.barBeat(0), { bar: 1, beat: 1 });
  assert.deepEqual(LM.barBeat(32.5625), { bar: 33, beat: 3.25 });
  assert.deepEqual(LM.barBeat(-2), { bar: 1, beat: 1 }); // a count-in is bar 1
  assert.deepEqual(LM.barBeat(4.9999), { bar: 5, beat: 4.99 });
  assert.equal(LM.markLabel(mk(CA, 33, 3.25, 1, { section: 'drop' })), 'bar 33 beat 3 · drop');
  assert.equal(LM.markBeat({ bar: 33, beat: 3.25 }), 130.25);
  assert.equal(LM.markHref(mk(CA, 33, 1, 1)), `/?cid=${CA}#bar=33`);
  assert.equal(LM.parseBarHash('#bar=33'), 33);
  assert.equal(LM.parseBarHash('bar=1'), 1);
  for (const bad of ['#bar=0', '#bar=-1', '#bar=x', '#bar=1000001', `#${CA}`, '', null]) assert.equal(LM.parseBarHash(bad), null, String(bad));
});

test('library sync: the body sends only what is new here, never a private program, never what the account refused', () => {
  let lib = LM.emptyLibrary();
  lib.marks = [mk(CA, 1, 1, 1), mk(CB, 2, 1, 2, { private: true }), mk(CC, 3, 1, 3, { synced: true }), mk(CA, 4, 1, 4, { skipped: 'license' })];
  lib.drafts = [{ cid: CA, title: 'a', at: 1 }, { cid: CB, title: 'p', at: 2, private: true }];
  const b = LM.syncBody(lib);
  assert.equal(b.since, undefined);
  assert.deepEqual(b.marks, [{ cid: CA, title: 't', bar: 1, beat: 1, at: 1, source: 'engine', via: 'web' }]);
  assert.deepEqual(b.drafts, [{ cid: CA, title: 'a', at: 1 }]);
  assert.equal(b.removed, undefined);
  // a removal is sent, unless its program was private (it never reached the account)
  lib = LM.removeMark(lib, lib.marks[0]);
  lib = LM.removeMark(lib, lib.marks[0]); // the private one
  lib = LM.removeDraft(lib, lib.drafts[1]);
  assert.deepEqual(LM.syncBody(lib).removed, { marks: [{ cid: CA, bar: 1, beat: 1, at: 1 }], drafts: [] });
  assert.ok(!JSON.stringify(LM.syncBody(lib)).includes(CB), 'nothing of the private program');
});

test('library sync: the answer marks what was stored, keeps what was refused, pulls, removes, resets; applying it twice is the same', () => {
  let lib = LM.emptyLibrary();
  lib.cursor = '7';
  lib.marks = [mk(CA, 1, 1, 10), mk(CB, 2, 1, 11), mk(CC, 9, 1, 5, { synced: true })];
  lib.drafts = [{ cid: CA, title: 'a', at: 10 }];
  lib.outbox = { marks: [{ cid: CC, bar: 8, beat: 1, at: 4 }], drafts: [] };
  const sent = LM.syncBody(lib);
  assert.equal(sent.since, '7');
  const ans = {
    cursor: '12', reset: false,
    marks: [{ id: 'mk_1', ...mk(CA, 1, 1, 10) }, { id: 'mk_2', ...mk(CA, 5, 2, 20, { via: 'car', source: 'render' }) }],
    drafts: [{ id: 'dr_1', cid: CA, title: 'a', at: 10 }, { id: 'dr_2', cid: CB, title: 'from the phone', at: 30 }],
    removed: { marks: [{ id: 'mk_9', cid: CC, bar: 9, beat: 1, at: 5 }], drafts: [] },
    skipped: [{ cid: CB, code: 'not_stored', message: 'no program' }],
  };
  const a = LM.applySync(lib, sent, ans);
  assert.equal(a.cursor, '12');
  const byAt = Object.fromEntries(a.marks.map((m) => [m.at, m]));
  assert.equal(byAt[10].synced, true);
  assert.equal(byAt[10].id, 'mk_1');
  assert.equal(byAt[11].skipped, 'not_stored');
  assert.equal(byAt[20].via, 'car');
  assert.equal(byAt[5], undefined, 'the account removed it');
  assert.deepEqual(a.drafts.map((d) => d.title), ['from the phone', 'a']);
  assert.deepEqual(a.outbox, { marks: [], drafts: [] }, 'the sent removals left the outbox');
  assert.deepEqual(LM.applySync(a, sent, ans), a, 'idempotent');
  assert.equal(LM.hasPending(a), false);
  // reset: the account's lists are the whole library; what was synced and is not there goes, the rest stays
  const r = LM.applySync(a, {}, { cursor: '40', reset: true, marks: [{ id: 'mk_2', ...mk(CA, 5, 2, 20) }], drafts: [] });
  assert.deepEqual(r.marks.map((m) => m.at).sort(), [11, 20]);
  assert.deepEqual(r.drafts, []);
  assert.equal(LM.applySync(r, {}, null), r, 'no answer, no change');
});

test('library: stored and read back, anything malformed dropped; the JSON-LD names bs:Draft and bs:Mark and leaves out private ones', () => {
  const lib = LM.emptyLibrary();
  lib.marks = [mk(CA, 3, 1, 1795990000000, { section: 'drop' }), mk(CB, 1, 1, 2, { private: true })];
  lib.drafts = [{ cid: CA, title: 'a', at: 1795980000000, bpm: 128 }];
  lib.cursor = '3';
  const back = LM.readLibrary(JSON.stringify(lib));
  assert.deepEqual(back, lib);
  const junk = LM.readLibrary(JSON.stringify({ marks: [{ cid: 'nope', bar: 1, beat: 1, at: 1 }, null], drafts: 'x', cursor: '../', outbox: 5 }));
  assert.deepEqual(junk, LM.emptyLibrary());
  assert.deepEqual(LM.readLibrary('{not json'), LM.emptyLibrary());
  const ld = LM.libraryLd(lib, 'https://beatscript.app');
  assert.equal(ld['@context'].bs, LM.LD_NS);
  assert.deepEqual(ld['@graph'].map((x) => x['@type']), ['bs:Draft', 'bs:Mark']);
  assert.equal(ld['@graph'][1]['bs:marksProgram']['@id'], `https://beatscript.app/p/${CA}`);
  assert.equal(ld['@graph'][1]['schema:url'], `https://beatscript.app/?cid=${CA}#bar=3`);
  assert.ok(!JSON.stringify(ld).includes(CB));
});

test('library (page side): a private build is a draft here that is never sent; a sync pushes, pulls and stores a refused mark once', async () => {
  const { Library, sectionLine } = await J('library.js');
  const store = new Map();
  const storage = { getItem: (k) => (store.has(k) ? store.get(k) : null), setItem: (k, v) => store.set(k, String(v)) };
  const calls = [];
  const events = [];
  const app = {
    user: null,
    emit: (t) => events.push(t),
    api: {
      marksSync: async (body) => {
        calls.push(['sync', body]);
        const first = calls.filter((c) => c[0] === 'sync').length === 1;
        // the first time the account has no copy of the marked program: the mark is skipped (and not answered as stored)
        return { cursor: String(calls.length), marks: first ? [] : body.marks || [], drafts: first ? [] : body.drafts || [], removed: { marks: [], drafts: [] }, skipped: first ? (body.marks || []).map((m) => ({ cid: m.cid, code: 'not_stored', message: 'x' })) : [] };
      },
      putProgram: async (cid, text) => { calls.push(['put', cid, text]); return {}; },
    },
  };
  let t = 1000;
  const lib = new Library(app, { storage, now: () => t });
  lib.recordDraft('#! visibility: private\n#! name: secret\ndeck A: kick x\n', CB, true);
  lib.recordDraft('#! name: open\ndeck A: kick x\n', CA, false);
  lib.addMark(mk(CA, 2, 1, 50), '#! name: open\ndeck A: kick x\n');
  clearTimeout(lib._timer);
  assert.equal(await lib.sync(), false, 'signed out: nothing is sent');
  assert.equal(calls.length, 0);
  assert.match(lib.statusLine(), /Sign in to keep/);
  app.user = { id: 'ed25519:aa' };
  await lib.sync();
  clearTimeout(lib._timer);
  const body = calls[0][1];
  assert.deepEqual(body.drafts.map((d) => d.cid), [CA]);
  assert.ok(!JSON.stringify(body).includes(CB), 'the private draft stays here');
  // the mark was refused as not stored. With no confirmed email nothing is stored behind the person's back, and nothing is asked
  assert.equal(calls.length, 1);
  assert.equal(await lib.storeRefused(), false);
  // once the address is confirmed its public program is stored, and the next sync sends it again
  app.mail = { open: true, confirmed: true };
  assert.equal(await lib.storeRefused(), true);
  assert.deepEqual(calls[1], ['put', CA, '#! name: open\ndeck A: kick x\n']);
  await lib.sync();
  clearTimeout(lib._timer);
  assert.equal(calls[2][1].marks.length, 1);
  assert.deepEqual(calls[2][1].drafts.map((d) => d.cid), [CA], 'its draft goes again too');
  assert.equal(lib.marks[0].synced, true);
  assert.match(lib.statusLine(), /Synced with your account just now/);
  // kept across a reload
  const again = new Library(app, { storage, now: () => t });
  assert.deepEqual(again.drafts.map((d) => d.title), ['open', 'secret']);
  assert.equal(again.text(CA), '#! name: open\ndeck A: kick x\n');
  assert.ok(events.includes('library'));
  // network down: quiet, said in the status line
  app.api.marksSync = async () => { const e = new Error('offline'); e.code = 'network'; throw e; };
  t += 1;
  lib.removeMark(lib.marks[0]);
  clearTimeout(lib._timer);
  assert.equal(await lib.sync(), false);
  assert.match(lib.statusLine(), /no network/);
  assert.equal(LM.syncBody(lib.lib).removed.marks.length, 1, 'the removal waits in the outbox');
  assert.equal(sectionLine('deck A: x\n  drop {\n', 'drop'), 1);
  assert.equal(sectionLine('deck A: x\n', 'drop'), null);
});

test('library: the shadow run finds a line that sounds at a bar, or says it cannot (never throws)', async () => {
  const { lineAtBeat } = await J('library.js');
  const { STARTER: text } = await J('starter.js');
  const line = lineAtBeat(facade, text, 4 * 2, 120);
  assert.ok(line === null || (Number.isInteger(line) && line >= 0 && line < text.split('\n').length), String(line));
  assert.equal(lineAtBeat(facade, 'this is not a program {{{', 0, 120), null);
  assert.equal(lineAtBeat(null, text, 0), null);
});

test('library in the page: the menu button says "marks", the heart is in the transport hidden, and the api posts the sync', async () => {
  const html = fs.readFileSync(path.join(web, 'index.html'), 'utf8');
  const btn = html.match(/<button[^>]*id="btn-marks"[^>]*>.*?<\/button>/s)[0];
  assert.match(btn, /<span class="lbl">marks<\/span>/);
  assert.match(btn, /title="Drafts and marks: what you built and the spots you marked while listening"/);
  const heart = html.match(/<button[^>]*id="btn-mark"[^>]*>/)[0];
  assert.match(heart, /\shidden[\s>]/);
  assert.match(heart, /aria-label="Mark this"/);
  assert.ok(html.indexOf('id="btn-play"') < html.indexOf('id="btn-mark"') && html.indexOf('id="btn-mark"') < html.indexOf('id="t-hint"'));
  const src = fs.readFileSync(path.join(web, 'js', 'panels.js'), 'utf8');
  assert.match(src, /marks: 'Drafts and marks'/);
  const calls = [];
  const { makeApi } = await J('api.js');
  const api = makeApi({ fetchFn: async (u, init) => { calls.push([init.method, u, init.body]); return new Response('{}', { status: 200, headers: { 'content-type': 'application/json' } }); } });
  await api.marksSync({ since: '3' });
  assert.deepEqual(calls[0], ['POST', '/api/marks/sync', '{"since":"3"}']);
});

test('library: labels are cut and made one line before they are sent, so a long #! name: cannot stop a sync', () => {
  assert.equal(LM.label('a\tb  ', 120), 'a b');
  assert.equal(LM.label('x'.repeat(300), 120).length, 120);
  assert.equal(LM.label('é'.repeat(130), 120), 'é'.repeat(120));
  const w = LM.markWire({ cid: CA, title: `t\n${'y'.repeat(200)}`, bar: 1, beat: 1, at: 1795990000000, section: '\u0007' });
  assert.equal(w.title.length, 120);
  assert.ok(!('section' in w));
  assert.equal(LM.draftWire({ cid: CA, title: '\t', at: 1795990000000 }).title, `untitled ${LM.shortCid(CA)}`);
});

test('library: it belongs to the account it syncs with; another account starts over and keeps only what never reached the first', () => {
  const lib = LM.emptyLibrary();
  lib.marks = [mk(CA, 3, 1, 1795990000000, { synced: true }), mk(CB, 1, 1, 1795990000001)];
  lib.cursor = '41';
  const a = LM.forAccount(lib, 'ed25519:aa');
  assert.equal(a.account, 'ed25519:aa');
  assert.equal(a.cursor, '41', 'a library never synced takes the account and keeps its cursor');
  assert.equal(LM.forAccount(a, 'ed25519:aa'), a);
  const b = LM.forAccount(a, 'eip155:0xbb');
  assert.deepEqual([b.account, b.cursor, b.marks.length, b.marks[0].cid], ['eip155:0xbb', '', 1, CB]);
  assert.equal(LM.readLibrary(JSON.stringify(b)).account, 'eip155:0xbb');
  // an answer for another account changes nothing
  assert.equal(LM.applySync(b, {}, { account: 'ed25519:aa', cursor: '99', marks: [] }), b);
});

test('library: a phone mark has a ref and no time or via; the page reads it, keys it by its ref, removes it by its fields', () => {
  const R = '0123456789abcdef0123456789abcdef';
  let lib = LM.emptyLibrary();
  const ans = { cursor: '5', marks: [{ id: 'mk_p', cid: CA, bar: 7, beat: 2, ref: R, source: 'engine', section: 'drop' }], drafts: [] };
  lib = LM.applySync(lib, {}, ans);
  assert.equal(lib.marks.length, 1);
  assert.equal(lib.marks[0].ref, R);
  assert.equal(lib.marks[0].at, undefined, 'no time invented');
  assert.equal(lib.marks[0].via, undefined);
  assert.deepEqual(LM.applySync(lib, {}, ans), lib, 'idempotent by ref');
  assert.equal(LM.readLibrary(JSON.stringify(lib)).marks.length, 1, 'kept across a reload');
  assert.equal(LM.whenLabel(lib.marks[0].at, 1795990000000), '');
  const ld = JSON.stringify(LM.libraryLd(lib, 'https://example.test'));
  assert.ok(!ld.includes('dateCreated') && !ld.includes('markedVia'), ld);
  const rm = LM.removeMark(lib, lib.marks[0]);
  assert.deepEqual(LM.syncBody(rm).removed, { marks: [{ cid: CA, bar: 7, beat: 2, ref: R }], drafts: [] });
  // the account's removal of it (by ref) removes it here
  const gone = LM.applySync(lib, {}, { cursor: '6', marks: [], drafts: [], removed: { marks: [{ id: 'mk_p', cid: CA, bar: 7, beat: 2, ref: R }], drafts: [] } });
  assert.equal(gone.marks.length, 0);
});

// ---- Blocks (js/blocks.js): the host's camera arithmetic, and the stand-in workspace's surface ---------------------------
test('blocks-model: the stored view, the camera (world <-> CSS, zoom about a point, pinch), the backing store, Effects', async () => {
  const bm = await J('blocks-model.js');
  assert.equal(bm.viewOf('blocks'), 'blocks');
  assert.equal(bm.viewOf('timeline'), 'timeline');
  for (const v of [null, '', 'code', 'Blocks', 'Timeline', 'stage']) assert.equal(bm.viewOf(v), 'code');
  const cam = { x: 10, y: 20, zoom: 2 };
  assert.deepEqual(bm.toWorld(cam, 100, 50), { x: 60, y: 45 });
  assert.deepEqual(bm.toCss(cam, 60, 45), { x: 100, y: 50 });
  // the world point under the cursor stays under it
  const z = bm.zoomAt(cam, 100, 50, 1.5);
  assert.equal(z.zoom, 3);
  const w = bm.toWorld(z, 100, 50);
  assert.ok(Math.abs(w.x - 60) < 1e-9 && Math.abs(w.y - 45) < 1e-9);
  assert.equal(bm.zoomAt(cam, 0, 0, 100).zoom, bm.ZOOM_MAX);
  assert.equal(bm.zoomAt(cam, 0, 0, 0.001).zoom, bm.ZOOM_MIN);
  // two fingers apart twice as far: twice the zoom, the midpoint's world point kept under the new midpoint
  const p = bm.pinch({ x: 0, y: 0, zoom: 1 }, { x: 100, y: 100 }, { x: 200, y: 100 }, { x: 50, y: 100 }, { x: 250, y: 100 });
  assert.equal(p.zoom, 2);
  const m = bm.toWorld(p, 150, 100);
  assert.ok(Math.abs(m.x - 150) < 1e-9 && Math.abs(m.y - 100) < 1e-9);
  assert.deepEqual(bm.panBy({ x: 0, y: 0, zoom: 2 }, 20, -10), { x: -10, y: 5, zoom: 2 });
  assert.deepEqual(bm.viewport({ x: 1, y: 2, zoom: 2 }, 800, 600, 2), { x: 1, y: 2, w: 400, h: 300, scale: 4 });
  assert.deepEqual(bm.backing(400, 300, 2), { w: 800, h: 600, ratio: 2 });
  const big = bm.backing(3000, 1000, 2);
  assert.ok(big.w <= bm.MAX_BACKING && big.h <= bm.MAX_BACKING);
  // a wheel pans; Ctrl+wheel (a trackpad pinch) zooms
  assert.deepEqual(bm.wheel({ x: 0, y: 0, zoom: 1 }, { deltaX: 0, deltaY: 30, deltaMode: 0, cx: 0, cy: 0 }), { x: 0, y: 30, zoom: 1 });
  assert.ok(bm.wheel({ x: 0, y: 0, zoom: 1 }, { deltaX: 0, deltaY: -100, deltaMode: 0, ctrlKey: true, cx: 0, cy: 0 }).zoom > 1);
  assert.deepEqual(bm.effectsOf('{"text_changed":true}'), { redraw: false, textChanged: true, edit: null, cursor: null, hit: true, error: null, snapRejected: false, menu: null, clipboard: null, focusChanged: false, info: null, reveal: null });
  assert.equal(bm.effectsOf('not json').hit, true);
  assert.equal(bm.effectsOf({ hit: false }).hit, false);
  assert.equal(bm.effectsOf({ error: 'not a voice' }).error, 'not a voice');
  // contract v1's field kinds: number, name and text are inputs, choice is a picker
  const ed = (kind) => bm.effectsOf({ edit: { piece_id: 7, rect: { x: 0, y: 0, w: 10, h: 10 }, kind, value: 128 } }).edit;
  assert.equal(ed({ kind: 'number' }).kind, 'number');
  assert.equal(ed({ kind: 'name' }).kind, 'text');
  assert.deepEqual([ed({ kind: 'choice', options: ['a', 'b'] }).kind, ed({ kind: 'choice', options: ['a', 'b'] }).options], ['select', ['a', 'b']]);
  assert.equal(ed({ kind: 'number' }).value, '128');
  // a step's picker: labels turn the option words into {value, label}; the hint and its links come through; a link needs a piece
  const step = bm.effectsOf({ edit: { piece_id: 9, rect: { x: 0, y: 0, w: 10, h: 10 }, kind: { kind: 'choice', options: ['x', '~', 'c3'] }, value: 'x', hint: 'a hit plays the root of am, oct 2', option_labels: ['x  hit', '~  rest', 'c3'], links: [{ label: 'key am', piece_id: 4 }, { label: 'bad' }] }, info: 'a hit plays the kick', reveal: { x: 1, y: 2, w: 3, h: 4 } });
  assert.deepEqual(step.edit.options, [{ value: 'x', label: 'x  hit' }, { value: '~', label: '~  rest' }, 'c3']);
  assert.deepEqual([step.edit.hint, step.edit.links], ['a hit plays the root of am, oct 2', [{ label: 'key am', pieceId: 4 }]]);
  assert.deepEqual([step.info, step.reveal.w], ['a hit plays the kick', 3]);
  assert.deepEqual([ed({ kind: 'number' }).hint, ed({ kind: 'number' }).links, ed({ kind: 'number' }).suggestions], ['', [], []]);
  assert.deepEqual(bm.effectsOf({ edit: { piece_id: 2, kind: { kind: 'text' }, value: '', suggestions: ['4 bars', 3, 'after drop'] } }).edit.suggestions, ['4 bars', 'after drop']);
  // a lit cell writes its pitch; a rest, a plain x and an unlabelled cell write nothing
  assert.deepEqual(bm.cellLabel({ on: true, label: 'c3' }), { text: 'c3', size: 10 });
  assert.deepEqual(bm.cellLabel({ on: true, label: 'a#3' }), { text: 'a#3', size: 8 });
  assert.equal(bm.cellLabel({ on: false, label: 'c3' }), null);
  assert.equal(bm.cellLabel({ on: true }), null);
  assert.equal(bm.cellLabel(null), null);
  // revealing a rect: left alone when in view, else centred
  const cam0 = { x: 0, y: 0, zoom: 1 };
  assert.equal(bm.reveal(cam0, { x: 100, y: 100, w: 50, h: 20 }, 800, 600), cam0);
  assert.deepEqual(bm.reveal(cam0, { x: 1000, y: 800, w: 100, h: 20 }, 800, 600), { x: 650, y: 510, zoom: 1 });
  assert.deepEqual(bm.diagsOf('{"items":[{"message":"m","line":2,"col":1}]}'), [{ message: 'm', line: 2, col: 1 }]);
  assert.deepEqual(bm.diagsOf('nope'), []);
  assert.deepEqual(bm.pointerOf('down', { x: 10, y: 0, zoom: 2 }, 20, 40, { pointerId: 3, pointerType: 'touch' }), { kind: 'down', x: 20, y: 20, pointer_id: 3 });
  assert.equal(bm.isDrag(5, 0, false), true);
  assert.equal(bm.isDrag(5, 0, true), false);
});

test('blocks stub: every example reads in and writes out the same text; a step tap and a field edit change only their line', async () => {
  const { Workspace } = await import(pathToFileURL(path.join(web, 'blocks', 'stub', 'beatscript_blocks.js')).href);
  const dir = path.join(here, '..', 'examples');
  for (const f of fs.readdirSync(dir).filter((n) => n.endsWith('.beatscript'))) {
    const text = fs.readFileSync(path.join(dir, f), 'utf8');
    assert.equal(Workspace.from_text(text).to_text(), text, f);
  }
  const text = fs.readFileSync(path.join(dir, 'first-beat.beatscript'), 'utf8');
  const ws = Workspace.from_text(text);
  const { ops } = JSON.parse(ws.layout('{}'));
  const cell = ops.find((o) => o.op === 'cell' && o.step === 1);
  assert.ok(cell, 'a grid cell');
  ws.pointer(JSON.stringify({ kind: 'down', x: cell.x + 2, y: cell.y + 2, pointer_id: 1 }));
  const fx = JSON.parse(ws.pointer(JSON.stringify({ kind: 'up', x: cell.x + 2, y: cell.y + 2, pointer_id: 1 })));
  assert.equal(fx.text_changed, true);
  assert.match(ws.to_text(), /deck A: kick x x ~ ~ x/);
  assert.equal(ws.to_text().split('\n').filter((l, i) => l !== text.split('\n')[i]).length, 1);
  ws.undo();
  assert.equal(ws.to_text(), text);
});

test('blocks-model: the long-press menu, the clipboard, the playing step, a piece brought into view, a problem\'s piece', async () => {
  const bm = await J('blocks-model.js');
  const fx = bm.effectsOf(JSON.stringify({ redraw: true, menu: { piece_id: 7, rect: { x: 1, y: 2, w: 3, h: 4 }, actions: ['copy', 'duplicate', 'delete', 'frobnicate'] }, clipboard: 'tempo 128' }));
  assert.deepEqual(fx.menu, { pieceId: 7, rect: { x: 1, y: 2, w: 3, h: 4 }, actions: ['copy', 'duplicate', 'delete'] });
  assert.equal(fx.clipboard, 'tempo 128');
  assert.equal(bm.effectsOf('{}').menu, null);
  assert.equal(bm.effectsOf('{"menu":{"piece_id":1,"actions":["frobnicate"]}}').menu, null, 'no action this host knows: no menu');
  assert.equal(bm.effectsOf('{}').clipboard, null);
  assert.ok(bm.isStill(3, 4, false) && !bm.isStill(6, 0, false) && bm.isStill(6, 0, true) && !bm.isStill(11, 0, true));
  assert.equal(bm.playStep(null), -1);
  assert.equal(bm.playStep({ running: false, bar: 3.5 }), -1);
  assert.equal(bm.playStep({ running: true, bar: 3 }), 0);
  assert.equal(bm.playStep({ running: true, bar: 3.5 }), 8);
  assert.equal(bm.playStep({ running: true, bar: 12.999 }), 15);
  assert.equal(bm.playStep({ running: true, bar: 2 + 5 / 16 }), 5);
  // a small piece is centred; a big one starts a margin in
  const cam = { x: 0, y: 0, zoom: 2 };
  assert.deepEqual(bm.cameraFor(cam, { x: 1000, y: 500, w: 100, h: 20 }, 800, 600), { x: 850, y: 360, zoom: 2 });
  assert.deepEqual(bm.cameraFor(cam, { x: 1000, y: 500, w: 900, h: 900 }, 800, 600), { x: 976, y: 476, zoom: 2 });
  const diags = JSON.stringify({ items: [{ line: 4, col: 9, message: 'a', piece_id: 12 }, { line: 4, col: 20, message: 'b', piece_id: 13 }, { line: 5, col: 1, message: 'c', piece_id: null }] });
  assert.equal(bm.pieceForDiag(diags, 4, 20), 13);
  assert.equal(bm.pieceForDiag(diags, 4, 1), 12);
  assert.equal(bm.pieceForDiag(diags, 5, 1), null);
  assert.equal(bm.pieceForDiag('not json', 1, 1), null);
});

test('blocks-model: the package loads once however many ask at once (boot and the Blocks switch overlap)', async () => {
  const bm = await J('blocks-model.js');
  // the wasm-bindgen init run twice at once on one module made two instances, and a workspace made in the first was freed
  // in the second's memory: the 'capacity overflow' / 'unreachable' trap on opening Blocks while the page was starting
  let started = 0;
  const gates = [];
  const load = bm.singleFlight(({ stub, fresh }) => {
    started++;
    return new Promise((resolve, reject) => gates.push({ resolve, reject, fresh, stub }));
  }, ({ stub, fresh }) => `${stub ? 'stub' : 'pkg'}:${fresh}`);
  const boot = load({ stub: false, fresh: 0 });
  const click = load({ stub: false, fresh: 0 });
  assert.equal(started, 1, 'the second ask while the first loads does not start a second load');
  assert.equal(boot, click, 'both get the one load');
  gates[0].resolve({ kind: 'wasm', n: 1 });
  assert.deepEqual(await click, { kind: 'wasm', n: 1 });
  assert.equal(await load({ stub: false, fresh: 0 }), await boot, 'after it loaded: the same package, no new load');
  assert.equal(started, 1);
  // a restart after a trap asks for a fresh instance: its own load
  const again = load({ stub: false, fresh: 1 });
  assert.equal(started, 2);
  gates[1].resolve({ kind: 'wasm', n: 2 });
  assert.deepEqual(await again, { kind: 'wasm', n: 2 });
  // a load that fails is forgotten: the next ask tries again
  const bad = load({ stub: true, fresh: 0 });
  gates[2].reject(new Error('offline'));
  await assert.rejects(bad, /offline/);
  const retry = load({ stub: true, fresh: 0 });
  assert.equal(started, 4, 'a failed load is tried again');
  gates[3].resolve({ kind: 'stub' });
  assert.deepEqual(await retry, { kind: 'stub' });
});

test('blocks-model: a finger on a piece: a tap within its jitter, a quick swipe scrolls, a press held first drags', async () => {
  const bm = await J('blocks-model.js');
  // inside the finger's slack nothing has happened, however long it is held (a tap stays a tap)
  assert.equal(bm.touchIntent(6, 4, 0), 'still');
  assert.equal(bm.touchIntent(0, 0, 900), 'still');
  // moved off its press before the lift: a swipe, the canvas scrolls
  assert.equal(bm.touchIntent(0, -40, 60), 'pan');
  assert.equal(bm.touchIntent(12, 0, bm.TOUCH_LIFT_MS - 1), 'pan');
  // held still for the lift, then moved: the piece drags
  assert.equal(bm.touchIntent(0, -40, bm.TOUCH_LIFT_MS), 'drag');
  // the palette does not scroll: its pieces drag at once
  assert.equal(bm.touchIntent(0, 40, 10, { palette: true }), 'drag');
  assert.equal(bm.touchIntent(3, 3, 10, { palette: true }), 'still');
});

test('blocks-model: a touch tablet starts its canvas zoomed in; a mouse and a phone do not', async () => {
  const bm = await J('blocks-model.js');
  assert.equal(bm.TOUCH_ZOOM, 1.25);
  // a desktop (no touch) keeps zoom 1 at every width a canvas has
  assert.deepEqual(bm.initialCamera(1440), { x: -8, y: -8, zoom: 1 });
  assert.deepEqual(bm.initialCamera(834), { x: -8, y: -8, zoom: 1 });
  // a touch tablet, portrait and landscape: TOUCH_ZOOM, so a step cell is 20x25 css px (16x20 world units)
  assert.equal(bm.initialCamera(834, { touch: true }).zoom, 1.25);
  assert.equal(bm.initialCamera(1194, { touch: true }).zoom, 1.25);
  assert.equal(bm.initialCamera(1024, { touch: true }).zoom, 1.25);
  // a canvas under 520 css px (a phone's sheet, a narrow split view) stays a little smaller, touch or not
  assert.equal(bm.initialCamera(390, { touch: true }).zoom, 0.8);
  assert.equal(bm.initialCamera(390).zoom, 0.8);
  // which screens are touch tablets: a coarse pointer on the canvas layout; the phone's list is not one
  assert.equal(bm.touchTablet(true, 'canvas'), true);
  assert.equal(bm.touchTablet(true, 'list'), false);
  assert.equal(bm.touchTablet(false, 'canvas'), false);
});

test('blocks-model: a touch tablet held upright gets the palette as its tabs; sideways, and with a mouse, the panel', async () => {
  const bm = await J('blocks-model.js');
  // iPad Pro 11 and 12.9 upright: tabs; sideways: the panel
  assert.equal(bm.paletteTabs(true, 'canvas', 834, 1194), true);
  assert.equal(bm.paletteTabs(true, 'canvas', 1024, 1366), true);
  assert.equal(bm.paletteTabs(true, 'canvas', 1194, 834), false);
  assert.equal(bm.paletteTabs(true, 'canvas', 1366, 1024), false);
  // a mouse (a tall desktop window too) and the phone's list never ask for them
  assert.equal(bm.paletteTabs(false, 'canvas', 900, 1400), false);
  assert.equal(bm.paletteTabs(false, 'canvas', 1440, 900), false);
  assert.equal(bm.paletteTabs(true, 'list', 390, 844), false);
  // with the tabs asked for, a wide canvas fits the program right of them as a narrow one does
  const cam = { x: -8, y: -8, zoom: 1.25 };
  const list = { bounds: { x: 374, y: 20, w: 600, h: 400 }, ops: [{ op: 'path', piece_id: 0, bbox: { x: -8, y: -8, w: 96, h: 1100 } }] };
  assert.equal(bm.fitCamera(cam, list, 1024), cam, '819 units across: no fit without the tabs');
  assert.deepEqual(bm.fitCamera(cam, list, 1024, true), { x: 374 - 96 - 8, y: -8, zoom: 1.25 });
  // a focus beside the tabs: the piece starts right of the tab strip, not of the 344-unit panel
  const piece = { bounds: { x: 1000, y: 200, w: 300, h: 200 } };
  const upright = bm.focusCamera(piece, 1024, 1300, 1.25, true);
  assert.equal(upright.x, 1000 - bm.PALETTE_TABS_W - 24);
  // the same tablet sideways (no tabs asked for, room for the panel): beside the panel
  const sideways = bm.focusCamera(piece, 1366, 1000, 1.25);
  assert.equal(sideways.x, 1000 - bm.PALETTE_W - 24);
  assert.equal(bm.focusCamera(piece, 1366, 1000, 1.25, false).x, sideways.x);
});

test('blocks-model: on a phone the starting camera puts the program just right of the folded palette', async () => {
  const bm = await J('blocks-model.js');
  const cam = { x: -8, y: -8, zoom: 0.8 };
  const list = { bounds: { x: 374, y: 20, w: 600, h: 400 }, ops: [
    { op: 'path', piece_id: 0, bbox: { x: -8, y: -8, w: 90, h: 900 } }, // the folded palette, pinned left
    { op: 'path', piece_id: 0, bbox: { x: 400, y: 380, w: 60, h: 60 } }, // the trash: not at the left edge
    { op: 'path', piece_id: 5, bbox: { x: -8, y: 0, w: 300, h: 30 } }, // a piece, not chrome
  ] };
  assert.deepEqual(bm.fitCamera(cam, list, 390), { x: 374 - 90 - 12.5, y: -8, zoom: 0.8 });
  assert.equal(bm.fitCamera(cam, list, 1280), cam, 'a wide screen keeps the camera');
  assert.equal(bm.fitCamera(cam, { ops: [] }, 390), cam, 'no bounds: kept');
});

test('fit: the bar\'s tools that do not fit go to the menu, share before generate; enough to free the excess', async () => {
  const { dropOrder, countToDrop, TOOL_PRIORITY, BAR_STEPS } = await J('fit.js');
  const ids = ['btn-generate', 'btn-share'];
  assert.deepEqual(dropOrder(ids), ['btn-share', 'btn-generate'], 'generate stays longest');
  // the menu's own tools never leave it, so they have no priority; fmt is not in the bar (the code editor has it)
  for (const id of ['btn-open', 'btn-export', 'btn-marks', 'btn-user', 'btn-mcp', 'btn-phone', 'btn-beta', 'lnk-docs', 'lnk-grammar', 'lnk-boxes', 'lnk-radio', 'btn-fmt', 'btn-compose']) assert.equal(TOOL_PRIORITY[id], undefined, id);
  assert.ok(ids.every((id) => TOOL_PRIORITY[id] > 0));
  // of equals, the one further right leaves first
  assert.deepEqual(dropOrder(['a', 'b', 'c'], { a: 1, b: 1, c: 2 }), ['b', 'a', 'c']);
  const order = ['t1', 't2', 't3', 't4'];
  const widths = Object.fromEntries(order.map((id) => [id, 70]));
  assert.equal(countToDrop(order, widths, 0, 8, 78), 0, 'nothing over: nothing moves');
  // 1 px over with a menu button that comes in with the first: it (78 + 8) must be freed too, so two 70 px tools (78 each)
  assert.equal(countToDrop(order, widths, 1, 8, 78), 2);
  // the menu button is always there (the bar today): one tool frees enough
  assert.equal(countToDrop(order, widths, 1, 8, 0), 1);
  assert.equal(countToDrop(order, widths, 78, 8), 1);
  assert.equal(countToDrop(order, widths, 79, 8), 2);
  assert.equal(countToDrop(order, widths, 10000, 8, 78), order.length, 'never more than there are');
  assert.deepEqual(BAR_STEPS, ['fit-legal', 'fit-hint', 'fit-status', 'fit-meta'], 'the sound source is behind the gear: no step for it');
});

test('toolbar: the bar is the examples, generate, share and the menu; the menu holds the rest in groups; no compose', () => {
  const html = fs.readFileSync(path.join(web, 'index.html'), 'utf8');
  const top = html.slice(html.indexOf('<header class="top"'), html.indexOf('</header>'));
  const bar = top.slice(top.indexOf('id="tools"'), top.indexOf('id="btn-menu"'));
  const menu = top.slice(top.indexOf('id="tools-more"'));
  const ids = (s) => [...s.matchAll(/<(?:button|a)\b[^>]*\bid="([^"]+)"/g)].map((m) => m[1]);
  assert.deepEqual(ids(bar), ['btn-generate', 'btn-share']);
  assert.ok(top.indexOf('id="examples"') < top.indexOf('id="tools"'), 'the examples picker first');
  assert.deepEqual(ids(menu), ['btn-fmt-m', 'btn-open', 'btn-export', 'btn-audio', 'btn-marks', 'btn-user', 'btn-phone', 'btn-beta', 'lnk-start', 'lnk-docs', 'lnk-grammar', 'lnk-boxes', 'lnk-radio', 'btn-mcp']);
  assert.match(menu, /^id="tools-more">\s*<div class="tm-group tm-bar" id="tools-moved"><\/div>/, 'the bar\'s tools that do not fit go to the menu\'s top');
  assert.doesNotMatch(html, /btn-compose|>compose</);
  // the docs: Start here and the cheat sheet (the id stays #lnk-docs: deploy/live-checks.sh greps it)
  assert.match(menu, /id="lnk-start" href="\/docs\/start-here"[^>]*>.*<span class="lbl">start here<\/span>/);
  assert.match(menu, /id="lnk-docs" href="\/docs\/cheatsheet"[^>]*>.*<span class="lbl">cheat sheet<\/span>/);
  // MCP is the developers' (the jargon behind a heading), and every label is lowercase
  assert.match(menu, /<span class="tm-h" id="tm-dev-h">for developers<\/span>\s*<button[^>]*id="btn-mcp"/);
  for (const m of top.matchAll(/<span class="(?:lbl|lbl-m|tm-h)"[^>]*>([^<]+)<\/span>/g)) assert.equal(m[1], m[1].toLowerCase(), m[1]);
  // the menu button is always shown (no rule hides it while nothing has moved into the menu)
  const css = fs.readFileSync(path.join(web, 'css', 'beatscript.css'), 'utf8');
  assert.doesNotMatch(css, /:not\(\.has-more\)\s*\.tb-menu/);
  // the app wires no compose, and the menu never closes for being empty
  const app = fs.readFileSync(path.join(web, 'js', 'app.js'), 'utf8');
  const panels = fs.readFileSync(path.join(web, 'js', 'panels.js'), 'utf8');
  assert.doesNotMatch(app, /btn-compose|onMenuEmpty/);
  assert.doesNotMatch(panels, /btn-compose|composeBody|seededBody/);
});

test('blocks-model: the palette pieces against their pane (window.__blkBounds), the program\'s first piece (window.__blkStack)', async () => {
  const bm = await J('blocks-model.js');
  const cam = { x: -8, y: -8, zoom: 1 };
  const ops = [
    { op: 'path', piece_id: 0, category: 'raw', bbox: { x: -8, y: -8, w: 344, h: 633 } }, // the pane
    { op: 'path', piece_id: 0, category: 'raw', bbox: { x: -8, y: -8, w: 344, h: 30 } }, // a strip at its top: not the pane
    { op: 'path', piece_id: bm.PALETTE_BASE + 2, category: 'parts', bbox: { x: 8, y: 66, w: 500, h: 34 } },
    { op: 'text', piece_id: bm.PALETTE_BASE + 2, text: 'part', x: 16, y: 80 },
    { op: 'path', piece_id: bm.PALETTE_BASE + 4, category: 'settings', bbox: { x: 8, y: 112, w: 120, h: 34 } },
    { op: 'path', piece_id: 7, category: 'settings', bbox: { x: 382, y: 20, w: 120, h: 34 } }, // the program's: not listed
  ];
  const b = bm.paletteBounds(ops, cam);
  assert.equal(b.length, 2);
  assert.deepEqual(b[0], { label: 'part', right: 516, paneRight: 344 });
  assert.equal(b[1].label, 'settings', 'no text: its category');
  assert.ok(b[1].right <= b[1].paneRight);
  assert.deepEqual(bm.paletteBounds(ops, null), []);
  assert.deepEqual(bm.paletteBounds([], cam), []);
  const pieces = [{ piece_id: 3, rect: { x: 382, y: 72, w: 10, h: 10 } }, { piece_id: 1, rect: { x: 382, y: 32, w: 10, h: 10 } }, { piece_id: bm.PALETTE_BASE + 1, rect: { x: 8, y: 0, w: 1, h: 1 } }];
  assert.deepEqual(bm.firstPiece(pieces, cam), { top: 40, left: 390 });
  assert.equal(bm.firstPiece([], cam), null);
});

test('blocks-model: a focus fits the focused piece beside the palette and under the breadcrumb; the way back out', async () => {
  const bm = await J('blocks-model.js');
  assert.equal(bm.effectsOf('{"focus_changed":true}').focusChanged, true);
  assert.equal(bm.effectsOf('{}').focusChanged, false);
  // a small piece on a wide screen: zoomed in only to the cap (it would fit at 2.16: a small piece must not fill an empty
  // screen), its left edge clear of the palette, its top under the crumbs
  const small = { bounds: { x: 374, y: 60, w: 200, h: 40 } };
  const c = bm.focusCamera(small, 1280, 800);
  assert.equal(c.zoom, bm.FOCUS_ZOOM_MAX);
  assert.equal(bm.FOCUS_ZOOM_MAX, 1.5);
  // at 1.5 the view is 853 wide: the whole palette stays
  assert.equal(c.x, 374 - bm.PALETTE_W - 24);
  assert.equal(c.y, 60 - bm.CRUMB_BAR - 24);
  // from a zoomed-out view the step is capped too: 1.6 times the zoom it came from, 1 at least
  assert.equal(bm.focusCamera(small, 1280, 800, 0.5).zoom, 1);
  assert.ok(Math.abs(bm.focusCamera(small, 1280, 800, 0.8).zoom - 1.28) < 1e-9);
  // a wide piece: the zoom that fits it, never under 0.6
  const wide = { bounds: { x: 374, y: 60, w: 1600, h: 120 } };
  const cw = bm.focusCamera(wide, 1280, 800);
  assert.ok(cw.zoom >= 0.6 && cw.zoom < 1, String(cw.zoom));
  assert.ok((wide.bounds.x + wide.bounds.w - cw.x) * cw.zoom <= 1280 + 1 || cw.zoom === 0.6);
  assert.equal(bm.focusCamera({ bounds: { x: 0, y: 0, w: 0, h: 0 } }, 1280, 800), null);
  assert.equal(bm.focusCamera(null, 1280, 800), null);
  // back out one step: the crumb before the last; 0 is the program
  assert.equal(bm.crumbBack([{ piece_id: 0 }, { piece_id: 7 }, { piece_id: 9 }]), 7);
  assert.equal(bm.crumbBack([{ piece_id: 0 }, { piece_id: 9 }]), 0);
  assert.equal(bm.crumbBack([]), null);
});

test('blocks-model: a focus tween starts where the piece was on screen (the layout changes under it) and eases to the focus', async () => {
  const bm = await J('blocks-model.js');
  const cam = { x: 100, y: 50, zoom: 0.9 };
  // into piece 7: it was at (600, 400) in the program's layout; the focus lays it out alone at (374, 100)
  const prev = [{ piece_id: 3, rect: { x: 374, y: 60, w: 900, h: 600 } }, { piece_id: 7, rect: { x: 600, y: 400, w: 120, h: 30 } }];
  const list = { focus: 7, pieces: [{ piece_id: 7, rect: { x: 374, y: 100, w: 120, h: 30 } }] };
  const from = bm.focusTweenFrom(prev, list, null, cam);
  assert.deepEqual(from, { x: 374 - (600 - 100), y: 100 - (400 - 50), zoom: 0.9 });
  // the piece's screen position is the same under both cameras
  const sx = (r, k) => [(r.x - k.x) * k.zoom, (r.y - k.y) * k.zoom];
  assert.deepEqual(sx(list.pieces[0].rect, from), sx(prev[1].rect, cam));
  // back out to the program: the piece that was focused anchors it
  const out = bm.focusTweenFrom(list.pieces, { focus: null, pieces: prev }, 7, from);
  assert.deepEqual(sx(prev[1].rect, out), sx(list.pieces[0].rect, from));
  // nothing in both layouts: no tween
  assert.equal(bm.focusTweenFrom([], list, null, cam), null);
  // halfway, the eased camera is between the two; at the end it is the target
  const to = bm.focusCamera({ bounds: list.pieces[0].rect }, 1280, 800, cam.zoom);
  const mid = bm.easeCamera(from, to, 0.5);
  assert.ok(mid.zoom > from.zoom && mid.zoom < to.zoom);
  assert.deepEqual(bm.easeCamera(from, to, 1), to);
  assert.ok(bm.FOCUS_EASE_SECS > 0.15 && bm.FOCUS_EASE_SECS <= 0.4);
});

test('blocks-model: follow in Blocks: the spans of what sounds, the camera that keeps it in view, the ease', async () => {
  const bm = await J('blocks-model.js');
  const marks = {
    running: true,
    header: { span: { start: 40, end: 53 } },
    fires: [
      { age_beats: 0.2, spans: [{ start: 70, end: 120 }, { start: 90, end: 95 }], call_sites: [{ start: 1, end: 2 }] },
      { age_beats: 0.4, spans: [{ start: 70, end: 120 }] }, // the same line again: once
      { age_beats: 3, spans: [{ start: 200, end: 210 }] }, // long ago: not now
    ],
  };
  assert.deepEqual(bm.followSpans(marks), [[40, 53], [70, 120]]);
  assert.deepEqual(bm.followSpans({ running: false, header: { span: { start: 1, end: 2 } } }), []);
  assert.deepEqual(bm.followSpans(null), []);
  const cam = { x: -8, y: -8, zoom: 1 };
  // a section in view: leave the camera
  assert.equal(bm.followCamera(cam, { section: { x: 374, y: 20, w: 400, h: 200 } }, 1280, 800), null);
  // a section below the view that fits: its top-left in from the palette and the top
  const below = bm.followCamera(cam, { section: { x: 374, y: 1500, w: 400, h: 200 } }, 1280, 800);
  assert.deepEqual(below, { x: 374 - bm.PALETTE_W - 16, y: 1500 - 16, zoom: 1 });
  // a section too tall for this zoom but not for 0.6: zoomed out to fit it
  const tall = bm.followCamera(cam, { section: { x: 374, y: 20, w: 400, h: 1000 } }, 1280, 800);
  assert.ok(tall.zoom < 1 && tall.zoom >= 0.6, String(tall.zoom));
  // too tall even at 0.6: the sounding lines, a third of the way down, the zoom kept
  const huge = { section: { x: 374, y: 20, w: 400, h: 9000 }, sounding_rect: { x: 400, y: 5000, w: 300, h: 40 } };
  const c = bm.followCamera(cam, huge, 1280, 800);
  assert.equal(c.zoom, 1);
  assert.ok(c.y < 5000 && c.y > 5000 - 800, String(c.y));
  assert.equal(c.x, cam.x, 'the line is across the view already: no sideways move');
  // in a focus the crumb bar is kept clear
  const f = bm.followCamera(cam, { section: { x: 374, y: 1500, w: 400, h: 200 } }, 1280, 800, { focus: true });
  assert.equal(f.y, 1500 - bm.CRUMB_BAR - 16);
  assert.equal(bm.followCamera(cam, {}, 1280, 800), null);
  // the ease: ends where it is going, halfway is halfway (smoothstep)
  const a = { x: 0, y: 0, zoom: 1 };
  const b = { x: 100, y: 50, zoom: 0.5 };
  assert.deepEqual(bm.easeCamera(a, b, 1), b);
  assert.deepEqual(bm.easeCamera(a, b, 0), a);
  assert.deepEqual(bm.easeCamera(a, b, 0.5), { x: 50, y: 25, zoom: 0.75 });
});

test('blocks-theme: the look a viewer gets (default A, a stored choice, the URL for one load), sounds off unless switched on', async () => {
  const bt = await J('blocks-theme.js');
  assert.deepEqual(bt.THEME_IDS, ['a', 'b', 'c', 'classic']);
  assert.equal(bt.DEFAULT_THEME, 'a');
  assert.equal(bt.themeOf(null), 'a', 'nothing stored: the default');
  assert.equal(bt.themeOf('c'), 'c');
  assert.equal(bt.themeOf('classic'), 'classic');
  assert.equal(bt.themeOf('nonsense'), 'a', 'an unknown stored value is not a theme');
  assert.equal(bt.themeOf('c', '?blocks-theme=b'), 'b', 'the URL wins for one load');
  assert.equal(bt.themeOf('c', '?x=1&blocks-theme=classic&y=2'), 'classic');
  assert.equal(bt.themeOf('c', '?blocks-theme=zzz'), 'c', 'an unknown URL value is ignored');
  assert.equal(bt.soundOn(null), false);
  assert.equal(bt.soundOn('0'), false);
  assert.equal(bt.soundOn('1'), true);
  assert.deepEqual(bt.soundFor('a', 'land', false), [], 'off by default: no sound');
  assert.ok(bt.soundFor('a', 'land', true).length > 0);
  assert.deepEqual(bt.soundFor('classic', 'land', true), [], 'classic has none');
  for (const id of ['a', 'b', 'c']) assert.ok(bt.THEMES[id].land && bt.THEMES[id].play, `${id} has both a landing and a gentler playhead landing`);
  for (const id of ['a', 'b', 'c']) assert.ok(bt.THEMES[id].play.flash < bt.THEMES[id].land.flash && bt.THEMES[id].play.squash < bt.THEMES[id].land.squash, `${id}: the playhead lands gentler`);
  assert.equal(bt.THEMES.classic.land, null);
});

test('blocks-theme: a landing falls, squashes and settles, blinks, and ends; reduced motion keeps only a fade', async () => {
  const bt = await J('blocks-theme.js');
  const p = bt.THEMES.a.land;
  assert.equal(bt.landFx(p, -1), null);
  assert.equal(bt.landFx(p, p.dur), null, 'over');
  const fall = bt.landFx(p, 0);
  assert.ok(fall.dy < 0 && Math.abs(fall.dy + p.fall) < 1e-9, 'starts above, falling in');
  const hit = bt.landFx(p, p.fallT + 1e-6);
  assert.ok(hit.dy === 0 && hit.sy < 1 && hit.sx > 1, 'lands squashed: shorter and wider');
  const late = bt.landFx(p, p.dur - 0.01);
  assert.ok(Math.abs(late.sy - 1) < 0.03, 'settled by the end');
  let blinks = 0; let was = false;
  for (let t = 0; t < p.dur; t += 0.005) { const on = bt.landFx(p, t).flash > 0.1; if (on && !was) blinks++; was = on; }
  assert.equal(blinks, p.blinks, 'blinks as many times as the theme says');
  const g = bt.landFx(p, 0.2, { amp: 0.5 });
  const f = bt.landFx(p, 0.2);
  assert.ok(Math.abs(g.sy - 1) <= Math.abs(f.sy - 1) + 1e-9, 'a smaller amp squashes less');
  for (const age of [0, 0.05, 0.2, 0.4]) {
    const r = bt.landFx(p, age, { reduced: true });
    assert.deepEqual([r.sx, r.sy, r.dy], [1, 1, 0], 'reduced motion: nothing moves');
  }
  assert.ok(bt.landFx(p, 0.05, { reduced: true }).flash > bt.landFx(p, 0.4, { reduced: true }).flash, 'reduced: the fade only fades');
});

test('blocks-theme: which pieces landed between two layouts (new, edited, moved), and none for a loaded program', async () => {
  const bt = await J('blocks-theme.js');
  const P = (id, x, y, kind, label, w = 100, h = 30) => ({ piece_id: id, rect: { x, y, w, h }, kind, label });
  const before = [P(1, 0, 0, 'Setting', 'tempo 140'), P(2, 10, 5, 'Field', '140', 30, 18), P(3, 0, 34, 'Setting', 'key fm'), P(4, 10, 39, 'Field', 'fm', 20, 18),
    P(5, 0, 68, 'Let', 'let a = x', 300, 30), P(6, 0, 102, 'Let', 'let b = y', 300, 30), P(7, 200, 110, 'Field', '0.1', 30, 18)];
  // a swing piece (with its own 0.1 field) inserted after tempo: everything below moves down 34; only the new piece lands
  const after = [P(1, 0, 0, 'Setting', 'tempo 140'), P(2, 10, 5, 'Field', '140', 30, 18), P(8, 0, 34, 'Setting', 'swing 0.1'), P(9, 10, 39, 'Field', '0.1', 30, 18),
    P(3, 0, 68, 'Setting', 'key fm'), P(4, 10, 73, 'Field', 'fm', 20, 18), P(5, 0, 102, 'Let', 'let a = x', 300, 30), P(6, 0, 136, 'Let', 'let b = y', 300, 30), P(7, 200, 144, 'Field', '0.1', 30, 18)];
  const ins = bt.landed(before, after);
  assert.deepEqual(ins.map((l) => [l.id, l.kind]), [[8, 'new']], 'the inserted piece only: not its field, not the pieces it pushed down, not another field with the same value');
  // a field edited in place lands, the line around it does not
  const edited = before.map((p) => (p.piece_id === 2 ? { ...p, label: '150' } : p.piece_id === 1 ? { ...p, label: 'tempo 150' } : p));
  assert.deepEqual(bt.landed(before, edited).map((l) => [l.id, l.kind]), [[2, 'edit']]);
  // a piece moved (same look, new place) lands only when it is the one that was carried
  const moved = [before[0], before[1], before[4], before[5], P(3, 0, 136, 'Setting', 'key fm'), P(4, 10, 141, 'Field', 'fm', 20, 18), before[6]];
  assert.deepEqual(bt.landed(before, moved), [], 'no hint: a move is a reshuffle');
  const carried = bt.landed(before, moved, { grabbed: { kind: 'Setting', label: 'key fm', w: 100, h: 30 }, at: { x: 50, y: 150 } });
  assert.deepEqual(carried.map((l) => [l.id, l.kind]), [[3, 'moved']]);
  // nothing before (the first layout), or a whole other program: nothing lands
  assert.deepEqual(bt.landed([], after), []);
  const other = after.map((p) => ({ ...p, label: `${p.label}!`, piece_id: p.piece_id + 100 }));
  assert.deepEqual(bt.landed(before, other), [], 'a loaded program does not rain');
  assert.equal(bt.pieceAt(after, 15, 40).piece_id, 9, 'the innermost piece under a point');
  assert.equal(bt.pieceAt(after, 900, 900), null);
});

test('blocks-theme: the pixel letters (in-repo glyphs), where they are used, the colours, the caps', async () => {
  const bt = await J('blocks-theme.js');
  assert.ok(bt.pixelable('Section 8 bars {'), 'every character of ordinary labels has a glyph');
  assert.ok(!bt.pixelable('é'), 'an unknown character: not pixelable');
  assert.ok(!bt.pixelable(''));
  assert.ok(bt.usePixel('TEMPO', 14, 2), 'a big label on a phone at 2x: pixel letters');
  assert.ok(!bt.usePixel('kick', 10, 0.8), 'a small label at a small scale stays in the page font (legible beats themed)');
  assert.ok(!bt.usePixel('é', 14, 2), 'what has no glyph stays in the page font');
  const r = bt.pixelRects('AB', 10, 20, 24, 12);
  assert.ok(r.length > 10 && r.every((p) => p.y >= 20 - 12 && p.y + p.h <= 20.001), 'the letters sit on the baseline');
  assert.ok(r.every((p) => p.x >= 10 && p.x + p.w <= 34.001), 'and within the width the layout gave them');
  assert.equal(bt.mix('#000000', '#ffffff', 0.5), 'rgba(128,128,128,1)');
  assert.ok(bt.lightness('#ffffff') > 0.99 && bt.lightness('#000000') < 0.01);
  assert.equal(bt.neon('#888888'), '#f2f5ff', 'grey stays near white');
  assert.ok(bt.lightness(bt.neon('#e9e08f')) > 0.8, 'a pale piece colour gives a bright edge and text colour');
  const list = [];
  bt.sparks(list, { x: 0, y: 0, w: 10, h: 10 }, 100, '#fff', 0, 24);
  assert.equal(list.length, 24, 'particles never pass their cap');
  assert.ok(bt.sparkNow(list, 0.1).length === 24 && bt.sparkNow(list, 5).length === 0 && list.length === 0, 'they live and then go');
  assert.equal(bt.phoneLike(900, true), true);
  assert.equal(bt.phoneLike(400, false), true);
  assert.equal(bt.phoneLike(1200, false), false);
  assert.equal(bt.comboNext(3, 10, 10.5), 4);
  assert.equal(bt.comboNext(3, 10, 12), 1, 'a gap restarts the combo');
  assert.equal(bt.sectionName('section drop 8 bars {'), 'drop');
  assert.equal(bt.sectionName('intro:'), 'intro');
  assert.equal(bt.sectionName(''), '');
  const s = bt.spring(0, 0, 1, 0.016);
  assert.ok(s.x > 0 && s.v > 0, 'a spring moves toward its target');
  let st = { x: 0, v: 0 };
  for (let i = 0; i < 300; i++) st = bt.spring(st.x, st.v, 1, 0.016);
  assert.ok(Math.abs(st.x - 1) < 0.01 && Math.abs(st.v) < 0.01, 'and settles on it');
});

test('blocks-mobile: the phone gets the list, the canvas stays for wider pages, ?blocks-layout= picks one for a load', async () => {
  const m = await J('blocks-mobile-model.js');
  assert.equal(m.layoutChoice('', 390), 'list');
  assert.equal(m.layoutChoice('', 412), 'list');
  assert.equal(m.layoutChoice('', 600), 'list');
  assert.equal(m.layoutChoice('', 768), 'canvas', 'a tablet keeps the canvas');
  assert.equal(m.layoutChoice('', 1280), 'canvas');
  assert.equal(m.layoutChoice('?blocks-layout=canvas', 390), 'canvas');
  assert.equal(m.layoutChoice('?x=1&blocks-layout=list', 1280), 'list');
  assert.equal(m.layoutChoice('?blocks-layout=zzz', 390), 'list', 'an unknown value is ignored');
  assert.equal(m.layoutChoice('', 0), 'canvas', 'an unmeasured page is the canvas until it is measured');
});

test('blocks-mobile: rows are the statements, nested ones indented, a pattern a strip of cells, the palette and chrome no rows', async () => {
  const m = await J('blocks-mobile-model.js');
  const R = (x, y, w, h) => ({ x, y, w, h });
  const pieces = [
    { piece_id: 1, kind: 'Header', category: 'comment', rect: R(0, 0, 400, 18), label: '#! beatscript 2' },
    { piece_id: 2, kind: 'Setting', category: 'settings', rect: R(0, 20, 120, 34), label: 'tempo 140' },
    { piece_id: 3, kind: 'Field', category: 'value', rect: R(40, 27, 36, 20), label: '140' },
    { piece_id: 4, kind: 'Let', category: 'structure', rect: R(0, 60, 400, 38), label: 'let kicks = x ~ ~ x' },
    { piece_id: 5, kind: 'Field', category: 'value', rect: R(30, 66, 40, 20), label: 'kicks' },
    { piece_id: 6, kind: 'Pattern', category: 'pattern', rect: R(80, 66, 120, 26), label: 'x ~ ~ x' },
    { piece_id: 7, kind: 'Field', category: 'value', rect: R(84, 68, 16, 20), label: 'x' },
    { piece_id: 8, kind: 'Field', category: 'value', rect: R(104, 68, 16, 20), label: '~' },
    { piece_id: 9, kind: 'Field', category: 'value', rect: R(124, 68, 16, 20), label: '~' },
    { piece_id: 10, kind: 'Field', category: 'value', rect: R(144, 68, 16, 20), label: 'x' },
    { piece_id: 11, kind: 'Section', category: 'structure', rect: R(0, 110, 400, 200), label: 'section verse 8 bars {' },
    { piece_id: 12, kind: 'DeckLine', category: 'deck', rect: R(10, 140, 380, 60), label: 'deck A: kick x ~' },
    { piece_id: 13, kind: 'Comment', category: 'comment', rect: R(10, 210, 380, 18), label: '# a note' },
    { piece_id: (1 << 30) + 5, kind: 'Setting', category: 'settings', rect: R(0, 0, 90, 30), label: 'tempo 120' },
    { piece_id: 0, kind: 'Chrome', category: 'raw', rect: R(0, 0, 10, 10), label: '' },
  ];
  // the #! header lines are no rows (they stay in the text, the CID and the code view); asked for, they are
  assert.deepEqual(m.rowsOf(pieces, { headers: true }).map((r) => r.id), [1, 2, 4, 11, 12, 13]);
  const rows = m.rowsOf(pieces, { errIds: new Set([3]), warnIds: new Set() });
  assert.deepEqual(rows.map((r) => r.id), [2, 4, 11, 12, 13], 'statements and comment lines only; the header, fields, the palette and chrome are not rows');
  assert.deepEqual(rows.map((r) => r.depth), [0, 0, 0, 1, 1], 'what a section holds is indented one level');
  assert.equal(rows[0].err, true, 'a problem on a field marks its row');
  assert.equal(rows[1].err, false);
  const kicks = rows[1];
  assert.equal(kicks.head, 'let kicks', 'the pattern is the strip, not text');
  assert.equal(kicks.strips.length, 1);
  assert.deepEqual(kicks.strips[0].cells.map((c) => c.on), [true, false, false, true]);
  assert.deepEqual(kicks.strips[0].params, [], 'a pattern of steps names nothing');
  assert.equal(m.rowOf(rows, pieces, 3).id, 2, 'a field belongs to the row that holds it');
  assert.equal(m.rowOf(rows, pieces, 12).id, 12, 'the innermost row');
  const live = m.liveRows(rows, { sounding: [4], active: [11] });
  assert.deepEqual([...live].sort(), [11, 4]);
  assert.equal(m.liveRows(rows, null).size, 0);
});

test('blocks-params: a call\'s values are named from the language\'s signatures; its pattern argument is not', async () => {
  const bp = await J('blocks-params.js');
  // the same cases as the Android app's BlocksParamsTest
  assert.deepEqual(bp.leaves('degrade(hats, 0.4, 527)'), [['hats', null], ['0.4', 'drop'], ['527', 'seed']]);
  assert.deepEqual(bp.leaves('maybe(x, 0.5, 3)'), [['x', null], ['0.5', 'chance'], ['3', 'seed']]);
  assert.deepEqual(bp.leaves('e(5, 8)'), [['5', 'hits'], ['8', 'steps']]);
  assert.deepEqual(bp.leaves('euclid(3, 8, 2)'), [['3', 'hits'], ['8', 'steps'], ['2', 'rotate']]);
  // markov's first argument is a key only when it is a word (the generator writes <markov(0.4, 2328) markov(0.4, 4679)>)
  assert.deepEqual(bp.leaves('<markov(0.4, 2328) markov(0.4, 4679)>'), [['0.4', 'density'], ['2328', 'seed'], ['0.4', 'density'], ['4679', 'seed']]);
  assert.deepEqual(bp.leaves('markov(am, 0.6, 9)'), [['am', 'key'], ['0.6', 'density'], ['9', 'seed']]);
  assert.deepEqual(bp.leaves('markov(0.3)'), [['0.3', 'density']]);
  // a group or an expression in an argument is not one value; a nested call names its own
  assert.deepEqual(bp.leaves('every(4, [fill], backbeat)'), [['4', 'every'], ['fill', null], ['backbeat', null]]);
  assert.deepEqual(bp.leaves('transpose(rotate([x ~], 2), 7)'), [['x', null], ['~', null], ['2', 'steps'], ['7', 'semitones']]);
  assert.deepEqual(bp.leaves('e($i + 1, 8)').map((l) => l[1]), [null, null, null, 'steps']);
  assert.ok(bp.leaves('wobble(0.4, 3)').every((l) => l[1] === null), 'an unknown call names nothing');
  assert.deepEqual(bp.leaves('x ~ ~ x').map((l) => l[1]), [null, null, null, null], 'steps outside a call have no names');
  // names only when the cells are the text's values one for one
  assert.deepEqual(bp.paramNames('degrade(hats, 0.4, 527)', ['hats', '0.4', '527']), [null, 'drop', 'seed']);
  assert.deepEqual(bp.paramNames('degrade(hats, 0.4, 527)', ['hats', '0.4']), [], 'split another way: no names rather than wrong ones');
  assert.deepEqual(bp.paramNames('x ~ ~ x', ['x', '~', '~', 'x']), [], 'nothing named: no names');
  assert.deepEqual(bp.signature('poly', ['3']), ['steps']);
  assert.deepEqual(bp.signature('poly', ['x']), []);
});

test('blocks-mobile: the #! header is not drawn as blocks; a press where it was pans; a call\'s values are named', async () => {
  const m = await J('blocks-mobile-model.js');
  const R = (x, y, w, h) => ({ x, y, w, h });
  // the shape of the workspace's layout (crates/beatscript-blocks layout.rs headers()): a hat (a piece 0 path, comment) round
  // a Header piece per #! line, each with its text op, on top of the first stack
  const list = {
    bounds: R(374, 20, 885.85, 2953), focus: null, trash: R(3934, 39934, 52, 52), palette_panel: null,
    pieces: [
      { piece_id: 1, kind: 'Header', category: 'comment', rect: R(382, 32, 178, 18), label: '#! beatscript 2' },
      { piece_id: 2, kind: 'Header', category: 'comment', rect: R(382, 52, 178, 18), label: '#! name: demo' },
      { piece_id: 6, kind: 'Setting', category: 'settings', rect: R(374, 120, 120, 34), label: 'tempo 140' },
      { piece_id: 5, kind: 'Field', category: 'value', rect: R(422, 127, 36, 20), label: '140' },
      { piece_id: 10, kind: 'Let', category: 'structure', rect: R(374, 160, 400, 38), label: 'let h = degrade(hats, 0.4, 527)' },
      { piece_id: 11, kind: 'Pattern', category: 'pattern', rect: R(430, 164, 300, 28), label: 'degrade(hats, 0.4, 527)' },
      { piece_id: 12, kind: 'Field', category: 'value', rect: R(500, 168, 40, 20), label: 'hats' },
      { piece_id: 13, kind: 'Field', category: 'value', rect: R(560, 168, 30, 20), label: '0.4' },
      { piece_id: 14, kind: 'Field', category: 'value', rect: R(600, 168, 40, 20), label: '527' },
      { piece_id: (2 ** 30) + 3, kind: 'Setting', category: 'settings', rect: R(0, 0, 90, 30), label: 'tempo 120' },
    ],
    ops: [
      { op: 'path', piece_id: 0, category: 'comment', bbox: R(374, 20, 194, 100), d: 'M0 0' },
      { op: 'text', piece_id: 1, x: 386, y: 45, text: '#! beatscript 2' },
      { op: 'text', piece_id: 2, x: 386, y: 65, text: '#! name: demo' },
      { op: 'path', piece_id: 6, category: 'settings', bbox: R(374, 120, 120, 34), d: 'M0 0' },
      { op: 'text', piece_id: 6, x: 380, y: 140, text: 'tempo' },
      { op: 'path', piece_id: 0, category: 'raw', bbox: R(3934, 39934, 52, 52), d: 'M0 0' },
    ],
  };
  const { list: out, area } = m.withoutHeader(list);
  assert.deepEqual(area, R(374, 20, 194, 100), 'the hat is where a press pans');
  assert.ok(!out.pieces.some((p) => p.kind === 'Header'), 'no Header pieces');
  assert.ok(!out.ops.some((o) => o.piece_id === 1 || o.piece_id === 2 || (o.op === 'path' && o.piece_id === 0 && o.category === 'comment')), 'neither their ops nor the hat');
  assert.ok(out.ops.some((o) => o.op === 'path' && o.piece_id === 0 && o.category === 'raw'), 'other chrome (the trash) stays');
  assert.equal(out.ops.length, 3);
  assert.equal(out.bounds.y, 120, 'the bounds start below the hat');
  assert.equal(out.bounds.y + out.bounds.h, 20 + 2953, 'and end where they did');
  assert.equal(list.pieces.length, 10, 'the layout it was given is not changed');
  // nothing to hide: the same list
  const plain = { bounds: R(0, 0, 10, 10), pieces: [], ops: [] };
  assert.equal(m.withoutHeader(plain).list, plain);
  assert.equal(m.withoutHeader(plain).area, null);
  // a press on the hidden header pans; on a piece, in a focus or on the palette it does not
  assert.equal(m.onHiddenHeader(out, area, 400, 60), true);
  assert.equal(m.onHiddenHeader(out, area, 400, 130), false, 'below the hat: the tempo');
  assert.equal(m.onHiddenHeader({ ...out, focus: 6 }, area, 400, 60), false, 'in a focus the breadcrumb bar is there');
  assert.equal(m.onHiddenHeader({ ...out, pieces: [...out.pieces, { piece_id: (2 ** 30) + 9, rect: R(380, 40, 60, 30) }] }, area, 400, 60), false, 'a palette piece over it');
  assert.equal(m.onHiddenHeader(out, null, 400, 60), false);
  // the list: no header row, and the call's values named (hats is the pattern argument: no name)
  const rows = m.rowsOf(out.pieces);
  assert.deepEqual(rows.map((r) => r.kind), ['Setting', 'Let']);
  assert.deepEqual(rows[1].strips[0].params, [null, 'drop', 'seed']);
  assert.deepEqual(rows[1].strips[0].cells.map((c) => c.label), ['hats', '0.4', '527']);
  // the canvas: a value's name where it is edited
  assert.equal(m.fieldParam(out.pieces, 13), 'drop');
  assert.equal(m.fieldParam(out.pieces, 14), 'seed');
  assert.equal(m.fieldParam(out.pieces, 12), null, 'a pattern argument');
  assert.equal(m.fieldParam(out.pieces, 5), null, 'a value outside a call');
  assert.equal(m.fieldParam(out.pieces, 999), null);
});

test('blocks-mobile: the sheet dismisses on a swipe down, its camera fits the width, the back chip says where it goes', async () => {
  const m = await J('blocks-mobile-model.js');
  assert.equal(m.isDismissSwipe(4, 80), true);
  assert.equal(m.isDismissSwipe(4, 20), false, 'a short drag is not a dismiss');
  assert.equal(m.isDismissSwipe(120, 70), false, 'a sideways drag is not one');
  const cam = m.sheetCamera({ bounds: { x: 374, y: 100, w: 480, h: 40 } }, 390, 520);
  assert.ok(cam.zoom >= 0.5 && cam.zoom <= 1.5 && cam.zoom < 0.85, 'a wide piece is scaled to the sheet');
  assert.ok(cam.x < 374 && cam.y < 100, 'with a margin and the breadcrumb above it');
  assert.equal(m.sheetCamera(null, 390, 500), null);
  assert.equal(m.backLabel([{ piece_id: 0, label: 'Program' }, { piece_id: 4, label: 'let kicks' }]), 'all blocks');
  assert.equal(m.backLabel([{ piece_id: 0, label: 'Program' }, { piece_id: 9, label: 'section verse' }, { piece_id: 12, label: 'deck A' }]), 'section verse');
  assert.equal(m.backLabel([]), 'all blocks');
  const g = m.groupTemplates([{ group: 'Blocks', id: 1, text: 'a', statement: true }, { group: 'Deck', id: 2, text: 'b' }, { group: 'Blocks', id: 3, text: 'c' }]);
  assert.deepEqual(g.map((x) => [x.group, x.items.length]), [['Blocks', 2], ['Deck', 1]]);
});

test('store toast: the first program the server keeps says so in one line with a learn more link, once per visitor', async () => {
  const { App } = await J('app.js');
  const mem = new Map();
  const prev = Object.getOwnPropertyDescriptor(globalThis, 'localStorage');
  Object.defineProperty(globalThis, 'localStorage', { configurable: true, value: { getItem: (k) => (mem.has(k) ? mem.get(k) : null), setItem: (k, v) => mem.set(k, String(v)), removeItem: (k) => mem.delete(k) } });
  try {
    const toasts = [];
    const page = () => ({ stored: new Set(), examples: [{ cid: 'zExample' }], storeClosure: async () => {}, api: { putProgram: async () => {} }, storedText: () => 'tempo 120\n', toast: (...a) => toasts.push(a) });
    const a = page();
    await App.prototype.ensureStored.call(a, { cid: 'zExample' }, '');
    assert.equal(toasts.length, 0, 'an example is the server\'s own: nothing to say');
    await App.prototype.ensureStored.call(a, { cid: 'z1' }, '');
    assert.equal(toasts.length, 1);
    assert.equal(toasts[0][0], 'Saved publicly (CC0) so the link works.');
    assert.equal(toasts[0][1], 'info');
    assert.deepEqual(toasts[0][3], { href: '/authorship', label: 'learn more' });
    assert.equal(mem.get('beatscript.storeNoted'), '1');
    await App.prototype.ensureStored.call(a, { cid: 'z2' }, '');
    assert.equal(toasts.length, 1, 'once');
    await App.prototype.ensureStored.call(page(), { cid: 'z3' }, '');
    assert.equal(toasts.length, 1, 'once per visitor: another page load says nothing');
    mem.clear();
    await App.prototype.ensureStored.call(page(), { cid: 'z4' }, '');
    assert.equal(toasts.length, 2, 'a visitor who has not been told is told');
  } finally {
    if (prev) Object.defineProperty(globalThis, 'localStorage', prev); else delete globalThis.localStorage;
  }
  // the long explanation is the authorship page's, not the toast's
  assert.doesNotMatch(fs.readFileSync(path.join(web, 'js', 'app.js'), 'utf8'), /The server keeps the programs it streams/);
});

test('the side panel\'s width: within its bounds and the window\'s room, the default for anything else, and what each key asks for', async () => {
  const ds = await J('drawer-size.js');
  const { dflt, min, max, keep, step, bigStep } = ds.DRAWER;
  assert.equal(ds.drawerWidth(null, 1440), dflt);
  for (const bad of ['', 'wide', 'NaN', 'Infinity', '-5', '0']) assert.equal(ds.drawerWidth(bad, 1440), dflt, `stored ${JSON.stringify(bad)}`);
  assert.equal(ds.drawerWidth('512', 1440), 512);
  assert.equal(ds.drawerWidth(10, 1440), min);
  assert.equal(ds.drawerWidth(5000, 1440), max);
  assert.equal(ds.drawerWidth(800, 1000), 1000 - keep, 'a window made narrow keeps some of the page in view');
  assert.ok(ds.drawerWidth(null, 761) === dflt, 'the narrowest window with a handle has room for the default');
  assert.equal(ds.drawerWidth(800, 200), min, 'the least width wins over the room');
  assert.equal(ds.drawerKey('ArrowLeft', 400, 1440), 400 + step);
  assert.equal(ds.drawerKey('ArrowRight', 400, 1440), 400 - step);
  assert.equal(ds.drawerKey('ArrowLeft', 400, 1440, true), 400 + bigStep);
  assert.equal(ds.drawerKey('ArrowRight', min, 1440), min);
  assert.equal(ds.drawerKey('Home', 400, 1440), min);
  assert.equal(ds.drawerKey('End', 400, 1440), max);
  assert.equal(ds.drawerKey('a', 400, 1440), null);
});

test('top-bar modes: generate and radio are one group with one active tab (compose is generate\'s Advanced)', async () => {
  const md = await J('modes-model.js');
  assert.deepEqual(md.MODE_TABS, { generate: 'btn-generate', radio: 'lnk-radio' });
  assert.equal(md.activeMode(null, '/'), null);
  assert.equal(md.activeMode('generate', '/'), 'generate');
  assert.equal(md.activeMode('compose', '/'), null, 'there is no compose panel');
  assert.equal(md.activeMode(null, '/radio'), 'radio', 'the radio page is the radio mode');
  assert.equal(md.activeMode(null, '/radio/'), 'radio');
  assert.equal(md.activeMode('share', '/'), null, 'a popover (share, open) is not a mode');
  assert.equal(md.activeMode('generate', '/radio'), 'generate', 'an open panel is the active one; never two');
  for (const mode of [null, 'generate', 'radio']) {
    const on = Object.values(md.modeStates(mode)).filter(Boolean).length;
    assert.equal(on, mode ? 1 : 0, `at most one tab is active (${mode})`);
  }
});

// ---- Timeline (js/timeline.js): the engine's view (beatscript_timeline_view) drawn; the page's own geometry -------------------
{
  const tm = await J('timeline-model.js');
  // a view as the engine gives it (crates/djlive/src/view.rs to_json, `beatscript.timeline-view/1`): two sections, a part lane, an
  // audio lane with a private sample, a control lane whose `every 2` chip the engine has already spread over its section
  const fixture = () => ({
    schema: 'beatscript.timeline-view/1', cid: 'zFixture', version: 2, tempo: 128, tempo_changes: false, song_bars: 16, seconds: 30, extent: 16, plays_on: false, loops: false,
    sections: [{ name: 'intro', play: 0, start: 0, bars: 8 }, { name: 'drop', play: 1, start: 8, bars: 8 }],
    lanes: [
      { id: 'A.kick', kind: 'part', label: 'A · kick', target: 'A', role: 'kick', inst: null, route: null },
      { id: 'B.bass', kind: 'part', label: 'B · bass · sub-bass', target: 'B', role: 'bass', inst: 'sub-bass', route: null },
      { id: 'row.vox_a', kind: 'audio', label: 'row · → vocoder', target: 'row', role: null, inst: null, route: 'vocoder' },
      { id: 'ctl.master', kind: 'control', label: 'master', target: 'master', role: null, inst: null, route: null },
    ],
    blocks: [
      { lane: 'A.kick', section: 'intro', play: 0, start: 0, bars: 8, label: 'kick x ~ x ~', private: false },
      { lane: 'A.kick', section: 'drop', play: 1, start: 8, bars: 8, label: 'four(kk)', private: false },
      { lane: 'B.bass', section: 'drop', play: 1, start: 8, bars: 8, label: 'bass a2 e2', private: false },
      { lane: 'row.vox_a', section: 'drop', play: 1, start: 8, bars: 8, label: 'vox_a · private', private: true },
      { lane: 'row.pad', section: 'intro', play: 0, start: 0, bars: 4, label: 'row: clip pad', private: false },
    ],
    chips: [{ lane: 'ctl.master', call: 'filter', label: 'master: filter lp 800', at: [8, 10, 12, 14], bars: null }],
  });

  test('timeline-model: the drawing is the engine\'s view, lane by lane; nothing in it is worked out again', () => {
    const m = tm.drawing(fixture());
    assert.equal(m.bars, 16);
    assert.equal(m.songBars, 16);
    assert.equal(m.seconds, 30, 'the song\'s seconds are the view\'s (the engine\'s tempo map)');
    assert.equal(m.playsOn, false);
    assert.equal(m.cid, 'zFixture');
    assert.deepEqual(m.sections.map((s) => [s.name, s.start, s.bars, s.shade]), [['intro', 0, 8, 0], ['drop', 8, 8, 1]]);
    // the labels are the engine's, as given (a lane it does not list is drawn under its id, never dropped)
    assert.deepEqual(m.lanes.map((l) => [l.label, l.kind]), [['A · kick', 'part'], ['B · bass · sub-bass', 'part'], ['row · → vocoder', 'audio'], ['master', 'control'], ['row.pad', 'part']]);
    const kick = m.lanes[0].blocks;
    assert.deepEqual(kick.map((b) => [b.start, b.bars, b.label, b.kind]), [[0, 8, 'kick x ~ x ~', 'part'], [8, 8, 'four(kk)', 'part']]);
    assert.equal(kick[1].title, 'four(kk) · drop · bars 9–16', 'people read bars from 1');
    // privacy is the engine's flag: the block is a labelled placeholder, never the sound
    const vox = m.lanes[2].blocks[0];
    assert.equal(vox.kind, 'private');
    assert.equal(vox.label, 'vox_a · private');
    // a chip is drawn at every bar the engine lists, and no other
    const c = m.lanes[3].chips[0];
    assert.deepEqual(c.at, [8, 10, 12, 14]);
    assert.equal(c.call, 'filter');
    assert.equal(c.bars, 0);
    assert.equal(c.title, 'master: filter lp 800 · bar 9 and 3 more');
    // an audio lane's open sample is an audio block
    const v = fixture(); v.blocks[3].private = false; v.blocks[3].label = 'vox_a';
    assert.equal(tm.drawing(v).lanes[2].blocks[0].kind, 'audio');
    // the drawing goes as far as the view's extent (a chip after the song's end), the song's length stays its own
    const w = fixture(); w.extent = 20; w.chips[0].at = [8, 18.5];
    const mw = tm.drawing(w);
    assert.deepEqual([mw.bars, mw.songBars], [20, 16]);
    // a chip within a bar (`every 1/2`): at its fraction, words with the beat
    const ch = mw.lanes[3].chips[0];
    assert.deepEqual([ch.sub, ch.at], [true, [8, 18.5]]);
    const x = fixture(); x.chips[0].at = [8.5, 9];
    assert.equal(tm.drawing(x, { beatsPerBar: 4 }).lanes[3].chips[0].title, 'master: filter lp 800 · bar 9 beat 3 and 1 more');
    // the beats in a bar are the engine's (facade.beatsPerBar), never a count of the page's own: without it, the bar alone
    assert.equal(tm.drawing(x).lanes[3].chips[0].title, 'master: filter lp 800 · bar 9 and 1 more');
    assert.equal(tm.drawing(x, { beatsPerBar: 3 }).lanes[3].chips[0].title, 'master: filter lp 800 · bar 9 beat 2 and 1 more');
    if (realWasm) assert.equal(tm.drawing(x, { beatsPerBar: facade.beatsPerBar }).lanes[3].chips[0].title, 'master: filter lp 800 · bar 9 beat 3 and 1 more');
  });

  test('timeline-model: a program that plays on is drawn in the engine\'s window (its extent); it has no length of its own', () => {
    const v = { schema: 'beatscript.timeline-view/1', cid: 'z', version: 2, tempo: null, tempo_changes: false, song_bars: null, seconds: null, extent: 16, plays_on: true, loops: false, sections: [], lanes: [{ id: 'A.kick', kind: 'part', label: 'A · kick' }], blocks: [{ lane: 'A.kick', section: '', play: 0, start: 0, bars: 16, label: 'kick x', private: false }], chips: [] };
    const m = tm.drawing(v);
    assert.equal(m.playsOn, true);
    assert.deepEqual([m.bars, m.songBars, m.seconds], [16, null, null]);
    assert.equal(m.lanes[0].blocks[0].bars, 16);
    // a view of no bars still draws one
    assert.equal(tm.drawing({ ...v, extent: 0, song_bars: 0, plays_on: false }).bars, 1);
  });

  test('timeline-model: where the song is, from status (song_bar from 1) and marks (the fraction); none when nothing plays', () => {
    assert.equal(tm.songPosition(null), null);
    assert.equal(tm.songPosition({ running: false, song_bar: 3 }), null);
    assert.equal(tm.songPosition({ running: true, song_bar: 1 }, { bar: 0 }), 0);
    assert.equal(tm.songPosition({ running: true, song_bar: 9 }, { bar: 8.25 }), 8.25);
    assert.equal(tm.songPosition({ running: true, song_bar: 9 }), 8, 'no marks: the whole bar');
    assert.equal(tm.songPosition({ running: true }, { bar: 3.5 }), 3.5, 'no bar in status: the marks');
    assert.equal(tm.songPosition({ running: true, song_bar: 40 }, { bar: 39.5 }), 39.5, 'where it is drawn (held, wrapped) is the engine\'s: playhead');
    assert.equal(tm.songPosition({ running: true }), null);
  });

  test('timeline-model: what a tap says: the bar and section, the render\'s end, and what would seek', () => {
    assert.equal(tm.whereLabel(12, 'build'), 'bar 13 · build');
    assert.equal(tm.whereLabel(0, ''), 'bar 1');
    assert.equal(tm.renderCutNote(256, 300), 'The render covers bars 1–256: the shaded bars after it are not in it.');
    assert.equal(tm.renderCutNote(48, 48), null);
    const hint = (o) => tm.seekHint({ pref: 'auto', canRender: true, rendering: false, playing: false, render: false, same: false, bar: 3, renderedBars: 0, ...o });
    assert.equal(hint({ render: true, same: true, renderedBars: 48 }), null, 'a render of it plays: a tap seeks, nothing to say');
    assert.deepEqual(hint({}), { text: 'Seeking a bar needs the Render source.', action: 'render' });
    assert.deepEqual(hint({ playing: true }), { text: 'Seeking a bar needs the Render source.', action: 'render' }, 'the engine plays it');
    assert.deepEqual(hint({ pref: 'render' }), { text: 'Press Play: a tap then seeks the render.', action: 'play' });
    assert.equal(hint({ pref: 'render', rendering: true }).action, null, 'on its way: nothing to press');
    assert.equal(hint({ render: true, same: false }).action, 'play', 'a render of another program');
    assert.equal(hint({ canRender: false }).action, null, 'a program that cannot be rendered here: no button that cannot work');
    assert.deepEqual(hint({ render: true, same: true, renderedBars: 256, bar: 280.5 }), { text: 'The render stops at bar 256: tap a bar before it.', action: null });
  });

  test('timeline-model: anything that is not a view draws nothing (the page says why instead)', () => {
    assert.equal(tm.drawing(null), null);
    assert.equal(tm.drawing({ ok: true, song_bars: 8 }), null, 'a check report is not a view');
    const v = fixture(); delete v.blocks; delete v.chips;
    assert.equal(tm.drawing(v).lanes.length, 4, 'lanes with nothing placed still draw');
    const w = fixture(); w.chips[0].at = []; w.blocks[0].start = NaN;
    const m = tm.drawing(w);
    assert.equal(m.lanes[3].chips.length, 0, 'a chip with no bar is not drawn');
    assert.equal(m.lanes[0].blocks[0].start, 0, 'never NaN in a style');
  });

  test('timeline-model: what moved into the engine is gone from the page (one source: the engine parses and decides)', () => {
    for (const gone of ['timelineModel', 'privateAssets', 'declaredAssets', 'laneLabel', 'isPrivateBlock', 'blockLabel', 'PLAYS_ON_BARS', 'MAX_REPEATS', 'playheadBar', 'sectionAt']) {
      assert.equal(tm[gone], undefined, `${gone} is the engine's now (djlive::view)`);
    }
    // neither file reads the program's text or the check's report to draw: the view is the engine's, of the text
    for (const f of ['timeline-model.js', 'timeline.js']) {
      // (the code, not its comments, which name the view's schema)
      const src = fs.readFileSync(path.join(web, 'js', f), 'utf8').replace(/\/\*[\s\S]*?\*\//g, '').replace(/^\s*\/\/.*$/gm, '');
      assert.doesNotMatch(src, /\.timeline\b|matchAll|license|\.check\(/, `${f} draws only the engine's view`);
    }
  });

  test('timeline-model: bar width, ruler bars, a still tap, follow scroll, the phone layout and the orientation lock', () => {
    assert.equal(tm.barPx(16, 800), 50);
    assert.equal(tm.barPx(1000, 800), tm.MIN_BAR_PX, 'a long song scrolls sideways instead of squeezing');
    assert.deepEqual(tm.rulerBars(16, 4), [0, 4, 8, 12, 16]);
    assert.deepEqual(tm.rulerBars(5, 2), [0, 2, 4]);
    assert.deepEqual(tm.rulerBars(3, 0), [0, 1, 2, 3], 'a step that is no number is 1');
    assert.equal(tm.barAtX(125, 50), 2.5);
    assert.equal(tm.barAtX(-1, 50), null, 'left of the lanes (the labels)');
    assert.equal(tm.barAtX(10, 0), null);
    assert.equal(tm.barAtX(NaN, 50), null);
    assert.equal(tm.isTap({ dx: 3, dy: 4, ms: 120 }), true);
    assert.equal(tm.isTap({ dx: 30, dy: 0, ms: 120 }), false, 'a drag is not a tap');
    assert.equal(tm.isTap({ dx: 0, dy: 0, ms: 120, scrolled: 40 }), false, 'the lanes scrolled under it: a swipe');
    assert.equal(tm.isTap({ dx: 0, dy: 0, ms: 2000 }), false, 'a long press is not a tap');
    assert.equal(tm.followScroll(100, 0, 400, 2000), 0, 'inside the view: no move');
    assert.equal(tm.followScroll(390, 0, 400, 2000), 290, 'past the right edge: a quarter in');
    assert.equal(tm.followScroll(1990, 0, 400, 2000), 1600, 'never past the end');
    assert.equal(tm.followScroll(null, 37, 400, 2000), 37);
    assert.equal(tm.timelineLayout({ width: 1440, height: 900, coarse: false }), 'full', 'desktop unchanged');
    assert.equal(tm.timelineLayout({ width: 800, height: 1280, coarse: false }), 'full', 'a narrow desktop window is not a phone');
    assert.equal(tm.timelineLayout({ width: 412, height: 915, coarse: true }), 'compact', 'a phone upright: the compact fallback');
    assert.equal(tm.timelineLayout({ width: 915, height: 412, coarse: true }), 'short', 'a phone on its side: the full labels on thin lanes');
    assert.equal(tm.timelineLayout({ width: 844, height: 390, coarse: true }), 'short');
    assert.equal(tm.timelineLayout({ width: 1200, height: 480, coarse: false }), 'short', 'a squat window too');
    assert.equal(tm.timelineLayout({ width: 2252, height: 967, coarse: false }), 'full');
    assert.equal(tm.timelineLayout({ width: 1024, height: 1366, coarse: true }), 'full', 'a tablet: full');
    assert.equal(tm.timelineLayout({ width: 1194, height: 834, coarse: true }), 'full', 'a tablet on its side: full');
    assert.equal(tm.ROTATE_HINT, 'Rotate for timeline');
    assert.equal(tm.shouldLockLandscape({ phone: true, standalone: true, fullscreen: false, canLock: true }), true);
    assert.equal(tm.shouldLockLandscape({ phone: true, standalone: false, fullscreen: true, canLock: true }), true);
    assert.equal(tm.shouldLockLandscape({ phone: true, standalone: false, fullscreen: false, canLock: true }), false, 'a browser tab never tries');
    assert.equal(tm.shouldLockLandscape({ phone: false, standalone: true, fullscreen: true, canLock: true }), false, 'desktop never tries');
    assert.equal(tm.shouldLockLandscape({ phone: true, standalone: true, fullscreen: false, canLock: false }), false);
  });

  const needsWasm = !realWasm && 'needs the built wasm (site/web/wasm)';

  test('timeline view: every shipped example draws from the module, the check\'s program to the bar', { skip: needsWasm }, () => {
    const dir = path.join(here, '..', 'examples');
    let drawn = 0;
    for (const f of fs.readdirSync(dir).filter((x) => x.endsWith('.beatscript'))) {
      const text = fs.readFileSync(path.join(dir, f), 'utf8');
      const r = facade.check(text);
      if (!r.ok) continue;
      const json = facade.timelineView(text);
      const v = JSON.parse(json);
      assert.equal(v.schema, 'beatscript.timeline-view/1', f);
      assert.equal(v.cid, r.cid, `${f}: the view is of the program check names`);
      const m = tm.drawing(v);
      assert.ok(m && m.bars >= 1, f);
      assert.equal(m.bars, Math.max(1, v.extent), `${f}: the drawing goes as far as the view says`);
      if (v.song_bars != null) assert.equal(v.song_bars, r.song_bars, `${f}: the song's length is the check's`);
      if (v.song_bars != null) assert.ok(m.bars >= v.song_bars, `${f}: the whole song is drawn`);
      assert.deepEqual(v.sections.map((s) => s.name), r.sections.map((s) => s.name), `${f}: the check's sections, in order`);
      assert.equal(v.lanes.length, r.timeline.lanes.length, `${f}: a lane for each of the check's`);
      assert.equal(v.blocks.length, r.timeline.blocks.length, `${f}: a block for each of the check's`);
      for (const l of m.lanes) for (const b of l.blocks) {
        assert.ok(b.start >= 0 && b.bars > 0 && b.start + b.bars <= m.bars + 1e-9, `${f}: ${l.id} block inside the drawing`);
        assert.ok(b.label, `${f}: ${l.id} block has words`);
      }
      // the same program reformatted is the same view, byte for byte (it is a function of the CID)
      const canon = r.canonical;
      assert.equal(facade.timelineView(canon), json, `${f}: the canonical text draws the same bytes`);
      drawn++;
    }
    assert.ok(drawn >= 10, `${drawn} examples drawn`);
  });

  test('timeline view: the module answers the engine\'s goldens byte for byte (crates/djlive/tests/fixtures/view)', { skip: needsWasm }, () => {
    const repoRoot = path.join(here, '..', '..');
    for (const [name, rel] of [['placed', 'examples/beatscript/placed.beatscript'], ['audio-stems', 'examples/beatscript/audio-stems.beatscript'], ['acid-chant', 'crates/beatscript-api/tests/timeline/acid-chant.bs']]) {
      const want = fs.readFileSync(path.join(repoRoot, 'crates', 'djlive', 'tests', 'fixtures', 'view', `${name}.json`), 'utf8').replace(/\n$/, '');
      assert.equal(facade.timelineView(fs.readFileSync(path.join(repoRoot, rel), 'utf8')), want, name);
    }
  });

  test('timeline view: a text that does not check throws its first error; the ruler, the tap and the seek are the engine\'s', { skip: needsWasm }, () => {
    assert.throws(() => facade.timelineView('deck A: kick x ~ x ~\ndeck Q: nonsense ((\n'), /^Error: 2:\d+: /);
    assert.equal(facade.rulerStep(9), 4);
    assert.equal(facade.rulerStep(32), 1);
    assert.equal(facade.rulerStep(0), 2 ** 31, 'no width: one label (the engine\'s widest step)');
    assert.equal(facade.rulerStep(NaN), 2 ** 31);
    assert.equal(facade.snapBar(46.5, 48), 46);
    assert.equal(facade.snapBar(99, 48), 47);
    assert.equal(facade.snapBar(-2, 48), 0);
    assert.equal(facade.snapBar(NaN, 48), 0);
    // a tap seeks a render to its bar's second: four beats a bar at the tempo, a section's own tempo included
    const slow = 'tempo 120\nsection verse 4 bars {\n  deck A: kick x ~ x ~\n}\nsection ballad 4 bars {\n  tempo 60\n  deck A: kick x ~ x ~\n}\narrange verse ballad\n';
    assert.equal(facade.barSeconds(slow, 4), 8);
    assert.equal(facade.barSeconds(slow, 5), 12);
    assert.equal(facade.barSeconds(slow, 0), 0);
    assert.throws(() => facade.barSeconds('deck Q: nonsense ((\n', 1), /^Error: 1:/);
    // the end of every shipped example is the check's length: a tap and the render agree on where a bar is
    const dir = path.join(here, '..', 'examples');
    for (const f of fs.readdirSync(dir).filter((x) => x.endsWith('.beatscript'))) {
      const text = fs.readFileSync(path.join(dir, f), 'utf8');
      const r = facade.check(text);
      if (!r.ok || !(r.seconds > 0) || !(r.song_bars > 0) || r.ends) continue;
      assert.ok(Math.abs(facade.barSeconds(text, r.song_bars) - r.seconds) < 0.002, `${f}: bar ${r.song_bars} is ${r.seconds} s`);
    }
  });

  test('timeline view: one program\'s Timeline (BeatscriptTimeline), checked once: the view, the section, the playhead, a tap\'s bar, the tempo map', { skip: needsWasm }, () => {
    const slow = 'tempo 120\nsection verse 4 bars {\n  deck A: kick x ~ x ~\n}\nsection ballad 4 bars {\n  tempo 60\n  deck A: kick x ~ x ~\n}\narrange verse ballad\n';
    const tl = facade.newTimeline(slow);
    assert.equal(tl.json(), facade.timelineView(slow), 'the view is beatscript_timeline_view\'s bytes');
    const v = tl.view();
    assert.deepEqual([v.tempo, v.tempo_changes, v.song_bars, v.seconds, v.extent], [null, true, 8, 24, 8]);
    assert.deepEqual([4, 5, 8.5].map(tl.barSeconds), [8, 12, 26]);
    assert.deepEqual([0, 4.5, 7.99, 8, -1, NaN].map(tl.sectionAt), [0, 1, 1, -1, -1, -1], 'the section under a bar is the engine\'s');
    assert.deepEqual([3.5, 13, -2, NaN].map(tl.playhead), [3.5, 8, 0, 0], 'held to the song');
    assert.deepEqual([6.7, 99, -1].map(tl.snapBar), [6, 7, 0]);
    // its clock is the engine's (BeatscriptClock): one object, and it outlives the Timeline
    const c = tl.clock();
    assert.equal(tl.clock(), c);
    tl.free();
    tl.free();
    assert.equal(tl.freed, true, 'freed once, and a second free is nothing');
    assert.deepEqual([c.secondsAt(5), c.barAt(26), c.bpmAt(10), c.barsIn(23.9), c.barsFor(9)], [12, 8.5, 60, 7, 5], 'after the free');
    assert.equal(c.statusAt(12).section, 'ballad');
    assert.throws(() => facade.newTimeline('deck Q: nonsense ((\n'), /^Error: 1:/);
  });

  test('timeline view: a render of a program whose tempo moves is planned on the tempo map, as long as the check says (examples/beatscript/tempo.beatscript)', { skip: needsWasm }, () => {
    const text = fs.readFileSync(path.join(here, '..', '..', 'examples', 'beatscript', 'tempo.beatscript'), 'utf8');
    const r = facade.check(text);
    const tl = facade.newTimeline(text);
    const plan = renderModel.renderPlan(r, renderModel.RENDER_LIMITS, tl.clock());
    assert.equal(tl.view().tempo, null, 'its tempo moves');
    assert.ok(Math.abs(plan.seconds - r.seconds) < 0.002, `${plan.seconds} s, the check's ${r.seconds} s (to the ms)`);
    assert.notEqual(Math.round((r.song_bars * 240) / r.tempo), Math.round(r.seconds), 'the first tempo\'s would be another length');
    // every bar the Timeline shows is the second the render's clock plays it at, both ways; the grid's beat is the bar's
    for (let bar = 0; bar < r.song_bars; bar++) {
      const t = tl.barSeconds(bar);
      assert.ok(Math.abs(plan.clock.secondsAt(bar) - t) < 1e-9, `bar ${bar + 1}`);
      assert.equal(renderModel.statusAt(t + 0.001, plan).song_bar, bar + 1, `a seek to bar ${bar + 1} reads bar ${bar + 1}`);
      assert.equal(renderModel.statusAt(t, plan).song_bar, bar + 1, `bar ${bar + 1}'s first sample is in it`);
      assert.equal(Math.floor(plan.clock.runBeat(t + 0.001) / 4), bar, `the stream's and the render's grid are in bar ${bar + 1} there`);
    }
    tl.free();
    // and every shipped example whose render is not cut: the plan's seconds are the check's
    const dir = path.join(here, '..', 'examples');
    for (const f of fs.readdirSync(dir).filter((x) => x.endsWith('.beatscript'))) {
      const t2 = fs.readFileSync(path.join(dir, f), 'utf8');
      const r2 = facade.check(t2);
      if (!r2.ok || !r2.arranged || !(r2.seconds > 0) || !(r2.song_bars > 0) || r2.end_bar) continue;
      const tl2 = facade.newTimeline(t2);
      const p2 = renderModel.renderPlan(r2, renderModel.RENDER_LIMITS, tl2.clock());
      if (!p2.cut) assert.ok(Math.abs(p2.seconds - r2.seconds) < 0.002, `${f}: ${p2.seconds} s, the check's ${r2.seconds} s`);
      tl2.free();
    }
  });
}

test('keyhint: the ⌘↵ / Esc hint waits on a touch screen for a hardware keyboard\'s first key; a mouse always has it', async () => {
  const kh = await J('keyhint.js');
  assert.equal(kh.hintHidden(false, false), false, 'a mouse: shown');
  assert.equal(kh.hintHidden(true, false), true, 'a touch screen: hidden');
  assert.equal(kh.hintHidden(true, true), false, 'a touch screen after a hardware key: shown');
  const none = { layoutH: 1194, visualH: 1194 }; // no on-screen keyboard up
  const soft = { layoutH: 1194, visualH: 790 }; // the on-screen keyboard is up
  // an on-screen keyboard's composition is never a hardware key
  assert.equal(kh.hardwareKey({ key: 'a', isComposing: true }, none), false);
  assert.equal(kh.hardwareKey({ key: 'Unidentified', keyCode: 229 }, none), false);
  assert.equal(kh.hardwareKey({ key: 'Process' }, none), false);
  assert.equal(kh.hardwareKey({ key: 'Dead' }, none), false);
  assert.equal(kh.hardwareKey({ key: 'a', keyCode: 229 }, none), false);
  // a letter: a hardware key only with no on-screen keyboard up
  assert.equal(kh.hardwareKey({ key: 'a', keyCode: 65 }, none), true);
  assert.equal(kh.hardwareKey({ key: 'a', keyCode: 65 }, soft), false);
  assert.equal(kh.hardwareKey({ key: 'a', keyCode: 65 }, null), true, 'no visualViewport: taken at its word');
  // keys an on-screen keyboard does not have count even with it up
  for (const e of [{ key: 'Enter', metaKey: true }, { key: 'Escape' }, { key: 'ArrowUp' }, { key: 's', ctrlKey: true }, { key: 'F5' }, { key: 'Meta' }])
    assert.equal(kh.hardwareKey(e, soft), true, JSON.stringify(e));
  // installKeyHint: a fake page
  const mkRoot = () => { const c = new Set(); return { c, classList: { toggle: (n, on) => (on ? c.add(n) : c.delete(n)), add: (n) => c.add(n) } }; };
  const mkWin = (coarse) => {
    const ls = new Map();
    return { ls, innerHeight: 1194, visualViewport: { height: 1194, scale: 1 }, matchMedia: () => ({ matches: coarse }),
      addEventListener: (t, f) => ls.set(t, f), removeEventListener: (t) => ls.delete(t) };
  };
  const mkStore = (v = null) => { const m = new Map(v ? [[kh.HW_KEY, v]] : []); return { getItem: (k) => m.get(k) ?? null, setItem: (k, x) => m.set(k, x), m }; };
  // a mouse: shown from the start, nothing listens
  let root = mkRoot(), win = mkWin(false), store = mkStore();
  assert.equal(kh.installKeyHint(root, { win, store }), null);
  assert.ok(root.c.has(kh.SHOW_CLASS));
  // a touch screen: hidden; the on-screen keyboard's keys leave it hidden; a hardware key shows it and is remembered
  root = mkRoot(); win = mkWin(true); store = mkStore();
  assert.ok(kh.installKeyHint(root, { win, store }));
  assert.ok(!root.c.has(kh.SHOW_CLASS));
  win.visualViewport.height = 790;
  win.ls.get('keydown')({ key: 'a', keyCode: 65 });
  assert.ok(!root.c.has(kh.SHOW_CLASS), 'typed on the on-screen keyboard');
  win.ls.get('keydown')({ key: 'Unidentified', keyCode: 229 });
  assert.ok(!root.c.has(kh.SHOW_CLASS));
  win.visualViewport.height = 1194;
  win.ls.get('keydown')({ key: 'Enter', metaKey: true });
  assert.ok(root.c.has(kh.SHOW_CLASS), 'a hardware key');
  assert.equal(store.m.get(kh.HW_KEY), '1');
  assert.equal(win.ls.has('keydown'), false, 'it stops listening');
  // the same session, another load: shown from the start
  root = mkRoot(); win = mkWin(true);
  assert.equal(kh.installKeyHint(root, { win, store }), null);
  assert.ok(root.c.has(kh.SHOW_CLASS));
});

// ---------------------------------------------------------------------------------------------------------------
// deck-clock.js and engine.js: what a program does on a bar line, and Play right after Stop
// ---------------------------------------------------------------------------------------------------------------

/**
 * Two decks of djrust's net clock (wave/runner.rs), without the sound: `steps` is each step played, {deck, net, step, frame}. A net
 * handed to a playing deck goes in as the bar's last step begins (that step still plays; the count is the new net's from there),
 * and its tempo is the deck's from the hand-over and again as it goes in.
 */
class NetClocks {
  constructor(sr = 48000) {
    this.sr = sr;
    this.frame = 0;
    this.steps = [];
    this.d = {};
    for (const k of ['A', 'B']) this.d[k] = { playing: false, net: null, next: null, tick: 0, tempo: 120, base: 120, at: 0 };
  }
  spt(d) { return (this.sr * 60) / d.tempo / 4; }
  state(k) {
    const d = this.d[k];
    return JSON.stringify({ playing: d.playing, tick: d.tick, position: d.tick + (d.playing ? d.at / this.spt(d) : 0), tempo: d.tempo, baseTempo: d.base });
  }
  set_tempo(k, bpm) { const d = this.d[k]; const f = d.at / this.spt(d); d.tempo = bpm; d.at = f * this.spt(d); }
  hand(k, net, tempo) {
    const d = this.d[k];
    if (d.playing) d.next = { net, tempo }; else { d.net = net; d.tick = 0; }
    d.base = tempo;
    this.set_tempo(k, tempo);
  }
  set_playing(k, on) { const d = this.d[k]; if (on && !d.playing) d.at = this.spt(d) - 1; if (!on) d.tick = 0; d.playing = on; }
  render(l) {
    for (let i = 0; i < l.length; i++, this.frame++) {
      for (const k of ['A', 'B']) {
        const d = this.d[k];
        if (!d.playing) continue;
        d.at += 1;
        if (d.at < this.spt(d)) continue;
        d.at -= this.spt(d);
        this.steps.push({ deck: k, net: d.net, step: d.tick % 16, frame: this.frame });
        d.tick += 1;
        if (d.next && d.tick % 16 === 0) { d.net = d.next.net; d.tick = 0; this.set_tempo(k, d.next.tempo); d.next = null; }
      }
    }
  }
  /** The frames `deck` began a bar on, of `net`. */
  lines(deck, net) { return this.steps.filter((s) => s.deck === deck && s.net === net && s.step === 0).map((s) => s.frame); }
}

/** Render `seconds` in quanta, as the worklet does; `each(second)` before each. */
function runClocks(dj, clock, seconds, each = () => {}) {
  const l = new Float32Array(128);
  const r = new Float32Array(128);
  for (const end = dj.frame + seconds * dj.sr; dj.frame < end;) { each(dj.frame / dj.sr); clock.render(dj, l, r); }
}

test('deck clock: a deck that comes in on another\'s line starts on its first frame, where the other deck\'s net changes too', () => {
  const dj = new NetClocks();
  const c = new DeckClock(dj.sr);
  dj.hand('A', 'one', 120);
  c.set(dj, 'A', true);
  runClocks(dj, c, 0.3, () => c.place(dj, 'A'));
  dj.hand('A', 'two', 120);
  c.landed(dj, 'A', null);
  dj.hand('B', 'two', 120);
  c.landed(dj, 'B', null);
  c.setOnLine(dj, 'B', true, 'A');
  runClocks(dj, c, 3);
  assert.deepEqual(dj.lines('A', 'one'), [0]);
  assert.deepEqual(dj.lines('A', 'two').slice(0, 1), [96000]);
  assert.deepEqual(dj.lines('B', 'two').slice(0, 1), [96000]);
  assert.equal(c.busy, false);
});

test('deck clock: the last step before a new net is the end of the old one, not the top of the new one', () => {
  const dj = new NetClocks();
  const c = new DeckClock(dj.sr);
  dj.hand('A', 'one', 120);
  c.set(dj, 'A', true);
  const at = [];
  runClocks(dj, c, 0.3, () => c.place(dj, 'A'));
  dj.hand('A', 'two', 120);
  c.landed(dj, 'A', null);
  runClocks(dj, c, 1.9, (t) => at.push([t, c.place(dj, 'A').pos, c.decks.A.nets]));
  for (const [t, pos, nets] of at) {
    const bars = t < 2 - 1e-9 ? 0 : 16;
    assert.ok(Math.abs(pos + (nets ? bars : 0) - t * 8) < 0.01, `at ${t} s: ${pos}`);
    if (Math.abs(t - 2) > 0.003) assert.equal(nets, t < 2 ? 0 : 1, `at ${t} s`);
  }
  assert.ok(at.some(([t, pos]) => t > 1.9 && pos > 15.2), 'the last step was seen');
});

test('deck clock: a deck with no net from the line on plays its bar out and no more; a net on its way takes the stop back', () => {
  for (const kept of [false, true]) {
    const dj = new NetClocks();
    const c = new DeckClock(dj.sr);
    for (const d of ['A', 'B']) { dj.hand(d, 'one', 120); c.set(dj, d, true); }
    runClocks(dj, c, 0.3);
    c.setOnLine(dj, 'B', false, 'B');
    if (kept) c.loading('B');
    runClocks(dj, c, 3);
    assert.equal(dj.steps.filter((s) => s.deck === 'B' && s.frame < 96000).length, 16);
    assert.equal(dj.steps.some((s) => s.deck === 'B' && s.frame >= 96000), kept);
    assert.ok(dj.steps.some((s) => s.deck === 'A' && s.frame === 96000), 'the other deck plays on');
  }
});

test('deck clock: a net\'s tempo is the deck\'s from the line it lands on, to the sample, whichever way it goes', () => {
  for (const [a, b, own] of [[120, 60, 60], [60, 120, 120], [97, 141.5, 100], [100, 100, 80]]) {
    const dj = new NetClocks();
    const c = new DeckClock(dj.sr);
    dj.hand('A', 'one', a);
    c.set(dj, 'A', true);
    runClocks(dj, c, 0.3, () => c.place(dj, 'A'));
    dj.hand('A', 'two', own);
    c.landed(dj, 'A', b); // (the program's tempo there, which its net may not have)
    dj.hand('B', 'two', own);
    c.landed(dj, 'B', b);
    c.setOnLine(dj, 'B', true, 'A');
    const line = (240 / a) * dj.sr;
    runClocks(dj, c, 240 / a + 240 / b + 0.1);
    const near = (x, y, why) => assert.ok(Math.abs(x - y) <= 2, `${a} -> ${b}: ${why}: ${x}, not ${y}`);
    near(dj.steps.filter((s) => s.net === 'one').at(-1).frame, (line * 15) / 16, 'the old net\'s last step');
    for (const d of ['A', 'B']) {
      const [first, second] = dj.lines(d, 'two');
      near(first, line, `deck ${d}'s first bar`);
      near(second, line + (240 / b) * dj.sr, `deck ${d}'s second bar`);
    }
  }
});

test('deck clock: the page\'s tempo is for the net it was told of; one kept for the line takes a ramp\'s passes', () => {
  const dj = new NetClocks();
  const c = new DeckClock(dj.sr);
  dj.hand('A', 'one', 100);
  c.set(dj, 'A', true);
  runClocks(dj, c, 0.3);
  c.tempo(dj, 'A', 110, 0);
  assert.equal(dj.d.A.tempo, 110);
  c.tempo(dj, 'A', 90, 1);
  assert.equal(dj.d.A.tempo, 110, 'a report of another net');
  dj.hand('A', 'two', 80);
  c.landed(dj, 'A', null);
  assert.equal(dj.d.A.tempo, 110, 'not before the line');
  c.tempo(dj, 'A', 120, 0);
  assert.equal(dj.d.A.tempo, 120);
  runClocks(dj, c, 2.5);
  assert.equal(dj.d.A.tempo, 80);
});

// ---- the same lines with a recording from this device in the program (audio-deck.js)

/** The decks' nets, a recording 'tape' that starts where it is told, and the two clocks as the worklet joins them. */
function withRecording({ here = true } = {}) {
  const dj = new NetClocks();
  dj.heard = []; // [frame, deck, seconds] of each start, [frame, deck, 'off'] of each stop
  dj.audio_put = (k) => { dj.d[k].playing = false; };
  dj.audio_start = (k, seconds) => dj.heard.push([dj.frame, k, +seconds.toFixed(4)]);
  Object.assign(dj, { audio_begin() {}, audio_finish() {}, audio_drop() {}, audio_bytes: () => 0, memory: () => 0 });
  const set = dj.set_playing.bind(dj);
  dj.set_playing = (k, on) => { if (!on && a.has(k)) dj.heard.push([dj.frame, k, 'off']); set(k, on); };
  const a = new AudioDecks(dj.sr, {
    net: (d) => { const p = c.place(dj, d); return p && c.holds[d] ? { pos: p.pos, bpm: c.holds[d].from } : p; },
    taken: (d) => c.taken(d), post() {},
  });
  const c = new DeckClock(dj.sr, a);
  a.message(dj, { type: 'audioClock', bpm: 120 });
  if (here) a.message(dj, { type: 'audioFinish', id: 'tape', n: 1, frames: dj.sr * 600 });
  const at = (beat, deck, on = true, seconds = 0) => a.message(dj, { type: 'audioAt', at: beat, deck, on, ...(on ? { id: 'tape', seconds, rate: 1 } : {}) });
  return { dj, a, c, at };
}
const within = (x, y, why) => assert.ok(Math.abs(x - y) <= 2, `${why}: ${x}, not ${y}`);

test('deck clock: a net comes in on a recording\'s bar line, on its first frame, whether or not the file is here', () => {
  for (const here of [true, false]) {
    const { dj, c, at } = withRecording({ here });
    at(null, 'A');
    runClocks(dj, c, 0.7);
    dj.hand('B', 'two', 120);
    c.landed(dj, 'B', null);
    c.setOnLine(dj, 'B', true, 'A');
    runClocks(dj, c, 3);
    within(dj.lines('B', 'two')[0], 96000, `file ${here ? 'here' : 'missing'}`);
    assert.equal(c.busy, false);
  }
});

test('deck clock: a net that comes in where the recording rests and nothing plays waits for the program\'s line', () => {
  const { dj, c, at } = withRecording();
  at(null, 'A');
  at(4, 'A', false);
  runClocks(dj, c, 2.5);
  assert.deepEqual(dj.heard, [[0, 'A', 0], [96000, 'A', 'off']]);
  dj.hand('B', 'two', 120);
  c.landed(dj, 'B', null);
  c.setOnLine(dj, 'B', true, 'A');
  runClocks(dj, c, 3);
  within(dj.lines('B', 'two')[0], 192000, 'bar 3');
});

test('deck clock: a recording and a section\'s own tempo begin on the same line, and the recording\'s next line is the net\'s', () => {
  for (const [from, to] of [[120, 60], [60, 120], [97, 141.5]]) {
    const { dj, a, c, at } = withRecording();
    dj.hand('B', 'one', from);
    c.set(dj, 'B', true);
    runClocks(dj, c, 0.3);
    dj.hand('B', 'two', to);
    c.landed(dj, 'B', null);
    at(4, 'A', true, 12);
    const line = (240 / from) * dj.sr;
    runClocks(dj, c, 240 / from);
    at(8, 'A', false);
    runClocks(dj, c, 240 / to + 0.2);
    const [first, second] = dj.lines('B', 'two');
    within(first, line, `${from} -> ${to}: the net`);
    within(dj.heard[0][0], first, `${from} -> ${to}: the recording's start`);
    assert.equal(dj.heard[0][2], 12);
    within(dj.heard[1][0], second, `${from} -> ${to}: its stop, a bar on at the new tempo`);
    assert.ok(Math.abs(a.grid().beat - 4 - (dj.frame - first) / dj.sr / 60 * to) < 0.001);
  }
});

test('deck clock: an edit that puts a recording where a net was: the net stops on the line and nothing meant for it stops the recording', () => {
  const { dj, a, c, at } = withRecording();
  for (const d of ['A', 'B']) { dj.hand(d, 'one', 120); c.set(dj, d, true); }
  runClocks(dj, c, 0.3);
  c.setOnLine(dj, 'A', false, 'A');
  at(4, 'A');
  runClocks(dj, c, 3);
  assert.equal(dj.steps.filter((s) => s.deck === 'A').length, 16);
  assert.equal(dj.heard.length, 1);
  within(dj.heard[0][0], 96000, 'the recording');
  assert.equal(a.state('A').playing, true);
  assert.equal(c.busy, false);
});

/** createEngine on a context of the test's own: what it posts to its worklet (batches opened), and the worklet's mouth. */
async function fakeEngine(o = {}) {
  const { createEngine } = await J('engine.js');
  const sent = [];
  const port = { onmessage: null, postMessage(m) { for (const x of m.type === 'batch' ? m.msgs : [m]) sent.push(x); } };
  const context = {
    sampleRate: 48000, currentTime: 0, destination: {}, audioWorklet: { async addModule() {} },
    createGain: () => ({ gain: { value: 1, setTargetAtTime() {} }, connect() {}, disconnect() {} }),
    createBeatscriptNode() { queueMicrotask(() => port.onmessage({ data: { type: 'ready', version: 'test' } })); return { port, connect() {}, disconnect() {} }; },
  };
  const engine = await createEngine({ context, module: {}, composer: 'inline', ...o });
  const say = (data) => port.onmessage({ data });
  const deck = (playing) => ({ loaded: true, playing, beat: 1, bpm: 120, nets: 0 });
  return { engine, sent, say, report: (turn, a, b) => say({ type: 'grid', t: 0, frame: 0, turn, decks: { A: deck(a), B: deck(b) } }) };
}

test('auto master: the engine takes the program\'s call and the listener\'s switch, and an engine made with it off says so first', async () => {
  const live = (sent) => sent.filter((m) => m.type === 'live').map((m) => [m.method, JSON.parse(m.params)]);
  const { engine, sent } = await fakeEngine();
  assert.deepEqual(live(sent), [], 'on is the default: nothing to say');
  engine.autoMaster(false);
  engine.autoMaster(true);
  await Promise.resolve();
  assert.deepEqual(live(sent), [['master_bus', { auto_bypass: true }], ['master_bus', { auto_bypass: false }]]);
  engine.dispose();
  const off = await fakeEngine({ autoMaster: false });
  await Promise.resolve();
  assert.deepEqual(live(off.sent), [['master_bus', { auto_bypass: true }]]);
  off.engine.dispose();
});

test('listener EQ: the kept setting is read back, bounded, in half dB, and anything else is flat', async () => {
  const { parseEq, eqIsFlat, eqText } = await J('listener-eq.js');
  assert.deepEqual(parseEq('3,-2.5,9'), [3, -2.5, 9]);
  assert.deepEqual(parseEq('40,-40,0.3'), [9, -9, 0.5]);
  for (const bad of ['', null, undefined, 'x', '1,2', '1,2,3,4']) assert.deepEqual(parseEq(bad), [0, 0, 0], String(bad));
  assert.deepEqual(parseEq('NaN,Infinity,1'), [0, 0, 1]);
  assert.ok(eqIsFlat(parseEq('-0,0,0')) && !eqIsFlat([0, 0.5, 0]));
  assert.deepEqual([3, 0, -2.5].map(eqText), ['+3 dB', '0 dB', '−2.5 dB']);
});

test('listener EQ: flat makes and connects nothing; a turn adds a node beside the sound; flat again takes it out; a failure leaves the sound', async () => {
  const { ListenerEqStage } = await J('listener-eq.js');
  const make = (module = async () => 'module') => {
    const wires = [];
    const nodes = [];
    const states = [];
    const end = (name) => ({ name, connect: (to) => wires.push(`${name}>${to.name}`), disconnect: (to) => { for (let i = wires.length; i--;) if (wires[i].startsWith(`${name}>`) && (!to || wires[i].endsWith(`>${to.name}`))) wires.splice(i, 1); } });
    const source = end('source');
    const destination = end('dest');
    source.connect(destination); // the page's own wire: the stage never touches it
    const context = { audioWorklet: { addModule: async () => {} } };
    const makeNode = () => { const n = { ...end('eq'), sent: [], port: { postMessage: (m) => n.sent.push(m) } }; nodes.push(n); return n; };
    return { stage: new ListenerEqStage({ context, source, destination, module, makeNode, onState: (s) => states.push(s) }), wires, nodes, states };
  };
  const a = make();
  a.stage.set([0, 0, 0]);
  await a.stage.loading;
  assert.deepEqual([a.nodes.length, a.wires], [0, ['source>dest']], 'flat: no node, no module asked for');
  a.stage.set([3, 0, 0]);
  a.stage.set([4, 0, 0]); // still loading: the last turn counts
  await a.stage.loading;
  assert.deepEqual([a.nodes.length, a.wires.sort()], [1, ['eq>dest', 'source>dest', 'source>eq']]);
  assert.deepEqual(a.nodes[0].sent, [{ type: 'set', low: 4, mid: 0, high: 0 }]);
  a.stage.set([0, 0, 0]);
  assert.equal(a.wires.length, 3, 'it stays while it fades out');
  a.stage.set([1, 0, 0]);
  a.nodes[0].port.onmessage({ data: { type: 'idle' } });
  assert.equal(a.wires.length, 3, 'turned again before the news came: it stays');
  a.stage.set([0, 0, 0]);
  a.nodes[0].port.onmessage({ data: { type: 'idle' } });
  assert.deepEqual(a.wires, ['source>dest']);
  const w = console.warn;
  console.warn = () => {};
  try {
    const b = make(async () => { throw new Error('no module'); });
    b.stage.set([3, 0, 0]);
    await b.stage.loading;
    assert.deepEqual([b.wires, b.states], [['source>dest'], ['unavailable']]);
    const c = make();
    c.stage.set([3, 0, 0]);
    await c.stage.loading;
    c.nodes[0].port.onmessage({ data: { type: 'error', message: 'trap' } });
    c.stage.set([5, 0, 0]);
    assert.deepEqual([c.wires, c.states.at(-1)], [['source>dest'], 'unavailable']);
  } finally { console.warn = w; }
});

test('listener EQ: "Write to code" is there only where there is a program to write into, and off while flat or while the program has errors', async () => {
  const { listenerEqControls } = await J('listener-eq.js');
  const node = (tag) => {
    const n = { tag, id: '', textContent: '', dataset: {}, attrs: {}, on: {}, kids: [], classList: { add() {} }, append: (...k) => n.kids.push(...k), setAttribute: (k, v) => { n.attrs[k] = v; }, getAttribute: (k) => n.attrs[k] ?? null, addEventListener: (t, f) => { n.on[t] = f; } };
    return n;
  };
  const doc = { createElement: node };
  const plain = node('div');
  listenerEqControls(plain, () => {}, { doc, win: null });
  assert.ok(!plain.kids.some((k) => k.textContent === 'Write to code'), 'the radio has none');
  const host = node('div');
  host.id = 'listener-eq';
  const wrote = [];
  const c = listenerEqControls(host, () => {}, { doc, win: null, onWrite: (v) => wrote.push(v) });
  const key = host.kids.find((k) => k.textContent === 'Write to code');
  const note = host.kids.find((k) => k.className === 'leq-note');
  assert.deepEqual([key.type, key.attrs['aria-disabled'], key.attrs['aria-describedby'], note.id], ['button', 'true', 'listener-eq-note', 'listener-eq-note']);
  key.on.click();
  c.set([3, 0, -2]);
  assert.equal(key.attrs['aria-disabled'], 'false');
  key.on.click();
  c.writable('The program has errors.');
  assert.deepEqual([key.attrs['aria-disabled'], note.textContent], ['true', 'The program has errors.']);
  key.on.click();
  c.writable('');
  c.set([0, 0, 0]);
  key.on.click();
  assert.deepEqual([wrote, key.attrs['aria-disabled']], [[[3, 0, -2]], 'true'], 'pressed while off, nothing is written');
  c.unavailable();
  assert.equal(key.disabled, true);
});

test('listener EQ: a written setting is added by the page until what plays has it, and undo and redo hand it back and forth', async () => {
  const { EqWrites, eqBandsSet } = await J('listener-eq.js');
  const low = [true, false, false];
  const all = [true, true, true];
  // the live engine: the page adds it until the bar the program lands on, band by band
  const w = new EqWrites();
  w.wrote('A', 'B', [3, -2, 0], true);
  assert.deepEqual(w.offset(), [3, -2, 0]);
  w.evaluated('B', false);
  assert.deepEqual(w.offset(), [3, -2, 0], 'evaluated, not landed');
  assert.ok(w.landed(low) && !w.landed(low));
  assert.deepEqual(w.offset(), [0, -2, 0]);
  w.landed(all);
  assert.deepEqual(w.offset(), [0, 0, 0]);
  // undo: the sliders get it back, and what plays still has it, so the page takes it away
  assert.deepEqual(w.edited('B2'), [0, 0, 0], 'another edit is no undo');
  assert.deepEqual([w.edited('A'), w.offset()], [[3, -2, 0], [-3, 2, 0]]);
  assert.deepEqual(w.edited('A'), [0, 0, 0], 'once');
  w.evaluated('A', false); // the engine keeps what a removed line set, until it is set or stopped
  assert.deepEqual(w.offset(), [-3, 2, 0]);
  assert.deepEqual([w.edited('B'), w.offset()], [[-3, 2, 0], [0, 0, 0]], 'redo');
  w.edited('A');
  w.evaluated('A', true); // stopped, then played
  assert.deepEqual(w.offset(), [0, 0, 0]);
  // a render: nothing lands until a new one plays
  const r = new EqWrites();
  r.wrote('A', 'B', [1, 0, 0], true);
  r.wrote('B', 'C', [2, 0, 0], true);
  assert.deepEqual(r.offset(), [3, 0, 0]);
  r.evaluated('C', true);
  assert.deepEqual(r.offset(), [0, 0, 0]);
  assert.deepEqual([r.edited('B'), r.edited('A'), r.offset()], [[2, 0, 0], [1, 0, 0], [-3, 0, 0]], 'two undos');
  // nothing plays: there is nothing to add
  const s = new EqWrites();
  s.wrote('A', 'B', [1, 0, 0], false);
  assert.deepEqual(s.offset(), [0, 0, 0]);
  assert.deepEqual(eqBandsSet([{ op: 'play' }, { op: 'call', noun: 'mixer', params: { master_low: 0 } }, { op: 'call', noun: 'mixer', params: { deck: 'A', high: 0.5 } }]), low);
  assert.deepEqual(eqBandsSet(null), [false, false, false]);
});

test('listener EQ: nothing that makes a program, a render, a request or the engine knows of it', () => {
  const dir = path.join(here, '..', 'web', 'js');
  const may = new Set(['listener-eq.js', 'listener-eq-worklet.js', 'app.js', 'station.js', 'prefs.js']);
  const names = fs.readdirSync(dir).filter((f) => f.endsWith('.js') && !may.has(f) && /listenerEq|listener-eq/i.test(fs.readFileSync(path.join(dir, f), 'utf8')));
  assert.deepEqual(names, []);
});

test('auto master: one switch for the site, on by default, kept in the browser', async () => {
  const { autoMasterOn, autoMasterSwitch } = await J('auto-master.js');
  const mem = new Map();
  const had = Object.getOwnPropertyDescriptor(globalThis, 'localStorage');
  Object.defineProperty(globalThis, 'localStorage', { configurable: true, value: { getItem: (k) => (mem.has(k) ? mem.get(k) : null), setItem: (k, v) => mem.set(k, String(v)), removeItem: (k) => mem.delete(k) } });
  try {
    const box = { checked: null, handlers: {}, addEventListener(t, f) { this.handlers[t] = f; } };
    const heard = [];
    autoMasterSwitch(box, (on) => heard.push(on));
    assert.equal(box.checked, true);
    box.checked = false;
    box.handlers.change();
    assert.equal(autoMasterOn(), false);
    assert.equal(mem.get('beatscript.autoMaster'), 'off');
    box.checked = true;
    box.handlers.change();
    assert.deepEqual([heard, autoMasterOn()], [[false, true], true]);
  } finally {
    if (had) Object.defineProperty(globalThis, 'localStorage', had); else delete globalThis.localStorage;
  }
});

test('engine: Play right after Stop is not shown the program that stopped, so both decks are started', async () => {
  const { engine, sent, say, report } = await fakeEngine();
  report(0, true, true);
  assert.equal(engine.grid().deck, 'A');
  // Stop, as the driver does it: what the runtime puts back, then both decks
  engine.apply([]);
  engine.apply([{ op: 'play', deck: 'A', on: false }, { op: 'play', deck: 'B', on: false }]);
  assert.equal(engine.grid(), null, 'no clock from the moment of the stop');
  await Promise.resolve();
  const offs = sent.filter((m) => m.type === 'play');
  assert.deepEqual(offs.map((m) => [m.deck, m.on, m.atBar, m.turn]), [['A', false, false, undefined], ['B', false, false, 1]]);
  report(0, true, true); // sent before the worklet heard of the stop
  assert.equal(engine.grid(), null, 'a report from before the stop is not news');
  // the next program: its decks start at once, not on a line of the one before
  sent.length = 0;
  engine.apply(['A', 'B'].flatMap((deck) => [{ op: 'load_net', deck, envelope: {} }, { op: 'play', deck, on: true }]));
  const loads = sent.filter((m) => m.type === 'load_share');
  assert.equal(loads.length, 2);
  for (const m of loads) say({ type: 'installed', id: m.id, deck: m.deck, quanta: 1 });
  await Promise.resolve();
  assert.deepEqual(sent.filter((m) => m.type === 'play').map((m) => [m.deck, m.on, m.atBar]), [['A', true, false], ['B', true, false]]);
  report(1, false, false);
  assert.equal(engine.grid(), null, 'nothing plays yet');
  report(1, true, true);
  assert.deepEqual(engine.grid().playing, { A: true, B: true });
  engine.dispose();
});

test('engine: with a recording on, a stop is one stop, and the program after it is not shown the one before', async () => {
  const { engine, sent, say } = await fakeEngine();
  const file = [{ op: 'call', noun: 'deck', params: { action: 'file', deck: 'A', asset: 'sha256:aa' } }, { op: 'call', noun: 'deck', params: { action: 'play', deck: 'A' } }];
  const report = (turn, playing, clock) => say({ type: 'grid', t: 0, frame: 0, turn, clock, decks: { A: { loaded: true, playing, beat: 1, bpm: 120, nets: 0, audio: true }, B: { loaded: true, playing, beat: 1, bpm: 120, nets: 0 } } });
  const off = [{ op: 'play', deck: 'A', on: false }, { op: 'play', deck: 'B', on: false }];
  const info = { tempo: 120, files: [{ name: 'tape', sha256: 'aa' }] };
  engine.audioProgram(info);
  engine.apply(file);
  report(0, true, { deck: 'B', beat: 5, bpm: 120 });
  assert.equal(engine.grid().beat, 5, 'one count for the program');
  // a net's stop on the line the recording took its deck on (an edit) is not the recording's
  engine.apply([{ op: 'play', deck: 'A', on: false }, ...file]);
  await Promise.resolve();
  assert.deepEqual(sent.filter((m) => m.type === 'play'), []);
  assert.ok(engine.grid(), 'nor a stop of the program');
  // the net leaves a bar where nothing plays: the program's clock goes on
  report(0, false, { deck: 'B', beat: 5, bpm: 120 });
  engine.apply([{ op: 'play', deck: 'B', on: false }]);
  assert.ok(engine.grid(), 'nor is a rest of both');
  engine.apply(off);
  engine.resetLive();
  assert.equal(engine.grid(), null);
  engine.audioProgram(info);
  report(0, true, { deck: 'B', beat: 6, bpm: 120 });
  assert.equal(engine.grid(), null, 'a report from before the stop is not news');
  await Promise.resolve();
  assert.deepEqual(sent.filter((m) => m.type === 'play').map((m) => m.turn), [undefined, undefined, 1]);
  assert.deepEqual(sent.filter((m) => m.type.startsWith('audio')).map((m) => [m.type, m.fresh, m.at]).slice(-2), [['audioEnd', undefined, undefined], ['audioClock', true, undefined]]);
  report(1, false, null);
  assert.equal(engine.grid(), null, 'nothing plays yet');
  sent.length = 0;
  engine.apply(file);
  await Promise.resolve();
  assert.equal(sent.find((m) => m.type === 'audioAt').at, null, 'at once');
  engine.dispose();
});

test('engine: a master crush is the master insert\'s, reaches the wheel, and a stop puts it back', async () => {
  const { engine, sent } = await fakeEngine();
  const crush = (params) => ({ op: 'call', noun: 'inserts', params: { target: 'Master', ...params } });
  engine.apply([crush({ action: 'on', effect: 'crush', on: true }), crush({ action: 'set', param: 'crush.mix', value: 0.6 }), crush({ action: 'set', param: 'crush.mix', value: 0.6 })]);
  await Promise.resolve();
  const live = () => sent.filter((m) => m.type === 'live' && m.method === 'inserts').map((m) => JSON.parse(m.params));
  const wheel = () => sent.filter((m) => m.type === 'wheelMaster').map((m) => [m.name, m.value]);
  assert.deepEqual(live(), [{ effect: 'crush', on: true, target: 'master' }, { param: 'crush.mix', target: 'master', value: 0.6 }], 'once each');
  assert.deepEqual(wheel(), [['crush.on', 1], ['crush.mix', 0.6]]);
  assert.equal(sent.some((m) => m.type === 'perform'), false, 'not the decks\' FX units');
  sent.length = 0;
  engine.resetLive();
  await Promise.resolve();
  assert.deepEqual(live().filter((p) => (p.effect || p.param).startsWith('crush')), [{ effect: 'crush', on: false, target: 'master' }, { param: 'crush.mix', value: 1, target: 'master' }, { param: 'crush.bits', value: 0.6, target: 'master' }, { param: 'crush.rate', value: 0.3, target: 'master' }]);
  assert.deepEqual(wheel(), [['crush.on', 0], ['crush.mix', 1], ['crush.bits', 0.6], ['crush.rate', 0.3]]);
  sent.length = 0;
  engine.apply([crush({ action: 'on', effect: 'crush', on: true })]);
  await Promise.resolve();
  assert.deepEqual([live(), wheel()], [[{ effect: 'crush', on: true, target: 'master' }], [['crush.on', 1]]], 'the next program\'s is sent again');
  engine.dispose();
});

test('engine: a duck is sent each time its section comes round, and a stop lets the pump go at once', async () => {
  const { engine, sent } = await fakeEngine();
  const trick = (params) => ({ op: 'call', noun: 'trick', params: { deck: 'B', kind: 'pump', ...params } });
  const on = trick({ action: 'on', amount: 0.292, div: 16, source: 'A' });
  const off = trick({ action: 'off' });
  // `night` and `spot` write the same duck: on, off where the first ends, the same on again, and its off
  for (const c of [on, off, on, off]) engine.apply([c]);
  await Promise.resolve();
  const live = () => sent.filter((m) => m.type === 'live' && m.method === 'trick').map((m) => JSON.parse(m.params));
  assert.deepEqual(live().map((p) => p.action), ['on', 'off', 'on', 'off'], 'the second is not taken for a knob that has not moved');
  sent.length = 0;
  engine.resetLive();
  await Promise.resolve();
  assert.deepEqual(live(), [{ action: 'off', deck: 'B', kind: 'pump', quant: 'now' }]);
  sent.length = 0;
  engine.apply([trick({ action: 'on', kind: 'stutter' })]);
  engine.resetLive();
  await Promise.resolve();
  assert.deepEqual(live().map((p) => p.action), ['on'], 'the next program ducked nothing');
  engine.dispose();
});

test('engine: a duck on the first line goes to a deck that has started, as in the render; a stop before that drops it', async () => {
  const { engine, sent, say, report } = await fakeEngine();
  report(0, false, false);
  const duck = { op: 'call', noun: 'trick', params: { action: 'on', amount: 0.5, deck: 'B', div: 16, kind: 'pump', source: 'A' } };
  const start = [duck, ...['A', 'B'].flatMap((deck) => [{ op: 'load_net', deck, envelope: {} }, { op: 'play', deck, on: true }])];
  const what = () => sent.filter((m) => m.type === 'play' || m.method === 'trick').map((m) => (m.type === 'play' ? `${m.deck} ${m.on}` : `pump ${JSON.parse(m.params).action}`));
  const land = () => { for (const m of sent.filter((x) => x.type === 'load_share')) say({ type: 'installed', id: m.id, deck: m.deck, quanta: 1 }); };
  engine.apply(start);
  await Promise.resolve();
  assert.deepEqual(what(), [], 'nothing before the nets are in');
  land();
  await Promise.resolve();
  assert.deepEqual(what(), ['A true', 'B true', 'pump on']);
  // the same again, stopped while the nets are on their way
  engine.resetLive();
  await Promise.resolve();
  sent.length = 0;
  engine.apply(start);
  engine.resetLive();
  await Promise.resolve();
  land();
  await Promise.resolve();
  assert.ok(!what().includes('pump on'), what().join(', '));
  engine.dispose();
});

test('engine: a deck that goes out is stopped on its line, one that stays keeps the clock, and a tempo names the net it is for', async () => {
  const { engine, sent, report } = await fakeEngine();
  report(0, true, true);
  engine.grid();
  engine.apply([{ op: 'stop_next', deck: 'B' }, { op: 'call', noun: 'deck', params: { action: 'tempo', deck: 'A', bpm: 101 } }]);
  await Promise.resolve();
  assert.deepEqual(sent.find((m) => m.type === 'play'), { type: 'play', deck: 'B', on: false, atBar: true });
  assert.deepEqual(sent.find((m) => m.type === 'tempo'), { type: 'tempo', deck: 'A', bpm: 101, nets: 0 });
  engine.apply([{ op: 'play', deck: 'B', on: false }]);
  assert.equal(engine.grid().deck, 'A', 'one deck stopped is not a stop');
  engine.dispose();
});

test('account: the email view says what the server answered, and only a confirmed address may publish', async () => {
  const A = await import('../web/js/account.js');
  assert.deepEqual([null, { open: false, confirmed: true }, { open: true, confirmed: false }, { open: true, confirmed: true }].map(A.mayPublish), [false, false, false, true]);
  assert.equal(A.emailStatus({ open: false }).form, '', 'closed: no form');
  assert.match(A.emailStatus({ open: true, confirmed: false }).lines[0], /needs a confirmed email/);
  const p = A.emailStatus({ open: true, confirmed: false, pending: 'a\u2026@m\u2026.org' });
  assert.ok(p.state === 'pending' && /30 minutes/.test(p.lines[0]) && p.lines[0].includes('a\u2026@m\u2026.org'));
  const both = A.emailStatus({ open: true, confirmed: true, address: 'a\u2026@m\u2026.org', pending: 'b\u2026@n\u2026.org' });
  assert.equal(both.lines.length, 2, 'a new address waits while the old one stays');
  const pend = (delivery) => A.emailStatus({ open: true, confirmed: false, pending: 'a\u2026@m\u2026.org', delivery });
  assert.match(pend('sending').lines[0], /^Sending/);
  assert.match(pend('sent').lines[0], /was sent.*spam/);
  assert.ok(pend('failed').failed && /could not be sent.*send it again/.test(pend('failed').lines[0]) && pend('failed').form === 'Send it again');
  const { describeError, ApiError } = await import('../web/js/errors.js');
  assert.match(describeError(new ApiError({ status: 429, code: 'mail_limit', retryAfter: 40000 })).title, /after midnight UTC/);
  // the link's token: the fragment and nothing else
  const t = 'A'.repeat(43);
  assert.equal(A.tokenOf(`#${t}`), t);
  for (const bad of ['', '#', '#short', `#${t}?x`, '#z4EBG9j6QXgY1Yz.abc']) assert.equal(A.tokenOf(bad), '', bad);
});

test('account: one key is a plain warning, and both sides of a link read the same sentences', async () => {
  const A = await import('../web/js/account.js');
  const key = `ed25519:${'ab'.repeat(32)}`;
  const one = A.keysNote([{ id: key }]);
  assert.ok(one.warn && /If you lose it, you lose the account/.test(one.text) && /email address can't either/.test(one.text) && /Link a second key/.test(one.text));
  assert.equal(A.keysNote([{ id: key }, { id: 'eip155:0x1' }]).warn, false);
  assert.equal(A.shortKey(key), 'ed25519:abababab…ababab');
  const v = { starter: key, joiner: `eip155:0x${'1'.repeat(40)}`, joining_keys: ['x'], address: 'moves', confirmed: true, moves: { playlists: 1, drafts: 2, marks: 0 } };
  const lines = A.linkLines(v).join(' ');
  assert.ok(lines.includes('0x111111…111111 joins the account of ed25519:abababab…ababab') && lines.includes('1 playlist, 2 drafts.') && /email address becomes the account's/.test(lines) && /cannot be undone/.test(lines), lines);
  assert.match(A.linkLines({ ...v, address: 'none', moves: {} }).join(' '), /no playlists, drafts or marks to move/);
});

test('account: a program goes to the server to play only when it is there already or this account may store it', async () => {
  const { App } = await import('../web/js/app.js');
  const app = (o) => Object.assign(Object.create(App.prototype), { stored: new Set(['zS']), examples: [{ cid: 'zE' }], user: null, mail: null, editor: { text: 'tempo 120\n' } }, o);
  const may = (o, cid = 'zN') => app(o).canStream({ ok: true, cid });
  assert.equal(may({}), false, 'signed out');
  assert.equal(may({}, 'zS'), true, 'signed out, already stored');
  assert.equal(may({}, 'zE'), true, 'an example');
  assert.equal(may({ user: { id: 'x' }, mail: { open: true, confirmed: false } }), false, 'not confirmed');
  assert.equal(may({ user: { id: 'x' }, mail: { open: false, confirmed: true } }), false, 'closed');
  assert.equal(may({ user: { id: 'x' }, mail: { open: true, confirmed: true } }), true, 'confirmed');
  // and an example is never sent: signed out, the server would refuse it, and it plays there as it is
  const puts = [];
  const a = app({ api: { putProgram: async (cid) => { puts.push(cid); } }, storeClosure: async () => {}, storedText: (r, t) => t, _toldStored: true });
  await a.ensureStored({ cid: 'zE' }, 'x');
  await a.ensureStored({ cid: 'zS' }, 'x');
  await a.ensureStored({ cid: 'zN' }, 'x');
  assert.deepEqual(puts, ['zN']);
  const errs = await import('../web/js/errors.js');
  const d = errs.describeError(new errs.ApiError({ status: 403, code: 'confirm_email' }));
  assert.equal(d.link.href, A_PAGE);
});
const A_PAGE = '/confirm-email';
