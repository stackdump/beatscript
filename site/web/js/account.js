// The account's email address: what lets it publish (beatscript-serve accounts.rs). One view, used by the app's Account panel
// and by /confirm-email. It is built with DOM calls only, and shows what the server answers: a masked address, never the whole one.
//
// Publishing is storing a program at a public address. It needs an account whose address was confirmed, by a link sent to it and
// a button pressed on the page the link opens. Writing, checking, playing and self-contained links need no account.

import { h } from './util.js';
import { describeError } from './errors.js';

/** The page that confirms an address, and where a signed-in person adds one. */
export const CONFIRM_PAGE = '/confirm-email';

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
      h('p', { class: 'note warn' }, 'This deletes the email address, MCP tokens, app connections, paired phones, playlists, drafts and marks at once. Programs already stored here stay public: they do not say who stored them. This cannot be undone.'),
      h('div', { class: 'btnrow' }, yes, h('button', { type: 'button', class: 'tb tb-sm', onclick: first }, 'Keep it')), status);
  };
  first();
  return box;
}
