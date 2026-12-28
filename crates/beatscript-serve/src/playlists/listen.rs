//! Drafts and marks: the listening prototyper's library on the account (docs/MARKS.md is the contract; the phone's
//! own store is beatscript-app `listen/ListenStore.kt`, the page's `site/web/js/library-model.js`).
//!
//! ```text
//! GET    /api/marks[?cid=]      {account, marks, cursor}
//! POST   /api/marks             {marks:[…]}  -> {stored, marks, skipped, cursor}
//! DELETE /api/marks/{id}        -> {deleted, cursor}
//! GET    /api/drafts            {account, drafts, cursor}
//! POST   /api/drafts            {drafts:[…]} -> {stored, drafts, skipped, cursor}
//! DELETE /api/drafts/{id}       -> {deleted, cursor}
//! POST   /api/marks/sync        push and pull since a cursor
//! ```
//!
//! The same account, auth, limits and storage conventions as the playlists (`begin`, one file per account under
//! `<data>/listen/`, written atomically, the account key as its name). Only programs the storage gate admits (an
//! example, or a stored Creative Commons program) are kept: anything else is `skipped`, so a private or sealed
//! program's drafts and marks cannot reach the server. A record carries a CID, a position and the program's title,
//! never program text.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use axum::body::Body;
use axum::extract::{Path as UrlPath, Request, State};
use axum::http::Response;
use axum::routing::{delete, get, post};
use axum::Router;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use super::api::{begin, body_obj, json_resp, reply};
use super::model::{clean_line, valid_cid};
use super::store::{account_key, write_atomic};
use super::{ApiError, Playlists};

pub const MAX_MARKS: usize = 500;
pub const MAX_DRAFTS: usize = 40;
/// Removals remembered for devices that were away (the oldest go first; a cursor older than them is a reset).
pub const MAX_REMOVED: usize = 1000;
pub const MAX_TITLE: usize = 120;
pub const MAX_SECTION: usize = 80;
pub const MAX_BATCH: usize = 500;
pub const SOURCES: [&str; 4] = ["render", "stream", "engine", "radio"];
pub const VIAS: [&str; 5] = ["car", "phone", "watch", "web", "other"];
/// 2020-01-01 in ms: an `at` before it is a clock that was never set.
const MIN_AT: i64 = 1_577_836_800_000;
const DAY_MS: i64 = 86_400_000;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Mark {
    pub id: String,
    pub cid: String,
    #[serde(default)]
    pub title: String,
    pub bar: u64,
    pub beat: f64,
    /// Wall time of the mark (ms since the epoch): a web mark's. A phone sends no time (0 here, left out of answers):
    /// its `ref` names the mark instead.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub at: i64,
    /// The phone's opaque name for the mark (hex, a hash of its own record): idempotency without a wall-clock time.
    #[serde(default, rename = "ref", skip_serializing_if = "Option::is_none")]
    pub mref: Option<String>,
    pub source: String,
    /// Who asked (car, phone, watch, web, other): a web mark's; a phone sends none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub via: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
    #[serde(default)]
    pub seq: u64,
}

fn is_zero(n: &i64) -> bool {
    *n == 0
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Draft {
    pub id: String,
    pub cid: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub genre: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bpm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    pub at: i64,
    #[serde(default)]
    pub seq: u64,
}

/// A removal, kept so a device that was away learns of it.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Removed {
    /// mark | draft
    pub kind: String,
    pub id: String,
    pub cid: String,
    #[serde(default)]
    pub at: i64,
    #[serde(default, rename = "ref", skip_serializing_if = "Option::is_none")]
    pub mref: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bar: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beat: Option<f64>,
    pub seq: u64,
}

/// One account's library: `<data>/listen/<key>.json`.
#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
pub struct Library {
    pub v: u32,
    pub owner: String,
    /// The last change's number: the cursor.
    pub seq: u64,
    /// The highest `seq` of a removal no longer remembered: a cursor below it cannot be answered with removals.
    #[serde(default)]
    pub floor: u64,
    pub marks: Vec<Mark>,
    pub drafts: Vec<Draft>,
    #[serde(default)]
    pub removed: Vec<Removed>,
}

fn hex16(parts: &[&str]) -> String {
    let mut h = Sha256::new();
    h.update(parts.join("\n").as_bytes());
    hex::encode(&h.finalize()[..8])
}

/// A beat to a hundredth, as the id names it.
fn centi(beat: f64) -> i64 {
    (beat * 100.0).round() as i64
}

pub fn mark_id(cid: &str, bar: u64, beat: f64, at: i64) -> String {
    format!("mk_{}", hex16(&["beatscript-mark-v1", cid, &bar.to_string(), &centi(beat).to_string(), &at.to_string()]))
}

/// A phone's mark: named by its `ref` (an opaque hash the phone makes of its own record) in place of a wall time.
pub fn mark_ref_id(cid: &str, bar: u64, beat: f64, mref: &str) -> String {
    format!("mk_{}", hex16(&["beatscript-mark-v2", cid, &bar.to_string(), &centi(beat).to_string(), mref]))
}

/// A mark's id from its own fields: the `ref` when it has one, else its time.
fn id_of(m: &Mark) -> String {
    match &m.mref {
        Some(r) => mark_ref_id(&m.cid, m.bar, m.beat, r),
        None => mark_id(&m.cid, m.bar, m.beat, m.at),
    }
}

