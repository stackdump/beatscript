//! Accounts with a confirmed email: who may publish on this site.
//!
//! The rule: nothing is stored at, or served from, a public address unless the caller is signed in to an account whose
//! email address is confirmed. An account is one key or several linked ones ([`keys`]; a wallet or a browser key, `authsvc`); the
//! address is attached to it here, and confirmed by a link sent to it. There is no password, and no sign-in or recovery by email.
//!
//! [`Publisher`] is the proof. Only [`Accounts::publisher`] makes one for a caller, and the storage gate
//! (`gate::write_program`, `gate::write_twin`) and every other way of making something public takes one, so a write path that
//! skips the check does not compile. [`Publisher::operator`] is for the operator's own command line (`migrate-rename`);
//! `tests/storage_gate.rs` fails if anything else calls it.
//!
//! The confirmation link:
//! - `<site>/confirm-email#<token>`: the token is in the fragment, so no request carries it in its URL and no log can hold it.
//!   Opening the page changes nothing (mail scanners open links): its Confirm button sends the token in a POST.
//! - the token is 32 random bytes, kept only as a SHA-256 hash, good for [`LINK_TTL`] and for one use; a new one replaces it.
//! - at most [`PER_ACCOUNT`] an hour for an account, [`PER_ADDRESS`] for an address and [`PER_IP`] for a network address. The
//!   address limit is silent: the answer is the one every request gets, so it does not say that somebody else asked.
//! - up to [`MAX_PER_ADDRESS`] keys may have the same address confirmed. Accounts that share one stay separate, and nothing says so
//!   to anyone but the person who holds a link and presses Confirm when the address is full.
//!
//! What is kept (`<data>/accounts.json`, 0600, written by rename): for each account its key id, when it was confirmed, and the
//! address encrypted with XChaCha20-Poly1305 (a fresh random nonce a record, the account bound as associated data, the id of
//! the key that sealed it), beside an HMAC-SHA256 of the address in lower case under a second key, which is what the address
//! limit counts. The keys come from the server's secret configuration ([`Secrets`]) and are never written here. The address is
//! decrypted only to show its owner a masked form ([`mask`]). An address that is not confirmed is deleted when its link
//! expires, a confirmed one when it is replaced or the account is deleted. An account stays confirmed when its address can no
//! longer be decrypted.
//!
//! Without both keys and a mail sender ([`mail`]) nobody can confirm, and publishing is closed for everyone.

pub mod keys;
pub mod mail;

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use base64::Engine;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::playlists::Limiter;

/// The store, under the data directory.
pub const FILE: &str = "accounts.json";
/// The page the link opens; without a token, where a signed-in person adds an address.
pub const PAGE: &str = "/confirm-email";
/// How many emails went out today: a number, and no address.
pub const MAIL_COUNT: &str = "mail-count.json";
/// How long a confirmation link works, in seconds.
pub const LINK_TTL: i64 = 30 * 60;
/// Links an hour for one account.
pub const PER_ACCOUNT: usize = 5;
/// Confirmation emails the site sends in one UTC day, whoever asks (`-mail-daily-cap`). Resend's free plan stops at 100 a day and 3,000
/// a month; this stays under both.
pub const MAIL_PER_DAY: u32 = 80;
/// Emails an hour to one address, whoever asks.
pub const PER_ADDRESS: usize = 3;
/// Links an hour from one network address.
pub const PER_IP: usize = 10;
/// And a day: one network address cannot use up the site's day ([`MAIL_PER_DAY`]).
pub const PER_IP_DAY: usize = 20;
/// Keys, over all accounts, that may have one address confirmed at a time. Counted when the Confirm button is pressed (and when
/// accounts are linked), by the address's HMAC, so that asking for a link never says how many there are; removing a key, deleting an
/// account or changing its address gives places back.
pub const MAX_PER_ADDRESS: usize = 10;
/// Confirm attempts an hour from one network address.
pub const CONFIRM_PER_IP: usize = 30;
/// The versions of `accounts.json`: with linked, named or removed keys in it, and (as a server from before linking wrote it, and
/// still reads) without.
const VERSION: u32 = 2;
const VERSION_ONE_KEY: u32 = 1;
const MAX_ACCOUNTS: usize = 200_000;
const MAX_EMAIL: usize = 254;

