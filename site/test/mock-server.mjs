#!/usr/bin/env node
// A small stand-in for the beatscript.app server, to develop and smoke-test the page against (no npm:
// node:http only). It speaks the routes of site/DESIGN.md "HTTP API" well enough for the page:
// static files, /api/info, examples, check/fmt/share/open (through the REAL wasm when site/web/wasm is
// built, else the page's JS mock), programs (PUT verifies the CID), a render stream (a synthesised click
// track as a streaming WAV: a kick on every beat, a hat on the off-beat, a bass note a bar), auth (any
// signature is accepted), the seeded generator (a canned program), the radio's station answer (wasm-mock.js mockStation, unless the
// built wasm has beatscript_station), sessions (SSE + reports) and two test-only routes
// (/__push/<id>, /__state/<id>).
//
//   node site/test/mock-server.mjs [--port 18197] [--web site/web] [--examples site/examples] [--mock-wasm] [--csp strict|<policy>]
//                                  [--render-delay <ms>]
//
// --csp sets that Content-Security-Policy (and X-Frame-Options: DENY) on every response. `strict` is the policy the page
// needs and no more (see STRICT_CSP): the smoke run under it (`smoke.mjs --strict-csp`) is the proof that the server's
// policy can be this tight. No `blob:` for scripts or workers, no 'unsafe-inline' for styles (the page sets styles through
// the CSSOM, which a style-src without 'unsafe-inline' allows), nothing but 'self' to connect to.
//
// --render-delay (or MOCK_RENDER_DELAY_MS) holds every GET /api/render/<cid> that long before its first byte, as the real
// server takes to start a render: the mock otherwise streams at once, which hides what a press does while it waits
// (newcomer-slow-browser.mjs). 0 by default.

import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import { fileURLToPath, pathToFileURL } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const arg = (k, d) => {
  const i = process.argv.indexOf(`--${k}`);
  return i < 0 ? d : process.argv[i + 1] && !process.argv[i + 1].startsWith('--') ? process.argv[i + 1] : true;
};
const PORT = Number(arg('port', 18197));
const WEB = path.resolve(arg('web', path.join(here, '..', 'web')));
const EXAMPLES = path.resolve(arg('examples', path.join(here, '..', 'examples')));
const FORCE_MOCK = arg('mock-wasm', false) === true;
const STRICT_CSP = "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; worker-src 'self'; style-src 'self'; img-src 'self' data:; media-src 'self' blob:; connect-src 'self'; font-src 'self'; object-src 'none'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'";
const CSP = arg('csp', null) === 'strict' ? STRICT_CSP : typeof arg('csp', null) === 'string' ? arg('csp', null) : null;
const RENDER_DELAY_MS = Math.max(0, Number(arg('render-delay', process.env.MOCK_RENDER_DELAY_MS || 0)) || 0);

// ---- the checker: the real wasm if it is built, else the page's JS mock ----------------------------------------
let M; // {check, fmt, open, share, instruments}
let realWasm = false;
async function loadChecker() {
  const wasmJs = path.join(WEB, 'wasm', 'beatscript.js');
  if (!FORCE_MOCK && fs.existsSync(wasmJs)) {
    const m = await import(pathToFileURL(wasmJs).href);
    m.initSync({ module: fs.readFileSync(path.join(WEB, 'wasm', 'beatscript_bg.wasm')) });
    realWasm = true;
    M = { check: (t) => JSON.parse(m.beatscript_check(t)), fmt: (t) => JSON.parse(m.beatscript_fmt(t)), open: (s) => JSON.parse(m.beatscript_open(s)), share: (t) => JSON.parse(m.beatscript_share(t, null, false, 'https://beatscript.app')), instruments: () => JSON.parse(m.beatscript_instruments()) };
    if (typeof m.beatscript_station === 'function') M.station = (req) => JSON.parse(m.beatscript_station(JSON.stringify(req)));
  } else {
    const w = await import(pathToFileURL(path.join(WEB, 'js', 'wasm-mock.js')).href);
    M = { check: w.mockCheck, fmt: w.mockFmt, open: w.mockOpen, share: (t) => w.mockShare(t), instruments: w.mockInstruments };
  }
  // the radio's station answer: the module's when it has beatscript_station, else the JS mock's (fake CIDs, the spec's rules)
  if (!M.station) M.station = (await import(pathToFileURL(path.join(WEB, 'js', 'wasm-mock.js')).href)).mockStation;
}

