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

const clampDb = (v) => {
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

/**
 * The controls, made in `host`: Low, Mid and High (range inputs, so a finger, a mouse, the arrow keys and a screen reader all
 * turn them) and Reset. They show the kept setting, keep it, and call `onChange([low, mid, high])`; a turn in another tab
 * comes here too. Returns {set(v), unavailable()}.
 */
export function listenerEqControls(host, onChange = () => {}, { doc = globalThis.document, win = globalThis.window } = {}) {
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
  const note = el('p', 'leq-note', 'For your ears, on this device. The track and its downloads stay as they are.');
  host.append(head, ...rows.map((r) => r.row), note);

  const show = () => {
    rows.forEach(({ input, out }, i) => {
      input.value = String(now[i]);
      input.setAttribute('aria-valuetext', eqText(now[i]));
      out.textContent = eqText(now[i]);
    });
    // not `disabled`: that would drop the focus of the person who just pressed it
    reset.setAttribute('aria-disabled', String(eqIsFlat(now)));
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
    unavailable() {
      for (const { input } of rows) input.disabled = true;
      reset.disabled = true;
      note.textContent = 'The EQ does not work in this browser.';
    },
  };
}