/// A mark `ref`: 16 to 64 lowercase hex characters.
pub fn valid_ref(s: &str) -> bool {
    (16..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

pub fn draft_id(cid: &str, at: i64) -> String {
    format!("dr_{}", hex16(&["beatscript-draft-v1", cid, &at.to_string()]))
}

fn untitled(title: &str) -> bool {
    title.is_empty() || title.starts_with("untitled ")
}

pub fn valid_id(s: &str, prefix: &str) -> bool {
    s.strip_prefix(prefix).is_some_and(|h| h.len() == 16 && h.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()))
}

// ---------------------------------------------------------------- the rules (no files: unit tested)

/// What a push did.
#[derive(Debug, Default, PartialEq)]
pub struct Applied {
    pub stored: usize,
    pub marks: Vec<Mark>,
    pub drafts: Vec<Draft>,
}

impl Library {
    fn bump(&mut self) -> u64 {
        self.seq += 1;
        self.seq
    }

    fn remember(&mut self, mut r: Removed) {
        r.seq = self.bump();
        self.removed.retain(|x| !(x.kind == r.kind && x.id == r.id));
        self.removed.push(r);
        if self.removed.len() > MAX_REMOVED {
            let n = self.removed.len() - MAX_REMOVED;
            for x in self.removed.drain(..n) {
                self.floor = self.floor.max(x.seq);
            }
        }
    }

    /// Marks join the library: one already there (the same id) is left as it is. Newest first (the order they joined
    /// in: a phone's mark has no time), at most
    /// [`MAX_MARKS`] (the oldest go). A mark sent again after its removal comes back: the removal it undoes is
    /// forgotten. Returns the stored copies of every mark sent (new or already there), and how many were new.
    pub fn add_marks(&mut self, marks: Vec<Mark>) -> Applied {
        let mut out = Applied::default();
        for mut m in marks {
            m.id = id_of(&m);
            if let Some(x) = self.marks.iter().find(|x| x.id == m.id) {
                out.marks.push(x.clone());
                continue;
            }
            self.removed.retain(|r| !(r.kind == "mark" && r.id == m.id));
            m.seq = self.bump();
            self.marks.push(m.clone());
            out.stored += 1;
            out.marks.push(m);
        }
        self.marks.sort_by(|a, b| b.seq.cmp(&a.seq).then_with(|| a.id.cmp(&b.id)));
        self.marks.truncate(MAX_MARKS);
        out
    }

    /// Drafts join the library with the phone's rule (ListenRules.addDraft): one draft per title, the newest version;
    /// an untitled program is one draft per CID. A draft older than the one it would replace is ignored, so the order
    /// pushes arrive in does not matter. A replaced draft is a removal (other devices drop it too).
    pub fn add_drafts(&mut self, drafts: Vec<Draft>) -> Applied {
        let mut out = Applied::default();
        for mut d in drafts {
            d.id = draft_id(&d.cid, d.at);
            if let Some(x) = self.drafts.iter().find(|x| x.id == d.id) {
                out.drafts.push(x.clone());
                continue;
            }
            let same = |x: &Draft| x.cid == d.cid || (!untitled(&d.title) && x.title == d.title);
            if let Some(newer) = self.drafts.iter().find(|x| same(x) && x.at >= d.at) {
                out.drafts.push(newer.clone());
                continue;
            }
            let replaced: Vec<Draft> = self.drafts.iter().filter(|x| same(x)).cloned().collect();
            self.drafts.retain(|x| !same(x));
            for r in replaced {
                self.remember(Removed { kind: "draft".into(), id: r.id, cid: r.cid, at: r.at, mref: None, bar: None, beat: None, seq: 0 });
            }
            self.removed.retain(|r| !(r.kind == "draft" && r.id == d.id));
            d.seq = self.bump();
            self.drafts.push(d.clone());
            out.stored += 1;
            out.drafts.push(d);
        }
        self.drafts.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| a.id.cmp(&b.id)));
        self.drafts.truncate(MAX_DRAFTS);
        out
    }

    /// Every mark and draft of another library joins this one, none in another's place (two drafts of one title stay two): refused
    /// when they do not all fit. Every device's cursor, of either library, is from before: each is answered with everything.
    fn absorb(&mut self, other: &Library) -> Result<(), ApiError> {
        let marks: Vec<&Mark> = other.marks.iter().filter(|m| !self.marks.iter().any(|x| x.id == m.id)).collect();
        let drafts: Vec<&Draft> = other.drafts.iter().filter(|d| !self.drafts.iter().any(|x| x.id == d.id)).collect();
        let (m, d) = (marks.len() + self.marks.len(), drafts.len() + self.drafts.len());
        if m > MAX_MARKS || d > MAX_DRAFTS {
            return Err(ApiError::new(409, "too_much", format!("together the two accounts have {m} marks and {d} drafts, and one account can keep {MAX_MARKS} and {MAX_DRAFTS}: delete some first")));
        }
        if marks.is_empty() && drafts.is_empty() {
            return Ok(());
        }
        self.seq = self.seq.max(other.seq) + 1;
        self.floor = self.seq;
        self.removed.clear();
        // (oldest first, so that newest first is still their order)
        for x in marks.into_iter().rev() {
            let seq = self.bump();
            self.marks.push(Mark { seq, ..x.clone() });
        }
        for x in drafts {
            let seq = self.bump();
            self.drafts.push(Draft { seq, ..x.clone() });
        }
        self.marks.sort_by(|a, b| b.seq.cmp(&a.seq).then_with(|| a.id.cmp(&b.id)));
        self.drafts.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| a.id.cmp(&b.id)));
        Ok(())
    }

    /// Remove one mark by id; false when there is none (a removal is idempotent: not there is fine).
    pub fn remove_mark(&mut self, id: &str) -> bool {
        let Some(i) = self.marks.iter().position(|m| m.id == id) else { return false };
        let m = self.marks.remove(i);
        self.remember(Removed { kind: "mark".into(), id: m.id, cid: m.cid, at: m.at, mref: m.mref, bar: Some(m.bar), beat: Some(m.beat), seq: 0 });
        true
    }

    pub fn remove_draft(&mut self, id: &str) -> bool {
        let Some(i) = self.drafts.iter().position(|d| d.id == id) else { return false };
        let d = self.drafts.remove(i);
        self.remember(Removed { kind: "draft".into(), id: d.id, cid: d.cid, at: d.at, mref: None, bar: None, beat: None, seq: 0 });
        true
    }

    /// What changed after `since`: (marks, drafts, removed, reset). `None` (no cursor) is everything, no reset; a
    /// cursor from the future or older than the removals remembered is everything with `reset`.
    pub fn since(&self, since: Option<u64>) -> (Vec<Mark>, Vec<Draft>, Vec<Removed>, bool) {
        let all = || (self.marks.clone(), self.drafts.clone(), Vec::new());
        let (m, d, r, reset) = match since {
            None | Some(0) => {
                let (m, d, r) = all();
                (m, d, r, false)
            }
            Some(s) if s > self.seq || s < self.floor => {
                let (m, d, r) = all();
                (m, d, r, true)
            }
            Some(s) => (
                self.marks.iter().filter(|m| m.seq > s).cloned().collect(),
                self.drafts.iter().filter(|d| d.seq > s).cloned().collect(),
                self.removed.iter().filter(|r| r.seq > s).cloned().collect(),
                false,
            ),
        };
        (m, d, r, reset)
    }
}

