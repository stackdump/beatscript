// The server's HTTP API (DESIGN.md "HTTP API") as small functions. Every failure is an ApiError
// ({status, code, message, retryAfter, details}); describeError() in errors.js turns it into words.

import { ApiError, apiErrorFrom } from './errors.js';
import { CID_RE, EXAMPLE_RE, SESSION_RE, trunc } from './util.js';

// Anything that becomes part of a URL path is checked here, at the last step before the URL is built, whoever called:
// a CID, an example's name or a session id that is not exactly what the server makes cannot name another path.
const seg = (re, what) => (v) => {
  if (typeof v !== 'string' || !re.test(v)) throw new ApiError({ status: 0, code: 'bad_request', message: `${trunc(String(v), 60)} is not ${what}` });
  return encodeURIComponent(v);
};
const cidSeg = seg(CID_RE, 'a CID');
const nameSeg = seg(EXAMPLE_RE, 'an example name');
// what the server's renderer is (beatscript-serve service::RENDER_VERSION, crates/beatscript-serve; it was Go internal/site/api RenderVersion): part of every render URL, so a renderer change is a new URL
export const RENDER_VERSION = 'r10';
export const EXPORT_VERSION = 'x1';
export const EXPORT_FORMATS = ['midi', 'stems', 'stems-opus', 'stems-dry', 'stems-dry-opus'];
const sidSeg = seg(SESSION_RE, 'a session id');
/** A call that returns a promise answers a bad argument with a rejection, not a throw. */
const rejecting = (fn) => (...a) => {
  try { return fn(...a); } catch (e) { return Promise.reject(e); }
};

