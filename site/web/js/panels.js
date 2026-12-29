// The panels: a drawer for generate (the seeded generator, js/generate.js), the MCP panel and sign-in, and small popovers for share, open and export.
// Built with DOM calls (no inline handlers, no innerHTML of anything from the server). Loaded when first asked for.

import { h, shortCid, accountKind, namesAudio } from './util.js';
import { describeError, ApiError } from './errors.js';
import { qrChoice } from './qr-model.js';
import { SHARE_RIGHTS } from './rights.js';
import { deleteView, emailView, keysView, linkView, mayPublish } from './account.js';
import { signIn, hasWallet, localKeyInfo, resetLocalKey } from './auth.js';
import { prefGet, prefSet, prefRemove } from './prefs.js';
import { generateBody } from './generate.js';
import { libraryBody } from './library.js';
import { localAudioBody } from './local-audio.js';
import { feedbackBody } from './feedback.js';

export class Panels {
  constructor(app) {
    this.app = app;
    this.el = app.el;
    this.current = null;
    this.trigger = null;
    this.abort = null;
    this.tokenView = null; // the node that shows a new MCP token: kept across re-renders, dropped when the panel closes
    app.on((type) => {
      if (this.current === 'mcp' && (type === 'session' || type === 'user')) this.render();
      if (this.current === 'phone' && type === 'user') { this.phoneStop(); this.render(); }
      if (this.current === 'user' && type === 'user') this.render();
      // the library changed (a mark, a removal, a sync): the list follows, without taking the focus
      if (this.current === 'marks' && (type === 'library' || type === 'user')) this.quietRender();
      if (this.current === 'audio' && (type === 'local-audio' || type === 'program')) this.quietRender();
      if (this.current === 'marks' && type === 'library-status') this.libraryStatus();
      // a new program under the generate panel (the landing's genre picker, Another one): its genre follows (generate.js)
      if (this.current === 'generate' && type === 'program' && this.genFollow) this.genFollow();
    });
  }

  show(which) {
    const tb = { generate: 'btn-generate', mcp: 'btn-mcp', phone: 'btn-phone', beta: 'btn-beta', feedback: 'btn-feedback', marks: 'btn-marks', audio: 'btn-audio', user: 'btn-user', share: 'btn-share', open: 'btn-open', export: 'btn-export' }[which];
    if (this.current === which) return this.close();
    this.close();
    this.current = which;
    this.trigger = this.el[tb];
    this.trigger.setAttribute('aria-expanded', 'true');
    this.app.syncModes();
    this.render();
    // opening the library pulls what the account has (the phone's marks) and sends what is new here
    if (which === 'marks') this.app.library.sync().catch(() => {});
  }

  /** Re-render without moving the focus (the library changed under an open panel). */
  quietRender() {
    const was = this._noFocus;
    this._noFocus = true;
    try { this.render(); } finally { this._noFocus = was; }
  }

  /** Only the library's status line (a sync started or ended). */
  libraryStatus() {
    const n = this.el['drawer-body'].querySelector('.lib-status');
    if (n) n.textContent = this.app.library.statusLine();
  }

  close() {
    if (this.abort) this.abort.abort();
    this.phoneStop();
    this.wipeToken();
    // the focus is in the panel (or nowhere) when it closes: it goes back to the button that opened it
    const ae = document.activeElement;
    const inPanel = !ae || ae === document.body || this.el.drawer.contains(ae) || !!(this.app.pop && this.app.pop.contains(ae));
    this.el.drawer.hidden = true;
    this.popClose();
    this.moreOpen = null; // the next panel opens with its Details closed
    for (const b of ['btn-generate', 'btn-mcp', 'btn-phone', 'btn-beta', 'btn-feedback', 'btn-marks', 'btn-audio', 'btn-user', 'btn-share', 'btn-open', 'btn-export']) this.el[b].setAttribute('aria-expanded', 'false');
    const was = this.trigger;
    this.current = null;
    this.trigger = null;
    // a button inside the closed narrow-screen menu cannot take the focus: the menu's button does
    if (was && inPanel) (was.getClientRects().length ? was : this.el['btn-menu'] || was).focus();
  }

  popClose() {
    if (this.app.pop) { this.app.pop.remove(); this.app.pop = null; }
  }

  /** A token is shown once and kept nowhere: when the panel closes or the user signs out it leaves the page's DOM. */
  wipeToken() {
    if (this.tokenView) this.tokenView.remove();
    this.tokenView = null;
  }

  render() {
    const w = this.current;
    if (!w) return;
    if (w === 'share') return this.share();
    if (w === 'export') return this.exportPanel();
    if (w === 'open') return this.open();
    const body = this.el['drawer-body'];
    const title = { generate: 'Generate', mcp: 'MCP', phone: 'Mobile', beta: 'Android beta', feedback: 'Feedback', marks: 'Drafts and marks', audio: 'Your audio', user: this.app.user ? 'Account' : 'Sign in' }[w];
    this.el['drawer-title'].textContent = title;
    body.replaceChildren(...(w === 'generate' ? generateBody(this) : w === 'mcp' ? this.mcpBody() : w === 'phone' ? this.phoneBody() : w === 'beta' ? this.betaBody() : w === 'feedback' ? feedbackBody(this) : w === 'marks' ? libraryBody(this) : w === 'audio' ? localAudioBody(this) : this.userBody()));
    this.el.drawer.hidden = false;
    this.popClose();
    const first = body.querySelector('textarea:not(:disabled), input:not(:disabled), select:not(:disabled), button:not(:disabled)'); // a disabled control cannot take the focus
    if (first && !this._noFocus) first.focus({ preventScroll: true });
  }

  // ---- sign-in ------------------------------------------------------------------------------------------------------

