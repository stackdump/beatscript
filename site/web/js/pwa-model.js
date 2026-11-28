// The installed app's decisions, without the DOM (R15): what a share into the app opens, when to offer an update, when
// to ask the browser to keep the app's storage, and what the offline notice says. js/pwa.js does the doing; the worker
// is sw.js. Tested by site/test/pwa-unit.mjs.

import { CID_RE } from './util.js';

/** The query parameters the manifest's share_target sends (manifest.webmanifest: action "/", method GET). */
export const SHARE_PARAMS = ['share_url', 'share_text', 'share_title'];

const URL_TOKEN = /\bhttps?:\/\/[^\s<>"']+/;
const CID_TOKEN = /\bz[1-9A-HJ-NP-Za-km-z]{20,120}\b/;

/**
 * What a share into the installed app asks to open, from the share_target's query: {kind: 'program', text} (the whole
 * program was shared as text: it starts with its `#!` header), {kind: 'link', value} (a link, or a bare CID, for the
 * page's openAny) or null (nothing it could open). The link wins over the text around it ("listen to this: https://…").
 * A link to /p/<CID> on any host is that CID: the program is fetched and checked by its CID, wherever the link pointed.
 */
export function sharedInput(params) {
  if (!params || typeof params.get !== 'function') return null;
  const vals = SHARE_PARAMS.map((k) => String(params.get(k) || '').trim()).filter(Boolean);
  if (!vals.length) return null;
  for (const v of vals) {
    if (/^#!/.test(v)) return { kind: 'program', text: v };
  }
  for (const v of vals) {
    const m = v.match(URL_TOKEN);
    if (m) {
      const link = m[0].replace(/[).,;!?]+$/, '');
      let u;
      try { u = new URL(link); } catch { continue; }
      const pc = u.pathname.match(/^\/p\/(z[1-9A-HJ-NP-Za-km-z]{20,120})(?:\.[a-z]+)?\/?$/);
      if (pc && !u.hash) return { kind: 'link', value: pc[1] };
      return { kind: 'link', value: link };
    }
  }
  for (const v of vals) {
    const m = v.match(CID_TOKEN);
    if (m && CID_RE.test(m[0])) return { kind: 'link', value: m[0] };
  }
  return null;
}

/** The address with the share_target's parameters taken out (the address bar names a program, not a share). */
export function withoutShare(search) {
  const q = new URLSearchParams(search || '');
  for (const k of SHARE_PARAMS) q.delete(k);
  const s = q.toString();
  return s ? `?${s}` : '';
}

/**
 * Offer the waiting update now? 'offer', 'wait' (later: something plays, or the banner says something else) or 'none'.
 * `playing` is any of the app's windows: taking the update reloads them all, and a reload would stop the music. Once
 * declined, not again in this page.
 */
export function updateOffer({ waiting, playing, bannerBusy, declined }) {
  if (!waiting || declined) return 'none';
  if (playing || bannerBusy) return 'wait';
  return 'offer';
}

/** Where a window keeps its editor across the update's reload (sessionStorage: this tab only, gone when it closes). */
export const RESTORE_KEY = 'beatscript.pwa.restore';

/** What a window keeps across the update's reload: its program text, name and CID, and when. */
export function restoreRecord({ text, name, cid }, now) {
  return JSON.stringify({ text: String(text || ''), name: name || '', cid: cid || null, at: now });
}

/**
 * The program to put back after the update's reload, or null: the record must read, carry text, and be at most two
 * minutes old (a reload that did not happen then is not this one).
 */
export function restoreFrom(raw, now) {
  if (!raw) return null;
  let r;
  try { r = JSON.parse(raw); } catch { return null; }
  if (!r || typeof r.text !== 'string' || !r.text || typeof r.at !== 'number') return null;
  if (now - r.at > 120000 || now < r.at) return null;
  return { text: r.text, name: typeof r.name === 'string' ? r.name : '', cid: typeof r.cid === 'string' ? r.cid : null };
}

export const UPDATE_TEXT = 'A new version of BeatScript is ready. It loads when you reload; nothing you wrote is lost.';

/**
 * Ask the browser to keep this site's storage (navigator.storage.persist())? Only once something is worth keeping and
 * the person chose it: the app was installed, or they signed in (the account key lives in this browser). Never on a
 * plain visit, and never twice.
 */
export function shouldPersist({ supported, persisted, asked, standalone, signedIn }) {
  if (!supported || persisted || asked) return false;
  return !!(standalone || signedIn);
}

/** The notice the page shows while the network is gone, and what still works. */
export const OFFLINE_TEXT = 'Offline. The editor, the engine and the examples you have opened still play; sharing, the stream, sign-in, compose and radio come back with the network.';
