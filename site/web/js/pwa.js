// The installed app (R15), the DOM side: registers the service worker (sw.js), opens what is shared into the app
// (manifest share_target) or launched into a running one (launch_handler focus-existing), offers a waiting update only
// while nothing plays in any of the app's windows, asks the browser to keep the app's storage once the person installed
// it or signed in, and says when the network is gone. The decisions are pwa-model.js. No install prompt, ever:
// installing is the browser's own menu.
//
// Taking an update reloads every window of the app (the worker that takes over serves the new version to all of them,
// so a window left on the old page would load new modules beside old ones). Before it reloads, a window keeps its
// editor's text in sessionStorage and puts it back after (RESTORE_KEY): nothing written is lost. Windows tell each
// other whether they play over a BroadcastChannel, so the offer waits while any of them does.
//
// Test hook: window.__beatscript.pwa (record.js's object when there is one, else window.__beatscriptPwa) =
// {registered, controlled, waiting, offered, shared, restored, persisted, offline}.

import { sharedInput, withoutShare, updateOffer, UPDATE_TEXT, shouldPersist, OFFLINE_TEXT, RESTORE_KEY, restoreRecord, restoreFrom } from './pwa-model.js';
import { fragmentOf } from './link.js';

const HOUR = 3600 * 1000;
const SHARED_KEYS = ['share_url', 'share_text', 'share_title'];
/** The address the app was opened at, before loadInitial rewrites it (a share's parameters, a #link): the launch queue's first item. */
const FIRST_URL = typeof location !== 'undefined' ? location.href : '';
const TAB = Math.random().toString(36).slice(2);

const session = () => { try { return globalThis.sessionStorage || null; } catch { return null; } };

/**
 * What the page opens with, before anything else (App.loadInitial): the program this window had before the update's
 * reload, or what was shared into the app (its parameters then leave the address). True when it was one of those.
 */
export async function openShared(app, params = app.q) {
  const ss = session();
  const raw = ss ? ss.getItem(RESTORE_KEY) : null;
  if (raw) {
    ss.removeItem(RESTORE_KEY);
    const r = restoreFrom(raw, Date.now());
    if (r) {
      try { app.setProgram(r.text, { name: r.name, cid: r.cid, keepHash: true }); state(app).restored = true; return true; } catch (e) { console.warn('beatscript: the text kept across the update did not load', e); }
    }
  }
  if (!SHARED_KEYS.some((k) => params.has(k))) return false;
  const s = sharedInput(params);
  history.replaceState(null, '', location.pathname + withoutShare(location.search) + location.hash);
  state(app).shared = s ? s.kind : 'nothing';
  if (!s) {
    app.toast('Nothing to open in what was shared: share a BeatScript link, a CID or a program’s text.', 'warn');
    return true;
  }
  if (s.kind === 'program') {
    try { app.setProgram(s.text, {}); } catch (e) { app.showError(e); }
    return true;
  }
  await app.openAny(s.value, { from: 'share' });
  return true;
}

function state(app) {
  if (!app._pwa) {
    app._pwa = { registered: false, controlled: false, waiting: false, offered: false, shared: null, restored: false, persisted: null, offline: false };
    const hook = typeof window !== 'undefined' ? window.__beatscript : null;
    if (hook && typeof hook === 'object') hook.pwa = app._pwa; else if (typeof window !== 'undefined') window.__beatscriptPwa = app._pwa;
  }
  return app._pwa;
}

/** Everything else, once the page is up (App.start, after loadInitial). */
export function installPwa(app) {
  const st = state(app);
  if (app.record || app.manual) return st; // a render or a test clock is not an app anyone installs
  launched(app);
  offline(app, st);
  persist(app, st);
  app.on((type) => { if (type === 'user') persist(app, st); });
  register(app, st);
  return st;
}

/** launch_handler focus-existing: a link or a share opened while the app runs comes here instead of a new window. */
function launched(app) {
  if (typeof window === 'undefined' || !('launchQueue' in window)) return;
  let seenFirst = false;
  window.launchQueue.setConsumer(async (p) => {
    if (!p || !p.targetURL) return;
    // the launch that opened this page is the page itself: already loaded (FIRST_URL is the address before loadInitial)
    if (!seenFirst && p.targetURL === FIRST_URL) { seenFirst = true; return; }
    seenFirst = true;
    let u;
    try { u = new URL(p.targetURL); } catch { return; }
    if (SHARED_KEYS.some((k) => u.searchParams.has(k))) { await openShared(app, u.searchParams); return; }
    const frag = fragmentOf(u.hash);
    if (frag) { await app.openAny(frag, { from: 'launch' }); return; }
    const cid = u.searchParams.get('cid');
    if (cid) { await app.openAny(cid, { from: 'launch' }); }
  });
}

function offline(app, st) {
  const show = () => {
    st.offline = true;
    if (app.el.banner.hidden) { app.banner({ kind: 'offline', text: OFFLINE_TEXT }); st.offlineBanner = true; } else app.toast(OFFLINE_TEXT, 'warn');
  };
  const hide = () => {
    st.offline = false;
    if (st.offlineBanner && app.el.banner.classList.contains('offline')) app.banner(null);
    st.offlineBanner = false;
  };
  window.addEventListener('offline', show);
  window.addEventListener('online', hide);
  if (navigator.onLine === false) show();
}