// ---------------------------------------------------------------- what a client sends

fn bad(m: impl Into<String>) -> ApiError {
    ApiError::new(400, "bad_request", m)
}

fn obj<'a>(v: &'a Value, what: &str, allowed: &[&str]) -> Result<&'a Map<String, Value>, ApiError> {
    let Value::Object(m) = v else { return Err(bad(format!("a {what} is a JSON object"))) };
    for k in m.keys() {
        // the server's own fields, as a client got them, may come back
        if !allowed.contains(&k.as_str()) && !["id", "seq", "@type"].contains(&k.as_str()) {
            return Err(bad(format!("unknown {what} field {k:?}")));
        }
    }
    Ok(m)
}

fn cid_of(m: &Map<String, Value>, what: &str) -> Result<String, ApiError> {
    match m.get("cid") {
        Some(Value::String(c)) if valid_cid(c) => Ok(c.clone()),
        _ => Err(bad(format!("a {what} needs cid, a program CID (z and base58)"))),
    }
}

fn at_of(m: &Map<String, Value>, what: &str, now: i64) -> Result<i64, ApiError> {
    match m.get("at").and_then(Value::as_i64) {
        Some(a) if (MIN_AT..=now + DAY_MS).contains(&a) => Ok(a),
        _ => Err(bad(format!("a {what} needs at, its wall time in ms since the epoch (after 2020, not in the future)"))),
    }
}

/// A label (a title, a section, a genre): one line, control characters as spaces, cut to `max` characters. A label is
/// never a reason to refuse a record: a long `#! name:` must not stop a device's sync.
fn line_of(m: &Map<String, Value>, k: &str, max: usize, what: &str) -> Result<Option<String>, ApiError> {
    match m.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => {
            let one: String = s.chars().map(|c| if (c as u32) < 0x20 || c as u32 == 0x7f { ' ' } else { c }).collect();
            let cut: String = one.trim().chars().take(max).collect();
            Ok(clean_line(&cut, max))
        }
        Some(_) => Err(bad(format!("a {what}'s {k} is a string"))),
    }
}

fn bar_of(m: &Map<String, Value>) -> Result<u64, ApiError> {
    m.get("bar").and_then(Value::as_u64).filter(|b| (1..=100_000).contains(b)).ok_or_else(|| bad("a mark needs bar, the 1-based bar (1 up to 100000)"))
}

fn beat_of(m: &Map<String, Value>) -> Result<f64, ApiError> {
    let b = m.get("beat").and_then(Value::as_f64).filter(|b| b.is_finite() && (1.0..5.0).contains(b)).ok_or_else(|| bad("a mark needs beat, the 1-based beat in the bar (1.0 up to 4.99)"))?;
    Ok((centi(b) as f64 / 100.0).min(4.99))
}

pub fn mark_of(v: &Value, now: i64) -> Result<Mark, ApiError> {
    let m = obj(v, "mark", &["cid", "title", "bar", "beat", "at", "ref", "source", "via", "section"])?;
    let cid = cid_of(m, "mark")?;
    let (bar, beat) = (bar_of(m)?, beat_of(m)?);
    // a phone names its mark by `ref` and sends no time (docs/MARKS.md); a time it sends anyway is not kept
    let mref = ref_of(m)?;
    let at = if mref.is_some() { 0 } else { at_of(m, "mark", now)? };
    let source = match m.get("source").and_then(Value::as_str) {
        Some(s) if SOURCES.contains(&s) => s.to_string(),
        None => "engine".into(),
        _ => return Err(bad(format!("a mark's source is one of {}", SOURCES.join(", ")))),
    };
    let via = match m.get("via").and_then(Value::as_str) {
        Some(s) if VIAS.contains(&s) => s.to_string(),
        None if mref.is_some() => String::new(),
        None => "other".into(),
        _ => return Err(bad(format!("a mark's via is one of {}", VIAS.join(", ")))),
    };
    let mut mk = Mark { id: String::new(), title: line_of(m, "title", MAX_TITLE, "mark")?.unwrap_or_default(), section: line_of(m, "section", MAX_SECTION, "mark")?, cid, bar, beat, at, mref, source, via, seq: 0 };
    mk.id = id_of(&mk);
    Ok(mk)
}

fn ref_of(m: &Map<String, Value>) -> Result<Option<String>, ApiError> {
    match m.get("ref") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(r)) if valid_ref(r) => Ok(Some(r.clone())),
        Some(_) => Err(bad("a mark's ref is 16 to 64 lowercase hex characters")),
    }
}

pub fn draft_of(v: &Value, now: i64) -> Result<Draft, ApiError> {
    let m = obj(v, "draft", &["cid", "title", "genre", "bpm", "key", "at"])?;
    let cid = cid_of(m, "draft")?;
    let at = at_of(m, "draft", now)?;
    let title = line_of(m, "title", MAX_TITLE, "draft")?.unwrap_or_else(|| format!("untitled {}", &cid[cid.len().saturating_sub(6)..]));
    let bpm = match m.get("bpm") {
        None | Some(Value::Null) => None,
        Some(v) => Some(v.as_f64().filter(|b| b.is_finite() && (1.0..=1000.0).contains(b)).ok_or_else(|| bad("a draft's bpm is a number from 1 to 1000"))?),
    };
    Ok(Draft { id: draft_id(&cid, at), genre: line_of(m, "genre", 64, "draft")?, key: line_of(m, "key", 32, "draft")?, cid, title, bpm, at, seq: 0 })
}