  /** The hosts a sign-in challenge may name: this page's, and the server's public URL's. */
  signInHosts() {
    const hosts = [location.host];
    try { hosts.push(new URL(this.app.info.public_url).host); } catch { /* no public url */ }
    return hosts;
  }

  userBody() {
    const app = this.app;
    const u = app.user;
    const out = [];
    const status = h('div', { role: 'status' });
    if (u) {
      out.push(h('p', { class: 'note' }, `Signed in with ${accountKind(u)}. This key:`));
      out.push(h('pre', { class: 'acct-key', title: u.id }, u.id));
      out.push(h('p', { class: 'note' }, 'You can create MCP tokens and let an assistant drive this page.'));
      out.push(h('button', { type: 'button', class: 'tb', onclick: async () => { try { await app.api.logout(); } catch (e) { app.showError(e); } this.wipeToken(); app.user = null; app.mail = null; app.updateUser(); this.render(); } }, 'Sign out'));
      out.push(h('h3', {}, 'Email'), emailView(app.api, { state: app.mail, onState: (m) => { app.mail = m; app.emit('user'); } }));
      const gone = () => { this.wipeToken(); app.user = null; app.mail = null; app.updateUser(); this.render(); };
      out.push(h('h3', {}, 'Keys'), keysView(app.api, { onSignedOut: gone }));
      out.push(deleteView(app.api, { onDeleted: () => { gone(); app.toast('The account is deleted.', 'ok'); } }));
      out.push(this.legalLinks());
      return out;
    }
    out.push(h('p', { class: 'note' }, 'Anyone can read, play, share and open programs without an account. Signing in keeps your drafts and links with you, and connects your phone to this page. There is no password: a wallet or a key made in this browser is enough. Storing a program at a public address also needs a confirmed email address.'));
    const doSign = async (kind) => {
      status.replaceChildren();
      try {
        app.user = await signIn(app.api, kind, { hosts: this.signInHosts() });
        await app.loadMail();
        app.updateUser();
        this.render();
      } catch (e) {
        const d = describeError(e);
        status.replaceChildren(h('div', { class: 'err' }, d.title));
      }
    };
    const wallet = h('button', { type: 'button', class: 'tb primary', disabled: !hasWallet(), onclick: () => doSign('eth') }, 'Sign in with a wallet');
    out.push(wallet);
    if (!hasWallet()) out.push(h('p', { class: 'note' }, 'No wallet extension was found in this browser (an eth wallet such as MetaMask provides window.ethereum).'));
    out.push(h('button', { type: 'button', class: 'tb', onclick: () => doSign('ed25519') }, localKeyInfo() ? 'Sign in with this browser\'s key' : 'Make a browser key and sign in'));
    out.push(h('p', { class: 'note' }, 'A browser key is made here and stays in this browser. It works on this site only, and clearing site data loses it.'));
    const k = localKeyInfo();
    if (k) {
      out.push(h('p', { class: 'note' }, 'This browser\'s key: ', h('code', {}, `${k.slice(0, 10)}…${k.slice(-6)}`)));
      out.push(h('button', { type: 'button', class: 'tb tb-sm', onclick: async () => { await resetLocalKey(); this.render(); } }, 'Forget this key'));
    }
    out.push(status);
    out.push(this.legalLinks());
    return out;
  }

  /** The privacy policy, the delete-account page and the source (code MIT, programs CC0): plain links, reachable without signing in. */
  legalLinks() {
    return h('p', { class: 'note legal' }, h('a', { href: '/privacy', class: 'link' }, 'Privacy policy'), h('a', { href: '/delete-account', class: 'link' }, 'Delete your account and data'), h('a', { href: 'https://github.com/stackdump/beatscript', class: 'link', target: '_blank', rel: 'noopener' }, 'Source (code MIT, programs CC0)'));
  }

  // ---- MCP ------------------------------------------------------------------------------------------------------------------

  /**
   * A `details` toggle, "Details", closed when a panel first opens: what a newcomer does not need (CIDs, session ids, key
   * fingerprints, the other formats). `key` names it so a panel re-rendered under it (a reconnect, a sign-in) keeps it as it was
   * left until the panel closes.
   */
  more(key, ...kids) {
    const d = h('details', { class: 'more' }, h('summary', {}, 'Details'), h('div', { class: 'more-body' }, ...kids));
    if (key) {
      d.open = !!(this.moreOpen && this.moreOpen[key]);
      d.addEventListener('toggle', () => { (this.moreOpen = this.moreOpen || {})[key] = d.open; });
    }
    return d;
  }

