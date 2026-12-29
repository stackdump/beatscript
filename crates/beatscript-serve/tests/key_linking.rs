//! Several keys on one account, end to end against the real `beatscript-serve` (docs/EMAIL-CONFIRMATION.md, "Several keys on one
//! account"): linking from both sides, what moves, every credential of a linked key, what removing one ends, a stopped server's
//! unfinished move, and the way back (`unlink-accounts`). The rules themselves are tested in `src/accounts/keys/tests.rs`.
//!
//! `cargo test -p beatscript-serve --test key_linking`.

mod common;

use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::path::Path;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use beatscript_serve::accounts::keys::{Counts, SETTLE};
use beatscript_serve::accounts::{Accounts, Config, Secrets, FILE};
use beatscript_serve::playlists::model::{Limits, Playlist};
use beatscript_serve::playlists::{ItemGate, Playlists};
use common::site::*;
use serde_json::{json, Value};

const JSON: (&str, &str) = ("Content-Type", "application/json");

fn cid_of(text: &str) -> String {
    let v: Value = serde_json::from_str(&beatscript_api::check_json(text)).unwrap();
    v["cid"].as_str().unwrap().to_string()
}

fn song(i: usize) -> String {
    format!("tempo {}\ndeck A: kick x ~ x ~\n", 100 + i)
}

/// A call from the site's own page, signed in as `key`.
fn page(s: &Server, key: &str, method: &str, path: &str, body: Value) -> (u16, Value) {
    let mut h = s.cookie(key).to_vec();
    h.push((JSON.0, JSON.1.into()));
    let b = if body.is_null() { String::new() } else { body.to_string() };
    let r = s.call(method, path, &h, b.as_bytes());
    (r.status, serde_json::from_str(&r.body).unwrap_or(Value::Null))
}

fn code(r: &(u16, Value)) -> (u16, &str) {
    (r.0, r.1["error"]["code"].as_str().unwrap_or(""))
}

/// `other` joins `first`'s account, through the page's own calls.
fn link(s: &Server, first: &str, other: &str) -> Value {
    let (c, v) = page(s, first, "POST", "/api/auth/link", Value::Null);
    assert_eq!(c, 200, "{v}");
    let secret = v["code"].as_str().unwrap().to_string();
    let (c, p) = page(s, other, "POST", "/api/auth/link/open", json!({"code": secret}));
    assert_eq!(c, 200, "{p}");
    let r = page(s, other, "POST", "/api/auth/link/accept", json!({"code": secret, "seen": p["seen"]}));
    assert_eq!(r, (200, json!({"accepted": true})));
    let (_, v) = page(s, first, "GET", "/api/auth/link", Value::Null);
    assert_eq!(v["link"]["seen"], p["seen"], "both are shown the same: {v}");
    let (c, v) = page(s, first, "POST", "/api/auth/link/approve", json!({"seen": v["link"]["seen"]}));
    assert_eq!(c, 200, "{v}");
    p
}

fn put(s: &Server, h: &[(&'static str, String)], text: &str) -> Resp {
    s.call("PUT", &format!("/api/shares/{}", cid_of(text)), h, json!({"text": text}).to_string().as_bytes())
}

fn phone_put(s: &Server, dev: &str, seed: u8, text: &str) -> Resp {
    let (path, body) = (format!("/api/shares/{}", cid_of(text)), json!({"text": text}).to_string());
    put(s, &[s.signed(dev, &phone_key(seed), "PUT", &path, body.as_bytes())], text)
}

/// The event stream of a page's session: a receiver that ends when the stream does.
fn page_stream(s: &Server, key: &str) -> (String, std::sync::mpsc::Receiver<String>) {
    let (_, v) = page(s, key, "POST", "/api/session", json!({}));
    let id = v["id"].as_str().unwrap().to_string();
    let mut c = TcpStream::connect(&s.addr).unwrap();
    let cookie = s.cookie(key)[0].1.clone();
    c.write_all(format!("GET /api/session/{id}/events HTTP/1.1\r\nHost: {}\r\nConnection: close\r\nAccept: text/event-stream\r\nCookie: {cookie}\r\n\r\n", s.addr).as_bytes()).unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for l in BufReader::new(c).lines().map_while(Result::ok) {
            if tx.send(l).is_err() {
                break;
            }
        }
    });
    while !rx.recv_timeout(Duration::from_secs(20)).expect("the stream opens").starts_with("data: ") {}
    (id, rx)
}

