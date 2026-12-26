//! User feedback: a bug report, a request or anything else, sent from the web page, the Android app or an assistant
//! over MCP, and read by the site's owner.
//!
//! **Signing is optional.** A submission is *signed* when a key stands behind it, and the key id is stored:
//!
//! | `proof` | what it means | how |
//! |---|---|---|
//! | `signature` | the submitter's own key signed this exact text | the page (browser Ed25519 key or wallet) sends `sig {type, address, signature, ts}` over [`message`]; the server verifies it against the address (the same keys, and the same check, as sign-in). A signature that does not verify is refused, never quietly downgraded. |
//! | `session` | the submitter is signed in, but nothing signed this text | the request carries a session cookie, an account token, an OAuth connection or a paired phone's request signature, so the server knows the account. The server never signs for anyone; this is its say-so about who was authenticated. |
//! | `none` | no identity | stored unsigned (`signed: false`, no key id). |
//!
//! `signed` is true for the first two; `key_id` is the account's id (`ed25519:<hex>` or `eip155:0x…`).
//!
//! Storage is private and apart from every public store: one JSON file per submission in `<data>/feedback/` (dir 0700,
//! files 0600), never in `programs/`, never CC0, never served except to the owner. Kept 365 days, then erased (or
//! earlier on the owner's request). No IP address, user agent or cookie is stored. The submitter's address is hashed
//! with a salt that exists only in memory and is used only for the rate limit, so the hash is neither stored nor
//! stable across a restart.
//!
//! Limits: a signed submitter 10 an hour per key id; an unsigned one 3 an hour per hashed address and 100 a day in all;
//! every submitter 30 an hour per hashed address.
//!
//! Owner access: `GET|POST /api/admin/feedback` (the admin token, in compose.rs) and the `feedback_inbox` MCP tool
//! (`-feedback-owners uid,uid`, else `-beta-owners`). Submit: `POST /api/feedback` and the `feedback` MCP tool.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{header, Method, Response};
use axum::routing::any;
use axum::Router;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::mcp::limiter::Limiter;
use crate::{ApiError, AppState};

pub const KINDS: [&str; 3] = ["bug", "request", "other"];
pub const STATUSES: [&str; 4] = ["new", "triaged", "done", "wontfix"];
pub const CLIENTS: [&str; 4] = ["web", "android", "mcp", "other"];
pub const MAX_TEXT: usize = 4000;
const MAX_BODY: usize = 16 * 1024;
const MAX_ROWS: usize = 5000;
/// A signature's `ts` may be this far from the server's clock (seconds).
const SKEW: i64 = 600;
/// Submissions are erased after this many days.
pub const RETAIN_DAYS: i64 = 365;

pub struct Feedback {
    dir: PathBuf,
    owners: Vec<String>,
    /// In memory only: makes the address hash useless outside this process (and after a restart).
    salt: [u8; 32],
    write: Mutex<()>,
    seen: Mutex<HashMap<String, i64>>,
    signed_key: Limiter,
    unsigned_ip: Limiter,
    unsigned_all: Limiter,
    any_ip: Limiter,
}

/// What the submitter sent. `sig` is present only when the client signed.
#[derive(Clone, Debug, Default)]
pub struct Input {
    pub kind: String,
    pub text: String,
    pub cid: Option<String>,
    pub page: Option<String>,
    pub app_version: Option<String>,
    pub client: Option<String>,
    pub sig: Option<Sig>,
}

#[derive(Clone, Debug)]
pub struct Sig {
    pub typ: String,
    pub address: String,
    pub signature: String,
    pub ts: i64,
}

/// Who the request authenticated as, apart from any signature: the account uid, if the credentials were good.
pub type Session = Option<String>;

/// The text a client signs (and the server rebuilds from the fields it received): plain ASCII, five lines.
pub fn message(kind: &str, cid: Option<&str>, ts: i64, text: &str) -> String {
    format!("beatscript feedback v1\nkind: {kind}\ncid: {}\nts: {ts}\ntext-sha256: {}", cid.unwrap_or("-"), hex::encode(Sha256::digest(text.as_bytes())))
}

pub fn unix_now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

