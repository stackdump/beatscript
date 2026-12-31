/**
 * listener-eq-worklet.js: AudioWorkletProcessor 'beatscript-listener-eq', the audio thread's half of listener-eq.js. The stage
 * is djrust's (`ListenerEq`, from the one BeatScript wasm module: three bands, then a true-peak limiter).
 *
 * It puts out what the stage CHANGES: the sound through it less the sound that came in. The page adds that to the sound itself,
 * which goes on to the speakers beside this node. So flat is silence here and the sound is untouched; the node can come and go
 * while music plays with nothing to hear; and if it fails, the music goes on without the EQ.
 *
 *   page -> worklet   {type:'set', low, mid, high} (dB) | {type:'wasm', bytes} | {type:'dispose'}
 *   worklet -> page   {type:'ready'} | {type:'idle'} (flat, and faded out: the node can go) | {type:'error', message}
 *
 * The scope and the module's glue are the engine's when it is on the same context (engine-worklet.js): one instance.
 */

import './engine-polyfill.js';
import * as glue from '../wasm/beatscript.js';

class ListenerEqProcessor extends AudioWorkletProcessor {
  constructor(options) {
    super();
    this.eq = null;
    this.gone = false;
    this.idle = true;
    this.want = [0, 0, 0];
    this.l = new Float32Array(128);
    this.r = new Float32Array(128);
    this.port.onmessage = (e) => this.onMessage(e.data);
    const module = options && options.processorOptions && options.processorOptions.module;
    if (module) this.up(module);
  }

  up(module) {
    try {
      glue.initSync({ module });
      if (typeof glue.ListenerEq !== 'function') throw new Error('this module has no listener EQ');
      this.eq = new glue.ListenerEq(sampleRate);
      this.eq.set(...this.want);
      this.port.postMessage({ type: 'ready' });
    } catch (e) { this.fail(e); }
  }

  fail(e) {
    this.eq = null;
    this.port.postMessage({ type: 'error', message: String((e && e.message) || e) });
  }

  onMessage(m) {
    if (m.type === 'wasm') this.up(m.bytes);
    else if (m.type === 'set') {
      this.want = [m.low, m.mid, m.high];
      this.idle = false;
      if (this.eq) try { this.eq.set(...this.want); } catch (e) { this.fail(e); }
    } else if (m.type === 'dispose') {
      this.gone = true;
      if (this.eq) try { this.eq.free(); } catch { /* going away */ }
      this.eq = null;
    }
  }

  process(inputs, outputs) {
    if (this.gone) return false;
    const [ol, or] = outputs[0];
    const eq = this.eq;
    if (!eq || this.idle || !ol) return true; // the outputs come as zeros
    const n = ol.length;
    if (this.l.length !== n) { this.l = new Float32Array(n); this.r = new Float32Array(n); }
    const { l, r } = this;
    const il = inputs[0] && inputs[0][0]; // none: nothing is connected, or nothing sounds: the stage hears silence
    const ir = (inputs[0] && inputs[0][1]) || il;
    if (il) { l.set(il); r.set(ir); } else { l.fill(0); r.fill(0); }
    try {
      eq.process(l, r);
      if (eq.idle()) { this.idle = true; this.port.postMessage({ type: 'idle' }); }
    } catch (e) { this.fail(e); return true; }
    for (let i = 0; i < n; i++) {
      ol[i] = il ? l[i] - il[i] : l[i];
      or[i] = il ? r[i] - ir[i] : r[i];
    }
    return true;
  }
}

registerProcessor('beatscript-listener-eq', ListenerEqProcessor);
