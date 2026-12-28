use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;

use super::super::tests::{code, file, open, open_with, ADA, K1, M};
use super::*;

const A: &str = "ed25519:aaaa";
const B: &str = "ed25519:bbbb";
const C: &str = "ed25519:cccc";
const T0: i64 = 1_800_000_000;

fn none(_: &str, _: &str) -> Result<Counts, Refusal> {
    Ok(Counts::default())
}

fn confirm(a: &Accounts, uid: &str, email: &str) {
    *a.by_address.lock().unwrap() = Limiter::new(PER_ADDRESS, Duration::from_secs(3600));
    let l = a.ask(uid, uid, email).unwrap().unwrap();
    a.confirm(uid, l.token()).unwrap();
}

/// The whole of it: `from` joins `to`'s account.
fn link(a: &Accounts, to: &str, from: &str) -> Result<Preview, Refusal> {
    let (c, _) = a.link_start(to)?;
    let seen = a.link_open(from, from, &c, &none)?.digest();
    a.link_accept(from, from, &c, &seen, &none)?;
    let p = a.link_view(to, &none).and_then(|v| v.agreed).expect("agreed");
    a.link_approve(to, &p.digest(), &none)
}

/// What the server does after a link or a removal, and again a minute later.
fn settle(a: &Accounts, t: &AtomicI64) {
    a.worked(&a.work());
    t.fetch_add(SETTLE, Ordering::SeqCst);
    a.worked(&a.work());
    a.worked(&a.work());
    assert_eq!(a.work(), Work::default());
}

fn ids(a: &Accounts, k: &str) -> Vec<String> {
    a.keys(k).into_iter().map(|k| k.id).collect()
}

#[test]
fn two_keys_agree_and_are_one_account() {
    let d = tempfile::tempdir().unwrap();
    let (a, t) = open(d.path());
    confirm(&a, A, ADA);
    assert!(a.publisher(Some(&a.account_of(B))).is_err());
    let p = link(&a, A, B).unwrap();
    assert_eq!((p.to.as_str(), p.from.as_str(), p.address, p.confirmed), (A, B, Address::Stays, true));
    assert_eq!((a.account_of(B).as_str(), a.resolve(B, 0).unwrap().as_str()), (A, A));
    assert!(a.publisher(Some(&a.account_of(B))).is_ok(), "the confirmed address is the account's");
    assert_eq!(ids(&a, B), [A, B]);
    assert_eq!(a.work().moves, [Move { from: B.into(), to: A.into(), at: T0 }]);
    settle(&a, &t);
    // and after a restart
    let (a, _) = open(d.path());
    assert_eq!((ids(&a, A), a.account_of(B).as_str()), (vec![A.to_string(), B.to_string()], A));
    assert_eq!(code(link(&a, A, B)), (409, "same_account"));
    assert_eq!(code(link(&a, A, A)), (409, "same_account"));
}

#[test]
fn an_account_with_an_address_can_join_one_without() {
    let d = tempfile::tempdir().unwrap();
    let (a, _) = open(d.path());
    confirm(&a, B, ADA);
    let p = link(&a, A, B).unwrap();
    assert_eq!((p.address, p.confirmed), (Address::Moves, true));
    assert!(a.publisher(Some(A)).is_ok());
    assert_eq!(a.view(A).address.as_deref(), Some("A…@m….org"), "sealed again to the account it is on now");
    assert_eq!(a.keys_with(ADA), 2);
}

#[test]
fn a_shared_address_links_nothing() {
    let d = tempfile::tempdir().unwrap();
    let (a, _) = open(d.path());
    confirm(&a, A, ADA);
    confirm(&a, B, ADA);
    assert_eq!((ids(&a, A), ids(&a, B)), (vec![A.to_string()], vec![B.to_string()]));
    assert_eq!(a.account_of(B), B);
}

