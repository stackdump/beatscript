use super::*;
use std::sync::atomic::{AtomicI64, Ordering};

pub(super) const K1: &str = "1111111111111111111111111111111111111111111111111111111111111111";
pub(super) const K2: &str = "2222222222222222222222222222222222222222222222222222222222222222";
pub(super) const M: &str = "3333333333333333333333333333333333333333333333333333333333333333";
const A: &str = "ed25519:aaaa";
const B: &str = "ed25519:bbbb";
pub(super) const ADA: &str = "Ada.Tester@mail.example.org";

struct Null;
impl mail::Mailer for Null {
    fn send(&self, _: &mail::Message) -> Result<(), mail::Failed> {
        Ok(())
    }
}

/// Accounts on `dir`, with a clock the test moves.
pub(super) fn open_with(dir: &std::path::Path, keys: &str, mac: &str, mailer: bool) -> (Accounts, Arc<AtomicI64>) {
    let mut a = Accounts::open(Config {
        data: dir.into(),
        public_url: "https://site.example/".into(),
        secrets: Secrets::parse(keys, mac),
        mailer: if mailer { Ok(Arc::new(Null)) } else { Err("no mail sender is configured (-mail-command)".into()) },
    });
    let t = Arc::new(AtomicI64::new(1_800_000_000));
    let t2 = t.clone();
    a.now = Box::new(move || t2.load(Ordering::SeqCst));
    (a, t)
}

pub(super) fn open(dir: &std::path::Path) -> (Accounts, Arc<AtomicI64>) {
    open_with(dir, &format!("k1:{K1}"), M, true)
}

pub(super) fn code<T>(r: Result<T, Refusal>) -> (u16, &'static str) {
    r.err().map_or((200, "ok"), |e| (e.status, e.code))
}

pub(super) fn file(dir: &std::path::Path) -> String {
    std::fs::read_to_string(dir.join(FILE)).unwrap_or_default()
}

#[test]
fn only_a_confirmed_account_may_publish() {
    let d = tempfile::tempdir().unwrap();
    let (a, _) = open(d.path());
    assert_eq!(code(a.publisher(None)), (401, "auth_required"));
    assert_eq!(code(a.publisher(Some(""))), (401, "auth_required"));
    let e = a.publisher(Some(A)).unwrap_err();
    assert_eq!((e.status, e.code, e.confirm_url.as_deref()), (403, "confirm_email", Some("https://site.example/confirm-email")));
    let l = a.ask(A, "ip", ADA).unwrap().unwrap();
    assert_eq!(l.to(), ADA);
    assert_eq!(code(a.publisher(Some(A))), (403, "confirm_email"), "asking is not confirming");
    a.confirm("ip", l.token()).unwrap();
    assert!(a.publisher(Some(A)).is_ok());
    assert_eq!(code(a.publisher(Some(B))), (403, "confirm_email"));
    // and after a restart
    assert!(open(d.path()).0.publisher(Some(A)).is_ok());
}

#[test]
fn a_link_works_once_for_thirty_minutes_and_a_new_one_replaces_it() {
    let d = tempfile::tempdir().unwrap();
    let (a, t) = open(d.path());
    let first = a.ask(A, "ip", ADA).unwrap().unwrap();
    let second = a.ask(A, "ip", ADA).unwrap().unwrap();
    assert_eq!(code(a.confirm("ip", first.token())), (410, "link_expired"), "replaced");
    assert_eq!(code(a.confirm("ip", "")), (410, "link_expired"));
    t.fetch_add(LINK_TTL - 1, Ordering::SeqCst);
    a.confirm("ip", second.token()).unwrap();
    assert_eq!(code(a.confirm("ip", second.token())), (410, "link_expired"), "used");
    let late = a.ask(B, "ip", ADA).unwrap().unwrap();
    t.fetch_add(LINK_TTL, Ordering::SeqCst);
    assert_eq!(code(a.confirm("ip", late.token())), (410, "link_expired"), "expired");
    assert_eq!(code(a.publisher(Some(B))), (403, "confirm_email"));
}

