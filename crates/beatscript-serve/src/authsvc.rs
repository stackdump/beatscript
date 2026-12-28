//! P4: `/api/auth/*`, Go's `internal/btwsite/auth` (auth.go) and its rate-limit hook (server.go `authAllow`).
//!
//! | route | what it does |
//! |---|---|
//! | `GET /api/auth/challenge` | a single-use nonce and the text to sign (`<public host> sign-in\nnonce: …\nissued: …\nexpires: …`), 5 min |
//! | `POST /api/auth/login` | `{type: eth\|ed25519, address, signature, nonce}`: EIP-191 personal_sign (secp256k1 recovery) or raw Ed25519 over that text; sets `btw_session` |
//! | `POST /api/auth/logout` | clears the cookie |
//! | `GET /api/auth/me` | `{"user":…}` or `{"user":null}` (a bad cookie is cleared) |
//! | `POST /api/auth/token` | mints `btw_<43>` for the cookie's user (a token cannot mint one); at most 5 per user, the oldest dropped |
//! | `DELETE /api/auth/token` | revokes every token of the caller (cookie or bearer) |
//! | `GET /api/auth/email` | the cookie's own account: `{open, confirmed, address, pending, pending_expires}`, addresses masked |
//! | `POST /api/auth/email` | `{email}`: attach it to the cookie's account and send its confirmation link; the answer is the same for every address |
//! | `POST /api/auth/email/confirm` | `{token}`: the confirmation page's button. No sign-in: mail is often opened on another device |
//! | `DELETE /api/auth/account` | deletes what the site keeps of the cookie's account: email, tokens, connected apps, paired devices, playlists, drafts and marks |
//!
//! The email routes are `beatscript_serve::accounts`: a confirmed address is what lets an account publish.
//!
//! Files (shared with the Go server, same shapes): `<data>/session.secret` (hex, 0600, made at start when missing,
//! as `auth.LoadSecret`; `BEATSCRIPT_SESSION_SECRET` wins) and `<data>/tokens.json` (`[{hash,user,created}]`, SHA-256 of
//! the token only, 0600, written by rename). The verifier (`beatscript_serve::playlists::auth::Auth`, `AuthSvc::verify`)
//! re-reads tokens.json when its size, mtime or inode changes, so a mint or revoke here is seen by the next request,
//! by every `Auth` in the process.
//!
//! Cross-site refusal (Go's `crossSite`): an `Origin` must be the request's `Host`, the `-public-url` host or an
//! `-alt-origins` host (not `-legacy-hosts`: those are for phones, as in Go); with no Origin, `Sec-Fetch-Site:
//! cross-site|same-site` is refused. Per-address limits: challenge 30/min, login 20/min, token 10/min.
//!
//! For the other phases: `caller` (cookie, bearer, `BtwDevice`), `user` (Go's `UserFrom`: cookie, bearer),
//! `require_user` / `require_caller` (Go's `requireUser`: the 401 answer, ready to return), `user_from_token` (MCP).

// the verifier API (caller, user, require_*, user_from_token, auth_help) is for the other phases' routes
#![allow(dead_code)]

mod gojson;
pub mod sig;

use std::collections::HashMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, Response};
use axum::routing::any;
use axum::Router;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use base64::Engine;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use beatscript_serve::playlists::auth::{cookie_value, Auth, AuthConfig, AuthError, Caller, COOKIE_NAME, TOKEN_PREFIX};
use beatscript_serve::playlists::Limiter;

mod keys;
pub use sig::User;

use beatscript_serve::accounts::{Accounts, Delivery};

use crate::{ApiError, AppState};

const COOKIE_TTL: u64 = beatscript_serve::playlists::auth::SESSION_TTL as u64;
const CHALLENGE_TTL: Duration = Duration::from_secs(5 * 60);
const MAX_TOKENS_PER_USER: usize = 5;
const MAX_CHALLENGES: usize = 20000;
const LOGIN_MAX_BODY: usize = 4096;

/// What `AuthSvc` is built from (main reads it from the flags; tests set it directly).
pub struct Options {
    pub data: PathBuf,
    /// `BEATSCRIPT_SESSION_SECRET`, trimmed (Go's `cfg.SessionSecret`); empty = the file.
    pub secret_env: String,
    pub public_url: String,
    pub alt_origins: String,
    pub legacy_hosts: String,
    /// Which account a key is on.
    pub accounts: Arc<Accounts>,
    /// The clock (tests move it).
    pub now: Box<dyn Fn() -> SystemTime + Send + Sync>,
}

/// The auth service: challenge nonces, login, logout, tokens (writes session.secret, tokens.json), and the shared
/// verifier every phase asks who is calling.
pub struct AuthSvc {
    pub verify: Auth,
    secret: Vec<u8>,
    data: PathBuf,
    /// Go's `s.domain`: the `-public-url` host as written (port included), "localhost" without one. The challenge
    /// names it.
    domain: String,
    alt_hosts: Vec<String>,
    secure: bool,
    public_url: String,
    now: Box<dyn Fn() -> SystemTime + Send + Sync>,
    challenges: Mutex<HashMap<String, (String, SystemTime)>>,
    tokens: Mutex<()>,
    /// Held while accounts' data is moved or deleted: one at a time.
    settling: Mutex<()>,
    accounts: Arc<Accounts>,
    limit_challenge: Mutex<Limiter>,
    limit_login: Mutex<Limiter>,
    limit_token: Mutex<Limiter>,
}