#[test]
fn a_code_works_once_for_ten_minutes() {
    let d = tempfile::tempdir().unwrap();
    let (a, t) = open(d.path());
    let open_ = |k: &str, c: &str| a.link_open(k, k, c, &none).map(|p| p.digest());
    let (c1, _) = a.link_start(A).unwrap();
    let (c, ends) = a.link_start(A).unwrap();
    assert_eq!(ends, T0 + LINK_CODE_TTL);
    assert_eq!(code(open_(B, &c1)), (410, "link_expired"), "a newer code replaces it");
    assert_eq!(code(open_(B, "guess")), (410, "link_expired"));
    let seen = open_(B, &c).unwrap();
    assert!(open_(B, &c).is_ok(), "opening it uses nothing up");
    a.link_accept(B, B, &c, &seen, &none).unwrap();
    assert_eq!(code(open_(C, &c)), (410, "link_expired"), "accepted once");
    assert_eq!(code(a.link_accept(B, B, &c, &seen, &none)), (410, "link_expired"));
    let p = a.link_view(A, &none).unwrap().agreed.unwrap();
    a.link_approve(A, &p.digest(), &none).unwrap();
    assert_eq!(code(a.link_approve(A, &p.digest(), &none)), (410, "link_expired"), "approved once");
    // ten minutes cover the approval too
    let (c, _) = a.link_start(A).unwrap();
    let seen = open_(C, &c).unwrap();
    t.fetch_add(LINK_CODE_TTL - 1, Ordering::SeqCst);
    a.link_accept(C, C, &c, &seen, &none).unwrap();
    t.fetch_add(1, Ordering::SeqCst);
    assert!(a.link_view(A, &none).is_none());
    assert_eq!(code(a.link_approve(A, &seen, &none)), (410, "link_expired"));
    let (c, _) = a.link_start(A).unwrap();
    t.fetch_add(LINK_CODE_TTL, Ordering::SeqCst);
    assert_eq!(code(open_(C, &c)), (410, "link_expired"));
    assert_eq!(a.account_of(C), C);
    assert!(!file(d.path()).contains(&c), "a code is in memory alone");
}

#[test]
fn one_side_alone_links_nothing() {
    let d = tempfile::tempdir().unwrap();
    let (a, _) = open(d.path());
    let (c, _) = a.link_start(A).unwrap();
    let seen = a.link_open(B, B, &c, &none).unwrap().digest();
    // the first key alone
    assert_eq!(code(a.link_approve(A, &seen, &none)), (409, "not_accepted"));
    // the other key alone
    a.link_accept(B, B, &c, &seen, &none).unwrap();
    assert_eq!(code(a.link_approve(B, &seen, &none)), (410, "link_expired"));
    // another key
    assert_eq!(code(a.link_approve(C, &seen, &none)), (410, "link_expired"));
    assert_eq!(a.account_of(B), B);
    // called off
    a.link_cancel(A);
    assert_eq!(code(a.link_approve(A, &seen, &none)), (410, "link_expired"));
    assert_eq!(a.account_of(B), B);
}

#[test]
fn what_is_approved_is_what_was_accepted_and_what_is() {
    let d = tempfile::tempdir().unwrap();
    let (a, _) = open(d.path());
    let n = AtomicI64::new(1);
    let lists = |_: &str, _: &str| Ok(Counts { playlists: n.load(Ordering::SeqCst) as usize, ..Default::default() });
    let agreed = || {
        let (c, _) = a.link_start(A).unwrap();
        let seen = a.link_open(B, B, &c, &lists).unwrap().digest();
        a.link_accept(B, B, &c, &seen, &lists).unwrap();
        seen
    };
    // shown one thing, and accepting another
    let (c, _) = a.link_start(A).unwrap();
    let seen = a.link_open(B, B, &c, &lists).unwrap().digest();
    n.store(2, Ordering::SeqCst);
    assert_eq!(code(a.link_accept(B, B, &c, &seen, &lists)), (409, "link_changed"));
    // a playlist made between the two
    let seen = agreed();
    n.store(3, Ordering::SeqCst);
    assert_eq!(code(a.link_approve(A, &seen, &lists)), (409, "link_changed"));
    assert_eq!(code(a.link_approve(A, &seen, &lists)), (410, "link_expired"), "a refusal ends the link");
    // an approval of something else
    agreed();
    assert_eq!(code(a.link_approve(A, "0000", &lists)), (409, "link_changed"));
    // the first key's page is not shown an agreement that no longer holds
    agreed();
    n.store(4, Ordering::SeqCst);
    assert!(a.link_view(A, &lists).is_none());
    // the first account confirms an address, or gets a key, between the two
    let seen = agreed();
    confirm(&a, A, ADA);
    assert_eq!(code(a.link_approve(A, &seen, &lists)), (409, "link_changed"));
    let (c, _) = a.link_start(C).unwrap();
    let c_seen = a.link_open(B, B, &c, &none).unwrap().digest();
    a.link_accept(B, B, &c, &c_seen, &none).unwrap();
    link(&a, A, B).unwrap();
    assert_eq!(code(a.link_approve(C, &c_seen, &none)), (409, "link_changed"), "the other key went elsewhere");
    assert_eq!(a.account_of(B), A);
    // what does not fit is refused before anyone agrees
    let full = |_: &str, _: &str| Err(Refusal::new(409, "too_much", "x"));
    let (c, _) = a.link_start(A).unwrap();
    assert_eq!(code(a.link_open(C, C, &c, &full)), (409, "too_much"));
}