// ---- state --------------------------------------------------------------------------------------------------------
const programs = new Map(); // cid -> {text, meta}
const examples = [];
const sessions = new Map(); // id -> {owner, res:Set, state, last}
const nonces = new Map();
const users = new Map(); // cookie -> user
const tokens = new Map([['btw_mock', { id: 'ed25519:mock', kind: 'ed25519', address: 'mock', via: 'token' }]]); // token -> user (btw_mock: a test's own)
const emails = new Map(); // user id -> {confirmed, pending} (an account starts confirmed; /__email/<none|confirmed> sets the next ones)
let pairKind = 'phone'; // what claims the next pairing offer
const devices = []; // the paired ones, each with its owner
const accountKeys = []; // the accounts with more than one key, or a named one: [[{id, label}]]
let linkOffer = null; // the one open linking code: {code, starter, joiner}
let newEmail = { confirmed: true, pending: '' };
const renderLog = [];
const programGets = []; // the CIDs fetched with GET /api/programs/<cid>, in order (the page fetches what a program imports once)
const renderStates = new Map(); // cid -> {state, pct, seconds} set by /__render_state/<cid>

// ---- the up-next queue of a session ---------------------------------------------------------------------------------
const queueOf = (s) => (s.queue ||= { items: [], seq: 0, now: null, position: 0 });
const queueView = (id, q) => ({ session: id, up_next: q.items.map(({ text, ...x }) => x), now_playing: q.now, position: q.position, paused_reason: '', listener: 'present', auto_advanced: 0, max_auto_advance: 8, idle_minutes: 30, max_items: 50 });
function pushQueue(id, s) {
  const data = JSON.stringify({ type: 'queue', extra: { queue: queueView(id, queueOf(s)) } });
  for (const r of s.res) r.write(`event: queue\ndata: ${data}\n\n`);
}
/** {cid} (a stored program or an example's) or {example}: the item, or {error, status, code}. */
function queueItem(x) {
  if (x && x.example) {
    const e = examples.find((y) => y.name === x.example);
    return e ? { cid: e.cid, title: e.title || e.name, source: 'example', example: e.name } : { error: `no example is named ${x.example}`, status: 404, code: 'not_found' };
  }
  const cid = x && x.cid;
  const e = examples.find((y) => y.cid === cid);
  if (e) return { cid, title: e.title || e.name, source: 'example', example: e.name };
  const pr = programs.get(cid);
  if (!pr) return { error: `no stored program has CID ${cid}`, status: 404, code: 'not_found' };
  const name = /^#!\s*name:\s*(.+)$/m.exec(pr.text);
  return { cid, title: name ? name[1].trim() : '', source: 'store' };
}
/** The render status answer (beatscript-serve's shape): a state set by a test, else ready for a stored program, else 404-ish none. */
function renderStatus(cid, url) {
  const set = renderStates.get(cid);
  const pr = programs.get(cid) || examples.find((e) => e.cid === cid);
  const c = pr ? M.check(pr.text) : null;
  const seconds = (set && set.seconds) || (c && c.seconds) || 120;
  const st = set ? set.state : 'none';
  if (set && set.state === 'failed') return { cid, restricted: true, formats: {} };
  const f = { state: st, url: `/api/render/${cid}?format=opus&v=r10rs`, available: true };
  if (st === 'ready') { f.seconds = seconds; f.bytes = Math.round(seconds * 12000); }
  if (st === 'rendering') { f.seconds = seconds; f.seconds_rendered = Math.round(seconds * (set.pct || 0) / 100); f.bytes = 4096; }
  return { cid, bars: (c && c.song_bars) || 0, seconds, restricted: false, formats: { opus: f, wav: { state: 'none', available: true } } };
}

function loadExamples() {
  let list = [];
  try { list = JSON.parse(fs.readFileSync(path.join(EXAMPLES, 'index.json'), 'utf8')); } catch { /* none */ }
  for (const ex of list) {
    const f = path.join(EXAMPLES, `${ex.name}.beatscript`);
    if (!fs.existsSync(f)) continue;
    const text = fs.readFileSync(f, 'utf8');
    const c = M.check(text);
    if (!c.ok) { console.error(`example ${ex.name} does not check:`, c.diagnostics && c.diagnostics[0] && c.diagnostics[0].message); continue; }
    examples.push({ name: ex.name, title: ex.title || ex.name, description: ex.description || '', cid: c.cid, bpm: c.tempo || 0, bars: c.song_bars || 0, license: ex.license || 'CC0-1.0', text });
    programs.set(c.cid, { text: c.canonical, meta: { license: 'CC0-1.0', name: ex.title || ex.name, source: 'example' } });
  }
}

// ---- helpers --------------------------------------------------------------------------------------------------------
const MIME = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.mjs': 'text/javascript; charset=utf-8', '.css': 'text/css; charset=utf-8', '.svg': 'image/svg+xml', '.json': 'application/json', '.wasm': 'application/wasm', '.beatscript': 'text/plain; charset=utf-8', '.png': 'image/png', '.md': 'text/markdown; charset=utf-8', '.txt': 'text/plain; charset=utf-8' };