/// Why a caller may not publish, or an email request was not taken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub status: u16,
    pub code: &'static str,
    pub message: String,
    pub retry_after: u64,
    /// Where the person confirms an address (`confirm_email` only).
    pub confirm_url: Option<String>,
}

impl Refusal {
    fn new(status: u16, code: &'static str, message: impl Into<String>) -> Refusal {
        Refusal { status, code, message: message.into(), retry_after: 0, confirm_url: None }
    }

    pub fn unavailable(message: &str) -> Refusal {
        Refusal::new(503, "unavailable", message)
    }
}

/// Proof that the caller may publish: signed in to an account with a confirmed email (or the operator's own command line).
/// It has no public constructor but [`Publisher::operator`], and says nothing about who it is for: a stored program does not
/// name its publisher. (Clone, so that a request can carry its proof onto the thread that does its work.)
#[derive(Clone, Debug)]
pub struct Publisher(());

impl Publisher {
    /// The operator, at the server's command line. Never for a request (`tests/storage_gate.rs`).
    pub fn operator() -> Publisher {
        Publisher(())
    }
}

/// The keys of the address store, from the server's secret configuration: [`Secrets::from_env`].
pub struct Secrets {
    /// (key id, key): the first seals, the others only open what they sealed before a rotation.
    seal: Vec<(String, [u8; 32])>,
    mac: [u8; 32],
}

fn key32(h: &str) -> Result<[u8; 32], &'static str> {
    hex::decode(h.trim()).ok().and_then(|b| <[u8; 32]>::try_from(b).ok()).ok_or("a key is 64 hex digits (32 bytes)")
}

