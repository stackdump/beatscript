// The installed app (R15), the DOM side: registers the service worker (sw.js), opens what is shared into the app
// (manifest share_target) or launched into a running one (launch_handler focus-existing), offers a waiting update only
// while nothing plays, asks the browser to keep the app's storage once the person installed it or signed in, and says
// when the network is gone. The decisions are pwa-model.js. No install prompt, ever: installing is the browser's own menu.
//
// Test hook: window.__beatscript.pwa (record.js's object when there is one, else window.__beatscriptPwa) =
// {registered, controlled, waiting, offered, shared, persisted, offline}.

import { sharedInput, withoutShare, updateOffer, UPDATE_TEXT, shouldPersist, OFFLINE_TEXT } from './pwa-model.js';
import { fragmentOf } from './link.js';

const HOUR = 3600 * 1000;

/**
 * What the address names when the page starts from a share: opened (and the share's parameters taken out of the
 * address). True when it was a share, so loadInitial does nothing else. Called from App.loadInitial.
 */
export async function openShared(app, params = app.q) {
  const s = sharedInput(params);
  if (!SHARED_KEYS.some((k) => params.has(k))) return false;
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

const SHARED_KEYS = ['share_url', 'share_text', 'share_title'];

function state(app) {
  if (!app._pwa) {
    app._pwa = { registered: false, controlled: false, waiting: false, offered: false, shared: null, persisted: null, offline: false };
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
  const first = location.href;
  let seenFirst = false;
  window.launchQueue.setConsumer(async (p) => {
    if (!p || !p.targetURL) return;
    // the launch that opened this page is the page itself: already loaded
    if (!seenFirst && p.targetURL === first) { seenFirst = true; return; }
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
  let reloading = false;
  let declined = false;
  sw.addEventListener('controllerchange', () => {
    st.controlled = true;
    if (reloading) location.reload();
  });
  const consider = () => {
    // a worker that waits while this page has none is the first install, not an update: it takes over by itself
    const waiting = !!(reg.waiting && sw.controller);
    st.waiting = waiting;
    const d = updateOffer({ waiting, playing: app.isPlaying(), bannerBusy: !app.el.banner.hidden && !st.offered, declined });
    if (d === 'offer' && !st.offered) {
      st.offered = true;
      app.banner({
        kind: 'update',
        text: UPDATE_TEXT,
        actions: [
          { label: 'Reload', primary: true, run: () => { reloading = true; if (reg.waiting) reg.waiting.postMessage({ type: 'skip-waiting' }); else location.reload(); } },
          { label: 'Later', run: () => { declined = true; st.offered = false; app.banner(null); } },
        ],
      });
    } else if (d === 'wait' && st.offered && app.isPlaying()) {
      // it started playing while offered: the offer steps aside and comes back when the music stops
      st.offered = false;
      if (app.el.banner.classList.contains('update')) app.banner(null);
    }
  };
  reg.addEventListener('updatefound', () => {
    const w = reg.installing;
    if (w) w.addEventListener('statechange', () => { if (w.state === 'installed') consider(); });
  });
  app.on((type) => { if (type === 'stop' || type === 'program' || type === 'eval') consider(); });
  consider();
  // an app left open for days still hears of a new version; never while it plays
  setInterval(() => { if (!app.isPlaying()) reg.update().catch(() => {}); }, HOUR);
}
