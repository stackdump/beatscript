//! Sending the confirmation email: behind [`Mailer`].
//!
//! - [`Resend`] (`BEATSCRIPT_RESEND_API_KEY`, `-mail-from`): Resend's HTTPS API. The key is read from the environment alone, so it is in
//!   no command line. The message is plain text: no HTML, so nothing in it could count an open. Click and open tracking are settings
//!   of the domain at Resend and stay off there (docs/EMAIL-CONFIRMATION.md).
//! - [`Command`] (`-mail-command "/usr/sbin/sendmail -t -i"`, `-mail-from`): the message on the standard input of a
//!   sendmail-style program (a local mail server, or msmtp set up for a provider's SMTP). The address is in the message, never
//!   in the program's arguments, which any user of the machine can read.
//! - [`Outbox`] (`-mail-outbox <dir>`): for development and tests. It sends nothing and writes each message to a file; it is
//!   refused unless the site's public URL is this machine.
//!
//! With neither, email confirmation is not set up, and publishing is closed ([`super::Accounts::closed`]).

use std::io::Write;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant};

const SEND_WAIT: Duration = Duration::from_secs(30);

/// One message, plain text. No `Debug`: it carries an address and a link.
pub struct Message {
    pub to: String,
    pub subject: String,
    pub text: String,
}

/// Why a message was not sent.
#[derive(Debug, PartialEq, Eq)]
pub struct Failed {
    /// For the server's log: it must not quote the message, the address or a key.
    pub log: String,
    /// It may have been sent all the same (no answer came).
    pub unsure: bool,
}

impl From<String> for Failed {
    fn from(log: String) -> Failed {
        Failed { log, unsure: false }
    }
}

pub trait Mailer: Send + Sync {
    fn send(&self, m: &Message) -> Result<(), Failed>;
}

/// The confirmation email.
pub fn confirmation(to: &str, link: &str, site: &str, uid: &str) -> Message {
    // enough of the key to tell which account asked, as the site shows it
    let account = match uid.split_once(':') {
        Some((kind, k)) => format!("{kind}:{}…", k.chars().take(10).collect::<String>()),
        None => format!("{}…", uid.chars().take(10).collect::<String>()),
    };
    Message {
        to: to.to_string(),
        subject: "Confirm your email for BeatScript".into(),
        text: format!(
            "Someone using the BeatScript account {account} asked to confirm this address on {site}.\n\n\
             To confirm it, open this link and press Confirm. It works once, for 30 minutes:\n\n{link}\n\n\
             A confirmed address lets that account publish programs on the site. If you did not ask for this, do nothing: \
             the address is deleted when the link expires.\n"
        ),
    }
}

/// The message as it goes to a sendmail-style program.
fn rfc5322(m: &Message, from: &str) -> String {
    let mut id = [0u8; 16];
    let _ = getrandom::fill(&mut id);
    let domain = from.trim_end_matches('>').rsplit_once('@').map_or("localhost", |(_, d)| d);
    format!(
        "From: {from}\nTo: {}\nSubject: {}\nMessage-ID: <{}@{domain}>\nAuto-Submitted: auto-generated\nMIME-Version: 1.0\nContent-Type: text/plain; charset=utf-8\nContent-Transfer-Encoding: 8bit\n\n{}",
        m.to,
        m.subject,
        hex::encode(id),
        m.text
    )
}

pub struct Command {
    argv: Vec<String>,
    from: String,
}

impl Mailer for Command {
    fn send(&self, m: &Message) -> Result<(), Failed> {
        // (its own output is dropped: a mail program's complaint quotes the address)
        let mut c = std::process::Command::new(&self.argv[0])
            .args(&self.argv[1..])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("the mail command did not start: {}", e.kind()))?;
        let written = c.stdin.take().map(|mut i| i.write_all(rfc5322(m, &self.from).as_bytes()));
        let t0 = Instant::now();
        loop {
            match c.try_wait() {
                Ok(Some(s)) if s.success() && !matches!(written, Some(Err(_))) => return Ok(()),
                Ok(Some(s)) => return Err(format!("the mail command failed ({s})").into()),
                Ok(None) if t0.elapsed() < SEND_WAIT => std::thread::sleep(Duration::from_millis(50)),
                Ok(None) => {
                    let _ = c.kill();
                    let _ = c.wait();
                    return Err(Failed { log: format!("the mail command took over {} s", SEND_WAIT.as_secs()), unsure: true });
                }
                Err(e) => return Err(Failed { log: format!("the mail command: {}", e.kind()), unsure: true }),
            }
        }
    }
}