fn list_of<'a>(m: &'a Map<String, Value>, k: &str) -> Result<&'a [Value], ApiError> {
    match m.get(k) {
        None | Some(Value::Null) => Ok(&[]),
        Some(Value::Array(a)) if a.len() <= MAX_BATCH => Ok(a),
        Some(Value::Array(_)) => Err(ApiError::new(422, "limit", format!("at most {MAX_BATCH} {k} in one request"))),
        Some(_) => Err(bad(format!("{k} is an array"))),
    }
}

/// A removal a client names: `{"id"}` or the record's own fields.
fn removal_id(v: &Value, kind: &str) -> Result<String, ApiError> {
    let Value::Object(m) = v else { return Err(bad(format!("a {kind} removal is an object: {{id}} or its fields"))) };
    if let Some(Value::String(id)) = m.get("id") {
        let prefix = if kind == "mark" { "mk_" } else { "dr_" };
        return if valid_id(id, prefix) { Ok(id.clone()) } else { Err(bad(format!("{id:?} is no {kind} id"))) };
    }
    let cid = cid_of(m, kind)?;
    if kind == "mark" {
        if let Some(r) = ref_of(m)? {
            return Ok(mark_ref_id(&cid, bar_of(m)?, beat_of(m)?, &r));
        }
    }
    let at = m.get("at").and_then(Value::as_i64).ok_or_else(|| bad(format!("a {kind} removal needs at (or a mark's ref)")))?;
    Ok(if kind == "mark" { mark_id(&cid, bar_of(m)?, beat_of(m)?, at) } else { draft_id(&cid, at) })
}

/// The records a client sent: each one that does not read as a record is `skipped` (code `bad_item`, with its cid when
/// it has one), never a refusal of the request, so one bad record cannot stop a device's sync for good.
fn items_of<T>(vs: &[Value], read: impl Fn(&Value) -> Result<T, ApiError>, skipped: &mut Vec<Value>) -> Vec<T> {
    let mut out = Vec::new();
    for v in vs {
        match read(v) {
            Ok(t) => out.push(t),
            Err(e) => skipped.push(json!({"cid": v.get("cid").and_then(Value::as_str).unwrap_or(""), "code": "bad_item", "message": e.message, "item": v})),
        }
    }
    out
}

/// The gate's verdict per record: the admitted ones, and the skipped as `{cid, code, message}` (each CID once).
fn admit<T>(pl: &Playlists, items: Vec<T>, cid: impl Fn(&T) -> &str) -> (Vec<T>, Vec<Value>) {
    let mut verdicts: HashMap<String, Result<(), ApiError>> = HashMap::new();
    let (mut ok, mut skipped) = (Vec::new(), Vec::new());
    for it in items {
        let c = cid(&it).to_string();
        let first = !verdicts.contains_key(&c);
        let v = verdicts.entry(c.clone()).or_insert_with(|| pl.cfg.gate.admit(&c));
        match v {
            Ok(()) => ok.push(it),
            Err(e) if first => skipped.push(json!({"cid": c, "code": e.code, "message": e.message})),
            Err(_) => {}
        }
    }
    (ok, skipped)
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64
}

// ---------------------------------------------------------------- storage

pub struct Store {
    dir: PathBuf,
    max_bytes: usize,
    locks: Mutex<HashMap<String, Arc<Mutex<()>>>>,
}

static INSTALLED: OnceLock<Arc<Store>> = OnceLock::new();

/// Make this the store the MCP `marks` tool reads (main does, once).
pub fn install(s: Arc<Store>) {
    let _ = INSTALLED.set(s);
}

pub fn installed() -> Option<Arc<Store>> {
    INSTALLED.get().cloned()
}

impl Store {
    pub fn open(data: &Path, max_bytes: usize) -> std::io::Result<Store> {
        let dir = data.join("listen");
        std::fs::create_dir_all(&dir)?;
        for e in std::fs::read_dir(&dir)?.flatten() {
            if e.file_name().to_string_lossy().starts_with('.') {
                let _ = std::fs::remove_file(e.path()); // a write that did not finish
            }
        }
        Ok(Store { dir, max_bytes, locks: Mutex::new(HashMap::new()) })
    }

    fn path(&self, key: &str) -> PathBuf {
        self.dir.join(format!("{key}.json"))
    }

    fn lock(&self, key: &str) -> Arc<Mutex<()>> {
        self.locks.lock().unwrap().entry(key.to_string()).or_default().clone()
    }

    fn load(&self, uid: &str, key: &str) -> Result<Library, ApiError> {
        match std::fs::read(self.path(key)) {
            Ok(b) => serde_json::from_slice(&b).map_err(|e| {
                eprintln!("beatscript-serve: listen: account file {key} does not parse: {e}");
                ApiError::new(500, "internal", "this account's drafts and marks could not be read")
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Library { v: 1, owner: uid.to_string(), ..Default::default() }),
            Err(e) => {
                eprintln!("beatscript-serve: listen: reading account file {key}: {e}");
                Err(ApiError::new(500, "internal", "this account's drafts and marks could not be read"))
            }
        }
    }

    pub fn read(&self, uid: &str) -> Result<Library, ApiError> {
        let key = account_key(uid);
        let l = self.lock(&key);
        let _g = l.lock().unwrap();
        self.load(uid, &key)
    }

    /// Delete an account's drafts and marks.
    pub fn delete(&self, uid: &str) -> Result<(), ApiError> {
        let l = self.lock(&account_key(uid));
        let _g = l.lock().unwrap();
        self.delete_held(uid)
    }

    fn delete_held(&self, uid: &str) -> Result<(), ApiError> {
        let key = account_key(uid);
        match std::fs::remove_file(self.path(&key)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                eprintln!("beatscript-serve: listen: removing account file {key}: {e}");
                Err(ApiError::new(500, "internal", "could not store the change; try again later"))
            }
            _ => Ok(()),
        }
    }

    /// Whether every mark and draft of `from` fits beside those of `to`: (drafts, marks) to move.
    pub fn fits(&self, from: &str, to: &str) -> Result<(usize, usize), ApiError> {
        let (a, mut b) = (self.read(from)?, self.read(to)?);
        b.absorb(&a)?;
        if serde_json::to_vec(&b).map_or(0, |v| v.len()) > self.max_bytes {
            return Err(ApiError::new(409, "too_much", format!("together the two accounts' drafts and marks take more than {} bytes, the most one account can keep: delete some first", self.max_bytes)));
        }
        Ok((a.drafts.len(), a.marks.len()))
    }

