// playlist-model.js: what the radio knows of the items it plays, pure (site/test/player-unit.mjs runs it on a fake clock): their
// titles, and whether an item plays from its render (an Ogg Opus file the server made) or live in this tab.
//
// RenderTracker keeps the render statuses (none | queued | rendering | ready | failed) fresh without hammering the server: one
// GET /api/render/<cid>/status per CID when it first comes up, then only what is rendering is asked again (2 s, growing to
// 15 s), never more than two at a time, never more than `perMinute` a minute, and nothing while the tab is hidden. ready and
// failed are final for a CID.
//
// renderToStart picks the one render worth starting: the next item's, and only while someone is listening (the queue's
// presence rule: no render is paid for when nobody is there to hear it).
//
// A station track is titled by its genre and the name the generator gives its seed ("Techno · Solar Colimit"): trackTitle,
// segueTitle.

import { cleanName } from './util.js';
import { genreLabel } from './station-model.js';

/** An item's render states. `queued`: this page asked for it and the server has not started it yet. */
export const RENDER_STATES = Object.freeze(['none', 'queued', 'rendering', 'ready', 'failed']);

export const POLL = Object.freeze({
  firstMs: 2000, // a rendering CID is asked again after this
  maxMs: 15000, // ... growing by `grow` each time up to this
  grow: 1.5,
  noneMs: 60000, // a CID with no render is asked again after this (someone else may render it), only while it is to come
  failedMs: 0, // never again
  inFlight: 2,
  perMinute: 30,
});

const CID_RE = /^z[1-9A-HJ-NP-Za-km-z]{20,120}$/;

/** `m:ss` of seconds; `--:--` when unknown. */
export function fmtTime(s) {
  if (s == null || s === '' || !(Number(s) >= 0) || !Number.isFinite(Number(s))) return '--:--';
  const t = Math.floor(Number(s) + 1e-9);
  return `${Math.floor(t / 60)}:${String(t % 60).padStart(2, '0')}`;
}

/** The `#! name:` header line of a program, or ''. */
export function nameOf(text) {
  const m = /^[ \t]*#![ \t]*name:[ \t]*(.+?)[ \t]*$/m.exec(String(text || ''));
  return m ? m[1] : '';
}

/** A program's genre: its `#! genre:` header, else the genre of its first generator call (`gen@8 techno ...`), else ''. */
export function genreOf(text) {
  const t = String(text || '');
  const h = /^[ \t]*#![ \t]*genre:[ \t]*([\w-]+)/m.exec(t);
  if (h) return h[1].toLowerCase();
  const g = /\bgen@\d+[ \t]+([a-z][\w-]*)/.exec(t);
  return g ? g[1] : '';
}

/** A program's `tempo` line, or null. */
export function tempoOf(text) {
  const m = /^[ \t]*tempo[ \t]+(\d+(?:\.\d+)?)/m.exec(String(text || ''));
  return m ? Number(m[1]) : null;
}