impl Secrets {
    /// `keys` is `<id>:<64 hex>`, comma-separated, the current one first; `mac` is 64 hex digits. An error never quotes a key.
    pub fn parse(keys: &str, mac: &str) -> Result<Secrets, String> {
        let mut seal: Vec<(String, [u8; 32])> = Vec::new();
        for e in keys.split(',').map(str::trim).filter(|e| !e.is_empty()) {
            let (id, k) = e.split_once(':').ok_or("BEATSCRIPT_EMAIL_KEYS is <id>:<64 hex digits>, comma-separated")?;
            let id = id.trim();
            if id.is_empty() || id.len() > 16 || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') || seal.iter().any(|(i, _)| i == id) {
                return Err("BEATSCRIPT_EMAIL_KEYS: a key id is 1 to 16 letters, digits or dashes, each once".into());
            }
            seal.push((id.to_string(), key32(k).map_err(|e| format!("BEATSCRIPT_EMAIL_KEYS: {e}"))?));
        }
        if seal.is_empty() {
            return Err("BEATSCRIPT_EMAIL_KEYS is not set".into());
        }
        if mac.trim().is_empty() {
            return Err("BEATSCRIPT_EMAIL_MAC_KEY is not set".into());
        }
        let mac = key32(mac).map_err(|e| format!("BEATSCRIPT_EMAIL_MAC_KEY: {e}"))?;
        if seal.iter().any(|(_, k)| *k == mac) {
            return Err("BEATSCRIPT_EMAIL_MAC_KEY must not be one of BEATSCRIPT_EMAIL_KEYS".into());
        }
        Ok(Secrets { seal, mac })
    }

    /// `BEATSCRIPT_EMAIL_KEYS` and `BEATSCRIPT_EMAIL_MAC_KEY`. The environment only: a flag would show in the process list.
    pub fn from_env() -> Result<Secrets, String> {
        Secrets::parse(&crate::env_var("EMAIL_KEYS").unwrap_or_default(), &crate::env_var("EMAIL_MAC_KEY").unwrap_or_default())
    }

    fn aad(kid: &str, uid: &str) -> Vec<u8> {
        format!("beatscript-email-v1\n{kid}\n{uid}").into_bytes()
    }

    fn seal(&self, uid: &str, email: &str) -> Sealed {
        let (kid, key) = &self.seal[0];
        let mut nonce = [0u8; 24];
        getrandom::fill(&mut nonce).expect("the OS has no entropy");
        let ct = XChaCha20Poly1305::new(key.into())
            .encrypt(XNonce::from_slice(&nonce), Payload { msg: email.as_bytes(), aad: &Secrets::aad(kid, uid) })
            .expect("an address is far below the cipher's limit");
        Sealed { key: kid.clone(), nonce: B64.encode(nonce), data: B64.encode(ct), mac: self.mac(email) }
    }

    /// The address, or None: another key, another account's record, or a changed one.
    fn open(&self, uid: &str, s: &Sealed) -> Option<String> {
        let (kid, key) = self.seal.iter().find(|(i, _)| *i == s.key)?;
        let nonce = B64.decode(&s.nonce).ok().filter(|n| n.len() == 24)?;
        let ct = B64.decode(&s.data).ok()?;
        let pt = XChaCha20Poly1305::new(key.into()).decrypt(XNonce::from_slice(&nonce), Payload { msg: &ct, aad: &Secrets::aad(kid, uid) }).ok()?;
        String::from_utf8(pt).ok()
    }

    fn mac(&self, email: &str) -> String {
        let mut m = <Hmac<Sha256> as Mac>::new_from_slice(&self.mac).expect("hmac key");
        m.update(b"beatscript-email-mac-v1\n");
        m.update(email.to_ascii_lowercase().as_bytes());
        hex::encode(m.finalize().into_bytes())
    }
}

/// An address as it is kept.
#[derive(Clone, Serialize, Deserialize)]
struct Sealed {
    key: String,
    nonce: String,
    data: String,
    mac: String,
}

#[derive(Clone, Serialize, Deserialize)]
struct Pending {
    email: Sealed,
    /// SHA-256 of the link's token.
    token: String,
    expires: i64,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Account {
    /// When the address was confirmed (unix seconds); 0: not yet.
    #[serde(default)]
    confirmed: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    email: Option<Sealed>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pending: Option<Pending>,
    /// Its keys, with the one that names it. Empty: that one alone.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    keys: BTreeMap<String, keys::Key>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Book {
    /// [`VERSION`]. A server that meets a later one closes: rewriting the file would lose what it does not know.
    version: u32,
    accounts: BTreeMap<String, Account>,
    /// Data still to be moved from an account's old name to its new one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    moves: Vec<keys::Move>,
    /// Keys removed from an account, while something they were given could still be in use.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    removed: BTreeMap<String, keys::Removed>,
    /// Which account a key is on, for the keys that do not name theirs.
    #[serde(skip)]
    of: HashMap<String, String>,
}

impl Default for Book {
    fn default() -> Book {
        Book { version: VERSION_ONE_KEY, accounts: BTreeMap::new(), moves: Vec::new(), removed: BTreeMap::new(), of: HashMap::new() }
    }
}

impl Book {
    fn read(b: &[u8]) -> Result<Book, String> {
        #[derive(Deserialize)]
        struct Head {
            version: u32,
        }
        let bad = |e: serde_json::Error| format!("{FILE} does not parse (line {}, column {})", e.line(), e.column());
        let v = serde_json::from_slice::<Head>(b).map_err(bad)?.version;
        if v == 0 || v > VERSION {
            return Err(format!("{FILE} is version {v}, and this server reads version {VERSION}: it was written by a later one"));
        }
        let mut book: Book = serde_json::from_slice(b).map_err(bad)?;
        book.index();
        Ok(book)
    }

