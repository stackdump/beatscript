//! Several keys on one account.
//!
//! An account is named by one of its keys, as every account was before (`eip155:0x…`, `ed25519:…`): a key that was never linked is
//! an account of its own, with nothing written about it. Everything the site keeps by account (the confirmed address, playlists,
//! drafts, marks) is kept under that name. Everything a key was given (a session cookie, an MCP token, an OAuth grant, a paired
//! phone) names the key, and [`Accounts::resolve`] turns the key into its account each time one is used. So linking and removing
//! rewrite no credential, and a server from before linking reads every file still.
//!
//! - **Linking** needs both keys. A signed-in key starts it and gets a code ([`Accounts::link_start`]: 32 random bytes, kept as a hash,
//!   [`LINK_CODE_TTL`], one use); the other key signs in and accepts what it is shown; the first key approves the same thing. What
//!   is shown is a [`Preview`], made here both times: its digest covers both accounts, all their keys, the address that stays and
//!   what moves, so if any of it changed in between nothing is linked. A shared email address links nothing.
//! - **Merging** is one write of `accounts.json`. The playlists, drafts and marks of the account that ends are in other files: the same
//!   write records the move, and the move (which can be run again) is done after it, at the next start if the server stopped between.
//! - **Removing** a key is one write as well: from it on, nothing issued to that key before is taken. Its tokens, grants and phones are
//!   deleted right after. When the account was named by that key, it takes the name of its oldest other key, and its data moves. The
//!   last key is never removed: that is deleting the account.
//! - There is no recovery: an account whose only key is lost cannot be reached by anyone.
//!
//! A removed key may sign in again: it is then an account of its own, new and empty. Until the clean-up is done ([`SETTLE`]) it is
//! refused, so that nothing it was given before the removal, by a request still running, is mistaken for something newer.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use super::*;
use crate::playlists::auth::SESSION_TTL;

/// How long a linking code works, in seconds: from its start to the first key's approval.
pub const LINK_CODE_TTL: i64 = 10 * 60;
/// Linking codes an hour for one account.
pub const LINK_PER_ACCOUNT: usize = 10;
/// Codes opened or accepted an hour from one network address.
pub const LINK_PER_IP: usize = 30;
/// Keys one account may have.
pub const MAX_KEYS: usize = 10;
pub const MAX_LABEL: usize = 40;
/// How long after a merge or a removal its clean-up is run again, for what a request under way at that moment wrote.
pub const SETTLE: i64 = 60;
const MAX_OFFERS: usize = 10_000;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Key {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    /// When it joined the account (unix seconds); 0: the account was made with it, before this was kept.
    #[serde(default)]
    pub added: i64,
    /// The last day it was used, in days since 1970; 0: not known. (A day, so that it is no log of when somebody was here.)
    #[serde(default)]
    pub used: i64,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Removed {
    at: i64,
    /// Its tokens, grants and phones are deleted, for good.
    #[serde(default)]
    clean: bool,
}

/// Data that goes from one account's name to another's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Move {
    pub from: String,
    pub to: String,
    pub at: i64,
}

/// What is left to do after a merge or a removal ([`Accounts::work`]).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Work {
    pub moves: Vec<Move>,
    pub removed: Vec<String>,
}

/// A key as its account's owner sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyView {
    pub id: String,
    pub key: Key,
}

/// What a merge would do with the accounts' addresses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Address {
    /// Neither has a confirmed one.
    None,
    /// The account that stays keeps its own; the other's, if it has one, is deleted.
    Stays,
    /// The account that stays has none: it takes the other's.
    Moves,
}

/// What moves with an account that ends (`Playlists::moving`). Tokens, connections and phones belong to their key, and stay with it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Counts {
    pub playlists: usize,
    pub drafts: usize,
    pub marks: usize,
}

/// What linking `joiner` to `starter`'s account does: what both keys are shown, and agree to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Preview {
    pub starter: String,
    pub joiner: String,
    /// The account that stays, and its keys.
    pub to: String,
    pub to_keys: Vec<String>,
    /// The account that ends, and its keys, which all come along.
    pub from: String,
    pub from_keys: Vec<String>,
    pub address: Address,
    /// Whether the account has a confirmed address afterwards.
    pub confirmed: bool,
    pub counts: Counts,
}