#[test]
fn an_unconfirmed_address_is_deleted_when_its_link_expires() {
    let d = tempfile::tempdir().unwrap();
    let (a, t) = open(d.path());
    a.ask(A, "ip", ADA).unwrap();
    assert!(file(d.path()).contains(A));
    a.sweep();
    assert!(file(d.path()).contains(A), "not before");
    t.fetch_add(LINK_TTL, Ordering::SeqCst);
    assert_eq!(a.view(A).pending, None);
    a.sweep();
    assert_eq!(file(d.path()), r#"{"version":1,"accounts":{}}"#);
}

#[test]
fn the_file_has_no_address_and_no_token_and_nothing_a_plain_hash_would_give() {
    let d = tempfile::tempdir().unwrap();
    let (a, _) = open(d.path());
    let l = a.ask(A, "ip", ADA).unwrap().unwrap();
    let check = |s: &str| {
        let low = s.to_lowercase();
        // each needle is too long, or has a character ('.', '@') that hex and base64url do not, to turn up by chance in the
        // file's random nonces, MACs and digests: a bare "ada" did, in the hex of a token's digest (CI run 52902419810)
        for no in ["ada.", "tester", "@mail", "example.org", &hex::encode(Sha256::digest(ADA)), &hex::encode(Sha256::digest(ADA.to_lowercase())), &l.token().to_lowercase(), K1, M] {
            assert!(!low.contains(no), "{no} is in {s}");
        }
    };
    check(&file(d.path()));
    a.confirm("ip", l.token()).unwrap();
    check(&file(d.path()));
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(std::fs::metadata(d.path().join(FILE)).unwrap().permissions().mode() & 0o777, 0o600);
    // the owner sees a masked one
    assert_eq!(a.view(A), View { confirmed: true, address: Some("A…@m….org".into()), pending: None, pending_expires: None, delivery: None });
}

#[test]
fn another_key_a_changed_record_or_another_account_does_not_open() {
    let s = Secrets::parse(&format!("k1:{K1}"), M).unwrap();
    let x = s.seal(A, ADA);
    assert_eq!(s.open(A, &x).as_deref(), Some(ADA));
    assert_ne!(x.nonce, s.seal(A, ADA).nonce, "a fresh nonce a record");
    assert_eq!(s.open(B, &x), None, "the account is bound");
    assert_eq!(Secrets::parse(&format!("k1:{K2}"), M).unwrap().open(A, &x), None, "another key under the same id");
    let flip = |v: &str| {
        let mut b = B64.decode(v).unwrap();
        b[0] ^= 1;
        B64.encode(b)
    };
    assert_eq!(s.open(A, &Sealed { data: flip(&x.data), ..x.clone() }), None);
    assert_eq!(s.open(A, &Sealed { nonce: flip(&x.nonce), ..x.clone() }), None);
    assert_eq!(s.open(A, &Sealed { key: "k2".into(), ..x.clone() }), None);
    // rotation: the new key seals, the old one still opens what it sealed
    let r = Secrets::parse(&format!("k2:{K2}, k1:{K1}"), M).unwrap();
    assert_eq!(r.open(A, &x).as_deref(), Some(ADA));
    assert_eq!(r.seal(A, ADA).key, "k2");
}

#[test]
fn losing_the_key_leaves_the_account_confirmed() {
    let d = tempfile::tempdir().unwrap();
    let (a, _) = open(d.path());
    let l = a.ask(A, "ip", ADA).unwrap().unwrap();
    a.confirm("ip", l.token()).unwrap();
    let (a, _) = open_with(d.path(), &format!("new:{K2}"), M, true);
    assert!(a.publisher(Some(A)).is_ok());
    assert_eq!(a.view(A), View { confirmed: true, address: None, pending: None, pending_expires: None, delivery: None });
}

#[test]
fn a_missing_key_or_sender_closes_publishing_and_confirmation_for_everyone() {
    let d = tempfile::tempdir().unwrap();
    let (a, _) = open(d.path());
    let l = a.ask(A, "ip", ADA).unwrap().unwrap();
    a.confirm("ip", l.token()).unwrap();
    let keys = format!("k1:{K1}");
    let before = file(d.path());
    for (k, m, mailer, says) in [("", M, true, "EMAIL_KEYS"), (keys.as_str(), "", true, "EMAIL_MAC_KEY"), (&keys, K1, true, "must not be"), (&keys, M, false, "no mail sender")] {
        let (a, _) = open_with(d.path(), k, m, mailer);
        let why = a.closed().unwrap();
        assert!(why.contains(says) && !why.contains(K1), "{why}");
        for uid in [A, B] {
            let e = a.publisher(Some(uid)).unwrap_err();
            assert_eq!((e.status, e.code), (503, "publishing_unavailable"));
            assert!(e.message.contains("not set up") && !e.message.contains("KEY"), "{}", e.message);
        }
        assert_eq!(code(a.ask(B, "ip", ADA)), (503, "publishing_unavailable"));
        assert_eq!(code(a.confirm("ip", "x")), (503, "publishing_unavailable"));
        assert_eq!(file(d.path()), before);
    }
    assert!(open(d.path()).0.publisher(Some(A)).is_ok(), "set again, it is open again, and the account is still confirmed");
}

#[test]
fn a_store_from_a_later_server_is_closed_and_not_written_over() {
    let d = tempfile::tempdir().unwrap();
    let later = format!(r#"{{"version":{},"accounts":{{"{A}":{{"confirmed":5,"something":1}}}}}}"#, VERSION + 1);
    std::fs::write(d.path().join(FILE), &later).unwrap();
    let (a, _) = open(d.path());
    assert!(a.closed().is_some_and(|w| w.contains("later")));
    assert_eq!(code(a.publisher(Some(A))), (503, "publishing_unavailable"));
    assert_eq!(code(a.ask(A, "ip", ADA).map(|_| ())), (503, "publishing_unavailable"));
    a.sweep();
    assert_eq!(file(d.path()), later);
}

#[test]
fn a_store_that_does_not_read_is_closed_and_not_written_over() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join(FILE), "{\"accounts\": [").unwrap();
    let (a, _) = open(d.path());
    assert!(a.closed().unwrap().contains("does not parse"));
    assert_eq!(code(a.ask(A, "ip", ADA)), (503, "publishing_unavailable"));
    assert_eq!(code(a.delete(A)), (503, "publishing_unavailable"));
    assert_eq!(file(d.path()), "{\"accounts\": [");
}