export function makeApi({ base = '', fetchFn = (...a) => fetch(...a) } = {}) {
  async function req(method, path, { json, text, headers, signal, answer = false } = {}) {
    const init = { method, headers: { ...(headers || {}) }, signal, credentials: 'same-origin' };
    if (json !== undefined) {
      init.body = JSON.stringify(json);
      init.headers['Content-Type'] = 'application/json';
    } else if (text !== undefined) {
      init.body = text;
      init.headers['Content-Type'] = 'text/plain; charset=utf-8';
    }
    let res;
    try {
      res = await fetchFn(base + path, init);
    } catch (e) {
      throw new ApiError({ code: 'network', message: e && e.message ? e.message : 'network error' });
    }
    const ct = res.headers.get('Content-Type') || '';
    let body = null;
    if (ct.includes('json')) {
      try { body = await res.json(); } catch { body = null; }
    } else {
      try { body = await res.text(); } catch { body = null; }
    }
    // an endpoint whose refusal is an answer of its own ({ok: false, error: "...", diagnostics}) gives it back as it is
    if (!res.ok && !(answer && body && typeof body === 'object' && body.ok === false && typeof body.error === 'string')) throw apiErrorFrom(res.status, typeof body === 'object' ? body : null, res.headers.get('Retry-After'));
    return body;
  }
  return {
    base,
    info: () => req('GET', '/api/info'),
    examples: () => req('GET', '/api/examples'),
    exampleText: rejecting((name) => req('GET', `/examples/${nameSeg(name)}.beatscript`)),
    instruments: () => req('GET', '/api/instruments'),
    check: (text) => req('POST', '/api/check', { json: { text } }),
    fmt: (text) => req('POST', '/api/fmt', { json: { text } }),
    share: (text) => req('POST', '/api/share', { json: { text } }),
    open: (url) => req('POST', '/api/open', { json: { url } }),
    putProgram: rejecting((cid, text) => req('PUT', `/api/programs/${cidSeg(cid)}`, { text })),
    getProgram: rejecting((cid) => req('GET', `/api/programs/${cidSeg(cid)}`)),
    // a stored public program's family tree (ancestors, siblings, forks, each edge's musical change); 404 when it is not stored or not public
    lineage: rejecting((cid) => req('GET', `/api/lineage/${cidSeg(cid)}`)),
    // the CID-only share link's write side: signed in, public programs only (DESIGN.md "Short links")
    putShare: rejecting((cid, body) => req('PUT', `/api/shares/${cidSeg(cid)}`, { json: body })),
    // a QR code (SVG data URL) for one of this site's own share links; no sign-in
    qr: rejecting((text) => req('POST', '/api/qr', { json: { text } })),
    // v= is the server's api.RenderVersion: renders are cached immutable, so a renderer change must change the URL (bump both). master false: without the auto master, a render of its own
    renderUrl: (cid, format = 'wav', sr = 44100, master = true) => `${base}/api/render/${cidSeg(cid)}?format=${format === 'opus' ? 'opus' : 'wav'}${format === 'opus' ? '' : `&sr=${Number(sr) === 48000 ? 48000 : 44100}`}&v=${RENDER_VERSION}${master ? '' : '&master=off'}`,
    renderStatus: rejecting((cid, master = true) => req('GET', `/api/render/${cidSeg(cid)}/status${master ? '' : '?master=off'}`)),
    // for a DAW (docs/EXPORT.md in this repo): midi, stems (a zip of WAVs), stems-opus, stems-dry, stems-dry-opus; a stems URL answers 202 while it is made
    exportUrl: (cid, format = 'midi') => `${base}/api/render/${cidSeg(cid)}?format=${EXPORT_FORMATS.includes(format) ? format : 'midi'}&v=${RENDER_VERSION}.${EXPORT_VERSION}`,
    // the seeded generator on the server (no sign-in, no model): the fallback when the wasm has no beatscript_generate
    generate: (body) => req('POST', '/api/generate', { json: body }),
    // a radio station's answer (station-model.js; the same JSON as the wasm's beatscript_station): the fallback when the wasm has none
    station: (body) => req('POST', '/api/station', { json: body, answer: true }),
    challenge: () => req('GET', '/api/auth/challenge'),
    login: (body) => req('POST', '/api/auth/login', { json: body }),
    logout: () => req('POST', '/api/auth/logout', { json: {} }),
    me: () => req('GET', '/api/auth/me'),
    // the account's email address (account.js): what lets it publish. The addresses in the answers are masked
    email: () => req('GET', '/api/auth/email'),
    setEmail: (email) => req('POST', '/api/auth/email', { json: { email } }),
    confirmEmail: (token) => req('POST', '/api/auth/email/confirm', { json: { token } }),
    deleteAccount: () => req('DELETE', '/api/auth/account'),
    // the account's keys, and linking another (account.js keysView, link-key.js)
    keys: () => req('GET', '/api/auth/keys'),
    renameKey: (key, label) => req('POST', '/api/auth/keys/rename', { json: { key, label } }),
    removeKey: (key) => req('POST', '/api/auth/keys/remove', { json: { key } }),
    startLink: () => req('POST', '/api/auth/link', { json: {} }),
    linkState: () => req('GET', '/api/auth/link'),
    cancelLink: () => req('DELETE', '/api/auth/link'),
    openLink: (code) => req('POST', '/api/auth/link/open', { json: { code } }),
    acceptLink: (code, seen) => req('POST', '/api/auth/link/accept', { json: { code, seen } }),
    approveLink: (seen) => req('POST', '/api/auth/link/approve', { json: { seen } }),
    createToken: () => req('POST', '/api/auth/token', { json: {} }),
    revokeTokens: () => req('DELETE', '/api/auth/token'),
    // the MCP panel: OAuth connections (beatscript-serve oauth.rs) and the pasted tokens' dates
    connections: () => req('GET', '/api/auth/clients'),
    disconnect: (id) => req('DELETE', `/api/auth/clients/${encodeURIComponent(String(id))}`),
    createSession: () => req('POST', '/api/session', { json: {} }),
    report: rejecting((id, state) => req('POST', `/api/session/${sidSeg(id)}/report`, { json: state })),
    reply: rejecting((id, requestId, state) => req('POST', `/api/session/${sidSeg(id)}/reply`, { json: { request_id: requestId, state } })),
    // the up-next queue (queue-model.js): the page reads it and asks for the next item; only MCP writes it
    queueGet: rejecting((id) => req('GET', `/api/session/${sidSeg(id)}/queue`)),
    queueNext: rejecting((id, body) => req('POST', `/api/session/${sidSeg(id)}/queue/next`, { json: body })),
    eventsUrl: (id) => `${base}/api/session/${sidSeg(id)}/events`,
    // pairing a phone (site/PAIRING.md): a QR offer, its state, the paired devices, and pushing to one
    pairNew: () => req('POST', '/api/pair', { json: {} }),
    pairState: rejecting((id) => req('GET', `/api/pair/${sidSeg(id)}`)),
    // the Android beta sign-up (no sign-in): a request, whether an address has been added (then the Play link), and taking it off
    betaSignup: (body) => req('POST', '/api/beta/signup', { json: body }),
    betaStatus: (email) => req('POST', '/api/beta/status', { json: { email } }),
    // feedback (docs/FEEDBACK.md): a bug, a request or anything else; signed when the body carries `sig` (a bad one is refused), else unsigned
    feedback: (body) => req('POST', '/api/feedback', { json: body }),
    betaRemove: (email) => req('POST', '/api/beta/remove', { json: { email } }),
    devices: () => req('GET', '/api/devices'),
    unpairDevice: rejecting((id) => req('DELETE', `/api/devices/${sidSeg(id)}`)),
    pushDevice: rejecting((id, body) => req('POST', `/api/devices/${sidSeg(id)}/push`, { json: body })),
    // drafts and marks on the account (docs/MARKS.md): one round trip pushes what is new here and pulls what changed since `since`
    marksSync: (body) => req('POST', '/api/marks/sync', { json: body || {} }),
    marksList: () => req('GET', '/api/marks'),
    draftsList: () => req('GET', '/api/drafts'),
  };
}
