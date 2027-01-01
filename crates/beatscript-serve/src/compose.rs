//! The program store as the MCP and the HTTP routes write it (`put`, `stored`, `go_meta`, a recipe's expansion beside
//! it), the error shape they share (`Fail`), the checker in-process (`engine`) and the admin endpoints `/api/admin/*`.
//!
//! The module keeps its old name: it held the model compose service (`POST /api/compose`) until BeatScript dropped LLM
//! compose. Programs come from the seeded generator (`/api/generate`, the wasm) and from an assistant over MCP.

pub mod engine;
pub mod gojson;
pub mod limits;

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, Response};
use axum::routing::any;
use axum::Router;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use self::engine::{Engine, Rep};
use beatscript_serve::accounts::Publisher;
use crate::{ApiError, AppState};
use std::sync::Arc;

/// The render version a URL handed out for a format names (docs/RUST-SERVER.md §5.1: beatscript-serve's Opus has its own,
/// [`crate::service::OPUS_VERSION`]; WAV is [`crate::service::RENDER_VERSION`]).
pub fn render_version(format: &str) -> &'static str {
    if format == "opus" {
        crate::service::OPUS_VERSION
    } else {
        crate::service::RENDER_VERSION
    }
}

// ---------- errors ----------

/// `api.Error` with `details`: `{"error":{"code","message","retry_after","details"}}`.
#[derive(Clone, Debug)]
pub struct Fail {
    pub err: ApiError,
    pub details: Option<Value>,
}

impl From<ApiError> for Fail {
    fn from(err: ApiError) -> Fail {
        Fail { err, details: None }
    }
}

impl Fail {
    pub fn new(status: u16, code: &str, message: impl Into<String>) -> Fail {
        ApiError::new(status, code, message).into()
    }

    /// The error object as encoding/json writes `api.Error`.
    pub fn json(&self) -> Value {
        let mut e = Map::new();
        e.insert("code".into(), json!(self.err.code));
        e.insert("message".into(), json!(self.err.message));
        if self.err.retry_after > 0 {
            e.insert("retry_after".into(), json!(self.err.retry_after));
        }
        if let Some(u) = &self.err.confirm_url {
            e.insert("confirm_url".into(), json!(u));
        }
        if let Some(d) = &self.details {
            e.insert("details".into(), d.clone());
        }
        Value::Object(e)
    }

    /// `api.WriteError` (`no_store`: compose's `writeErr`, which adds Cache-Control first).
    pub fn response(&self, no_store: bool) -> Response<Body> {
        let mut r = Response::builder().status(self.err.status).header(header::CONTENT_TYPE, "application/json; charset=utf-8");
        if no_store {
            r = r.header(header::CACHE_CONTROL, "no-store");
        }
        if self.err.retry_after > 0 {
            r = r.header(header::RETRY_AFTER, self.err.retry_after.to_string());
        }
        go_reason(r.body(crate::go_body(gojson::line(&json!({"error": self.json()})))).unwrap())
    }
}

/// net/http's reason phrases where hyper's differ (413 is "Request Entity Too Large" in Go).
pub fn go_reason(mut r: Response<Body>) -> Response<Body> {
    if r.status().as_u16() == 413 {
        if let Ok(p) = hyper::ext::ReasonPhrase::try_from(&b"Request Entity Too Large"[..]) {
            r.extensions_mut().insert(p);
        }
    }
    r
}

fn fail(status: u16, code: &str, msg: impl Into<String>) -> Fail {
    Fail::new(status, code, msg)
}

// ---------- the stored programs, as compose and MCP read and write them ----------

/// `api.Meta` as encoding/json writes it, then `based_on` (the text's `# from:` lines its save kept, gate::write_program).
pub fn go_meta(m: &Value) -> Value {
    let s = |k: &str| m[k].as_str().unwrap_or("").to_string();
    let mut o = Map::new();
    o.insert("license".into(), json!(s("license")));
    o.insert("visibility".into(), json!(s("visibility")));
    for k in ["name", "composed_by", "forked_from"] {
        if !s(k).is_empty() {
            o.insert(k.into(), json!(s(k)));
        }
    }
    if let Some(c) = m["credits"].as_array().filter(|c| !c.is_empty()) {
        o.insert("credits".into(), Value::Array(c.iter().map(|x| json!(x.as_str().unwrap_or(""))).collect()));
    }
    for k in ["prompt_sha256", "author", "created", "source"] {
        if !s(k).is_empty() {
            o.insert(k.into(), json!(s(k)));
        }
    }
    // a recipe and its stored expansion name each other, and the expansion keeps what it was written out from (roadmap 6680)
    for k in ["expands_to", "expanded_from"] {
        if !s(k).is_empty() {
            o.insert(k.into(), json!(s(k)));
        }
    }
    if let Some(b) = m["based_on"].as_array().filter(|b| !b.is_empty()) {
        o.insert("based_on".into(), Value::Array(b.iter().filter_map(Value::as_str).map(|l| json!(l)).collect()));
    }
    Value::Object(o)
}