// ---------- time, as Go formats it ----------

fn civil(s: i64) -> (i64, i64, i64, i64) {
    let (days, rem) = (s.div_euclid(86_400), s.rem_euclid(86_400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d, rem)
}

fn unix(t: SystemTime) -> (i64, u32) {
    match t.duration_since(UNIX_EPOCH) {
        Ok(d) => (d.as_secs() as i64, d.subsec_nanos()),
        Err(_) => (0, 0),
    }
}

/// `t.UTC().Format(time.RFC3339)`.
pub fn rfc3339(t: SystemTime) -> String {
    let (y, m, d, r) = civil(unix(t).0);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", r / 3600, r % 3600 / 60, r % 60)
}

/// `t.UTC().Format(time.RFC3339Nano)` (how encoding/json writes a `time.Time`): the fraction without trailing zeros.
pub fn rfc3339_nano(t: SystemTime) -> String {
    let (_, n) = unix(t);
    let base = rfc3339(t);
    if n == 0 {
        return base;
    }
    let frac = format!("{n:09}");
    format!("{}.{}Z", &base[..base.len() - 1], frac.trim_end_matches('0'))
}

/// `http.TimeFormat` (a cookie's Expires).
fn http_date(t: SystemTime) -> String {
    let s = unix(t).0;
    let (y, m, d, r) = civil(s);
    const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let wd = DAYS[s.div_euclid(86_400).rem_euclid(7) as usize];
    format!("{wd}, {d:02} {} {y:04} {:02}:{:02}:{:02} GMT", MONTHS[(m - 1) as usize], r / 3600, r % 3600 / 60, r % 60)
}

/// An RFC 3339 time as (unix seconds, nanoseconds), for ordering tokens by `created`. None when it is not one.
fn parse_rfc3339(s: &str) -> Option<(i64, u32)> {
    let b = s.as_bytes();
    let num = |a: usize, n: usize| -> Option<i64> { std::str::from_utf8(b.get(a..a + n)?).ok()?.parse().ok() };
    let (y, mo, d, h, mi, se) = (num(0, 4)?, num(5, 2)?, num(8, 2)?, num(11, 2)?, num(14, 2)?, num(17, 2)?);
    let mut i = 19;
    let mut nanos = 0u32;
    if b.get(i) == Some(&b'.') {
        let start = i + 1;
        i = start;
        while b.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        let f = &s[start..i];
        nanos = format!("{:0<9}", &f[..f.len().min(9)]).parse().ok()?;
    }
    let off = match b.get(i)? {
        b'Z' | b'z' => 0,
        b'+' | b'-' => {
            let o = num(i + 1, 2)? * 3600 + num(i + 4, 2)? * 60;
            if b[i] == b'+' {
                o
            } else {
                -o
            }
        }
        _ => return None,
    };
    // days from civil
    let (yy, mm) = if mo <= 2 { (y - 1, mo + 9) } else { (y, mo - 3) };
    let era = yy.div_euclid(400);
    let yoe = yy - era * 400;
    let doy = (153 * mm + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some((days * 86_400 + h * 3600 + mi * 60 + se - off, nanos))
}

// ---------- the secret ----------

/// Go's `auth.LoadSecret(dataDir, fromEnv)`: the env value when set (16+ characters), else the hex key in
/// `<data>/session.secret`, made (32 random bytes, hex + newline, 0600) when the file does not exist. A file that
/// is not a hex key of 16+ bytes is an error, never replaced.
pub fn load_secret(data: &Path, from_env: &str) -> Result<Vec<u8>, String> {
    if !from_env.is_empty() {
        if from_env.len() < 16 {
            return Err("BEATSCRIPT_SESSION_SECRET must be at least 16 characters".into());
        }
        return Ok(from_env.as_bytes().to_vec());
    }
    std::fs::create_dir_all(data).map_err(|e| e.to_string())?;
    let p = data.join("session.secret");
    match std::fs::read(&p) {
        Ok(b) => {
            let raw = std::str::from_utf8(&b).ok().and_then(|s| hex::decode(s.trim()).ok());
            match raw {
                Some(r) if r.len() >= 16 => Ok(r),
                _ => Err(format!("{} is not a hex key of 16+ bytes; delete it to generate a new one", p.display())),
            }
        }
        Err(_) => {
            let mut raw = vec![0u8; 32];
            getrandom::fill(&mut raw).map_err(|e| e.to_string())?;
            use std::os::unix::fs::OpenOptionsExt;
            let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&p).map_err(|e| e.to_string())?;
            f.write_all((hex::encode(&raw) + "\n").as_bytes()).map_err(|e| e.to_string())?;
            Ok(raw)
        }
    }
}

fn rand_b64(n: usize) -> String {
    let mut b = vec![0u8; n];
    getrandom::fill(&mut b).expect("the OS has no entropy");
    B64.encode(b)
}

fn hash_token(tok: &str) -> String {
    hex::encode(Sha256::digest(tok.as_bytes()))
}

/// Go's `hostOf` / `url.Parse(o).Host` for an origin: the host (port included), None when it does not parse or has
/// none. Covers what `url.Parse` refuses that an Origin can carry: a control byte, a leading colon, a colon in a
/// scheme-less first segment, a bad port, a byte a host cannot hold.
pub fn origin_host(o: &str) -> Option<String> {
    let o = o.split('#').next().unwrap_or("");
    if o.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return None;
    }
    // the scheme
    let mut rest = o;
    let mut has_scheme = false;
    for (i, c) in o.char_indices() {
        match c {
            'a'..='z' | 'A'..='Z' => {}
            '0'..='9' | '+' | '-' | '.' if i > 0 => {}
            ':' => {
                if i == 0 {
                    return None; // "missing protocol scheme"
                }
                rest = &o[i + 1..];
                has_scheme = true;
                break;
            }
            _ => break,
        }
    }
    let rest = rest.split('?').next().unwrap_or("");
    let Some(auth) = rest.strip_prefix("//") else {
        if !has_scheme && rest.split('/').next().unwrap_or("").contains(':') {
            return None;
        }
        return None; // no authority: no host
    };
    let auth = auth.split('/').next().unwrap_or("");
    let host = auth.rsplit_once('@').map_or(auth, |(_, h)| h);
    let port_ok = |p: &str| p.is_empty() || p.bytes().all(|b| b.is_ascii_digit());
    if let Some(inner) = host.strip_prefix('[') {
        let (_, after) = inner.split_once(']')?;
        if !after.is_empty() && !after.strip_prefix(':').is_some_and(port_ok) {
            return None;
        }
    } else {
        if let Some((_, p)) = host.rsplit_once(':') {
            if !port_ok(p) {
                return None;
            }
        }
        let bad = |b: u8| b < 0x80 && !(b.is_ascii_alphanumeric() || b"-_.~!$&'()*+,;=:[]<>\"%".contains(&b));
        if host.bytes().any(bad) {
            return None;
        }
    }
    (!host.is_empty()).then(|| host.to_string())
}