impl Preview {
    pub fn digest(&self) -> String {
        hex::encode(Sha256::digest(serde_json::to_vec(self).expect("plain fields")))
    }
}

/// What would move from the first account to the second, or why it cannot (it would not all fit).
pub type Moving<'a> = &'a dyn Fn(&str, &str) -> Result<Counts, Refusal>;

pub(super) struct Offer {
    code: Option<String>,
    starter: String,
    expires: i64,
    /// The key that accepted, and the digest of what it was shown.
    joiner: Option<(String, String)>,
}

/// Where a link stands, for the key that started it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkView {
    pub expires: i64,
    /// What the other key agreed to, once it has: what this one is asked to approve.
    pub agreed: Option<Preview>,
}

fn gone() -> Refusal {
    Refusal::new(410, "link_expired", "this link does not work any more: it was used, cancelled, or is over 10 minutes old. Start again from the first key.")
}

impl Book {
    /// Recompute which key is on which account, after a read or a change.
    pub(super) fn index(&mut self) {
        self.of = self.accounts.iter().flat_map(|(id, a)| a.keys.keys().filter(move |k| *k != id).map(move |k| (k.clone(), id.clone()))).collect::<HashMap<_, _>>();
    }

    pub(super) fn account_of(&self, key: &str) -> String {
        self.of.get(key).cloned().unwrap_or_else(|| key.to_string())
    }

    /// An account's keys: one that was never linked or labelled has the key that names it.
    pub(super) fn keys(&self, id: &str) -> BTreeMap<String, Key> {
        match self.accounts.get(id) {
            Some(a) if !a.keys.is_empty() => a.keys.clone(),
            _ => BTreeMap::from([(id.to_string(), Key::default())]),
        }
    }

    /// How many keys, on every account but `but`, have confirmed the address with this HMAC.
    pub(super) fn keys_confirmed(&self, mac: &str, but: &[&str]) -> usize {
        self.accounts.iter().filter(|(u, a)| !but.contains(&u.as_str()) && a.confirmed > 0 && a.email.as_ref().is_some_and(|e| e.mac == mac)).map(|(_, a)| a.keys.len().max(1)).sum()
    }

    fn joint(&self, starter: &str, joiner: &str, max: usize) -> Result<Preview, Refusal> {
        if [starter, joiner].iter().any(|k| self.removed.get(*k).is_some_and(|r| !r.clean)) {
            return Err(gone());
        }
        let (to, from) = (self.account_of(starter), self.account_of(joiner));
        if to == from {
            return Err(Refusal::new(409, "same_account", "this key is already on that account. Sign in with the key you want to add, then open the link again."));
        }
        let names = |id: &str| self.keys(id).into_keys().collect::<Vec<_>>();
        let (to_keys, from_keys) = (names(&to), names(&from));
        let n = to_keys.len() + from_keys.len();
        if n > MAX_KEYS {
            return Err(Refusal::new(409, "keys_full", format!("together these accounts have {n} keys, and an account can have {MAX_KEYS}: remove some first")));
        }
        let confirmed = |id: &str| self.accounts.get(id).filter(|a| a.confirmed > 0);
        let (address, holder) = match (confirmed(&to), confirmed(&from)) {
            (Some(a), _) => (Address::Stays, Some(a)),
            (None, Some(a)) => (Address::Moves, Some(a)),
            (None, None) => (Address::None, None),
        };
        // the cap counts keys: the merged account's, and those of every other account with the address
        if let Some(mac) = holder.and_then(|a| a.email.as_ref()).map(|e| e.mac.as_str()) {
            let all = self.keys_confirmed(mac, &[&to, &from]) + n;
            if all > max {
                return Err(Refusal::new(409, "email_full", format!("the account's email address would then be confirmed on {all} keys, and the most is {max}. Remove a key that has it, or delete one of those accounts.")));
            }
        }
        Ok(Preview { starter: starter.into(), joiner: joiner.into(), to, to_keys, from, from_keys, address, confirmed: holder.is_some(), counts: Counts::default() })
    }

