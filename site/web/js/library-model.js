// The listening prototyper's library in the browser (project-datum principle:beatscript-listening-prototyper): the
// drafts built in the editor and the marks made while listening, the same records and rules as the phone's
// (beatscript-app listen/ListenStore.kt, ListenRules) and the account sync of docs/MARKS.md. Pure: no DOM, no
// storage, no clock (library.js is the page side). Pinned in test/unit.mjs.
//
//   Draft {cid, title, genre, bpm?, key, at}            one per title (untitled: per CID), newest first, at most 40
//   Mark  {cid, title, bar, beat, at, source, via, section?}   one per (cid, bar, beat, at), newest first, at most 500
//         a phone's mark has `ref` (an opaque name) in place of `at` and no `via`: one per (cid, bar, beat, ref)
//
// Each local record may carry three local-only flags, never sent: `private` (its program must stay here: never
// synced), `synced` (the account has it), `skipped` (the account refused it: a code; kept here, not sent again).

export const KEEP_DRAFTS = 40;
export const KEEP_MARKS = 500;
/** The ontology the view's JSON-LD names its types in (beatscript.app/ontology/: Draft, Mark). */
export const LD_NS = 'https://beatscript.app/ontology/ns#';
export const SOURCES = ['render', 'stream', 'engine', 'radio'];
/** A phone mark's opaque name (docs/MARKS.md): 16 to 64 lowercase hex. */
const isRef = (r) => typeof r === 'string' && /^[0-9a-f]{16,64}$/.test(r);

