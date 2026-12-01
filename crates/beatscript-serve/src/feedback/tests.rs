//! Feedback: signing is optional, a bad signature is refused, limits are tighter without a key, and the store is
//! private and apart from the programs.

use super::*;
use crate::authsvc::sig::tests::{eth_key, personal_sign};
use ed25519_dalek::Signer;

fn tmp(n: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("btwfeedback-{n}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn fb(n: &str) -> (Feedback, PathBuf) {
    let d = tmp(n);
    (Feedback::new(d.join("feedback"), "owner1"), d)
}

fn input(text: &str) -> Input {
    Input { kind: "bug".into(), text: text.into(), client: Some("web".into()), ..Default::default() }
}

fn ed_key(seed: u8) -> (ed25519_dalek::SigningKey, String) {
    let sk = ed25519_dalek::SigningKey::from_bytes(&[seed; 32]);
    let a = hex::encode(sk.verifying_key().to_bytes());
    (sk, a)
}

fn signed_ed(sk: &ed25519_dalek::SigningKey, addr: &str, mut i: Input, ts: i64) -> Input {
    let msg = message(&i.kind, i.cid.as_deref(), ts, &i.text);
    i.sig = Some(Sig { typ: "ed25519".into(), address: addr.into(), signature: hex::encode(sk.sign(msg.as_bytes()).to_bytes()), ts });
    i
}

fn stored(f: &Feedback) -> Vec<Value> {
    f.ids().iter().filter_map(|i| f.load(i)).collect()
}

#[test]
fn unsigned_is_accepted_and_marked_unsigned() {
    let (f, _) = fb("unsigned");
    let r = f.submit(input("the kick clips"), &None, "1.2.3.4").unwrap();
    assert_eq!((r["signed"].clone(), r["proof"].clone(), r["key_id"].clone()), (json!(false), json!("none"), Value::Null));
    let rows = stored(&f);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["signed"], false);
    assert!(rows[0].get("key_id").is_none(), "an unsigned row carries no key id");
    assert_eq!(rows[0]["status"], "new");
    assert_eq!(rows[0]["text"], "the kick clips");
}

#[test]
fn an_ed25519_signature_signs_it_and_the_key_id_is_stored() {
    let (f, _) = fb("ed");
    let (sk, addr) = ed_key(7);
    let i = signed_ed(&sk, &addr, input("please add a swing knob"), unix_now());
    let r = f.submit(i, &None, "1.2.3.4").unwrap();
    assert_eq!((r["signed"].clone(), r["proof"].clone()), (json!(true), json!("signature")));
    assert_eq!(r["key_id"], format!("ed25519:{addr}"));
    let row = &stored(&f)[0];
    assert_eq!((row["signed"].clone(), row["key_id"].clone(), row["proof"].clone()), (json!(true), json!(format!("ed25519:{addr}")), json!("signature")));
}

#[test]
fn a_wallet_signature_signs_it_too() {
    let (f, _) = fb("eth");
    let (sk, addr) = eth_key(3);
    let mut i = input("wallet user here");
    let ts = unix_now();
    let sig = personal_sign(&sk, &message(&i.kind, None, ts, &i.text));
    i.sig = Some(Sig { typ: "eth".into(), address: addr.clone(), signature: sig, ts });
    let r = f.submit(i, &None, "9.9.9.9").unwrap();
    assert_eq!(r["key_id"], format!("eip155:{addr}"));
    assert_eq!(r["signed"], true);
}