    /// Drop what has expired; whether anything went.
    fn sweep(&mut self, now: i64) -> bool {
        let mut hit = false;
        for a in self.accounts.values_mut() {
            if a.pending.as_ref().is_some_and(|p| p.expires <= now) {
                a.pending = None;
                hit = true;
            }
        }
        self.accounts.retain(|_, a| a.confirmed > 0 || a.pending.is_some() || a.keys.len() > 1 || a.keys.values().any(|k| !k.label.is_empty()));
        hit | keys::sweep_removed(&mut self.removed, now)
    }
}

/// A confirmation email to send: made by [`Accounts::ask`], sent after the request is answered. It has no `Debug`, so the
/// address and the link are not printed by accident.
pub struct Letter {
    to: String,
    token: String,
}

impl Letter {
    pub fn to(&self) -> &str {
        &self.to
    }
    pub fn token(&self) -> &str {
        &self.token
    }
}

/// What became of the last email an account asked for. In memory alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delivery {
    Sending,
    Sent,
    Failed,
}

impl Delivery {
    pub fn name(self) -> &'static str {
        match self {
            Delivery::Sending => "sending",
            Delivery::Sent => "sent",
            Delivery::Failed => "failed",
        }
    }
}

/// The emails sent today (UTC, as Resend counts them), kept in [`MAIL_COUNT`] so that a restart does not start the day again.
#[derive(Default, Serialize, Deserialize)]
struct MailDay {
    day: i64,
    sent: u32,
}

/// What the owner is shown of an account ([`Accounts::view`]). `address` and `pending` are masked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    pub confirmed: bool,
    pub address: Option<String>,
    pub pending: Option<String>,
    /// Unix seconds.
    pub pending_expires: Option<i64>,
    /// Whether the last email went out; None when none was asked for since the server started.
    pub delivery: Option<Delivery>,
}

pub struct Config {
    pub data: PathBuf,
    pub public_url: String,
    pub secrets: Result<Secrets, String>,
    pub mailer: Result<Arc<dyn mail::Mailer>, String>,
}

pub struct Accounts {
    path: PathBuf,
    public_url: String,
    secrets: Result<Secrets, String>,
    mailer: Result<Arc<dyn mail::Mailer>, String>,
    /// Err: accounts.json is there and does not read. Nothing is written over it, and publishing is closed.
    book: Mutex<Result<Book, String>>,
    by_account: Mutex<Limiter>,
    by_address: Mutex<Limiter>,
    by_ip: Mutex<Limiter>,
    by_ip_day: Mutex<Limiter>,
    confirm_ip: Mutex<Limiter>,
    link_account: Mutex<Limiter>,
    link_ip: Mutex<Limiter>,
    /// Links being made: in memory alone, so a restart ends them.
    offers: Mutex<Vec<keys::Offer>>,
    /// The day each key was last used, until the next sweep writes it.
    used: Mutex<HashMap<String, i64>>,
    delivery: Mutex<HashMap<String, Delivery>>,
    mail_day: Mutex<MailDay>,
    /// [`MAIL_PER_DAY`], unless the operator says otherwise.
    pub mail_per_day: u32,
    /// [`MAX_PER_ADDRESS`], unless a test says otherwise.
    pub max_per_address: usize,
    pub now: Box<dyn Fn() -> i64 + Send + Sync>,
}

fn unix_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn token_hash(t: &str) -> String {
    hex::encode(Sha256::digest(t.as_bytes()))
}