async function persist(app, st) {
  const sm = navigator.storage;
  const supported = !!(sm && typeof sm.persist === 'function' && typeof sm.persisted === 'function');
  let persisted = false;
  try { persisted = supported ? await sm.persisted() : false; } catch { /* treat as not */ }
  st.persisted = persisted;
  const standalone = (typeof matchMedia === 'function' && matchMedia('(display-mode: standalone)').matches) || navigator.standalone === true;
  if (!shouldPersist({ supported, persisted, asked: st.persistAsked, standalone, signedIn: !!app.user })) return;
  st.persistAsked = true;
  try { st.persisted = await sm.persist(); } catch { st.persisted = false; }
}

/** Keep this window's program for after the reload, then reload. */
function keepAndReload(app) {
  const ss = session();
  try { if (ss && app.editor) ss.setItem(RESTORE_KEY, restoreRecord({ text: app.editor.text, name: app.name, cid: app.cid }, Date.now())); } catch { /* full or off: the reload goes on */ }
  location.reload();
}

async function register(app, st) {
  const sw = navigator.serviceWorker;
  if (!sw || !window.isSecureContext) return;
  let reg;
  try {
    reg = await sw.register('/sw.js', { scope: '/' });
  } catch (e) {
    console.warn('beatscript: the service worker did not register', e);
    return;
  }
  st.registered = true;
  st.controlled = !!sw.controller;
  let hadController = !!sw.controller;
  let declined = false;
  let reloadPending = false;

  // the app's other windows: which of them play (the offer waits for all), and the reload they all take together
  const others = new Map();
  const ch = typeof BroadcastChannel === 'function' ? new BroadcastChannel('beatscript-pwa') : null;
  const say = (m) => { try { if (ch) ch.postMessage({ tab: TAB, ...m }); } catch { /* closed */ } };
  const anyPlays = () => app.isPlaying() || [...others.values()].some(Boolean);

  const consider = () => {
    // a worker that waits while this page has none is the first install, not an update: it takes over by itself
    const waiting = !!(reg.waiting && sw.controller);
    st.waiting = waiting;
    // the offer was taken off the strip by something else (another banner, or its own close): offer it again when it may
    if (st.offered && !app.el.banner.classList.contains('update')) st.offered = false;
    const d = updateOffer({ waiting, playing: anyPlays(), bannerBusy: !app.el.banner.hidden && !st.offered, declined });
    if (d === 'offer' && !st.offered) {
      st.offered = true;
      app.banner({
        kind: 'update',
        text: UPDATE_TEXT,
        actions: [
          { label: 'Reload', primary: true, run: () => take() },
          { label: 'Later', run: () => { declined = true; st.offered = false; app.banner(null); } },
        ],
      });
    } else if (d === 'wait' && st.offered && anyPlays()) {
      // it started playing here or in another window while offered: the offer steps aside until the music stops
      st.offered = false;
      if (app.el.banner.classList.contains('update')) app.banner(null);
    }
  };
  const take = () => {
    if (anyPlays()) { consider(); return; } // something started in the meantime
    reloadPending = true;
    if (reg.waiting) reg.waiting.postMessage({ type: 'skip-waiting' }); else keepAndReload(app);
  };

  if (ch) {
    ch.onmessage = (ev) => {
      const m = ev.data || {};
      if (!m.tab || m.tab === TAB) return;
      if (m.type === 'playing') { others.set(m.tab, !!m.playing); consider(); }
      if (m.type === 'gone') { others.delete(m.tab); consider(); }
      if (m.type === 'hello') say({ type: 'playing', playing: app.isPlaying() });
    };
    say({ type: 'hello' });
    window.addEventListener('pagehide', () => say({ type: 'gone' }));
  }

  // a new controller: the first install claiming this page (nothing to do), or an update one of the app's windows took,
  // which every window follows at once, keeping its text, unless it plays (then at its next stop; the offer waited for
  // every window, so that is a race at the edge, not the rule)
  sw.addEventListener('controllerchange', () => {
    st.controlled = true;
    if (!hadController) { hadController = true; return; }
    if (reloadPending || !app.isPlaying()) keepAndReload(app);
    else st.reloadAtStop = true;
  });
  const watch = (w) => { if (w) w.addEventListener('statechange', () => { if (w.state === 'installed') consider(); }); };
  reg.addEventListener('updatefound', () => watch(reg.installing));
  watch(reg.installing); // one that was already installing when register() answered
  app.on((type) => {
    if (type === 'stop' && st.reloadAtStop) { keepAndReload(app); return; }
    if (type === 'stop' || type === 'eval') say({ type: 'playing', playing: app.isPlaying() });
    if (type === 'stop' || type === 'program' || type === 'eval') consider();
  });
  consider();
  // an app left open for days still hears of a new version; never while it plays
  setInterval(() => { if (!anyPlays()) reg.update().catch(() => {}); }, HOUR);
}