fn alt_hosts(list: &str) -> Vec<String> {
    list.split(',')
        .map(|p| p.trim().trim_end_matches('/'))
        .filter(|p| !p.is_empty() && (p.starts_with("https:") || p.starts_with("http:")))
        .filter_map(origin_host)
        .map(|h| h.to_ascii_lowercase())
        .collect()
}

// ---------- tokens.json ----------

#[derive(Clone, Debug)]
struct TokenRec {
    hash: String,
    user: String,
    created: String,
}

impl AuthSvc {
    pub fn new(app: &AppState) -> AuthSvc {
        let cfg = &app.cfg;
        let o = Options {
            data: cfg.data.clone(),
            secret_env: beatscript_serve::env_var("SESSION_SECRET").map(|s| s.trim().to_string()).unwrap_or_default(),
            public_url: cfg.public_url.clone(),
            alt_origins: cfg.alt_origins.clone(),
            legacy_hosts: cfg.legacy_hosts.clone(),
            accounts: app.accounts.clone(),
            now: Box::new(SystemTime::now),
        };
        match AuthSvc::with(o) {
            Ok(s) => s,
            Err(e) => {
                // as the Go server: no key, no start
                eprintln!("beatscript-serve: auth: {e}");
                std::process::exit(1);
            }
        }
    }

    pub fn with(o: Options) -> Result<AuthSvc, String> {
        let secret = load_secret(&o.data, &o.secret_env)?;
        let secret_env = (!o.secret_env.is_empty()).then(|| o.secret_env.clone());
        let hosts = beatscript_serve::playlists::Config::hosts_from(&o.public_url, &o.alt_origins, &o.legacy_hosts);
        let domain = o.public_url.split_once("://").and_then(|_| origin_host(&o.public_url)).unwrap_or_else(|| "localhost".into());
        let min = Duration::from_secs(60);
        Ok(AuthSvc {
            verify: Auth::new(AuthConfig { data: o.data.clone(), secret_env, hosts, accounts: o.accounts.clone() }),
            secret,
            data: o.data,
            domain,
            alt_hosts: alt_hosts(&o.alt_origins),
            secure: o.public_url.starts_with("https://"),
            public_url: o.public_url,
            now: o.now,
            challenges: Mutex::new(HashMap::new()),
            tokens: Mutex::new(()),
            settling: Mutex::new(()),
            accounts: o.accounts,
            limit_challenge: Mutex::new(Limiter::new(30, min)),
            limit_login: Mutex::new(Limiter::new(20, min)),
            limit_token: Mutex::new(Limiter::new(10, min)),
        })
    }

    // ---------- the verifier, for every phase ----------

    /// Cookie, bearer token or `BtwDevice` signature. `Ok(None)`: anonymous. `body` is the request body (a device
    /// signature covers it; pass `b""` for a route without one).
    pub fn caller(&self, h: &HeaderMap, method: &str, path: &str, body: &[u8]) -> Result<Option<Caller>, AuthError> {
        let cookie = cookie_value(h.get_all("cookie").iter().filter_map(|v| v.to_str().ok()), "btw_session");
        let authz = h.get("authorization").and_then(|v| v.to_str().ok());
        self.verify.caller_at(self.now(), cookie, authz, method, path, body)
    }

    /// Go's `UserFrom`: the session cookie, then `Authorization: Bearer btw_…` (no phones). `Ok(None)`: anonymous;
    /// an error only for a credential of ours that is not good.
    pub fn user(&self, h: &HeaderMap) -> Result<Option<User>, AuthError> {
        let cookie = cookie_value(h.get_all("cookie").iter().filter_map(|v| v.to_str().ok()), COOKIE_NAME);
        let authz = h.get("authorization").and_then(|v| v.to_str().ok()).filter(|a| !a.starts_with("BtwDevice "));
        let c = self.verify.caller_at(self.now(), cookie, authz, "", "", b"")?;
        Ok(c.and_then(|c| {
            let via = if c.via == beatscript_serve::playlists::auth::Via::Token { "token" } else { "cookie" };
            User::of(c, via)
        }))
    }

