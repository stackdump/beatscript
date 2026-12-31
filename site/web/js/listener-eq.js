// The listener's EQ: low, mid and high on what this browser plays (docs/beatscript/listener-eq.md). It is the listener's, kept
// in this browser, one setting for the site (the editor and the radio). The program, its CID, every render, download, stem and
// `listen` are what they were: nothing here is ever sent to the engine, a render or the server.
//
// Where it sits: program, its master and the auto master (all in the engine or in the rendered file), the volume, then this,
// a true-peak limiter last. The sound goes to the speakers as it always did; a worklet beside it adds what the EQ changes
// (listener-eq-worklet.js). Flat, that node is not connected, so flat is the sound as it is without an EQ.

import { prefGet, prefSet } from './prefs.js';

export const EQ_BANDS = Object.freeze([['low', 'Low'], ['mid', 'Mid'], ['high', 'High']]);
export const EQ_MAX_DB = 9;
export const EQ_STEP_DB = 0.5;

export const clampDb = (v) => {
  const n = Number(v);
  return Number.isFinite(n) ? Math.max(-EQ_MAX_DB, Math.min(EQ_MAX_DB, Math.round(n / EQ_STEP_DB) * EQ_STEP_DB)) || 0 : 0;
};

/** [low, mid, high] in dB, from the kept text ("3,0,-2"); anything unreadable is flat. */
export function parseEq(s) {
  const p = String(s ?? '').split(',');
  return p.length === 3 ? p.map(clampDb) : [0, 0, 0];
}

export const listenerEq = () => parseEq(prefGet('listenerEq', ''));
export const eqIsFlat = (v) => v.every((x) => x === 0);
/** "+3 dB", "0 dB", "−2.5 dB" (a real minus sign). */
export const eqText = (v) => `${v > 0 ? '+' : v < 0 ? '−' : ''}${Math.abs(v)} dB`;

/**
 * The stage on a page's sound: what `source` sends to `destination` (they stay connected, and are the page's), with the EQ's
 * difference added at `destination`. `module()` gives the compiled BeatScript module (a promise), asked for on the first turn.
 * `onState('on' | 'flat' | 'unavailable')`.
 */
export class ListenerEqStage {
  constructor({ context, source, destination, module, onState = () => {}, makeNode = (...a) => new AudioWorkletNode(...a) }) {
    Object.assign(this, { ctx: context, source, dest: destination, module, onState, makeNode });
    this.want = [0, 0, 0];
    this.node = null;
    this.connected = false;
    this.failed = false;
    this.loading = null;
  }

  /** Turn the knobs ([low, mid, high] dB). Heard at once; the first turn on a page loads the stage, and the music goes on meanwhile. */
  set(v) {
    this.want = v.map(clampDb);
    if (this.failed) return;
    if (this.node) this.send();
    else if (!eqIsFlat(this.want) && !this.loading) this.loading = this.load();
  }

  async load() {
    try {
      if (!this.ctx.audioWorklet) throw new Error('no AudioWorklet here');
      const [module] = await Promise.all([this.module(), this.ctx.audioWorklet.addModule(new URL('./listener-eq-worklet.js', import.meta.url))]);
      const options = { numberOfInputs: 1, numberOfOutputs: 1, outputChannelCount: [2], channelCount: 2, channelCountMode: 'explicit' };
      const node = this.makeNode(this.ctx, 'beatscript-listener-eq', { ...options, processorOptions: { module } });
      node.port.onmessage = (e) => this.onMessage(e.data);
      node.onprocessorerror = () => this.fail(new Error('the EQ stopped'));
      this.node = node;
      this.send();
    } catch (e) { this.fail(e); }
  }

  send() {
    const [low, mid, high] = this.want;
    const flat = eqIsFlat(this.want);
    if (flat && !this.connected) return;
    // connected before it is told: it puts out silence until its fade begins, so this makes no sound of its own
    if (!this.connected) {
      this.source.connect(this.node);
      this.node.connect(this.dest);
      this.connected = true;
    }
    this.node.port.postMessage({ type: 'set', low, mid, high });
    this.onState(flat ? 'flat' : 'on');
  }