fn ends(rx: &std::sync::mpsc::Receiver<String>) -> bool {
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(10) {
        if matches!(rx.recv_timeout(Duration::from_secs(10)), Err(std::sync::mpsc::RecvTimeoutError::Disconnected)) {
            return true;
        }
    }
    false
}

fn names(v: &Value) -> Vec<String> {
    let mut n: Vec<String> = v["playlists"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap().to_string()).collect();
    n.sort();
    n
}

#[test]
fn two_keys_become_one_account_and_one_is_removed() {
    let s = start();
    // what B has: a playlist (shared once B may), a draft and a mark of a stored program, a connected app, an open tab, a phone
    let (kept, other) = (song(0), song(1));
    for t in [&kept, &other] {
        assert!(matches!(put(&s, &s.cookie(A), t).status, 200 | 201));
    }
    assert_eq!(page(&s, A, "POST", "/api/playlists", json!({"name": "of A"})).0, 201);
    assert_eq!(page(&s, B, "POST", "/api/playlists", json!({"name": "of B", "items": [{"cid": cid_of(&kept)}]})).0, 201);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
    for (key, cid) in [(A, cid_of(&other)), (B, cid_of(&kept))] {
        assert_eq!(page(&s, key, "POST", "/api/drafts", json!({"drafts": [{"cid": cid, "title": "same title", "at": now - 5000}]})).0, 200);
    }
    assert_eq!(page(&s, B, "POST", "/api/marks", json!({"marks": [{"cid": cid_of(&kept), "bar": 3, "beat": 1.0, "at": now - 4000, "source": "engine", "via": "web"}]})).0, 200);
    let app = s.connect(B);
    let (tab, tab_rx) = page_stream(&s, B);
    let (phone_rx, _keep) = s.device_stream(PHONE_B, &phone_key(2));
    phone_rx.recv_timeout(Duration::from_secs(20)).expect("the phone's hello");

    // only the site's own page, signed in, can link: not a token, not a phone, not another site, not nobody
    for h in [vec![], vec![Server::bearer(TOKEN_A)], vec![s.signed(PHONE_A, &phone_key(1), "POST", "/api/auth/link", b"")]] {
        assert_eq!(s.call("POST", "/api/auth/link", &h, b"").status, 401);
    }
    let away = [s.cookie(A)[0].clone(), ("Origin", "https://elsewhere.example".to_string())];
    for path in ["/api/auth/link", "/api/auth/link/approve", "/api/auth/keys/remove"] {
        assert_eq!(s.call("POST", path, &away, b"{}").status, 403, "{path}");
    }

    let (_, v) = page(&s, A, "POST", "/api/auth/link", Value::Null);
    let secret = v["code"].as_str().unwrap().to_string();
    assert_eq!(v["url"], format!("http://{}/link-key#{secret}", s.addr));
    assert!(v["qr"].as_str().unwrap().starts_with("data:image/png;base64,"));
    assert_eq!(page(&s, A, "GET", "/api/auth/link", Value::Null).1["state"], "waiting");
    assert_eq!(code(&page(&s, A, "POST", "/api/auth/link/open", json!({"code": secret}))), (409, "same_account"));
    // one side alone
    assert_eq!(code(&page(&s, A, "POST", "/api/auth/link/approve", json!({"seen": "x"}))), (409, "not_accepted"));
    let (_, p) = page(&s, B, "POST", "/api/auth/link/open", json!({"code": secret}));
    assert_eq!((&p["starter"], &p["joiner"], &p["address"], &p["moves"]), (&json!(A), &json!(B), &json!("stays"), &json!({"playlists": 1, "drafts": 1, "marks": 1})), "{p}");
    assert_eq!(names(&page(&s, A, "GET", "/api/playlists", Value::Null).1), ["of A"], "nothing has moved");
    // and now both
    let p = link(&s, A, B);
    assert_eq!(p["confirmed"], true);
    for key in [A, B] {
        assert_eq!(names(&page(&s, key, "GET", "/api/playlists", Value::Null).1), ["of A", "of B"]);
        let (_, v) = page(&s, key, "GET", "/api/auth/keys", Value::Null);
        let k: Vec<(&str, bool, u64, u64, u64)> = v["keys"].as_array().unwrap().iter().map(|k| (k["id"].as_str().unwrap(), k["current"] == true, k["tokens"].as_u64().unwrap(), k["apps"].as_u64().unwrap(), k["phones"].as_u64().unwrap())).collect();
        assert_eq!(k, [(A, key == A, 1, 0, 1), (B, key == B, 1, 1, 1)]);
    }
    assert_eq!(page(&s, A, "GET", "/api/drafts", Value::Null).1["drafts"].as_array().unwrap().len(), 2, "two drafts of one title are two");
    assert_eq!(page(&s, A, "GET", "/api/marks", Value::Null).1["marks"].as_array().unwrap().len(), 1);

    // every credential of B publishes as the account, and A can drive B's tab and phone
    for (i, r) in [put(&s, &s.cookie(B), &song(2)), put(&s, &[Server::bearer(TOKEN_B)], &song(3)), phone_put(&s, PHONE_B, 2, &song(4))].iter().enumerate() {
        assert!(matches!(r.status, 200 | 201), "{i}: {} {}", r.status, r.body);
    }
    let (err, v) = s.mcp(&app, "share", json!({"text": song(5)}));
    assert!(!err && v["stored"] == true, "{v}");
    let (_, v) = s.mcp(TOKEN_A, "devices", json!({}));
    assert!([PHONE_A, PHONE_B].iter().all(|p| v.to_string().contains(p)), "{v}");
    let (err, v) = s.mcp(TOKEN_A, "eval", json!({"text": song(6), "session": tab}));
    assert!(!err, "{v}");
    assert_eq!(page(&s, B, "GET", "/api/auth/me", Value::Null).1["user"]["id"], B, "the key signed in with");

    // a name, by either key
    let (_, v) = page(&s, A, "POST", "/api/auth/keys/rename", json!({"key": B, "label": "old laptop"}));
    assert_eq!(v["keys"][1]["label"], "old laptop");

    // removed: everything it had ends at once
    let link_open = page(&s, B, "POST", "/api/auth/link", Value::Null);
    assert_eq!(link_open.0, 200);
    let (c, v) = page(&s, A, "POST", "/api/auth/keys/remove", json!({"key": B}));
    assert!(c == 200 && v["removed"] == true && v["keys"].as_array().unwrap().len() == 1, "{v}");
    assert_eq!(put(&s, &s.cookie(B), &song(7)).status, 401, "its session");
    assert_eq!(put(&s, &[Server::bearer(TOKEN_B)], &song(7)).status, 401, "its token");
    assert_eq!(phone_put(&s, PHONE_B, 2, &song(7)).status, 410, "its phone");
    let r = s.call("POST", "/mcp", &[Server::bearer(&app), (JSON.0, JSON.1.into()), ("Accept", "application/json, text/event-stream".into())], json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}).to_string().as_bytes());
    assert_eq!(r.status, 401, "its connected app: {}", r.body);
    assert!(ends(&tab_rx), "its open tab");
    assert!(ends(&phone_rx), "its phone's stream");
    assert_eq!(s.call("GET", &format!("/api/session/{tab}/events"), &[], b"").status, 404, "the tab's id opens nothing");
    assert!(!s.dir.path().join("programs").join(format!("{}.json", cid_of(&song(7)))).exists());
    for f in ["tokens.json", "oauth.json", "devices.json"] {
        assert!(!std::fs::read_to_string(s.dir.path().join(f)).unwrap().contains(B), "{f}");
    }
    // the account keeps what it has, and the programs stay up
    assert_eq!(names(&page(&s, A, "GET", "/api/playlists", Value::Null).1), ["of A", "of B"]);
    for i in 0..6 {
        assert_eq!(s.call("GET", &format!("/api/programs/{}", cid_of(&song(i))), &[], b"").status, 200);
    }
    assert!(matches!(put(&s, &[Server::bearer(TOKEN_A)], &song(8)).status, 200 | 201));
    assert_eq!(code(&page(&s, A, "POST", "/api/auth/keys/remove", json!({"key": A}))), (409, "last_key"));
    assert!(!s.everything_written().contains(&secret), "a linking code is written nowhere");
}