    /// Move the marks and drafts of `from` to `to`. Run again it moves what is still there.
    pub fn move_to(&self, from: &str, to: &str) -> Result<(), ApiError> {
        let key = account_key(from);
        let l = self.lock(&key);
        let _g = l.lock().unwrap();
        let lib = self.load(from, &key)?;
        self.update(to, |b| b.absorb(&lib))?;
        self.delete_held(from)
    }

    /// Change one account's library with `f`; written only when its cursor moved.
    pub fn update<T>(&self, uid: &str, f: impl FnOnce(&mut Library) -> Result<T, ApiError>) -> Result<(T, Library), ApiError> {
        let key = account_key(uid);
        let l = self.lock(&key);
        let _g = l.lock().unwrap();
        let mut lib = self.load(uid, &key)?;
        let before = lib.seq;
        let out = f(&mut lib)?;
        lib.v = 1;
        lib.owner = uid.to_string();
        if lib.seq != before {
            let bytes = serde_json::to_vec(&lib).unwrap();
            if bytes.len() > self.max_bytes {
                return Err(ApiError::new(413, "too_large", format!("this account's drafts and marks would take {} bytes; the limit is {}", bytes.len(), self.max_bytes)));
            }
            if let Err(e) = write_atomic(&self.path(&key), &bytes) {
                eprintln!("beatscript-serve: listen: writing account file {key}: {e}");
                return Err(ApiError::new(500, "internal", "could not store the change; try again later"));
            }
        }
        Ok((out, lib))
    }
}

// ---------------------------------------------------------------- routes

type St = Arc<Playlists>;

pub fn routes() -> Router<St> {
    Router::new()
        .route("/api/marks", get(list_marks).post(add_marks))
        .route("/api/marks/sync", post(sync))
        .route("/api/marks/{id}", delete(remove_mark))
        .route("/api/drafts", get(list_drafts).post(add_drafts))
        .route("/api/drafts/{id}", delete(remove_draft))
}

fn cursor(lib: &Library) -> Value {
    json!(lib.seq.to_string())
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, ApiError> + Send + 'static) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(f).await.map_err(|_| ApiError::new(500, "internal", "the change failed"))?
}

fn query(req: &Request, k: &str) -> Option<String> {
    req.uri().query()?.split('&').find_map(|kv| kv.split_once('=').filter(|(a, _)| *a == k).map(|(_, v)| v.to_string()))
}

async fn list_marks(State(pl): State<St>, req: Request) -> Response<Body> {
    reply(async {
        let cid = query(&req, "cid");
        if cid.as_deref().is_some_and(|c| !valid_cid(c)) {
            return Err(bad("cid must be a program CID"));
        }
        let ctx = begin(&pl, req, false).await?;
        let (pl2, uid) = (pl.clone(), ctx.caller.uid.clone());
        let lib = blocking(move || pl2.listen.read(&uid)).await?;
        let marks: Vec<&Mark> = lib.marks.iter().filter(|m| cid.as_deref().is_none_or(|c| m.cid == c)).collect();
        Ok(json_resp(200, &json!({"account": ctx.caller.uid, "marks": marks, "cursor": cursor(&lib)}), None))
    }.await)
}

async fn list_drafts(State(pl): State<St>, req: Request) -> Response<Body> {
    reply(async {
        let ctx = begin(&pl, req, false).await?;
        let (pl2, uid) = (pl.clone(), ctx.caller.uid.clone());
        let lib = blocking(move || pl2.listen.read(&uid)).await?;
        Ok(json_resp(200, &json!({"account": ctx.caller.uid, "drafts": lib.drafts, "cursor": cursor(&lib)}), None))
    }.await)
}

async fn add_marks(State(pl): State<St>, req: Request) -> Response<Body> {
    reply(async {
        let ctx = begin(&pl, req, true).await?;
        let m = body_obj(&ctx.body, &["marks"])?;
        let now = now_ms();
        let mut bad_items = Vec::new();
        let marks = items_of(list_of(&m, "marks")?, |v| mark_of(v, now), &mut bad_items);
        let (marks, mut skipped) = admit(&pl, marks, |m| &m.cid);
        skipped.extend(bad_items);
        let (pl2, uid) = (pl.clone(), ctx.caller.uid.clone());
        let (a, lib) = blocking(move || pl2.listen.update(&uid, |lib| Ok(lib.add_marks(marks)))).await?;
        Ok(json_resp(200, &json!({"stored": a.stored, "marks": a.marks, "skipped": skipped, "cursor": cursor(&lib)}), None))
    }.await)
}

async fn add_drafts(State(pl): State<St>, req: Request) -> Response<Body> {
    reply(async {
        let ctx = begin(&pl, req, true).await?;
        let m = body_obj(&ctx.body, &["drafts"])?;
        let now = now_ms();
        let mut bad_items = Vec::new();
        let drafts = items_of(list_of(&m, "drafts")?, |v| draft_of(v, now), &mut bad_items);
        let (drafts, mut skipped) = admit(&pl, drafts, |d| &d.cid);
        skipped.extend(bad_items);
        let (pl2, uid) = (pl.clone(), ctx.caller.uid.clone());
        let (a, lib) = blocking(move || pl2.listen.update(&uid, |lib| Ok(lib.add_drafts(drafts)))).await?;
        Ok(json_resp(200, &json!({"stored": a.stored, "drafts": a.drafts, "skipped": skipped, "cursor": cursor(&lib)}), None))
    }.await)
}

async fn remove_mark(State(pl): State<St>, UrlPath(id): UrlPath<String>, req: Request) -> Response<Body> {
    reply(remove(pl, req, id, "mark").await)
}

async fn remove_draft(State(pl): State<St>, UrlPath(id): UrlPath<String>, req: Request) -> Response<Body> {
    reply(remove(pl, req, id, "draft").await)
}

