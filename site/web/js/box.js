/*
 * box.js: <beatscript-box>, a BeatScript music box on any page.
 *
 *   <script type="module" src="https://beatscript.app/js/box.js"></script>
 *   <beatscript-box name="acid" seed="k3x9q" cutoff="70"></beatscript-box>
 *   <beatscript-box name="radio" station="z4EBG9j..." n="3" size="large"></beatscript-box>
 *
 * Attributes:
 *   name       acid, tropical, deep, dnb, bossa, likstatik or radio
 *   seed       the song, as the box's own address has it after `#` (letters and digits); none: a new song each time
 *   the knobs  each by the name written on the box, in the units it reads out: 0 to 100, and `pace` in beats a minute
 *              acid: cutoff resonance; tropical: sun tide pace pluck; deep: depth haze pace swing; dnb: roll growl pace swing;
 *              bossa: breeze warmth pace spice
 *              likstatik: lick static
 *   station n  the radio's station (its program text or its CID, as <beatscript-radio> takes it) and the position to start at
 *   size       small (240 px wide), medium (360, the default), large (520), or a width in pixels, 200 to 800
 * A value that is not one of these is left out, and the box starts as it would without it. There is no autoplay: a box starts
 * on a press, inside its frame. A changed attribute loads the box anew, so it stops until it is pressed again.
 *
 * The element renders a sandboxed, lazy iframe of /boxes/<name>/embed in its own shadow root: the host page's CSS and script never
 * touch the box, and the box's never touch the page. Styles are set through the CSSOM, so under a strict CSP the page needs only
 * `script-src https://beatscript.app` and `frame-src https://beatscript.app`. What is inside the element is shown until this runs.
 *
 * Messages, all there are: a box that starts posts {type: 'beatscript-box', event: 'play'} to its page. This script takes it only
 * from beatscript.app and only from the frame of one of its own elements, and posts {type: 'beatscript-box', command: 'stop'} to
 * the others that have started. Neither says what plays.
 */

const ORIGIN = new URL(import.meta.url).origin;
const TYPE = 'beatscript-box';

/** Each box: its drawing's width and height, which give the frame its shape, and its knobs with their ranges. */
export const BOXES = {
  radio: { shape: [680, 470], knobs: {} },
  acid: { shape: [520, 560], knobs: { cutoff: [0, 100], resonance: [0, 100] } },
  tropical: { shape: [680, 668], knobs: { sun: [0, 100], tide: [0, 100], pace: [100, 115], pluck: [0, 100] } },
  deep: { shape: [680, 560], knobs: { depth: [0, 100], haze: [0, 100], pace: [118, 124], swing: [0, 100] } },
  dnb: { shape: [680, 560], knobs: { roll: [0, 100], growl: [0, 100], pace: [172, 176], swing: [0, 100] } },
  bossa: { shape: [680, 600], knobs: { breeze: [0, 100], warmth: [0, 100], pace: [120, 145], spice: [0, 100] } },
  likstatik: { shape: [700, 712], knobs: { lick: [0, 100], static: [0, 100] } },
};
const SIZES = { small: 240, medium: 360, large: 520 };
/** A station's text is short; an address much longer than this is refused by servers on the way. */
const MAX_STATION = 2000;
const ATTRIBUTES = ['name', 'seed', 'size', 'station', 'n', ...new Set(Object.values(BOXES).flatMap((b) => Object.keys(b.knobs)))];

const has = (o, k) => Object.prototype.hasOwnProperty.call(o, k);
const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));
const number = (v) => (/^\d{1,4}(\.\d{1,4})?$/.test(v) ? Number(v) : null);

/** The frame's address for these attributes (name -> text or null), or null when they name no box. */
export function boxSrc(attrs, origin = ORIGIN) {
  const get = (k) => String(attrs[k] ?? '').trim();
  const name = get('name').toLowerCase();
  if (!has(BOXES, name)) return null;
  const q = [];
  if (name === 'radio') {
    const s = String(attrs.station ?? '');
    if (s.trim() && s.length <= MAX_STATION) q.push(`s=${encodeURIComponent(s)}`);
    if (/^\d{1,10}$/.test(get('n'))) q.push(`n=${get('n')}`);
  } else {
    const seed = get('seed').toLowerCase();
    if (/^[0-9a-z]{1,7}$/.test(seed) && parseInt(seed, 36) > 0 && parseInt(seed, 36) <= 0xffffffff) q.push(`seed=${seed}`);
    for (const [k, [lo, hi]] of Object.entries(BOXES[name].knobs)) {
      const v = number(get(k));
      if (v != null) q.push(`${k}=${clamp(v, lo, hi)}`);
    }
  }
  return `${origin}/boxes/${name}/embed${q.length ? `?${q.join('&')}` : ''}`;
}