  mcpBody() {
    const app = this.app;
    const out = [];
    const sid = app.session && app.session.id;
    const origin = (app.info && app.info.public_url) || location.origin;
    // first the plain way in (Connect to Claude); the token, the connections and this tab's session id after it
    out.push(h('p', { class: 'note' }, 'An assistant (Claude Code, for one) can use this site over MCP: write, check and format programs, and drive this very page so you can listen while it works.'));
    out.push(this.connectClaudeView());
    const result = h('div', { role: 'status' });
    if (this.tokenView && app.user) result.append(this.tokenView); // a token already shown stays until the panel is closed
    const make = h('button', { type: 'button', class: 'tb primary', disabled: !app.user, onclick: async () => {
      make.disabled = true;
      try {
        const r = await app.api.createToken();
        const cmd = `claude mcp add --transport http beatscript ${origin.replace(/\/$/, '')}/mcp --header "Authorization: Bearer ${r.token}"`;
        this.tokenView = h('div', { class: 'okbox' }, h('b', {}, 'Your token (shown once):'),
          h('div', { class: 'tokrow' }, h('pre', { class: 'tok' }, r.token), h('button', { type: 'button', class: 'tb tb-sm', 'aria-label': 'Copy the token', onclick: () => this.copy(r.token) }, 'Copy')),
          h('div', { class: 'note' }, 'Add it to Claude Code:'), h('pre', {}, cmd),
          h('button', { type: 'button', class: 'tb tb-sm', onclick: () => this.copy(cmd) }, 'Copy the command'),
          h('p', { class: 'note warn' }, 'It is not stored and cannot be shown again. Make another if you lose it. It leaves this page when you close this panel.'));
        result.replaceChildren(this.tokenView);
      } catch (e) {
        const d = describeError(e);
        result.replaceChildren(h('div', { class: 'err' }, d.title));
      } finally { make.disabled = !app.user; }
    } }, 'Create an MCP token');
    out.push(make);
    if (!app.user) out.push(h('p', { class: 'note warn' }, 'Sign in to make a token (the write tools, eval, load and queue, need one).'), h('button', { type: 'button', class: 'tb', onclick: () => app.panel('user') }, 'Sign in'));
    else out.push(h('button', { type: 'button', class: 'tb tb-sm', onclick: async () => { try { await app.api.revokeTokens(); this.wipeToken(); app.toast('All your MCP tokens and app connections are revoked.', 'ok'); if (this.reloadConnections) this.reloadConnections(); } catch (e) { app.showError(e); } } }, 'Revoke all my tokens'));
    out.push(result);
    out.push(h('p', { class: 'note' }, 'Or connect without a token: claude.ai and Claude Code sign in by OAuth. Add ', h('code', {}, `${origin.replace(/\/$/, '')}/mcp`), ' as a connector (or ', h('code', {}, `claude mcp add --transport http beatscript ${origin.replace(/\/$/, '')}/mcp`), ') and approve it here when asked.'));
    if (app.user) out.push(this.connectionsView());
    out.push(h('p', { class: 'note' }, 'Read-only tools (check, fmt, share, open, instruments, list_examples) need no token. Docs for assistants: ', h('a', { href: '/llms.txt', class: 'link' }, '/llms.txt'), '.'));
    out.push(this.more('mcp', h('div', { class: 'note' }, 'This page\'s session id'), h('pre', { id: 'mcp-sid' }, sid || (app.session && app.session.error) || 'connecting…'),
      h('p', { class: 'note' }, app.session && app.session.connected ? 'Connected: tools that target a session can reach this tab.' : 'Not connected yet.')));
    return out;
  }

  /** claude.ai's install link for an unlisted connector: opens "Add custom connector" prefilled with this site's /mcp. */
  connectClaudeUrl() {
    const mcp = `${location.origin.replace(/\/$/, '')}/mcp`;
    return `https://claude.ai/customize/connectors?modal=add-custom-connector&connectorName=BeatScript&connectorUrl=${encodeURIComponent(mcp)}`;
  }

  connectClaudeView() {
    const signedIn = !!this.app.user;
    return h('div', { class: 'connect-claude' },
      h('a', { class: 'tb primary', id: 'connect-claude', href: this.connectClaudeUrl(), target: '_blank', rel: 'noopener' }, 'Connect to Claude'),
      h('p', { class: 'note' }, signedIn
        ? 'After Add, approve the sign-in in this tab: the BeatScript account signed in here is the one Claude drives.'
        : h('span', { class: 'warn' }, 'This tab is not signed in. Sign in first, then connect: Claude drives the account this tab is signed in to, and a different one fails with no_session.')));
  }

  /** The signed-in account's OAuth connections (each with Disconnect) and pasted tokens (when each was made). */
  connectionsView() {
    const app = this.app;
    const box = h('div', { class: 'connections' }, h('div', { class: 'note' }, 'Loading connections…'));
    const when = (t) => { try { return new Date(typeof t === 'number' ? t * 1000 : t).toLocaleString(); } catch { return String(t); } };
    const load = async () => {
      try {
        const r = await app.api.connections();
        const rows = [];
        rows.push(h('div', { class: 'note' }, (r.clients || []).length ? 'Connected apps:' : 'No apps connected by OAuth.'));
        for (const c of r.clients || []) {
          rows.push(h('div', { class: 'conn' }, h('b', {}, c.client_name), ' ', h('span', { class: 'note' }, `→ ${c.redirect_uri} · since ${when(c.created)} · last used ${when(c.last_used)}`), ' ',
            h('button', { type: 'button', class: 'tb tb-sm', onclick: async () => { try { await app.api.disconnect(c.id); app.toast(`${c.client_name} is disconnected.`, 'ok'); load(); } catch (e) { app.showError(e); } } }, 'Disconnect')));
        }
        const toks = r.tokens || [];
        rows.push(h('div', { class: 'note' }, toks.length ? `Pasted tokens: ${toks.length} (made ${toks.map((t) => when(t.created)).join(', ')}).` : 'No pasted tokens.'));
        box.replaceChildren(...rows);
      } catch (e) {
        box.replaceChildren(h('div', { class: 'note' }, 'Connections are not available on this server.'));
      }
    };
    load();
    this.reloadConnections = load;
    return box;
  }

  // ---- phone: pair the BeatScript Android app by a QR code (site/PAIRING.md) ----------------------------------------------------------

  phoneStop() {
    clearTimeout(this.phoneTimer);
    clearTimeout(this.phoneListTimer);
    this.phoneTimer = this.phoneListTimer = null;
    this.phoneOffer = null;
  }