async fn remove(pl: St, req: Request, id: String, kind: &'static str) -> Result<Response<Body>, ApiError> {
    let prefix = if kind == "mark" { "mk_" } else { "dr_" };
    if !valid_id(&id, prefix) {
        return Err(ApiError::new(404, "not_found", format!("no such {kind} on your account")));
    }
    let ctx = begin(&pl, req, true).await?;
    let (pl2, uid, id2) = (pl.clone(), ctx.caller.uid.clone(), id.clone());
    let (found, lib) = blocking(move || pl2.listen.update(&uid, |lib| Ok(if kind == "mark" { lib.remove_mark(&id2) } else { lib.remove_draft(&id2) }))).await?;
    if !found {
        return Err(ApiError::new(404, "not_found", format!("no such {kind} on your account")));
    }
    Ok(json_resp(200, &json!({"deleted": id, "cursor": cursor(&lib)}), None))
}

/// Push, then pull since the cursor (docs/MARKS.md `POST /api/marks/sync`).
async fn sync(State(pl): State<St>, req: Request) -> Response<Body> {
    reply(async {
        let ctx = begin(&pl, req, true).await?;
        let m = body_obj(&ctx.body, &["since", "marks", "drafts", "removed"])?;
        let now = now_ms();
        let since = match m.get("since") {
            Some(Value::String(s)) => s.parse::<u64>().ok().or(Some(u64::MAX)),
            Some(Value::Number(n)) => n.as_u64().or(Some(u64::MAX)),
            None | Some(Value::Null) => None,
            Some(_) => Some(u64::MAX),
        };
        let mut bad_items = Vec::new();
        let marks = items_of(list_of(&m, "marks")?, |v| mark_of(v, now), &mut bad_items);
        let drafts = items_of(list_of(&m, "drafts")?, |v| draft_of(v, now), &mut bad_items);
        let (rm_marks, rm_drafts) = match m.get("removed") {
            None | Some(Value::Null) => (vec![], vec![]),
            Some(Value::Object(r)) => {
                for k in r.keys() {
                    if k != "marks" && k != "drafts" {
                        return Err(bad(format!("unknown removed field {k:?} (allowed: marks, drafts)")));
                    }
                }
                // a removal that names nothing readable names nothing here: dropped, as a removal of nothing is
                (list_of(r, "marks")?.iter().filter_map(|v| removal_id(v, "mark").ok()).collect::<Vec<_>>(), list_of(r, "drafts")?.iter().filter_map(|v| removal_id(v, "draft").ok()).collect::<Vec<_>>())
            }
            Some(_) => return Err(bad("removed is an object {marks?, drafts?}")),
        };
        let (marks, mut skipped) = admit(&pl, marks, |m| &m.cid);
        let (drafts, sk2) = admit(&pl, drafts, |d| &d.cid);
        for s in sk2 {
            if !skipped.iter().any(|x| x["cid"] == s["cid"]) {
                skipped.push(s);
            }
        }
        skipped.extend(bad_items);
        let (pl2, uid) = (pl.clone(), ctx.caller.uid.clone());
        let ((am, ad), lib) = blocking(move || pl2.listen.update(&uid, |lib| {
            for id in &rm_marks {
                lib.remove_mark(id);
            }
            for id in &rm_drafts {
                lib.remove_draft(id);
            }
            Ok((lib.add_marks(marks), lib.add_drafts(drafts)))
        }))
        .await?;
        let (mut marks, mut drafts, removed, reset) = lib.since(since);
        // the server's copy of every record sent comes back too, even one older than the cursor: a draft the account
        // already holds a newer version of answers with that version, so the device takes it instead of thinking its own
        // older one is on the account
        let live = |id: &str| lib.marks.iter().any(|x| x.id == id) || lib.drafts.iter().any(|x| x.id == id);
        for m in am.marks {
            if live(&m.id) && !marks.iter().any(|x| x.id == m.id) {
                marks.push(m);
            }
        }
        for d in ad.drafts {
            if live(&d.id) && !drafts.iter().any(|x| x.id == d.id) {
                drafts.push(d);
            }
        }
        marks.sort_by(|a, b| b.seq.cmp(&a.seq));
        drafts.sort_by(|a, b| b.at.cmp(&a.at));
        let rm = |kind: &str| -> Vec<Value> {
            removed.iter().filter(|r| r.kind == kind).map(|r| {
                let mut v = json!({"id": r.id, "cid": r.cid});
                if r.at != 0 {
                    v["at"] = json!(r.at);
                }
                if let Some(x) = &r.mref {
                    v["ref"] = json!(x);
                }
                if let (Some(b), Some(bt)) = (r.bar, r.beat) {
                    v["bar"] = json!(b);
                    v["beat"] = json!(bt);
                }
                v
            }).collect()
        };
        Ok(json_resp(200, &json!({
            "account": ctx.caller.uid,
            "cursor": cursor(&lib),
            "reset": reset,
            "marks": marks,
            "drafts": drafts,
            "removed": {"marks": rm("mark"), "drafts": rm("draft")},
            "skipped": skipped,
        }), None))
    }.await)
}

/// What the MCP `marks` tool answers for `uid`: the marks (of `cid` alone, when given) and the drafts, newest first, at
/// most `limit` of each.
pub fn mcp_view(store: &Store, uid: &str, cid: Option<&str>, limit: usize, public: &str) -> Result<Value, ApiError> {
    let lib = store.read(uid)?;
    let p = public.trim_end_matches('/');
    let marks: Vec<Value> = lib.marks.iter().filter(|m| cid.is_none_or(|c| m.cid == c)).take(limit).map(|m| {
        let mut v = serde_json::to_value(m).unwrap();
        v.as_object_mut().unwrap().remove("seq");
        v["open"] = json!(format!("{p}/?cid={}#bar={}", m.cid, m.bar));
        v
    }).collect();
    let drafts: Vec<Value> = lib.drafts.iter().take(limit).map(|d| {
        let mut v = serde_json::to_value(d).unwrap();
        v.as_object_mut().unwrap().remove("seq");
        v["open"] = json!(format!("{p}/?cid={}", d.cid));
        v
    }).collect();
    Ok(json!({"marks": marks, "drafts": drafts, "total_marks": lib.marks.len(), "total_drafts": lib.drafts.len(), "docs": format!("{p}/docs/marks.md")}))
}