function send(res, status, body, headers = {}) {
  const isObj = body !== null && typeof body === 'object' && !Buffer.isBuffer(body);
  const data = isObj ? JSON.stringify(body) : body;
  res.writeHead(status, { 'Content-Type': isObj ? 'application/json; charset=utf-8' : 'text/plain; charset=utf-8', ...headers });
  res.end(data);
}
const err = (res, status, code, message, extra = {}, headers = {}) => send(res, status, { error: { code, message, ...extra } }, headers);

async function readBody(req) {
  const chunks = [];
  for await (const c of req) chunks.push(c);
  return Buffer.concat(chunks).toString('utf8');
}
const readJson = async (req) => { try { return JSON.parse((await readBody(req)) || '{}'); } catch { return {}; } };

function cookies(req) {
  const out = {};
  for (const p of (req.headers.cookie || '').split(/;\s*/)) { const i = p.indexOf('='); if (i > 0) out[p.slice(0, i)] = p.slice(i + 1); }
  return out;
}
function userOf(req) {
  const a = req.headers.authorization || '';
  if (a.startsWith('Bearer ')) return tokens.get(a.slice(7)) || null;
  return users.get(cookies(req).btw_session) || null;
}

// ---- the render: a click track as a streaming WAV --------------------------------------------------------------------
function synth(text, c, from, n, sr) {
  const bpm = c.tempo || 120;
  const out = new Int16Array(n * 2);
  const beat = (60 / bpm) * sr;
  for (let i = 0; i < n; i++) {
    const s = from + i;
    const inBeat = s % beat;
    const bi = Math.floor(s / beat);
    let v = 0;
    const kt = inBeat / sr;
    if (kt < 0.18) v += Math.sin(2 * Math.PI * (45 + 120 * Math.exp(-kt * 28)) * kt) * Math.exp(-kt * 14) * 0.7;
    const half = (s + beat / 2) % beat;
    if (half / sr < 0.04) v += (((s * 1103515245 + 12345) >>> 8) % 2000 / 1000 - 1) * Math.exp(-(half / sr) * 90) * 0.18;
    if (bi % 4 === 0 && inBeat / sr < 0.5) v += Math.sin(2 * Math.PI * (55 + (Math.floor(bi / 4) % 4) * 4.5) * (s / sr)) * Math.exp(-(inBeat / sr) * 3) * 0.3;
    const q = Math.max(-1, Math.min(1, v));
    out[i * 2] = out[i * 2 + 1] = Math.round(q * 20000);
  }
  return Buffer.from(out.buffer);
}

function wavHeader(sr) {
  const b = Buffer.alloc(44);
  b.write('RIFF', 0); b.writeUInt32LE(0xffffffff, 4); b.write('WAVEfmt ', 8); b.writeUInt32LE(16, 16); b.writeUInt16LE(1, 20); b.writeUInt16LE(2, 22);
  b.writeUInt32LE(sr, 24); b.writeUInt32LE(sr * 4, 28); b.writeUInt16LE(4, 32); b.writeUInt16LE(16, 34); b.write('data', 36); b.writeUInt32LE(0xffffffff, 40);
  return b;
}

async function handleRender(req, res, cid, url) {
  // <cid>.<packed>: a program that is not stored carries its text (a radio station's track); stored as the server does
  const dot = cid.indexOf('.');
  if (dot > 0) {
    const o = M.open(`https://beatscript.app/#${cid}`);
    cid = cid.slice(0, dot);
    if (!o || !o.ok || o.cid !== cid) return err(res, 422, 'cid_mismatch', 'the packed text is not the program its CID names');
    if (!programs.has(cid) && !examples.some((e) => e.cid === cid)) {
      if (mayNotStore(req, res)) return undefined;
      programs.set(cid, { text: o.canonical, meta: { license: 'CC0-1.0', source: 'put' } });
    }
  }
  const p = programs.get(cid) || examples.find((e) => e.cid === cid);
  if (!p) return err(res, 404, 'not_found', `no program ${cid}: PUT it to /api/programs/${cid} first`);
  const c = M.check(p.text);
  if (url.searchParams.get('busy')) return err(res, 429, 'busy', 'all render slots are taken', { retry_after: 7 }, { 'Retry-After': '7' });
  const sr = Number(url.searchParams.get('sr')) || 44100;
  const secs = Math.min(c.seconds || 30, Number(url.searchParams.get('max')) || 40);
  renderLog.push({ cid, t: Date.now() });
  let open = true;
  res.on('close', () => { open = false; });
  // the real server's time to the first byte (--render-delay): a page that gives up meanwhile (Stop) has closed the request
  if (RENDER_DELAY_MS) { await new Promise((r) => setTimeout(r, RENDER_DELAY_MS)); if (!open) return; }
  res.writeHead(200, { 'Content-Type': 'audio/wav', 'X-Btw-Cid': cid, 'X-Btw-Seconds': String(secs), 'X-Btw-Bpm': String(c.tempo || 120), 'X-Btw-Cache': 'miss', 'Cache-Control': 'no-store', 'Transfer-Encoding': 'chunked' });
  res.write(wavHeader(sr));
  const total = Math.floor(secs * sr);
  const chunk = Math.floor(sr * 0.25);
  const pace = Number(url.searchParams.get('pace') || 60); // ms per 250 ms chunk: about 4x real time
  let done = 0;
  while (open && done < total) {
    const n = Math.min(chunk, total - done);
    const buf = synth(p.text, c, done, n, sr);
    // split a chunk at an odd byte boundary now and then, as a network does
    const cut = done === 0 ? 7 : 0;
    if (cut) { res.write(buf.subarray(0, cut)); await new Promise((r) => setTimeout(r, 2)); res.write(buf.subarray(cut)); } else res.write(buf);
    done += n;
    const stall = Number(url.searchParams.get('stall') || 0);
    if (stall && done > sr * 6 && done < sr * 6 + chunk + 1) await new Promise((r) => setTimeout(r, stall));
    await new Promise((r) => setTimeout(r, pace));
  }
  res.end();
}