#[test]
fn two_keys_confirm_one_address_and_neither_is_told() {
    let d = tempfile::tempdir().unwrap();
    let (a, _) = open(d.path());
    let la = a.ask(A, "ip1", ADA).unwrap().unwrap();
    a.confirm("ip1", la.token()).unwrap();
    let lb = a.ask(B, "ip2", &ADA.to_uppercase()).unwrap().unwrap();
    // B's view is what it would be for an address nobody has
    let v = a.view(B);
    assert_eq!((v.confirmed, v.address, v.pending.as_deref()), (false, None, Some("A…@M….ORG")));
    a.confirm("ip2", lb.token()).unwrap();
    assert!(a.publisher(Some(A)).is_ok() && a.publisher(Some(B)).is_ok());
    assert_eq!(a.keys_with(ADA), 2, "one address by its HMAC, in either case");
    // separate accounts: deleting one leaves the other
    a.delete(A).unwrap();
    assert_eq!(code(a.publisher(Some(A))), (403, "confirm_email"));
    assert!(a.publisher(Some(B)).is_ok() && !file(d.path()).contains(A));
    assert_eq!(a.keys_with(ADA), 1);
}

#[test]
fn ten_accounts_an_address_counted_at_the_button() {
    let d = tempfile::tempdir().unwrap();
    let (mut a, _) = open(d.path());
    // (the hourly limit on emails to one address is another test's: here every link is wanted)
    a.by_address = Mutex::new(Limiter::new(100, Duration::from_secs(3600)));
    let ask = |i: usize| a.ask(&format!("u{i}"), &format!("ip{i}"), ADA).unwrap().unwrap();
    for i in 1..MAX_PER_ADDRESS {
        a.confirm(&format!("ip{i}"), ask(i).token()).unwrap();
    }
    // two links for the last place, pressed at once: one gets it
    let (x, y) = (ask(10), ask(11));
    let got: Vec<bool> = std::thread::scope(|s| {
        let h: Vec<_> = [&x, &y].map(|l| s.spawn(|| a.confirm("both", l.token()).is_ok())).into_iter().collect();
        h.into_iter().map(|h| h.join().unwrap()).collect()
    });
    assert_eq!(got.iter().filter(|g| **g).count(), 1, "{got:?}");
    assert_eq!(a.keys_with(ADA), MAX_PER_ADDRESS);
    // asking says nothing about it; the button does, and the link is not spent
    let (left, link) = if got[0] { ("u11", &y) } else { ("u10", &x) };
    assert!(a.view(left).pending.is_some());
    let e = a.confirm("z", link.token()).unwrap_err();
    assert_eq!((e.status, e.code), (409, "email_full"));
    assert!(e.message.contains("on 11 keys, and the most is 10"), "{}", e.message);
    // a place freed by deleting an account, and by changing an address
    a.delete("u1").unwrap();
    a.confirm("z", link.token()).unwrap();
    let moved = a.ask("u2", "ip2", "new@other.example").unwrap().unwrap();
    a.confirm("ip2", moved.token()).unwrap();
    a.confirm("z", ask(12).token()).unwrap();
    assert_eq!(code(a.confirm("z", ask(13).token())), (409, "email_full"));
    // an account that confirms its own address again does not count itself
    a.confirm("z", ask(12).token()).unwrap();
}

