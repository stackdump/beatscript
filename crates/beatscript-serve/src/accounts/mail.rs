//! Sending the confirmation email: behind [`Mailer`], so no provider is built in.
//!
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

pub trait Mailer: Send + Sync {
    /// Send it. The error is for the server's log: it must not quote the message or the address.
    fn send(&self, m: &Message) -> Result<(), String>;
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
    fn send(&self, m: &Message) -> Result<(), String> {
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
                Ok(Some(s)) => return Err(format!("the mail command failed ({s})")),
                Ok(None) if t0.elapsed() < SEND_WAIT => std::thread::sleep(Duration::from_millis(50)),
                Ok(None) => {
                    let _ = c.kill();
                    let _ = c.wait();
                    return Err(format!("the mail command took over {} s", SEND_WAIT.as_secs()));
                }
                Err(e) => return Err(format!("the mail command: {}", e.kind())),
            }
        }
    }
}

pub struct Outbox {
    dir: PathBuf,
}

impl Mailer for Outbox {
    fn send(&self, m: &Message) -> Result<(), String> {
        use std::os::unix::fs::OpenOptionsExt;
        let mut id = [0u8; 8];
        let _ = getrandom::fill(&mut id);
        // written under a dot name and renamed, so a reader never sees half a message
        let (tmp, path) = (self.dir.join(format!(".{}", hex::encode(id))), self.dir.join(format!("{}.eml", hex::encode(id))));
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp).map_err(|e| format!("the mail outbox: {}", e.kind()))?;
        f.write_all(rfc5322(m, "BeatScript <dev@localhost>").as_bytes()).map_err(|e| format!("the mail outbox: {}", e.kind()))?;
        std::fs::rename(&tmp, &path).map_err(|e| format!("the mail outbox: {}", e.kind()))
    }
}

/// The host of `url` is this machine.
fn is_loopback(url: &str) -> bool {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let auth = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = if auth.starts_with('[') { auth.split_inclusive(']').next().unwrap_or("") } else { auth.split(':').next().unwrap_or("") };
    matches!(host, "localhost" | "127.0.0.1" | "[::1]")
}

/// The sender these settings name. Err says what is missing, for the operator.
pub fn configured(command: &str, from: &str, outbox: &str, public_url: &str) -> Result<Arc<dyn Mailer>, String> {
    let argv: Vec<String> = command.split_whitespace().map(str::to_string).collect();
    match (argv.is_empty(), outbox.trim()) {
        (false, "") => {
            let from = from.trim();
            let address = from.rsplit_once('<').map_or(from, |(_, a)| a.trim_end_matches('>'));
            if super::clean_email(address).is_none() || from.chars().any(char::is_control) {
                return Err("-mail-from is the address confirmation emails come from, as BeatScript <confirm@example.org>".into());
            }
            Ok(Arc::new(Command { argv, from: from.to_string() }))
        }
        (true, "") => Err("no mail sender is configured (-mail-command)".into()),
        (true, dir) => {
            if !is_loopback(public_url) {
                return Err("-mail-outbox sends no mail and is for development: it needs a -public-url on this machine".into());
            }
            std::fs::create_dir_all(dir).map_err(|e| format!("-mail-outbox: {}", e.kind()))?;
            Ok(Arc::new(Outbox { dir: dir.into() }))
        }
        (false, _) => Err("-mail-command and -mail-outbox are two senders: give one".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sender_is_named_or_there_is_none() {
        let err = |c: &str, f: &str, o: &str, u: &str| configured(c, f, o, u).err().unwrap_or_default();
        assert!(err("", "", "", "https://site.example").contains("no mail sender"));
        assert!(err("/bin/true", "", "", "https://site.example").contains("-mail-from"));
        assert!(err("/bin/true", "x@site.example\nBcc: y@site.example", "", "https://site.example").contains("-mail-from"));
        assert!(configured("/bin/true", "BeatScript <confirm@site.example>", "", "https://site.example").is_ok());
        let d = tempfile::tempdir().unwrap();
        let o = d.path().join("out").to_string_lossy().to_string();
        for u in ["https://site.example", "http://127.0.0.1.site.example", "http://localhost.example"] {
            assert!(err("", "", &o, u).contains("development"), "{u}");
        }
        assert!(configured("", "", &o, "http://127.0.0.1:8099").is_ok());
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
        configured(&c, "BeatScript <confirm@site.example>", "", "https://site.example").unwrap().send(&m).unwrap();
        let got = std::fs::read_to_string(&out).unwrap();
        assert!(got.starts_with("From: BeatScript <confirm@site.example>\nTo: ada@site.example\nSubject: ") && got.contains("#TOKEN\n") && got.contains("ed25519:0123456789…"), "{got}");
        let e = configured("/bin/false", "confirm@site.example", "", "https://site.example").unwrap().send(&m).unwrap_err();
        assert!(e.contains("failed") && !e.contains("ada") && !e.contains("TOKEN"), "{e}");
    }
}