    /// Go's `UserFromToken` (MCP): the user of a bearer token, None when it is not one.
    pub fn user_from_token(&self, tok: &str) -> Option<User> {
        self.verify.user_from_token(tok).and_then(|c| User::of(c, "token"))
    }

    /// Go's `AuthHelp`.
    pub fn auth_help(&self) -> String {
        format!("sign in at {} (wallet or browser key), press \"MCP token\", and send it as `Authorization: Bearer btw_…`", self.public_url)
    }

    fn refusal(&self, e: Option<AuthError>) -> Response<Body> {
        match e {
            Some(e) => ApiError::new(e.status, e.code, e.message).response(),
            None => ApiError::new(401, "auth_required", format!("authentication required: {}", self.auth_help())).response(),
        }
    }

    /// Go's `requireUser`: the user, or the 401 answer to send as it is (the credential's error, else
    /// `authentication required: <AuthHelp>`).
    pub fn require_user(&self, h: &HeaderMap) -> Result<User, Response<Body>> {
        match self.user(h) {
            Ok(Some(u)) => Ok(u),
            Ok(None) => Err(self.refusal(None)),
            Err(e) => Err(self.refusal(Some(e))),
        }
    }

    /// `require_user` that also takes a paired phone (`BtwDevice`; a phone no longer paired is a 410).
    pub fn require_caller(&self, h: &HeaderMap, method: &str, path: &str, body: &[u8]) -> Result<Caller, Response<Body>> {
        match self.caller(h, method, path, body) {
            Ok(Some(c)) => Ok(c),
            Ok(None) => Err(self.refusal(None)),
            Err(e) => Err(self.refusal(Some(e))),
        }
    }

    // ---------- the pieces of the handlers ----------

    fn now(&self) -> SystemTime {
        (self.now)()
    }

    /// Go's `crossSite`.
    pub fn cross_site(&self, h: &HeaderMap) -> bool {
        let get = |n: &str| h.get(n).and_then(|v| v.to_str().ok());
        if let Some(o) = h.get("origin").filter(|v| !v.is_empty()) {
            let Some(host) = o.to_str().ok().and_then(origin_host) else { return true };
            let host = host.to_ascii_lowercase();
            if get("host").is_some_and(|x| x.to_ascii_lowercase() == host) || host == self.domain.to_ascii_lowercase() {
                return false;
            }
            return !self.alt_hosts.contains(&host);
        }
        matches!(get("sec-fetch-site"), Some("cross-site") | Some("same-site"))
    }

    fn refuse_cross_site(&self, h: &HeaderMap) -> Option<Response<Body>> {
        self.cross_site(h).then(|| ApiError::new(403, "cross_site", "this request came from another site; sign-in and tokens are only for this site's own page").response())
    }

    fn allow(&self, bucket: &str, ip: &str) -> Option<Response<Body>> {
        let l = match bucket {
            "challenge" => &self.limit_challenge,
            "login" => &self.limit_login,
            _ => &self.limit_token,
        };
        let (ok, retry) = l.lock().unwrap().allow(ip);
        (!ok).then(|| ApiError::new(429, "rate_limited", format!("too many {bucket} requests; slow down")).retry(retry.max(1)).response())
    }

    fn cookie_header(&self, value: &str, exp: SystemTime, max_age: i64) -> HeaderValue {
        let ma = if max_age > 0 { format!("; Max-Age={max_age}") } else { "; Max-Age=0".into() };
        let s = format!("{COOKIE_NAME}={value}; Path=/; Expires={}{ma}; HttpOnly{}; SameSite=Lax", http_date(exp), if self.secure { "; Secure" } else { "" });
        HeaderValue::from_str(&s).unwrap()
    }

    fn set_cookie(&self, uid: &str) -> HeaderValue {
        let exp = self.now() + Duration::from_secs(COOKIE_TTL);
        self.cookie_header(&Auth::make_cookie(&self.secret, uid, unix(exp).0), exp, COOKIE_TTL as i64)
    }

    fn clear_cookie(&self) -> HeaderValue {
        self.cookie_header("", UNIX_EPOCH, -1)
    }

