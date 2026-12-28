// /confirm-email. With a token in the fragment: a Confirm button, which POSTs it. Opening the page sends nothing, because mail
// scanners open links. Without one: sign in, and add or change the address.

import { h } from './util.js';
import { makeApi } from './api.js';
import { describeError } from './errors.js';
import { hasWallet, localKeyInfo, signIn } from './auth.js';
import { deleteView, emailView, keysView, tokenOf } from './account.js';

const api = makeApi();
const root = document.getElementById('confirm');
const token = tokenOf(location.hash);
// the token leaves the address bar and the history at once: it is only in this page's memory now
if (location.hash) history.replaceState(null, '', location.pathname);

const err = (e) => h('div', { class: 'err', role: 'alert' }, describeError(e).title);

function confirmStep() {
  const status = h('div', { role: 'status' });
  const btn = h('button', { type: 'button', class: 'tb primary', id: 'confirm-btn', onclick: async () => {
    btn.disabled = true;
    try {
      await api.confirmEmail(token);
      root.replaceChildren(
        h('p', { class: 'ok' }, 'Confirmed. The account that asked for this link can publish now.'),
        h('p', {}, 'Next, link a second key to that account, on the page where you asked for the link: Account, then "Link another key". An account with one key is lost with that key, and a confirmed address does not bring it back.'),
        h('div', { id: 'account' }));
      await account(document.getElementById('account'), { quiet: true });
    } catch (e) {
      // (a refusal says why: expired or used, or the address is on as many accounts as it can be)
      status.replaceChildren(err(e));
      if (e && (e.code === 'link_expired' || e.code === 'email_full')) btn.replaceWith(h('a', { class: 'link', href: '/confirm-email' }, 'Your account'));
      else btn.disabled = false;
    }
  } }, 'Confirm this address');
  root.replaceChildren(
    h('p', {}, 'You opened a confirmation link. Press the button to confirm the address it was sent to. Nothing is confirmed until you do.'),
    h('div', { class: 'btnrow' }, btn), status,
    h('p', { class: 'note' }, 'If you did not ask for this, close the page. The address is deleted when the link expires.'));
}

/** The signed-in part. `quiet`: nothing at all when nobody is signed in here (the mail was opened on another device). */
async function account(box, { quiet = false } = {}) {
  let user = null;
  try { user = (await api.me()).user || null; } catch (e) { if (!quiet) box.replaceChildren(err(e)); return; }
  if (!user) {
    if (!quiet) signInStep(box);
    return;
  }
  box.replaceChildren(
    h('p', { class: 'note' }, 'Signed in as ', h('code', {}, user.id)),
    h('h2', {}, 'Email'), emailView(api),
    h('h2', {}, 'Keys'), keysView(api, { onSignedOut: () => signInStep(box) }),
    h('h2', {}, 'Delete'), deleteView(api, { onDeleted: () => box.replaceChildren(h('p', {}, 'The account is deleted.')) }));
}

async function signInStep(box) {
  const status = h('div', { role: 'status' });
  const hosts = [location.host];
  try { hosts.push(new URL((await api.info()).public_url).host); } catch { /* this host alone */ }
  const go = async (kind) => {
    status.replaceChildren();
    try { await signIn(api, kind, { hosts }); await account(box); } catch (e) { status.replaceChildren(err(e)); }
  };
  box.replaceChildren(
    h('p', {}, 'Storing a program at a public address needs an account with a confirmed email address. Sign in first; then add the address.'),
    h('div', { class: 'btnrow' },
      h('button', { type: 'button', class: 'tb primary', onclick: () => go('ed25519') }, localKeyInfo() ? 'Sign in with this browser\'s key' : 'Make a browser key and sign in'),
      h('button', { type: 'button', class: 'tb', disabled: !hasWallet(), onclick: () => go('eth') }, 'Sign in with a wallet')),
    status);
}

if (token) confirmStep();
else account(root);