/// The address as given, trimmed, when it is a plausible one: printable ASCII, one `@`, a dotted domain, and nothing that
/// means something in a mail header.
pub fn clean_email(raw: &str) -> Option<String> {
    let e = raw.trim();
    if e.is_empty() || e.len() > MAX_EMAIL || !e.bytes().all(|b| b.is_ascii_graphic() && !b",;:<>()[]\\\"".contains(&b)) {
        return None;
    }
    let (local, domain) = e.split_once('@')?;
    let label = |l: &str| !l.is_empty() && l.len() <= 63 && !l.starts_with('-') && !l.ends_with('-') && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    let ok = !local.is_empty() && local.len() <= 64 && !local.starts_with(['.', '-']) && !local.ends_with('.') && !local.contains("..") && domain.contains('.') && domain.split('.').all(label);
    ok.then(|| e.to_string())
}

/// `ada@example.org` as `a…@e….org`.
pub fn mask(email: &str) -> String {
    let (local, domain) = email.split_once('@').unwrap_or((email, ""));
    let (name, tld) = domain.rsplit_once('.').unwrap_or((domain, ""));
    let first = |s: &str| s.chars().next().map(String::from).unwrap_or_default();
    format!("{}…@{}….{tld}", first(local), first(name))
}

impl Accounts {
    /// Accounts with no email settings: keys and accounts work, and nobody may publish. For a verifier's own tests.
    pub fn without_email(data: &std::path::Path) -> Arc<Accounts> {
        Arc::new(Accounts::open(Config { data: data.into(), public_url: String::new(), secrets: Err("not configured".into()), mailer: Err("not configured".into()) }))
    }

    pub fn open(cfg: Config) -> Accounts {
        let path = cfg.data.join(FILE);
        let book = match std::fs::read(&path) {
            Ok(b) => Book::read(&b),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Book::default()),
            Err(e) => Err(format!("{FILE} does not read: {}", e.kind())),
        };
        // (one that does not read starts the day at nothing: the sender's own quota is behind it)
        let mail_day = std::fs::read(cfg.data.join(MAIL_COUNT)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let hour = Duration::from_secs(3600);
        Accounts {
            path,
            public_url: cfg.public_url.trim_end_matches('/').to_string(),
            secrets: cfg.secrets,
            mailer: cfg.mailer,
            book: Mutex::new(book),
            by_account: Mutex::new(Limiter::new(PER_ACCOUNT, hour)),
            by_address: Mutex::new(Limiter::new(PER_ADDRESS, hour)),
            by_ip: Mutex::new(Limiter::new(PER_IP, hour)),
            by_ip_day: Mutex::new(Limiter::new(PER_IP_DAY, hour * 24)),
            confirm_ip: Mutex::new(Limiter::new(CONFIRM_PER_IP, hour)),
            link_account: Mutex::new(Limiter::new(keys::LINK_PER_ACCOUNT, hour)),
            link_ip: Mutex::new(Limiter::new(keys::LINK_PER_IP, hour)),
            offers: Mutex::new(Vec::new()),
            used: Mutex::new(HashMap::new()),
            delivery: Mutex::new(HashMap::new()),
            mail_day: Mutex::new(mail_day),
            mail_per_day: MAIL_PER_DAY,
            max_per_address: MAX_PER_ADDRESS,
            now: Box::new(unix_now),
        }
    }

    /// Why nobody can publish here, for the operator's log at start; None when email confirmation works. It names settings,
    /// never their values.
    pub fn closed(&self) -> Option<String> {
        if let Err(e) = &self.secrets {
            return Some(e.clone());
        }
        if let Err(e) = &self.mailer {
            return Some(e.clone());
        }
        self.book.lock().unwrap().as_ref().err().cloned()
    }

    /// Where a signed-in person adds and confirms an address.
    pub fn confirm_url(&self) -> String {
        format!("{}{PAGE}", self.public_url)
    }

    fn unavailable(&self) -> Refusal {
        Refusal::new(503, "publishing_unavailable", "publishing is closed on this server: email confirmation is not set up here. Nothing was stored. Playing, checking and self-contained links still work.")
    }