    /// The `btw_session` cookie is present (Go's `r.Cookie(CookieName)` without an error), and its value.
    fn session_cookie<'a>(&self, h: &'a HeaderMap) -> Option<&'a str> {
        cookie_value(h.get_all("cookie").iter().filter_map(|v| v.to_str().ok()), COOKIE_NAME)
    }

    fn cookie_user(&self, h: &HeaderMap) -> Option<User> {
        let v = self.session_cookie(h)?;
        self.verify.cookie_caller(v, unix(self.now()).0).ok().and_then(|c| User::of(c, "cookie"))
    }

    fn load_tokens(&self) -> Result<Vec<TokenRec>, String> {
        let p = self.data.join("tokens.json");
        let b = match std::fs::read(&p) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
            Err(e) => return Err(e.to_string()),
        };
        let v: Vec<Value> = serde_json::from_slice(&b).map_err(|e| format!("{} is not valid JSON: {e}", p.display()))?;
        Ok(v.iter()
            .map(|r| {
                let s = |k: &str| r.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
                TokenRec { hash: s("hash"), user: s("user"), created: s("created") }
            })
            .collect())
    }

    /// Go's `saveLocked`: `json.MarshalIndent(recs, "", " ")` to a `.tokens-*` file in the same directory, 0600,
    /// renamed over tokens.json.
    fn save_tokens(&self, recs: &[TokenRec]) -> std::io::Result<()> {
        let mut out = String::new();
        if recs.is_empty() {
            out.push_str("[]");
        } else {
            out.push_str("[\n");
            for (i, r) in recs.iter().enumerate() {
                let q = |s: &str| crate::go_json(&json!(s));
                out.push_str(&format!(" {{\n  \"hash\": {},\n  \"user\": {},\n  \"created\": {}\n }}", q(&r.hash), q(&r.user), q(&r.created)));
                out.push_str(if i + 1 < recs.len() { ",\n" } else { "\n" });
            }
            out.push(']');
        }
        let tmp = self.data.join(format!(".tokens-{}", rand_b64(9).replace(['-', '_'], "0")));
        let res = (|| {
            use std::os::unix::fs::OpenOptionsExt;
            let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
            f.write_all(out.as_bytes())?;
            drop(f);
            std::fs::rename(&tmp, self.data.join("tokens.json"))
        })();
        if res.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        res
    }

    /// The pasted tokens of a user, for the MCP panel: when each was made (the token itself is never kept).
    pub fn tokens_of(&self, account: &str) -> Vec<Value> {
        self.load_tokens().unwrap_or_default().iter().filter(|t| self.accounts.account_of(&t.user) == account).map(|t| json!({"created": t.created})).collect()
    }

    /// Tokens of a user in tokens.json (Go's `TokenCount`; tests).
    pub fn token_count(&self, uid: &str) -> usize {
        self.load_tokens().unwrap_or_default().iter().filter(|t| t.user == uid).count()
    }

    // ---------- the handlers, transport-free ----------

    pub fn challenge(&self, ip: &str) -> Reply {
        if let Some(r) = self.allow("challenge", ip) {
            return Reply::Raw(r);
        }
        let now = self.now();
        let exp = now + CHALLENGE_TTL;
        let nonce = rand_b64(24);
        let msg = format!("{} sign-in\nnonce: {nonce}\nissued: {}\nexpires: {}", self.domain, rfc3339(now), rfc3339(exp));
        {
            let mut c = self.challenges.lock().unwrap();
            if c.len() >= MAX_CHALLENGES {
                c.retain(|_, (_, e)| now <= *e);
                if c.len() >= MAX_CHALLENGES {
                    return Reply::Raw(ApiError::new(503, "busy", "too many sign-ins in flight; try again shortly").retry(30).response());
                }
            }
            c.insert(nonce.clone(), (msg.clone(), exp));
        }
        Reply::json(json!({"expires": rfc3339(exp), "message": msg, "nonce": nonce}))
    }

    pub fn login(&self, h: &HeaderMap, ip: &str, body: &[u8]) -> Reply {
        if let Some(r) = self.refuse_cross_site(h) {
            return Reply::Raw(r);
        }
        if let Some(r) = self.allow("login", ip) {
            return Reply::Raw(r);
        }
        let f = match gojson::decode_strings(body, LOGIN_MAX_BODY, "auth.loginReq", &["type", "address", "signature", "nonce"]) {
            Ok(f) => f,
            Err(gojson::DecodeError::TooLarge) => {
                let mut r = ApiError::new(413, "too_large", format!("request body over {LOGIN_MAX_BODY} bytes")).response();
                // Go's status text for 413 (hyper's is RFC 9110's "Content Too Large"/"Payload Too Large")
                r.extensions_mut().insert(hyper::ext::ReasonPhrase::from_static(b"Request Entity Too Large"));
                return Reply::Raw(r);
            }
            Err(gojson::DecodeError::Bad(m)) => return Reply::err(400, "bad_request", format!("body must be JSON: {m}")),
        };
        let [typ, address, signature, nonce] = [0, 1, 2, 3].map(|i| f[i].clone().unwrap_or_default());
        let mut user = match sig::identity(&typ, &address) {
            Ok(u) => u,
            Err(e) => return Reply::err(400, "bad_request", e),
        };
        let nonce_ok = (16..=64).contains(&nonce.len()) && nonce.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
        if !nonce_ok {
            return Reply::err(400, "bad_request", "nonce is missing or malformed");
        }
        let sig_hex = signature.strip_prefix("0x").unwrap_or(&signature);
        if signature.len() < 100 || signature.len() > 140 || sig_hex.is_empty() || !sig_hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Reply::err(400, "bad_request", "signature must be hex (eth: 65 bytes, ed25519: 64)");
        }
        // single use: the nonce is gone whether or not the signature turns out good
        let ch = self.challenges.lock().unwrap().remove(&nonce);
        let Some((msg, exp)) = ch.filter(|(_, e)| self.now() <= *e) else {
            return Reply::err(401, "challenge_stale", "that challenge is unknown, used or expired; ask for a new one");
        };
        if !sig::verify_personal(msg.as_bytes(), &typ, &user.address, &signature) {
            return Reply::err(401, "bad_signature", "the signature does not verify for that address");
        }
        let _ = exp;
        // (a key that was just removed from an account, until what it had is cleared away)
        if let Err(e) = self.accounts.resolve(&user.id, unix(self.now()).0) {
            return Reply::Raw(ApiError::from(e).response());
        }
        user.via = "cookie".into();
        Reply::Json(json!({"user": user.json()}), vec![self.set_cookie(&user.id)])
    }

    pub fn logout(&self, h: &HeaderMap) -> Reply {
        if let Some(r) = self.refuse_cross_site(h) {
            return Reply::Raw(r);
        }
        Reply::Json(json!({"ok": true}), vec![self.clear_cookie()])
    }

    pub fn me(&self, h: &HeaderMap) -> Reply {
        match self.user(h) {
            Ok(Some(u)) => Reply::json(json!({"user": u.json()})),
            Ok(None) => Reply::json(json!({"user": null})),
            // a stale or forged credential is just "not signed in" here
            Err(_) => Reply::Json(json!({"user": null}), self.session_cookie(h).map(|_| self.clear_cookie()).into_iter().collect()),
        }
    }

    pub fn token_create(&self, h: &HeaderMap, ip: &str) -> Reply {
        if let Some(r) = self.refuse_cross_site(h) {
            return Reply::Raw(r);
        }
        if let Some(r) = self.allow("token", ip) {
            return Reply::Raw(r);
        }
        // the cookie is required: a token cannot be used to mint more tokens
        let Some(u) = self.cookie_user(h) else {
            return Reply::err(401, "auth_required", "sign in (with the session cookie) to create a token");
        };
        let tok = format!("{TOKEN_PREFIX}{}", rand_b64(32));
        let rec = TokenRec { hash: hash_token(&tok), user: u.id.clone(), created: rfc3339_nano(self.now()) };
        let _g = self.tokens.lock().unwrap();
        let res = self.load_tokens().map_err(std::io::Error::other).and_then(|mut recs| {
            recs.retain(|t| t.hash != rec.hash);
            recs.push(rec);
            loop {
                let mine: Vec<usize> = (0..recs.len()).filter(|&i| recs[i].user == u.id).collect();
                if mine.len() <= MAX_TOKENS_PER_USER {
                    break;
                }
                let key = |i: usize| parse_rfc3339(&recs[i].created).unwrap_or((i64::MIN, 0));
                let oldest = mine.iter().copied().fold(mine[0], |o, i| if key(i) < key(o) { i } else { o });
                recs.remove(oldest);
            }
            self.save_tokens(&recs)
        });
        if let Err(e) = res {
            eprintln!("beatscript-serve: auth: could not store the token: {e}");
            return Reply::err(500, "internal", "could not store the token; try again later");
        }
        Reply::json(json!({"max_per_user": MAX_TOKENS_PER_USER, "token": tok}))
    }

    pub fn token_revoke(&self, h: &HeaderMap) -> Reply {
        if let Some(r) = self.refuse_cross_site(h) {
            return Reply::Raw(r);
        }
        let Ok(Some(u)) = self.user(h) else {
            return Reply::err(401, "auth_required", "sign in to revoke your tokens");
        };
        let _g = self.tokens.lock().unwrap();
        let mut n = 0;
        let res = self.load_tokens().map_err(std::io::Error::other).and_then(|mut recs| {
            let before = recs.len();
            recs.retain(|t| self.accounts.account_of(&t.user) != u.account);
            n = before - recs.len();
            self.save_tokens(&recs)
        });
        if let Err(e) = res {
            eprintln!("beatscript-serve: auth: could not store the change: {e}");
            return Reply::err(500, "internal", "could not store the change; try again later");
        }
        Reply::json(json!({"revoked": n}))
    }
}