#[test]
fn limits_by_account_network_address_and_silently_by_email_address() {
    let d = tempfile::tempdir().unwrap();
    let (a, _) = open(d.path());
    for i in 0..PER_ACCOUNT {
        a.ask(A, &format!("ip{i}"), &format!("n{i}@mail.example.org")).unwrap();
    }
    assert_eq!(code(a.ask(A, "ip9", "n9@mail.example.org")), (429, "rate_limited"));
    // one address, many accounts: no more mail, the same answer and the same state
    for i in 0..PER_ADDRESS {
        assert!(a.ask(&format!("u{i}"), &format!("jp{i}"), ADA).unwrap().is_some());
    }
    assert!(a.ask("u9", "jp9", &ADA.to_lowercase()).unwrap().is_none());
    assert!(a.view("u9").pending.is_some());
    // one network address
    for i in 0..PER_IP {
        a.ask(&format!("w{i}"), "one", &format!("w{i}@mail.example.org")).unwrap();
    }
    let e = a.ask("w99", "one", "w99@mail.example.org").err().unwrap();
    assert!(e.code == "rate_limited" && e.retry_after > 0);
    for _ in 0..CONFIRM_PER_IP {
        assert_eq!(code(a.confirm("guess", "x")), (410, "link_expired"));
    }
    assert_eq!(code(a.confirm("guess", "x")), (429, "rate_limited"));
}

#[test]
fn a_change_of_address_keeps_the_account_confirmed_meanwhile() {
    let d = tempfile::tempdir().unwrap();
    let (a, t) = open(d.path());
    let l = a.ask(A, "ip", ADA).unwrap().unwrap();
    a.confirm("ip", l.token()).unwrap();
    a.ask(A, "ip", "new@other.example").unwrap();
    let v = a.view(A);
    assert_eq!((v.confirmed, v.address.as_deref(), v.pending.as_deref()), (true, Some("A…@m….org"), Some("n…@o….example")));
    assert!(a.publisher(Some(A)).is_ok());
    t.fetch_add(LINK_TTL, Ordering::SeqCst);
    a.sweep();
    assert_eq!(a.view(A).address.as_deref(), Some("A…@m….org"), "not confirmed: the old one stays");
    let l = a.ask(A, "ip", "new@other.example").unwrap().unwrap();
    a.confirm("ip", l.token()).unwrap();
    assert_eq!((a.view(A).address.as_deref(), a.keys_with(ADA)), (Some("n…@o….example"), 0));
}

#[test]
fn addresses() {
    for ok in ["a@b.co", " ada+tag@mail.example.org ", "x_y@sub.site.example"] {
        assert!(clean_email(ok).is_some(), "{ok}");
    }
    for no in ["", "a", "a@b", "@b.co", "a@b..co", "a@.co", "a b@c.co", "a@b.co\nBcc: x@y.co", "a@b.co,c@d.co", "<a@b.co>", "a@b@c.co", "-t@b.co", ".a@b.co", "é@b.co", "a@-b.co"] {
        assert!(clean_email(no).is_none(), "{no:?}");
    }
}

/// A sender that answers as the test says, and counts.
struct Says(Mutex<Vec<Result<(), mail::Failed>>>, Arc<AtomicI64>);
impl mail::Mailer for Says {
    fn send(&self, _: &mail::Message) -> Result<(), mail::Failed> {
        self.1.fetch_add(1, Ordering::SeqCst);
        self.0.lock().unwrap().pop().unwrap_or(Ok(()))
    }
}

fn no(unsure: bool) -> Result<(), mail::Failed> {
    Err(mail::Failed { log: "x".into(), unsure })
}

fn with_mailer(dir: &std::path::Path, says: Vec<Result<(), mail::Failed>>) -> (Accounts, Arc<AtomicI64>, Arc<AtomicI64>) {
    let (mut a, t) = open(dir);
    let n = Arc::new(AtomicI64::new(0));
    a.mailer = Ok(Arc::new(Says(Mutex::new(says), n.clone())));
    (a, t, n)
}

fn count(dir: &std::path::Path) -> u64 {
    serde_json::from_slice::<serde_json::Value>(&std::fs::read(dir.join(MAIL_COUNT)).unwrap()).unwrap()["sent"].as_u64().unwrap()
}