    /// The proof that `uid` may publish. None (nobody signed in): `auth_required`. Without the keys, a sender or a readable
    /// store: `publishing_unavailable`, whoever asks. An account with no confirmed address: `confirm_email`, with the link.
    pub fn publisher(&self, uid: Option<&str>) -> Result<Publisher, Refusal> {
        let Some(uid) = uid.filter(|u| !u.is_empty()) else {
            return Err(Refusal::new(401, "auth_required", format!("publishing needs a signed-in account with a confirmed email address: sign in at {}. Nothing was stored.", self.public_url)));
        };
        if self.closed().is_some() {
            return Err(self.unavailable());
        }
        let confirmed = self.book.lock().unwrap().as_ref().is_ok_and(|b| b.accounts.get(uid).is_some_and(|a| a.confirmed > 0));
        if confirmed {
            return Ok(Publisher(()));
        }
        let url = self.confirm_url();
        Err(Refusal { confirm_url: Some(url.clone()), ..Refusal::new(403, "confirm_email", format!("this account has no confirmed email address, and publishing needs one: confirm it at {url}. Nothing was stored.")) })
    }

    /// Change the book: in memory only once it is on disk.
    fn change<T>(&self, f: impl FnOnce(&mut Book) -> Result<T, Refusal>) -> Result<T, Refusal> {
        let mut held = self.book.lock().unwrap();
        let mut next = held.as_ref().map_err(|_| self.unavailable())?.clone();
        next.sweep((self.now)());
        let out = f(&mut next)?;
        next.index();
        // (written as version 1 while nothing needs more, so that a server from before linking can still read it)
        let linked = !next.moves.is_empty() || !next.removed.is_empty() || next.accounts.values().any(|a| !a.keys.is_empty());
        next.version = if linked { VERSION } else { VERSION_ONE_KEY };
        self.save(&next).map_err(|e| {
            eprintln!("beatscript-serve: accounts: {FILE} was not written: {}", e.kind());
            Refusal::new(500, "internal", "the change could not be saved; try again")
        })?;
        *held = Ok(next);
        Ok(out)
    }

    fn save(&self, b: &Book) -> std::io::Result<()> {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut raw = [0u8; 8];
        let _ = getrandom::fill(&mut raw);
        let tmp = self.path.with_file_name(format!(".accounts-{}", hex::encode(raw)));
        let res = (|| {
            let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
            f.write_all(&serde_json::to_vec(b)?)?;
            f.sync_all()?;
            std::fs::rename(&tmp, &self.path)
        })();
        if res.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        res
    }

    /// Delete the addresses whose links have expired and the removed keys nothing of which can be in use any more, and write down the
    /// day each linked key was last used. The server runs it every minute.
    pub fn sweep(&self) {
        let now = (self.now)();
        if let Ok(b) = self.book.lock().unwrap().as_ref() {
            self.delivery.lock().unwrap().retain(|id, _| b.accounts.get(id).is_some_and(|a| a.pending.is_some()));
        }
        let uses = self.uses_due();
        let due = self.book.lock().unwrap().as_ref().is_ok_and(|b| b.clone().sweep(now));
        if due || !uses.is_empty() {
            let _ = self.change(|b| {
                for (id, key, day) in uses {
                    if let Some(k) = b.accounts.get_mut(&id).and_then(|a| a.keys.get_mut(&key)) {
                        k.used = day;
                    }
                }
                Ok(())
            });
        }
    }