#[cfg(test)]
mod tests {
    use super::*;

    const C1: &str = "z4EBG9j6QXgY1YzgWMp8tdV3cWznt6reFvfEE5WVF5pA5Nm9G3R";
    const C2: &str = "z4EBG9j2S47J8ducGMzvAUXbt7cL8JNj8r5WiCi1DxupYtRtvK4";
    const T0: i64 = 1_795_990_000_000;

    #[test]
    fn a_library_joins_another_with_nothing_in_anothers_place() {
        let dr = |cid: &str, title: &str, at: i64| draft_of(&json!({"cid": cid, "title": title, "at": at}), T0 + DAY_MS).unwrap();
        let (mut a, mut b) = (Library::default(), Library::default());
        a.add_drafts(vec![dr(C1, "same", T0)]);
        a.add_marks(vec![mk(C1, 1, 1.0, T0)]);
        b.add_drafts(vec![dr(C2, "same", T0 + 1), dr(C1, "same too", T0 - 5)]);
        b.add_marks(vec![mk(C1, 1, 1.0, T0), mk(C2, 2, 1.0, T0), mk(C2, 9, 1.0, T0)]);
        let (cursor_a, cursor_b) = (a.seq, b.seq);
        let newest = b.marks[0].id.clone();
        a.absorb(&b).unwrap();
        assert_eq!((a.drafts.len(), a.marks.len()), (3, 3), "the mark both had is one");
        assert_eq!(a.marks[0].id, newest, "newest first still");
        // a phone of either account is answered with everything
        for c in [cursor_a, cursor_b] {
            let (m, d, r, reset) = a.since(Some(c));
            assert_eq!((m.len(), d.len(), r.len(), reset), (3, 3, 0, true));
        }
        let before = a.clone();
        a.absorb(&b).unwrap();
        assert_eq!(a, before, "again: nothing");
        // what does not all fit is refused, and nothing goes
        let mut full = Library::default();
        full.add_marks((0..MAX_MARKS as i64).map(|i| mk(C1, i as u64 + 1, 2.0, T0)).collect());
        let was = full.clone();
        assert_eq!(full.absorb(&b).unwrap_err().code, "too_much");
        assert_eq!(full, was);
    }

    fn mk(cid: &str, bar: u64, beat: f64, at: i64) -> Mark {
        mark_of(&json!({"cid": cid, "title": "night drive", "bar": bar, "beat": beat, "at": at, "source": "render", "via": "car"}), T0 + DAY_MS).unwrap()
    }

    fn dr(cid: &str, title: &str, at: i64) -> Draft {
        draft_of(&json!({"cid": cid, "title": title, "at": at}), T0 + DAY_MS).unwrap()
    }

    #[test]
    fn ids_are_the_fields() {
        assert_eq!(mark_id(C1, 33, 3.25, T0), mk(C1, 33, 3.25, T0).id);
        assert_eq!(mark_id(C1, 33, 3.25, T0), mark_id(C1, 33, 3.2500001, T0), "a beat to a hundredth");
        assert_ne!(mark_id(C1, 33, 3.25, T0), mark_id(C1, 33, 3.26, T0));
        assert!(valid_id(&mark_id(C1, 1, 1.0, T0), "mk_"));
        assert!(valid_id(&draft_id(C1, T0), "dr_"));
        assert!(!valid_id("mk_../../etc/passwd", "mk_"));
    }

    #[test]
    fn marks_are_idempotent_and_capped() {
        let mut l = Library::default();
        let a = l.add_marks(vec![mk(C1, 33, 3.25, T0), mk(C1, 33, 3.25, T0)]);
        assert_eq!((a.stored, l.marks.len(), l.seq), (1, 1, 1));
        let a = l.add_marks(vec![mk(C1, 33, 3.25, T0)]);
        assert_eq!((a.stored, l.seq, a.marks.len()), (0, 1, 1), "sent again: nothing changes, the stored copy comes back");
        l.add_marks((0..MAX_MARKS as i64 + 5).map(|i| mk(C2, 1, 1.0, T0 + 1 + i)).collect());
        assert_eq!(l.marks.len(), MAX_MARKS);
        assert!(l.marks.windows(2).all(|w| w[0].at >= w[1].at), "newest first");
        assert!(l.marks.iter().all(|m| m.cid == C2), "the oldest went");
    }

    #[test]
    fn drafts_one_per_title_newest_wins_in_any_order() {
        let mut l = Library::default();
        l.add_drafts(vec![dr(C1, "night drive", T0)]);
        l.add_drafts(vec![dr(C2, "night drive", T0 + 10)]);
        assert_eq!(l.drafts.len(), 1);
        assert_eq!(l.drafts[0].cid, C2);
        assert_eq!(l.removed.len(), 1, "the replaced version is a removal");
        // an older version arriving late is ignored
        let a = l.add_drafts(vec![dr(C1, "night drive", T0 - 10)]);
        assert_eq!((a.stored, l.drafts[0].cid.as_str()), (0, C2));
        // untitled: one per CID, and the title does not join them
        l.add_drafts(vec![dr(C1, "", T0 + 20)]);
        assert_eq!(l.drafts.len(), 2, "an untitled draft is its CID's own: it replaces no titled draft of another CID");
        // fifty programs (fifty CIDs), fifty titles: the newest forty stay
        let b58 = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
        let cids: Vec<String> = (0..50).map(|i| format!("{}{}{}", &C2[..C2.len() - 2], b58[i / 58] as char, b58[i % 58] as char)).collect();
        l.add_drafts((0..50).map(|i| dr(&cids[i], &format!("t{i}"), T0 + 100 + i as i64)).collect());
        assert_eq!(l.drafts.len(), MAX_DRAFTS);
    }