// ---- the seeded generator (canned: the page uses the wasm's beatscript_generate when it has one) ------------------------------
function generate(body) {
  const genre = String(body.genre || 'techno');
  const seed = String(body.seed || '1');
  const base = examples.find((e) => /first|acid/.test(e.name)) || examples[0];
  let text = base.text.replace(/^tempo\s+\d+/m, `tempo ${body.bpm || 128}`);
  text = `# generated: ${genre} seed ${seed}\n${text}`;
  const c = M.check(text);
  programs.set(c.cid, { text: c.canonical, meta: { license: 'CC0-1.0', source: 'generate', name: `${genre} ${seed}` } });
  return [200, { ok: true, text, cid: c.cid, check: c, name: `${genre} ${seed}`, generator: 'seeded@2', seed }];
}

// ---- who may store (beatscript-serve accounts.rs) ------------------------------------------------------------------------
const emailOf = (u) => { if (!emails.has(u.id)) emails.set(u.id, { ...newEmail }); return emails.get(u.id); };
const emailJson = (e) => ({ open: true, confirmed: e.confirmed, address: e.confirmed ? 'a…@e….org' : null, pending: e.pending || null, pending_expires: null, delivery: e.pending ? e.delivery || 'sent' : null });
/** The refusal for a caller who may not store, or null: the server's codes. */
function mayNotStore(req, res) {
  const u = userOf(req);
  if (!u) return err(res, 401, 'auth_required', 'publishing needs a signed-in account with a confirmed email address') || true;
  if (!emailOf(u).confirmed) return err(res, 403, 'confirm_email', 'this account has no confirmed email address', { confirm_url: '/confirm-email' }) || true;
  return null;
}