    /// Attach `email` to `uid`, to be confirmed: Ok(Some) is the email to send. Ok(None) means the address has had its emails
    /// for this hour; the caller is answered exactly as for Ok(Some). A confirmed account stays confirmed with its old address
    /// until the new one is.
    pub fn ask(&self, uid: &str, ip: &str, email: &str) -> Result<Option<Letter>, Refusal> {
        let secrets = self.secrets.as_ref().map_err(|_| self.unavailable())?;
        if self.closed().is_some() {
            return Err(self.unavailable());
        }
        let email = clean_email(email).ok_or_else(|| Refusal::new(400, "bad_email", "that does not look like an email address"))?;
        let limited = |l: &Mutex<Limiter>, key: &str, what: &str| {
            let (ok, retry) = l.lock().unwrap().allow(key);
            if ok {
                return Ok(());
            }
            Err(Refusal { retry_after: retry, ..Refusal::new(429, "rate_limited", format!("too many confirmation emails asked for {what}; try again in {retry}s")) })
        };
        limited(&self.by_ip, ip, "from your address")?;
        limited(&self.by_ip_day, ip, "from your address")?;
        limited(&self.by_account, uid, "by this account")?;
        let mut raw = [0u8; 32];
        getrandom::fill(&mut raw).expect("the OS has no entropy");
        let token = B64.encode(raw);
        let sealed = secrets.seal(uid, &email);
        let mac = sealed.mac.clone();
        let expires = (self.now)() + LINK_TTL;
        self.take_mail()?;
        let kept = self.change(|b| {
            if b.accounts.len() >= MAX_ACCOUNTS && !b.accounts.contains_key(uid) {
                return Err(Refusal::new(503, "full", "no more accounts can be confirmed right now; try again later"));
            }
            b.accounts.entry(uid.to_string()).or_default().pending = Some(Pending { email: sealed, token: token_hash(&token), expires });
            Ok(())
        });
        if let Err(e) = kept {
            self.give_mail_back();
            return Err(e);
        }
        // (last, and silent: the pending address and the answer are the same either way)
        let (send, _) = self.by_address.lock().unwrap().allow(&mac);
        if !send {
            self.give_mail_back();
        }
        self.delivery.lock().unwrap().insert(uid.to_string(), Delivery::Sending);
        Ok(send.then_some(Letter { to: email, token }))
    }

    /// Count one email toward the day's, or refuse: the site has sent all it sends in a day.
    fn take_mail(&self) -> Result<(), Refusal> {
        let now = (self.now)();
        let mut d = self.mail_day.lock().unwrap();
        if d.day != now.div_euclid(86_400) {
            *d = MailDay { day: now.div_euclid(86_400), sent: 0 };
        }
        if d.sent >= self.mail_per_day {
            let wait = 86_400 - now.rem_euclid(86_400);
            return Err(Refusal { retry_after: wait as u64, ..Refusal::new(429, "mail_limit", "this site has sent all the confirmation emails it sends in one day. Try again after midnight UTC. Everything that needs no confirmed address works as before.") });
        }
        d.sent += 1;
        self.keep_mail_day(&d);
        Ok(())
    }

    fn give_mail_back(&self) {
        let mut d = self.mail_day.lock().unwrap();
        d.sent = d.sent.saturating_sub(1);
        self.keep_mail_day(&d);
    }

    fn keep_mail_day(&self, d: &MailDay) {
        if let Err(e) = std::fs::write(self.path.with_file_name(MAIL_COUNT), serde_json::to_vec(d).unwrap_or_default()) {
            eprintln!("beatscript-serve: accounts: {MAIL_COUNT} was not written: {}", e.kind());
        }
    }

    /// Send a letter: after the answer, off the request's thread. A failure is logged without the address, and the owner is told
    /// ([`View::delivery`]). One that was surely not sent does not count toward the address's emails or the day's.
    pub fn send(&self, l: &Letter, uid: &str) {
        let Ok(m) = &self.mailer else { return };
        let link = format!("{}#{}", self.confirm_url(), l.token);
        let out = m.send(&mail::confirmation(&l.to, &link, &self.public_url, uid));
        if let Err(e) = &out {
            eprintln!("beatscript-serve: accounts: a confirmation email was not sent: {}", e.log);
            if !e.unsure {
                self.give_mail_back();
                if let Ok(s) = &self.secrets {
                    self.by_address.lock().unwrap().give_back(&s.mac(&l.to));
                }
            }
        }
        self.delivered(uid, if out.is_ok() { Delivery::Sent } else { Delivery::Failed });
    }