  /** The Android beta sign-up: an email (the Google account on the phone), an optional name and a consent tick; once the owner
   *  has added the address the same form shows the Google Play link. Nothing here needs a sign-in. */
  betaBody() {
    const app = this.app;
    const remembered = () => prefGet('betaEmail') || '';
    const remember = (v) => (v ? prefSet('betaEmail', v) : prefRemove('betaEmail'));
    const out = [h('p', { class: 'note' }, 'BeatScript for Android is in beta. Give the Google account email you use on your Android phone and you will be added to the beta; this page then shows the link to join on Google Play.')];
    const status = h('div', { role: 'status', class: 'note' });
    const email = h('input', { type: 'email', autocomplete: 'email', placeholder: 'you@gmail.com', 'aria-label': 'Google account email', maxlength: '254', value: remembered() });
    const name = h('input', { type: 'text', autocomplete: 'name', placeholder: 'name (optional)', 'aria-label': 'Name (optional)', maxlength: '80' });
    const consent = h('input', { type: 'checkbox', id: 'beta-consent' });
    const say = (t) => status.replaceChildren(t);
    const fail = (e) => say(e && e.message ? e.message : 'That did not work; try again.');
    const link = (url) => status.replaceChildren('You are in. ', h('a', { href: url, class: 'link', target: '_blank', rel: 'noopener' }, 'Join the Android beta on Google Play →'));
    const check = async (quiet) => {
      const v = email.value.trim();
      if (!v) return;
      try {
        const r = await app.api.betaStatus(v);
        if (r && r.added && r.url) link(r.url);
        else if (!quiet) say('Not added yet. You will see the link here once you are; come back to this page.');
      } catch (e) { if (!quiet) fail(e); }
    };
    const join = h('button', { type: 'button', class: 'tb primary', onclick: async () => {
      if (!email.value.trim()) return say('Give your email address.');
      if (!consent.checked) return say('Tick the box to join.');
      try {
        const r = await app.api.betaSignup({ email: email.value.trim(), name: name.value.trim(), consent: true });
        remember(email.value.trim().toLowerCase());
        say((r && r.message) || 'Thanks, you are on the list.');
        check(true);
      } catch (e) { fail(e); }
    } }, 'Join the beta');
    const status_ = h('button', { type: 'button', class: 'tb', onclick: () => check(false) }, 'Check my status');
    const remove = h('button', { type: 'button', class: 'tb', onclick: async () => {
      if (!email.value.trim()) return say('Give the email address to remove.');
      try { const r = await app.api.betaRemove(email.value.trim()); remember(''); say((r && r.message) || 'Removed.'); } catch (e) { fail(e); }
    } }, 'Remove me');
    out.push(h('label', {}, 'Email ', email), h('label', {}, 'Name ', name),
      h('label', { class: 'note' }, consent, ' Add me to the BeatScript Android beta. My email is used only for this and can be removed any time.'),
      join, status_, remove, status,
      h('p', { class: 'note' }, h('a', { href: '/privacy#android-beta', class: 'link', target: '_blank', rel: 'noopener' }, 'Privacy: what is kept')));
    if (email.value) check(true);
    return out;
  }

  phoneBody() {
    const app = this.app;
    const out = [];
    // first what it is for and the one action (Connect your phone, which shows its code); how pairing works, the booth's link and
    // the keys' fingerprints are under Details
    out.push(h('p', { class: 'note' }, 'Play tracks from this page on an Android phone, in the BeatScript app.'));
    if (app.info && app.info.android_beta) out.push(h('p', { class: 'note pair-beta' }, 'BeatScript for Android is in beta. ', h('button', { type: 'button', class: 'link', onclick: () => app.panel('beta') }, 'Join the Android beta →')));
    if (!app.user) {
      out.push(h('p', { class: 'note warn' }, 'Sign in first: the phone connects to the account signed in here.'), h('button', { type: 'button', class: 'tb primary', onclick: () => app.panel('user') }, 'Sign in'));
      out.push(this.more('phone', h('p', { class: 'note' }, 'A phone is paired to your identity: a wallet, or this browser\'s key.')));
      return out;
    }
    const qrBox = h('div', { class: 'pair-qr', role: 'status' });
    const list = h('div', { class: 'pair-devices' });
    const fps = h('div', { class: 'pair-fps' });
    const booth = h('div', { class: 'stack pair-booth' });
    const show = h('button', { type: 'button', class: 'tb primary', id: 'pair-show', onclick: () => this.phoneOfferNew(qrBox, list, fps, booth, link) }, 'Connect your phone');
    // the app has no account of its own: paired, it acts as this one. A key in the phone's browser is another account until it is
    // linked, so a pairing goes on to that (account.js linkView: both sides agree, as in the Account panel)
    const linked = h('div', { role: 'status' });
    const link = linkView(app.api, { status: linked, label: 'Link the phone\'s browser key', stop: 'Skip', how: 'Now scan this code with the phone\'s camera, not in the app. It opens the phone\'s browser: sign in there with its key, agree, then come back here to approve it.' });
    this.phoneKeys(link);
    out.push(show, qrBox);
    out.push(h('h3', {}, 'Your phones'), list);
    out.push(h('h3', {}, 'The key in your phone\'s browser'), h('p', { class: 'note' }, 'The app uses this account once it is connected. If you also sign in to this site in the phone\'s browser, link that key: the two accounts become one, and you have a second key if you lose this one.'), link.node, linked);
    out.push(this.more('phone',
      h('p', { class: 'note' }, 'In the app open the menu, then beatscript.app › Scan to connect (or scan it with the phone\'s camera, which opens the app). Then this page, and an assistant over MCP, can send programs to the phone and play them there.'),
      h('p', { class: 'note' }, 'The code works once and for two minutes. It carries no lasting secret: the phone makes its own key, and only its public half is kept here. Unpair here or on the phone at any time.'),
      booth, fps));
    this.phoneList(list, fps);
    return out;
  }

  /** What the link part of the panel starts from: whether the account has room for a key, and an approval that waits. */
  async phoneKeys(link) {
    try {
      const [m, l] = await Promise.all([this.app.api.keys(), this.app.api.linkState()]);
      link.setKeys(m);
      link.resume(l);
    } catch { /* the button stays, and says what is wrong when it is pressed */ }
  }