pub fn rfc3339(s: i64) -> String {
    let (days, rem) = (s.div_euclid(86400), s.rem_euclid(86400));
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

/// The text with controls dropped (a newline and a tab kept), trimmed; None when it is empty or over `max` characters.
fn clean_text(raw: &str, max: usize) -> Option<String> {
    let s: String = raw.replace("\r\n", "\n").chars().filter(|c| !c.is_control() || *c == '\n' || *c == '\t').collect();
    let s = s.trim().to_string();
    (!s.is_empty() && s.chars().count() <= max).then_some(s)
}

fn clean_line(raw: &str, max: usize) -> Option<String> {
    let s: String = raw.chars().filter(|c| !c.is_control()).collect();
    let s = s.trim().to_string();
    (!s.is_empty() && s.chars().count() <= max).then_some(s)
}

fn bad(m: impl Into<String>) -> ApiError {
    ApiError::new(400, "bad_request", m)
}

fn limited(s: u64, what: &str) -> ApiError {
    ApiError::new(429, "rate_limited", format!("too many {what}; try again in {s}s")).retry(s)
}

impl Feedback {
    pub fn new(dir: PathBuf, owners: &str) -> Feedback {
        Feedback::with_limits(dir, owners, (10, 3, 100, 30))
    }

    /// `(signed per key an hour, unsigned per address an hour, unsigned in all a day, any per address an hour)`.
    pub fn with_limits(dir: PathBuf, owners: &str, l: (usize, usize, usize, usize)) -> Feedback {
        let mut salt = [0u8; 32];
        getrandom::fill(&mut salt).expect("random salt");
        let hour = Duration::from_secs(3600);
        let f = Feedback {
            dir,
            owners: owners.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
            salt,
            write: Mutex::new(()),
            seen: Mutex::new(HashMap::new()),
            signed_key: Limiter::new(l.0, hour),
            unsigned_ip: Limiter::new(l.1, hour),
            unsigned_all: Limiter::new(l.2, Duration::from_secs(86400)),
            any_ip: Limiter::new(l.3, hour),
        };
        let _ = f.purge_older(RETAIN_DAYS);
        f
    }

    pub fn dir(&self) -> &std::path::Path {
        &self.dir
    }

    pub fn is_owner(&self, uid: &str) -> bool {
        !uid.is_empty() && self.owners.iter().any(|o| o == uid)
    }

    pub fn has_owners(&self) -> bool {
        !self.owners.is_empty()
    }

    /// A salted hash of the client's address, for the rate limit only.
    fn ip_key(&self, ip: &str) -> String {
        let mut h = Sha256::new();
        h.update(self.salt);
        h.update(ip.as_bytes());
        hex::encode(&h.finalize()[..8])
    }

    /// Who stands behind a submission: `(proof, key_id)`.
    fn identity(&self, inp: &Input, session: &Session, now: i64) -> Result<(&'static str, Option<String>), ApiError> {
        if let Some(s) = &inp.sig {
            let u = crate::authsvc::sig::identity(&s.typ, &s.address).map_err(|e| ApiError::new(400, "bad_signature", e))?;
            if (s.ts - now).abs() > SKEW {
                return Err(ApiError::new(400, "bad_signature", "the signature's time is too far from the server's clock"));
            }
            let msg = message(&inp.kind, inp.cid.as_deref(), s.ts, &inp.text);
            if !crate::authsvc::sig::verify_personal(msg.as_bytes(), &u.kind, &u.address, &s.signature) {
                return Err(ApiError::new(401, "bad_signature", "the signature does not match the submission: it was signed over different text, or by a different key"));
            }
            let mut seen = self.seen.lock().unwrap();
            seen.retain(|_, at| (now - *at).abs() <= 2 * SKEW);
            let sh = hex::encode(Sha256::digest(s.signature.as_bytes()));
            if seen.contains_key(&sh) {
                return Err(ApiError::new(409, "replay", "this signed submission was already received"));
            }
            seen.insert(sh, now);
            return Ok(("signature", Some(u.id)));
        }
        Ok(match session {
            Some(uid) => ("session", Some(uid.clone())),
            None => ("none", None),
        })
    }

    /// Store one submission. `ip` is what `client_ip` gives; it is hashed for the limiter and never kept.
    pub fn submit(&self, inp: Input, session: &Session, ip: &str) -> Result<Value, ApiError> {
        let ipk = self.ip_key(ip);
        self.any_ip.allow(&ipk).map_err(|s| limited(s, "submissions from your address"))?;
        let kind = inp.kind.trim().to_ascii_lowercase();
        if !KINDS.contains(&kind.as_str()) {
            return Err(bad("kind is bug, request or other"));
        }
        let text = clean_text(&inp.text, MAX_TEXT).ok_or_else(|| bad(format!("text is 1 to {MAX_TEXT} characters")))?;
        let cid = match inp.cid.as_deref().filter(|c| !c.is_empty()) {
            None => None,
            Some(c) if crate::mcp::tools::is_cid(c) => Some(c.to_string()),
            Some(_) => return Err(bad("cid is not a program CID")),
        };
        let page = match inp.page.as_deref().filter(|c| !c.is_empty()) {
            None => None,
            Some(p) => Some(clean_line(p, 200).ok_or_else(|| bad("page is one line of at most 200 characters"))?),
        };
        let app_version = match inp.app_version.as_deref().filter(|c| !c.is_empty()) {
            None => None,
            Some(p) => Some(clean_line(p, 40).ok_or_else(|| bad("app_version is one line of at most 40 characters"))?),
        };
        let client = match inp.client.as_deref().filter(|c| !c.is_empty()) {
            None => "other".to_string(),
            Some(c) if CLIENTS.contains(&c) => c.to_string(),
            Some(_) => return Err(bad("client is web, android, mcp or other")),
        };
        let now = unix_now();
        // the signature is checked against the fields as cleaned, which is what the client signed
        let canon = Input { kind: kind.clone(), text: text.clone(), cid: cid.clone(), ..inp };
        let (proof, key_id) = self.identity(&canon, session, now)?;
        match &key_id {
            Some(k) => self.signed_key.allow(k).map_err(|s| limited(s, "submissions from this key"))?,
            None => {
                self.unsigned_ip.allow(&ipk).map_err(|s| limited(s, "unsigned submissions from your address (sign in to send more)"))?;
                self.unsigned_all.allow("all").map_err(|s| limited(s, "unsigned submissions today (sign in to send)"))?;
            }
        }
        let _g = self.write.lock().unwrap();
        if self.count() >= MAX_ROWS {
            return Err(ApiError::new(503, "full", "the feedback inbox is full for now; try again later"));
        }
        let mut rb = [0u8; 4];
        getrandom::fill(&mut rb).map_err(|e| ApiError::internal(e.to_string()))?;
        let id = format!("fb_{now}_{}", hex::encode(rb));
        let mut rec = json!({"id": id, "received": rfc3339(now), "kind": kind, "text": text, "client": client, "signed": key_id.is_some(), "proof": proof, "status": "new"});
        if let Some(k) = &key_id {
            rec["key_id"] = json!(k);
        }
        for (k, v) in [("cid", cid), ("page", page), ("app_version", app_version)] {
            if let Some(v) = v {
                rec[k] = json!(v);
            }
        }
        self.save(&rec).map_err(ApiError::internal)?;
        Ok(json!({"ok": true, "id": id, "signed": key_id.is_some(), "proof": proof, "key_id": key_id, "received": rfc3339(now),
            "message": if key_id.is_some() { "Thanks, your feedback was received and is signed with your key." } else { "Thanks, your feedback was received. It is unsigned: a signed-in one carries its sender's key." }}))
    }

    fn path(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.json"))
    }

    fn id_ok(id: &str) -> bool {
        id.starts_with("fb_") && id.len() <= 40 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    }

    fn save(&self, rec: &Value) -> Result<(), String> {
        use std::io::Write;
        use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&self.dir).map_err(|e| e.to_string())?;
        let id = rec["id"].as_str().unwrap_or("");
        let p = self.path(id);
        let tmp = p.with_extension("tmp");
        {
            let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp).map_err(|e| e.to_string())?;
            f.write_all(serde_json::to_string_pretty(rec).unwrap().as_bytes()).map_err(|e| e.to_string())?;
            f.sync_all().map_err(|e| e.to_string())?;
        }
        std::fs::rename(&tmp, &p).map_err(|e| e.to_string())
    }

    fn ids(&self) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(&self.dir)
            .map(|d| d.filter_map(|e| e.ok()).filter_map(|e| e.file_name().to_str().and_then(|n| n.strip_suffix(".json")).map(str::to_string)).filter(|n| Self::id_ok(n)).collect())
            .unwrap_or_default();
        v.sort();
        v
    }

    fn count(&self) -> usize {
        self.ids().len()
    }

    fn load(&self, id: &str) -> Option<Value> {
        serde_json::from_slice(&std::fs::read(self.path(id)).ok()?).ok()
    }

    /// Erase what is older than `days`; how many.
    pub fn purge_older(&self, days: i64) -> usize {
        let cutoff = unix_now() - days * 86400;
        let mut n = 0;
        for id in self.ids() {
            let at = id.split('_').nth(1).and_then(|s| s.parse::<i64>().ok()).unwrap_or(i64::MAX);
            if at < cutoff && std::fs::remove_file(self.path(&id)).is_ok() {
                n += 1;
            }
        }
        n
    }

    /// The owner's one entry point, shared by the admin endpoint and the MCP tool: `list` (filters `status`, `signed`
    /// "true"/"false", `kind`, `since` an id (newer than it), `limit`), `get`, `status`, `delete`, `purge` (`days`).
    pub fn act(&self, action: &str, a: &Value) -> Result<Value, ApiError> {
        let s = |k: &str| a[k].as_str().unwrap_or("").to_string();
        match action {
            "" | "list" => {
                let (status, kind, since) = (s("status"), s("kind"), s("since"));
                let signed = match a["signed"].as_str().unwrap_or("").to_string().as_str() {
                    "true" => Some(true),
                    "false" => Some(false),
                    _ => a["signed"].as_bool(),
                };
                let limit = a["limit"].as_u64().or_else(|| a["limit"].as_str().and_then(|x| x.parse().ok())).unwrap_or(50).clamp(1, 500) as usize;
                let all: Vec<Value> = self.ids().iter().filter_map(|i| self.load(i)).collect();
                let tally = |f: &dyn Fn(&Value) -> bool| all.iter().filter(|r| f(r)).count();
                let counts = json!({"total": all.len(), "new": tally(&|r| r["status"] == "new"), "signed": tally(&|r| r["signed"] == true), "unsigned": tally(&|r| r["signed"] == false)});
                let mut rows: Vec<Value> = all
                    .into_iter()
                    .filter(|r| (status.is_empty() || r["status"] == status.as_str()) && (kind.is_empty() || r["kind"] == kind.as_str()) && signed.is_none_or(|x| r["signed"] == x) && (since.is_empty() || r["id"].as_str().unwrap_or("") > since.as_str()))
                    .collect();
                rows.reverse();
                rows.truncate(limit);
                Ok(json!({"feedback": rows, "count": rows.len(), "counts": counts}))
            }
            "get" => {
                let id = s("id");
                if !Self::id_ok(&id) {
                    return Err(bad("give the id"));
                }
                self.load(&id).ok_or_else(|| ApiError::new(404, "not_found", "no such feedback"))
            }
            "status" => {
                let (id, st) = (s("id"), s("status"));
                if !Self::id_ok(&id) || !STATUSES.contains(&st.as_str()) {
                    return Err(bad("give the id and a status: new, triaged, done or wontfix"));
                }
                let _g = self.write.lock().unwrap();
                let mut r = self.load(&id).ok_or_else(|| ApiError::new(404, "not_found", "no such feedback"))?;
                r["status"] = json!(st);
                self.save(&r).map_err(ApiError::internal)?;
                Ok(json!({"id": id, "status": st}))
            }
            "delete" => {
                let id = s("id");
                if !Self::id_ok(&id) {
                    return Err(bad("give the id"));
                }
                std::fs::remove_file(self.path(&id)).map_err(|_| ApiError::new(404, "not_found", "no such feedback"))?;
                Ok(json!({"id": id, "deleted": true}))
            }
            "purge" => {
                let days = a["days"].as_i64().or_else(|| a["days"].as_str().and_then(|x| x.parse().ok())).unwrap_or(RETAIN_DAYS).max(0);
                Ok(json!({"purged": self.purge_older(days), "older_than_days": days}))
            }
            _ => Err(bad("action is list, get, status, delete or purge")),
        }
    }
}