#[test]
fn a_removed_key_is_out_at_once_and_starts_again_empty() {
    let d = tempfile::tempdir().unwrap();
    let (a, t) = open(d.path());
    confirm(&a, A, ADA);
    link(&a, A, B).unwrap();
    settle(&a, &t);
    let now = T0 + SETTLE;
    a.remove_key(A, B).unwrap();
    assert_eq!(ids(&a, A), [A]);
    for issued in [0, now, now + 5] {
        assert_eq!(code(a.resolve(B, issued)), (401, "auth_required"), "{issued}");
    }
    assert_eq!(a.work().removed, [B]);
    assert_eq!(code(link(&a, A, B)), (410, "link_expired"), "not while it is being cleared away");
    a.worked(&a.work());
    assert!(a.resolve(B, now + 5).is_err(), "a request under way at the removal may still be writing");
    settle(&a, &t);
    assert!(a.resolve(B, now).is_err(), "what it was given before the removal");
    assert_eq!(a.resolve(B, now + SETTLE).unwrap(), B, "a new sign-in, as an account of its own");
    assert_eq!(code(a.publisher(Some(B))), (403, "confirm_email"));
    // it is remembered until its last cookie has ended
    t.store(now + SESSION_TTL, Ordering::SeqCst);
    a.sweep();
    assert!(file(d.path()).contains(B));
    t.fetch_add(1, Ordering::SeqCst);
    a.sweep();
    assert!(!file(d.path()).contains(B));
    assert!(a.publisher(Some(A)).is_ok());
}

#[test]
fn the_key_that_names_the_account_can_go_too() {
    let d = tempfile::tempdir().unwrap();
    let (a, t) = open(d.path());
    confirm(&a, A, ADA);
    link(&a, A, B).unwrap();
    t.fetch_add(1, Ordering::SeqCst);
    link(&a, A, C).unwrap();
    // before its data is even moved: B's and C's go on to the account's new name
    a.remove_key(C, A).unwrap();
    assert_eq!((ids(&a, C), a.account_of(C).as_str()), (vec![B.to_string(), C.to_string()], B), "the oldest key names it");
    assert!(a.publisher(Some(B)).is_ok());
    assert_eq!(a.view(B).address.as_deref(), Some("A…@m….org"));
    assert_eq!(code(a.publisher(Some(A))), (403, "confirm_email"));
    let mut m: Vec<(String, String)> = a.work().moves.into_iter().map(|m| (m.from, m.to)).collect();
    m.sort();
    assert_eq!(m, [(A.to_string(), B.to_string()), (C.to_string(), B.to_string())]);
    assert_eq!({ let mut n = a.names(B); n.sort(); n }, [A, B, C]);
    // the removed key stays out while data is still under its name
    t.fetch_add(SETTLE, Ordering::SeqCst);
    a.worked(&Work { moves: vec![], removed: vec![A.into()] });
    assert!(a.resolve(A, i64::MAX).is_err());
    settle(&a, &t);
    assert_eq!(a.resolve(A, i64::MAX).unwrap(), A);
}

#[test]
fn the_last_key_stays() {
    let d = tempfile::tempdir().unwrap();
    let (a, _) = open(d.path());
    assert_eq!(code(a.remove_key(A, A)), (409, "last_key"));
    link(&a, A, B).unwrap();
    assert_eq!(code(a.remove_key(C, B)), (404, "not_found"), "somebody else's key");
    a.remove_key(B, B).unwrap();
    assert_eq!(code(a.remove_key(A, A)), (409, "last_key"));
    assert_eq!(a.resolve(A, 0).unwrap(), A);
}