#[test]
fn a_bad_signature_is_refused_not_downgraded() {
    let (f, _) = fb("bad");
    let (sk, addr) = ed_key(7);
    let (_, other) = ed_key(8);
    // signed over other text
    let mut i = signed_ed(&sk, &addr, input("original"), unix_now());
    i.text = "changed after signing".into();
    assert_eq!(f.submit(i, &None, "1.1.1.1").unwrap_err().code, "bad_signature");
    // signed by one key, claimed by another
    let i = signed_ed(&sk, &other, input("claimed"), unix_now());
    assert_eq!(f.submit(i, &None, "1.1.1.1").unwrap_err().status, 401);
    // the kind and the cid are signed too
    let mut i = signed_ed(&sk, &addr, input("kind swap"), unix_now());
    i.kind = "request".into();
    assert_eq!(f.submit(i, &None, "1.1.1.1").unwrap_err().code, "bad_signature");
    // a stale or future timestamp
    let i = signed_ed(&sk, &addr, input("old"), unix_now() - 3 * SKEW);
    assert_eq!(f.submit(i, &None, "1.1.1.1").unwrap_err().code, "bad_signature");
    // not an address at all
    let mut i = input("junk");
    i.sig = Some(Sig { typ: "ed25519".into(), address: "nothex".into(), signature: "00".into(), ts: unix_now() });
    assert_eq!(f.submit(i, &None, "1.1.1.1").unwrap_err().status, 400);
    // a small-order key is not an identity
    let mut i = input("small order");
    i.sig = Some(Sig { typ: "ed25519".into(), address: "0".repeat(64), signature: "00".repeat(64), ts: unix_now() });
    assert_eq!(f.submit(i, &None, "1.1.1.1").unwrap_err().status, 400);
    // a bad signature, even with a good session behind it, is refused
    let mut i = signed_ed(&sk, &addr, input("session but bad sig"), unix_now());
    i.text = "tampered".into();
    assert!(f.submit(i, &Some(format!("ed25519:{addr}")), "1.1.1.1").is_err());
    assert!(stored(&f).is_empty(), "nothing refused is stored");
}

#[test]
fn the_same_signed_submission_cannot_be_replayed() {
    let (f, _) = fb("replay");
    let (sk, addr) = ed_key(5);
    let i = signed_ed(&sk, &addr, input("once"), unix_now());
    f.submit(i.clone(), &None, "1.1.1.1").unwrap();
    assert_eq!(f.submit(i, &None, "1.1.1.1").unwrap_err().code, "replay");
    assert_eq!(stored(&f).len(), 1);
}

#[test]
fn a_signed_in_session_signs_it_automatically() {
    let (f, _) = fb("session");
    let uid = format!("ed25519:{}", "ab".repeat(32));
    let r = f.submit(input("from the mcp"), &Some(uid.clone()), "2.2.2.2").unwrap();
    assert_eq!((r["signed"].clone(), r["proof"].clone(), r["key_id"].clone()), (json!(true), json!("session"), json!(uid)));
}

#[test]
fn unsigned_is_limited_more_tightly_by_hashed_address() {
    let (f, _) = fb("limits");
    for n in 0..3 {
        f.submit(input(&format!("a{n}")), &None, "5.5.5.5").unwrap();
    }
    let e = f.submit(input("a3"), &None, "5.5.5.5").unwrap_err();
    assert_eq!((e.status, e.code.as_str()), (429, "rate_limited"));
    assert!(e.retry_after >= 1);
    // another address is its own bucket
    f.submit(input("b"), &None, "6.6.6.6").unwrap();
    // a signed key from the blocked address still gets through, up to its own larger limit (10 an hour)
    let (sk, addr) = ed_key(1);
    for n in 0..10 {
        let i = signed_ed(&sk, &addr, input(&format!("s{n}")), unix_now());
        // the any-address ceiling is 30 an hour, so use fresh addresses
        f.submit(i, &None, &format!("7.7.7.{n}")).unwrap();
    }
    let i = signed_ed(&sk, &addr, input("s10"), unix_now());
    assert_eq!(f.submit(i, &None, "8.8.8.8").unwrap_err().status, 429, "a key is limited per key id");
    // a second key is not affected
    let (sk2, a2) = ed_key(2);
    f.submit(signed_ed(&sk2, &a2, input("other key"), unix_now()), &None, "8.8.8.8").unwrap();
}