const NAME = /^[ \t]*#![ \t]*name:[ \t]*(.+?)[ \t]*$/m;
const GENRE_H = /^[ \t]*#![ \t]*genre:[ \t]*([\w-]+)/m;
const GENRE_G = /\bgen@\d+[ \t]+([a-z][\w-]*)/;
const TEMPO = /^[ \t]*tempo[ \t]+(\d+(?:\.\d+)?)/m;
const KEY = /^[ \t]*key[ \t]+([a-g][#b]?m?(?::[a-z]+)?)\b/im;

/** The phone's ProgramMeta: `#! name:`, the genre (`#! genre:`, else the first gen@N's), `tempo`, `key`. */
export function programMeta(text) {
  const t = String(text ?? '');
  const n = NAME.exec(t);
  const gh = GENRE_H.exec(t);
  const gg = GENRE_G.exec(t);
  const tm = TEMPO.exec(t);
  const k = KEY.exec(t);
  return {
    name: n ? n[1] : '',
    genre: gh ? gh[1].toLowerCase() : gg ? gg[1] : '',
    bpm: tm ? Number(tm[1]) : null,
    key: k ? k[1].toLowerCase() : '',
  };
}

/** The phone's RadioRules.shortCid: `zb2rhxyz…abcd`. */
export function shortCid(cid) {
  return cid ? `${cid.slice(0, 8)}…${cid.slice(-4)}` : 'untitled';
}

const untitled = (title) => String(title || '').startsWith('untitled ');

/** A build of `text` (CID `cid`) at `at` (ms): its draft. */
export function makeDraft(text, cid, at) {
  const m = programMeta(text);
  const d = { cid, title: m.name || `untitled ${shortCid(cid)}`, genre: m.genre, key: m.key, at };
  if (m.bpm != null) d.bpm = m.bpm;
  return d;
}

/** Is `a` the same draft slot as `b`: the same CID, or the same title when titled. */
function sameSlot(a, b) {
  return a.cid === b.cid || (!untitled(b.title) && a.title === b.title);
}

/**
 * `d` joins `drafts` (newest first): it replaces an older draft of the same CID or the same title. With `onlyNewer`
 * (a draft from the account), a draft older than the one already in its slot is ignored, so arrival order does not
 * matter. Returns the new list, at most `keep`.
 */
export function addDraft(drafts, d, keep = KEEP_DRAFTS, { onlyNewer = false } = {}) {
  const list = drafts || [];
  if (onlyNewer && list.some((x) => sameSlot(x, d) && x.at > d.at)) return list;
  const rest = list.filter((x) => !sameSlot(x, d));
  return [d, ...rest].sort((a, b) => (b.at || 0) - (a.at || 0)).slice(0, keep);
}

/** A mark's name: (cid, bar, beat to a hundredth, at), or a phone's (cid, bar, beat, ref): a phone sends no time. */
export function markKey(m) {
  return `${m.cid}\n${m.bar}\n${Math.round(Number(m.beat) * 100)}\n${typeof m.ref === 'string' ? `ref:${m.ref}` : m.at}`;
}

/** A draft's name: (cid, at). */
export function draftKey(d) {
  return `${d.cid}\n${d.at}`;
}

/** `m` joins `marks` (newest first); the same mark again changes nothing. At most `keep`. */
export function addMark(marks, m, keep = KEEP_MARKS) {
  const list = marks || [];
  const k = markKey(m);
  if (list.some((x) => markKey(x) === k)) return list;
  return [m, ...list].sort((a, b) => (b.at || 0) - (a.at || 0)).slice(0, keep);
}

/**
 * Where the listener is: the runtime's bar (0-based, fractional: marks().bar) as the 1-based bar and beat the
 * header shows (ListenRules.barBeat). A position before the top is bar 1 beat 1.
 */
export function barBeat(bar0) {
  const b = Number.isFinite(bar0) && bar0 > 0 ? bar0 : 0;
  const whole = Math.floor(b + 1e-9);
  const frac = Math.min(0.999, Math.max(0, b - whole));
  return { bar: whole + 1, beat: 1 + Math.floor(frac * 4 * 100) / 100 };
}

/** "bar 12 beat 3 · drop": how a mark reads (ListenRules.markLabel). */
export function markLabel(m) {
  return `bar ${m.bar} beat ${Math.trunc(m.beat)}${m.section ? ` · ${m.section}` : ''}`;
}

/** The runtime beat (0-based, in beats from the top) a mark names. */
export function markBeat(m) {
  return (Math.max(1, m.bar) - 1) * 4 + (Math.max(1, Number(m.beat) || 1) - 1);
}

/** `#bar=33` (or `bar=33`): the 1-based bar a link asks the editor to open at, else null. */
export function parseBarHash(hash) {
  const m = /^#?bar=(\d{1,6})$/.exec(String(hash ?? '').trim());
  if (!m) return null;
  const n = Number(m[1]);
  return n >= 1 && n <= 100000 ? n : null;
}

/** The link that opens a mark in the editor: `/?cid=<cid>#bar=<bar>`. */
export function markHref(m) {
  return `/?cid=${encodeURIComponent(m.cid)}#bar=${m.bar}`;
}

// ---------------------------------------------------------------------------------------------------------------
// the library and the account sync (docs/MARKS.md, POST /api/marks/sync)
// ---------------------------------------------------------------------------------------------------------------

/** An empty library. `outbox`: removals still to send ({marks: [{cid,bar,beat,at}], drafts: [{cid,at}]}). */
export function emptyLibrary() {
  return { v: 1, drafts: [], marks: [], cursor: '', outbox: { marks: [], drafts: [] } };
}

/** A library read back from storage: anything malformed is dropped, not trusted. */
export function readLibrary(json) {
  const lib = emptyLibrary();
  let o;
  try { o = typeof json === 'string' ? JSON.parse(json) : json; } catch { return lib; }
  if (!o || typeof o !== 'object') return lib;
  const isCid = (c) => typeof c === 'string' && /^z[1-9A-HJ-NP-Za-km-z]{20,100}$/.test(c);
  const num = (x) => typeof x === 'number' && Number.isFinite(x);
  lib.drafts = (Array.isArray(o.drafts) ? o.drafts : []).filter((d) => d && isCid(d.cid) && num(d.at) && typeof d.title === 'string').slice(0, KEEP_DRAFTS);
  lib.marks = (Array.isArray(o.marks) ? o.marks : []).filter((m) => m && isCid(m.cid) && (num(m.at) || isRef(m.ref)) && num(m.bar) && num(m.beat)).slice(0, KEEP_MARKS);
  lib.cursor = typeof o.cursor === 'string' && /^\d{0,20}$/.test(o.cursor) ? o.cursor : '';
  if (typeof o.account === 'string' && o.account.length <= 200) lib.account = o.account;
  const ob = o.outbox || {};
  lib.outbox = {
    marks: (Array.isArray(ob.marks) ? ob.marks : []).filter((m) => m && isCid(m.cid)).slice(-KEEP_MARKS),
    drafts: (Array.isArray(ob.drafts) ? ob.drafts : []).filter((d) => d && isCid(d.cid)).slice(-KEEP_DRAFTS),
  };
  return lib;
}

const LOCAL = ['private', 'synced', 'skipped', 'id', 'seq'];
const strip = (r) => Object.fromEntries(Object.entries(r).filter(([k, v]) => !LOCAL.includes(k) && v != null && v !== ''));

/** A label as the account keeps it (docs/MARKS.md): one line, control characters as spaces, at most `max` characters. */
export function label(s, max) {
  if (typeof s !== 'string') return '';
  return Array.from(s.replace(/[\u0000-\u001f\u007f]/g, ' ').trim()).slice(0, max).join('').trim();
}

/** What a mark is on the wire: its fields, without the local flags (an empty section left out). */
export function markWire(m) {
  const w = strip(m);
  const section = label(w.section, 80);
  const when = isRef(w.ref) ? { ref: w.ref, ...(w.via ? { via: w.via } : {}) } : { at: w.at, via: w.via || 'web' };
  return { cid: w.cid, title: label(w.title, 120), bar: w.bar, beat: w.beat, ...when, source: w.source || 'engine', ...(section ? { section } : {}) };
}

/**
 * The library as account `uid` syncs it. One this browser last synced with another account starts over: what reached
 * that account goes from here (it is that account's), and so do the cursor and the removals for it; what was only
 * ever here stays and joins this account. A library never synced takes `uid`.
 */
export function forAccount(lib, uid) {
  if (!uid || lib.account === uid) return lib;
  if (!lib.account) return { ...lib, account: uid };
  return { ...lib, account: uid, cursor: '', outbox: { marks: [], drafts: [] }, marks: lib.marks.filter((m) => !m.synced), drafts: lib.drafts.filter((d) => !d.synced) };
}

export function draftWire(d) {
  const w = strip(d);
  const genre = label(w.genre, 64);
  const key = label(w.key, 32);
  return { cid: w.cid, title: label(w.title, 120) || `untitled ${shortCid(w.cid)}`, ...(genre ? { genre } : {}), ...(w.bpm != null ? { bpm: w.bpm } : {}), ...(key ? { key } : {}), at: w.at };
}

/** What may be sent: not private, not refused, not already on the account. */
const pending = (r) => !r.private && !r.synced && !r.skipped;

/** Remove one mark here; the account is told on the next sync (unless the mark never could reach it). */
export function removeMark(lib, m) {
  const k = markKey(m);
  const marks = lib.marks.filter((x) => markKey(x) !== k);
  const send = !m.private;
  const outbox = send ? { ...lib.outbox, marks: [...lib.outbox.marks.filter((x) => markKey(x) !== k), { cid: m.cid, bar: m.bar, beat: m.beat, ...(isRef(m.ref) ? { ref: m.ref } : { at: m.at }) }] } : lib.outbox;
  return { ...lib, marks, outbox };
}

export function removeDraft(lib, d) {
  const k = draftKey(d);
  const drafts = lib.drafts.filter((x) => draftKey(x) !== k);
  const send = !d.private;
  const outbox = send ? { ...lib.outbox, drafts: [...lib.outbox.drafts.filter((x) => draftKey(x) !== k), { cid: d.cid, at: d.at }] } : lib.outbox;
  return { ...lib, drafts, outbox };
}

/** The body of `POST /api/marks/sync`: the cursor, what was added here since the last sync, and the removals. */
export function syncBody(lib) {
  const body = {};
  if (lib.cursor) body.since = lib.cursor;
  const marks = lib.marks.filter(pending).map(markWire);
  const drafts = lib.drafts.filter(pending).map(draftWire);
  if (marks.length) body.marks = marks;
  if (drafts.length) body.drafts = drafts;
  if (lib.outbox.marks.length || lib.outbox.drafts.length) body.removed = { marks: lib.outbox.marks.slice(), drafts: lib.outbox.drafts.slice() };
  return body;
}

/** A record from the account, as kept here: its fields plus `synced` (and the server's id). */
function fromServer(r, wire) {
  const w = wire(r);
  return { ...w, ...(typeof r.id === 'string' ? { id: r.id } : {}), synced: true };
}

/**
 * The library after a sync: `sent` is the body that went (syncBody), `ans` the server's answer. Pure and idempotent:
 * applying the same answer twice gives the same library.
 *  - what was sent and stored is `synced`; what the account refused (`skipped`, by CID) keeps its code and stays here;
 *  - the account's new and changed records join (drafts by the newest-wins rule, marks by their key);
 *  - the account's removals go;
 *  - `reset`: the account's lists are the whole library: a synced record they lack goes (the private, skipped and
 *    not-yet-sent stay);
 *  - the removals that were sent leave the outbox; the cursor moves.
 */
export function applySync(lib, sent, ans) {
  if (!ans || typeof ans !== 'object') return lib;
  // an answer for another account than the one this library syncs with changes nothing here
  if (typeof ans.account === 'string' && lib.account && ans.account !== lib.account) return lib;
  const skipped = new Map((Array.isArray(ans.skipped) ? ans.skipped : []).filter((s) => s && typeof s.cid === 'string').map((s) => [s.cid, String(s.code || 'skipped')]));
  const sentMarks = new Set(((sent && sent.marks) || []).map(markKey));
  const sentDrafts = new Set(((sent && sent.drafts) || []).map(draftKey));
  const inMarks = (Array.isArray(ans.marks) ? ans.marks : []).filter((m) => m && typeof m.cid === 'string' && Number.isFinite(m.bar) && Number.isFinite(m.beat) && (Number.isFinite(m.at) || isRef(m.ref)));
  const inDrafts = (Array.isArray(ans.drafts) ? ans.drafts : []).filter((d) => d && typeof d.cid === 'string' && typeof d.title === 'string' && Number.isFinite(d.at));
  const rm = ans.removed || {};
  const rmMarks = new Set((Array.isArray(rm.marks) ? rm.marks : []).filter((m) => m && typeof m.cid === 'string').map(markKey));
  const rmDrafts = new Set((Array.isArray(rm.drafts) ? rm.drafts : []).filter((d) => d && typeof d.cid === 'string').map(draftKey));

  const flag = (r, key, sentSet) => {
    if (!sentSet.has(key(r))) return r;
    if (skipped.has(r.cid)) return { ...r, skipped: skipped.get(r.cid) };
    return { ...r, synced: true };
  };
  let marks = lib.marks.map((m) => flag(m, markKey, sentMarks));
  let drafts = lib.drafts.map((d) => flag(d, draftKey, sentDrafts));
  if (ans.reset) {
    const keepM = new Set(inMarks.map(markKey));
    const keepD = new Set(inDrafts.map(draftKey));
    marks = marks.filter((m) => !m.synced || keepM.has(markKey(m)));
    drafts = drafts.filter((d) => !d.synced || keepD.has(draftKey(d)));
  }
  marks = marks.filter((m) => !rmMarks.has(markKey(m)));
  drafts = drafts.filter((d) => !rmDrafts.has(draftKey(d)));
  for (const m of inMarks) {
    const k = markKey(m);
    if (rmMarks.has(k)) continue;
    const i = marks.findIndex((x) => markKey(x) === k);
    if (i >= 0) marks[i] = { ...marks[i], ...(typeof m.id === 'string' ? { id: m.id } : {}), synced: true, skipped: undefined };
    else marks = addMark(marks, fromServer(m, markWire));
  }
  for (const d of inDrafts) {
    if (rmDrafts.has(draftKey(d))) continue;
    const i = drafts.findIndex((x) => draftKey(x) === draftKey(d));
    if (i >= 0) drafts[i] = { ...drafts[i], ...(typeof d.id === 'string' ? { id: d.id } : {}), synced: true, skipped: undefined };
    else drafts = addDraft(drafts, fromServer(d, draftWire), KEEP_DRAFTS, { onlyNewer: true });
  }
  const clean = (r) => Object.fromEntries(Object.entries(r).filter(([, v]) => v !== undefined));
  const gone = (list, sentList, key) => list.filter((x) => !(sentList || []).some((y) => key(y) === key(x)));
  const outbox = {
    marks: gone(lib.outbox.marks, sent && sent.removed && sent.removed.marks, markKey),
    drafts: gone(lib.outbox.drafts, sent && sent.removed && sent.removed.drafts, draftKey),
  };
  const cursor = typeof ans.cursor === 'string' && /^\d{0,20}$/.test(ans.cursor) ? ans.cursor : lib.cursor;
  return { ...lib, marks: marks.map(clean).slice(0, KEEP_MARKS), drafts: drafts.map(clean).slice(0, KEEP_DRAFTS), outbox, cursor };
}

/** Is there anything for a sync to send. */
export function hasPending(lib) {
  const b = syncBody(lib);
  return !!(b.marks || b.drafts || b.removed);
}

/** The CIDs whose text the library still needs (its drafts' and marks'): texts of any other CID can go. */
export function neededCids(lib) {
  return new Set([...lib.drafts.map((d) => d.cid), ...lib.marks.map((m) => m.cid)]);
}

/** The view's JSON-LD: the drafts and the marks as `bs:Draft` / `bs:Mark`, each naming its program by its page under `origin` (the page's own, location.origin: the host is not written in code; a private program's are left out). */
export function libraryLd(lib, origin) {
  const prog = (cid) => `${origin}/p/${cid}`;
  const iso = (ms) => new Date(ms).toISOString();
  return {
    '@context': { bs: LD_NS, schema: 'https://schema.org/' },
    '@graph': [
      ...lib.drafts.filter((d) => !d.private).map((d) => ({ '@type': 'bs:Draft', 'schema:name': d.title, 'bs:draftOf': { '@id': prog(d.cid), ...(d.bpm != null ? { 'bs:tempoBpm': d.bpm } : {}) }, 'schema:dateCreated': iso(d.at), ...(d.genre ? { 'schema:genre': d.genre } : {}) })),
      ...lib.marks.filter((m) => !m.private).map((m) => ({ '@type': 'bs:Mark', 'schema:name': m.title || shortCid(m.cid), 'bs:marksProgram': { '@id': prog(m.cid) }, 'bs:atBar': m.bar, 'bs:atBeat': m.beat, ...(m.via || !m.ref ? { 'bs:markedVia': m.via || 'web' } : {}), ...(m.at ? { 'schema:dateCreated': iso(m.at) } : {}), ...(m.section ? { 'schema:description': `section ${m.section}` } : {}), 'schema:url': `${origin}${markHref(m)}` })),
    ],
  };
}

/** "3 min ago" / "yesterday" / a date: when a record was made, relative to `now` (ms). */
export function whenLabel(at, now) {
  if (!Number.isFinite(at) || at <= 0) return ''; // a phone's mark has no time
  const s = Math.max(0, Math.round((now - at) / 1000));
  if (s < 60) return 'just now';
  if (s < 3600) return `${Math.round(s / 60)} min ago`;
  if (s < 86400) return `${Math.round(s / 3600)} h ago`;
  if (s < 2 * 86400) return 'yesterday';
  return new Date(at).toISOString().slice(0, 10);
}