/// Store the expansion of the recipe `cid` (its canonical text, its meta, its check report `rep`) beside it (store.rs
/// `put_expansion`): the one path every program write takes (compose::put for the MCP and compose, `PUT /api/programs`, `PUT
/// /api/shares`). Nothing for a program with no references. One stored already (first write wins) is answered at once; else
/// it is written out under the checker's budget and timeout, charged to `owner`, and stored when its rights, its size and the
/// store's room allow. A panic is caught: the recipe stays stored, and the outcome says the expansion is not.
pub fn expansion_beside(app: &crate::App, eng: &Engine, by: &Publisher, owner: &str, cid: &str, canonical: &str, meta: &Value, rep: &Value) -> Option<crate::store::Outcome> {
    let x = rep["expanded_cid"].as_str().filter(|x| *x != cid && crate::store::is_cid(x))?.to_string();
    if let Some(o) = app.store.stored_expansion(&x) {
        return Some(o);
    }
    let (c, t, lic) = (cid.to_string(), canonical.to_string(), meta["license"].as_str().unwrap_or("").to_string());
    let plan = match eng.budgeted(owner, "expand", move || crate::store::plan_expansion(&c, &t, &lic)) {
        Ok(Some(p)) => p,
        Ok(None) => return None,
        Err(e) => return Some(crate::store::Outcome::skipped(&x, format!("it was not written out: {}", e.message))),
    };
    let cap = (app.cfg.flag_num("store-max-mb", 256).max(0) as u64) << 20;
    let room = cap.saturating_sub(app.store.bytes());
    let put = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| app.store.put_expansion(by, plan, cid, meta, app.cfg.max_program_bytes, Some(room))));
    Some(match put {
        Ok(Ok(o)) => o,
        Ok(Err(e)) => {
            eprintln!("beatscript-serve: the expansion of {cid} was not stored: {e}");
            crate::store::Outcome::skipped(&x, format!("it could not be stored: {e}"))
        }
        Err(_) => {
            eprintln!("beatscript-serve: storing the expansion of {cid} panicked");
            crate::store::Outcome::skipped(&x, "it could not be stored")
        }
    })
}

/// A stored program's answer (`{cid, text, meta}`) with what became of its expansion: `expanded_cid` and `expansion_license` when
/// it is stored (the licence is its first sharer's when it was stored already), `expanded_cid` and `expansion_note` (why) when not.
pub fn with_expansion(mut prog: Value, o: Option<&crate::store::Outcome>) -> Value {
    if let Some(o) = o {
        prog["expanded_cid"] = json!(o.cid);
        if o.stored {
            prog["expansion_license"] = json!(o.license);
        } else if let Some(w) = &o.why {
            prog["expansion_note"] = json!(format!("its expansion is not stored: {w}"));
        }
    }
    prog
}

/// [`expansion_beside`] for a program [`put`] stored.
fn beside(app: &crate::App, eng: &Engine, by: &Publisher, owner: &str, prog: Value, rep: &Value) -> Value {
    let (Some(cid), Some(text)) = (prog["cid"].as_str().map(str::to_string), prog["text"].as_str().map(str::to_string)) else { return prog };
    let o = expansion_beside(app, eng, by, owner, &cid, &text, &prog["meta"], rep);
    with_expansion(prog, o.as_ref())
}

/// A program the site has: (canonical text, meta, "store"). Examples first, as `Server.Get`.
pub fn stored(app: &crate::App, cid: &str) -> Option<(String, Value)> {
    if !crate::store::is_cid(cid) {
        return None;
    }
    if let Some(e) = app.examples.list.iter().find(|e| e.cid == cid) {
        let p = app.store.get(cid)?;
        return Some((p.text, app.examples.meta(e)));
    }
    let b = std::fs::read(app.cfg.programs.join(format!("{cid}.json"))).ok();
    if let Some(b) = b {
        let v: Value = serde_json::from_slice(&b).ok()?;
        let text = v["text"].as_str()?;
        if v["cid"].as_str() != Some(cid) || text.is_empty() || djlive::compile::program_cid(text) != cid {
            return None;
        }
        return Some((text.to_string(), v["meta"].clone()));
    }
    // a program held in memory (read-only store)
    app.store.get(cid).map(|p| (p.text, json!({"license": "CC0-1.0", "visibility": "public", "source": "put"})))
}