#[test]
fn unsigned_has_a_daily_ceiling_across_addresses_and_every_address_an_hourly_one() {
    let d = tmp("ceil");
    let f = Feedback::with_limits(d.join("feedback"), "", (10, 3, 4, 5));
    for n in 0..4 {
        f.submit(input(&format!("u{n}")), &None, &format!("10.0.0.{n}")).unwrap();
    }
    assert_eq!(f.submit(input("u4"), &None, "10.0.0.9").unwrap_err().code, "rate_limited", "the daily unsigned ceiling");
    // signed ones are not counted in it
    let (sk, addr) = ed_key(4);
    f.submit(signed_ed(&sk, &addr, input("still ok"), unix_now()), &None, "10.0.0.20").unwrap();
    // one address can send at most 5 of anything an hour
    let f = Feedback::with_limits(d.join("fb2"), "", (50, 50, 50, 5));
    for n in 0..5 {
        f.submit(input(&format!("x{n}")), &None, "11.0.0.1").unwrap();
    }
    assert_eq!(f.submit(input("x5"), &None, "11.0.0.1").unwrap_err().status, 429);
}

#[test]
fn no_address_user_agent_or_cookie_is_stored_and_the_hash_is_not_stable() {
    let (f, d) = fb("noip");
    f.submit(input("private enough"), &None, "203.0.113.77").unwrap();
    for e in std::fs::read_dir(d.join("feedback")).unwrap() {
        let b = std::fs::read_to_string(e.unwrap().path()).unwrap();
        assert!(!b.contains("203.0.113.77") && !b.to_lowercase().contains("ip"), "{b}");
        let _: Value = serde_json::from_str(&b).unwrap();
    }
    let g = Feedback::new(d.join("other"), "");
    assert_ne!(f.ip_key("203.0.113.77"), g.ip_key("203.0.113.77"), "the salt is per process");
    assert_eq!(f.ip_key("203.0.113.77"), f.ip_key("203.0.113.77"));
}

#[test]
fn storage_is_private_and_apart_from_the_programs() {
    let (f, d) = fb("store");
    std::fs::create_dir_all(d.join("programs")).unwrap();
    f.submit(input("one"), &None, "1.0.0.1").unwrap();
    use std::os::unix::fs::PermissionsExt;
    let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&d.join("feedback")), 0o700);
    let file = std::fs::read_dir(d.join("feedback")).unwrap().next().unwrap().unwrap().path();
    assert_eq!(mode(&file), 0o600);
    assert_eq!(std::fs::read_dir(d.join("programs")).unwrap().count(), 0, "nothing lands in the program store");
    assert!(f.dir().ends_with("feedback") && !f.dir().starts_with(d.join("programs")));
}

#[test]
fn validation() {
    let (f, _) = fb("valid");
    let mut i = input("x");
    i.kind = "praise".into();
    assert_eq!(f.submit(i, &None, "1.0.0.1").unwrap_err().status, 400);
    assert_eq!(f.submit(input("   \n "), &None, "1.0.0.1").unwrap_err().status, 400);
    assert_eq!(f.submit(input(&"y".repeat(MAX_TEXT + 1)), &None, "1.0.0.1").unwrap_err().status, 400);
    let mut i = input("x");
    i.cid = Some("not-a-cid".into());
    assert_eq!(f.submit(i, &None, "1.0.0.1").unwrap_err().status, 400);
    let mut i = input("x");
    i.client = Some("toaster".into());
    assert_eq!(f.submit(i, &None, "1.0.0.1").unwrap_err().status, 400);
    // controls are dropped, kind is case-folded, a bare empty optional is none
    let mut i = input("a\u{7}b\r\nc");
    i.kind = " BUG ".into();
    i.cid = Some(String::new());
    f.submit(i, &None, "1.0.0.2").unwrap();
    let r = &stored(&f)[0];
    assert_eq!((r["text"].as_str(), r["kind"].as_str()), (Some("ab\nc"), Some("bug")));
    assert!(r.get("cid").is_none());
}