/// The one instance, made on first use from the flags.
pub fn get(app: &AppState) -> Arc<Feedback> {
    app.feedback
        .get_or_init(|| {
            let owners = app.cfg.flag("feedback-owners", &app.cfg.flag("beta-owners", ""));
            Arc::new(Feedback::new(app.cfg.data_dir().join("feedback"), &owners))
        })
        .clone()
}

// ---------- routes ----------

fn resp(status: u16, v: Value) -> Response<Body> {
    Response::builder().status(status).header(header::CONTENT_TYPE, "application/json; charset=utf-8").header(header::CACHE_CONTROL, "no-store").body(Body::from(v.to_string() + "\n")).unwrap()
}

fn err(e: ApiError) -> Response<Body> {
    let mut r = resp(e.status, json!({"error": {"code": e.code, "message": e.message}}));
    if e.retry_after > 0 {
        r.headers_mut().insert(header::RETRY_AFTER, e.retry_after.to_string().parse().unwrap());
    }
    r
}

/// The submission as a JSON object: `{kind, text, cid?, page?, app_version?, client?, sig?: {type, address, signature, ts}}`.
pub fn input_from(v: &Value) -> Result<Input, ApiError> {
    let Some(o) = v.as_object() else { return Err(bad("the body must be a JSON object")) };
    for k in o.keys() {
        if !["kind", "text", "cid", "page", "app_version", "client", "sig"].contains(&k.as_str()) {
            return Err(bad(format!("unknown field {k:?} (allowed: kind, text, cid, page, app_version, client, sig)")));
        }
    }
    let st = |k: &str| match o.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(bad(format!("{k} must be a string"))),
    };
    let sig = match o.get("sig") {
        None | Some(Value::Null) => None,
        Some(Value::Object(s)) => {
            let g = |k: &str| s.get(k).and_then(Value::as_str).map(str::to_string).ok_or_else(|| bad(format!("sig.{k} must be a string")));
            let ts = s.get("ts").and_then(Value::as_i64).ok_or_else(|| bad("sig.ts must be a whole number of unix seconds"))?;
            Some(Sig { typ: g("type")?, address: g("address")?, signature: g("signature")?, ts })
        }
        Some(_) => return Err(bad("sig must be an object {type, address, signature, ts}")),
    };
    Ok(Input { kind: st("kind")?.unwrap_or_default(), text: st("text")?.unwrap_or_default(), cid: st("cid")?, page: st("page")?, app_version: st("app_version")?, client: st("client")?, sig })
}

