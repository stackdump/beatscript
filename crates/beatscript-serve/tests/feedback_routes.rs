//! Feedback over HTTP and MCP, against the real `beatscript-serve` binary: signing is optional (a signed-in caller is signed
//! with no extra step, a caller with no identity is stored unsigned), a bad signature is refused, unsigned is limited more
//! tightly, and what is stored is private and apart from the programs.
//!
//! `cargo test -p beatscript-serve --test feedback_routes`.

mod common;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::time::Duration;

use ed25519_dalek::Signer;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

struct Resp {
    status: u16,
    headers: String,
    body: String,
}

impl Resp {
    fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or_else(|e| panic!("not JSON ({e}): {}", self.body))
    }
}

fn http(addr: &str, method: &str, path: &str, headers: &[(&str, &str)], body: Option<&str>) -> Resp {
    let mut s = TcpStream::connect(addr).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    let mut req = format!("{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n");
    for (k, v) in headers {
        req += &format!("{k}: {v}\r\n");
    }
    if let Some(b) = body {
        req += &format!("Content-Type: application/json\r\nContent-Length: {}\r\n", b.len());
    }
    req += "\r\n";
    s.write_all(req.as_bytes()).unwrap();
    if let Some(b) = body {
        s.write_all(b.as_bytes()).unwrap();
    }
    let mut raw = Vec::new();
    let _ = s.read_to_end(&mut raw);
    let raw = String::from_utf8_lossy(&raw).to_string();
    let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
    let status = head.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
    // a chunked body: decode (the server answers Content-Length for these routes, but be safe)
    let body = if head.to_ascii_lowercase().contains("transfer-encoding: chunked") { dechunk(body) } else { body.to_string() };
    Resp { status, headers: head.to_string(), body }
}

fn dechunk(b: &str) -> String {
    let mut out = String::new();
    let mut rest = b;
    while let Some((n, tail)) = rest.split_once("\r\n") {
        let Ok(len) = usize::from_str_radix(n.trim(), 16) else { break };
        if len == 0 || tail.len() < len {
            break;
        }
        out.push_str(&tail[..len]);
        rest = tail[len..].trim_start_matches("\r\n");
    }
    out
}

struct Key {
    sk: ed25519_dalek::SigningKey,
    addr: String,
}

fn key(seed: u8) -> Key {
    let sk = ed25519_dalek::SigningKey::from_bytes(&[seed; 32]);
    let addr = hex::encode(sk.verifying_key().to_bytes());
    Key { sk, addr }
}

impl Key {
    fn uid(&self) -> String {
        format!("ed25519:{}", self.addr)
    }
    fn sign(&self, m: &str) -> String {
        hex::encode(self.sk.sign(m.as_bytes()).to_bytes())
    }
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64
}

/// The message a key signs (feedback.rs `message`).
fn message(kind: &str, cid: Option<&str>, ts: i64, text: &str) -> String {
    format!("beatscript.app feedback v1\nkind: {kind}\ncid: {}\nts: {ts}\ntext-sha256: {}", cid.unwrap_or("-"), hex::encode(Sha256::digest(text.as_bytes())))
}

fn signed_body(k: &Key, kind: &str, text: &str, ts: i64) -> Value {
    json!({"kind": kind, "text": text, "client": "web", "sig": {"type": "ed25519", "address": k.addr, "signature": k.sign(&message(kind, None, ts, text)), "ts": ts}})
}

/// Sign in with a key (challenge, login) and make an MCP token: (cookie, token).
fn sign_in(addr: &str, k: &Key) -> (String, String) {
    let ch = http(addr, "GET", "/api/auth/challenge", &[], None).json();
    let msg = ch["message"].as_str().unwrap();
    let body = json!({"type": "ed25519", "address": k.addr, "signature": k.sign(msg), "nonce": ch["nonce"]}).to_string();
    let r = http(addr, "POST", "/api/auth/login", &[], Some(&body));
    assert_eq!(r.status, 200, "{}", r.body);
    let cookie = r.headers.lines().find_map(|l| l.strip_prefix("set-cookie: ").or_else(|| l.strip_prefix("Set-Cookie: "))).and_then(|c| c.split(';').next()).unwrap().to_string();
    let t = http(addr, "POST", "/api/auth/token", &[("Cookie", &cookie)], Some("{}"));
    assert_eq!(t.status, 200, "{}", t.body);
    (cookie, t.json()["token"].as_str().unwrap().to_string())
}

/// An MCP tools/call: (is_error, the JSON the tool answered or its text).
fn mcp(addr: &str, token: Option<&str>, tool: &str, args: Value) -> (bool, Value) {
    let body = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": tool, "arguments": args}}).to_string();
    let auth = token.map(|t| format!("Bearer {t}"));
    let mut h = vec![("Accept", "application/json, text/event-stream")];
    if let Some(a) = &auth {
        h.push(("Authorization", a));
    }
    let r = http(addr, "POST", "/mcp", &h, Some(&body)).json();
    let res = &r["result"];
    let text = res["content"][0]["text"].as_str().unwrap_or("");
    (res["isError"] == true, serde_json::from_str(text).unwrap_or(Value::String(text.to_string())))
}