/// `headerName`: `#! name: X` of the text as submitted.
pub(crate) fn header_name(text: &str) -> String {
    for l in text.split('\n') {
        if let Some(rest) = l.trim().strip_prefix("#!") {
            if let Some(v) = rest.trim().strip_prefix("name:") {
                return clean_name(v);
            }
        }
    }
    String::new()
}

/// A program's name as it is kept and shown: trimmed, at most 80 bytes, no control characters.
pub(crate) fn clean_name(v: &str) -> String {
    let v = v.trim();
    let v = if v.len() > 80 { &v[..v.floor_char_boundary(80)] } else { v };
    v.chars().filter(|c| (*c as u32) >= 0x20 && *c != '\u{7f}').collect()
}

/// `programStore.Put`: checks `text`, refuses what the store refuses, stores the canonical text under its CID with
/// `meta` and the text's `# from:` lines as `meta.based_on` (first meta wins: an existing program is returned as it is).
/// Answers `{cid, text, meta}` and the report.
pub fn put(app: &crate::App, eng: &Engine, by: &Publisher, owner: &str, text: &str, meta: Value) -> Result<(Value, Value), Fail> {
    let max = app.cfg.max_program_bytes;
    if text.len() > max {
        return Err(fail(413, "too_large", format!("program is {} bytes; the limit is {max}", text.len())));
    }
    if text.trim().is_empty() {
        return Err(fail(400, "bad_request", "program text is empty"));
    }
    if crate::store::declares_not_public(text) {
        return Err(fail(422, "restricted", "a program that says it is not public (`#! visibility:`) is not stored on this site"));
    }
    let rep = eng.check(owner, text)?;
    let r = Rep(&rep);
    if !r.ok() {
        let first = r.diagnostics().iter().find(|d| d["severity"] == "error").map(|d| format!("{}:{} {}", d["line"], d["col"], d["message"].as_str().unwrap_or(""))).unwrap_or_else(|| "see the diagnostics".into());
        return Err(Fail { err: ApiError::new(422, "bad_request", format!("the program has {} error(s): {first}", r.errors())), details: Some(json!({"check": rep})) });
    }
    if r.restricted() || r.uses_assets() {
        return Err(fail(422, "restricted", "programs that use restricted sounds, sample/loop assets or other material from outside the program are not stored on this site"));
    }
    let cid = r.cid().to_string();
    let canonical = r.canonical().to_string();
    if !crate::store::is_cid(&cid) || djlive::compile::program_cid(&canonical) != cid {
        return Err(fail(500, "internal", "the checker answered no usable CID"));
    }
    let path = app.cfg.programs.join(format!("{cid}.json"));
    if let Ok(b) = std::fs::read(&path) {
        if let Ok(v) = serde_json::from_slice::<Value>(&b) {
            if v["cid"].as_str() == Some(&cid) && v["text"].as_str() == Some(&canonical) {
                // (a recipe stored before its expansion was kept gets it now)
                let prog = beside(app, eng, by, owner, json!({"cid": cid, "text": canonical, "meta": go_meta(&v["meta"])}), &rep);
                return Ok((prog, rep));
            }
        }
    }
    let mut meta = meta;
    let set_default = |m: &mut Value, k: &str, v: String| {
        if m[k].as_str().unwrap_or("").is_empty() {
            m[k] = json!(v);
        }
    };
    set_default(&mut meta, "license", "CC0-1.0".into());
    set_default(&mut meta, "visibility", "public".into());
    set_default(&mut meta, "created", gojson::rfc3339(gojson::now().0));
    set_default(&mut meta, "source", "put".into());
    set_default(&mut meta, "name", header_name(text));
    // the storage gate: only Creative Commons, public, sample-free programs are stored. It reads the text as sent, so what it
    // admits carries the text's `# from:` lines (the canonical text has no comments): kept as meta.based_on
    let adm = beatscript_serve::gate::admit(text, meta["license"].as_str().unwrap_or(""), meta["visibility"].as_str().unwrap_or("")).map_err(|r| fail(r.status, r.code, r.message))?;
    if adm.cid() != cid {
        return Err(fail(500, "internal", "the checker answered no usable CID"));
    }
    meta["license"] = json!(adm.license());
    meta["visibility"] = json!("public");
    // the text is the only source of based_on (as gate::write_program has it): a caller's own never reaches the answer
    if let Some(o) = meta.as_object_mut() {
        o.remove("based_on");
    }
    if !adm.based_on().is_empty() {
        meta["based_on"] = json!(adm.based_on());
    }
    // its expansion, when it has references, is stored first, and the recipe names it (`expands_to`) only once it is stored
    let x = expansion_beside(app, eng, by, owner, &cid, &canonical, &go_meta(&meta), &rep);
    if let Some(o) = x.as_ref().filter(|o| o.stored) {
        meta["expands_to"] = json!(o.cid);
    }
    let prog = json!({"cid": cid, "text": canonical, "meta": go_meta(&meta)});
    if app.cfg.programs_readonly {
        let _ = app.store.put_canonical(by, &cid, &canonical);
        return Ok((with_expansion(prog, x.as_ref()), rep));
    }
    match beatscript_serve::gate::write_program(by, &app.cfg.programs, &adm, prog["meta"].clone(), gojson::to_string) {
        Ok(Some(_)) => Ok((with_expansion(prog, x.as_ref()), rep)),
        Ok(None) => match stored(app, &cid) {
            Some((t, m)) => Ok((with_expansion(json!({"cid": cid, "text": t, "meta": go_meta(&m)}), x.as_ref()), rep)),
            None => Err(fail(500, "internal", "the program could not be stored")),
        },
        Err(e) => match beatscript_serve::gate::refusal_in(&e) {
            Some(r) => Err(fail(r.status, r.code, r.message.clone())),
            None => Err(fail(500, "internal", "the program could not be stored")),
        },
    }
}

