//! `beta_join`, the Android beta sign-up as an MCP tool, against the real `beatscript-serve` binary: it is there only while
//! the sign-up is open, stores nothing without `consent` true, says and does what the web form does, and draws on the form's
//! limits, so an address has one budget over both.
//!
//! `cargo test -p beatscript-serve --test beta_join`.

mod common;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::Child;
use std::time::Duration;

use serde_json::{json, Value};

const URL: &str = "https://play.google.com/apps/testing/app.beatscript";

struct Server {
    child: Child,
    addr: String,
    dir: tempfile::TempDir,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn start(extra: &[&str]) -> Server {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path().to_string_lossy().to_string();
    let (child, addr) = common::serve(|_| common::flags(&[&["-data", d.as_str(), "-log-dir", "off", "-public-url", "https://beatscript.app", "-web", "", "-docs", ""], extra].concat()), false);
    Server { child, addr, dir }
}

impl Server {
    /// POST a JSON body as the caller at `ip` (the proxy's X-Real-IP, which a loopback peer may set): (status, the JSON).
    fn post(&self, ip: &str, path: &str, body: &Value) -> (u16, Value) {
        let b = body.to_string();
        let mut s = TcpStream::connect(&self.addr).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        let head = format!("POST {path} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\nX-Real-IP: {ip}\r\nAccept: application/json, text/event-stream\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n", self.addr, b.len());
        s.write_all(head.as_bytes()).unwrap();
        s.write_all(b.as_bytes()).unwrap();
        let mut raw = String::new();
        let _ = s.read_to_string(&mut raw);
        let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
        let status = head.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
        // the JSON is one object, whatever the framing round it
        let json = body.find('{').zip(body.rfind('}')).and_then(|(a, z)| serde_json::from_str(&body[a..=z]).ok());
        (status, json.unwrap_or_else(|| panic!("not JSON: {raw}")))
    }

    /// `beta_join` with no token: Ok(the answer) or Err(the error's text).
    fn join(&self, ip: &str, args: Value) -> Result<Value, String> {
        let (status, r) = self.post(ip, "/mcp", &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "beta_join", "arguments": args}}));
        assert_eq!(status, 200, "{r}");
        let text = r["result"]["content"][0]["text"].as_str().unwrap_or_else(|| panic!("no answer: {r}"));
        if r["result"]["isError"] == true {
            Err(text.to_string())
        } else {
            Ok(serde_json::from_str(text).unwrap())
        }
    }

    fn tools(&self) -> Vec<Value> {
        self.post("192.0.2.250", "/mcp", &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"})).1["result"]["tools"].as_array().unwrap().clone()
    }
}

fn rows(d: &Path) -> Vec<Value> {
    std::fs::read(d.join("beta-signups.json")).map(|b| serde_json::from_slice::<Value>(&b).unwrap()["signups"].as_array().unwrap().clone()).unwrap_or_default()
}