/** The frame's [width, height] in pixels: the drawing's shape, a margin, and a line for the link under it. */
export function boxSize(name, size) {
  const s = String(size ?? '').trim().toLowerCase();
  const n = number(s.replace(/px$/, ''));
  const w = has(SIZES, s) ? SIZES[s] : n ? Math.round(clamp(n, 200, 800)) : SIZES.medium;
  const [bw, bh] = BOXES[name].shape;
  return [w, Math.round((w - 16) * bh / bw) + 44];
}

/** The elements on the page, and those whose box has said that it plays. */
const all = new Set();
const playing = new Set();
const windowOf = (el) => el.frame && el.frame.contentWindow;

function heard(e) {
  const d = e.data;
  if (e.origin !== ORIGIN || !d || typeof d !== 'object' || d.type !== TYPE || d.event !== 'play') return;
  const from = [...all].find((el) => windowOf(el) === e.source);
  if (!from) return;
  for (const el of playing) if (el !== from) windowOf(el).postMessage({ type: TYPE, command: 'stop' }, ORIGIN);
  playing.clear();
  playing.add(from);
}

const Base = typeof HTMLElement === 'undefined' ? class {} : HTMLElement;

export class BeatscriptBox extends Base {
  static get observedAttributes() { return ATTRIBUTES; }

  connectedCallback() {
    if (!all.size) addEventListener('message', heard);
    all.add(this);
    this.render();
  }

  disconnectedCallback() {
    all.delete(this);
    playing.delete(this);
    if (!all.size) removeEventListener('message', heard);
  }

  /** Attributes set one after another are one change: the frame loads once. */
  attributeChangedCallback() {
    if (!this.isConnected || this.due) return;
    this.due = true;
    queueMicrotask(() => { this.due = false; if (this.isConnected) this.render(); });
  }

  render() {
    const attrs = Object.fromEntries(ATTRIBUTES.map((k) => [k, this.getAttribute(k)]));
    const root = this.shadowRoot || this.attachShadow({ mode: 'open' });
    const src = boxSrc(attrs);
    if (!src) {
      this.frame = null;
      playing.delete(this);
      const a = document.createElement('a');
      a.href = `${ORIGIN}/boxes/`;
      a.textContent = 'BeatScript music boxes';
      root.replaceChildren(a);
      console.warn(`beatscript-box: name is one of ${Object.keys(BOXES).join(', ')}`);
      return;
    }
    const name = attrs.name.trim().toLowerCase();
    const [w, h] = boxSize(name, attrs.size);
    this.style.display = 'block';
    this.style.maxWidth = `${w}px`;
    let f = this.frame;
    if (!f || f.getAttribute('src') !== src) {
      playing.delete(this);
      f = this.frame = document.createElement('iframe');
      f.title = `${name === 'dnb' ? 'DNB' : name[0].toUpperCase() + name.slice(1)} music box, BeatScript`;
      f.loading = 'lazy';
      f.referrerPolicy = 'strict-origin-when-cross-origin';
      // scripts and its own origin (its clock and the radio's engine come from it); links open a new tab; nothing else
      f.setAttribute('sandbox', 'allow-scripts allow-same-origin allow-popups allow-popups-to-escape-sandbox');
      Object.assign(f.style, { display: 'block', width: '100%', height: 'auto', border: '0', borderRadius: '14px' });
      f.setAttribute('src', src);
    }
    f.style.aspectRatio = `${w} / ${h}`;
    if (f.parentNode !== root || root.childNodes.length > 1) root.replaceChildren(f);
  }
}

if (typeof customElements !== 'undefined' && !customElements.get(TYPE)) customElements.define(TYPE, BeatscriptBox);