// ---------- HTTP ----------

/// `isJSON`: `mime.ParseMediaType(Content-Type)` is `application/json`.
pub fn is_json(h: &HeaderMap) -> bool {
    let Some(ct) = h.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()) else { return false };
    let mut parts = ct.split(';');
    let mt = parts.next().unwrap_or("").trim().to_ascii_lowercase();
    if mt != "application/json" {
        return false;
    }
    let tok = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_graphic() && !b"()<>@,;:\\\"/[]?=".contains(&c));
    for p in parts {
        let p = p.trim();
        if p.is_empty() {
            continue;
        }
        let Some((k, v)) = p.split_once('=') else { return false };
        let v = v.trim();
        if !tok(k.trim()) || !(tok(v) || (v.len() >= 2 && v.starts_with('"') && v.ends_with('"'))) {
            return false;
        }
    }
    true
}

fn json_ok(v: &Value) -> Response<Body> {
    Response::builder()
        .header(header::CONTENT_TYPE, "application/json; charset=utf-8")
        .header(header::CACHE_CONTROL, "no-store")
        .body(crate::go_body(gojson::line(v)))
        .unwrap()
}

/// Read the body, at most `limit + 1` bytes.
async fn read_body(body: Body, limit: usize) -> Vec<u8> {
    use http_body_util_lite::collect_limited;
    collect_limited(body, limit + 1).await
}

mod http_body_util_lite {
    use axum::body::Body;
    use futures_util::StreamExt;

    pub async fn collect_limited(body: Body, max: usize) -> Vec<u8> {
        let mut out = Vec::new();
        let mut s = body.into_data_stream();
        while let Some(c) = s.next().await {
            let Ok(c) = c else { break };
            out.extend_from_slice(&c);
            if out.len() >= max {
                out.truncate(max);
                break;
            }
        }
        out
    }
}

pub fn auth_help(public: &str) -> String {
    format!("sign in at {public} (wallet or browser key), press \"MCP token\", and send it as `Authorization: Bearer btw_…`")
}

