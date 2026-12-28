//! The storage gate and the private relay, end to end against the real `beatscript-serve` binary on a temp data directory.
//!
//! - `every_write_site_is_known`: reads `src/` and fails when a file writes to disk that is not on the list below,
//!   or when a program can be written by anything but `gate::write_program`, or a caller of it skips `gate::admit`.
//! - `every_write_route_is_gated`: the routes that take a body are each either a program write path exercised below
//!   or on the short list of routes that store no program.
//! - `write_paths_refuse_what_is_not_cc`: each program write path, over HTTP and MCP, stores CC programs and refuses
//!   the rest with the gate's message.
//! - `private_push_*`: a private push reaches the phone sealed, opens there, and leaves nothing behind (the data
//!   directory and the server's output are searched for it); another account's phone and an unconnected one are
//!   refused.
//! - `*_arrive_formatted`: what eval, load, queue, share and push_private (and the phone push route) hand on is the text
//!   `fmt` prints (header lines and comments kept), with the CID of the text sent; what does not read goes on unchanged.
//! - `write_paths_keep_the_from_lines`: the save round trip of a text with `# from:` lines (an eject's provenance), over
//!   `PUT /api/shares`, `PUT /api/programs` and MCP `share`: the canonical text is stored, the lines are kept as
//!   `meta.based_on` and read back (`GET /api/programs`, its `.beatscript`, MCP `open`, the page's JSON-LD `isBasedOn`), and lineage
//!   counts each save as vendoring what the lines name (`vendoredFrom`).
//!
//! `cargo test -p beatscript-serve --test storage_gate`.

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use base64::Engine;
use ed25519_dalek::{Signer, SigningKey};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

const SITE: &str = "siteSITEsiteSITEsite01";
const A: &str = "ed25519:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const B: &str = "ed25519:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const TOKEN_A: &str = "btw_tokenAtokenAtokenAtokenAtokenAtokenAtokenA";
const TOKEN_B: &str = "btw_tokenBtokenBtokenBtokenBtokenBtokenBtokenB";
const PHONE_A: &str = "devPHONEdevPHONEdevPHO";
const PHONE_B: &str = "devOTHERdevOTHERdevOTH";

const PLAIN: &str = "tempo 120\ndeck A: kick x ~ x ~\n";
const PLAIN2: &str = "tempo 124\ndeck A: kick x ~ ~ x\n";
const PLAIN3: &str = "tempo 126\ndeck A: kick x x ~ x\n";
const PLAIN4: &str = "tempo 132\ndeck A: kick x ~ x x\n";
/// A cover-like private program: a local sample (by its hash) and `use restricted`.
const PRIVATE: &str = "use restricted\nsample harp from \"sha256:2d711642b726b04401627ca9fbac32f5c8530fb1903cc4db02258717921a4881\" license restricted-private else bright-pluck\ntempo 120\ndeck A: kick x ~ x ~ | bass c2 ~ c2 ~ inst=harp\n";
/// The same with an open-tagged sample and no `use restricted`: still a sample, still refused.
const OPEN_SAMPLE: &str = "sample harp from \"sha256:2d711642b726b04401627ca9fbac32f5c8530fb1903cc4db02258717921a4881\" license cc0 else bright-pluck\ntempo 120\ndeck A: kick x ~ x ~ | bass c2 ~ c2 ~ inst=harp\n";
/// A file put on a deck by its content address (`asset` is asset-bearing in the registry), with no `use restricted`: an asset,
/// refused. Before the registry flag, check did not count it, and this text was stored.
const DO_ASSET: &str = "tempo 120\ndeck A: kick x ~ x ~\ndo deck file deck=A asset=\"sha256:2d711642b726b04401627ca9fbac32f5c8530fb1903cc4db02258717921a4881\"\n";
/// The same file as a loop on the row, with `use restricted`.
const DO_LOOP_ASSET: &str = "use restricted\ntempo 120\ndeck A: kick x ~ x ~\ndo loops library_load asset=\"sha256:2d711642b726b04401627ca9fbac32f5c8530fb1903cc4db02258717921a4881\"\n";

/// The CID of a text that checks; a text that does not (DO_ASSET) has none, and is sent under this one: the refusal comes
/// before the CID is compared.
const UNCHECKED_CID: &str = "z111111111111111111111111111111";

fn cid_of(text: &str) -> String {
    let v: Value = serde_json::from_str(&beatscript_api::check_json(text)).unwrap();
    v["cid"].as_str().unwrap_or(UNCHECKED_CID).to_string()
}

// ---------- the source tree ----------

/// Every file under src/ that writes to disk (outside its tests), how many write calls it has, and what it writes.
/// Adding a write anywhere fails this test until it is listed here, with what it stores.
const WRITERS: &[(&str, usize, &str)] = &[
    ("gate.rs", 2, "programs/<cid>.json: the only program write (temp file + link(2)), after gate::admit; a BeatScript 1 program's BeatScript 2 twin goes through the same write"),
    ("migrate.rs", 5, "migrate-rename: the backup archive (outside the data dir, create_new, 0600), and the render cache's links and .meta copies for a twin (render/ only); the twins themselves go through gate::write_twin"),
    ("accounts.rs", 4, "accounts.json (0600): which accounts have a confirmed email, the address encrypted, its HMAC, a pending link's token hash; mail-count.json: how many emails went out today: no programs"),
    ("accounts/mail.rs", 4, "the confirmation email: to the mail command's standard input, or to a file in -mail-outbox (development only): no programs"),
    ("authsvc.rs", 5, "session.secret, tokens.json (sign-in): no programs"),
    ("cards.rs", 3, "the share-card PNG cache, keyed by the CID of a stored program or an example (a link's own text is never drawn): images, no program text"),
    ("hub.rs", 2, "site.json: no programs"),
    ("hub/pair.rs", 3, "devices.json (paired phones' public keys): no programs"),
    ("log.rs", 5, "access-<day>.jsonl (method, path, status, size, hashed address): no bodies"),
    ("playlists/store.rs", 3, "playlists: names and CIDs of admitted programs, never their text"),
    ("public.rs", 2, "site.json: no programs"),
    ("service.rs", 10, "the render cache: audio of stored (admitted) programs and examples"),
    ("export_route.rs", 6, "the export cache: MIDI and stem zips (with manifest.json) of stored (admitted) programs and examples, like the render cache"),
    ("opendata.rs", 4, "dumps/: archives of the public CC0 programs already admitted to programs/ (gate.rs), and latest.json: no new program"),
    ("ontology/query.rs", 1, "the SPARQL worker's stdin (a pipe, not a file): nothing on disk"),
    ("beta.rs", 3, "beta-signups.json: Android beta requests (email, name, status): no programs"),
    ("oauth.rs", 3, "oauth.json: OAuth clients, codes and tokens (hashed): no programs"),
    ("diagnostics.rs", 2, "diagnostics/lexicon-harvest.jsonl: lyric words, their phonemes and program CIDs, never program text or a caller (docs/beatscript/lexicon-harvest.md)"),
    ("feedback.rs", 3, "feedback/<id>.json (dir 0700, files 0600): a bug report, request or note, optionally signed, kept 365 days, owner-read only (docs/FEEDBACK.md): never program text"),
];

const WRITE_CALLS: &[&str] = &["fs::write(", "File::create(", "hard_link(", ".create(true)", ".create_new(true)", "File::options()", "fs::rename(", "write_all("];

fn src_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            src_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// A file's lines outside `#[cfg(test)]` (a test module runs to the end of the file in this crate) and outside
/// `tests.rs` files.
fn live_lines(p: &Path) -> Vec<String> {
    if p.file_name().is_some_and(|n| n == "tests.rs") {
        return Vec::new();
    }
    let s = std::fs::read_to_string(p).unwrap();
    s.lines().take_while(|l| !l.trim_start().starts_with("#[cfg(test)]")).filter(|l| !l.trim_start().starts_with("//")).map(str::to_string).collect()
}

#[test]
fn every_write_site_is_known() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    src_files(&root, &mut files);
    let mut found: Vec<(String, usize)> = Vec::new();
    for p in &files {
        let rel = p.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
        let lines = live_lines(p);
        let n: usize = lines.iter().map(|l| WRITE_CALLS.iter().map(|w| l.matches(*w).count()).sum::<usize>()).sum();
        if n > 0 {
            found.push((rel.clone(), n));
        }
        let text = lines.join("\n");
        // a program is written by gate::write_program and nothing else
        if rel != "gate.rs" && rel != "migrate.rs" {
            assert!(!text.contains("hard_link("), "{rel}: link(2) is how a program is stored; only gate.rs may do it");
        }
        // migrate.rs links render files, never programs: its one link is in its render step
        if rel == "migrate.rs" {
            let at = lines.iter().position(|l| l.contains("hard_link(")).expect("migrate.rs links render files");
            assert_eq!(lines.iter().filter(|l| l.contains("hard_link(")).count(), 1);
            let within = lines[..at].iter().rev().find(|l| l.trim_start().starts_with("fn ") || l.trim_start().starts_with("pub fn "));
            assert!(within.is_some_and(|l| l.contains("fn link_renders(")), "migrate.rs: its link is the render step's (link_renders), not a program write");
        }
        if text.contains("write_program(") && rel != "gate.rs" {
            assert!(text.contains("gate::admit(") || text.contains("admit_as("), "{rel} calls gate::write_program without gate::admit");
        }
    }
    found.sort();
    let mut want: Vec<(String, usize)> = WRITERS.iter().map(|(f, n, _)| (f.to_string(), *n)).collect();
    want.sort();
    assert_eq!(found, want, "the files that write to disk changed: list the new write in WRITERS with what it stores (and gate it if it stores a program)");
    // the callers of the one writer: each program write path's module
    let callers: Vec<String> = files
        .iter()
        .filter(|p| live_lines(p).iter().any(|l| l.contains("gate::write_program(")))
        .map(|p| p.strip_prefix(&root).unwrap().to_string_lossy().into_owned())
        .collect();
    let mut callers = callers;
    callers.sort();
    assert_eq!(callers, ["cards.rs", "compose.rs", "store.rs"], "who stores programs changed");
    // the proof that a caller may publish is made by Accounts::publisher alone; the operator's is for the command line
    let operator: Vec<String> = files
        .iter()
        .filter(|p| live_lines(p).iter().any(|l| l.contains("Publisher::operator()")))
        .map(|p| p.strip_prefix(&root).unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(operator, ["migrate.rs"], "only migrate-rename stores as the operator: a request asks Accounts::publisher");
}