  /** Show a pairing code: its QR in `qrBox`, the same link for a booth in `booth` (under Details) while it lasts. */
  async phoneOfferNew(qrBox, list, fps, booth, link) {
    this.phoneStop();
    try {
      const o = await this.app.api.pairNew();
      this.phoneOffer = o;
      const left = h('span', {});
      // a booth (the desktop DJ app) has no camera: it pastes the same link (site/PAIRING.md "The booth")
      const linkRow = h('div', { class: 'linkrow' }, h('input', { type: 'text', readonly: true, value: o.url, 'aria-label': 'Pairing link', onfocus: (e) => e.target.select() }), h('button', { type: 'button', class: 'tb tb-sm', onclick: () => this.copy(o.url) }, 'Copy'));
      qrBox.replaceChildren(h('img', { src: o.qr, alt: 'Pairing QR code', width: '240', height: '240', class: 'qr' }),
        h('p', { class: 'note' }, 'In the BeatScript app open the menu, then beatscript.app › Scan to connect, and point the phone at this code. The phone\'s camera works too.'),
        h('p', { class: 'note' }, 'Waiting for the phone… ', left));
      if (booth) booth.replaceChildren(h('div', { class: 'note' }, 'Pairing a booth? Paste this link into the DJ app:'), linkRow);
      const ends = Date.now() + o.expires_in * 1000;
      const tick = async () => {
        if (this.phoneOffer !== o || this.current !== 'phone') return;
        const s = Math.max(0, Math.round((ends - Date.now()) / 1000));
        left.textContent = `(${s} s)`;
        let st = null;
        try { st = await this.app.api.pairState(o.pair_id); } catch { /* keep trying until it expires */ }
        if (st && st.state === 'paired') {
          const d = st.device || {};
          // its key fingerprint (the phone shows the same) is under Details, with the other phones'
          qrBox.replaceChildren(h('div', { class: 'okbox' }, h('b', {}, `Connected: ${d.name || (d.kind === 'booth' ? 'a booth' : 'a phone')}`)));
          if (booth) booth.replaceChildren();
          this.phoneOffer = null;
          this.phoneList(list, fps);
          if (link && d.kind !== 'booth') { await link.start(); link.node.scrollIntoView({ block: 'nearest' }); }
          return;
        }
        if ((st && st.state !== 'waiting') || s === 0) {
          const why = st && st.state === 'used' ? 'That code was used up.' : 'That code expired.';
          qrBox.replaceChildren(h('p', { class: 'note warn' }, `${why} Press Connect your phone for a new one.`));
          if (booth) booth.replaceChildren();
          this.phoneOffer = null;
          return;
        }
        this.phoneTimer = setTimeout(tick, 1000);
      };
      tick();
    } catch (e) {
      qrBox.replaceChildren(h('div', { class: 'err' }, describeError(e).title));
    }
  }

  /** The paired phones, each with Play this on the phone, Stop and Unpair; their key fingerprints go to `fps` (under Details). */
  async phoneList(list, fps) {
    const app = this.app;
    clearTimeout(this.phoneListTimer);
    // while the panel is open the list follows the phones' connection state
    this.phoneListTimer = setTimeout(() => { if (this.current === 'phone' && list.isConnected) this.phoneList(list, fps); }, 4000);
    let r;
    try { r = await app.api.devices(); } catch (e) { list.replaceChildren(h('div', { class: 'err' }, describeError(e).title)); return; }
    const ds = (r && r.devices) || [];
    const fpsSay = (rows) => { if (fps) fps.replaceChildren(...rows); };
    if (!ds.length) { list.replaceChildren(h('p', { class: 'note' }, 'None yet.')); fpsSay([]); return; }
    fpsSay([h('div', { class: 'note' }, 'Key fingerprints (each phone shows its own):'), ...ds.map((d) => h('div', { class: 'note' }, `${d.name} `, h('code', { title: 'key fingerprint' }, d.fingerprint)))]);
    list.replaceChildren(...ds.map((d) => {
      const st = d.state || {};
      const line = d.connected ? (st.playing ? `connected, playing${st.section ? ` (${st.section}, bar ${st.bar})` : ''}` : 'connected') : `not connected${d.last_seen ? ` (last seen ${d.last_seen})` : ''}`;
      const push = async (type) => {
        try {
          // a program that names a file of this device: the phone does not have it, and the file's hash is not sent anywhere
          if (type !== 'stop' && namesAudio(app.editor.text)) { app.toast('This program plays audio from this browser, which is never sent, so it cannot play on the phone.', 'warn'); return; }
          const body = type === 'stop' ? { type } : { type: 'eval', text: app.editor.text, play: true };
          await app.api.pushDevice(d.id, body);
          app.toast(type === 'stop' ? `Stopped ${d.name}.` : `Sent to ${d.name}.`, 'ok');
        } catch (e) { app.showError(e); }
        this.phoneList(list, fps);
      };
      return h('div', { class: 'pair-device' },
        h('div', {}, h('b', {}, d.name)),
        h('div', { class: 'note' }, line),
        h('button', { type: 'button', class: 'tb tb-sm primary', disabled: !d.connected, onclick: () => push('eval') }, 'Play this on the phone'),
        h('button', { type: 'button', class: 'tb tb-sm', disabled: !d.connected, onclick: () => push('stop') }, 'Stop'),
        h('button', { type: 'button', class: 'tb tb-sm', onclick: async () => { try { await app.api.unpairDevice(d.id); app.toast(`Unpaired ${d.name}.`, 'ok'); } catch (e) { app.showError(e); } this.phoneList(list, fps); } }, 'Unpair'));
    }));
  }