impl AuthSvc {
    /// The cookie's account, for the routes that show or change the account itself (a token or a phone does not reach them), or the
    /// answer to send.
    fn own_account(&self, h: &HeaderMap) -> Result<User, Reply> {
        if let Some(r) = self.refuse_cross_site(h) {
            return Err(Reply::Raw(r));
        }
        self.cookie_user(h).ok_or_else(|| Reply::err(401, "auth_required", "sign in on the site (with the session cookie) first"))
    }

    /// Forget every pasted token made with the key `uid`.
    fn forget_tokens(&self, uid: &str) -> Result<(), String> {
        let _g = self.tokens.lock().unwrap();
        let mut recs = self.load_tokens()?;
        let before = recs.len();
        recs.retain(|t| t.user != uid);
        if recs.len() == before {
            return Ok(());
        }
        self.save_tokens(&recs).map_err(|e| e.to_string())
    }
}

impl AuthSvc {
    /// End everything a key was given: its pasted tokens, its connected apps, its phones, its open tabs. (Its session cookies are
    /// refused by [`Accounts::resolve`].)
    fn forget_key(&self, app: &AppState, key: &str, why: &str) -> bool {
        let ok = self.forget_tokens(key).is_ok();
        if let Some(o) = crate::oauth::get() {
            o.revoke_user(key);
        }
        if let Some(h) = app.hub.get() {
            h.unpair_all(key, why);
            h.core.drop_key(key);
        }
        ok
    }

    /// Do what a link or a removal left to do: clear away what removed keys were given, and move data to its account's name. Run right
    /// after either, and every minute, which finishes what a stopped server had begun. All of it can be done again.
    pub fn settle(&self, app: &AppState) {
        let _one = self.settling.lock().unwrap();
        let w = self.accounts.work();
        let (Some(p), Some(h)) = (app.playlists.get(), app.hub.get()) else { return };
        let mut ok = true;
        for k in &w.removed {
            ok &= self.forget_key(app, k, "its key was removed from the account");
        }
        for m in &w.moves {
            h.core.reown(&m.from, &m.to);
            if let Err(e) = p.move_account(&m.from, &m.to) {
                eprintln!("beatscript-serve: accounts: an account's playlists, drafts and marks are not all moved yet: {}", e.message);
                ok = false;
            }
        }
        if ok {
            self.accounts.worked(&w);
        }
    }
}