/// The routes that take a body (or, for the render route, a program in the URL), from the source, each either a
/// program write path (tested below) or a route that stores no program.
#[test]
fn every_write_route_is_gated() {
    // program write paths: (route, where it is exercised)
    let gated = [
        "PUT /api/programs/{cid}",       // write_paths_refuse_what_is_not_cc
        "PUT /api/shares/{cid}",         // write_paths_refuse_what_is_not_cc (bearer; a phone signs the same route)
        "GET /api/render/{cid}",         // <cid>.<packed>: write_paths_refuse_what_is_not_cc
        "POST /mcp",                     // share, render, record, queue: write_paths_refuse_what_is_not_cc
        "POST /api/playlists",           // tests/playlists.rs items_must_name_admitted_programs
        "PUT /api/playlists/{id}",       // same
        "POST /api/playlists/{id}/items", // same
        "POST /api/marks",               // tests/playlists.rs marks_*: a mark or a draft names an admitted program, else it is skipped
        "POST /api/marks/sync",          // same
        "POST /api/drafts",              // same
        "POST /api/generate",            // generate_and_store -> compose::put (gated)
    ];
    // routes with a body that store no program
    let not_programs = [
        "/api/check", "/api/fmt", "/api/share", "/api/open", "/api/qr", "/api/station", // answers only
        "/api/auth/", "/pair", "/api/pair", "/api/devices", "/api/device", "/api/session", // sign-in, pairing, the hub (memory)
        "/api/admin", "/api/playlists/{id}/share", "/api/playlists/{id}/items/{item}", "/api/playlists/p/{token}",
        "/api/beta/signup", "/api/beta/status", "/api/beta/remove", // the Android beta list (beta-signups.json): an email, no program
        "/api/lineage/{cid}", // reads stored programs' lineage, writes nothing
        "/api/marks/{id}", "/api/drafts/{id}", // a removal of one of the account's drafts or marks: no program
    ];
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    src_files(&root, &mut files);
    let mut routes = Vec::new();
    for p in &files {
        for l in live_lines(p) {
            // the route table: `.route("…", …)` and the `for p in ["…", …]` lists the hub and sign-in mount
            let t = l.trim_start();
            if !(t.starts_with(".route(") || t.starts_with("\"/") || t.starts_with("for p in [")) {
                continue;
            }
            for (i, _) in l.match_indices("\"/") {
                let rest = &l[i + 1..];
                let Some(end) = rest.find('"') else { continue };
                let r = &rest[..end];
                if r.starts_with("/api/") || r == "/mcp" || r == "/pair" {
                    routes.push(r.to_string());
                }
            }
        }
    }
    routes.sort();
    routes.dedup();
    assert!(routes.iter().any(|r| r == "/api/shares/{cid}") && routes.iter().any(|r| r == "/api/device/events"), "the route scan found {routes:?}");
    let mut unknown = Vec::new();
    for r in routes {
        let ok = gated.iter().any(|g| g.split(' ').nth(1) == Some(r.as_str()))
            || not_programs.iter().any(|n| r == *n || (n.ends_with('/') && r.starts_with(n)) || r.starts_with(&format!("{n}/")) || r == *n)
            || is_read_only(&r);
        if !ok {
            unknown.push(r);
        }
    }
    assert!(unknown.is_empty(), "routes neither gated program write paths nor known to store no program (add each to one list): {unknown:?}");
}

fn is_read_only(r: &str) -> bool {
    // GET-only routes (no body): the static API
    ["/api/info", "/api/instruments", "/api/examples", "/api/render/{cid}/status", "/api/shares/", "/api/programs/"].iter().any(|p| r == *p || r.starts_with(p))
}

// ---------- a live server ----------