    #[test]
    fn since_cursor_removals_and_reset() {
        let mut l = Library::default();
        l.add_marks(vec![mk(C1, 1, 1.0, T0), mk(C1, 2, 1.0, T0 + 1)]);
        let c = l.seq;
        let id = l.marks[0].id.clone();
        assert!(l.remove_mark(&id));
        assert!(!l.remove_mark(&id), "twice: nothing");
        l.add_marks(vec![mk(C2, 3, 2.5, T0 + 2)]);
        let (m, _, r, reset) = l.since(Some(c));
        assert_eq!((m.len(), r.len(), reset), (1, 1, false));
        assert_eq!(r[0].id, id);
        assert_eq!(r[0].bar, Some(2));
        let (m, _, r, reset) = l.since(None);
        assert_eq!((m.len(), r.len(), reset), (2, 0, false));
        assert!(l.since(Some(l.seq + 5)).3, "a future cursor is a reset");
        assert_eq!(l.since(Some(l.seq)).0.len(), 0, "up to date: nothing");
        // a removed mark sent again comes back, and its removal is forgotten
        l.add_marks(vec![mk(C1, 2, 1.0, T0 + 1)]);
        assert!(l.marks.iter().any(|m| m.id == id));
        assert!(!l.removed.iter().any(|r| r.id == id));
    }

    #[test]
    fn removals_beyond_memory_make_a_floor() {
        let mut l = Library::default();
        l.add_marks((0..(MAX_REMOVED as i64 + 3)).map(|i| mk(C1, 1, 1.0, T0 + i)).take(MAX_MARKS).collect());
        let ids: Vec<String> = l.marks.iter().map(|m| m.id.clone()).collect();
        for id in &ids {
            l.remove_mark(id);
        }
        for i in 0..(MAX_REMOVED + 10) {
            let m = mk(C2, 1, 1.0, T0 + 10_000 + i as i64);
            l.add_marks(vec![m.clone()]);
            l.remove_mark(&m.id);
        }
        assert_eq!(l.removed.len(), MAX_REMOVED);
        assert!(l.floor > 0);
        assert!(l.since(Some(1)).3, "older than the removals remembered: a reset");
    }

    #[test]
    fn a_phone_mark_has_a_ref_and_no_time() {
        const R: &str = "0123456789abcdef0123456789abcdef";
        let m = mark_of(&json!({"cid": C1, "bar": 9, "beat": 2.5, "ref": R, "section": "drop"}), T0).unwrap();
        assert_eq!((m.at, m.via.as_str(), m.mref.as_deref()), (0, "", Some(R)));
        assert_eq!(m.id, mark_ref_id(C1, 9, 2.5, R));
        assert_ne!(m.id, mark_id(C1, 9, 2.5, 0));
        // what the account answers carries no time and no via
        let v = serde_json::to_value(&m).unwrap();
        assert!(v.get("at").is_none() && v.get("via").is_none(), "{v}");
        assert_eq!(v["ref"], R);
        // a time sent with a ref is not kept
        let t = mark_of(&json!({"cid": C1, "bar": 9, "beat": 2.5, "ref": R, "at": T0}), T0).unwrap();
        assert_eq!((t.at, t.id.as_str()), (0, m.id.as_str()));
        // idempotent by ref; removable by its fields
        let mut l = Library::default();
        assert_eq!(l.add_marks(vec![m.clone(), m.clone()]).stored, 1);
        assert_eq!(l.add_marks(vec![m.clone()]).stored, 0);
        assert_eq!(removal_id(&json!({"cid": C1, "bar": 9, "beat": 2.5, "ref": R}), "mark").unwrap(), m.id);
        assert!(l.remove_mark(&m.id));
        assert_eq!(l.removed[0].mref.as_deref(), Some(R));
        // a stored library from before (marks with at and via) still reads
        let old: Mark = serde_json::from_value(json!({"id": "mk_0123456789abcdef", "cid": C1, "bar": 1, "beat": 1.0, "at": T0, "source": "render", "via": "car", "seq": 3})).unwrap();
        assert_eq!((old.at, old.via.as_str(), old.mref), (T0, "car", None));
        assert!(mark_of(&json!({"cid": C1, "bar": 1, "beat": 1.0, "ref": "XYZ"}), T0).is_err(), "a ref is hex");
        assert!(mark_of(&json!({"cid": C1, "bar": 1, "beat": 1.0}), T0).is_err(), "neither a ref nor a time");
    }

    #[test]
    fn what_a_client_may_send() {
        let now = T0;
        assert!(mark_of(&json!({"cid": C1, "bar": 0, "beat": 1.0, "at": T0}), now).is_err(), "bar 0");
        assert!(mark_of(&json!({"cid": C1, "bar": 1, "beat": 5.0, "at": T0}), now).is_err(), "beat 5");
        assert!(mark_of(&json!({"cid": C1, "bar": 1, "beat": 1.0, "at": T0 + 2 * DAY_MS}), now).is_err(), "the future");
        assert!(mark_of(&json!({"cid": C1, "bar": 1, "beat": 1.0, "at": T0, "text": "x"}), now).is_err(), "never text");
        assert!(mark_of(&json!({"cid": C1, "bar": 1, "beat": 1.0, "at": T0, "via": "fax"}), now).is_err());
        let long = mark_of(&json!({"cid": C1, "bar": 1, "beat": 1.0, "at": T0, "title": format!("a\tb{}", "x".repeat(300)), "section": "\u{7}"}), now).unwrap();
        assert_eq!((long.title.chars().count(), long.title.starts_with("a b"), long.section), (MAX_TITLE, true, None), "a label is cut, never refused");
        let m = mark_of(&json!({"cid": C1, "bar": 1, "beat": 4.999, "at": T0, "id": "mk_x", "seq": 9}), now).unwrap();
        assert_eq!((m.beat, m.source.as_str(), m.via.as_str(), m.seq), (4.99, "engine", "other", 0), "the server's own fields are its own");
        let d = draft_of(&json!({"cid": C1, "at": T0}), now).unwrap();
        assert!(d.title.starts_with("untitled "));
        assert!(draft_of(&json!({"cid": "nope", "at": T0}), now).is_err());
        assert_eq!(removal_id(&json!({"cid": C1, "bar": 1, "beat": 1.0, "at": T0}), "mark").unwrap(), mark_id(C1, 1, 1.0, T0));
        assert!(removal_id(&json!({"id": "dr_0123456789abcdef"}), "mark").is_err());
    }
}