const RESEND: &str = "https://api.resend.com";

/// Resend's `POST /emails` (<https://resend.com/docs/api-reference/emails/send-email>). A message that may be tried again is, once, with the
/// same `Idempotency-Key`, so it is delivered once.
pub struct Resend {
    agent: ureq::Agent,
    url: String,
    key: String,
    from: String,
    pause: Duration,
}

/// One attempt's failure: what to log, whether to try again, whether it may have been sent.
struct Attempt {
    failed: Failed,
    again: bool,
}

impl Resend {
    fn new(base: &str, key: &str, from: &str, wait: Duration, pause: Duration) -> Resend {
        // (no redirects: the key goes to this host and no other. No proxy from the environment, for the same reason)
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(wait))
            .max_redirects(0)
            .max_redirects_will_error(false)
            .http_status_as_error(false)
            .proxy(None)
            .user_agent("beatscript-serve")
            .build()
            .into();
        Resend { agent, url: format!("{base}/emails"), key: key.into(), from: from.into(), pause }
    }

    fn attempt(&self, body: &str, id: &str) -> Result<(), Attempt> {
        let sent = self
            .agent
            .post(&self.url)
            .header("Authorization", &format!("Bearer {}", self.key))
            .header("Content-Type", "application/json")
            .header("Idempotency-Key", id)
            .send(body);
        let mut r = match sent {
            Ok(r) => r,
            Err(e) => {
                use ureq::{Error, Timeout};
                let (what, unsure) = match e {
                    Error::HostNotFound | Error::ConnectionFailed | Error::Timeout(Timeout::Resolve | Timeout::Connect) => ("no connection", false),
                    Error::Timeout(_) => ("no answer in time", true),
                    Error::Tls(_) | Error::Rustls(_) => ("the TLS connection failed", false),
                    _ => ("the connection failed", true),
                };
                return Err(Attempt { failed: Failed { log: format!("Resend: {what}"), unsure }, again: true });
            }
        };
        let status = r.status().as_u16();
        if (200..300).contains(&status) {
            return Ok(());
        }
        // its message can quote the address, so only the error's name is logged, and only when it looks like one
        let name = r
            .body_mut()
            .with_config()
            .limit(16 << 10)
            .read_to_string()
            .ok()
            .and_then(|b| serde_json::from_str::<serde_json::Value>(&b).ok())
            .and_then(|v| v["name"].as_str().map(str::to_string))
            .filter(|n| n.len() <= 40 && n.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'))
            .unwrap_or_default();
        let quota = name.ends_with("quota_exceeded");
        let log = format!("Resend answered {status} {name}").trim_end().to_string();
        Err(Attempt { failed: Failed { log, unsure: status >= 500 }, again: status >= 500 || (status == 429 && !quota) })
    }
}

impl Mailer for Resend {
    fn send(&self, m: &Message) -> Result<(), Failed> {
        let mut id = [0u8; 16];
        getrandom::fill(&mut id).map_err(|_| "Resend: the OS has no entropy".to_string())?;
        let id = hex::encode(id);
        let body = serde_json::json!({"from": self.from, "to": [m.to], "subject": m.subject, "text": m.text, "headers": {"Auto-Submitted": "auto-generated"}}).to_string();
        let first = match self.attempt(&body, &id) {
            Ok(()) => return Ok(()),
            Err(a) if !a.again => return Err(a.failed),
            Err(a) => a.failed,
        };
        std::thread::sleep(self.pause);
        self.attempt(&body, &id).map_err(|a| Failed { unsure: a.failed.unsure || first.unsure, ..a.failed })
    }
}

pub struct Outbox {
    dir: PathBuf,
}