    fn move_data(&mut self, from: &str, to: &str, at: i64) {
        // (a move to the name that ends here goes on to the new one)
        for m in self.moves.iter_mut().filter(|m| m.to == from) {
            m.to = to.to_string();
            m.at = at;
        }
        self.moves.retain(|m| m.from != from && m.from != m.to);
        self.moves.push(Move { from: from.into(), to: to.into(), at });
    }
}

impl Accounts {
    fn day(&self) -> i64 {
        (self.now)().div_euclid(86_400)
    }

    /// The account of a key, for a credential that was issued to it at `issued` (unix seconds). Err: the key was removed (or its account
    /// deleted) since.
    pub fn resolve(&self, key: &str, issued: i64) -> Result<String, Refusal> {
        let held = self.book.lock().unwrap();
        // (a store that does not read: publishing is closed, and each key is its own)
        let Ok(b) = held.as_ref() else { return Ok(key.to_string()) };
        if let Some(r) = b.removed.get(key) {
            if !r.clean {
                return Err(Refusal { retry_after: 2 * SETTLE as u64, ..Refusal::new(401, "auth_required", "this key was just removed from its account, or its account was deleted. It can sign in as a new account in two minutes.") });
            }
            if issued <= r.at {
                return Err(Refusal::new(401, "auth_required", "this sign-in ended when its key was removed from the account: sign in again"));
            }
        }
        let id = b.account_of(key);
        drop(held);
        self.used.lock().unwrap().insert(key.to_string(), self.day());
        Ok(id)
    }

    /// The account of a key, whatever was issued to it.
    pub fn account_of(&self, key: &str) -> String {
        self.book.lock().unwrap().as_ref().map_or_else(|_| key.to_string(), |b| b.account_of(key))
    }

    /// The account's keys, oldest first.
    pub fn keys(&self, id: &str) -> Vec<KeyView> {
        let mut m = self.book.lock().unwrap().as_ref().map_or_else(|_| BTreeMap::from([(id.to_string(), Key::default())]), |b| b.keys(&b.account_of(id)));
        let used = self.used.lock().unwrap();
        for (k, v) in m.iter_mut() {
            v.used = v.used.max(used.get(k).copied().unwrap_or(0));
        }
        let mut v: Vec<KeyView> = m.into_iter().map(|(id, key)| KeyView { id, key }).collect();
        v.sort_by(|a, b| a.key.added.cmp(&b.key.added).then_with(|| a.id.cmp(&b.id)));
        v
    }

    /// Name a key of `actor`'s account.
    pub fn label(&self, actor: &str, key: &str, label: &str) -> Result<(), Refusal> {
        let label: String = label.trim().chars().filter(|c| !c.is_control()).take(MAX_LABEL).collect();
        self.change(|b| {
            let id = b.account_of(actor);
            let mut keys = b.keys(&id);
            keys.get_mut(key).ok_or_else(|| Refusal::new(404, "not_found", "no such key on this account"))?.label = label;
            if b.accounts.len() >= MAX_ACCOUNTS && !b.accounts.contains_key(&id) {
                return Err(Refusal::new(503, "full", "no more accounts can be kept right now; try again later"));
            }
            b.accounts.entry(id).or_default().keys = keys;
            Ok(())
        })
    }