    /// What became of `uid`'s last email. Also for an address that has had its emails for this hour: its owner-to-be asks somebody
    /// else's address, and is told what everyone is told.
    pub fn delivered(&self, uid: &str, d: Delivery) {
        self.delivery.lock().unwrap().insert(uid.to_string(), d);
    }

    /// The Confirm button: the token alone (mail is often opened on another device). Unknown, used, replaced and expired are one
    /// answer.
    pub fn confirm(&self, ip: &str, token: &str) -> Result<(), Refusal> {
        if self.closed().is_some() {
            return Err(self.unavailable());
        }
        let (ok, retry) = self.confirm_ip.lock().unwrap().allow(ip);
        if !ok {
            return Err(Refusal { retry_after: retry, ..Refusal::new(429, "rate_limited", format!("too many attempts from your address; try again in {retry}s")) });
        }
        let h = token_hash(token.trim());
        let now = (self.now)();
        self.change(|b| {
            let hit = b.accounts.iter().find(|(_, a)| a.pending.as_ref().is_some_and(|p| bool::from(subtle::ConstantTimeEq::ct_eq(p.token.as_bytes(), h.as_bytes())))).map(|(uid, _)| uid.clone());
            let Some(uid) = hit else {
                return Err(Refusal::new(410, "link_expired", "this link does not work any more: it was used, replaced by a newer one, or is over 30 minutes old. Ask for a new one."));
            };
            // (counted and taken under the one lock, so two links cannot both have the last place)
            let mac = b.accounts[&uid].pending.as_ref().map(|p| p.email.mac.clone()).unwrap_or_default();
            let n = b.keys_confirmed(&mac, &[&uid]) + b.keys(&uid).len();
            if n > self.max_per_address {
                return Err(Refusal::new(409, "email_full", format!("this address would then be confirmed on {n} keys, and the most is {}. Remove one of those keys, delete one of those accounts or change its address, or use another address here.", self.max_per_address)));
            }
            let a = b.accounts.get_mut(&uid).expect("found above");
            a.email = a.pending.take().map(|p| p.email);
            a.confirmed = now.max(1);
            Ok(())
        })
    }

    /// What the owner sees. Masked, and only for the owner's own browser session.
    pub fn view(&self, uid: &str) -> View {
        let now = (self.now)();
        let held = self.book.lock().unwrap();
        let a = held.as_ref().ok().and_then(|b| b.accounts.get(uid)).cloned().unwrap_or_default();
        let shown = |s: &Sealed| self.secrets.as_ref().ok().and_then(|k| k.open(uid, s)).map(|e| mask(&e));
        let pending = a.pending.as_ref().filter(|p| p.expires > now);
        View { confirmed: a.confirmed > 0, address: a.email.as_ref().and_then(shown), pending: pending.map(|p| shown(&p.email).unwrap_or_default()), pending_expires: pending.map(|p| p.expires), delivery: pending.and(self.delivery.lock().unwrap().get(uid).copied()) }
    }

    /// Delete the account's record: the address, its HMAC, any link, the confirmation, and which keys were on it. Each of those keys is
    /// an account of its own again, new and empty.
    pub fn delete(&self, uid: &str) -> Result<(), Refusal> {
        let keys: Vec<String> = self.keys(uid).into_iter().map(|k| k.id).collect();
        self.change(|b| {
            b.accounts.remove(uid);
            b.moves.retain(|m| m.to != uid);
            Ok(())
        })?;
        self.forget_offers(&keys);
        Ok(())
    }

    /// How many keys have the address `email` confirmed: for the operator, never in an answer.
    pub fn keys_with(&self, email: &str) -> usize {
        let Ok(s) = &self.secrets else { return 0 };
        let mac = s.mac(email.trim());
        self.book.lock().unwrap().as_ref().map_or(0, |b| b.keys_confirmed(&mac, &[]))
    }
}

#[cfg(test)]
mod tests;