impl Mailer for Outbox {
    fn send(&self, m: &Message) -> Result<(), Failed> {
        use std::os::unix::fs::OpenOptionsExt;
        let mut id = [0u8; 8];
        let _ = getrandom::fill(&mut id);
        // written under a dot name and renamed, so a reader never sees half a message
        let (tmp, path) = (self.dir.join(format!(".{}", hex::encode(id))), self.dir.join(format!("{}.eml", hex::encode(id))));
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp).map_err(|e| format!("the mail outbox: {}", e.kind()))?;
        f.write_all(rfc5322(m, "BeatScript <dev@localhost>").as_bytes()).map_err(|e| format!("the mail outbox: {}", e.kind()))?;
        std::fs::rename(&tmp, &path).map_err(|e| format!("the mail outbox: {}", e.kind()).into())
    }
}

/// The host of `url` is this machine.
fn is_loopback(url: &str) -> bool {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let auth = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = if auth.starts_with('[') { auth.split_inclusive(']').next().unwrap_or("") } else { auth.split(':').next().unwrap_or("") };
    matches!(host, "localhost" | "127.0.0.1" | "[::1]")
}

/// What the operator set. No `Debug`: it carries the API key.
#[derive(Default)]
pub struct Settings<'a> {
    pub resend_key: &'a str,
    pub command: &'a str,
    pub from: &'a str,
    pub outbox: &'a str,
    pub public_url: &'a str,
}

/// The variable that holds Resend's API key.
pub const RESEND_KEY: &str = "BEATSCRIPT_RESEND_API_KEY";