    /// Remove `key` from `actor`'s account, at once. The clean-up is [`Accounts::work`].
    pub fn remove_key(&self, actor: &str, key: &str) -> Result<(), Refusal> {
        let now = (self.now)();
        self.change(|b| {
            let id = b.account_of(actor);
            let mut keys = b.keys(&id);
            if !keys.contains_key(key) {
                return Err(Refusal::new(404, "not_found", "no such key on this account"));
            }
            if keys.len() == 1 {
                return Err(Refusal::new(409, "last_key", "this is the account's only key, so it cannot be removed. Link another key first, or delete the account."));
            }
            keys.remove(key);
            b.removed.insert(key.to_string(), Removed { at: now, clean: false });
            let mut a = b.accounts.remove(&id).unwrap_or_default();
            let next = if key == id { keys.iter().min_by(|x, y| x.1.added.cmp(&y.1.added).then_with(|| x.0.cmp(y.0))).map(|(k, _)| k.clone()).expect("one is left") } else { id.clone() };
            a.keys = keys;
            if next != id {
                self.rename(&mut a, &id, &next)?;
                b.move_data(&id, &next, now);
            }
            b.accounts.insert(next, a);
            Ok(())
        })?;
        self.forget_offers(&[key.to_string()]);
        Ok(())
    }

    /// End every link these keys started or accepted: they are on another account now, or on none.
    pub(super) fn forget_offers(&self, keys: &[String]) {
        self.offers.lock().unwrap().retain(|o| !keys.contains(&o.starter) && !o.joiner.as_ref().is_some_and(|(k, _)| keys.contains(k)));
    }

    /// An account's addresses are sealed to its name: seal them again to the new one. One whose key is lost cannot be, and stays as it
    /// is: the account stays confirmed, and shows no address, as before. With no keys configured at all nothing is changed.
    fn rename(&self, a: &mut Account, from: &str, to: &str) -> Result<(), Refusal> {
        for sealed in a.email.iter_mut().chain(a.pending.iter_mut().map(|p| &mut p.email)) {
            let s = self.secrets.as_ref().map_err(|_| Refusal::new(503, "unavailable", "keys cannot be linked or removed right now: this server's email settings are missing. Nothing was changed."))?;
            if let Some(e) = s.open(from, sealed) {
                *sealed = s.seal(to, &e);
            }
        }
        Ok(())
    }

    // ---------- linking ----------

    fn link_ip(&self, ip: &str) -> Result<(), Refusal> {
        let (ok, retry) = self.link_ip.lock().unwrap().allow(ip);
        if ok {
            return Ok(());
        }
        Err(Refusal { retry_after: retry, ..Refusal::new(429, "rate_limited", format!("too many linking attempts from your address; try again in {retry}s")) })
    }

    /// `key` offers to link another key to its account: the code to open with that other key, and when it ends. A new one ends the one
    /// before.
    pub fn link_start(&self, key: &str) -> Result<(String, i64), Refusal> {
        let id = self.account_of(key);
        if self.keys(&id).len() >= MAX_KEYS {
            return Err(Refusal::new(409, "keys_full", format!("this account has {MAX_KEYS} keys, the most it can have: remove one first")));
        }
        let (ok, retry) = self.link_account.lock().unwrap().allow(&id);
        if !ok {
            return Err(Refusal { retry_after: retry, ..Refusal::new(429, "rate_limited", format!("too many linking codes for this account; try again in {retry}s")) });
        }
        let mut raw = [0u8; 32];
        getrandom::fill(&mut raw).expect("the OS has no entropy");
        let code = B64.encode(raw);
        let now = (self.now)();
        let expires = now + LINK_CODE_TTL;
        let mut offers = self.offers.lock().unwrap();
        offers.retain(|o| o.expires > now && o.starter != key);
        if offers.len() >= MAX_OFFERS {
            return Err(Refusal::new(503, "busy", "too many keys are being linked right now; try again in a minute"));
        }
        offers.push(Offer { code: Some(token_hash(&code)), starter: key.to_string(), expires, joiner: None });
        Ok((code, expires))
    }

    /// What linking the two keys would do, as it is now.
    fn preview(&self, starter: &str, joiner: &str, moving: Moving) -> Result<Preview, Refusal> {
        let p = self.book.lock().unwrap().as_ref().map_err(|_| self.unavailable())?.joint(starter, joiner, self.max_per_address)?;
        let counts = moving(&p.from, &p.to)?;
        Ok(Preview { counts, ..p })
    }