fn email_json(app: &AppState, uid: &str) -> Value {
    let v = app.accounts.view(uid);
    json!({
        "open": app.accounts.closed().is_none(), "confirmed": v.confirmed, "address": v.address, "pending": v.pending,
        "pending_expires": v.pending_expires.map(|t| rfc3339(UNIX_EPOCH + Duration::from_secs(t.max(0) as u64))),
        "delivery": v.delivery.map(|d| d.name()),
    })
}

/// One string field of a small JSON body.
fn one_field(b: &[u8], k: &str) -> Result<String, Reply> {
    match serde_json::from_slice::<Value>(b) {
        Ok(v) if b.len() <= LOGIN_MAX_BODY => match v[k].as_str() {
            Some(s) => Ok(s.to_string()),
            None => Err(Reply::err(400, "bad_request", format!("send a JSON object with the string {k}"))),
        },
        _ => Err(Reply::err(400, "bad_request", format!("send a JSON object with the string {k}"))),
    }
}

async fn email_get(a: &AuthSvc, app: &AppState, req: Request) -> Reply {
    match a.own_account(req.headers()) {
        Ok(u) => Reply::json(email_json(app, &u.account)),
        Err(r) => r,
    }
}

async fn email_post(a: &AuthSvc, app: &AppState, req: Request) -> Reply {
    let ip = ip_of(&req);
    let (parts, body) = req.into_parts();
    let u = match a.own_account(&parts.headers) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let email = match one_field(&read_upto(body, LOGIN_MAX_BODY).await, "email") {
        Ok(e) => e,
        Err(r) => return r,
    };
    match app.accounts.ask(&u.account, &ip, &email) {
        Err(e) => Reply::Raw(ApiError::from(e).response()),
        Ok(letter) => {
            // sent after the answer, so neither its time nor its text says whether a message went out; what became of it is in the
            // next GET (an address that has had its emails for this hour looks sent, after about as long)
            let (acc, uid) = (app.accounts.clone(), u.account.clone());
            match letter {
                Some(l) => drop(tokio::task::spawn_blocking(move || acc.send(&l, &uid))),
                None => drop(tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(400)).await;
                    acc.delivered(&uid, Delivery::Sent);
                })),
            }
            Reply::json(email_json(app, &u.account))
        }
    }
}

async fn email_confirm(a: &AuthSvc, app: &AppState, req: Request) -> Reply {
    let ip = ip_of(&req);
    let (parts, body) = req.into_parts();
    if let Some(r) = a.refuse_cross_site(&parts.headers) {
        return Reply::Raw(r);
    }
    let token = match one_field(&read_upto(body, LOGIN_MAX_BODY).await, "token") {
        Ok(t) => t,
        Err(r) => return r,
    };
    match app.accounts.confirm(&ip, &token) {
        Ok(()) => Reply::json(json!({"confirmed": true})),
        Err(e) => Reply::Raw(ApiError::from(e).response()),
    }
}

/// Everything the site keeps by account. Stored programs stay: they do not say whose they are. Each step can be run again, so a
/// failure is answered as one and the person asks once more.
async fn account_delete(a: &Arc<AuthSvc>, app: &AppState, req: Request) -> Reply {
    let u = match a.own_account(req.headers()) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let (a2, app2, uid) = (a.clone(), app.clone(), u.account.clone());
    let failed = tokio::task::spawn_blocking(move || {
        let _one = a2.settling.lock().unwrap();
        let mut failed: Vec<&str> = Vec::new();
        for k in app2.accounts.keys(&uid) {
            if !a2.forget_key(&app2, &k.id, "the account was deleted") {
                failed.push("the tokens");
            }
        }
        // (with what a link has still to move here)
        if let Some(p) = app2.playlists.get() {
            for name in app2.accounts.names(&uid) {
                failed.extend(p.delete_account(&name).err());
            }
        }
        // last: until it is gone the keys are still one account, which can ask again
        if failed.is_empty() && app2.accounts.delete(&uid).is_err() {
            failed.push("the email address");
        }
        failed.dedup();
        failed
    })
    .await
    .unwrap_or_else(|_| vec!["everything"]);
    if !failed.is_empty() {
        return Reply::err(500, "internal", format!("could not delete {}; try again", failed.join(", ")));
    }
    Reply::Json(json!({"deleted": true}), vec![a.clear_cookie()])
}

/// What a handler answers: Go's `writeJSON` (no-store, the JSON, any cookies), or an answer made already (an error).
pub enum Reply {
    Json(Value, Vec<HeaderValue>),
    Raw(Response<Body>),
}

impl Reply {
    fn json(v: Value) -> Reply {
        Reply::Json(v, vec![])
    }
    fn err(status: u16, code: &str, m: impl Into<String>) -> Reply {
        Reply::Raw(ApiError::new(status, code, m).response())
    }
    pub fn status(&self) -> u16 {
        match self {
            Reply::Json(..) => 200,
            Reply::Raw(r) => r.status().as_u16(),
        }
    }
    pub fn response(self) -> Response<Body> {
        match self {
            Reply::Raw(r) => r,
            Reply::Json(v, cookies) => {
                let mut r = Response::builder().header(header::CACHE_CONTROL, "no-store").header(header::CONTENT_TYPE, "application/json; charset=utf-8");
                for c in cookies {
                    r = r.header(header::SET_COOKIE, c);
                }
                let body = crate::go_json(&v) + "\n";
                // HEAD is answered the same: net/http counts what the handler wrote and appends Content-Length
                // after the handler's (sorted) headers, as axum does for a body of known size, which it then drops
                r.body(crate::go_body(body)).unwrap()
            }
        }
    }
}