/// The key that names the account is removed from the other: the account goes on under the other's name, with everything.
#[test]
fn the_first_key_can_be_the_lost_one() {
    let s = start();
    assert_eq!(page(&s, A, "POST", "/api/playlists", json!({"name": "of A"})).0, 201);
    link(&s, A, B);
    let (c, v) = page(&s, B, "POST", "/api/auth/keys/remove", json!({"key": A}));
    assert!(c == 200 && v["keys"][0]["id"] == B && v["keys"][0]["current"] == true, "{v}");
    assert_eq!(names(&page(&s, B, "GET", "/api/playlists", Value::Null).1), ["of A"]);
    let (_, v) = page(&s, B, "GET", "/api/auth/email", Value::Null);
    assert!(v["confirmed"] == true && v["address"].is_string(), "{v}");
    assert!(matches!(put(&s, &[Server::bearer(TOKEN_B)], &song(20)).status, 200 | 201));
    assert_eq!(put(&s, &s.cookie(A), &song(21)).status, 401);
    // a key can remove itself, which signs it out; and deleting the account takes all of it
    assert_eq!(code(&page(&s, B, "POST", "/api/auth/keys/remove", json!({"key": B}))), (409, "last_key"));
    assert_eq!(page(&s, B, "DELETE", "/api/auth/account", Value::Null).0, 200);
    let (_, v) = page(&s, B, "GET", "/api/auth/email", Value::Null);
    assert!(v["confirmed"] == false && v["address"].is_null(), "{v}");
    assert_eq!(std::fs::read_dir(s.dir.path().join("playlists")).unwrap().count(), 0);
    assert_eq!(put(&s, &[Server::bearer(TOKEN_B)], &song(21)).status, 401);
}