async fn handle_admin(State(st): State<Arc<Http>>, req: Request) -> Response<Body> {
    if st.admin_token.is_empty() {
        return fail(503, "not_configured", "the admin endpoints are closed: BEATSCRIPT_ADMIN_TOKEN is not set").response(true);
    }
    let authz = req.headers().get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).unwrap_or("");
    let tok = authz.strip_prefix("Bearer ").unwrap_or(authz).trim();
    let want = Sha256::digest(st.admin_token.as_bytes());
    let got = Sha256::digest(tok.as_bytes());
    if !authz.starts_with("Bearer ") || tok.is_empty() || !bool::from(subtle::ConstantTimeEq::ct_eq(got.as_slice(), want.as_slice())) {
        let mut r = fail(401, "auth_required", "admin token required").response(true);
        r.headers_mut().insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer realm=\"btw admin\""));
        return r;
    }
    let path = req.uri().path().to_string();
    let method = req.method().clone();
    match path.strip_suffix('/').unwrap_or(&path) {
        "/api/admin/beta" => {
            let b = crate::beta::get(&st.app);
            let q = req.uri().query().unwrap_or("").to_string();
            let qv = |k: &str| q.split('&').find_map(|p| p.strip_prefix(&format!("{k}="))).unwrap_or("").to_string();
            if method == Method::GET || method == Method::HEAD {
                if qv("format") == "csv" {
                    return Response::builder().header(header::CONTENT_TYPE, "text/csv; charset=utf-8").header(header::CACHE_CONTROL, "no-store").body(Body::from(b.csv(&qv("status")))).unwrap();
                }
                return match b.act("list", "", &qv("status")) { Ok(v) => json_ok(&v), Err(e) => fail(e.status, &e.code, e.message).response(true) };
            }
            if method != Method::POST {
                let mut r = fail(405, "bad_request", "use GET or POST").response(true);
                r.headers_mut().insert(header::ALLOW, HeaderValue::from_static("GET, HEAD, POST"));
                return r;
            }
            let body = read_body(req.into_body(), 2048).await;
            let v: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
            match b.act(v["action"].as_str().unwrap_or(""), v["email"].as_str().unwrap_or(""), "") {
                Ok(v) => json_ok(&v),
                Err(e) => fail(e.status, &e.code, e.message).response(true),
            }
        }
        "/api/admin/feedback" => {
            let f = crate::feedback::get(&st.app);
            let q = req.uri().query().unwrap_or("").to_string();
            if method == Method::GET || method == Method::HEAD {
                let mut a = serde_json::Map::new();
                for p in q.split('&').filter(|p| !p.is_empty()) {
                    if let Some((k, v)) = p.split_once('=') {
                        a.insert(k.to_string(), Value::String(v.to_string()));
                    }
                }
                let act = if a.get("id").is_some() { "get" } else { "list" };
                return match f.act(act, &Value::Object(a)) { Ok(v) => json_ok(&v), Err(e) => fail(e.status, &e.code, e.message).response(true) };
            }
            if method != Method::POST {
                let mut r = fail(405, "bad_request", "use GET or POST").response(true);
                r.headers_mut().insert(header::ALLOW, HeaderValue::from_static("GET, HEAD, POST"));
                return r;
            }
            let body = read_body(req.into_body(), 4096).await;
            let v: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
            match f.act(v["action"].as_str().unwrap_or(""), &v) {
                Ok(v) => json_ok(&v),
                Err(e) => fail(e.status, &e.code, e.message).response(true),
            }
        }
        _ => fail(404, "not_found", "no such admin endpoint").response(true),
    }
}

/// `/api/admin` (no slash): ServeMux's redirect to the subtree, as `http.Redirect` writes it.
async fn admin_redirect(req: Request) -> Response<Body> {
    let loc = match req.uri().query() {
        Some(q) => format!("/api/admin/?{q}"),
        None => "/api/admin/".to_string(),
    };
    let m = req.method();
    let mut r = Response::builder().status(307);
    if m == Method::GET || m == Method::HEAD {
        r = r.header(header::CONTENT_TYPE, "text/html; charset=utf-8");
    }
    r = r.header(header::LOCATION, &loc);
    let body = match *m {
        Method::GET => Body::from(format!("<a href=\"{}\">Temporary Redirect</a>.\n\n", crate::site::html_escape(&loc))),
        Method::HEAD => crate::content::nothing(),
        _ => Body::empty(),
    };
    r.body(body).unwrap()
}

struct Http {
    app: AppState,
    admin_token: String,
}

/// The admin endpoints (`BEATSCRIPT_ADMIN_TOKEN` from the env only): the Android beta list and the feedback inbox.
pub fn routes(app: &AppState) -> Router {
    let st = Arc::new(Http { app: app.clone(), admin_token: beatscript_serve::env_var("ADMIN_TOKEN").unwrap_or_default().trim().to_string() });
    Router::new()
        .route("/api/admin", any(admin_redirect))
        .route("/api/admin/", any(handle_admin))
        .route("/api/admin/{*rest}", any(handle_admin))
        .with_state(st)
}