fn stored(data: &Path) -> Vec<Value> {
    let mut v: Vec<Value> = std::fs::read_dir(data.join("feedback")).map(|d| d.filter_map(|e| e.ok()).map(|e| serde_json::from_slice(&std::fs::read(e.path()).unwrap()).unwrap()).collect()).unwrap_or_default();
    v.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    v
}

#[test]
fn feedback_is_optional_to_sign_private_and_limited() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    std::fs::write(d.join("session.secret"), hex::encode([42u8; 32]) + "\n").unwrap();
    std::fs::write(d.join("site.json"), json!({"site_id": "siteSITEsiteSITEsite01", "created": "2026-11-19T00:00:00Z"}).to_string()).unwrap();
    std::fs::create_dir_all(d.join("programs")).unwrap();
    std::fs::create_dir_all(d.join("web")).unwrap();
    std::env::set_var("BEATSCRIPT_ADMIN_TOKEN", "test-admin-token-0123456789");
    let (owner, other) = (key(7), key(8));
    let web = d.join("web");
    let owners = owner.uid();
    let (mut child, addr) = common::serve(
        |_| common::flags(&["-data", &d.to_string_lossy(), "-log-dir", &d.join("log-rs").to_string_lossy(), "-public-url", "https://beatscript.app", "-web", &web.to_string_lossy(), "-docs", "", "-feedback-owners", &owners]),
        false,
    );

    // 1. no identity: accepted, stored unsigned, no key id
    let r = http(&addr, "POST", "/api/feedback", &[], Some(&json!({"kind": "bug", "text": "the kick clips", "client": "web", "page": "/"}).to_string()));
    assert_eq!(r.status, 201, "{}", r.body);
    let j = r.json();
    assert_eq!((j["signed"].clone(), j["proof"].clone(), j["key_id"].clone()), (json!(false), json!("none"), Value::Null));
    assert!(!r.headers.to_lowercase().contains("set-cookie"));

    // 2. a page of another site cannot post
    let r = http(&addr, "POST", "/api/feedback", &[("Sec-Fetch-Site", "cross-site")], Some(&json!({"kind": "bug", "text": "x"}).to_string()));
    assert_eq!((r.status, r.json()["error"]["code"].clone()), (403, json!("cross_site")));

    // 3. a signature: good is signed with the key id; a tampered one is refused, not downgraded; a replay is refused
    let good = signed_body(&other, "request", "a swing knob please", now());
    let r = http(&addr, "POST", "/api/feedback", &[], Some(&good.to_string()));
    assert_eq!(r.status, 201, "{}", r.body);
    assert_eq!((r.json()["proof"].clone(), r.json()["key_id"].clone()), (json!("signature"), json!(other.uid())));
    let mut bad = signed_body(&other, "request", "original text", now());
    bad["text"] = json!("changed after signing");
    let r = http(&addr, "POST", "/api/feedback", &[], Some(&bad.to_string()));
    assert_eq!((r.status, r.json()["error"]["code"].clone()), (401, json!("bad_signature")));
    let r = http(&addr, "POST", "/api/feedback", &[], Some(&good.to_string()));
    assert_eq!((r.status, r.json()["error"]["code"].clone()), (409, json!("replay")));

    // 4. signed in: no extra step, the account is attached (cookie), and as an MCP caller (token)
    let (cookie, token) = sign_in(&addr, &other);
    let r = http(&addr, "POST", "/api/feedback", &[("Cookie", &cookie)], Some(&json!({"kind": "other", "text": "from my session"}).to_string()));
    assert_eq!(r.status, 201, "{}", r.body);
    assert_eq!((r.json()["signed"].clone(), r.json()["proof"].clone(), r.json()["key_id"].clone()), (json!(true), json!("session"), json!(other.uid())));
    let r = http(&addr, "POST", "/api/feedback", &[("Authorization", "Bearer btw_notarealtokennotarealtokennotareal00")], Some(&json!({"kind": "bug", "text": "x"}).to_string()));
    assert_eq!(r.status, 401, "a bad credential is refused, not treated as anonymous: {}", r.body);

    // 5. MCP: the tool is there for everyone, the inbox only for the owner
    let (is_err, v) = mcp(&addr, Some(&token), "feedback", json!({"kind": "bug", "text": "via mcp, signed in"}));
    assert!(!is_err, "{v}");
    assert_eq!((v["signed"].clone(), v["proof"].clone(), v["key_id"].clone()), (json!(true), json!("session"), json!(other.uid())));
    let (is_err, v) = mcp(&addr, None, "feedback", json!({"kind": "request", "text": "via mcp, nobody"}));
    assert!(!is_err, "{v}");
    assert_eq!((v["signed"].clone(), v["key_id"].clone()), (json!(false), Value::Null));
    let (is_err, _) = mcp(&addr, Some(&token), "feedback", json!({"kind": "bug", "text": ""}));
    assert!(is_err, "empty text is refused");
    // the inbox needs a signed-in caller: with no token the MCP endpoint answers 401 with its OAuth challenge
    let call = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "feedback_inbox", "arguments": {}}}).to_string();
    let r = http(&addr, "POST", "/mcp", &[("Accept", "application/json, text/event-stream")], Some(&call));
    assert_eq!(r.status, 401, "{}", r.body);
    // and the submit tool is in tools/list for everyone, the inbox only because an owner is named
    let list = http(&addr, "POST", "/mcp", &[("Accept", "application/json, text/event-stream")], Some(&json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}).to_string())).body;
    assert!(list.contains("\"name\":\"feedback\"") && list.contains("\"name\":\"feedback_inbox\""), "{list}");
    let (is_err, v) = mcp(&addr, Some(&token), "feedback_inbox", json!({}));
    assert!(is_err && v.to_string().contains("forbidden"), "a signed-in non-owner cannot read: {v}");
    let (_, owner_token) = sign_in(&addr, &owner);
    let (is_err, v) = mcp(&addr, Some(&owner_token), "feedback_inbox", json!({"signed": false}));
    assert!(!is_err, "{v}");
    assert!(v["count"].as_i64().unwrap() >= 2 && v["feedback"].as_array().unwrap().iter().all(|r| r["signed"] == false), "{v}");
    let (_, v) = mcp(&addr, Some(&owner_token), "feedback_inbox", json!({"signed": true}));
    assert!(v["feedback"].as_array().unwrap().iter().all(|r| r["signed"] == true && r["key_id"].is_string()), "{v}");
    let id = v["feedback"][0]["id"].as_str().unwrap().to_string();
    let (_, v) = mcp(&addr, Some(&owner_token), "feedback_inbox", json!({"action": "status", "id": id, "status": "triaged"}));
    assert_eq!(v["status"], "triaged");

    // 6. the admin endpoint: the admin token only, and it lists signed and unsigned apart
    assert_eq!(http(&addr, "GET", "/api/admin/feedback", &[], None).status, 401);
    let ah = [("Authorization", "Bearer test-admin-token-0123456789")];
    let r = http(&addr, "GET", "/api/admin/feedback?signed=false", &ah, None);
    assert_eq!(r.status, 200, "{}", r.body);
    assert!(r.json()["counts"]["unsigned"].as_i64().unwrap() >= 2 && r.json()["counts"]["signed"].as_i64().unwrap() >= 3, "{}", r.body);

    // 7. unsigned is limited more tightly: 3 an hour per hashed address (two are used: steps 1 and 5)
    let unsigned = |t: &str| http(&addr, "POST", "/api/feedback", &[], Some(&json!({"kind": "other", "text": t}).to_string()));
    assert_eq!(unsigned("third").status, 201);
    let r = unsigned("fourth");
    assert_eq!((r.status, r.json()["error"]["code"].clone()), (429, json!("rate_limited")));
    assert!(r.headers.to_lowercase().contains("retry-after"));
    // a signed caller from the same address is not stopped by that
    let r = http(&addr, "POST", "/api/feedback", &[("Cookie", &cookie)], Some(&json!({"kind": "other", "text": "still fine, signed in"}).to_string()));
    assert_eq!(r.status, 201, "{}", r.body);

    // 8. storage: private and apart from the programs; no address anywhere in it
    let rows = stored(d);
    assert_eq!(rows.len(), 7, "{}", rows.len());
    assert!(rows.iter().all(|r| r["signed"].is_boolean() && (r["signed"] == false) == r.get("key_id").is_none()));
    assert_eq!(std::fs::read_dir(d.join("programs")).unwrap().count(), 0, "nothing in the program store");
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(std::fs::metadata(d.join("feedback")).unwrap().permissions().mode() & 0o777, 0o700);
    for e in std::fs::read_dir(d.join("feedback")).unwrap() {
        let p = e.unwrap().path();
        assert_eq!(std::fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o600);
        assert!(!std::fs::read_to_string(&p).unwrap().contains("127.0.0.1"));
    }
    // and it is not served as a program, a file or a listing
    for path in ["/feedback/", "/api/programs", "/data/feedback/"] {
        let r = http(&addr, "GET", path, &[], None);
        assert!(!r.body.contains("the kick clips"), "{path} leaked feedback");
    }
    let _ = child.kill();
    let _ = child.wait();
}