async fn handle(State(app): State<AppState>, req: Request) -> Response<Body> {
    let path = req.uri().path().to_string();
    if req.method() != Method::POST {
        return app.site.serve(req.method(), &path, req.headers());
    }
    let fb = get(&app);
    let h = req.headers().clone();
    let peer = req.extensions().get::<crate::Peer>().map_or_else(|| "127.0.0.1:0".parse().unwrap(), |p| p.0);
    let ip = crate::client_ip(peer, &h);
    // a browser page of another site cannot post here (as for playlists): the page and the apps only
    if let Some(a) = app.authsvc.get() {
        let hv = |n: header::HeaderName| h.get(n).and_then(|v| v.to_str().ok());
        if beatscript_serve::playlists::auth::cross_site(hv(header::ORIGIN), h.get("sec-fetch-site").and_then(|v| v.to_str().ok()), hv(header::HOST), a.verify.hosts()) {
            return err(ApiError::new(403, "cross_site", "this request came from another site; feedback is only for this site's own page and the apps"));
        }
    }
    let ct = h.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").to_ascii_lowercase();
    if !ct.starts_with("application/json") {
        return err(ApiError::new(415, "bad_request", "send the body as Content-Type: application/json"));
    }
    let body = match axum::body::to_bytes(req.into_body(), MAX_BODY).await {
        Ok(b) => b,
        Err(_) => return err(ApiError::new(413, "too_large", format!("request body is over {MAX_BODY} bytes"))),
    };
    let inp = match serde_json::from_slice::<Value>(&body).map_err(|_| bad("the body must be JSON")).and_then(|v| input_from(&v)) {
        Ok(i) => i,
        Err(e) => return err(e),
    };
    // a good credential is a session; a bad one is refused (it is not "anonymous")
    // the cookie, a bearer token or a paired phone's signed request (it covers the body); none is anonymous, a bad one is refused
    let session = match app.authsvc.get() {
        None => None,
        Some(a) => {
            let cookie = beatscript_serve::playlists::auth::cookie_value(h.get_all("cookie").iter().filter_map(|v| v.to_str().ok()), "btw_session");
            let authz = h.get("authorization").and_then(|v| v.to_str().ok());
            match a.verify.caller(cookie, authz, "POST", "/api/feedback", &body) {
                Ok(c) => c.map(|c| c.uid),
                Err(e) => return err(ApiError::new(e.status, e.code, e.message)),
            }
        }
    };
    match fb.submit(inp, &session, &ip) {
        Ok(v) => resp(201, v),
        Err(e) => err(e),
    }
}

pub fn routes(app: &AppState) -> Router {
    let _ = get(app);
    Router::new().route("/api/feedback", any(handle)).with_state(app.clone())
}

#[cfg(test)]
mod tests;
