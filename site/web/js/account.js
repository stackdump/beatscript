// The account's email address: what lets it publish (beatscript-serve accounts.rs). One view, used by the app's Account panel
// and by /confirm-email. It is built with DOM calls only, and shows what the server answers: a masked address, never the whole one.
//
// Publishing is storing a program at a public address. It needs an account whose address was confirmed, by a link sent to it and
// a button pressed on the page the link opens. Writing, checking, playing and self-contained links need no account.

import { h } from './util.js';
import { describeError } from './errors.js';

/** The page that confirms an address, and where a signed-in person adds one. */
export const CONFIRM_PAGE = '/confirm-email';

/** The page a linking code opens on the other device, the code in its fragment. */
export const LINK_PAGE = '/link-key';

/** The token a confirmation link carries in its fragment, or ''. */
export const tokenOf = (hash) => { const t = String(hash || '').replace(/^#/, ''); return /^[A-Za-z0-9_-]{40,64}$/.test(t) ? t : ''; };

/** What the email view says for the server's answer (GET /api/auth/email): {state, lines, form}. `form` labels the send button. */
export function emailStatus(m) {
  if (!m || m.open === false) return { state: 'closed', lines: ['Publishing is closed on this server for now: it cannot send confirmation emails. Playing and self-contained links work.'], form: '' };
  let wait = '';
  if (m.pending) {
    wait = {
      sending: `Sending a link to ${m.pending}…`,
      failed: `The email to ${m.pending} could not be sent. Check the address, wait a few minutes and send it again.`,
    }[m.delivery] || `A link was sent to ${m.pending}. Open it within 30 minutes and press Confirm on the page it opens. If it does not arrive, look in the spam folder, or ask again in an hour.`;
  }
  const failed = m.pending && m.delivery === 'failed';
  if (m.confirmed) return { state: 'confirmed', failed, lines: [`Email confirmed${m.address ? `: ${m.address}` : ''}. This account can publish.`, ...(wait ? [wait] : [])], form: 'Change the address' };
  if (m.pending) return { state: 'pending', failed, lines: [wait], form: failed ? 'Send it again' : 'Send another link' };
  return { state: 'none', lines: ['To store a program at a public address, this account needs a confirmed email address.'], form: 'Send the link' };
}

/** Whether an account in this state may store a program here. */
export const mayPublish = (m) => !!(m && m.open !== false && m.confirmed);

const errorNode = (e) => h('div', { class: 'err' }, describeError(e).title);

/**
 * The email part of the account view. `state` is the last answer (or null, and it is fetched); `onState` hears each new one.
 */
export function emailView(api, { state = null, onState = () => {}, pollMs = 1500 } = {}) {
  const box = h('div', { class: 'acct-email' });
  // after a send: ask what became of it, until it is known (the server gives up well within these tries)
  const follow = (left) => setTimeout(async () => {
    if (!box.isConnected) return;
    let m = null;
    try { m = await api.email(); } catch { /* ask again */ }
    if (m && m.delivery !== 'sending') { onState(m); if (box.isConnected) paint(m); } else if (left > 0) follow(left - 1);
  }, pollMs);
  const paint = (m) => {
    const s = emailStatus(m);
    if (m && m.pending && m.delivery === 'sending') follow(30);
    const status = h('div', { role: 'status' });
    const kids = s.lines.map((l, i) => h('p', { class: s.failed && i === s.lines.length - 1 ? 'note warn' : 'note', role: 'status' }, l));
    if (s.form) {
      const input = h('input', { type: 'email', autocomplete: 'email', maxlength: '254', placeholder: 'you@example.org', 'aria-label': 'Email address' });
      const send = h('button', { type: 'submit', class: 'tb tb-sm' }, s.form);
      const form = h('form', { class: 'linkrow', novalidate: true }, input, send);
      form.addEventListener('submit', async (e) => {
        e.preventDefault();
        if (!input.value.trim()) { input.focus(); return; }
        send.disabled = true;
        try {
          const next = await api.setEmail(input.value.trim());
          onState(next);
          paint(next);
        } catch (err) {
          status.replaceChildren(errorNode(err));
          send.disabled = false;
        }
      });
      kids.push(form, status, h('p', { class: 'note' }, 'It is used only to confirm this account, and kept encrypted. It is never shown to others. It cannot sign you in or bring back a lost key. ', h('a', { href: '/privacy#email', class: 'link', target: '_blank', rel: 'noopener' }, 'Privacy')));
    }
    box.replaceChildren(...kids);
  };
  if (state) paint(state);
  else {
    box.replaceChildren(h('p', { class: 'note' }, 'Loading…'));
    api.email().then((m) => { onState(m); paint(m); }, (e) => box.replaceChildren(errorNode(e)));
  }
  return box;
}

/** Delete the account: a second press, with what goes and what stays, before anything is deleted. */
export function deleteView(api, { onDeleted = () => {} } = {}) {
  const box = h('div', { class: 'acct-delete' });
  const first = () => box.replaceChildren(h('button', { type: 'button', class: 'tb tb-sm', onclick: second }, 'Delete this account…'));
  const second = () => {
    const status = h('div', { role: 'status' });
    const yes = h('button', { type: 'button', class: 'tb tb-sm', onclick: async () => {
      yes.disabled = true;
      try {
        await api.deleteAccount();
        onDeleted();
      } catch (e) {
        status.replaceChildren(errorNode(e));
        yes.disabled = false;
      }
    } }, 'Delete for good');
    box.replaceChildren(
      h('p', { class: 'note warn' }, 'This deletes, for every key of the account, the email address, MCP tokens, app connections, paired phones, playlists, drafts and marks at once. Programs already stored here stay public: they do not say who stored them. This cannot be undone.'),
      h('div', { class: 'btnrow' }, yes, h('button', { type: 'button', class: 'tb tb-sm', onclick: first }, 'Keep it')), status);
  };
  first();
  return box;
}

// ---- several keys on one account (beatscript-serve accounts/keys.rs) ---------------------------------------------------------

/** A key, short enough to read out. */
export const shortKey = (id) => { const [k, a = ''] = String(id || '').split(':'); return a.length > 18 ? `${k === 'eip155' ? '' : `${k}:`}${a.slice(0, 8)}…${a.slice(-6)}` : String(id || ''); };

const many = (n, one) => `${n} ${one}${n === 1 ? '' : 's'}`;

/** What the keys view says above the list. An account with one key: plainly that losing it loses the account. */
export function keysNote(keys) {
  if (keys.length !== 1) return { warn: false, text: 'Each of these keys can sign in, publish and remove the others. If you lose one, remove it here with another.' };
  const mine = String(keys[0].id).startsWith('ed25519:') ? 'It is kept in one browser, and clearing that site data loses it. ' : '';
  return { warn: true, text: `This account has one key. ${mine}If you lose it, you lose the account: nobody can bring it back, and an email address can't either. Link a second key, from another device or a wallet.` };
}

/** What linking does, the same sentences on both sides. `v` is the server's preview. */
export function linkLines(v) {
  const m = v.moves || {};
  const has = [[m.playlists, 'playlist'], [m.drafts, 'draft'], [m.marks, 'mark']].filter(([n]) => n > 0).map(([n, w]) => many(n, w));
  const out = [`${shortKey(v.joiner)} joins the account of ${shortKey(v.starter)}. From then on they are one account, and either key can remove the other.`];
  if ((v.joining_keys || []).length > 1) out.push(`All ${v.joining_keys.length} keys of the joining account come with it.`);
  out.push(has.length ? `These move into the account: ${has.join(', ')}.` : 'The joining key has no playlists, drafts or marks to move.');
  if (v.address === 'moves') out.push('The joining key\'s confirmed email address becomes the account\'s.');
  if (v.address === 'stays' && v.confirmed) out.push('The account keeps its confirmed email address. If the joining key has one, it is deleted.');
  out.push('This cannot be undone: a key that is removed later leaves without the playlists, drafts and marks.');
  return out;
}

const keyLine = (k) => {
  const has = [[k.tokens, 'MCP token'], [k.apps, 'connected app'], [k.phones, 'phone']].filter(([n]) => n > 0).map(([n, w]) => many(n, w));
  const day = (t) => String(t).slice(0, 10);
  return [k.current ? 'this key' : '', k.added ? `added ${day(k.added)}` : '', k.last_used ? `last used ${day(k.last_used)}` : '', ...has].filter(Boolean).join(' · ');
};

/** How often each side asks whether the other has pressed its button. */
const LINK_POLL_MS = 2500;

/**
 * Linking another key to the account, this side of it: the button, the code to open with the other key, and the approval. The
 * Account panel has it, and so does Mobile, where it follows a pairing. `status` is where its messages go; `onLinked` hears the
 * account's keys once the two are one. Returns {node, start, setKeys, resume}.
 */
export function linkView(api, { status, label = 'Link another key', how = 'On the other device, scan this code or open the link, and sign in there with the key to add. Then come back here to approve it.', stop = 'Cancel', onLinked = () => {}, pollMs = LINK_POLL_MS }) {
  let full = false;
  let timer = 0;
  const fail = (e) => status.replaceChildren(errorNode(e));
  const button = () => h('button', { type: 'button', class: 'tb tb-sm', disabled: full, onclick: start }, full ? 'This account has as many keys as it can' : label);
  const box = h('div', { class: 'acct-link' }, button());
  const idle = () => box.replaceChildren(button());
  const wait = (f) => { clearTimeout(timer); timer = setTimeout(() => { if (box.isConnected) f(); }, pollMs); };
  const cancel = async () => { clearTimeout(timer); try { await api.cancelLink(); } catch (e) { fail(e); } idle(); };

  async function start() {
    status.replaceChildren();
    let l;
    try { l = await api.startLink(); } catch (e) { fail(e); return; }
    const url = h('input', { type: 'text', readonly: true, value: l.url, 'aria-label': 'Link for the other device', onfocus: (e) => e.target.select() });
    box.replaceChildren(
      h('p', { class: 'note' }, `${how} The code works once, for 10 minutes. Show it to nobody else.`),
      h('img', { class: 'acct-qr', src: l.qr, alt: 'QR code of the link', width: '220', height: '220' }),
      h('div', { class: 'linkrow' }, url, h('button', { type: 'button', class: 'tb tb-sm', onclick: () => navigator.clipboard.writeText(l.url).then(() => status.replaceChildren(h('p', { class: 'note' }, 'Copied.')), () => url.focus()) }, 'Copy')),
      h('div', { class: 'btnrow' }, h('button', { type: 'button', class: 'tb tb-sm', onclick: cancel }, stop)));
    wait(look);
  }

  /** Whether the other key has agreed; asked while a code is open. */
  async function look() {
    let v;
    try { v = await api.linkState(); } catch { wait(look); return; }
    if (v.state === 'waiting') { wait(look); return; }
    if (v.state !== 'accepted') { idle(); status.replaceChildren(h('p', { class: 'note' }, 'The code has expired. Nothing was linked.')); return; }
    approval(v.link);
  }

  function approval(v) {
    clearTimeout(timer);
    const yes = h('button', { type: 'button', class: 'tb tb-sm primary', onclick: async () => {
      yes.disabled = true;
      try {
        const m = await api.approveLink(v.seen);
        setKeys(m);
        onLinked(m);
        status.replaceChildren(h('p', { class: 'ok' }, 'Linked.'));
      } catch (e) { fail(e); idle(); }
    } }, 'Approve');
    box.replaceChildren(
      h('p', {}, 'Another key asks to join this account: ', h('code', { class: 'acct-full' }, v.joiner)),
      ...linkLines(v).map((l) => h('p', { class: 'note' }, l)),
      h('p', { class: 'note warn' }, 'Approve it only if this is your key. It gets everything this account has.'),
      h('div', { class: 'btnrow' }, yes, h('button', { type: 'button', class: 'tb tb-sm', onclick: cancel }, 'Refuse')));
  }

  /** The account's keys as they are now (GET /api/auth/keys): back to the button, and whether there is room for one more. */
  function setKeys(m) { full = (m.keys || []).length >= m.max; idle(); }

  return { node: box, start: () => (full ? undefined : start()), setKeys, resume: (l) => { if (l && l.state === 'accepted') approval(l.link); } };
}

/**
 * The account's keys: list, name, remove, and link another. `onSignedOut` hears that this browser's own key was removed.
 */
export function keysView(api, { onSignedOut = () => {}, pollMs = LINK_POLL_MS } = {}) {
  const box = h('div', { class: 'acct-keys' });
  const status = h('div', { role: 'status' });
  const fail = (e) => status.replaceChildren(errorNode(e));
  const link = linkView(api, { status, pollMs, onLinked: (m) => paint(m) });

  const row = (k, only) => {
    const el = h('li', { class: 'acct-key-row' });
    const show = () => {
      const kids = [h('div', {}, h('strong', {}, k.label || 'Unnamed key'), ' ', h('code', { title: k.id }, shortKey(k.id))), h('div', { class: 'note' }, keyLine(k))];
      const btns = [h('button', { type: 'button', class: 'tb tb-sm', onclick: rename }, 'Rename')];
      if (!only) btns.push(h('button', { type: 'button', class: 'tb tb-sm', onclick: remove }, 'Remove…'));
      el.replaceChildren(...kids, h('div', { class: 'btnrow' }, ...btns));
    };
    const act = async (btn, call) => { btn.disabled = true; status.replaceChildren(); try { await call(); } catch (e) { fail(e); btn.disabled = false; } };
    const rename = () => {
      const input = h('input', { type: 'text', maxlength: '40', value: k.label || '', placeholder: 'such as: work laptop', 'aria-label': 'Name of this key' });
      const save = h('button', { type: 'submit', class: 'tb tb-sm' }, 'Save');
      const form = h('form', { class: 'linkrow' }, input, save, h('button', { type: 'button', class: 'tb tb-sm', onclick: show }, 'Cancel'));
      form.addEventListener('submit', (e) => { e.preventDefault(); act(save, async () => paint(await api.renameKey(k.id, input.value.trim()))); });
      el.replaceChildren(form);
      input.focus();
    };
    const remove = () => {
      const yes = h('button', { type: 'button', class: 'tb tb-sm', onclick: () => act(yes, async () => {
        const r = await api.removeKey(k.id);
        if (r.signed_out) onSignedOut();
        else paint(r);
      }) }, 'Remove it');
      el.replaceChildren(h('p', { class: 'note warn' }, `${k.current ? 'This is the key you are signed in with: you are signed out here. ' : ''}Removing ${shortKey(k.id)} at once ends its sessions, MCP tokens, app connections and paired phones. The account keeps its playlists, drafts and marks, and stored programs stay up.`), h('div', { class: 'btnrow' }, yes, h('button', { type: 'button', class: 'tb tb-sm', onclick: show }, 'Keep it')));
    };
    show();
    return el;
  };

  function paint(m) {
    const keys = m.keys || [];
    const note = keysNote(keys);
    link.setKeys(m);
    box.replaceChildren(h('p', { class: note.warn ? 'note warn' : 'note' }, note.text), h('ul', { class: 'acct-keylist' }, ...keys.map((k) => row(k, keys.length === 1))), link.node, status);
  }

  box.replaceChildren(h('p', { class: 'note' }, 'Loading…'));
  Promise.all([api.keys(), api.linkState()]).then(([m, l]) => { paint(m); link.resume(l); }, (e) => box.replaceChildren(errorNode(e)));
  return box;
}