/// The sender these settings name. Err says what is missing, for the operator, and quotes no value.
pub fn configured(s: &Settings) -> Result<Arc<dyn Mailer>, String> {
    let argv: Vec<String> = s.command.split_whitespace().map(str::to_string).collect();
    let (key, dir, from) = (s.resend_key.trim(), s.outbox.trim(), s.from.trim());
    match [!key.is_empty(), !argv.is_empty(), !dir.is_empty()].iter().filter(|x| **x).count() {
        0 => return Err(format!("no mail sender is configured ({RESEND_KEY}, or -mail-command)")),
        1 => {}
        _ => return Err(format!("{RESEND_KEY}, -mail-command and -mail-outbox are different senders: give one")),
    }
    if !dir.is_empty() {
        if !is_loopback(s.public_url) {
            return Err("-mail-outbox sends no mail and is for development: it needs a -public-url on this machine".into());
        }
        std::fs::create_dir_all(dir).map_err(|e| format!("-mail-outbox: {}", e.kind()))?;
        return Ok(Arc::new(Outbox { dir: dir.into() }));
    }
    let address = from.rsplit_once('<').map_or(from, |(_, a)| a.trim_end_matches('>'));
    if super::clean_email(address).is_none() || from.chars().any(char::is_control) {
        return Err("-mail-from is the address confirmation emails come from, as BeatScript <confirm@example.org>".into());
    }
    if key.is_empty() {
        return Ok(Arc::new(Command { argv, from: from.to_string() }));
    }
    if key.len() < 8 || !key.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(format!("{RESEND_KEY} does not look like an API key"));
    }
    Ok(Arc::new(Resend::new(RESEND, key, from, Duration::from_secs(10), Duration::from_secs(1))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sender_is_named_or_there_is_none() {
        let set = |c: &str, f: &str, o: &str, u: &str| configured(&Settings { command: c, from: f, outbox: o, public_url: u, ..Default::default() });
        let err = |c: &str, f: &str, o: &str, u: &str| set(c, f, o, u).err().unwrap_or_default();
        assert!(err("", "", "", "https://site.example").contains("no mail sender"));
        assert!(err("/bin/true", "", "", "https://site.example").contains("-mail-from"));
        assert!(err("/bin/true", "x@site.example\nBcc: y@site.example", "", "https://site.example").contains("-mail-from"));
        assert!(set("/bin/true", "BeatScript <confirm@site.example>", "", "https://site.example").is_ok());
        // Resend: the key, and an address to send from; an error quotes no key
        let resend = |k: &str, f: &str, c: &str| configured(&Settings { resend_key: k, from: f, command: c, public_url: "https://site.example", ..Default::default() }).err().unwrap_or_default();
        assert_eq!(resend("re_test_0123456789", "BeatScript <confirm@mail.site.example>", ""), "");
        assert!(resend("re_test_0123456789", "", "").contains("-mail-from"));
        assert!(resend("re_test_0123456789", "confirm@site.example", "/bin/true").contains("give one"));
        let bad = resend("re_test 0123456789", "confirm@site.example", "");
        assert!(bad.contains(RESEND_KEY) && !bad.contains("0123"), "{bad}");
        let d = tempfile::tempdir().unwrap();
        let o = d.path().join("out").to_string_lossy().to_string();
        for u in ["https://site.example", "http://127.0.0.1.site.example", "http://localhost.example"] {
            assert!(err("", "", &o, u).contains("development"), "{u}");
        }
        assert!(set("", "", &o, "http://127.0.0.1:8099").is_ok());
        assert!(err("/bin/true", "a@site.example", &o, "http://localhost").contains("give one"));
    }

    #[test]
    fn the_command_gets_the_message_on_its_input_and_its_failure_does_not_quote_the_address() {
        let d = tempfile::tempdir().unwrap();
        let out = d.path().join("m");
        let script = d.path().join("send.sh");
        std::fs::write(&script, "cat > \"$1\"\n").unwrap();
        let m = confirmation("ada@site.example", "https://site.example/confirm-email#TOKEN", "https://site.example", "ed25519:0123456789abcdef");
        let c = format!("/bin/sh {} {}", script.display(), out.display());
        configured(&Settings { command: &c, from: "BeatScript <confirm@site.example>", ..Default::default() }).ok().unwrap().send(&m).unwrap();
        let got = std::fs::read_to_string(&out).unwrap();
        assert!(got.starts_with("From: BeatScript <confirm@site.example>\nTo: ada@site.example\nSubject: ") && got.contains("#TOKEN\n") && got.contains("ed25519:0123456789…"), "{got}");
        // (a script of its own: a Mac has no /bin/false)
        let refuses = d.path().join("refuses.sh");
        std::fs::write(&refuses, "exit 1\n").unwrap();
        let c = format!("/bin/sh {}", refuses.display());
        let e = configured(&Settings { command: &c, from: "confirm@site.example", ..Default::default() }).ok().unwrap().send(&m).unwrap_err().log;
        assert!(e.contains("failed") && !e.contains("ada") && !e.contains("TOKEN"), "{e}");
    }

    /// A stand-in for Resend: answers each connection with the next of `answers` ("" says nothing until the client gives up), and
    /// hands over the requests it read.
    fn mock(answers: Vec<String>) -> (String, std::thread::JoinHandle<Vec<String>>) {
        use std::io::Read;
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let t = std::thread::spawn(move || {
            let mut got = Vec::new();
            for a in answers {
                let (mut c, _) = l.accept().unwrap();
                let mut req = Vec::new();
                let mut buf = [0u8; 4096];
                loop {
                    let n = c.read(&mut buf).unwrap();
                    req.extend_from_slice(&buf[..n]);
                    let t = String::from_utf8_lossy(&req).into_owned();
                    let Some((head, body)) = t.split_once("\r\n\r\n") else { continue };
                    let len: usize = head.lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse().unwrap())).unwrap_or(0);
                    if body.len() >= len || n == 0 {
                        break;
                    }
                }
                got.push(String::from_utf8(req).unwrap());
                if a.is_empty() {
                    let _ = c.read(&mut buf);
                } else {
                    c.write_all(a.as_bytes()).unwrap();
                }
            }
            got
        });
        (url, t)
    }

    fn answer(status: u16, body: &str) -> String {
        format!("HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
    }

    const KEY: &str = "re_test_0123456789";

    fn send_to(answers: Vec<String>) -> (Result<(), Failed>, Vec<String>) {
        let (url, t) = mock(answers);
        let r = Resend::new(&url, KEY, "BeatScript <confirm@mail.site.example>", Duration::from_millis(400), Duration::from_millis(5));
        let m = confirmation("ada@site.example", "https://site.example/confirm-email#TOKEN", "https://site.example", "ed25519:0123456789abcdef");
        let out = r.send(&m);
        (out, t.join().unwrap())
    }

    fn header<'a>(req: &'a str, k: &str) -> &'a str {
        req.lines().find_map(|l| l.split_once(':').filter(|(n, _)| n.eq_ignore_ascii_case(k)).map(|(_, v)| v.trim())).unwrap_or("")
    }

    #[test]
    fn resend_gets_one_plain_text_message() {
        let (out, got) = send_to(vec![answer(200, r#"{"id":"49a3999c-0ce1-4ea6-ab68-afcd6dc2e794"}"#)]);
        assert_eq!(out, Ok(()));
        let req = &got[0];
        assert!(req.starts_with("POST /emails HTTP/1.1\r\n"), "{req}");
        assert_eq!((header(req, "authorization"), header(req, "user-agent")), (format!("Bearer {KEY}").as_str(), "beatscript-serve"));
        assert_eq!(header(req, "idempotency-key").len(), 32);
        let v: serde_json::Value = serde_json::from_str(req.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!((v["from"].as_str(), v["to"].to_string().as_str()), (Some("BeatScript <confirm@mail.site.example>"), r#"["ada@site.example"]"#));
        assert!(v["text"].as_str().unwrap().contains("https://site.example/confirm-email#TOKEN"));
        let keys: Vec<&String> = v.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["from", "to", "subject", "text", "headers"], "no HTML, no tags, nothing to track with");
    }

    #[test]
    fn resend_failures_are_named_and_quote_nothing() {
        let quoting = |name: &str| format!(r#"{{"statusCode":0,"name":"{name}","message":"ada@site.example is not welcome, {KEY}"}}"#);
        let cases: Vec<(Vec<String>, &str, bool, usize)> = vec![
            // a refusal is final
            (vec![answer(422, &quoting("validation_error"))], "Resend answered 422 validation_error", false, 1),
            (vec![answer(403, &quoting("ada@site.example"))], "Resend answered 403", false, 1),
            (vec![answer(401, "not JSON ada@site.example")], "Resend answered 401", false, 1),
            (vec![answer(302, "")], "Resend answered 302", false, 1),
            // so is a day's or a month's quota
            (vec![answer(429, &quoting("daily_quota_exceeded"))], "Resend answered 429 daily_quota_exceeded", false, 1),
            (vec![answer(429, &quoting("monthly_quota_exceeded"))], "Resend answered 429 monthly_quota_exceeded", false, 1),
            // too fast, broken or silent: once more
            (vec![answer(429, &quoting("rate_limit_exceeded")); 2], "Resend answered 429 rate_limit_exceeded", false, 2),
            (vec![answer(500, &quoting("application_error")); 2], "Resend answered 500 application_error", true, 2),
            (vec![answer(503, "<html>"), answer(422, &quoting("validation_error"))], "Resend answered 422 validation_error", true, 2),
            (vec![String::new(); 2], "Resend: no answer in time", true, 2),
        ];
        for (answers, log, unsure, tries) in cases {
            let (out, got) = send_to(answers);
            assert_eq!(out, Err(Failed { log: log.into(), unsure }));
            assert_eq!(got.len(), tries, "{log}");
            assert!(got.iter().all(|r| header(r, "idempotency-key") == header(&got[0], "idempotency-key")), "the same message: {log}");
        }
        for first in [answer(429, &quoting("rate_limit_exceeded")), answer(502, ""), String::new()] {
            assert_eq!(send_to(vec![first, answer(200, "{}")]).0, Ok(()), "the second try is enough");
        }
        // nobody there
        let gone = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        let r = Resend::new(&format!("http://{gone}"), KEY, "x@site.example", Duration::from_millis(400), Duration::ZERO);
        let e = r.send(&confirmation("ada@site.example", "l", "s", "u")).unwrap_err();
        assert!(e.log.starts_with("Resend: ") && !e.log.contains("ada") && !e.log.contains("127."), "{}", e.log);
    }
}