#[test]
fn the_program_cid_is_kept_when_given_and_is_part_of_what_is_signed() {
    let (f, _) = fb("cid");
    let cid = "z4EBG9j".to_string() + &"a".repeat(40);
    if !crate::mcp::tools::is_cid(&cid) {
        return; // the CID shape is the checker's; this test only needs one that passes
    }
    let (sk, addr) = ed_key(6);
    let mut i = input("this one clips");
    i.cid = Some(cid.clone());
    let i = signed_ed(&sk, &addr, i, unix_now());
    f.submit(i.clone(), &None, "1.0.0.3").unwrap();
    assert_eq!(stored(&f)[0]["cid"], cid.as_str());
    let mut j = signed_ed(&sk, &addr, input("this one clips"), unix_now());
    j.cid = Some(cid);
    assert_eq!(f.submit(j, &None, "1.0.0.4").unwrap_err().code, "bad_signature", "a cid added after signing is refused");
}

#[test]
fn the_owner_lists_filters_triages_deletes_and_purges() {
    let (f, d) = fb("admin");
    let (sk, addr) = ed_key(9);
    f.submit(input("unsigned bug"), &None, "1.0.1.1").unwrap();
    f.submit(signed_ed(&sk, &addr, Input { kind: "request".into(), ..input("signed request") }, unix_now()), &None, "1.0.1.2").unwrap();
    let all = f.act("list", &json!({})).unwrap();
    assert_eq!(all["count"], 2);
    assert_eq!(all["counts"], json!({"total": 2, "new": 2, "signed": 1, "unsigned": 1}));
    assert_eq!(f.act("list", &json!({"signed": "true"})).unwrap()["feedback"][0]["text"], "signed request");
    assert_eq!(f.act("list", &json!({"signed": false})).unwrap()["feedback"][0]["text"], "unsigned bug");
    assert_eq!(f.act("list", &json!({"kind": "request"})).unwrap()["count"], 1);
    let id = all["feedback"][0]["id"].as_str().unwrap().to_string();
    assert_eq!(f.act("status", &json!({"id": id, "status": "triaged"})).unwrap()["status"], "triaged");
    assert_eq!(f.act("list", &json!({"status": "triaged"})).unwrap()["count"], 1);
    assert_eq!(f.act("list", &json!({"since": id})).unwrap()["count"], 0, "since is exclusive");
    assert!(f.act("status", &json!({"id": id, "status": "bogus"})).is_err());
    assert!(f.act("get", &json!({"id": "../../etc/passwd"})).is_err(), "an id is never a path");
    assert_eq!(f.act("get", &json!({"id": id})).unwrap()["status"], "triaged");
    assert_eq!(f.act("delete", &json!({"id": id})).unwrap()["deleted"], true);
    assert_eq!(f.act("delete", &json!({"id": id})).unwrap_err().status, 404);
    // retention: an old one is erased by a purge, a new one is not
    let old = format!("fb_{}_deadbeef", unix_now() - 400 * 86400);
    f.save(&json!({"id": old, "received": "2025-01-01T00:00:00Z", "kind": "bug", "text": "ancient", "signed": false, "proof": "none", "status": "new", "client": "web"})).unwrap();
    assert_eq!(f.act("purge", &json!({})).unwrap()["purged"], 1);
    assert_eq!(f.act("list", &json!({})).unwrap()["count"], 1);
    // a new process purges what is past retention at start
    f.save(&json!({"id": old, "received": "x", "kind": "bug", "text": "ancient", "signed": false, "proof": "none", "status": "new", "client": "web"})).unwrap();
    let g = Feedback::new(d.join("feedback"), "owner1");
    assert_eq!(g.act("list", &json!({})).unwrap()["count"], 1);
    assert!(g.is_owner("owner1") && !g.is_owner("someone") && !g.is_owner(""));
}

#[test]
fn the_body_is_strict() {
    assert!(input_from(&json!({"kind": "bug", "text": "t", "extra": 1})).is_err());
    assert!(input_from(&json!({"kind": 1, "text": "t"})).is_err());
    assert!(input_from(&json!([1])).is_err());
    assert!(input_from(&json!({"kind": "bug", "text": "t", "sig": {"type": "ed25519"}})).is_err());
    let i = input_from(&json!({"kind": "bug", "text": "t", "sig": {"type": "ed25519", "address": "a", "signature": "b", "ts": 5}})).unwrap();
    assert_eq!(i.sig.unwrap().ts, 5);
    assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
}