/** A program's `key` line, or ''. */
export function keyOf(text) {
  const m = /^[ \t]*key[ \t]+([a-g][#b]?m?(?::[a-z]+)?)\b/im.exec(String(text || ''));
  return m ? m[1].toLowerCase() : '';
}

/** Where an item plays from: 'render' (its Opus render, when one is ready) or 'live' (this tab's engine; always, in mode 'live'). */
export function playSource(mode, render) {
  return mode !== 'live' && render && render.state === 'ready' && render.url ? 'render' : 'live';
}

/**
 * The status answer (GET /api/render/<cid>/status) as an item's render: {state, url, seconds, secondsRendered, bytes,
 * error}. A restricted program has no render ('failed', with why).
 */
export function renderFromStatus(ans, format = 'opus') {
  if (!ans || typeof ans !== 'object') return { state: 'none' };
  if (ans.restricted) return { state: 'failed', error: 'the program is private or uses assets: it plays live only' };
  const f = (ans.formats && ans.formats[format]) || {};
  const state = f.state === 'ready' ? 'ready' : f.state === 'rendering' ? 'rendering' : 'none';
  const out = { state, seconds: Number(f.seconds || ans.seconds) || null };
  if (f.url) out.url = f.url;
  if (f.bytes) out.bytes = f.bytes;
  if (f.seconds_rendered != null) out.secondsRendered = Number(f.seconds_rendered);
  return out;
}

/**
 * Per-CID render statuses and when to ask for each again. `now` is ms on the page's clock. The page calls want() with
 * the CIDs that are to come, due() for the ones to ask now (it marks them in flight), and settle() with each answer.
 */
export class RenderTracker {
  constructor({ poll = POLL } = {}) {
    this.poll = { ...POLL, ...poll };
    this.byCid = new Map(); // cid -> {render, nextAt, delay, inFlight}
    this.shown = new Set();
    this.asked = []; // the times of the last minute's asks
  }

  get(cid) {
    const e = this.byCid.get(cid);
    return e ? e.render : { state: 'none' };
  }

  /** The CIDs that are to come now: new ones are asked at once; ones no longer there are not asked again. */
  want(cids) {
    this.shown = new Set((cids || []).filter((c) => CID_RE.test(String(c || ''))));
    for (const c of this.shown) if (!this.byCid.has(c)) this.byCid.set(c, { render: { state: 'none' }, nextAt: 0, delay: 0, inFlight: false, fresh: true });
  }

  /** What this page did itself: asked for a render (queued), saw it start (rendering), finish (ready) or fail. */
  mark(cid, render) {
    const e = this.byCid.get(cid) || { render: { state: 'none' }, nextAt: 0, delay: 0, inFlight: false };
    e.render = { ...e.render, ...render };
    e.fresh = false;
    if (render.state === 'rendering') { e.delay = this.poll.firstMs; e.nextAt = 0; }
    this.byCid.set(cid, e);
  }

  /** The CIDs to ask now (at most the free in-flight slots and what the minute's budget allows). Marks them in flight. */
  due(now, { hidden = false } = {}) {
    if (hidden) return [];
    this.asked = this.asked.filter((t) => now - t < 60000);
    let slots = Math.min(this.poll.inFlight - [...this.byCid.values()].filter((e) => e.inFlight).length, this.poll.perMinute - this.asked.length);
    const out = [];
    // first asks first, then rendering ones (the ones whose answer moves), then the rest, each by how overdue
    const order = [...this.shown].map((cid) => [cid, this.byCid.get(cid)]).filter(([, e]) => e && !e.inFlight && e.nextAt != null && e.nextAt <= now)
      .sort((a, b) => rank(a[1]) - rank(b[1]) || a[1].nextAt - b[1].nextAt);
    for (const [cid, e] of order) {
      if (slots <= 0) break;
      e.inFlight = true;
      this.asked.push(now);
      out.push(cid);
      slots--;
    }
    return out;
  }

  /** An answer (the status JSON) or an error ({status}) for a CID asked: its render, and when to ask again (null: never). */
  settle(cid, now, { answer = null, error = null } = {}) {
    const e = this.byCid.get(cid);
    if (!e) return;
    e.inFlight = false;
    e.fresh = false;
    if (error) {
      // 404: not stored here (a station track nobody rendered): no render, asked again only as a 'none' is
      if (error.status === 404) { e.render = { ...e.render, state: e.render.state === 'queued' ? 'queued' : 'none' }; e.nextAt = now + this.poll.noneMs; return; }
      if (error.status === 422) { e.render = { state: 'failed', error: error.message || 'refused' }; e.nextAt = null; return; }
      e.delay = Math.min(this.poll.maxMs, Math.max(this.poll.firstMs, (e.delay || this.poll.firstMs) * this.poll.grow));
      e.nextAt = now + e.delay; // a network error or a 429: later, and slower
      return;
    }
    const r = renderFromStatus(answer);
    // this page's own ask stays 'queued' until the server says it is rendering (or ready)
    if (r.state === 'none' && e.render.state === 'queued') r.state = 'queued';
    e.render = r;
    if (r.state === 'ready' || r.state === 'failed') { e.nextAt = null; return; }
    if (r.state === 'rendering' || r.state === 'queued') {
      e.delay = e.delay ? Math.min(this.poll.maxMs, e.delay * this.poll.grow) : this.poll.firstMs;
      e.nextAt = now + e.delay;
      return;
    }
    e.delay = 0;
    e.nextAt = now + this.poll.noneMs;
  }
}

function rank(e) {
  if (e.fresh) return 0;
  const st = e.render.state;
  return st === 'rendering' || st === 'queued' ? 1 : 2;
}

/**
 * A station track's title on the radio page: its genre and the name the generator gives its seed (the station answer's
 * `name`, "techno · Solar Colimit" -> "Techno · Solar Colimit"), else its genre and position ("Techno · track 7", from an
 * answer without names). `info.genre`: the station's genre. No form in it: see trackForm.
 */
export function trackTitle(info, t) {
  const genre = (info && info.genre) || '';
  const what = trackName(genre, t && t.name) || `track ${t && Number.isInteger(t.n) ? t.n : '?'}`;
  const g = genreLabel(genre);
  return g ? `${g} · ${what}` : what;
}

/** A segue's title: the track it leads into, "Techno · segue into Solar Colimit" (`next`: that track, if known), else
 * "Techno · segue into track 8". */
export function segueTitle(info, s, next) {
  const genre = (info && info.genre) || '';
  const into = trackName(genre, next && next.name) || `track ${s && Number.isInteger(s.to) ? s.to : '?'}`;
  const g = genreLabel(genre);
  return `${g ? `${g} · ` : ''}segue into ${into}`;
}

/** The generator's name for a track without its genre ("techno · Solar Colimit" -> "Solar Colimit"), cleaned as a title
 * is (control and invisible characters out, at most 80); '' for none. */
export function trackName(genre, name) {
  const s = cleanName(name || '');
  const g = cleanName(genre || '', 40).replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  return (g ? s.replace(new RegExp(`^${g}\\s*·\\s*`, 'i'), '') : s).trim();
}

/** A station track's title in the player package's `<beatscript-radio>`: the station's name, its position and form
 * ("techno radio #7 · fugue"). The radio page says trackTitle. */
export function stationTitle(info, t) {
  const name = (info && info.name) || 'station';
  return `${name} #${t.n}${t.form && t.form !== 'seeded' ? ` · ${t.form}` : ''}`;
}

/**
 * The one render worth starting now, or null: the next item's, when it has none, only while a listener is present and nothing
 * this page asked for is still going. `items`: what is to come, in order ({cid, render}); `lookahead` of them count.
 */
export function renderToStart(items, { listening = false, lookahead = 1 } = {}) {
  const list = items || [];
  if (!listening || list.some((r) => r.render && (r.render.state === 'queued' || r.render.state === 'rendering') && r.render.mine)) return null;
  return list.slice(0, Math.max(1, lookahead)).find((x) => x.cid && x.render && x.render.state === 'none') || null;
}