  // ---- share + open popovers -----------------------------------------------------------------------------------------------------

  pop(title, ...kids) {
    this.popClose();
    this.el.drawer.hidden = true;
    const box = h('div', { class: 'pop', role: 'dialog', 'aria-label': title }, h('h3', {}, title), ...kids);
    this.app.pop = box;
    document.getElementById('app').append(box);
    return box;
  }

  async copy(text) {
    try {
      await navigator.clipboard.writeText(text);
      this.app.toast('Copied.', 'ok');
      return true;
    } catch {
      this.app.toast('Could not copy automatically; select the text and copy it.', 'warn');
      return false;
    }
  }

  /** Export (for a DAW): the MIDI file at once, the stems when the server has made them (it answers 202 till then). */
  exportPanel() {
    const app = this.app;
    const text = app.editor.text;
    const report = app.runCheckNow();
    const refuse = (msg) => {
      app.toast(msg, 'warn');
      this.current = null;
      this.trigger && this.trigger.setAttribute('aria-expanded', 'false');
    };
    if (app.isPrivate(text, report)) return refuse('This program is private (restricted sounds, assets or #! visibility: private): the server does not render it, so there is nothing to export.');
    if (!report || !report.ok) return refuse('Fix the errors before exporting: the export is the render of a program that checks.');
    const status = h('div', { class: 'note', role: 'status' }, '');
    const ac = new AbortController();
    this.abort = ac;
    const save = (url) => {
      // the server answers with Content-Disposition: attachment, so the page stays where it is
      const a = h('a', { href: url, download: '' });
      document.body.append(a);
      a.click();
      a.remove();
    };
    // the stems as they come: what the server is making names its file as the zip will (.wav or .opus)
    const ext = (format) => (format.endsWith('-opus') ? 'opus' : 'wav');
    const ready = h('div', { class: 'btnrow' });
    const go = async (format, btn) => {
      btns.forEach((b) => { b.disabled = true; });
      ready.replaceChildren();
      try {
        await app.ensureStored(report, text);
        const url = app.api.exportUrl(report.cid, format);
        if (format === 'midi') {
          status.textContent = 'Downloading the MIDI file…';
          save(url);
          status.textContent = 'The MIDI file: a track per part, drums on channel 10, the tempo map, the key and a marker per section.';
          return;
        }
        const dry = format.startsWith('stems-dry');
        let fails = 0;
        for (;;) {
          if (ac.signal.aborted) return;
          const one = new AbortController();
          ac.signal.addEventListener('abort', () => one.abort(), { once: true });
          let res;
          try {
            res = await fetch(url, { signal: one.signal });
          } catch (e) {
            if (ac.signal.aborted) return;
            res = null; // the network dropped a poll: ask again, as for a 5xx
          }
          const wait = (s) => new Promise((r) => setTimeout(r, s * 1000));
          if (res && res.status === 202) {
            fails = 0;
            const j = await res.json().catch(() => ({}));
            status.textContent = `Making the stems on the server: ${j.file || `master.${ext(format)}`}${j.done ? ` (${j.done} done)` : ''}…`;
            await wait(Math.max(1, Math.min(10, Number(res.headers.get('Retry-After')) || 3)));
            continue;
          }
          // the job's own failure is a JSON error (a 500 with a code): that is the answer, not a reason to ask again
          const jobErr = res && res.status === 500 && (res.headers.get('Content-Type') || '').includes('json');
          if (!res || (res.status >= 500 && !jobErr)) {
            // a 502/503 while the server restarts or is busy is not the end of the job: wait and ask again, a few times
            if (++fails > 6) throw new ApiError({ code: 'render_failed', message: res ? `the server answered ${res.status} several times; try again in a minute` : 'the server did not answer; try again in a minute' });
            status.textContent = `The server answered ${res ? res.status : 'nothing'}; asking again…`;
            one.abort();
            await wait(Math.min(10, 2 * fails));
            continue;
          }
          if (!res.ok) {
            const j = await res.json().catch(() => null);
            throw new ApiError({ code: (j && j.code) || 'render_failed', message: (j && (j.message || j.error)) || `the server answered ${res.status}` });
          }
          one.abort(); // the zip is ready: the browser downloads it itself instead of this page reading it
          status.textContent = dry
            ? 'Dry stems ready: a file per part before its deck and the master, the master as it plays, the .mid and manifest.json (with every move the parts leave out).'
            : 'Stems ready: a file per part and per deck, the master, the .mid and manifest.json.';
          ready.replaceChildren(h('a', { href: url, download: '', class: 'tb' }, `Download the ${dry ? 'dry ' : ''}stems (.zip)`));
          save(url);
          return;
        }
      } catch (e) {
        if (ac.signal.aborted) return;
        status.textContent = '';
        app.showError(e);
      } finally {
        btns.forEach((b) => { b.disabled = false; });
        btn.focus({ preventScroll: true });
      }
    };
    const btn = (label, format, title) => {
      const b = h('button', { type: 'button', class: 'tb', title, onclick: () => go(format, b) }, label);
      return b;
    };
    // in front: the notes (MIDI) and the stems as WAV; the Opus and dry forms, and what the render keeps, under Details
    const btns = [
      btn('Download MIDI', 'midi', 'A Standard MIDI File of the notes the render plays'),
      btn('Download stems', 'stems', 'A zip: a 32-bit float WAV per part and per deck that add up to the master'),
      btn('Stems (Opus)', 'stems-opus', 'The same zip with smaller Ogg Opus stems'),
      btn('Dry stems (WAV)', 'stems-dry', 'A zip: each part before its deck and the master, and every move it leaves out in manifest.json'),
      btn('Dry stems (Opus)', 'stems-dry-opus', 'The same dry zip with smaller Ogg Opus stems'),
    ];
    btns[0].classList.add('primary');
    const box = this.pop('Export',
      h('p', { class: 'note' }, 'Take this track into another music app. MIDI is the notes, a track per part; stems are an audio file per part, ready to mix. Stems take a minute or two for a long song. The track is saved publicly (CC0) to make the files.'),
      h('div', { class: 'btnrow' }, btns[0], btns[1]),
      status,
      ready,
      this.more(null,
        h('p', { class: 'note' }, 'The server renders this program and keeps it publicly under its CID (CC0-1.0 unless you shared it with other rights). The notes are the ones the render plays; each stem is its part as it sits in the mix, and the stems add up to the master.'),
        h('p', { class: 'note' }, 'Dry stems: each part as its voices make it, with no level, filter, EQ, sends or master effects, so you mix it in the DAW; manifest.json lists every move left out, with bar times.'),
        h('div', { class: 'btnrow wrap' }, btns[2], btns[3], btns[4])),
      h('div', { class: 'btnrow' }, h('button', { type: 'button', class: 'tb', onclick: () => this.close() }, 'Close')));
    box.querySelector('button').focus({ preventScroll: true });
  }