fn accounts_at(d: &Path, ago: i64) -> Accounts {
    let mut a = Accounts::open(Config { data: d.into(), public_url: "http://localhost".into(), secrets: Secrets::parse(common::EMAIL_KEYS, common::EMAIL_MAC_KEY), mailer: Err("none".into()) });
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64 - ago;
    let t = AtomicI64::new(at);
    a.now = Box::new(move || t.load(Ordering::SeqCst));
    a
}

fn link_at(a: &Accounts, first: &str, other: &str) {
    let none = |_: &str, _: &str| Ok(Counts::default());
    let (c, _) = a.link_start(first).unwrap_or_else(|e| panic!("{}", e.message));
    let seen = a.link_open("ip", other, &c, &none).unwrap_or_else(|e| panic!("{}", e.message)).digest();
    a.link_accept("ip", other, &c, &seen, &none).unwrap_or_else(|e| panic!("{}", e.message));
    a.link_approve(first, &seen, &none).unwrap_or_else(|e| panic!("{}", e.message));
}

/// The server stopped after the accounts were made one and before the playlists moved: the next start moves them.
#[test]
fn a_move_that_was_cut_short_is_finished() {
    let dir = tempfile::tempdir().unwrap();
    lay_out(dir.path());
    let a = Arc::new(accounts_at(dir.path(), SETTLE));
    let pl = playlists(dir.path(), a.clone(), Limits::default());
    pl.store.update(B, |f| Ok(f.playlists.push(list(B, "pl_BBBBBBBBBBBBBBBB", "of B")))).unwrap();
    link_at(&a, A, B);
    drop((a, pl));
    let s = serve_at(dir);
    let t0 = Instant::now();
    while names(&page(&s, A, "GET", "/api/playlists", Value::Null).1) != ["of B"] {
        assert!(t0.elapsed() < Duration::from_secs(20), "it did not move");
        std::thread::sleep(Duration::from_millis(50));
    }
    // the move is crossed off after the data has moved, so a moment after the playlists are seen
    loop {
        let v: Value = serde_json::from_str(&std::fs::read_to_string(s.dir.path().join(FILE)).unwrap()).unwrap();
        if v["moves"].is_null() {
            break;
        }
        assert!(t0.elapsed() < Duration::from_secs(20), "done: {v}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn playlists(d: &Path, a: Arc<Accounts>, limits: Limits) -> Arc<Playlists> {
    let cfg = beatscript_serve::playlists::Config { data: d.into(), secret_env: None, public_url: "http://localhost".into(), hosts: vec![], limits, gate: ItemGate::new(d.join("programs"), []) };
    Playlists::open(cfg, a).unwrap().0
}

fn list(owner: &str, id: &str, name: &str) -> Playlist {
    serde_json::from_value(json!({"id": id, "owner": owner, "name": name, "items": [], "created": "2026-11-19T00:00:00Z", "updated": "2026-11-19T00:00:00Z", "visibility": "link", "share_token": format!("token-of-{id}"), "version": ""})).unwrap()
}

#[test]
fn playlists_move_whole_and_once() {
    let d = tempfile::tempdir().unwrap();
    let pl = playlists(d.path(), Accounts::without_email(d.path()), Limits { max_playlists: 3, ..Limits::default() });
    let add = |uid: &str, ids: &[&str]| pl.store.update(uid, |f| Ok(ids.iter().for_each(|i| f.playlists.push(list(uid, i, i))))).unwrap();
    add(A, &["pl_AAAAAAAAAAAAAAAA"]);
    add(B, &["pl_BBBBBBBBBBBBBBBB", "pl_CCCCCCCCCCCCCCCC"]);
    // a copy already there, from a move that stopped halfway
    add(A, &["pl_BBBBBBBBBBBBBBBB"]);
    let e = pl.moving(B, A).unwrap_err();
    assert_eq!((e.status, e.code.as_str()), (409, "too_much"), "refused before anything moves");
    for _ in 0..2 {
        pl.move_account(B, A).unwrap();
        let f = pl.store.read(A).unwrap();
        assert_eq!(f.playlists.len(), 3);
        assert!(f.playlists.iter().all(|p| p.owner == A));
        assert!(pl.store.read(B).unwrap().playlists.is_empty());
        assert_eq!(pl.store.resolve("token-of-pl_CCCCCCCCCCCCCCCC").unwrap().id, "pl_CCCCCCCCCCCCCCCC", "its share link still opens it");
    }
}

/// `unlink-accounts`: a dry run, the change, and the file a server from before linking reads.
#[test]
fn linked_accounts_can_be_taken_apart_again() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    lay_out(d);
    let path = d.join(FILE);
    let run = |extra: &[&str]| {
        let o = std::process::Command::new(env!("CARGO_BIN_EXE_beatscript-serve")).args(["unlink-accounts", "--data", d.to_str().unwrap()]).args(extra).envs(common::mail_env()).output().unwrap();
        (o.status.code(), String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr))
    };
    link_at(&accounts_at(d, SETTLE), A, B);
    let linked = std::fs::read_to_string(&path).unwrap();
    let (c, out) = run(&["--apply"]);
    assert!(c == Some(1) && out.contains("not finished"), "{out}");
    let a = accounts_at(d, 0);
    a.worked(&a.work());
    let settled = std::fs::read_to_string(&path).unwrap();
    assert_ne!(settled, linked);
    let (c, out) = run(&[]);
    assert!(c == Some(0) && out.starts_with("1 linked accounts would be"), "{out}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), settled);
    for _ in 0..2 {
        let (c, out) = run(&["--apply"]);
        assert_eq!(c, Some(0), "{out}");
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(v["version"], 1);
        assert_eq!(v.as_object().unwrap().len(), 2, "version and accounts alone: {v}");
        assert!([A, B].iter().all(|k| v["accounts"][k]["confirmed"].as_i64().unwrap() > 0 && v["accounts"][k]["keys"].is_null()), "{v}");
        assert_eq!(std::fs::read_to_string(d.join(format!("{FILE}.linked"))).unwrap(), settled, "the file as it was");
    }
    assert_eq!(run(&["--nonsense"]).0, Some(2));
}
