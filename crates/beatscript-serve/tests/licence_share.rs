//! Licence states at share time (Matt's policy of Dec 9), against the real `beatscript-serve` binary: sharing a program on
//! beatscript.app is storing it publicly, so `PUT /api/programs/<cid>` is refused (422 `not_for_distribution`, a message that
//! says why and what to do) for a program whose effective licence is nfd or unknown, or that says `#! distribution: none`; a
//! cc0 or licensed one is stored. The refusal is worked out on the server from its own stored lineage: a program parent it
//! does not have is unknown until that parent is shared. Checking is never refused: the same text checks ok, with notes.
//!
//! `cargo test -p beatscript-serve --test licence_share`.

mod common;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::Child;
use std::time::Duration;

use serde_json::{json, Value};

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

fn start() -> Server {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    std::fs::create_dir_all(d.join("programs")).unwrap();
    common::publisher(d);
    let (child, addr) = common::serve(|_| common::flags(&["-data", &d.to_string_lossy(), "-log-dir", &d.join("log-rs").to_string_lossy(), "-public-url", "https://beatscript.app", "-docs", ""]), false);
    Server { child, addr, dir }
}

fn http(s: &Server, method: &str, path: &str, ctype: &str, body: &[u8]) -> (u16, Value) {
    let mut c = TcpStream::connect(&s.addr).unwrap();
    c.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
    let req = format!("{method} {path} HTTP/1.1\r\nHost: beatscript.app\r\nConnection: close\r\nAuthorization: {}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\n\r\n", common::PUBLISHER_BEARER, body.len());
    c.write_all(req.as_bytes()).unwrap();
    c.write_all(body).unwrap();
    let mut raw = Vec::new();
    let _ = c.read_to_end(&mut raw);
    let at = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let head = String::from_utf8_lossy(&raw[..at]).to_ascii_lowercase();
    let status = head.split(' ').nth(1).unwrap().parse().unwrap();
    let mut b = &raw[at + 4..];
    let mut body = Vec::new();
    if head.contains("transfer-encoding: chunked") {
        while let Some(i) = b.windows(2).position(|w| w == b"\r\n") {
            let n = usize::from_str_radix(String::from_utf8_lossy(&b[..i]).trim(), 16).unwrap_or(0);
            if n == 0 || b.len() < i + 2 + n {
                break;
            }
            body.extend_from_slice(&b[i + 2..i + 2 + n]);
            b = &b[(i + 4 + n).min(b.len())..];
        }
    } else {
        body = b.to_vec();
    }
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

fn check(s: &Server, text: &str) -> Value {
    let (st, rep) = http(s, "POST", "/api/check", "application/json", json!({"text": text}).to_string().as_bytes());
    assert_eq!(st, 200, "{rep}");
    rep
}

/// PUT the text under its CID: (status, the answer).
fn share(s: &Server, text: &str) -> (u16, Value, String) {
    let cid = check(s, text)["cid"].as_str().unwrap().to_string();
    let (st, v) = http(s, "PUT", &format!("/api/programs/{cid}"), "text/plain", text.as_bytes());
    (st, v, cid)
}

const BODY: &str = "tempo 120\ndeck A: kick x ~ x ~ | hihat ~ x ~ x\n";

fn sha(c: char) -> String {
    format!("sha256:{}", c.to_string().repeat(64))
}

fn refused(v: &Value) -> (&str, &str) {
    (v["code"].as_str().or(v["error"]["code"].as_str()).unwrap_or(""), v["message"].as_str().or(v["error"]["message"].as_str()).or(v["error"].as_str()).unwrap_or(""))
}

#[test]
fn share_refuses_nfd_and_unknown_and_takes_cc0_and_licensed() {
    let s = start();
    let programs = s.dir.path().join("programs");
    let stored = |cid: &str| programs.join(format!("{cid}.json")).exists();

    // nfd, unknown (said, and audio with no record) and the line: refused, and nothing is written
    for (i, head) in [
        format!("#! from: {} kind=take license=nfd\n#! distribution: none\n", sha('a')),
        format!("#! from: {} kind=take license=unknown\n", sha('b')),
        format!("#! from: {} kind=take\n", sha('c')),
        "#! distribution: none\n".to_string(),
    ]
    .iter()
    .enumerate()
    {
        let text = format!("#! beatscript 2\n{head}tempo {}\ndeck A: kick x ~ x ~\n", 90 + i);
        // checking is private work: never an error
        let rep = check(&s, &text);
        assert_eq!(rep["ok"], true, "{rep}");
        // an unknown parent is an info note there (nfd with its line says nothing)
        if i == 1 || i == 2 {
            assert!(rep["infos"].as_i64().unwrap_or(0) >= 1 && rep["errors"] == 0, "{rep}");
        }
        let (st, v, cid) = share(&s, &text);
        let (code, msg) = refused(&v);
        assert_eq!((st, code), (422, "not_for_distribution"), "{text}: {v}");
        assert!(msg.contains("does not share this program"), "{msg}");
        assert!(!stored(&cid), "{text}");
    }

    // cc0 and licensed audio: stored, the records kept in meta.lineage
    for (i, lic) in ["cc0", "CC0-1.0", "CC-BY-4.0", "licensed"].iter().enumerate() {
        let text = format!("#! beatscript 2\n#! from: {} kind=take license={lic}\ntempo {}\n{BODY}", sha('d'), 100 + i);
        let text = text.replacen("tempo 120\n", "", 1);
        let (st, v, cid) = share(&s, &text);
        assert!(st == 201 || st == 200, "{lic}: {st} {v}");
        let f: Value = serde_json::from_slice(&std::fs::read(programs.join(format!("{cid}.json"))).unwrap()).unwrap();
        assert_eq!(f["meta"]["lineage"]["from"][0]["license"], json!(lic), "{f}");
    }

    // a program parent the server does not have is unknown, until it is shared
    let parent = format!("#! beatscript 2\ntempo 111\n{}", "deck A: kick x x ~ x\n");
    let pcid = check(&s, &parent)["cid"].as_str().unwrap().to_string();
    let child = format!("#! beatscript 2\n#! from: {pcid} kind=fork\ntempo 112\ndeck A: kick x x ~ x\n");
    let (st, v, ccid) = share(&s, &child);
    let (code, msg) = refused(&v);
    assert_eq!((st, code), (422, "not_for_distribution"), "{v}");
    assert!(msg.contains("not stored on beatscript.app"), "{msg}");
    assert!(!stored(&ccid));
    let (st, _, _) = share(&s, &parent);
    assert_eq!(st, 201);
    let (st, v, _) = share(&s, &child);
    assert_eq!(st, 201, "{v}");
    // a claim on a program parent can make it stricter, never better
    let strict = format!("#! beatscript 2\n#! from: {pcid} kind=fork license=nfd\n#! distribution: none\ntempo 113\ndeck A: kick x x ~ x\n");
    assert_eq!(share(&s, &strict).0, 422);
}