  onMessage(m) {
    if (m.type === 'error') this.fail(new Error(m.message));
    // flat, and faded out: the node leaves (unless a knob was turned again meanwhile)
    else if (m.type === 'idle' && eqIsFlat(this.want)) this.disconnect();
  }

  disconnect() {
    if (!this.connected) return;
    this.connected = false;
    try { this.source.disconnect(this.node); } catch { /* gone */ }
    try { this.node.disconnect(); } catch { /* gone */ }
  }

  fail(e) {
    if (this.failed) return;
    this.failed = true;
    console.warn('beatscript: the EQ does not work here', e);
    this.disconnect();
    this.node = null;
    this.onState('unavailable');
  }
}

const NOTE = 'For your ears, on this device. The track and its downloads stay as they are.';
const NOTE_WRITE = 'For your ears, on this device. Write to code puts it in the track, for everyone who plays it.';

/**
 * What of a written setting is on its way, so that pressing "Write to code" (and undoing it) does not change what is heard now.
 *
 * A write moves the setting from the sliders into the text at once, but what plays has it only when the program that plays does:
 * on the next bar in the live engine, at the next Play for a render or a stream. Until then the page's EQ goes on adding it
 * (`offset`, beside the sliders); after an undo, while what plays still has it, it takes it away. Each write is kept, so undo and
 * redo find theirs by the text (`edited`): the sliders get the setting back on undo and give it up again on redo.
 */
export class EqWrites {
  constructor() {
    this.list = []; // {before, after, db, inText, inEval, heard: [bool x 3]}
  }

  /** A setting was written: `before` became `after`. `playing`: something sounds now, without it. */
  wrote(before, after, db, playing) {
    this.list.push({ before, after, db: [...db], inText: true, inEval: !playing, heard: [!playing, !playing, !playing] });
    if (this.list.length > 32) this.list.shift();
  }

  /** The text is `text` now: what the sliders have to change by, [0, 0, 0] when it is no undo or redo of a write. */
  edited(text) {
    const move = [0, 0, 0];
    const by = (w, k) => { w.inText = k < 0; w.db.forEach((v, i) => { move[i] += k * v; }); };
    const last = this.list.findLast((w) => w.inText && w.before === text);
    if (last) by(last, 1);
    else {
      const next = this.list.find((w) => !w.inText && w.after === text);
      if (next) by(next, -1);
    }
    return move;
  }

  /** `text` was evaluated. `fresh`: what plays is that program from its start (or a render of it), not a change to what plays. */
  evaluated(text, fresh) {
    for (const w of this.list) {
      w.inEval = text === w.before ? false : text === w.after ? true : w.inText;
      if (fresh) w.heard = [w.inEval, w.inEval, w.inEval];
    }
  }

  /** The program that plays set these bands (true for each): it has what its text had. True when that changes the offset. */
  landed(bands) {
    let any = false;
    for (const w of this.list) bands.forEach((b, i) => { if (b && w.heard[i] !== w.inEval) { w.heard[i] = w.inEval; any = true; } });
    return any;
  }

  /** What the page's EQ adds to the sliders, dB. */
  offset() {
    return EQ_BANDS.map((_, i) => this.list.reduce((s, w) => s + w.db[i] * (Number(w.inText) - Number(w.heard[i])), 0));
  }
}

/** The master bands the runtime's commands set: [low, mid, high]. */
export function eqBandsSet(cmds) {
  const calls = (cmds || []).filter((c) => c && c.op === 'call' && c.noun === 'mixer' && c.params);
  return EQ_BANDS.map(([id]) => calls.some((c) => c.params[`master_${id}`] != null));
}