#[test]
fn signup_needs_consent_and_status_and_remove_follow_it() {
    let s = start(&["-android-beta-url", URL]);
    let tools = s.tools();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert!(names.contains(&"beta_join") && !names.contains(&"beta_signups"), "the owner's tool needs an owner: {names:?}");
    assert!(names.is_sorted(), "tools/list is sorted by name (its cursor needs it): {names:?}");

    // no consent, consent false: refused, and nothing is stored; a consent that is no boolean is a bad argument
    let ip = "192.0.2.1";
    for args in [json!({"email": "ann@example.com"}), json!({"action": "signup", "email": "ann@example.com", "consent": false})] {
        let e = s.join(ip, args).unwrap_err();
        assert!(e.contains("consent_required"), "{e}");
    }
    assert!(s.join(ip, json!({"email": "ann@example.com", "consent": "true"})).unwrap_err().contains("bad_request"));
    assert!(rows(s.dir.path()).is_empty());

    // with consent it is stored, cleaned as the form cleans it; asked twice, the answer is the same and so is the list
    let first = s.join(ip, json!({"email": " Ann@Example.com ", "name": "  Ann \n B ", "consent": true})).unwrap();
    assert_eq!(first["status"], "received");
    assert_eq!(first, s.join(ip, json!({"action": "signup", "email": "ann@example.com", "consent": true})).unwrap());
    let r = rows(s.dir.path());
    assert_eq!(r.len(), 1);
    assert_eq!((&r[0]["email"], &r[0]["name"], &r[0]["status"]), (&json!("ann@example.com"), &json!("Ann B"), &json!("pending")));

    // status: a pending address and an unknown one answer alike, with no link
    for email in ["ann@example.com", "nobody@example.com"] {
        assert_eq!(s.join(ip, json!({"action": "status", "email": email})).unwrap(), json!({"added": false}));
    }
    // remove: off the list, the name gone, and the same answer for an address that was never there
    let gone = s.join(ip, json!({"action": "remove", "email": "ann@example.com"})).unwrap();
    assert_eq!(gone["status"], "removed");
    assert_eq!(gone, s.join(ip, json!({"action": "remove", "email": "nobody@example.com"})).unwrap());
    let r = rows(s.dir.path());
    assert_eq!((r.len(), &r[0]["name"], &r[0]["status"]), (1, &json!(""), &json!("removed")));

    for args in [json!({"email": "not an address", "consent": true}), json!({"action": "list", "email": "ann@example.com"}), json!({"email": "ann@example.com", "consent": true, "status": "added"})] {
        assert!(s.join(ip, args).unwrap_err().contains("bad_request"));
    }
}

/// Once the owner has marked the address added, status gives the link, as the form does.
#[test]
fn status_gives_the_link_once_added() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path().to_string_lossy().to_string();
    std::fs::write(dir.path().join("beta-signups.json"), json!({"signups": [{"email": "ann@example.com", "name": "Ann", "created": "2026-12-01T00:00:00Z", "status": "added"}]}).to_string()).unwrap();
    // the last -data wins: this server reads the list above
    let s = start(&["-android-beta-url", URL, "-data", &d]);
    let want = json!({"added": true, "url": URL});
    assert_eq!(s.join("192.0.2.2", json!({"action": "status", "email": "Ann@example.com"})).unwrap(), want);
    assert_eq!(s.post("192.0.2.2", "/api/beta/status", &json!({"email": "ann@example.com"})), (200, want));
}

/// 5 sign-ups and 30 status and remove calls an hour an address, over the form and the tool together.
#[test]
fn the_limits_are_the_web_forms() {
    let s = start(&["-android-beta-url", URL]);
    let form = |ip: &str, n: usize| s.post(ip, "/api/beta/signup", &json!({"email": format!("p{n}@example.com"), "consent": true})).0;
    let tool = |ip: &str, n: usize| s.join(ip, json!({"email": format!("p{n}@example.com"), "consent": true}));
    let ip = "192.0.2.3";
    for n in 0..3 {
        assert_eq!(form(ip, n), 200);
    }
    for n in 3..5 {
        tool(ip, n).unwrap();
    }
    let e = tool(ip, 5).unwrap_err();
    assert!(e.contains("rate_limited"), "{e}");
    assert_eq!(form(ip, 5), 429, "the form is spent too");
    assert_eq!(rows(s.dir.path()).len(), 5);
    // another address has its own
    tool("192.0.2.4", 6).unwrap();
    // status and remove share the other limit, which the sign-ups did not touch
    for n in 0..30 {
        s.join(ip, json!({"action": if n % 2 == 0 { "status" } else { "remove" }, "email": "nobody@example.com"})).unwrap();
    }
    assert!(s.join(ip, json!({"action": "status", "email": "nobody@example.com"})).unwrap_err().contains("rate_limited"));
    assert_eq!(s.post(ip, "/api/beta/status", &json!({"email": "nobody@example.com"})).0, 429);
}

#[test]
fn there_is_no_tool_while_the_sign_up_is_off() {
    let s = start(&[]);
    assert!(s.tools().iter().all(|t| t["name"] != "beta_join"));
    let (_, r) = s.post("192.0.2.5", "/mcp", &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "beta_join", "arguments": {"email": "ann@example.com", "consent": true}}}));
    assert!(r["error"].is_object() || r["result"]["isError"] == true, "{r}");
    assert!(rows(s.dir.path()).is_empty());
}