#[test]
fn removing_a_key_ends_its_links() {
    let d = tempfile::tempdir().unwrap();
    let (a, t) = open(d.path());
    link(&a, A, B).unwrap();
    settle(&a, &t);
    let (c, _) = a.link_start(B).unwrap();
    let seen = a.link_open(C, C, &c, &none).unwrap().digest();
    a.link_accept(C, C, &c, &seen, &none).unwrap();
    a.remove_key(A, B).unwrap();
    settle(&a, &t);
    assert!(a.link_view(B, &none).is_none());
    assert_eq!(code(a.link_approve(B, &seen, &none)), (410, "link_expired"));
    assert_eq!(a.account_of(C), C);
    // and so does deleting the account
    let (c, _) = a.link_start(A).unwrap();
    a.delete(A).unwrap();
    assert_eq!(code(a.link_open(C, C, &c, &none)), (410, "link_expired"));
}

#[test]
fn the_cap_counts_keys_over_every_account_with_the_address() {
    let d = tempfile::tempdir().unwrap();
    let (mut a, t) = open(d.path());
    a.max_per_address = 4;
    confirm(&a, A, ADA);
    link(&a, A, B).unwrap();
    assert_eq!(a.keys_with(ADA), 2, "an account of two keys is two");
    // an account of two keys does not get the last place
    link(&a, "e", "f").unwrap();
    confirm(&a, C, ADA);
    let l = a.ask("e", "e", ADA).unwrap().unwrap();
    assert_eq!(code(a.confirm("e", l.token())), (409, "email_full"));
    confirm(&a, "g", ADA);
    assert_eq!(a.keys_with(ADA), 4);
    t.fetch_add(3600, Ordering::SeqCst);
    // nor does linking go round it
    assert_eq!(code(link(&a, A, "h")), (409, "email_full"));
    assert!(link(&a, A, C).is_ok(), "both have it already: still four");
    settle(&a, &t);
    // a removed key gives its place back
    a.remove_key(A, B).unwrap();
    settle(&a, &t);
    assert_eq!(a.keys_with(ADA), 3);
    link(&a, A, "h").unwrap();
    assert_eq!(a.keys_with(ADA), 4);
}

#[test]
fn an_account_has_at_most_ten_keys() {
    let d = tempfile::tempdir().unwrap();
    let (a, t) = open(d.path());
    for i in 1..MAX_KEYS {
        t.fetch_add(3600, Ordering::SeqCst);
        *a.link_account.lock().unwrap() = Limiter::new(LINK_PER_ACCOUNT, Duration::from_secs(3600));
        link(&a, A, &format!("k{i}")).unwrap();
    }
    *a.link_account.lock().unwrap() = Limiter::new(LINK_PER_ACCOUNT, Duration::from_secs(3600));
    assert_eq!(a.keys(A).len(), MAX_KEYS);
    assert_eq!(code(link(&a, A, B)), (409, "keys_full"));
    assert_eq!(code(link(&a, B, A)), (409, "keys_full"));
}

#[test]
fn links_are_limited() {
    let d = tempfile::tempdir().unwrap();
    let (a, _) = open(d.path());
    for _ in 0..LINK_PER_ACCOUNT {
        a.link_start(A).unwrap();
    }
    assert_eq!(code(a.link_start(A)), (429, "rate_limited"));
    for _ in 0..LINK_PER_IP {
        assert_eq!(code(a.link_open("one address", B, "guess", &none)), (410, "link_expired"));
    }
    assert_eq!(code(a.link_open("one address", B, "guess", &none)), (429, "rate_limited"));
}

#[test]
fn names_and_last_use() {
    let d = tempfile::tempdir().unwrap();
    let (a, t) = open(d.path());
    a.label(A, A, "  the \u{7}laptop ").unwrap();
    assert_eq!(a.keys(A)[0].key.label, "the laptop");
    assert_eq!(code(a.label(A, B, "x")), (404, "not_found"));
    link(&a, A, B).unwrap();
    t.fetch_add(86_400, Ordering::SeqCst);
    a.resolve(B, 0).unwrap();
    let day = (T0 + 86_400) / 86_400;
    assert_eq!((a.keys(A)[0].key.used, a.keys(A)[1].key.used), (0, day));
    a.sweep();
    let (a, _) = open(d.path());
    assert_eq!((a.keys(A)[0].key.label.as_str(), a.keys(A)[1].key.used), ("the laptop", day));
    // an account with one key has no record for being used
    a.resolve(C, 0).unwrap();
    a.sweep();
    assert!(!file(d.path()).contains(C));
}