/**
 * The controls, made in `host`: Low, Mid and High (range inputs, so a finger, a mouse, the arrow keys and a screen reader all
 * turn them) and Reset. They show the kept setting, keep it, and call `onChange([low, mid, high])`; a turn in another tab
 * comes here too. With `onWrite` (the editor's: a page with a program to write into) there is a "Write to code" key as well, which
 * calls it with the setting; it is off while the EQ is flat, and while `writable(why)` says why there is nothing to write into.
 * Returns {set(v), get(), writable(why), unavailable()}.
 */
export function listenerEqControls(host, onChange = () => {}, { onWrite = null, doc = globalThis.document, win = globalThis.window } = {}) {
  if (!host) return null;
  const el = (tag, cls, text) => {
    const n = doc.createElement(tag);
    if (cls) n.className = cls;
    if (text != null) n.textContent = text;
    return n;
  };
  let now = listenerEq();
  host.classList.add('leq');
  host.setAttribute('role', 'group');
  host.setAttribute('aria-label', 'EQ for listening');
  const head = el('div', 'leq-head');
  const reset = el('button', 'leq-reset', 'Reset');
  reset.type = 'button';
  reset.setAttribute('aria-label', 'Reset the EQ to flat');
  head.append(el('span', 'leq-h', 'EQ'), reset);
  const rows = EQ_BANDS.map(([id, label], i) => {
    const row = el('label', 'leq-row');
    const input = el('input');
    Object.assign(input, { type: 'range', min: String(-EQ_MAX_DB), max: String(EQ_MAX_DB), step: String(EQ_STEP_DB) });
    input.dataset.band = id;
    input.setAttribute('aria-label', `EQ ${label}`);
    const out = el('output', 'leq-v');
    out.setAttribute('aria-hidden', 'true'); // the input's own value text says it
    row.append(el('span', 'leq-l', label), input, out);
    input.addEventListener('input', () => turn(now.map((v, k) => (k === i ? clampDb(input.value) : v))));
    input.addEventListener('dblclick', () => turn(now.map((v, k) => (k === i ? 0 : v))));
    return { row, input, out };
  });
  const note = el('p', 'leq-note', NOTE);
  host.append(head, ...rows.map((r) => r.row), note);
  let why = '';
  let write = null;
  if (onWrite) {
    write = el('button', 'leq-write', 'Write to code');
    write.type = 'button';
    note.id = `${host.id || 'leq'}-note`;
    write.setAttribute('aria-describedby', note.id);
    write.addEventListener('click', () => { if (write.getAttribute('aria-disabled') !== 'true') onWrite([...now]); });
    host.append(write);
  }

  const show = () => {
    rows.forEach(({ input, out }, i) => {
      input.value = String(now[i]);
      input.setAttribute('aria-valuetext', eqText(now[i]));
      out.textContent = eqText(now[i]);
    });
    // not `disabled`: that would drop the focus of the person who just pressed it
    reset.setAttribute('aria-disabled', String(eqIsFlat(now)));
    if (write) {
      write.setAttribute('aria-disabled', String(eqIsFlat(now) || !!why));
      note.textContent = eqIsFlat(now) ? NOTE : why || NOTE_WRITE;
    }
  };
  const turn = (v, keep = true) => {
    now = v.map(clampDb);
    if (keep) prefSet('listenerEq', now.join(','));
    show();
    onChange(now);
  };
  reset.addEventListener('click', () => { if (!eqIsFlat(now)) turn([0, 0, 0]); });
  if (win && win.addEventListener) {
    win.addEventListener('storage', (e) => {
      if (e.key == null || e.key === 'beatscript.listenerEq') turn(listenerEq(), false);
    });
  }
  show();
  return {
    set: (v) => turn(v),
    get: () => [...now],
    /** `text`: why the setting cannot be written into the program now ('' when it can). */
    writable(text) {
      if (!write || why === text) return;
      why = text;
      show();
    },
    unavailable() {
      for (const { input } of rows) input.disabled = true;
      reset.disabled = true;
      if (write) write.disabled = true;
      note.textContent = 'The EQ does not work in this browser.';
    },
  };
}