  share() {
    const app = this.app;
    const text = app.editor.text;
    const report = app.runCheckNow();
    if (app.isPrivate(text, report)) {
      // a link carries the program's text, and its social form is carded by the server: a private program makes none
      app.toast('This program is private (restricted sounds, assets or #! visibility: private), so there is no share link for it. Remove what makes it private to share it.', 'warn');
      this.current = null;
      this.trigger && this.trigger.setAttribute('aria-expanded', 'false');
      return;
    }
    if (!report || !report.ok) {
      app.toast('Fix the errors before sharing: a link carries a program that checks.', 'warn');
      this.current = null;
      this.trigger && this.trigger.setAttribute('aria-expanded', 'false');
      return;
    }
    const origin = (app.info && app.info.public_url) || location.origin;
    const build = (withNotes) => {
      const r = app.beatscript.share(text, null, !!withNotes, origin);
      if (!r.ok) throw new ApiError({ code: 'bad_request', message: r.error || 'the program could not be shared' });
      return r;
    };
    const notes = h('input', { type: 'checkbox', id: 'sh-notes' });
    const rows = h('div', { class: 'stack' });
    const paint = () => {
      let r;
      try { r = build(notes.checked); } catch (e) { rows.replaceChildren(h('div', { class: 'err' }, describeError(e).title)); return; }
      const row = (label, url, extra) => h('div', {}, h('div', { class: 'note' }, label, extra ? ` · ${extra}` : ''), h('div', { class: 'linkrow' }, h('input', { type: 'text', readonly: true, value: url, 'aria-label': label, onfocus: (e) => e.target.select() }), h('button', { type: 'button', class: 'tb tb-sm', onclick: () => this.copy(url) }, 'Copy')));
      rows.replaceChildren(
        // (a card is drawn only for a program the site stores: its link for posts comes with the short link below)
        row('Self-sealing link', r.url, `${r.chars} characters`));
      const frag = r.url.split('#')[1];
      if (frag) history.replaceState(null, '', `#${frag}`);
      this.lastShare = r;
    };
    paint();
    notes.addEventListener('change', paint);
    // The CID-only form: the program is kept on this server under its CID (rights: CC0-1.0), so the link is short. Signed-in only.
    const shortBox = h('div', { class: 'stack' });
    // The QR code: the app's link (`/p#CID.packed`, no notes), else the short link, else a note. Drawn by POST /api/qr.
    const qrBox = h('div', { class: 'qrbox' });
    let shortStored = false;
    let qrSeq = 0;
    const paintQR = async () => {
      const seq = ++qrSeq;
      let rep;
      try { rep = build(false); } catch { qrBox.replaceChildren(); return; }
      const c = qrChoice({ report: rep, origin, signedIn: !!app.user, shortStored: shortStored && this.lastShare && this.lastShare.cid === rep.cid });
      if (!c.link) {
        // too long for a code: the short link that fits is offered here, not only under Details
        const mk = c.kind === 'short-pending' && shortBox.querySelector('button');
        // (replaceChildren writes a null child as the text "null": only the nodes there are)
        qrBox.replaceChildren(...[h('div', { class: 'note' }, c.message), mk ? h('button', { type: 'button', class: 'tb tb-sm', onclick: () => mk.click() }, 'Make a short link') : null].filter(Boolean));
        return;
      }
      qrBox.replaceChildren(h('div', { class: 'note' }, 'Drawing the QR code…'));
      try {
        const q = await app.api.qr(c.link);
        if (seq !== qrSeq) return;
        // whole pixels per module, at least 3 (a camera needs it), up to 8 for a small code; the quiet zone is 4 modules a side
        const side = (q.modules + 8) * Math.max(3, Math.min(8, Math.floor(300 / (q.modules + 8))));
        qrBox.replaceChildren(
          h('img', { class: 'qrimg', src: q.qr, width: side, height: side, alt: `QR code for the link to this program (${c.chars} characters). Scan it with a phone camera to open the program in BeatScript.` }),
          h('div', { class: 'note' }, c.message));
      } catch (e) {
        if (seq === qrSeq) qrBox.replaceChildren(h('div', { class: 'note' }, `No QR code: ${describeError(e).title}. Copy link still works.`));
      }
    };
    // The family tree of a program the server keeps: how many forks it has, where it came from, a link to /p/<CID>/tree.
    const treeBox = h('div', { class: 'stack' });
    const paintTree = async (cid) => {
      if (!cid) { treeBox.replaceChildren(); return; }
      let t;
      try { t = await app.api.lineage(cid); } catch { treeBox.replaceChildren(); return; } // not stored, or not public: nothing to show
      if (!t || t.program !== cid) return;
      const n = t.forkCount | 0;
      const forks = n === 0 ? 'no forks yet' : n === 1 ? '1 fork' : `${n} forks`;
      const from = Array.isArray(t.ancestors) && t.ancestors.length ? ` · forked from ${shortCid(t.ancestors[0])}` : '';
      treeBox.replaceChildren(h('div', { class: 'note' }, h('a', { href: `/p/${cid}/tree`, target: '_blank', rel: 'noopener' }, 'Family tree'), ` · ${forks}${from}`));
    };
    const paintShort = (links) => {
      if (links) { shortStored = true; paintQR(); paintTree(this.lastShare && this.lastShare.cid); }
      const row = (label, url) => h('div', {}, h('div', { class: 'note' }, label), h('div', { class: 'linkrow' }, h('input', { type: 'text', readonly: true, value: url, 'aria-label': label, onfocus: (e) => e.target.select() }), h('button', { type: 'button', class: 'tb tb-sm', onclick: () => this.copy(url) }, 'Copy')));
      if (links) {
        shortBox.replaceChildren(row('Short link (CID only; the page fetches and checks it)', links.short_url), row('Short link for posts (shows a card)', links.short_social_url));
        return;
      }
      if (!app.user) {
        shortBox.replaceChildren(h('div', { class: 'note' }, 'A CID-only short link keeps the program on this server. It needs an account with a confirmed email address.'), h('button', { type: 'button', class: 'tb tb-sm', onclick: () => app.panel('user') }, 'Sign in'));
        return;
      }
      if (app.mail && !mayPublish(app.mail)) {
        const m = app.mail;
        shortBox.replaceChildren(h('div', { class: 'note' }, m.open === false ? 'Short links are closed on this server for now: it cannot send confirmation emails.' : 'A CID-only short link keeps the program on this server, which needs a confirmed email address.'),
          ...(m.open === false ? [] : [h('button', { type: 'button', class: 'tb tb-sm', onclick: () => app.panel('user') }, 'Add or confirm an email')]));
        return;
      }
      const mk = h('button', { type: 'button', class: 'tb tb-sm', onclick: async () => {
        mk.disabled = true;
        try {
          const cur = this.lastShare;
          // what the program imports is kept first: the server checks it against what it keeps
          await app.storeClosure(app.report);
          // the canonical text and the text's `# from:` and lineage lines (same CID), which the server keeps; no other comment is sent
          paintShort(await app.api.putShare(cur.cid, { text: app.storedText({ cid: cur.cid, canonical: cur.canonical }, text) }));
        } catch (e) {
          mk.disabled = false;
          if (e instanceof ApiError && e.code === 'auth_required') { app.user = null; app.updateUser(); paintShort(); return; }
          app.showError(e);
        }
      } }, 'Make short link');
      shortBox.replaceChildren(h('div', { class: 'note' }, 'A CID-only short link keeps the program on this server (public, CC0-1.0) instead of carrying it in the link, with its # from: lines (what it vendored) and its lineage lines (#! root:, #! from:, #! variety:, #! verdict:, #! distribution:) and no other comment. A program not for distribution (nfd or unknown lineage) is refused.'), mk);
    };
    paintShort();
    paintQR();
    if (this.lastShare && (app.stored.has(this.lastShare.cid) || app.examples.some((e) => e.cid === this.lastShare.cid))) paintTree(this.lastShare.cid);
    // in front: Copy link and the QR code, and the line on rights. The links themselves (the self-sealing one and its length, the
    // one for posts), the short link, the family tree and the comments' box are under Details.
    const copyBtn = h('button', { type: 'button', class: 'tb primary', id: 'sh-copy', onclick: () => this.copy(this.lastShare.url) }, 'Copy link');
    const box = this.pop('Share this track', h('p', { class: 'note' }, 'The link opens this track in BeatScript. Send it, or scan the code with a phone.'),
      h('div', { class: 'btnrow' }, copyBtn),
      qrBox,
      // one line on rights, and the page that says the rest (beatscript-serve /authorship): never the whole text here
      h('p', { class: 'note rights' }, SHARE_RIGHTS.text, ' ', h('a', { href: SHARE_RIGHTS.href, class: 'link', target: '_blank', rel: 'noopener' }, SHARE_RIGHTS.link)),
      this.more(null, h('p', { class: 'note' }, 'The link carries the program and its CID; opening it checks that the text hashes to the CID before anything plays. The address bar now holds it too.'),
        rows, shortBox, treeBox, h('label', { class: 'check dim' }, notes, 'also carry my comments (as unverified notes; they are not part of the CID)')),
      h('div', { class: 'btnrow' }, h('button', { type: 'button', class: 'tb', onclick: () => this.close() }, 'Close')));
    // copy at once: the click that opened this is the gesture
    this.copy(this.lastShare.url);
    copyBtn.focus({ preventScroll: true });
  }

  open() {
    const app = this.app;
    const input = h('input', { type: 'text', id: 'open-in', placeholder: 'Paste a BeatScript link', 'aria-label': 'Link to open' });
    const go = async () => {
      const v = input.value.trim();
      if (!v) return;
      this.close();
      history.replaceState(null, '', location.pathname + location.search);
      await app.openAny(v);
    };
    input.addEventListener('keydown', (e) => { if (e.key === 'Enter') go(); });
    this.pop('Open a link', h('p', { class: 'note' }, 'Paste a link to a track. Nothing plays until you press play.'),
      h('div', { class: 'linkrow' }, input, h('button', { type: 'button', class: 'tb primary', onclick: go }, 'Open')),
      this.more(null, h('p', { class: 'note' }, 'A link is checked against its own CID and refused if they differ. A bare CID works too: it is fetched from this server and checked the same way.')));
    input.focus();
  }
}