/// Accounts from before linking are read as they are, and written so until a key is linked. Going back takes linked ones apart.
#[test]
fn from_before_linking_and_back() {
    let d = tempfile::tempdir().unwrap();
    let (a, t) = open(d.path());
    confirm(&a, A, ADA);
    confirm(&a, B, "bob@mail.example.org");
    let before = file(d.path());
    assert!(before.starts_with(r#"{"version":1,"accounts":{"#) && !before.contains("keys") && !before.contains("moves"));
    // opened twice, swept, used: the same file
    for _ in 0..2 {
        let (a, _) = open(d.path());
        assert_eq!((ids(&a, A), a.resolve(A, 0).unwrap().as_str(), a.publisher(Some(A)).is_ok()), (vec![A.to_string()], A, true));
        a.sweep();
        assert_eq!(file(d.path()), before);
    }
    link(&a, A, C).unwrap();
    assert!(file(d.path()).starts_with(r#"{"version":2,"#));
    assert_eq!(code(a.unlink_all(true)), (409, "unsettled"));
    settle(&a, &t);
    let linked = file(d.path());
    assert_eq!(a.unlink_all(false).unwrap(), 1);
    assert_eq!(file(d.path()), linked, "a dry run");
    assert_eq!(a.unlink_all(true).unwrap(), 1);
    let after = file(d.path());
    assert!(after.starts_with(r#"{"version":1,"accounts":{"#) && !after.contains("keys") && !after.contains("moves") && !after.contains("removed"));
    assert_eq!(a.unlink_all(true).unwrap(), 0, "run again");
    let (a, _) = open(d.path());
    for k in [A, B, C] {
        assert_eq!(a.account_of(k), k);
        assert!(a.publisher(Some(k)).is_ok(), "{k} stays confirmed");
    }
    assert_eq!(a.view(C).address, a.view(A).address);
    assert_eq!(a.keys_with(ADA), 2);
}

/// The addresses are sealed to the account's name, so what renames an account needs the keys; what does not, does not.
#[test]
fn without_the_email_keys_nothing_is_half_done() {
    let d = tempfile::tempdir().unwrap();
    let (a, t) = open(d.path());
    confirm(&a, A, ADA);
    link(&a, A, B).unwrap();
    settle(&a, &t);
    let (a, _) = open_with(d.path(), "", "", true);
    let before = file(d.path());
    assert_eq!(code(a.remove_key(B, A)), (503, "unavailable"));
    assert_eq!(code(a.unlink_all(true)), (503, "unavailable"));
    assert_eq!(file(d.path()), before);
    a.remove_key(A, B).unwrap();
    // another key (the old one is lost): the account stays confirmed, and shows no address
    let d = tempfile::tempdir().unwrap();
    let (a, _) = open(d.path());
    confirm(&a, A, ADA);
    link(&a, A, B).unwrap();
    let (a, _) = open_with(d.path(), &format!("k9:{}", K1.replace('1', "9")), M, true);
    a.remove_key(B, A).unwrap();
    assert!(a.publisher(Some(B)).is_ok() && a.view(B).address.is_none());
}

#[test]
fn two_approvals_at_once_link_once() {
    let d = tempfile::tempdir().unwrap();
    let (a, _) = open(d.path());
    let a = Arc::new(a);
    let (c, _) = a.link_start(A).unwrap();
    let seen = a.link_open(B, B, &c, &none).unwrap().digest();
    a.link_accept(B, B, &c, &seen, &none).unwrap();
    let hs: Vec<_> = (0..4)
        .map(|_| {
            let (a, seen) = (a.clone(), seen.clone());
            std::thread::spawn(move || a.link_approve(A, &seen, &none).is_ok())
        })
        .collect();
    assert_eq!(hs.into_iter().map(|h| h.join().unwrap()).filter(|ok| *ok).count(), 1);
}