#[test]
fn a_failed_email_is_told_and_does_not_count() {
    let d = tempfile::tempdir().unwrap();
    // (taken from the end)
    let (a, _, _) = with_mailer(d.path(), vec![Ok(()), no(true), no(false), no(false), no(false), no(false)]);
    let delivery = || a.view(A).delivery;
    assert_eq!(delivery(), None);
    for i in 0..4 {
        // more than an address has an hour: those that were not sent are given back
        let l = a.ask(A, "ip", ADA).unwrap().unwrap_or_else(|| panic!("{i}"));
        assert_eq!((delivery(), count(d.path())), (Some(Delivery::Sending), 1));
        a.send(&l, A);
        assert_eq!((delivery(), count(d.path())), (Some(Delivery::Failed), 0));
        assert!(a.view(A).pending.is_some());
    }
    // one that may have gone out counts, and its link works
    let l = a.ask(B, "ip", ADA).unwrap().unwrap();
    a.send(&l, B);
    assert_eq!((a.view(B).delivery, count(d.path())), (Some(Delivery::Failed), 1));
    a.confirm("ip", l.token()).unwrap();
    assert_eq!(a.view(B).delivery, None, "nothing waits");
    let l = a.ask(A, "ip", ADA).unwrap().unwrap();
    a.send(&l, A);
    assert_eq!((delivery(), count(d.path())), (Some(Delivery::Sent), 2));
    // the count is a number and nothing else
    let kept = std::fs::read_to_string(d.path().join(MAIL_COUNT)).unwrap();
    assert!(kept.bytes().all(|b| b.is_ascii_digit() || br#"{}":,daysent"#.contains(&b)), "{kept}");
}

#[test]
fn the_site_stops_for_the_day_and_says_so() {
    let d = tempfile::tempdir().unwrap();
    let (mut a, t, sent) = with_mailer(d.path(), vec![]);
    a.mail_per_day = 3;
    let ask = |a: &Accounts, i: usize| a.ask(&format!("ed25519:{i}"), &format!("ip{i}"), &format!("x{i}@mail.example.org")).map(|l| l.expect("a letter"));
    for i in 0..3 {
        a.send(&ask(&a, i).unwrap(), &format!("ed25519:{i}"));
    }
    let e = ask(&a, 3).err().unwrap();
    assert_eq!((e.status, e.code), (429, "mail_limit"));
    assert!(e.message.contains("midnight UTC"));
    assert_eq!(e.retry_after as i64, 86_400 - t.load(Ordering::SeqCst).rem_euclid(86_400));
    assert!(a.view("ed25519:3").pending.is_none(), "nothing was kept");
    // whoever asks and whatever for: an address that is on an account is answered alike
    assert_eq!(code(a.ask("ed25519:4", "ip4", "x0@mail.example.org")), (429, "mail_limit"));
    // a restart does not start the day again; midnight does
    let (mut b, t, _) = with_mailer(d.path(), vec![]);
    b.mail_per_day = 3;
    assert_eq!(code(ask(&b, 5)), (429, "mail_limit"));
    t.fetch_add(e.retry_after as i64, Ordering::SeqCst);
    assert!(ask(&b, 6).is_ok());
    assert_eq!(sent.load(Ordering::SeqCst), 3);
}

#[test]
fn the_days_last_email_goes_to_one() {
    let d = tempfile::tempdir().unwrap();
    let (mut a, _, _) = with_mailer(d.path(), vec![]);
    a.mail_per_day = 1;
    let a = &a;
    let got: usize = std::thread::scope(|s| {
        let h: Vec<_> = (0..8).map(|i| s.spawn(move || a.ask(&format!("ed25519:{i}"), &format!("ip{i}"), &format!("x{i}@mail.example.org")).is_ok() as usize)).collect();
        h.into_iter().map(|h| h.join().unwrap()).sum()
    });
    assert_eq!(got, 1);
}

#[test]
fn one_network_address_cannot_use_up_the_day() {
    let d = tempfile::tempdir().unwrap();
    let (a, _, _) = with_mailer(d.path(), vec![]);
    assert!(PER_IP_DAY * 2 < MAIL_PER_DAY as usize && MAIL_PER_DAY < 100 && MAIL_PER_DAY * 31 < 3000, "under Resend's free plan");
    let mut n = 0;
    for i in 0..PER_IP_DAY + 5 {
        // (the hourly limit is another test's)
        *a.by_ip.lock().unwrap() = Limiter::new(PER_IP, Duration::from_secs(3600));
        n += a.ask(&format!("ed25519:{i}"), "ip", &format!("x{i}@mail.example.org")).is_ok() as usize;
    }
    assert_eq!(n, PER_IP_DAY);
}
