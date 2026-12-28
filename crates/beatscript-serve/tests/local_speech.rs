//! Spoken samples are local only (src/spoken.rs, docs/beatscript/ext-say.md), on the real binary: `/speech/` is a 404 on a server
//! started as the deploy starts it, whatever files are in its folder and however the path is written; `-local-speech` serves them
//! to this machine alone, and a server known by a public name refuses to start with it. Over MCP and `/api/check`, a program that
//! speaks is told so in a warning, keeps its CID, and is stored and listened to like any other.
//!
//! `cargo test -p beatscript-serve --test local_speech`.

mod common;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use serde_json::{json, Value};

const SPEAKS: &str = "#! beatscript 2\ntempo 140\nsample hands from say \"hands up\" voice=easton\nsection chop 2 bars {\n  deck A: kick x ~ x ~\n  row: clip hands x ~ x x\n}\narrange chop\n";

struct Server(Child, String, tempfile::TempDir);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(public: &str, more: &[&str]) -> Server {
    let dir = tempfile::tempdir().unwrap();
    let web = dir.path().join("web");
    std::fs::create_dir_all(web.join("speech/phonon")).unwrap();
    std::fs::write(web.join("speech/phonon/model.txt"), "the model\n").unwrap();
    std::fs::write(web.join("speech/index.html"), "the folder\n").unwrap();
    std::fs::write(web.join("index.html"), "<html><head></head><body></body></html>").unwrap();
    common::publisher(&dir.path().join("data"));
    let (data, web) = (dir.path().join("data").to_string_lossy().to_string(), web.to_string_lossy().to_string());
    let (child, addr) = common::serve(
        |_| {
            let mut f = common::flags(&["-data", &data, "-log-dir", "off", "-web", &web, "-docs", "", "-public-url", public]);
            f.extend(common::flags(more));
            f
        },
        false,
    );
    Server(child, addr, dir)
}

impl Server {
    fn send(&self, method: &str, path: &str, host: &str, body: &str) -> (u16, String) {
        let mut s = TcpStream::connect(&self.1).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(120))).unwrap();
        s.write_all(format!("{method} {path} HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream\r\nAuthorization: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", common::PUBLISHER_BEARER, body.len()).as_bytes()).unwrap();
        let mut raw = Vec::new();
        let _ = s.read_to_end(&mut raw);
        let raw = String::from_utf8_lossy(&raw).to_string();
        (raw.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0), raw.split_once("\r\n\r\n").map_or(String::new(), |(_, b)| b.to_string()))
    }

    /// A tool's answer: the JSON its first text block is.
    fn tool(&self, name: &str, args: Value) -> Value {
        let (_, b) = self.send("POST", "/mcp", &self.1, &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": name, "arguments": args}}).to_string());
        let (from, to) = (b.find('{').unwrap_or(0), b.rfind('}').map_or(0, |i| i + 1));
        let v: Value = serde_json::from_str(&b[from..to]).unwrap_or_else(|e| panic!("{name}: {e}: {b}"));
        serde_json::from_str(v["result"]["content"][0]["text"].as_str().unwrap_or("null")).unwrap_or(Value::Null)
    }
}

const FILES: [&str; 5] = ["/speech/phonon/model.txt", "/%73peech/phonon/model.txt", "/speech/", "/speech/index.html", "/speech/enabled"];

#[test]
fn the_public_server_serves_nothing_of_the_speech_model() {
    let s = start("https://beatscript.app", &[]);
    for host in ["beatscript.app", "localhost", "127.0.0.1"] {
        for path in FILES {
            for method in ["GET", "HEAD"] {
                assert_eq!(s.send(method, path, host, "").0, 404, "{method} {path} as {host}");
            }
        }
    }
    assert_eq!(s.send("GET", "/", "beatscript.app", "").0, 200, "the site itself is there");
}

#[test]
fn local_speech_serves_this_machine_alone() {
    let s = start("http://localhost:18098", &["-local-speech"]);
    let (code, body) = s.send("GET", "/speech/phonon/model.txt", "localhost:18098", "");
    assert_eq!((code, body.contains("the model")), (200, true), "{body}");
    let (code, body) = s.send("GET", "/speech/enabled", "127.0.0.1", "");
    assert_eq!((code, body.contains("\"local_speech\":true")), (200, true), "{body}");
    for host in ["beatscript.app", "192.168.1.20", "localhost.example.com"] {
        assert_eq!(s.send("GET", "/speech/phonon/model.txt", host, "").0, 404, "as {host}");
    }
    let v = s.tool("check", json!({"text": SPEAKS}));
    assert!(v["ok"] == true && !v["diagnostics"].to_string().contains("local only"), "{v}");
}

#[test]
fn a_public_server_refuses_to_start_with_local_speech() {
    for flags in [["-addr", "127.0.0.1:0", "-public-url", "https://beatscript.app"], ["-addr", "0.0.0.0:0", "-public-url", "http://localhost:1"]] {
        let out = Command::new(env!("CARGO_BIN_EXE_beatscript-serve")).args(flags).arg("-local-speech").stdout(Stdio::null()).stderr(Stdio::piped()).output().unwrap();
        assert_eq!(out.status.code(), Some(2), "{flags:?}");
        assert!(String::from_utf8_lossy(&out.stderr).contains("-local-speech is for a site on your own machine"), "{}", String::from_utf8_lossy(&out.stderr));
    }
}

/// Every way over MCP a program goes in: the answer's warning, the same CID as ever, and no speech model anywhere to make a sound.
#[test]
fn over_mcp_a_spoken_program_is_told_it_is_local_only() {
    let s = start("https://beatscript.app", &[]);
    let says = |v: &Value| v.to_string().contains("spoken samples are local only");
    let c = s.tool("check", json!({"text": SPEAKS}));
    assert!(c["ok"] == true && says(&c), "check: {c}");
    let cid = c["cid"].as_str().unwrap().to_string();
    // (what the server answered before spoken samples were local only: the warning is no part of the program)
    assert_eq!(cid, "z4EBG9jEbfdxzomZPxtfygigQARU72m7j8xtayfPyKZ74DZnGdH", "the program's CID has moved");
    let (code, http) = s.send("POST", "/api/check", &s.1, &json!({"text": SPEAKS}).to_string());
    assert!(code == 200 && http.contains("spoken samples are local only"), "/api/check: {code} {http}");
    for (tool, args) in [("share", json!({"text": SPEAKS})), ("listen", json!({"text": SPEAKS, "bars": 2})), ("render", json!({"text": SPEAKS}))] {
        let v = s.tool(tool, args);
        assert!(v.get("error").is_none(), "{tool}: {v}");
        assert!(says(&v), "{tool} does not say it: {v}");
        assert_eq!(v["cid"].as_str(), Some(cid.as_str()), "{tool}: {v}");
    }
}
