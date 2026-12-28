// /link-key: the other side of linking two keys to one account. The code is in the fragment. This browser signs in with the key that
// is to join, sees what will move, and agrees; the first key then approves on its own page. Opening the page sends nothing.

import { h } from './util.js';
import { makeApi } from './api.js';
import { describeError } from './errors.js';
import { hasWallet, localKeyInfo, signIn } from './auth.js';
import { linkLines, tokenOf } from './account.js';

const api = makeApi();
const root = document.getElementById('link');
const code = tokenOf(location.hash);
if (location.hash) history.replaceState(null, '', location.pathname);

const err = (e) => h('div', { class: 'err', role: 'alert' }, describeError(e).title);
const toAccount = () => h('p', {}, h('a', { class: 'link', href: '/confirm-email' }, 'Your account'));

async function begin() {
  if (!code) {
    root.replaceChildren(h('p', {}, 'This page needs a linking code. On a device that is signed in to the account, open Account, choose "Link another key", and open the link it shows here.'), toAccount());
    return;
  }
  let user = null;
  try { user = (await api.me()).user || null; } catch (e) { root.replaceChildren(err(e)); return; }
  root.replaceChildren(h('p', {}, 'You opened a code that links a key to an account on another device. Nothing is linked until you agree here and approve it there.'), user ? useStep(user) : signInStep());
}

function signInStep(note = 'Sign in here with the key that is to join. If this browser has none yet, it can make one.') {
  const status = h('div', { role: 'status' });
  const box = h('div', {});
  const go = async (kind) => {
    status.replaceChildren();
    try {
      const hosts = [location.host];
      try { hosts.push(new URL((await api.info()).public_url).host); } catch { /* this host alone */ }
      box.replaceWith(useStep(await signIn(api, kind, { hosts })));
    } catch (e) { status.replaceChildren(err(e)); }
  };
  box.replaceChildren(
    h('p', {}, note),
    h('div', { class: 'btnrow' },
      h('button', { type: 'button', class: 'tb primary', id: 'link-ed25519', onclick: () => go('ed25519') }, localKeyInfo() ? 'Sign in with this browser\'s key' : 'Make a browser key and sign in'),
      h('button', { type: 'button', class: 'tb', disabled: !hasWallet(), onclick: () => go('eth') }, 'Sign in with a wallet')),
    status);
  return box;
}

/** Signed in: show what linking does, and ask. */
function useStep(user) {
  const box = h('div', {});
  const other = () => h('button', { type: 'button', class: 'tb', onclick: async () => { try { await api.logout(); } catch { /* the sign-in replaces it */ } box.replaceWith(signInStep('Sign in with the key that is to join.')); } }, 'Use another key');
  const paint = async () => {
    box.replaceChildren(h('p', { class: 'note' }, 'Signed in as ', h('code', {}, user.id)));
    let v;
    try { v = await api.openLink(code); } catch (e) {
      box.append(err(e), e && e.code === 'same_account' ? h('div', { class: 'btnrow' }, other()) : toAccount());
      return;
    }
    const status = h('div', { role: 'status' });
    const yes = h('button', { type: 'button', class: 'tb primary', id: 'link-accept', onclick: async () => {
      yes.disabled = true;
      try { await api.acceptLink(code, v.seen); waitStep(box, v); } catch (e) {
        // (what would move has changed since: show it as it is now, and ask again)
        if (e && e.code === 'link_changed') { await paint(); box.append(err(e)); } else { status.replaceChildren(err(e)); yes.disabled = false; }
      }
    } }, 'Join that account');
    box.append(...linkLines(v).map((l) => h('p', {}, l)), h('p', { class: 'note warn' }, 'Join only an account that is yours. Its other keys can use and remove everything this key brings.'), h('div', { class: 'btnrow' }, yes, other()), status);
  };
  paint();
  return box;
}

/** Agreed here: wait for the first key. */
function waitStep(box, v) {
  box.replaceChildren(h('p', { id: 'link-wait', role: 'status' }, 'Agreed. Now approve it on the first device. This page says when it is done.'));
  const until = Date.now() + 10 * 60000;
  const look = async () => {
    let keys = [];
    try { keys = (await api.keys()).keys; } catch { /* ask again */ }
    if (keys.some((k) => k.id === v.starter)) box.replaceChildren(h('p', { class: 'ok', id: 'link-done' }, 'Linked. This key now signs in to that account.'), toAccount());
    else if (Date.now() < until) setTimeout(look, 2500);
    else box.replaceChildren(h('p', {}, 'It was not approved in time. Nothing was linked.'), toAccount());
  };
  setTimeout(look, 1500);
}

begin();
