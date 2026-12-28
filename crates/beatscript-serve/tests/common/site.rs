//! A running site with two accounts, and a client for it: cookies, tokens, phones, MCP and the connector's sign-in.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::Child;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use base64::Engine;
use ed25519_dalek::{Signer, SigningKey};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

pub const SITE: &str = "siteSITEsiteSITEsite01";
pub const A: &str = "ed25519:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
pub const B: &str = "ed25519:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
pub const TOKEN_A: &str = "btw_tokenAtokenAtokenAtokenAtokenAtokenAtokenA";
pub const TOKEN_B: &str = "btw_tokenBtokenBtokenBtokenBtokenBtokenBtokenB";
pub const PHONE_A: &str = "devPHONEdevPHONEdevPHO";
pub const PHONE_B: &str = "devOTHERdevOTHERdevOTH";

pub struct Server {
    pub child: Child,
    pub addr: String,
    pub dir: tempfile::TempDir,
    pub out: Arc<Mutex<String>>,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn phone_key(seed: u8) -> SigningKey {
    SigningKey::from_bytes(&[seed; 32])
}

/// A server with the accounts A (its email confirmed) and B, a token and a phone for each.
pub fn start() -> Server {
    let dir = tempfile::tempdir().unwrap();
    lay_out(dir.path());
    serve_at(dir)
}

pub fn lay_out(d: &Path) {
    std::fs::write(d.join("session.secret"), hex::encode([42u8; 32]) + "\n").unwrap();
    std::fs::write(d.join("site.json"), json!({"site_id": SITE, "created": "2026-11-19T00:00:00Z"}).to_string()).unwrap();
    let tok = |t: &str, u: &str| json!({"hash": hex::encode(Sha256::digest(t.as_bytes())), "user": u, "created": "2026-11-19T00:00:00Z"});
    std::fs::write(d.join("tokens.json"), json!([tok(TOKEN_A, A), tok(TOKEN_B, B)]).to_string()).unwrap();
    let dev = |id: &str, owner: &str, k: &SigningKey| json!({"id": id, "owner": owner, "name": "Pixel 9", "key": B64.encode(k.verifying_key().to_bytes()), "paired": "2026-11-19T00:00:00Z"});
    std::fs::write(d.join("devices.json"), json!([dev(PHONE_A, A, &phone_key(1)), dev(PHONE_B, B, &phone_key(2))]).to_string()).unwrap();
    super::confirm(d, &[A]);
}

/// The server on a data directory that is laid out.
pub fn serve_at(dir: tempfile::TempDir) -> Server {
    let d = dir.path();
    let (mut child, addr) = super::serve(
        |addr| super::flags(&["-data", &d.to_string_lossy(), "-log-dir", &d.join("log-rs").to_string_lossy(), "-public-url", &format!("http://{addr}"), "-web", "", "-docs", "", "-sse-ping-ms", "200"]),
        true,
    );
    let out = Arc::new(Mutex::new(String::new()));
    for pipe in [Box::new(child.stdout.take().unwrap()) as Box<dyn Read + Send>, Box::new(child.stderr.take().unwrap())] {
        let out = out.clone();
        std::thread::spawn(move || {
            for l in BufReader::new(pipe).lines().map_while(Result::ok) {
                out.lock().unwrap().push_str(&(l + "\n"));
            }
        });
    }
    Server { child, addr, dir, out }
}

pub struct Resp {
    pub status: u16,
    pub body: String,
}

impl Resp {
    pub fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or_else(|_| panic!("not JSON ({}): {}", self.status, self.body))
    }
}

/// A chunked body put together, in bytes (audio is not UTF-8).
pub fn dechunk(mut rest: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    while let Some(i) = rest.windows(2).position(|w| w == b"\r\n") {
        let Some(n) = std::str::from_utf8(&rest[..i]).ok().and_then(|l| usize::from_str_radix(l.trim(), 16).ok()) else { break };
        let tail = &rest[i + 2..];
        if n == 0 || tail.len() < n {
            break;
        }
        out.extend_from_slice(&tail[..n]);
        rest = tail[n..].strip_prefix(b"\r\n").unwrap_or(&tail[n..]);
    }
    out
}

impl Server {
    pub fn call(&self, method: &str, path: &str, headers: &[(&str, String)], body: &[u8]) -> Resp {
        let mut s = TcpStream::connect(&self.addr).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
        let mut req = format!("{method} {path} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\nContent-Length: {}\r\n", self.addr, body.len());
        for (k, v) in headers {
            req.push_str(&format!("{k}: {v}\r\n"));
        }
        req.push_str("\r\n");
        s.write_all(req.as_bytes()).unwrap();
        s.write_all(body).unwrap();
        let mut raw = Vec::new();
        let _ = s.read_to_end(&mut raw);
        let at = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap_or(raw.len());
        let (head, b) = (String::from_utf8_lossy(&raw[..at]).into_owned(), raw.get(at + 4..).unwrap_or(b""));
        let status = head.split(' ').nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
        let b = if head.to_ascii_lowercase().contains("transfer-encoding: chunked") { dechunk(b) } else { b.to_vec() };
        let body = String::from_utf8_lossy(&b).into_owned();
        Resp { status, body }
    }

    pub fn bearer(t: &str) -> (&'static str, String) {
        ("Authorization", format!("Bearer {t}"))
    }