// ---------- the routes ----------

type St = (Arc<AuthSvc>, AppState);

fn ip_of(req: &Request) -> String {
    let peer = req.extensions().get::<crate::Peer>().map_or_else(|| "127.0.0.1:0".parse().unwrap(), |p| p.0);
    crate::client_ip(peer, req.headers())
}

/// A body read as Go's MaxBytesReader lets the decoder see it: at most `max + 1` bytes (one more says "too long").
async fn read_upto(body: Body, max: usize) -> Vec<u8> {
    use futures_util::StreamExt;
    let mut s = body.into_data_stream();
    let mut out = vec![];
    while let Some(Ok(chunk)) = s.next().await {
        out.extend_from_slice(&chunk);
        if out.len() > max {
            out.truncate(max + 1);
            break;
        }
    }
    out
}

async fn h_challenge(State((a, _)): State<St>, req: Request) -> Response<Body> {
    a.challenge(&ip_of(&req)).response()
}

async fn h_login(State((a, _)): State<St>, req: Request) -> Response<Body> {
    let ip = ip_of(&req);
    let (parts, body) = req.into_parts();
    // the refusals that come before the body is read do not need it
    if a.cross_site(&parts.headers) {
        return a.login(&parts.headers, &ip, b"").response();
    }
    let b = read_upto(body, LOGIN_MAX_BODY).await;
    a.login(&parts.headers, &ip, &b).response()
}

async fn h_logout(State((a, _)): State<St>, req: Request) -> Response<Body> {
    a.logout(req.headers()).response()
}

async fn h_me(State((a, _)): State<St>, req: Request) -> Response<Body> {
    a.me(req.headers()).response()
}

async fn h_token_create(State((a, _)): State<St>, req: Request) -> Response<Body> {
    let ip = ip_of(&req);
    a.token_create(req.headers(), &ip).response()
}

async fn h_token_revoke(State((a, _)): State<St>, req: Request) -> Response<Body> {
    let keys = a.user(req.headers()).ok().flatten().map(|u| a.accounts.keys(&u.account));
    let mut r = a.token_revoke(req.headers());
    // "Revoke all my tokens" disconnects the OAuth clients too: the account's, whichever of its keys made them
    if let (Reply::Json(v, _), Some(keys), Some(o)) = (&mut r, keys, crate::oauth::get()) {
        v["oauth_revoked"] = json!(keys.iter().map(|k| o.revoke_user(&k.id)).sum::<usize>());
    }
    r.response()
}

/// A method Go's mux has no pattern for here: the catch-all (the static site) answers, as in Go.
fn other(app: &AppState, req: &Request) -> Response<Body> {
    app.site.serve(req.method(), req.uri().path(), req.headers())
}

/// One handler per path, choosing by method itself (an axum method router would add its own `Allow` to the static
/// site's answer, which Go's catch-all does not have).
async fn h_route(State(st): State<St>, req: Request) -> Response<Body> {
    let get = req.method() == Method::GET || req.method() == Method::HEAD;
    let post = req.method() == Method::POST;
    match req.uri().path() {
        "/api/auth/challenge" if get => h_challenge(State(st), req).await,
        "/api/auth/login" if post => h_login(State(st), req).await,
        "/api/auth/logout" if post => h_logout(State(st), req).await,
        "/api/auth/me" if get => h_me(State(st), req).await,
        "/api/auth/token" if post => h_token_create(State(st), req).await,
        "/api/auth/token" if req.method() == Method::DELETE => h_token_revoke(State(st), req).await,
        "/api/auth/email" if get => email_get(&st.0, &st.1, req).await.response(),
        "/api/auth/email" if post => email_post(&st.0, &st.1, req).await.response(),
        "/api/auth/email/confirm" if post => email_confirm(&st.0, &st.1, req).await.response(),
        "/api/auth/account" if req.method() == Method::DELETE => account_delete(&st.0, &st.1, req).await.response(),
        p if p.starts_with("/api/auth/keys") || p.starts_with("/api/auth/link") => match keys::serve(&st.0, &st.1, req).await {
            Ok(r) => r.response(),
            Err(req) => other(&st.1, &req),
        },
        _ => other(&st.1, &req),
    }
}

pub fn routes(app: &AppState) -> Router {
    let svc = Arc::new(AuthSvc::new(app));
    let _ = app.authsvc.set(svc.clone());
    let mut r = Router::new();
    for p in ["/api/auth/challenge", "/api/auth/login", "/api/auth/logout", "/api/auth/me", "/api/auth/token", "/api/auth/email", "/api/auth/email/confirm", "/api/auth/account", "/api/auth/keys", "/api/auth/keys/rename", "/api/auth/keys/remove", "/api/auth/link", "/api/auth/link/open", "/api/auth/link/accept", "/api/auth/link/approve"] {
        r = r.route(p, any(h_route));
    }
    r.with_state((svc, app.clone()))
}

#[cfg(test)]
mod tests;