    /// What `key` would agree to with this code. It uses nothing up.
    pub fn link_open(&self, ip: &str, key: &str, code: &str, moving: Moving) -> Result<Preview, Refusal> {
        self.link_ip(ip)?;
        let (h, now) = (token_hash(code.trim()), (self.now)());
        let starter = self.offers.lock().unwrap().iter().find(|o| o.expires > now && o.code.as_deref() == Some(h.as_str())).map(|o| o.starter.clone()).ok_or_else(gone)?;
        self.preview(&starter, key, moving)
    }

    /// `key` agrees to join. `seen` is the digest of what it was shown, which must be how things are now. The code is used up.
    pub fn link_accept(&self, ip: &str, key: &str, code: &str, seen: &str, moving: Moving) -> Result<(), Refusal> {
        let p = self.link_open(ip, key, code, moving)?;
        if p.digest() != seen {
            return Err(Refusal::new(409, "link_changed", "what would move has changed since you were shown it. Nothing was linked: open the link again."));
        }
        let h = token_hash(code.trim());
        let mut offers = self.offers.lock().unwrap();
        // (one of two at once finds the code, and the other does not)
        let o = offers.iter_mut().find(|o| o.code.as_deref() == Some(h.as_str())).ok_or_else(gone)?;
        o.code = None;
        o.joiner = Some((key.to_string(), seen.to_string()));
        Ok(())
    }

    /// The link `key` started, if it is still open, with what the other key agreed to once it has. An agreement that no longer holds
    /// ends the link.
    pub fn link_view(&self, key: &str, moving: Moving) -> Option<LinkView> {
        let now = (self.now)();
        let (expires, joiner) = self.offers.lock().unwrap().iter().find(|o| o.starter == key && o.expires > now).map(|o| (o.expires, o.joiner.clone()))?;
        let Some((joiner, agreed)) = joiner else { return Some(LinkView { expires, agreed: None }) };
        match self.preview(key, &joiner, moving) {
            Ok(p) if p.digest() == agreed => Some(LinkView { expires, agreed: Some(p) }),
            _ => {
                self.link_cancel(key);
                None
            }
        }
    }

    pub fn link_cancel(&self, key: &str) {
        self.offers.lock().unwrap().retain(|o| o.starter != key);
    }

    /// The key that started the link approves: `seen` is the digest of what it was shown, which must be what the other key agreed to
    /// and how things are now. The two accounts are one from here on, in one write. Whatever the answer, this link is over.
    pub fn link_approve(&self, key: &str, seen: &str, moving: Moving) -> Result<Preview, Refusal> {
        let now = (self.now)();
        let (joiner, agreed) = {
            let mut offers = self.offers.lock().unwrap();
            let i = offers.iter().position(|o| o.starter == key && o.expires > now).ok_or_else(gone)?;
            if offers[i].joiner.is_none() {
                return Err(Refusal::new(409, "not_accepted", "the other key has not accepted yet: open the link with it first"));
            }
            offers.swap_remove(i).joiner.expect("checked above")
        };
        let changed = || Refusal::new(409, "link_changed", "what would move has changed since the other key accepted. Nothing was linked: start again.");
        let p = self.preview(key, &joiner, moving)?;
        if p.digest() != seen || agreed != seen {
            return Err(changed());
        }
        self.change(|b| {
            // (again under the lock: a key added or removed since)
            if (Preview { counts: p.counts, ..b.joint(key, &joiner, self.max_per_address)? }) != p {
                return Err(changed());
            }
            let mut keys = b.keys(&p.to);
            for (k, mut v) in b.keys(&p.from) {
                v.added = now;
                keys.insert(k, v);
            }
            let mut ends = b.accounts.remove(&p.from).unwrap_or_default();
            let mut a = b.accounts.remove(&p.to).unwrap_or_default();
            if p.address == Address::Moves {
                self.rename(&mut ends, &p.from, &p.to)?;
                (a.confirmed, a.email) = (ends.confirmed, ends.email);
            }
            a.keys = keys;
            b.accounts.insert(p.to.clone(), a);
            b.move_data(&p.from, &p.to, now);
            Ok(())
        })?;
        Ok(p)
    }