    pub fn mcp(&self, token: &str, tool: &str, args: Value) -> (bool, Value) {
        let body = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": tool, "arguments": args}}).to_string();
        let r = self.call("POST", "/mcp", &[Server::bearer(token), ("Content-Type", "application/json".into()), ("Accept", "application/json, text/event-stream".into())], body.as_bytes());
        let mut v = r.json();
        if v.get("result").is_none() {
            // an SSE-framed answer: its data line
            let line = r.body.lines().find_map(|l| l.strip_prefix("data: ")).unwrap_or_else(|| panic!("no MCP answer: {}", r.body)).to_string();
            v = serde_json::from_str(&line).unwrap();
        }
        let res = &v["result"];
        let text = res["content"][0]["text"].as_str().unwrap_or("");
        (res["isError"] == true, serde_json::from_str(text).unwrap_or(json!(text)))
    }

    /// A `BtwDevice` signature over a request, as a paired phone makes it.
    pub fn signed(&self, dev: &str, key: &SigningKey, method: &str, path: &str, body: &[u8]) -> (&'static str, String) {
        let ts = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
        let msg = format!("btw-pair/2 request\nsite: {SITE}\ndevice: {dev}\nmethod: {method}\npath: {path}\nts: {ts}\nbody: {}", hex::encode(Sha256::digest(body)));
        ("Authorization", format!("BtwDevice {dev}.{ts}.{}", B64.encode(key.sign(msg.as_bytes()).to_bytes())))
    }

    /// The session cookie of `uid`, on this site's own page.
    pub fn cookie(&self, uid: &str) -> [(&'static str, String); 3] {
        let exp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64 + 7 * 24 * 3600;
        let c = beatscript_serve::playlists::auth::Auth::make_cookie_for_test(&[42u8; 32], uid, exp);
        [("Cookie", format!("btw_session={c}")), ("Sec-Fetch-Site", "same-origin".into()), ("Origin", format!("http://{}", self.addr))]
    }

    /// The connector's whole sign-in as `uid`: register, the consent page, Allow, the code for a token.
    pub fn connect(&self, uid: &str) -> String {
        let to = "http://localhost:33418/callback";
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        let json_type = ("Content-Type", "application/json".to_string());
        let c = self.call("POST", "/oauth/register", &[json_type.clone()], json!({"client_name": "A client", "redirect_uris": [to], "token_endpoint_auth_method": "none"}).to_string().as_bytes());
        let client = c.json()["client_id"].as_str().unwrap_or_else(|| panic!("{}", c.body)).to_string();
        let esc = |x: &str| x.bytes().map(|b| format!("%{b:02X}")).collect::<String>();
        let resource = esc(&format!("http://{}/mcp", self.addr));
        let q = format!("response_type=code&client_id={client}&redirect_uri={}&code_challenge={}&code_challenge_method=S256&state=s&resource={resource}", esc(to), B64.encode(Sha256::digest(verifier)));
        let page = self.call("GET", &format!("/oauth/authorize?{q}"), &self.cookie(uid), b"").body;
        let attr = |k: &str| page.split_once(&format!("id=\"approve\"")).and_then(|(_, p)| p.split_once(&format!("{k}=\""))).map(|(_, p)| p.split('"').next().unwrap().to_string()).unwrap_or_else(|| panic!("{k}: {page}"));
        let mut h = self.cookie(uid).to_vec();
        h.push(json_type);
        let r = self.call("POST", "/oauth/authorize", &h, json!({"req": attr("data-req"), "consent": attr("data-consent"), "approve": true}).to_string().as_bytes());
        let url = r.json()["redirect"].as_str().unwrap_or_else(|| panic!("{}", r.body)).to_string();
        let code = url.split_once("code=").unwrap().1.split('&').next().unwrap().to_string();
        let f = format!("grant_type=authorization_code&code={code}&client_id={client}&redirect_uri={}&code_verifier={verifier}&resource={resource}", esc(to));
        let r = self.call("POST", "/oauth/token", &[("Content-Type", "application/x-www-form-urlencoded".into())], f.as_bytes());
        r.json()["access_token"].as_str().unwrap_or_else(|| panic!("{}", r.body)).to_string()
    }

    /// Open the phone's event stream (signed as a paired phone does); events arrive on the receiver.
    pub fn device_stream(&self, dev: &str, key: &SigningKey) -> (std::sync::mpsc::Receiver<String>, TcpStream) {
        let path = "/api/device/events";
        let ts = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
        let msg = format!("btw-pair/2 request\nsite: {SITE}\ndevice: {dev}\nmethod: GET\npath: {path}\nts: {ts}\nbody: {}", hex::encode(Sha256::digest(b"")));
        let sig = B64.encode(key.sign(msg.as_bytes()).to_bytes());
        let mut s = TcpStream::connect(&self.addr).unwrap();
        s.write_all(format!("GET {path} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\nAccept: text/event-stream\r\nAuthorization: BtwDevice {dev}.{ts}.{sig}\r\n\r\n", self.addr).as_bytes()).unwrap();
        let keep = s.try_clone().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for l in BufReader::new(s).lines().map_while(Result::ok) {
                if let Some(d) = l.strip_prefix("data: ") {
                    if tx.send(d.to_string()).is_err() {
                        break;
                    }
                }
            }
        });
        (rx, keep)
    }

    /// Every byte the server wrote under its data directory, and everything it printed.
    pub fn everything_written(&self) -> String {
        fn walk(p: &Path, out: &mut String) {
            for e in std::fs::read_dir(p).unwrap().flatten() {
                let q = e.path();
                if q.is_dir() {
                    walk(&q, out);
                } else if let Ok(b) = std::fs::read(&q) {
                    out.push_str(&String::from_utf8_lossy(&b));
                }
            }
        }
        let mut out = String::new();
        walk(self.dir.path(), &mut out);
        out.push_str(&self.out.lock().unwrap());
        out
    }
}