// ---- routes ---------------------------------------------------------------------------------------------------------------
async function route(req, res) {
  const url = new URL(req.url, `http://${req.headers.host}`);
  const p = url.pathname;
  const m = req.method;
  if (p === '/healthz') return send(res, 200, 'ok');
  if (p === '/api/info') return send(res, 200, { name: 'beatscript.app (mock)', version: 'mock', public_url: 'https://beatscript.app', render: { max_bars: 256 }, auth: ['eth', 'ed25519'], real_wasm: realWasm });
  if (p === '/api/examples') return send(res, 200, examples.map(({ text, ...e }) => e));
  let mm;
  if ((mm = /^\/examples\/([\w.-]+)\.beatscript$/.exec(p))) { const e = examples.find((x) => x.name === mm[1]); return e ? send(res, 200, e.text) : err(res, 404, 'not_found', 'no such example'); }
  if (p === '/api/instruments') return send(res, 200, M.instruments());
  if (m === 'POST' && p === '/api/check') return send(res, 200, M.check((await readJson(req)).text || ''));
  if (m === 'POST' && p === '/api/fmt') return send(res, 200, M.fmt((await readJson(req)).text || ''));
  if (m === 'POST' && p === '/api/qr') { const t = (await readJson(req)).text || ''; return send(res, 200, { qr: 'data:image/svg+xml;base64,' + Buffer.from('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 29 29"><rect width="29" height="29" fill="#fff"/></svg>').toString('base64'), url: t, modules: 21 }); }
  if (m === 'POST' && p === '/api/share') return send(res, 200, M.share((await readJson(req)).text || ''));
  if (m === 'POST' && p === '/api/open') return send(res, 200, M.open((await readJson(req)).url || ''));
  if ((mm = /^\/api\/programs\/([^/]+?)(\.beatscript)?$/.exec(p))) {
    const cid = decodeURIComponent(mm[1]);
    if (m === 'PUT') {
      const text = await readBody(req);
      if (mayNotStore(req, res)) return undefined;
      if (text.length > 16384) return err(res, 413, 'too_large', 'too big');
      const c = M.check(text);
      if (!c.ok) return err(res, 422, 'bad_request', 'the program does not check', { details: { diagnostics: c.diagnostics } });
      if (c.restricted || c.uses_assets) return err(res, 422, 'restricted', 'this program uses private or restricted assets');
      if (c.cid !== cid) return err(res, 422, 'cid_mismatch', `the program's CID is ${c.cid}, not ${cid}`);
      programs.set(cid, programs.get(cid) || { text: c.canonical, meta: { license: 'CC0-1.0', source: 'put' } });
      return send(res, 200, { cid, ok: true });
    }
    programGets.push(cid);
    const pr = programs.get(cid);
    if (!pr) return err(res, 404, 'not_found', `no program ${cid}`);
    if (mm[2]) return send(res, 200, `#! license: CC0-1.0\n${pr.text}`);
    return send(res, 200, { cid, text: pr.text, meta: pr.meta });
  }
  if ((mm = /^\/api\/render\/([^/]+?)(\/status)?$/.exec(p))) {
    if (mm[2]) return send(res, 200, renderStatus(decodeURIComponent(mm[1]), url));
    return handleRender(req, res, decodeURIComponent(mm[1]), url);
  }
  // auth
  if (p === '/api/auth/challenge') { const nonce = crypto.randomBytes(12).toString('hex'); nonces.set(nonce, Date.now()); const issued = new Date().toISOString(); return send(res, 200, { nonce, message: `beatscript.app sign-in\nnonce: ${nonce}\nissued: ${issued}\nexpires: ${new Date(Date.now() + 300000).toISOString()}`, expires: new Date(Date.now() + 300000).toISOString() }); }
  if (m === 'POST' && p === '/api/auth/login') {
    const b = await readJson(req);
    if (!nonces.delete(b.nonce)) return err(res, 401, 'challenge_stale', 'that challenge is stale: try again');
    if (!b.signature || String(b.signature).length < 10) return err(res, 401, 'bad_signature', 'bad signature');
    const u = { id: b.type === 'eth' ? `eip155:${String(b.address).toLowerCase()}` : `ed25519:${b.address}`, kind: b.type, address: b.address, via: 'cookie' };
    const cookie = crypto.randomBytes(16).toString('hex');
    users.set(cookie, u);
    return send(res, 200, { user: u }, { 'Set-Cookie': `btw_session=${cookie}; HttpOnly; SameSite=Lax; Path=/; Max-Age=604800` });
  }
  if (m === 'POST' && p === '/api/auth/logout') { users.delete(cookies(req).btw_session); return send(res, 200, { ok: true }, { 'Set-Cookie': 'btw_session=; Max-Age=0; Path=/' }); }
  if (p === '/api/auth/me') return send(res, 200, { user: userOf(req) });
  if (p === '/api/auth/email' || p === '/api/auth/account') {
    const u = userOf(req);
    if (!u) return err(res, 401, 'auth_required', 'sign in first');
    if (m === 'DELETE') { emails.delete(u.id); users.delete(cookies(req).btw_session); return send(res, 200, { deleted: true }); }
    if (m === 'POST') { const b = await readJson(req); if (!/^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(b.email || '')) return err(res, 400, 'bad_email', 'that does not look like an email address'); Object.assign(emailOf(u), { pending: 'a…@e….org', delivery: 'sending' }); setTimeout(() => { emailOf(u).delivery = /^fail@/.test(b.email) ? 'failed' : 'sent'; }, 300); }
    return send(res, 200, emailJson(emailOf(u)));
  }
  if (m === 'POST' && p === '/api/auth/email/confirm') { // any well-formed token confirms the accounts that wait
    for (const e of emails.values()) if (e.pending) Object.assign(e, { confirmed: true, pending: '' });
    return send(res, 200, { confirmed: true });
  }
  if (p === '/__signin') { const c = crypto.randomBytes(16).toString('hex'); const u = { id: `ed25519:${c}`, kind: 'ed25519', address: c, via: 'cookie' }; users.set(c, u); return send(res, 200, { user: u }, { 'Set-Cookie': `btw_session=${c}; HttpOnly; SameSite=Lax; Path=/` }); }
  if ((mm = /^\/__email\/(none|confirmed)$/.exec(p))) { newEmail = { confirmed: mm[1] === 'confirmed', pending: '' }; return send(res, 200, newEmail); }
  // several keys on one account (accounts/keys.rs), as far as the pages go: who joined whom, one open code, no stores moved
  if (p.startsWith('/api/auth/keys') || p.startsWith('/api/auth/link')) {
    const u = userOf(req);
    if (!u) return err(res, 401, 'auth_required', 'sign in first');
    const b = m === 'POST' ? await readJson(req) : {};
    const keysOf = (id) => accountKeys.find((g) => g.some((k) => k.id === id)) || [{ id, label: '' }];
    const mine = keysOf(u.id);
    const list = (g = keysOf(u.id)) => ({ keys: g.map((k) => ({ added: null, last_used: null, tokens: 0, apps: 0, phones: 0, ...k, current: k.id === u.id })), max: 10 });
    const keep = (g) => { for (const x of [...accountKeys]) if (x.some((k) => g.some((y) => y.id === k.id))) accountKeys.splice(accountKeys.indexOf(x), 1); accountKeys.push(g); };
    const preview = (o, joiner) => ({ seen: `${o.starter}|${joiner}`, starter: o.starter, joiner, account_keys: keysOf(o.starter).map((k) => k.id), joining_keys: keysOf(joiner).map((k) => k.id), confirmed: true, address: 'stays', moves: { playlists: 1, drafts: 2, marks: 0 } });
    const what = `${m} ${p.slice('/api/auth/'.length)}`;
    if (what === 'GET keys') return send(res, 200, list());
    if (what === 'POST keys/rename') { keep(mine.map((k) => (k.id === b.key ? { ...k, label: b.label } : k))); return send(res, 200, list()); }
    if (what === 'POST keys/remove') {
      if (mine.length < 2) return err(res, 409, 'last_key', 'this is the account\'s only key');
      keep(mine.filter((k) => k.id !== b.key));
      for (const [c, v] of users) if (v.id === b.key) users.delete(c);
      return b.key === u.id ? send(res, 200, { removed: true, signed_out: true }, { 'Set-Cookie': 'btw_session=; Max-Age=0; Path=/' }) : send(res, 200, { ...list(), removed: true });
    }
    if (what === 'POST link') { linkOffer = { code: crypto.randomBytes(32).toString('base64url'), starter: u.id, joiner: '' }; return send(res, 200, { code: linkOffer.code, url: `http://${req.headers.host}/link-key#${linkOffer.code}`, expires: new Date(Date.now() + 600000).toISOString(), qr: 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==' }); }
    if (what === 'GET link') return send(res, 200, !linkOffer || linkOffer.starter !== u.id ? { state: 'none' } : { state: linkOffer.joiner ? 'accepted' : 'waiting', link: linkOffer.joiner ? preview(linkOffer, linkOffer.joiner) : null });
    if (what === 'DELETE link') { linkOffer = null; return send(res, 200, { state: 'none' }); }
    if (what === 'POST link/open' || what === 'POST link/accept') {
      if (!linkOffer || linkOffer.joiner || linkOffer.code !== b.code) return err(res, 410, 'link_expired', 'this code has expired or was already used');
      if (mine.some((k) => k.id === linkOffer.starter)) return err(res, 409, 'same_account', 'this key is already on that account');
      if (what.endsWith('open')) return send(res, 200, preview(linkOffer, u.id));
      linkOffer.joiner = u.id;
      return send(res, 200, { accepted: true });
    }
    if (what === 'POST link/approve') {
      if (!linkOffer || !linkOffer.joiner || linkOffer.starter !== u.id) return err(res, 410, 'link_expired', 'nothing to approve');
      keep([...mine, ...keysOf(linkOffer.joiner)]);
      linkOffer = null;
      return send(res, 200, list());
    }
    return err(res, 404, 'not_found', 'not found');
  }
  // pairing (site/PAIRING.md), as far as the page goes: an offer is claimed as soon as it is asked about; /__pairkind/<kind> says by what
  if ((mm = /^\/__pairkind\/(phone|booth)$/.exec(p))) { pairKind = mm[1]; return send(res, 200, { kind: pairKind }); }
  if (p === '/api/pair' || p.startsWith('/api/pair/') || p === '/api/devices') {
    const u = userOf(req);
    if (!u) return err(res, 401, 'auth_required', 'sign in first');
    if (p === '/api/devices') return send(res, 200, { devices: devices.filter((d) => d.owner === u.id).map(({ owner, ...d }) => d) });
    if (m === 'POST') return send(res, 200, { pair_id: crypto.randomBytes(9).toString('base64url'), url: `http://${req.headers.host}/pair#x.y`, expires_in: 120, qr: 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==' });
    const d = { id: crypto.randomBytes(9).toString('base64url'), name: pairKind === 'booth' ? 'Test booth' : 'Test phone', kind: pairKind, fingerprint: 'ab12 cd34', connected: true, state: {} };
    devices.push({ ...d, owner: u.id });
    return send(res, 200, { state: 'paired', device: d });
  }
  // drafts and marks (docs/MARKS.md): an account that has none, and keeps none
  if (m === 'POST' && p === '/api/marks/sync') return userOf(req) ? send(res, 200, { cursor: 0, drafts: [], marks: [], removed: [] }) : err(res, 401, 'auth_required', 'sign in first');
  if (p === '/api/auth/token') {
    const u = userOf(req);
    if (!u) return err(res, 401, 'auth_required', 'sign in first');
    if (m === 'POST') { const t = `btw_${crypto.randomBytes(32).toString('base64url').slice(0, 43)}`; tokens.set(t, { ...u, via: 'token' }); return send(res, 200, { token: t }); }
    if (m === 'DELETE') { for (const [k, v] of tokens) if (v.id === u.id) tokens.delete(k); return send(res, 200, { ok: true }); }
  }
  // the radio (station-model.js): a station's answer, or {ok: false, error, diagnostics} with 422
  if (m === 'POST' && p === '/api/station') { const a = M.station(await readJson(req)); return send(res, a && a.ok ? 200 : 422, a); }
  if (m === 'POST' && p === '/api/generate') { const [st, body] = generate(await readJson(req)); return send(res, st, body); }
  // sessions
  if (m === 'POST' && p === '/api/session') {
    const id = crypto.randomBytes(16).toString('base64url').slice(0, 22);
    const u = userOf(req);
    sessions.set(id, { owner: u ? u.id : '', res: new Set(), state: null, last: Date.now(), replies: [] });
    return send(res, 200, { id, user: u });
  }
  // the up-next queue (DESIGN.md "Up next"): a session's own, written by the radio page's playlist (POST …/queue add|remove|move|clear)
  // and the test route /__queue/<id> (MCP's add, for a test); …/queue/next takes the first item, or `item`
  if ((mm = /^\/api\/session\/([^/]+)\/queue(\/next)?$/.exec(p))) {
    const s = sessions.get(mm[1]);
    if (!s) return err(res, 404, 'no_session', 'no such session');
    const q = queueOf(s);
    if (m === 'GET') return send(res, 200, { queue: queueView(mm[1], q) });
    const b = await readJson(req);
    if (mm[2]) {
      const key = typeof b.item === 'string' ? b.item : '';
      const i = key ? q.items.findIndex((x) => x.id === key || x.cid === key) : 0;
      const it = i >= 0 && q.items.length ? q.items.splice(i, 1)[0] : null;
      if (it) { q.now = { ...it }; q.position++; }
      pushQueue(mm[1], s);
      return send(res, 200, { item: it, queue: queueView(mm[1], q) });
    }
    const a = b.action;
    if (a === 'add') {
      const items = Array.isArray(b.items) ? b.items : [];
      if (!items.length) return err(res, 400, 'bad_request', 'add needs items');
      const add = [];
      for (const x of items) {
        const it = queueItem(x);
        if (it.error) return err(res, it.status || 400, it.code || 'bad_request', it.error);
        add.push(it);
      }
      for (const it of add) q.items.push({ ...it, id: `q${++q.seq}` });
    } else if (a === 'remove' || a === 'move') {
      const i = q.items.findIndex((x) => x.id === b.item || x.cid === b.item);
      if (i < 0) return err(res, 404, 'not_found', `no queued item has id or cid ${b.item}`);
      const [it] = q.items.splice(i, 1);
      if (a === 'move') q.items.splice(Math.max(0, Math.min(Number(b.to) || 0, q.items.length)), 0, it);
    } else if (a === 'clear') q.items.length = 0;
    else return err(res, 400, 'bad_request', 'action must be add, remove, move or clear');
    pushQueue(mm[1], s);
    return send(res, 200, { queue: queueView(mm[1], q) });
  }
  // test route: MCP's queue add, straight into a session's queue
  if (m === 'POST' && (mm = /^\/__queue\/([^/]+)$/.exec(p))) {
    const s = sessions.get(mm[1]);
    if (!s) return err(res, 404, 'no_session', 'no such session');
    const q = queueOf(s);
    for (const x of (await readJson(req)).items || []) { const it = queueItem(x); if (!it.error) q.items.push({ ...it, id: `q${++q.seq}` }); }
    pushQueue(mm[1], s);
    return send(res, 200, { queue: queueView(mm[1], q) });
  }
  // test route: a render's state as /api/render/<cid>/status answers it (none, rendering with pct, ready, failed)
  if (m === 'POST' && (mm = /^\/__render_state\/([^/]+)$/.exec(p))) { renderStates.set(mm[1], await readJson(req)); return send(res, 200, { ok: true }); }
  if ((mm = /^\/api\/session\/([^/]+)\/(events|report|reply)$/.exec(p))) {
    const s = sessions.get(mm[1]);
    if (!s) return err(res, 404, 'no_session', 'no such session');
    if (mm[2] === 'events') {
      res.writeHead(200, { 'Content-Type': 'text/event-stream', 'Cache-Control': 'no-cache', Connection: 'keep-alive' });
      res.write('event: ping\ndata: {}\n\n');
      s.res.add(res);
      const t = setInterval(() => res.write('event: ping\ndata: {}\n\n'), 8000);
      req.on('close', () => { clearInterval(t); s.res.delete(res); });
      return undefined;
    }
    const b = await readJson(req);
    if (mm[2] === 'report') { s.state = b; s.last = Date.now(); return send(res, 200, { ok: true }); }
    s.replies.push(b);
    return send(res, 200, { ok: true });
  }
  if (m === 'POST' && (mm = /^\/__push\/([^/]+)$/.exec(p))) {
    const s = sessions.get(mm[1]);
    if (!s) return err(res, 404, 'no_session', 'no such session');
    const ev = await readJson(req);
    for (const r of s.res) r.write(`event: ${ev.type}\ndata: ${JSON.stringify(ev)}\n\n`);
    return send(res, 200, { delivered: s.res.size });
  }
  if ((mm = /^\/__state\/([^/]+)$/.exec(p))) { const s = sessions.get(mm[1]); return s ? send(res, 200, { state: s.state, replies: s.replies, last: s.last }) : err(res, 404, 'no_session', 'no such session'); }
  if (p === '/__sessions') return send(res, 200, [...sessions.keys()]);
  if (p === '/__renders') return send(res, 200, renderLog);
  if (p === '/__gets') return send(res, 200, programGets);

  // static
  // as beatscript-serve: the shelf and its boxes go to the slash, and the radio's box is the radio's page
  if (/^\/radio\/?$/.test(p)) { res.writeHead(307, { Location: `/boxes/radio/${url.search}` }); return res.end(); }
  if (/^\/boxes(\/[a-z]+)?$/.test(p)) { res.writeHead(307, { Location: `${p}/${url.search}` }); return res.end(); }
  // a box's embed page is its own page, marked, and the one page another site may frame (site.rs embed_page)
  const framed = (/^\/boxes\/(radio|acid|tropical|deep|dnb|bossa|likstatik)\/embed$/.exec(p) || [])[1];
  let file = path.join(WEB, p === '/' ? 'index.html' : p === '/boxes/radio/' || framed === 'radio' ? 'radio' : framed ? `boxes/${framed}` : p);
  if (!file.startsWith(WEB)) return err(res, 403, 'forbidden', 'no');
  if (p.startsWith('/examples/')) file = path.join(EXAMPLES, p.slice('/examples/'.length));
  if (fs.existsSync(file) && fs.statSync(file).isDirectory()) file = path.join(file, 'index.html');
  if (!fs.existsSync(file)) return err(res, 404, 'not_found', `no ${p}`);
  let data = fs.readFileSync(file);
  if (framed) {
    data = Buffer.from(data.toString('utf8').replace(/^<(link rel="(manifest|apple-touch-icon)"|meta name="(apple-)?mobile-web-app-).*\n/gm, '').replace('<html lang="en">', '<html lang="en" class="embed">'));
    if (CSP) { res.setHeader('Content-Security-Policy', CSP.replace("frame-ancestors 'none'", 'frame-ancestors *')); res.removeHeader('X-Frame-Options'); }
  }
  if ((p === '/js/box.js' || p === '/boxes/boxes.json') && req.headers.origin) res.setHeader('Access-Control-Allow-Origin', '*');
  res.writeHead(200, { 'Content-Type': MIME[path.extname(file)] || 'application/octet-stream', 'Cache-Control': 'no-cache', ETag: `"${crypto.createHash('md5').update(data).digest('hex')}"` });
  res.end(data);
  return undefined;
}

await loadChecker();
loadExamples();
const server = http.createServer((req, res) => {
  if (CSP) { res.setHeader('Content-Security-Policy', CSP); res.setHeader('X-Frame-Options', 'DENY'); }
  route(req, res).catch((e) => { console.error(e); if (!res.headersSent) err(res, 500, 'internal', String(e && e.message)); else res.end(); });
});
server.listen(PORT, '127.0.0.1', () => {
  console.error(`btw mock server on http://127.0.0.1:${PORT}  web=${WEB}  wasm=${realWasm ? 'real' : 'mock'}  examples=${examples.length}`);
});