    // ---------- after the write ----------

    /// The names an account's data may be under: its own, and those of accounts whose data has still to be moved to it.
    pub fn names(&self, id: &str) -> Vec<String> {
        let held = self.book.lock().unwrap();
        let from = held.as_ref().map_or_else(|_| Vec::new(), |b| b.moves.iter().filter(|m| m.to == id).map(|m| m.from.clone()).collect());
        from.into_iter().chain([id.to_string()]).collect()
    }

    /// The data still to be moved and the removed keys still to be cleaned up after. Doing them again is harmless.
    pub fn work(&self) -> Work {
        self.book.lock().unwrap().as_ref().map_or_else(|_| Work::default(), |b| Work { moves: b.moves.clone(), removed: b.removed.iter().filter(|(_, r)| !r.clean).map(|(k, _)| k.clone()).collect() })
    }

    /// `w` was done without a failure: what is older than [`SETTLE`] is not done again.
    pub fn worked(&self, w: &Work) {
        let now = (self.now)();
        let old = |at: i64| now >= at + SETTLE;
        if !(w.moves.iter().any(|m| old(m.at)) || !w.removed.is_empty()) {
            return;
        }
        let _ = self.change(|b| {
            b.moves.retain(|m| !(old(m.at) && w.moves.contains(m)));
            for k in &w.removed {
                // (not before its data has gone to the account's new name: the key may then sign in as an account with the old one)
                let waits = b.moves.iter().any(|m| m.from == *k);
                if let Some(r) = b.removed.get_mut(k).filter(|r| old(r.at) && !waits) {
                    r.clean = true;
                }
            }
            Ok(())
        });
    }

    /// The days keys were last used, for the accounts that keep a list of keys.
    pub(super) fn uses_due(&self) -> Vec<(String, String, i64)> {
        let used = std::mem::take(&mut *self.used.lock().unwrap());
        let held = self.book.lock().unwrap();
        let Ok(b) = held.as_ref() else { return Vec::new() };
        used.into_iter()
            .filter_map(|(k, day)| {
                let id = b.account_of(&k);
                let kept = b.accounts.get(&id)?.keys.get(&k)?.used;
                (kept < day).then_some((id, k, day))
            })
            .collect()
    }

    /// Undo linking (the operator's `unlink-accounts`, for a server from before it): each key is an account of its own again. Every key
    /// of a confirmed account stays confirmed, with the address sealed to it. Data stays under the account's name, so with the key that
    /// names it. How many accounts were taken apart; nothing is written unless `apply`.
    pub fn unlink_all(&self, apply: bool) -> Result<usize, Refusal> {
        let w = self.work();
        if !w.moves.is_empty() || !w.removed.is_empty() {
            return Err(Refusal::new(409, "unsettled", "a link or a removal is not finished: start the server once, wait two minutes, stop it, and try again"));
        }
        let mut n = 0;
        let mut split = |b: &mut Book| -> Result<(), Refusal> {
            for (id, a) in b.accounts.clone().into_iter().filter(|(_, a)| !a.keys.is_empty()) {
                n += usize::from(a.keys.len() > 1);
                for k in a.keys.keys() {
                    let mut one = Account { keys: BTreeMap::new(), pending: a.pending.clone().filter(|_| *k == id), ..a.clone() };
                    if *k != id {
                        self.rename(&mut one, &id, k)?;
                    }
                    b.accounts.insert(k.clone(), one);
                }
            }
            b.removed.clear();
            Ok(())
        };
        if apply {
            self.change(split)?;
        } else {
            let mut b = self.book.lock().unwrap().as_ref().map_err(|_| self.unavailable())?.clone();
            split(&mut b)?;
        }
        Ok(n)
    }
}

pub(super) fn sweep_removed(removed: &mut BTreeMap<String, Removed>, now: i64) -> bool {
    let n = removed.len();
    removed.retain(|_, r| !r.clean || now <= r.at + SESSION_TTL);
    removed.len() != n
}

#[cfg(test)]
mod tests;