struct Server {
    child: Child,
    addr: String,
    dir: tempfile::TempDir,
    out: Arc<Mutex<String>>,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn phone_key(seed: u8) -> SigningKey {
    SigningKey::from_bytes(&[seed; 32])
}

fn start() -> Server {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    std::fs::write(d.join("session.secret"), hex::encode([42u8; 32]) + "\n").unwrap();
    std::fs::write(d.join("site.json"), json!({"site_id": SITE, "created": "2026-11-19T00:00:00Z"}).to_string()).unwrap();
    let tok = |t: &str, u: &str| json!({"hash": hex::encode(Sha256::digest(t.as_bytes())), "user": u, "created": "2026-11-19T00:00:00Z"});
    std::fs::write(d.join("tokens.json"), json!([tok(TOKEN_A, A), tok(TOKEN_B, B)]).to_string()).unwrap();
    let dev = |id: &str, owner: &str, k: &SigningKey| json!({"id": id, "owner": owner, "name": "Pixel 9", "key": B64.encode(k.verifying_key().to_bytes()), "paired": "2026-11-19T00:00:00Z"});
    std::fs::write(d.join("devices.json"), json!([dev(PHONE_A, A, &phone_key(1)), dev(PHONE_B, B, &phone_key(2))]).to_string()).unwrap();
    common::confirm(d, &[A]);
    let (mut child, addr) = common::serve(
        |addr| common::flags(&["-data", &d.to_string_lossy(), "-log-dir", &d.join("log-rs").to_string_lossy(), "-public-url", &format!("http://{addr}"), "-web", "", "-docs", "", "-sse-ping-ms", "200"]),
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

struct Resp {
    status: u16,
    body: String,
}

impl Resp {
    fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or_else(|_| panic!("not JSON ({}): {}", self.status, self.body))
    }
}

/// A chunked body put together, in bytes (audio is not UTF-8).
fn dechunk(mut rest: &[u8]) -> Vec<u8> {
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
    fn call(&self, method: &str, path: &str, headers: &[(&str, String)], body: &[u8]) -> Resp {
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

    fn bearer(t: &str) -> (&'static str, String) {
        ("Authorization", format!("Bearer {t}"))
    }

    fn mcp(&self, token: &str, tool: &str, args: Value) -> (bool, Value) {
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
    fn signed(&self, dev: &str, key: &SigningKey, method: &str, path: &str, body: &[u8]) -> (&'static str, String) {
        let ts = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
        let msg = format!("btw-pair/2 request\nsite: {SITE}\ndevice: {dev}\nmethod: {method}\npath: {path}\nts: {ts}\nbody: {}", hex::encode(Sha256::digest(body)));
        ("Authorization", format!("BtwDevice {dev}.{ts}.{}", B64.encode(key.sign(msg.as_bytes()).to_bytes())))
    }

    /// The session cookie of `uid`, on this site's own page.
    fn cookie(&self, uid: &str) -> [(&'static str, String); 3] {
        let exp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64 + 7 * 24 * 3600;
        let c = beatscript_serve::playlists::auth::Auth::make_cookie_for_test(&[42u8; 32], uid, exp);
        [("Cookie", format!("btw_session={c}")), ("Sec-Fetch-Site", "same-origin".into()), ("Origin", format!("http://{}", self.addr))]
    }

    /// The connector's whole sign-in as `uid`: register, the consent page, Allow, the code for a token.
    fn connect(&self, uid: &str) -> String {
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
    fn device_stream(&self, dev: &str, key: &SigningKey) -> (std::sync::mpsc::Receiver<String>, TcpStream) {
        let path = "/api/device/events";
        let ts = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
        let msg = format!("btw-pair/2 request\nsite: {SITE}\ndevice: {dev}\nmethod: GET\npath: {path}\nts: {ts}\nbody: {}", hex::encode(Sha256::digest(b"")));
        let sig = B64.encode(key.sign(msg.as_bytes()).to_bytes());
        let mut s = TcpStream::connect(&self.addr).unwrap();
        s.write_all(format!("GET {path} HTTP/1.1\r\nHost: {}\r\nAccept: text/event-stream\r\nAuthorization: BtwDevice {dev}.{ts}.{sig}\r\n\r\n", self.addr).as_bytes()).unwrap();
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
    fn everything_written(&self) -> String {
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

fn wait_for(rx: &std::sync::mpsc::Receiver<String>, typ: &str) -> Value {
    let t0 = Instant::now();
    loop {
        let left = Duration::from_secs(15).saturating_sub(t0.elapsed());
        let d = rx.recv_timeout(left).unwrap_or_else(|_| panic!("no {typ} event"));
        let v: Value = serde_json::from_str(&d).unwrap_or(Value::Null);
        if v["type"] == typ {
            return v;
        }
    }
}

fn wait_connected(s: &Server, token: &str, dev: &str) {
    let t0 = Instant::now();
    loop {
        let (_, v) = s.mcp(token, "devices", json!({}));
        if v["devices"].as_array().is_some_and(|l| l.iter().any(|d| d["id"] == dev && d["connected"] == true)) {
            return;
        }
        assert!(t0.elapsed() < Duration::from_secs(10), "the phone never showed as connected: {v}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn pack(text: &str) -> String {
    B64.encode(miniz_oxide::deflate::compress_to_vec(text.as_bytes(), 9))
}

// ---------- the program write paths ----------

#[test]
fn write_paths_refuse_what_is_not_cc() {
    let s = start();
    let cc_only = beatscript_serve::gate::CC_ONLY;
    let text_plain = ("Content-Type", "text/plain".to_string());
    let programs = s.dir.path().join("programs");

    // PUT /api/programs/<cid>: a plain program is stored CC0; samples and private are refused
    let r = s.call("PUT", &format!("/api/programs/{}", cid_of(PLAIN)), &[Server::bearer(TOKEN_A), text_plain.clone()], PLAIN.as_bytes());
    assert_eq!(r.status, 201, "{}", r.body);
    assert_eq!(r.json()["meta"]["license"], "CC0-1.0");
    for t in [PRIVATE, OPEN_SAMPLE, DO_ASSET, DO_LOOP_ASSET] {
        let r = s.call("PUT", &format!("/api/programs/{}", cid_of(t)), &[Server::bearer(TOKEN_A), text_plain.clone()], t.as_bytes());
        assert_eq!((r.status, r.json()["error"]["code"].as_str().map(str::to_string)), (422, Some("restricted".into())), "{}", r.body);
    }

    // PUT /api/shares/<cid> (signed in): CC licences are stored as asked; anything else is refused with the gate's message
    let share = |text: &str, rights: Value| {
        let mut b = json!({"text": text});
        b.as_object_mut().unwrap().extend(rights.as_object().unwrap().clone());
        s.call("PUT", &format!("/api/shares/{}", cid_of(text)), &[Server::bearer(TOKEN_A), ("Content-Type", "application/json".into())], b.to_string().as_bytes())
    };
    let r = share(PLAIN2, json!({"license": "cc-by-4.0"}));
    assert_eq!(r.status, 201, "{}", r.body);
    assert_eq!(r.json()["meta"]["license"], "CC-BY-4.0");
    for lic in ["all-rights-reserved", "MIT", "LicenseRef-cover"] {
        let r = share(PLAIN3, json!({"license": lic}));
        assert_eq!(r.status, 422, "{lic}: {}", r.body);
        assert_eq!(r.json()["error"]["code"], "not_creative_commons", "{lic}");
        assert!(r.json()["error"]["message"].as_str().unwrap().starts_with(cc_only), "{}", r.body);
    }
    assert_eq!(share(PLAIN3, json!({"visibility": "private"})).status, 422);
    assert_eq!(share(PRIVATE, json!({})).status, 422);
    assert!(!programs.join(format!("{}.json", cid_of(PLAIN3))).exists());

    // the render route's <cid>.<packed> store
    let r = s.call("GET", &format!("/api/render/{}.{}/status", cid_of(PRIVATE), pack(PRIVATE)), &[Server::bearer(TOKEN_A)], b"");
    assert!(r.status == 422 || r.status == 404, "{} {}", r.status, r.body);
    let r = s.call("HEAD", &format!("/api/render/{}.{}?format=wav", cid_of(OPEN_SAMPLE), pack(OPEN_SAMPLE)), &[Server::bearer(TOKEN_A)], b"");
    assert_eq!(r.status, 422, "{}", r.body);
    assert!(!programs.join(format!("{}.json", cid_of(OPEN_SAMPLE))).exists());

    // MCP share (signed in): stored only under a CC licence; the inline link is still given
    let (err, v) = s.mcp(TOKEN_A, "share", json!({"text": PLAIN4, "license": "all-rights-reserved"}));
    assert!(!err, "{v}");
    assert_eq!(v["stored"], false, "{v}");
    assert!(v["short_note"].as_str().unwrap().contains(cc_only), "{v}");
    assert!(v["url"].as_str().unwrap().contains('#'));
    assert!(!programs.join(format!("{}.json", cid_of(PLAIN4))).exists());
    let (err, v) = s.mcp(TOKEN_A, "share", json!({"text": PLAIN4, "license": "CC-BY-SA-4.0"}));
    assert!(!err && v["stored"] == true, "{v}");
    assert_eq!(v["meta"]["license"], "CC-BY-SA-4.0");
    // MCP render and record with text: a private program is not stored or rendered
    for tool in ["render", "record"] {
        let (err, v) = s.mcp(TOKEN_A, tool, json!({"text": PRIVATE}));
        assert!(err, "{tool}: {v}");
    }
    // MCP queue: an item must be an example or an admitted program (no session here: the gate answers first)
    std::fs::write(programs.join("zARR.json"), "{}").unwrap();

    // what is stored now, all admitted
    let bad = beatscript_serve::gate::audit_dir(&programs);
    assert_eq!(bad.len(), 1, "{bad:?}");
    assert_eq!(bad[0].0, "zARR.json");
    let n = std::fs::read_dir(&programs).unwrap().count();
    assert_eq!(n, 7, "PLAIN, PLAIN2, PLAIN4, their BeatScript 2 twins and the planted file");
}

// ---------- who may publish ----------

/// Every path that stores or publishes a program, asked signed out, signed in with no confirmed email (B) and confirmed (A).
#[test]
fn every_path_needs_a_confirmed_email() {
    let s = start();
    let programs = s.dir.path().join("programs");
    let stored = |t: &str| programs.join(format!("{}.json", cid_of(t))).exists();
    let count = || std::fs::read_dir(&programs).map(|d| d.count()).unwrap_or(0);
    let code = |r: &Resp| r.json()["error"]["code"].as_str().unwrap_or("").to_string();
    // a program of its own for each path: (what, method, path, content type, body)
    let song = |i: usize| format!("tempo {}\ndeck A: kick x ~ x ~\n", 70 + i);
    let t: Vec<String> = (0..8).map(song).collect();
    let http = [
        ("PUT /api/programs", "PUT", format!("/api/programs/{}", cid_of(&t[0])), "text/plain", t[0].clone()),
        ("PUT /api/shares", "PUT", format!("/api/shares/{}", cid_of(&t[1])), "application/json", json!({"text": t[1]}).to_string()),
        ("GET /api/render/<cid>.<packed>", "GET", format!("/api/render/{}.{}?format=wav", cid_of(&t[2]), pack(&t[2])), "text/plain", String::new()),
        ("HEAD /api/render/<cid>.<packed>", "HEAD", format!("/api/render/{}.{}", cid_of(&t[3]), pack(&t[3])), "text/plain", String::new()),
        ("GET /api/render/<cid>.<packed> midi", "GET", format!("/api/render/{}.{}?format=midi", cid_of(&t[4]), pack(&t[4])), "text/plain", String::new()),
    ];
    for (what, m, path, ct, body) in &http {
        for (who, cred, want) in [("signed out", None, (401, "auth_required")), ("unconfirmed", Some(TOKEN_B), (403, "confirm_email"))] {
            let mut h = vec![("Content-Type", ct.to_string())];
            h.extend(cred.map(Server::bearer));
            let r = s.call(m, path, &h, body.as_bytes());
            assert_eq!(r.status, want.0, "{what} {who}: {}", r.body);
            if *m != "HEAD" {
                assert_eq!(code(&r), want.1, "{what} {who}");
                assert_eq!(r.json()["error"]["confirm_url"].as_str().is_some_and(|u| u.ends_with("/confirm-email")), cred.is_some(), "{what} {who}: {}", r.body);
            }
        }
        assert_eq!(count(), 0, "{what} stored something");
    }
    for (i, (what, m, path, ct, body)) in http.iter().enumerate() {
        let r = s.call(m, path, &[Server::bearer(TOKEN_A), ("Content-Type", ct.to_string())], body.as_bytes());
        assert!(matches!(r.status, 200 | 201), "{what} confirmed: {} {}", r.status, r.body);
        assert!(stored(&t[i]), "{what} confirmed: not stored");
    }
    // a program that is stored is rendered for anyone, by its CID or by a link that carries it
    for path in [format!("/api/render/{}?format=midi", cid_of(&t[4])), format!("/api/render/{}.{}?format=midi", cid_of(&t[4]), pack(&t[4]))] {
        assert_eq!(s.call("GET", &path, &[], b"").status, 200, "{path}");
    }

    // the MCP tools: signed out, a call that stores is the 401 that starts a client's sign-in
    let n = count();
    let words = || std::fs::read_to_string(s.dir.path().join("diagnostics/lexicon-harvest.jsonl")).unwrap_or_default();
    let before = words();
    let anon = |tool: &str, args: Value| {
        let body = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": tool, "arguments": args}}).to_string();
        s.call("POST", "/mcp", &[("Content-Type", "application/json".into()), ("Accept", "application/json, text/event-stream".into())], body.as_bytes())
    };
    let text = |r: &Resp| -> Value { serde_json::from_str(r.json()["result"]["content"][0]["text"].as_str().unwrap()).unwrap() };
    let tools = [("render", json!({"text": t[5]})), ("record", json!({"text": t[5]})), ("artifact", json!({"text": t[5], "store": true})), ("embed", json!({"text": t[5], "target": "artifact", "store": true}))];
    for (tool, args) in &tools {
        let r = anon(tool, args.clone());
        assert!(r.status == 401 && r.json()["code"] == "auth_required", "{tool} signed out: {} {}", r.status, r.body);
        let (err, v) = s.mcp(TOKEN_B, tool, args.clone());
        assert!(err && v["error"]["code"] == "confirm_email" && v["error"]["confirm_url"].as_str().is_some_and(|u| u.ends_with("/confirm-email")), "{tool} unconfirmed: {v}");
    }
    // share: signed out, its self-contained link and nothing else; unconfirmed, the refusal carries that link
    let r = anon("share", json!({"text": t[6]}));
    let v = text(&r);
    assert!(v["stored"] == false && v["url"].as_str().unwrap().contains("/#z"), "{v}");
    for k in ["short_url", "short_social_url", "social_url", "jsonld_url", "embed_url"] {
        assert!(v[k].is_null(), "{k}: {v}");
    }
    let (err, v) = s.mcp(TOKEN_B, "share", json!({"text": t[6]}));
    assert!(err && v["error"]["code"] == "confirm_email" && v["error"]["details"]["url"].as_str().unwrap().contains("/#z"), "{v}");
    // generate answers everyone, and stores for a confirmed account alone: over MCP and over HTTP
    let http_gen = |cred: Option<&str>, seed: u32| {
        let mut h = vec![("Content-Type", "application/json".to_string())];
        h.extend(cred.map(Server::bearer));
        s.call("POST", "/api/generate", &h, json!({"seed": seed}).to_string().as_bytes()).json()
    };
    for v in [text(&anon("generate", json!({"seed": 11}))), s.mcp(TOKEN_B, "generate", json!({"seed": 12})).1, http_gen(None, 13), http_gen(Some(TOKEN_B), 14)] {
        assert!(v["ok"] == true && v["stored"] == false && v["url"].is_null() && v["render_url"].is_null(), "{v}");
        assert!(v["text"].is_string() && v["cid"].is_string() && v["link"].as_str().unwrap().contains(&format!("/#{}.", v["cid"].as_str().unwrap())), "{v}");
    }
    let many = text(&anon("generate", json!({"seeds": [21, 22]})));
    assert!(many["programs"].as_array().unwrap().iter().all(|p| p["ok"] == true && p["stored"] == false && p["url"].is_null()), "{many}");
    assert_eq!(count(), n, "a call with no confirmed email stored a program");
    // no word is recorded by a call that does not store
    assert_eq!(words(), before);

    for (tool, args) in &tools {
        let (err, v) = s.mcp(TOKEN_A, tool, args.clone());
        assert!(!err, "{tool} confirmed: {v}");
    }
    assert!(stored(&t[5]));
    let (_, v) = s.mcp(TOKEN_A, "share", json!({"text": t[6]}));
    assert!(v["stored"] == true && stored(&t[6]), "{v}");
    for v in [s.mcp(TOKEN_A, "generate", json!({"seed": 11})).1, http_gen(Some(TOKEN_A), 13)] {
        assert!(v["stored"] == true && v["url"].as_str().unwrap().contains("/p/z"), "{v}");
    }
    // a stored program and an example need nobody
    let r = anon("render", json!({"cid": cid_of(&t[5])}));
    assert!(r.status == 200 && r.json()["result"]["isError"] != true, "{}", r.body);

    // a link's own text is not made into a page or a picture here, and nothing of it is kept
    let secret_name = format!("#! name: Zanzibar Nights\n{}", t[7]);
    let (cid, packed) = (cid_of(&t[7]), pack(&secret_name));
    for path in [format!("/c/{cid}.{packed}"), format!("/card/{cid}.{packed}.svg")] {
        let r = s.call("GET", &path, &[], b"");
        assert!(r.status == 200 && !r.body.contains("Zanzibar"), "{path}: {} {}", r.status, r.body);
    }
    assert!(s.call("GET", &format!("/c/{cid}.{packed}"), &[], b"").body.contains(&format!("/#{cid}.{packed}")), "its open link carries the program on");
    assert_eq!(s.call("GET", &format!("/c/{cid}.{packed}.jsonld"), &[], b"").status, 404);
    let cards = |d: &Path| std::fs::read_dir(d.join("cards")).map(|l| l.flatten().filter(|e| e.file_name().to_string_lossy().contains(&cid)).count()).unwrap_or(0);
    s.call("GET", &format!("/card/{cid}.{packed}.png"), &[], b"");
    assert_eq!(cards(s.dir.path()), 0);
}

/// Every way of signing in is held to the same rule: a session cookie, a phone's signature, and the connector's OAuth token (which
/// works at `/mcp` alone).
#[test]
fn every_credential_needs_a_confirmed_email() {
    let s = start();
    let t: Vec<String> = (0..4).map(|i| format!("tempo {}\ndeck A: kick x ~ x ~\n", 90 + i)).collect();
    let put = |h: &[(&str, String)], text: &str| s.call("PUT", &format!("/api/shares/{}", cid_of(text)), h, json!({"text": text}).to_string().as_bytes());
    let phone = |dev: &str, seed: u8, text: &str| put(&[s.signed(dev, &phone_key(seed), "PUT", &format!("/api/shares/{}", cid_of(text)), json!({"text": text}).to_string().as_bytes())], text);
    let refused = |r: &Resp, what: &str| assert!(r.status == 403 && r.json()["error"]["code"] == "confirm_email", "{what}: {} {}", r.status, r.body);
    refused(&put(&s.cookie(B), &t[0]), "cookie");
    refused(&phone(PHONE_B, 2, &t[0]), "phone");
    let (a, b) = (s.connect(A), s.connect(B));
    assert!(a.starts_with("bto_") && b.starts_with("bto_"));
    for (tool, args) in [("share", json!({"text": t[0]})), ("render", json!({"text": t[0]}))] {
        let (err, v) = s.mcp(&b, tool, args);
        assert!(err && v["error"]["code"] == "confirm_email", "{tool}: {v}");
    }
    assert!(!s.dir.path().join("programs").join(format!("{}.json", cid_of(&t[0]))).exists());

    for (r, what) in [(put(&s.cookie(A), &t[0]), "cookie"), (phone(PHONE_A, 1, &t[1]), "phone")] {
        assert!(matches!(r.status, 200 | 201), "{what}: {} {}", r.status, r.body);
    }
    let (err, v) = s.mcp(&a, "share", json!({"text": t[2]}));
    assert!(!err && v["stored"] == true, "{v}");
    assert_eq!(put(&[Server::bearer(&a)], &t[3]).status, 401, "the connector's token is for /mcp");
}

/// A session cookie on a request another site made is not taken as the person's word to publish.
#[test]
fn a_cookie_from_elsewhere_publishes_nothing() {
    let s = start();
    let c = ("Cookie", format!("btw_session={}", beatscript_serve::playlists::auth::Auth::make_cookie_for_test(&[42u8; 32], A, 4_000_000_000)));
    let render = format!("/api/render/{}.{}?format=midi", cid_of(PLAIN), pack(PLAIN));
    for site in ["cross-site", "same-site", "none", ""] {
        let r = s.call("GET", &render, &[c.clone(), ("Sec-Fetch-Site", site.into())], b"");
        assert_eq!((r.status, r.json()["error"]["code"].as_str()), (403, Some("cross_site")), "{site:?}: {}", r.body);
    }
    let elsewhere = ("Origin", "https://elsewhere.example".to_string());
    for (path, body) in [(format!("/api/programs/{}", cid_of(PLAIN)), PLAIN.to_string()), (format!("/api/shares/{}", cid_of(PLAIN)), json!({"text": PLAIN}).to_string())] {
        assert_eq!(s.call("PUT", &path, &[c.clone(), elsewhere.clone()], body.as_bytes()).status, 403, "{path}");
    }
    assert!(!s.dir.path().join("programs").join(format!("{}.json", cid_of(PLAIN))).exists());
    assert_eq!(s.call("GET", &render, &[c, ("Sec-Fetch-Site", "same-origin".into())], b"").status, 200);
}

/// The whole of it over HTTP: ask, read the mail, open the page (a scanner does too), press Confirm, publish, delete.
#[test]
fn an_address_is_confirmed_by_the_button_and_leaves_no_trace() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    std::fs::write(d.join("session.secret"), hex::encode([42u8; 32]) + "\n").unwrap();
    std::fs::write(d.join("tokens.json"), json!([{"hash": hex::encode(Sha256::digest(TOKEN_A.as_bytes())), "user": A, "created": "2026-11-19T00:00:00Z"}]).to_string()).unwrap();
    std::fs::write(d.join("devices.json"), json!([{"id": PHONE_A, "owner": A, "name": "Pixel 9", "key": B64.encode(phone_key(1).verifying_key().to_bytes()), "paired": "2026-11-19T00:00:00Z"}]).to_string()).unwrap();
    let outbox = tempfile::tempdir().unwrap();
    let web = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../site/web");
    let (mut child, addr) = common::serve(
        |addr| common::flags(&["-data", &d.to_string_lossy(), "-log-dir", &d.join("log-rs").to_string_lossy(), "-public-url", &format!("http://{addr}"), "-web", &web.to_string_lossy(), "-docs", "", "-mail-command", "", "-mail-outbox", &outbox.path().to_string_lossy()]),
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
    let s = Server { child, addr, dir, out };
    let cookie = |u: &str| ("Cookie", format!("btw_session={}", beatscript_serve::playlists::auth::Auth::make_cookie_for_test(&[42u8; 32], u, 4_000_000_000)));
    let js = ("Content-Type", "application/json".to_string());
    let address = "quiet.person@mail.example.org";
    let ask = |u: &str, e: &str| s.call("POST", "/api/auth/email", &[cookie(u), js.clone()], json!({"email": e}).to_string().as_bytes());
    let mut seen = std::collections::HashSet::new();
    let mut mail = || {
        let t0 = Instant::now();
        loop {
            for e in std::fs::read_dir(outbox.path()).unwrap().flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if n.ends_with(".eml") && seen.insert(n) {
                    let m = std::fs::read_to_string(e.path()).unwrap();
                    let link = m.lines().find(|l| l.contains("/confirm-email#")).expect("the link").trim().to_string();
                    return (m, link.split_once('#').unwrap().1.to_string());
                }
            }
            assert!(t0.elapsed() < Duration::from_secs(10), "no mail");
            std::thread::sleep(Duration::from_millis(20));
        }
    };

    // the account's own cookie only: not signed out, not a pasted token, not from another site
    assert_eq!(s.call("GET", "/api/auth/email", &[], b"").status, 401);
    assert_eq!(s.call("GET", "/api/auth/email", &[Server::bearer(TOKEN_A)], b"").status, 401);
    let far = s.call("POST", "/api/auth/email", &[cookie(A), js.clone(), ("Origin", "https://elsewhere.example".into())], json!({"email": address}).to_string().as_bytes());
    assert_eq!(far.status, 403);
    assert_eq!(ask(A, "not an address").json()["error"]["code"], "bad_email");
    let r = ask(A, address);
    assert_eq!(r.status, 200, "{}", r.body);
    let v = r.json();
    assert_eq!((&v["open"], &v["confirmed"], &v["pending"], &v["address"]), (&json!(true), &json!(false), &json!("q…@m….org"), &Value::Null));
    let (m, token) = mail();
    assert!(m.contains(&format!("To: {address}")) && m.contains("30 minutes"), "{m}");

    // opening the link (GET, HEAD, as a mail scanner does, the token in the query too) confirms nothing
    for (m, p) in [("GET", "/confirm-email".to_string()), ("HEAD", "/confirm-email".into()), ("GET", format!("/confirm-email?token={token}")), ("GET", format!("/api/auth/email/confirm?token={token}"))] {
        s.call(m, &p, &[], b"");
    }
    let page = s.call("GET", "/confirm-email", &[], b"");
    assert!(page.status == 200 && page.body.contains("confirm-email.js"), "{} {}", page.status, page.body);
    assert_eq!(s.call("GET", "/api/auth/email", &[cookie(A)], b"").json()["confirmed"], false);
    assert_eq!(s.mcp(TOKEN_A, "render", json!({"text": PLAIN})).1["error"]["code"], "confirm_email");
    // the button: no sign-in, the token alone, once
    let press = |t: &str| s.call("POST", "/api/auth/email/confirm", &[js.clone()], json!({"token": t}).to_string().as_bytes());
    assert_eq!(press("nope").json()["error"]["code"], "link_expired");
    assert_eq!(press(&token).json(), json!({"confirmed": true}));
    assert_eq!(press(&token).status, 410);
    let v = s.call("GET", "/api/auth/email", &[cookie(A)], b"").json();
    assert_eq!((&v["confirmed"], &v["address"]), (&json!(true), &json!("q…@m….org")));
    // an existing key and its token publish now, with nothing else to do
    assert!(!s.mcp(TOKEN_A, "render", json!({"text": PLAIN})).0);

    // a second key with the same address: the same answers, and its own account
    let v = ask(B, address).json();
    assert_eq!((&v["confirmed"], &v["pending"], &v["address"]), (&json!(false), &json!("q…@m….org"), &Value::Null));
    let (_, token_b) = mail();
    assert_eq!(press(&token_b).status, 200);

    // no address, and no token, in anything the server keeps or prints, or in what it says over MCP and in a program's file
    std::thread::sleep(Duration::from_millis(1500)); // the access log flushes every second
    let all = s.everything_written() + &s.mcp(TOKEN_A, "open", json!({"url": cid_of(PLAIN)})).1.to_string();
    for no in [address, "quiet.person", &hex::encode(Sha256::digest(address)), &token_b, common::EMAIL_MAC_KEY] {
        assert!(!all.to_lowercase().contains(&no.to_lowercase()), "{no} was written");
    }

    // delete: this account's record, token, phone and lists go; the other account and the stored program stay
    s.call("POST", "/api/playlists", &[cookie(A), js.clone()], json!({"name": "mine", "visibility": "link"}).to_string().as_bytes());
    assert_eq!(s.call("DELETE", "/api/auth/account", &[Server::bearer(TOKEN_A)], b"").status, 401, "a token cannot");
    let r = s.call("DELETE", "/api/auth/account", &[cookie(A)], b"");
    assert_eq!(r.json(), json!({"deleted": true}), "{}", r.body);
    let left = std::fs::read_to_string(s.dir.path().join("accounts.json")).unwrap();
    assert!(!left.contains(A) && left.contains(B), "{left}");
    for f in ["tokens.json", "devices.json"] {
        assert!(!std::fs::read_to_string(s.dir.path().join(f)).unwrap().contains(A), "{f}");
    }
    assert_eq!(std::fs::read_dir(s.dir.path().join("playlists")).unwrap().count(), 0);
    assert!(s.dir.path().join("programs").join(format!("{}.json", cid_of(PLAIN))).exists());
}

/// No keys, or no sender: publishing is closed for a confirmed account too, and says so.
#[test]
fn a_server_without_keys_or_a_sender_publishes_nothing() {
    for (k, v) in [("-mail-command", ""), ("BEATSCRIPT_EMAIL_KEYS", ""), ("BEATSCRIPT_EMAIL_MAC_KEY", "")] {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        common::confirm(d, &[A]);
        std::fs::write(d.join("tokens.json"), json!([{"hash": hex::encode(Sha256::digest(TOKEN_A.as_bytes())), "user": A, "created": "2026-11-19T00:00:00Z"}]).to_string()).unwrap();
        let env: Vec<(&str, &str)> = if k.starts_with('-') { vec![] } else { vec![(k, v)] };
        let (child, addr) = common::serve_env(
            |addr| {
                let mut f = common::flags(&["-data", &d.to_string_lossy(), "-log-dir", "off", "-public-url", &format!("http://{addr}"), "-web", "", "-docs", ""]);
                if k.starts_with('-') {
                    f.extend([k.to_string(), v.to_string()]);
                }
                f
            },
            false,
            &env,
        );
        let s = Server { child, addr, dir, out: Default::default() };
        let r = s.call("PUT", &format!("/api/programs/{}", cid_of(PLAIN)), &[Server::bearer(TOKEN_A), ("Content-Type", "text/plain".into())], PLAIN.as_bytes());
        assert_eq!((r.status, r.json()["error"]["code"].as_str()), (503, Some("publishing_unavailable")), "{k}: {}", r.body);
        let (err, v) = s.mcp(TOKEN_A, "render", json!({"text": PLAIN}));
        assert!(err && v["error"]["message"].as_str().unwrap().contains("not set up"), "{k}: {v}");
        assert_eq!(s.mcp(TOKEN_A, "generate", json!({"seed": 5})).1["stored"], false, "{k}");
    }
}

// ---------- the private relay ----------

#[test]
fn private_push_reaches_the_phone_sealed_and_leaves_nothing() {
    let s = start();
    let (rx, _keep) = s.device_stream(PHONE_A, &phone_key(1));
    wait_for(&rx, "hello");
    wait_connected(&s, TOKEN_A, PHONE_A);
    // the devices tool gives the key a client seals for
    let (_, v) = s.mcp(TOKEN_A, "devices", json!({}));
    let key = v["devices"][0]["seal_key"].as_str().unwrap().to_string();
    assert_eq!(key, B64.encode(phone_key(1).verifying_key().to_bytes()));

    // sealed here (text)
    let (err, v) = s.mcp(TOKEN_A, "push_private", json!({"device": PHONE_A, "text": PRIVATE}));
    assert!(!err, "{v}");
    assert_eq!(v["sent"], true);
    let ev = wait_for(&rx, "private");
    assert!(ev.get("text").is_none() && ev.get("cid").is_none(), "{ev}");
    let envelope = ev["extra"].to_string();
    assert!(!envelope.contains("restricted") && !envelope.contains("2d711642"), "the envelope is ciphertext");
    let mut guard = beatscript_seal::ReplayGuard::default();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
    let p = guard.open(&[1u8; 32], PHONE_A, &envelope, now).unwrap();
    assert_eq!((p.kind.as_str(), p.text.as_str(), p.play), ("eval", PRIVATE, true));
    // replayed: refused on the phone
    assert_eq!(guard.open(&[1u8; 32], PHONE_A, &envelope, now).unwrap_err(), beatscript_seal::Error::Replayed);
    // tampered in transit: refused on the phone
    let mut t: Value = serde_json::from_str(&envelope).unwrap();
    let mut ct = B64.decode(t["ct"].as_str().unwrap()).unwrap();
    ct[5] ^= 1;
    t["ct"] = json!(B64.encode(ct));
    assert_eq!(beatscript_seal::open(&[1u8; 32], PHONE_A, &t.to_string()).unwrap_err(), beatscript_seal::Error::Tampered);

    // sealed by the client (sealed): the server passes the envelope on as it is
    let pk: [u8; 32] = B64.decode(&key).unwrap().try_into().unwrap();
    let mine = beatscript_seal::seal_payload(&pk, PHONE_A, &beatscript_seal::Payload::new("load", PRIVATE, false, now).unwrap()).unwrap();
    let (err, v) = s.mcp(TOKEN_A, "push_private", json!({"device": PHONE_A, "sealed": mine}));
    assert!(!err, "{v}");
    let ev = wait_for(&rx, "private");
    assert_eq!(guard.open(&[1u8; 32], PHONE_A, &ev["extra"].to_string(), now).unwrap().kind, "load");
    // garbage is not passed on
    let (err, _) = s.mcp(TOKEN_A, "push_private", json!({"device": PHONE_A, "sealed": "{\"v\":1}"}));
    assert!(err);

    // nothing of it anywhere: data dir (programs, render cache, logs, devices, playlists) and the server's output
    std::thread::sleep(Duration::from_millis(1500)); // the access log flushes every second
    let all = s.everything_written();
    for needle in ["2d711642b726b04401627ca9fbac32f5c8530fb1903cc4db02258717921a4881", "use restricted", "bright-pluck", &cid_of(PRIVATE), t["epk"].as_str().unwrap(), &t["ct"].as_str().unwrap()[..40]] {
        assert!(!all.contains(needle), "{needle} was written somewhere");
    }
    assert!(all.contains(&format!("private push: {} bytes to device {PHONE_A}", envelope.len())), "the size line: {}", s.out.lock().unwrap());
    assert!(!s.dir.path().join("programs").exists() || std::fs::read_dir(s.dir.path().join("programs")).unwrap().count() == 0);
}

#[test]
fn private_push_only_to_your_own_connected_phone() {
    let s = start();
    let (rx, keep) = s.device_stream(PHONE_A, &phone_key(1));
    wait_for(&rx, "hello");
    wait_connected(&s, TOKEN_A, PHONE_A);
    // another account's phone: as if it did not exist
    let (err, v) = s.mcp(TOKEN_B, "push_private", json!({"device": PHONE_A, "text": PRIVATE}));
    assert!(err, "{v}");
    assert!(v.to_string().contains("not_found") || v.to_string().contains("no paired phone"), "{v}");
    // no such phone, no sign-in
    assert!(s.mcp(TOKEN_A, "push_private", json!({"device": "devNOPEdevNOPEdevNOPE0", "text": PRIVATE})).0);
    // a token that is not one of ours: since OAuth (oauth.rs) /mcp answers it with a 401 that points at the resource
    // metadata, before any tool runs
    let body = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "push_private", "arguments": {"device": PHONE_A, "text": PRIVATE}}}).to_string();
    let r = s.call("POST", "/mcp", &[Server::bearer("btw_notatokenofoursnotatokenofours0000000000"), ("Content-Type", "application/json".into()), ("Accept", "application/json, text/event-stream".into())], body.as_bytes());
    assert!(r.status == 401 && r.body.contains("invalid_token"), "{} {}", r.status, r.body);
    // B's own phone is paired but not connected: nothing sent, nothing kept
    let (err, v) = s.mcp(TOKEN_B, "push_private", json!({"device": PHONE_B, "text": PRIVATE}));
    assert!(err && v.to_string().contains("not connected"), "{v}");
    // A's phone hangs up: the next push is dropped, not queued
    drop(keep);
    drop(rx);
    let t0 = Instant::now();
    loop {
        let (err, v) = s.mcp(TOKEN_A, "push_private", json!({"device": PHONE_A, "text": PRIVATE}));
        if err {
            assert!(v.to_string().contains("not connected"), "{v}");
            break;
        }
        assert!(t0.elapsed() < Duration::from_secs(10), "pushes kept being accepted after the phone left");
        std::thread::sleep(Duration::from_millis(100));
    }
    let all = s.everything_written();
    assert!(!all.contains("use restricted"));
}

// ---------- programs arrive formatted ----------

/// A program as an agent might send it: a header, a comment, loose spacing, a trailing comment, a blank run.
const LOOSE: &str = "#! btw 1\n#! name: Loose Beat\n# a beat\ntempo   124   # steady\n\n\ndeck A:   kick  e(4,16) | snare ~ x ~ x\n";
/// What `fmt` prints for it (djlive::format): the same lines, tidy, with the header, the comments and one blank line kept.
const LOOSE_FORMATTED: &str = "#! btw 1\n#! name: Loose Beat\n# a beat\ntempo 124  # steady\n\ndeck A: kick e(4, 16) | snare ~ x ~ x\n";
/// What the CID is of: no comments.
const LOOSE_CANONICAL: &str = "tempo 124\ndeck A: kick e(4, 16) | snare ~ x ~ x\n";

#[test]
fn the_fixture_is_what_fmt_prints() {
    // what the hook sends (the formatter that keeps the version: nothing upgrades silently)
    assert_eq!(beatscript_api::format_text(LOOSE).as_deref(), Some(LOOSE_FORMATTED));
    assert_eq!(cid_of(LOOSE), cid_of(LOOSE_FORMATTED));
    assert_eq!(cid_of(LOOSE), cid_of(LOOSE_CANONICAL));
    // and the fmt tool's answer: the same program in BeatScript 2, naming the CID it came from
    let v: Value = serde_json::from_str(&beatscript_api::fmt_json(LOOSE)).unwrap();
    assert_eq!(v["text"].as_str(), Some(LOOSE_FORMATTED.replacen("#! btw 1", "#! beatscript 2", 1).as_str()));
    assert_eq!(v["canonical"].as_str().map(str::to_string), Some(djlive::version::upgrade_canonical(LOOSE_CANONICAL)));
    assert_eq!(v["from_cid"], cid_of(LOOSE));
}

#[test]
fn eval_load_and_the_phone_push_arrive_formatted() {
    let s = start();
    let (rx, _keep) = s.device_stream(PHONE_A, &phone_key(1));
    wait_for(&rx, "hello");
    wait_connected(&s, TOKEN_A, PHONE_A);

    // eval: the phone gets what fmt prints, with the CID of the text that was sent
    let (err, v) = s.mcp(TOKEN_A, "eval", json!({"device": PHONE_A, "text": LOOSE}));
    assert!(!err, "{v}");
    assert_eq!(v["cid"], cid_of(LOOSE));
    let ev = wait_for(&rx, "eval");
    assert_eq!(ev["text"], LOOSE_FORMATTED);
    assert_eq!(ev["cid"], cid_of(LOOSE));
    assert_eq!(ev["name"], "Loose Beat", "the phone titles it by its name line");
    assert_eq!(cid_of(ev["text"].as_str().unwrap()), cid_of(LOOSE));

    // a program that does not read is refused as it always was (at the line and column the sender wrote), and sends nothing
    let (err, v) = s.mcp(TOKEN_A, "eval", json!({"device": PHONE_A, "text": "#! btw 1\ntempo 120  # fine\nkey\n"}));
    assert!(err, "{v}");
    assert!(v.to_string().contains("3:") || v.to_string().contains("\"line\":3"), "{v}");

    // load: a link's text, as the link carried it (its header lines and comments, verified: the same CID), formatted
    let link = serde_json::from_str::<Value>(&beatscript_api::share_json(LOOSE, None, false, "")).unwrap()["url"].as_str().unwrap().to_string();
    let (err, v) = s.mcp(TOKEN_A, "load", json!({"device": PHONE_A, "url": link}));
    assert!(!err, "{v}");
    let ev = wait_for(&rx, "load");
    assert_eq!(ev["text"], LOOSE_FORMATTED);
    assert_eq!(ev["cid"], cid_of(LOOSE));
    assert_eq!(ev["name"], "Loose Beat");
    assert_ne!(ev["text"], LOOSE_CANONICAL, "never the canonical text alone when the link says more");

    // the phone push route (the web editor's phone button): eval and load both send the formatted text
    let post = |kind: &str| {
        let body = json!({"type": kind, "text": LOOSE}).to_string();
        s.call("POST", &format!("/api/devices/{PHONE_A}/push"), &[Server::bearer(TOKEN_A), ("Content-Type", "application/json".into())], body.as_bytes())
    };
    for kind in ["eval", "load"] {
        let r = post(kind);
        assert_eq!(r.status, 200, "{kind}: {}", r.body);
        assert_eq!(r.json()["cid"], cid_of(LOOSE));
        let ev = wait_for(&rx, kind);
        assert_eq!(ev["text"], LOOSE_FORMATTED, "{kind}");
        assert_eq!(ev["name"], "Loose Beat", "{kind}");
    }
}

#[test]
fn push_private_text_is_formatted_before_it_is_sealed_and_sealed_text_is_not_touched() {
    let s = start();
    let (rx, _keep) = s.device_stream(PHONE_A, &phone_key(1));
    wait_for(&rx, "hello");
    wait_connected(&s, TOKEN_A, PHONE_A);
    let loose = "#! visibility: private\nuse restricted\nsample harp from \"sha256:2d711642b726b04401627ca9fbac32f5c8530fb1903cc4db02258717921a4881\" license restricted-private else bright-pluck   # mine\ntempo   120  # slow\n\n\ndeck A: kick  x ~ x ~ | bass c2 ~ c2 ~ inst=harp\n";
    let tidy = "#! visibility: private\nuse restricted\nsample harp from \"sha256:2d711642b726b04401627ca9fbac32f5c8530fb1903cc4db02258717921a4881\" license restricted-private else bright-pluck  # mine\ntempo 120  # slow\n\ndeck A: kick x ~ x ~ | bass c2 ~ c2 ~ inst=harp\n";
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
    let mut guard = beatscript_seal::ReplayGuard::default();
    let (err, v) = s.mcp(TOKEN_A, "push_private", json!({"device": PHONE_A, "text": loose}));
    assert!(!err, "{v}");
    let ev = wait_for(&rx, "private");
    let p = guard.open(&[1u8; 32], PHONE_A, &ev["extra"].to_string(), now).unwrap();
    assert_eq!(p.text, tidy, "the sample line stays as it was written, the rest is formatted, the header and comments are kept");
    // what does not read goes on as it is: the phone says why
    let (err, v) = s.mcp(TOKEN_A, "push_private", json!({"device": PHONE_A, "text": "tempo   120\ndeck A: kick [x ~\n", "load": true}));
    assert!(!err, "{v}");
    let p = guard.open(&[1u8; 32], PHONE_A, &wait_for(&rx, "private")["extra"].to_string(), now).unwrap();
    assert_eq!((p.kind.as_str(), p.text.as_str()), ("load", "tempo   120\ndeck A: kick [x ~\n"));
    // nothing of it is stored (the relay's promise stands)
    assert!(!s.dir.path().join("programs").exists() || std::fs::read_dir(s.dir.path().join("programs")).unwrap().count() == 0);
}

#[test]
fn share_stores_the_canonical_text_and_names_it_from_the_header() {
    let s = start();
    let (err, v) = s.mcp(TOKEN_A, "share", json!({"text": LOOSE}));
    assert!(!err, "{v}");
    assert_eq!(v["cid"], cid_of(LOOSE));
    assert_eq!(v["canonical"], LOOSE_CANONICAL);
    assert_eq!(v["stored"], true, "{v}");
    // the store keeps the canonical text (a stored text hashes to its CID); the header's name is what it is called
    assert_eq!(v["meta"]["name"], "Loose Beat", "{v}");
    let file: Value = serde_json::from_str(&std::fs::read_to_string(s.dir.path().join("programs").join(format!("{}.json", cid_of(LOOSE)))).unwrap()).unwrap();
    assert_eq!(file["text"], LOOSE_CANONICAL);
    assert_eq!(file["meta"]["name"], "Loose Beat");
    // and beside it the program as it was written (the same CID): what GET answers as `formatted` and a load by CID sends
    assert_eq!(file["formatted"], LOOSE_FORMATTED);
    assert_eq!(cid_of(file["formatted"].as_str().unwrap()), cid_of(LOOSE));
    let got = s.call("GET", &format!("/api/programs/{}", cid_of(LOOSE)), &[], b"");
    assert_eq!(got.status, 200, "{}", got.body);
    assert_eq!((got.json()["text"].clone(), got.json()["formatted"].clone()), (json!(LOOSE_CANONICAL), json!(LOOSE_FORMATTED)));
    {
        let (rx, _keep) = s.device_stream(PHONE_A, &phone_key(1));
        wait_for(&rx, "hello");
        wait_connected(&s, TOKEN_A, PHONE_A);
        let (err, v) = s.mcp(TOKEN_A, "load", json!({"device": PHONE_A, "cid": cid_of(LOOSE)}));
        assert!(!err, "{v}");
        let ev = wait_for(&rx, "load");
        assert_eq!((ev["text"].clone(), ev["cid"].clone(), ev["name"].clone()), (json!(LOOSE_FORMATTED), json!(cid_of(LOOSE)), json!("Loose Beat")));
    }
    // a name given as an argument still wins over the header
    let (_, v) = s.mcp(TOKEN_A, "share", json!({"text": "#! name: From Header\ntempo 90\ndeck A: kick x ~ ~ ~\n", "name": "Given"}));
    assert_eq!(v["meta"]["name"], "Given", "{v}");
    // the self-sealing link opens to the same program (the CID is the one of the text sent)
    let (_, o) = s.mcp(TOKEN_A, "open", json!({"url": link_of(&s, LOOSE)}));
    assert_eq!(o["cid"], cid_of(LOOSE));
}

/// A recipe's expansion is stored beside it (roadmap 6680 item 3): on each program write path (MCP share signed in, PUT
/// /api/programs, PUT /api/shares) a program with references gets its written-out program stored as a program of its own under
/// check's `expanded_cid`, through the gate, with the recipe's licence; `/p/<expanded_cid>` serves it; the two name each other
/// (the recipe's meta `expands_to`, the expansion's `expanded_from` and `based_on`, never itself), and both pages' blocks say so.
/// One that copies another's work under other rights is not stored, and the answer says why; one stored first by someone else
/// is answered with the rights its first sharer gave.
#[test]
fn a_recipe_is_stored_with_its_expansion_beside_it() {
    let s = start();
    let programs = s.dir.path().join("programs");
    let expanded_of = |t: &str| serde_json::from_str::<Value>(&beatscript_api::check_json(t)).unwrap()["expanded_cid"].as_str().unwrap().to_string();
    let file = |cid: &str| -> Value { serde_json::from_str(&std::fs::read_to_string(programs.join(format!("{cid}.json"))).unwrap_or_else(|e| panic!("{cid}: {e}"))).unwrap() };

    // MCP share, signed in (BeatScript 2: its expansion is BeatScript 2 too, served at its own CID)
    let recipe = "#! beatscript 2\n#! name: Season\narrange from template(passacaglia, @eccl3_season, upper=ode_to_joy)\n";
    let (cid, x) = (cid_of(recipe), expanded_of(recipe));
    assert_ne!(cid, x);
    let (err, v) = s.mcp(TOKEN_A, "share", json!({"text": recipe, "license": "CC-BY-4.0", "credits": ["ann"]}));
    assert!(!err && v["stored"] == true, "{v}");
    assert_eq!(v["expanded_cid"], x, "{v}");
    assert_eq!(v["expanded_url"], format!("http://{}/p/{x}", s.addr));
    let (r, e) = (file(&cid), file(&x));
    assert_eq!(r["meta"]["expands_to"], x);
    assert_eq!(e["text"], serde_json::from_str::<Value>(&beatscript_api::expand_json(recipe, false)).unwrap()["canonical"], "the expansion stored is expand's");
    let m = &e["meta"];
    assert_eq!((m["license"].as_str(), m["source"].as_str(), m["expanded_from"].as_str(), m["name"].as_str()), (Some("CC-BY-4.0"), Some("expansion"), Some(cid.as_str()), Some("Season")));
    assert_eq!(m["credits"], json!(["ann"]));
    let based = m["based_on"].as_array().unwrap();
    // (a template with nothing to write out after it: its written-out program is this expansion, so the line is its call alone)
    assert!(based.iter().any(|l| l == "template(passacaglia, @eccl3_season, upper=ode_to_joy)") && based.iter().all(|l| !l.as_str().unwrap().contains(&x)), "{m}");
    assert!(based.iter().any(|l| l == "ode_to_joy"), "{m}");
    // /p/<expanded_cid> serves it: its canonical text, and its page's block says where it came from
    let t = s.call("GET", &format!("/p/{x}.beatscript"), &[], b"");
    assert_eq!((t.status, t.body.as_str()), (200, e["text"].as_str().unwrap()));
    let page = s.call("GET", &format!("/p/{x}"), &[("Accept", "text/html".into())], b"");
    assert_eq!(page.status, 200);
    assert!(page.body.contains(&format!(r#""expandedFrom":"{cid}""#)) && page.body.contains(r#""derivation":"expanded""#), "{}", page.body);
    // and the recipe's says what it expands to, and its nested part (the theme in its role) by CID
    let page = s.call("GET", &format!("/p/{cid}"), &[("Accept", "text/html".into())], b"");
    assert!(page.body.contains(&format!(r#""expandsTo":"{x}""#)) && page.body.contains(r#""hasPart":[{"@type":"CreativeWork","@id":"z"#), "{}", page.body);
    assert_eq!(v["expansion_license"], "CC-BY-4.0");
    // the store's own audit: everything stored is admitted
    assert!(beatscript_serve::gate::audit_dir(&programs).is_empty());
    // sharing it again changes nothing (first write wins) and still answers the expansion
    let (_, v) = s.mcp(TOKEN_A, "share", json!({"text": recipe}));
    assert_eq!(v["expanded_cid"], x);

    // PUT /api/programs/<cid> (CC0)
    let recipe = "arrange from template(canon, @mgm_pease_porridge_hot, subject=[d5 c#5 b4 a4])\n";
    let (cid, x) = (cid_of(recipe), expanded_of(recipe));
    let r = s.call("PUT", &format!("/api/programs/{cid}"), &[Server::bearer(TOKEN_A), ("Content-Type", "text/plain".into())], recipe.as_bytes());
    assert_eq!(r.status, 201, "{}", r.body);
    assert_eq!(r.json()["expanded_cid"], x);
    assert_eq!(r.json()["meta"]["expands_to"], x);
    assert_eq!((file(&x)["meta"]["license"].as_str(), file(&x)["meta"]["expanded_from"].as_str()), (Some("CC0-1.0"), Some(cid.as_str())));
    let a = s.call("GET", &format!("/api/programs/{x}"), &[], b"");
    assert_eq!(a.status, 200, "{}", a.body);
    // a template with nothing to write out after it: its written-out program is the expansion, which is never based on itself
    let based: Vec<String> = file(&x)["meta"]["based_on"].as_array().unwrap().iter().map(|l| l.as_str().unwrap().to_string()).collect();
    assert!(based.iter().any(|l| l.starts_with("template(canon")) && based.iter().all(|l| !l.contains(&x)), "{based:?}");
    // (a BeatScript 1 recipe: its expansion is BeatScript 1, stored with its twin as every BeatScript 1 program is, so its page
    // redirects there; the twin keeps where it came from and what it was written out from, never itself)
    let twin = djlive::compile::renamed_cid(file(&x)["text"].as_str().unwrap());
    let page = s.call("GET", &format!("/p/{x}"), &[("Accept", "text/html".into())], b"");
    assert!(page.status == 308 && page.body.contains(&format!("/p/{twin}")), "{} {}", page.status, page.body);
    assert_eq!(file(&twin)["meta"]["expanded_from"].as_str(), Some(cid.as_str()));
    let page = s.call("GET", &format!("/p/{twin}"), &[("Accept", "text/html".into())], b"");
    assert!(page.body.contains(r#""derivation":"expanded""#) && !page.body.contains(&format!(r#""resolves":"{x}""#)) && !page.body.contains(&format!(r#""resolves":"{twin}""#)), "{}", page.body);

    // PUT /api/shares/<cid> (signed in)
    let recipe = "arrange from template(passacaglia, @eccl3_season, ground=[g1 ~ d2 ~])\n";
    let (cid, x) = (cid_of(recipe), expanded_of(recipe));
    let body = json!({"text": recipe}).to_string();
    let r = s.call("PUT", &format!("/api/shares/{cid}"), &[Server::bearer(TOKEN_A), ("Content-Type", "application/json".into())], body.as_bytes());
    assert_eq!(r.status, 201, "{}", r.body);
    assert_eq!(r.json()["expanded_cid"], x, "{}", r.body);
    assert!(r.json()["expanded_url"].as_str().unwrap().ends_with(&format!("/p/{x}")));
    assert_eq!(file(&cid)["meta"]["expands_to"], x);
    assert_eq!(file(&x)["meta"]["source"], "expansion");

    // a recipe that copies another's section under other rights (CC BY-NC-ND, someone else's credits): its expansion is not
    // stored, the answer says why, and the recipe does not name one
    let theirs = "tempo 120\nsection drop 2 bars {\n  deck A: bass c2 ~ c2 ~\n}\narrange drop\n";
    let body = json!({"text": theirs, "license": "CC-BY-NC-ND-4.0", "credits": ["owner b"]}).to_string();
    let r = s.call("PUT", &format!("/api/shares/{}", cid_of(theirs)), &[Server::bearer(TOKEN_A), ("Content-Type", "application/json".into())], body.as_bytes());
    assert_eq!(r.status, 201, "{}", r.body);
    let recipe = format!("tempo 120\nsection hook from {}.drop\narrange hook\n", cid_of(theirs));
    let (err, v) = s.mcp(TOKEN_A, "share", json!({"text": recipe}));
    assert!(!err && v["stored"] == true, "{v}");
    let (cid, x) = (v["cid"].as_str().unwrap().to_string(), v["expanded_cid"].as_str().unwrap().to_string());
    let borrower = cid.clone();
    assert!(v["expanded_url"].is_null() && v["expansion_note"].as_str().is_some_and(|n| n.contains("it copies") && n.contains("CC-BY-NC-ND-4.0")), "{v}");
    assert!(!programs.join(format!("{x}.json")).exists(), "a relicensed copy was stored");
    assert!(file(&cid)["meta"].get("expands_to").is_none());
    // an expansion someone stored first is the one: its rights are its first sharer's, and the answer says them
    let recipe = "arrange from template(canon, @mgm_pease_porridge_hot, subject=[d5 c#5])\n";
    let text = serde_json::from_str::<Value>(&beatscript_api::expand_json(recipe, false)).unwrap()["canonical"].as_str().unwrap().to_string();
    let body = json!({"text": text, "license": "CC-BY-SA-4.0", "credits": ["zed"]}).to_string();
    let r = s.call("PUT", &format!("/api/shares/{}", cid_of(&text)), &[Server::bearer(TOKEN_A), ("Content-Type", "application/json".into())], body.as_bytes());
    assert_eq!(r.status, 201, "{}", r.body);
    let (_, v) = s.mcp(TOKEN_A, "share", json!({"text": recipe}));
    assert_eq!((v["expanded_cid"].as_str(), v["expansion_license"].as_str()), (Some(cid_of(&text).as_str()), Some("CC-BY-SA-4.0")), "{v}");
    assert_eq!(file(&cid_of(&text))["meta"]["credits"], json!(["zed"]), "first write wins");

    // a program with no references has nothing beside it
    let r = s.call("PUT", &format!("/api/programs/{}", cid_of(PLAIN)), &[Server::bearer(TOKEN_A), ("Content-Type", "text/plain".into())], PLAIN.as_bytes());
    assert_eq!(r.status, 201, "{}", r.body);
    assert!(r.json().get("expanded_cid").is_none() && r.json()["meta"].get("expands_to").is_none(), "{}", r.body);
    // everything stored is admitted (this process cannot read the program the borrowing recipe draws on, which the server can:
    // that one recipe, and its BeatScript 2 twin, which draws on it too, are the audit's only complaints here)
    let borrower_twin = djlive::compile::renamed_cid(file(&borrower)["text"].as_str().unwrap());
    let bad = beatscript_serve::gate::audit_dir(&programs);
    assert!(bad.iter().all(|(f, _)| *f == format!("{borrower}.json") || *f == format!("{borrower_twin}.json")), "{bad:?}");
}

fn link_of(s: &Server, text: &str) -> String {
    let (_, v) = s.mcp(TOKEN_A, "share", json!({"text": text}));
    v["url"].as_str().unwrap().to_string()
}

#[test]
fn a_queued_link_item_is_formatted_text_with_the_cid_of_the_link() {
    let s = start();
    let r = s.call("POST", "/api/session", &[], b"");
    assert_eq!(r.status, 200, "{}", r.body);
    let id = r.json()["id"].as_str().unwrap().to_string();
    let link = serde_json::from_str::<Value>(&beatscript_api::share_json(LOOSE, None, false, "")).unwrap()["url"].as_str().unwrap().to_string();
    let (err, v) = s.mcp(TOKEN_A, "queue", json!({"action": "add", "session": id, "items": [{"url": link}]}));
    assert!(!err, "{v}");
    assert_eq!(v["queue"]["up_next"][0]["cid"], cid_of(LOOSE));
    // the page asks for the next item, listening: the text it is given (held in memory only, never listed)
    let body = json!({"reason": "skip", "presence": {"visible": true, "focused": true, "audio": "running", "idle_ms": 1000}}).to_string();
    let r = s.call("POST", &format!("/api/session/{id}/queue/next"), &[("Content-Type", "application/json".into())], body.as_bytes());
    assert_eq!(r.status, 200, "{}", r.body);
    let item = &r.json()["item"];
    // the program as the link carried it, formatted: its `#!` header lines and comments kept (as `load` sends a link)
    assert_eq!(item["text"], LOOSE_FORMATTED, "{}", r.body);
    assert_eq!(item["cid"], cid_of(LOOSE));
    // the same program: only the CID is of the canonical text
    assert_eq!(cid_of(item["text"].as_str().unwrap()), cid_of(LOOSE));
    // formatted already, which the formatter leaves as it is
    assert_eq!(beatscript_serve::autoformat::autoformat(item["text"].as_str().unwrap(), 16384), item["text"].as_str().unwrap());
}

/// The save round trip of `# from:` lines (6670 item 4): each write path keeps the lines of the text as sent in
/// `meta.based_on` (the stored text is canonical: it has no comments), every read gives them back, and lineage counts each
/// saved program as vendoring the program the lines name.
#[test]
fn write_paths_keep_the_from_lines() {
    let s = start();
    let text_plain = ("Content-Type", "text/plain".to_string());
    // the source: a program kept here, whose drop three others wrote out (ejected) under `# from:` lines
    let source = "tempo 124\nkey am\nsection drop 4 bars {\n  deck A: kick x ~ x ~ | bass a1 ~ c2 ~\n}\narrange drop\n";
    let src = cid_of(source);
    assert_eq!(s.call("PUT", &format!("/api/programs/{src}"), &[Server::bearer(TOKEN_A), text_plain.clone()], source.as_bytes()).status, 201);
    let line = format!("{src}.drop -> {src}");
    let vendored = |name: &str, notes: &str| format!("#! name: {name}\n# from: {line}\n# from: a comment that pins nothing\ntempo 124\nkey am\nsection drop 4 bars {{\n  # from: {line}\n  deck A: kick x ~ x ~ | bass {notes}\n}}\narrange drop\n");
    let want = json!([line]);

    // PUT /api/shares/<cid> (signed in)
    let by_share = vendored("by share", "a1 ~ c2 e2");
    let cid1 = cid_of(&by_share);
    let r = s.call("PUT", &format!("/api/shares/{cid1}"), &[Server::bearer(TOKEN_A), ("Content-Type", "application/json".into())], json!({"text": by_share}).to_string().as_bytes());
    assert_eq!(r.status, 201, "{}", r.body);
    assert_eq!(r.json()["meta"]["based_on"], want, "{}", r.body);
    // PUT /api/programs/<cid>
    let by_put = vendored("by put", "a1 ~ e2 c2");
    let cid2 = cid_of(&by_put);
    let r = s.call("PUT", &format!("/api/programs/{cid2}"), &[Server::bearer(TOKEN_A), text_plain.clone()], by_put.as_bytes());
    assert_eq!(r.status, 201, "{}", r.body);
    assert_eq!(r.json()["meta"]["based_on"], want, "{}", r.body);
    // MCP share (signed in)
    let by_mcp = vendored("by mcp", "c2 ~ a1 e2");
    let (err, v) = s.mcp(TOKEN_A, "share", json!({"text": by_mcp}));
    assert!(!err && v["stored"] == true, "{v}");
    let cid3 = v["cid"].as_str().unwrap().to_string();
    assert_eq!(cid3, cid_of(&by_mcp));
    assert_eq!(v["meta"]["based_on"], want, "{v}");

    for cid in [&cid1, &cid2, &cid3] {
        // the file: the canonical text, and the lines beside it
        let f: Value = serde_json::from_slice(&std::fs::read(s.dir.path().join("programs").join(format!("{cid}.json"))).unwrap()).unwrap();
        assert!(!f["text"].as_str().unwrap().contains('#'), "{f}");
        assert_eq!(f["meta"]["based_on"], want, "{f}");
        // read back: the JSON, the `.beatscript` download (whose save keeps them again), MCP open
        let r = s.call("GET", &format!("/api/programs/{cid}"), &[], b"");
        assert_eq!(r.json()["meta"]["based_on"], want, "{}", r.body);
        let file = s.call("GET", &format!("/api/programs/{cid}.beatscript"), &[], b"").body;
        assert!(file.contains(&format!("\n# from: {line}\n")), "{file}");
        assert_eq!(cid_of(&file), *cid, "the download is the same program");
        let (_, o) = s.mcp(TOKEN_A, "open", json!({"url": cid}));
        assert_eq!(o["meta"]["based_on"], want, "{o}");
    }
    // stored once: the same notes saved again with no lines keep the first meta (the store is append-only)
    let canonical = s.call("GET", &format!("/api/programs/{cid1}"), &[], b"").json()["text"].as_str().unwrap().to_string();
    let r = s.call("PUT", &format!("/api/programs/{cid1}"), &[Server::bearer(TOKEN_A), text_plain.clone()], canonical.as_bytes());
    assert_eq!(r.status, 200, "{}", r.body);
    assert_eq!(r.json()["meta"]["based_on"], want, "{}", r.body);
    // the page's linked data says what it vendored, from the kept lines (a BeatScript 1 program's page is its twin's: /p/<old CID>
    // redirects there, and the twin keeps the lines too)
    let twin = djlive::compile::renamed_cid(&canonical);
    let page = s.call("GET", &format!("/p/{twin}"), &[("Accept", "text/html".into())], b"").body;
    assert!(page.contains(&format!(r#""name":"{src}.drop","resolves":"{src}","derivation":"vendored""#)), "no vendored isBasedOn in the page");
    // and lineage counts the three as vendoring the source (none of them calls or borrows it in its text)
    let t = s.call("GET", &format!("/api/lineage/{src}"), &[], b"").json();
    assert_eq!(t["programs"][0]["@id"], json!(src), "{t}");
    assert_eq!(t["programs"][0]["vendoredFrom"], 3, "{t}");
    assert!(t["programs"][0].get("referencedBy").is_none(), "{t}");
}
