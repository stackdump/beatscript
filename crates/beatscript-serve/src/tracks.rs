//! Tracks: audio that only the site's publisher puts here (Matt's Likstatik pipeline), each with its lineage, its licence
//! and the notes he chose. Nobody else uploads audio, anywhere on the site: text goes in, audio stays put.
//!
//! **Write path** (the only route on the site that accepts audio; both steps verify an Ed25519 signature by the one key in
//! `-publisher-key`, and refuse every other key):
//!
//! 1. `POST /api/publish`: `{"v":1,"key":<hex>,"sig":<hex>,"bundle":<base64>}`. `sig` signs `beatscript-publish-v1\n`
//!    followed by the bundle's exact bytes (so anyone with the key can check the stored bundle later). The server
//!    re-derives the leaf's effective licence from the lineage in the bundle ([`check_bundle`]): the worst of the leaf's
//!    and every ancestor's own licence, `cc0 < licensed < unknown = nfd`. Only `cc0` and `licensed` (with the licence
//!    recorded on every licensed node) are accepted; a missing parent or licence is `unknown`, and refused. No audio byte is
//!    accepted before this step has accepted a bundle that names the audio's sha256.
//! 2. `PUT /api/publish/audio/<sha256>`: the audio, `X-Publish-Key`, `X-Publish-Time` (unix seconds, within
//!    [`SKEW`] of the server's clock) and `X-Publish-Sig` over `beatscript-publish-audio-v1\n<sha256>\n<time>`. Accepted
//!    only for a sha256 an accepted bundle names, at exactly the size it states, when the bytes hash to it and begin as
//!    the bundle's audio type does. Stored content-addressed: `<tracks>/audio/<sha256>`.
//!
//! **Read** (anyone): `/t/<sha256>` (the page: audio, lineage tree, licence, notes), `/t/<sha256>.json` (the stored
//! record, the signed bundle in it), `/t/<sha256>/audio` (the bytes, ranges), `/c/<name>` and `/c/<name>.json` (a
//! collection; a name that is a CID stays the program card it always was: cards.rs asks [`Tracks::collection_page`]
//! only for names that are not CIDs), `/api/tracks` (the list).
//!
//! Private ancestors are sent as `private:<hex>` with no label, no details and nothing about how they were made; the
//! page shows them as "private step". Their licence still counts.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::extract::{Path as UrlPath, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, Response};
use axum::routing::{any, get};
use axum::Router;
use base64::Engine;
use bytes::Bytes;
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::{content, ApiError, AppState};

mod page;
#[cfg(test)]
mod sweep;
#[cfg(test)]
mod tests;

pub const BUNDLE_DOMAIN: &[u8] = b"beatscript-publish-v1\n";
pub const AUDIO_DOMAIN: &str = "beatscript-publish-audio-v1";
/// How far a signature's time may be from the server's clock (seconds).
pub const SKEW: i64 = 600;
const MAX_BUNDLE: usize = 1 << 20;
const MAX_NODES: usize = 512;
const MAX_EDGES: usize = 2048;
const MAX_NOTES: usize = 64;
const MAX_PROGRAMS: usize = 64;
const MAX_PROGRAM_TEXT: usize = 64 * 1024;

pub const STATES: [&str; 4] = ["cc0", "licensed", "unknown", "nfd"];
pub const EDGE_KINDS: [&str; 6] = ["root", "fork", "take", "split", "cut", "graft"];
pub const VERDICTS: [&str; 3] = ["keep", "star", "drop"];
/// The audio types a track may be, and how their bytes begin.
pub const MIMES: [&str; 5] = ["audio/ogg", "audio/wav", "audio/flac", "audio/mpeg", "audio/mp4"];
/// The facts about how a public node was made that a page shows (anything else in `details` is kept but not shown).
pub const DETAIL_KEYS: [&str; 16] =
    ["prompt", "brief", "model", "mode", "seed", "tool", "template", "strength", "stem", "stems", "split", "bpm", "key", "round", "takes", "lyrics"];

pub fn rank(state: &str) -> u8 {
    match state {
        "cc0" => 0,
        "licensed" => 1,
        _ => 2,
    }
}

// ---------- the bundle ----------

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct Envelope {
    pub v: u32,
    pub key: String,
    pub sig: String,
    /// base64 (standard) of the bundle's exact JSON bytes
    pub bundle: String,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Bundle {
    pub v: u32,
    /// unix seconds, when Matt signed it
    pub signed_at: i64,
    pub title: String,
    /// the node the audio is a recording of (a leaf)
    pub leaf: String,
    pub audio: Audio,
    /// the effective licence the client worked out; the server works it out again and they must agree
    pub licence: Licence,
    pub lineage: Lineage,
    #[serde(default)]
    pub notes: Vec<Note>,
    #[serde(default)]
    pub collection: Option<Collection>,
    /// BeatScript programs of public cc0 nodes, stored as any shared program is (so /p/<CID> can replay and fork them)
    #[serde(default)]
    pub programs: Vec<ProgramText>,
    #[serde(default)]
    pub tree: String,
    #[serde(default)]
    pub author: String,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Audio {
    pub sha256: String,
    pub bytes: u64,
    pub mime: String,
    #[serde(default)]
    pub seconds: Option<f64>,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct Licence {
    pub state: String,
    #[serde(default)]
    pub why: String,
    /// for `licensed`: the licence held (an SPDX id, a URL, a contract reference); for `cc0`: optional (`CC0-1.0`)
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub set_by: Option<String>,
    #[serde(default)]
    pub inputs: Vec<String>,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Lineage {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Node {
    pub id: String,
    #[serde(default)]
    pub layer: String,
    #[serde(default, rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub private: bool,
    #[serde(default)]
    pub variety: Option<String>,
    /// the node's own licence; none is `unknown`
    #[serde(default)]
    pub licence: Option<Licence>,
    /// how it was made, as facts (ACE prompt, model, seed, Qwen brief ...): see [`DETAIL_KEYS`]
    #[serde(default)]
    pub details: serde_json::Map<String, Value>,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Edge {
    pub from: String,
    pub to: String,
    pub kind: String,
    #[serde(default)]
    pub made_with: serde_json::Map<String, Value>,
    #[serde(default)]
    pub contributes: Vec<String>,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Note {
    pub node: String,
    pub verdict: String,
    #[serde(default)]
    pub reason: String,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Collection {
    pub name: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ProgramText {
    pub cid: String,
    pub text: String,
}

/// What the server found when it re-checked a bundle.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Effective {
    pub state: String,
    pub set_by: String,
    pub why: String,
    /// every licence id recorded on the leaf's licensed ancestors
    pub licences: Vec<String>,
    pub ancestors: usize,
}

#[derive(Debug, PartialEq)]
pub struct Refusal {
    pub status: u16,
    pub code: &'static str,
    pub message: String,
}

fn refuse(status: u16, code: &'static str, message: impl Into<String>) -> Refusal {
    Refusal { status, code, message: message.into() }
}

impl From<Refusal> for ApiError {
    fn from(r: Refusal) -> ApiError {
        ApiError::new(r.status, r.code, r.message)
    }
}

pub fn is_sha256(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

pub fn is_collection_name(s: &str) -> bool {
    let b = s.as_bytes();
    (1..=48).contains(&b.len()) && b[0].is_ascii_alphanumeric() && b.iter().all(|c| matches!(c, b'a'..=b'z' | b'0'..=b'9' | b'-')) && !crate::store::is_cid(s)
}

/// `cid:<CID>`, `sha256:<hex>`, `ace:<hex>` or (an ancestor Matt keeps private) `private:<hex>`.
pub fn is_node_id(s: &str) -> bool {
    match s.split_once(':') {
        Some(("cid", v)) => crate::store::is_cid(v),
        Some(("sha256" | "ace", v)) => is_sha256(v),
        Some(("private", v)) => (16..=64).contains(&v.len()) && v.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
        _ => false,
    }
}

fn clean(s: &str, max: usize) -> bool {
    s.chars().count() <= max && !s.chars().any(|c| c.is_control() && c != '\n')
}

/// Whether `bytes` begin as audio of type `mime` does.
pub fn sniff(mime: &str, b: &[u8]) -> bool {
    match mime {
        "audio/ogg" => b.starts_with(b"OggS"),
        "audio/wav" => b.len() >= 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WAVE",
        "audio/flac" => b.starts_with(b"fLaC"),
        "audio/mpeg" => b.starts_with(b"ID3") || (b.len() >= 2 && b[0] == 0xFF && b[1] & 0xE0 == 0xE0),
        "audio/mp4" => b.len() >= 8 && &b[4..8] == b"ftyp",
        _ => false,
    }
}

/// Whether `bytes` begin as any audio file this module knows does (the route-sweep test's detector, and a guard).
pub fn looks_like_audio(b: &[u8]) -> bool {
    MIMES.iter().any(|m| sniff(m, b))
}

pub fn parse_key(hex_key: &str) -> Option<VerifyingKey> {
    let b: [u8; 32] = hex::decode(hex_key.trim()).ok()?.try_into().ok()?;
    let k = VerifyingKey::from_bytes(&b).ok()?;
    (!k.is_weak()).then_some(k)
}

fn verify(key: &VerifyingKey, sent_key: &str, sig_hex: &str, msg: &[u8]) -> Result<(), Refusal> {
    let Some(k) = parse_key(sent_key) else { return Err(refuse(401, "bad_key", "not an Ed25519 public key")) };
    // only the publisher's key: any other key, however well it signs, is refused
    if k.as_bytes() != key.as_bytes() {
        return Err(refuse(403, "not_publisher", "only the site's publisher key may publish"));
    }
    let Ok(sb) = hex::decode(sig_hex.trim()) else { return Err(refuse(401, "bad_signature", "the signature is not hex")) };
    let Ok(sig) = Signature::from_slice(&sb) else { return Err(refuse(401, "bad_signature", "not an Ed25519 signature")) };
    key.verify_strict(msg, &sig).map_err(|_| refuse(401, "bad_signature", "the signature does not verify"))
}

/// The envelope's signature (by the publisher's key only) and the bundle it carries, parsed.
pub fn open_envelope(key: &VerifyingKey, env: &Envelope) -> Result<(Vec<u8>, Bundle), Refusal> {
    if env.v != 1 {
        return Err(refuse(400, "bad_version", "envelope v must be 1"));
    }
    let raw = base64::engine::general_purpose::STANDARD.decode(env.bundle.trim()).map_err(|_| refuse(400, "bad_bundle", "bundle is not base64"))?;
    let mut msg = BUNDLE_DOMAIN.to_vec();
    msg.extend_from_slice(&raw);
    verify(key, &env.key, &env.sig, &msg)?;
    let b: Bundle = serde_json::from_slice(&raw).map_err(|e| refuse(400, "bad_bundle", format!("bundle: {e}")))?;
    Ok((raw, b))
}

/// Everything the server checks of a signed bundle before it keeps anything, and the leaf's effective licence worked
/// out again from the lineage itself.
pub fn check_bundle(b: &Bundle, max_file: u64) -> Result<Effective, Refusal> {
    if b.v != 1 {
        return Err(refuse(400, "bad_version", "bundle v must be 1"));
    }
    if b.title.trim().is_empty() || !clean(&b.title, 200) || !clean(&b.author, 80) || !clean(&b.tree, 120) {
        return Err(refuse(400, "bad_bundle", "a title (at most 200 characters, no controls) is needed"));
    }
    let a = &b.audio;
    if !is_sha256(&a.sha256) {
        return Err(refuse(400, "bad_audio", "audio.sha256 must be 64 lowercase hex digits"));
    }
    if !MIMES.contains(&a.mime.as_str()) {
        return Err(refuse(415, "bad_audio", format!("audio.mime must be one of {}", MIMES.join(", "))));
    }
    if a.bytes == 0 || a.bytes > max_file {
        return Err(refuse(413, "bad_audio", format!("audio.bytes must be 1..{max_file}")));
    }
    let l = &b.lineage;
    if l.nodes.len() > MAX_NODES || l.edges.len() > MAX_EDGES || b.notes.len() > MAX_NOTES || b.programs.len() > MAX_PROGRAMS {
        return Err(refuse(413, "too_large", "too many nodes, edges, notes or programs"));
    }
    let mut nodes: HashMap<&str, &Node> = HashMap::new();
    for n in &l.nodes {
        if !is_node_id(&n.id) {
            return Err(refuse(400, "bad_lineage", format!("node id {:?}: cid:<CID>, sha256:<hex>, ace:<hex> or private:<hex>", n.id)));
        }
        if nodes.insert(&n.id, n).is_some() {
            return Err(refuse(400, "bad_lineage", format!("node {} twice", n.id)));
        }
        let private_id = n.id.starts_with("private:");
        if private_id != n.private {
            return Err(refuse(400, "bad_lineage", format!("node {}: a private node has a private: id, and only it", n.id)));
        }
        if n.private && (!n.label.is_empty() || !n.details.is_empty() || n.variety.is_some()) {
            return Err(refuse(400, "private_leak", format!("private node {} carries a label, details or a variety", n.id)));
        }
        if !clean(&n.label, 200) || !clean(&n.layer, 16) || !clean(&n.kind, 32) || n.variety.as_deref().is_some_and(|v| !clean(v, 64)) {
            return Err(refuse(400, "bad_lineage", format!("node {}: a field is too long or has controls", n.id)));
        }
        if let Some(lic) = &n.licence {
            if !STATES.contains(&lic.state.as_str()) {
                return Err(refuse(400, "bad_licence", format!("node {}: licence state {:?} is not one of {}", n.id, lic.state, STATES.join(", "))));
            }
        }
    }
    let Some(leaf) = nodes.get(b.leaf.as_str()) else { return Err(refuse(400, "bad_lineage", "the leaf is not among the nodes")) };
    if leaf.private {
        return Err(refuse(400, "bad_lineage", "the published leaf cannot be private"));
    }
    let mut parents: HashMap<&str, Vec<&Edge>> = HashMap::new();
    for e in &l.edges {
        if !EDGE_KINDS.contains(&e.kind.as_str()) {
            return Err(refuse(400, "bad_lineage", format!("edge kind {:?}: one of {}", e.kind, EDGE_KINDS.join(", "))));
        }
        for end in [&e.from, &e.to] {
            // a parent the bundle does not describe has an unknown licence: refused, never assumed
            if !nodes.contains_key(end.as_str()) {
                return Err(refuse(422, "licence_refused", format!("edge names {end}, which the lineage does not describe: its licence is unknown")));
            }
        }
        if nodes[e.to.as_str()].private && (!e.made_with.is_empty() || !e.contributes.is_empty()) {
            return Err(refuse(400, "private_leak", format!("how private node {} was made is in the bundle", e.to)));
        }
        if e.made_with.len() > 32 || serde_json::to_string(&e.made_with).map_or(true, |s| s.len() > 8192) {
            return Err(refuse(413, "too_large", "an edge's made_with is too large"));
        }
        parents.entry(e.to.as_str()).or_default().push(e);
    }
    // the leaf and every ancestor, nearest first
    let mut seen: HashSet<&str> = HashSet::new();
    let mut order: Vec<&str> = Vec::new();
    let mut q: VecDeque<&str> = VecDeque::from([b.leaf.as_str()]);
    while let Some(n) = q.pop_front() {
        if !seen.insert(n) {
            continue;
        }
        order.push(n);
        for e in parents.get(n).map(Vec::as_slice).unwrap_or(&[]) {
            q.push_back(e.from.as_str());
        }
    }
    if order.len() != nodes.len() {
        let extra: Vec<&str> = nodes.keys().filter(|n| !seen.contains(**n)).copied().collect();
        return Err(refuse(400, "bad_lineage", format!("nodes that are not the leaf's ancestors: {}", extra.join(", "))));
    }
    let mut eff: Option<(&str, &str)> = None; // (state, node)
    let mut licences = Vec::new();
    for n in &order {
        let own = nodes[n].licence.as_ref().map_or("unknown", |l| l.state.as_str());
        if own == "licensed" {
            match nodes[n].licence.as_ref().and_then(|l| l.id.as_deref()).map(str::trim).filter(|s| !s.is_empty()) {
                Some(id) if clean(id, 300) => {
                    if !licences.iter().any(|x: &String| x == id) {
                        licences.push(id.to_string());
                    }
                }
                _ => return Err(refuse(422, "licence_unrecorded", format!("{n} is licensed but its licence is not recorded"))),
            }
        }
        let worse = match eff {
            None => true,
            Some((s, _)) => rank(own) > rank(s) || (rank(own) == rank(s) && own == "nfd" && s == "unknown"),
        };
        if worse {
            eff = Some((own, n));
        }
    }
    let (state, set_by) = eff.unwrap_or(("unknown", b.leaf.as_str()));
    let why = nodes.get(set_by).and_then(|n| n.licence.as_ref()).map_or_else(|| "no licence recorded".to_string(), |l| l.why.clone());
    if rank(state) >= 2 {
        let words = if state == "nfd" { "not for distribution" } else { "unknown (treated as not for distribution)" };
        return Err(refuse(422, "licence_refused", format!("the leaf's effective licence is {state}: {words}, set by {set_by} ({why}); only cc0 or licensed may be published")));
    }
    if b.licence.state != state {
        return Err(refuse(422, "licence_mismatch", format!("the bundle says {} but its lineage gives {state} (set by {set_by})", b.licence.state)));
    }
    if state == "licensed" && b.licence.id.as_deref().is_none_or(|s| s.trim().is_empty()) {
        return Err(refuse(422, "licence_unrecorded", "a licensed track names the licence it is published under (licence.id)"));
    }
    for n in &b.notes {
        if !seen.contains(n.node.as_str()) || nodes[n.node.as_str()].private {
            return Err(refuse(400, "bad_note", format!("note on {}: not a public node of this lineage", n.node)));
        }
        if !VERDICTS.contains(&n.verdict.as_str()) || !clean(&n.reason, 1000) {
            return Err(refuse(400, "bad_note", "a note is keep|star|drop with a reason of at most 1000 characters"));
        }
    }
    if let Some(c) = &b.collection {
        if !is_collection_name(&c.name) {
            return Err(refuse(400, "bad_collection", "a collection name is 1-48 of a-z, 0-9 and -, not a CID"));
        }
        if c.title.as_deref().is_some_and(|t| !clean(t, 200)) || c.note.as_deref().is_some_and(|t| !clean(t, 2000)) {
            return Err(refuse(400, "bad_collection", "collection title (200) or note (2000) too long"));
        }
    }
    // a program is stored for a public node whose own effective licence is cc0 (the store keeps only CC0 programs)
    for p in &b.programs {
        let id = format!("cid:{}", p.cid);
        let Some(n) = nodes.get(id.as_str()) else { return Err(refuse(400, "bad_program", format!("program {} is not a node of this lineage", p.cid))) };
        if n.private {
            return Err(refuse(400, "private_leak", format!("program {} is a private node", p.cid)));
        }
        if p.text.len() > MAX_PROGRAM_TEXT {
            return Err(refuse(413, "too_large", format!("program {} is over {MAX_PROGRAM_TEXT} bytes", p.cid)));
        }
        let ne = node_effective(&nodes, &parents, &id);
        if ne != "cc0" {
            return Err(refuse(422, "licence_refused", format!("program {} is {ne}, not cc0: only CC0 programs are stored", p.cid)));
        }
    }
    Ok(Effective { state: state.to_string(), set_by: set_by.to_string(), why, licences, ancestors: order.len() - 1 })
}

fn node_effective(nodes: &HashMap<&str, &Node>, parents: &HashMap<&str, Vec<&Edge>>, id: &str) -> &'static str {
    let mut seen = HashSet::new();
    let mut q = VecDeque::from([id.to_string()]);
    let mut worst = 0u8;
    while let Some(n) = q.pop_front() {
        if !seen.insert(n.clone()) {
            continue;
        }
        let own = nodes.get(n.as_str()).and_then(|x| x.licence.as_ref()).map_or("unknown", |l| l.state.as_str());
        worst = worst.max(rank(own));
        for e in parents.get(n.as_str()).map(Vec::as_slice).unwrap_or(&[]) {
            q.push_back(e.from.clone());
        }
    }
    ["cc0", "licensed", "nfd"][worst as usize]
}

// ---------- the store ----------

/// What is kept for a track, `<tracks>/t/<sha256>.json`.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Record {
    pub sha256: String,
    pub envelope: Envelope,
    pub bundle: Bundle,
    pub effective: EffectiveRec,
    pub published_at: i64,
    pub updated_at: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct EffectiveRec {
    pub state: String,
    pub set_by: String,
    pub why: String,
    pub licences: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct CollectionRec {
    pub name: String,
    pub title: String,
    pub note: String,
    pub tracks: Vec<String>,
    pub updated_at: i64,
}

pub struct Tracks {
    dir: PathBuf,
    key: Option<VerifyingKey>,
    max_file: u64,
    max_total: u64,
    origin: String,
    write: Mutex<()>,
    /// one upload at a time per sha256
    uploading: Mutex<HashSet<String>>,
}

pub type StoreProgram<'a> = &'a (dyn Fn(&str, &str) -> Result<bool, String> + Sync);

impl Tracks {
    pub fn new(dir: PathBuf, key: Option<VerifyingKey>, max_file: u64, max_total: u64, origin: &str) -> std::io::Result<Tracks> {
        for d in ["t", "audio", "c", "tmp"] {
            std::fs::create_dir_all(dir.join(d))?;
        }
        Ok(Tracks { dir, key, max_file, max_total, origin: origin.trim_end_matches('/').to_string(), write: Mutex::new(()), uploading: Mutex::new(HashSet::new()) })
    }

    fn rec_path(&self, sha: &str) -> PathBuf {
        self.dir.join("t").join(format!("{sha}.json"))
    }
    pub fn audio_path(&self, sha: &str) -> PathBuf {
        self.dir.join("audio").join(sha)
    }
    fn col_path(&self, name: &str) -> PathBuf {
        self.dir.join("c").join(format!("{name}.json"))
    }

    pub fn record(&self, sha: &str) -> Option<Record> {
        if !is_sha256(sha) {
            return None;
        }
        serde_json::from_slice(&std::fs::read(self.rec_path(sha)).ok()?).ok()
    }

    pub fn has_audio(&self, sha: &str) -> bool {
        is_sha256(sha) && self.audio_path(sha).is_file()
    }

    pub fn collection(&self, name: &str) -> Option<CollectionRec> {
        if !is_collection_name(name) {
            return None;
        }
        serde_json::from_slice(&std::fs::read(self.col_path(name)).ok()?).ok()
    }

    /// Every track whose audio is here, newest first.
    pub fn list(&self) -> Vec<Record> {
        let mut out: Vec<Record> = std::fs::read_dir(self.dir.join("t"))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().to_str().and_then(|n| n.strip_suffix(".json")).map(str::to_string))
            .filter_map(|sha| self.record(&sha))
            .filter(|r| self.has_audio(&r.sha256))
            .collect();
        out.sort_by(|a, b| b.published_at.cmp(&a.published_at).then(a.sha256.cmp(&b.sha256)));
        out
    }

    fn audio_bytes_used(&self) -> u64 {
        std::fs::read_dir(self.dir.join("audio")).into_iter().flatten().flatten().filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum()
    }

    fn write_atomic(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        let tmp = self.dir.join("tmp").join(format!("{}.{}", path.file_name().unwrap().to_string_lossy(), std::process::id()));
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(&tmp, path)
    }

    /// Step 1: a signed bundle. Ok((status, answer)).
    pub fn publish(&self, body: &[u8], now: i64, store_program: StoreProgram) -> Result<(u16, Value), Refusal> {
        let Some(key) = self.key.as_ref() else { return Err(refuse(404, "not_found", "publishing is off on this server")) };
        let env: Envelope = serde_json::from_slice(body).map_err(|e| refuse(400, "bad_envelope", format!("envelope: {e}")))?;
        let (_raw, b) = open_envelope(key, &env)?;
        if (now - b.signed_at).abs() > SKEW {
            return Err(refuse(401, "stale_signature", format!("signed_at is more than {SKEW} s from the server's clock")));
        }
        let eff = check_bundle(&b, self.max_file)?;
        let sha = b.audio.sha256.clone();
        let _w = self.write.lock().unwrap();
        let old = self.record(&sha);
        if let Some(o) = &old {
            if o.bundle.signed_at >= b.signed_at {
                if o.envelope.bundle == env.bundle {
                    return Ok((200, self.answer(&sha, false)));
                }
                return Err(refuse(409, "stale_bundle", "a newer bundle for this audio is already published"));
            }
            if o.bundle.audio.bytes != b.audio.bytes || o.bundle.audio.mime != b.audio.mime {
                return Err(refuse(409, "audio_mismatch", "this audio was published with another size or type"));
            }
        }
        if !self.has_audio(&sha) && self.audio_bytes_used() + b.audio.bytes > self.max_total {
            return Err(refuse(507, "tracks_full", "the tracks store is full"));
        }
        // every program through the storage gate first: if one is refused, nothing of the bundle is kept
        for p in &b.programs {
            crate::store::admit_as(&p.cid, &p.text, "CC0-1.0", "public").map_err(|e| refuse(422, "bad_program", format!("program {}: {e}", p.cid)))?;
        }
        for p in &b.programs {
            store_program(&p.cid, &p.text).map_err(|e| refuse(422, "bad_program", format!("program {}: {e}", p.cid)))?;
        }
        let rec = Record {
            sha256: sha.clone(),
            envelope: env,
            bundle: b.clone(),
            effective: EffectiveRec { state: eff.state.clone(), set_by: eff.set_by.clone(), why: eff.why.clone(), licences: eff.licences.clone() },
            published_at: old.as_ref().map_or(now, |o| o.published_at),
            updated_at: now,
        };
        self.write_atomic(&self.rec_path(&sha), &serde_json::to_vec_pretty(&rec).unwrap()).map_err(|e| refuse(500, "internal", e.to_string()))?;
        if let Some(c) = &b.collection {
            let mut col = self.collection(&c.name).unwrap_or_else(|| CollectionRec { name: c.name.clone(), ..Default::default() });
            if let Some(t) = &c.title {
                col.title = t.clone();
            }
            if let Some(n) = &c.note {
                col.note = n.clone();
            }
            if !col.tracks.contains(&sha) {
                col.tracks.push(sha.clone());
            }
            col.updated_at = now;
            self.write_atomic(&self.col_path(&c.name), &serde_json::to_vec_pretty(&col).unwrap()).map_err(|e| refuse(500, "internal", e.to_string()))?;
        }
        Ok((if old.is_some() { 200 } else { 201 }, self.answer(&sha, old.is_none())))
    }

    fn answer(&self, sha: &str, created: bool) -> Value {
        let r = self.record(sha);
        json!({
            "sha256": sha,
            "created": created,
            "needs_audio": !self.has_audio(sha),
            "url": format!("{}/t/{sha}", self.origin),
            "licence": r.as_ref().map(|r| r.effective.state.clone()),
            "collection": r.as_ref().and_then(|r| r.bundle.collection.as_ref()).map(|c| format!("{}/c/{}", self.origin, c.name)),
        })
    }

    /// Step 2's checks before a byte is read: the signature, and an accepted bundle naming this audio.
    pub fn audio_gate(&self, sha: &str, h: &HeaderMap, now: i64) -> Result<Record, Refusal> {
        let Some(key) = self.key.as_ref() else { return Err(refuse(404, "not_found", "publishing is off on this server")) };
        let hv = |n: &str| h.get(n).and_then(|v| v.to_str().ok()).unwrap_or("").trim().to_string();
        let ts: i64 = hv("x-publish-time").parse().map_err(|_| refuse(401, "bad_signature", "X-Publish-Time is unix seconds"))?;
        verify(key, &hv("x-publish-key"), &hv("x-publish-sig"), format!("{AUDIO_DOMAIN}\n{sha}\n{ts}").as_bytes())?;
        if (now - ts).abs() > SKEW {
            return Err(refuse(401, "stale_signature", format!("X-Publish-Time is more than {SKEW} s from the server's clock")));
        }
        if !is_sha256(sha) {
            return Err(refuse(400, "bad_audio", "the path names a sha256 (64 lowercase hex digits)"));
        }
        let Some(rec) = self.record(sha) else { return Err(refuse(409, "no_bundle", "publish the signed bundle that names this audio first")) };
        Ok(rec)
    }

    /// Step 2: the audio's bytes, streamed to a temporary file, hashed, checked, then moved into place.
    pub async fn put_audio(&self, rec: &Record, len: Option<u64>, body: Body) -> Result<(u16, Value), Refusal> {
        let sha = rec.sha256.clone();
        if self.has_audio(&sha) {
            return Ok((200, self.answer(&sha, false)));
        }
        let want = rec.bundle.audio.bytes;
        if len != Some(want) {
            return Err(refuse(411, "bad_length", format!("Content-Length must be the bundle's audio.bytes ({want})")));
        }
        if !self.uploading.lock().unwrap().insert(sha.clone()) {
            return Err(refuse(409, "busy", "this audio is being uploaded"));
        }
        let r = self.stream(&sha, want, &rec.bundle.audio.mime, body).await;
        self.uploading.lock().unwrap().remove(&sha);
        r?;
        Ok((201, self.answer(&sha, true)))
    }

    async fn stream(&self, sha: &str, want: u64, mime: &str, body: Body) -> Result<(), Refusal> {
        use futures_util::StreamExt;
        use tokio::io::AsyncWriteExt;
        let tmp = self.dir.join("tmp").join(format!("{sha}.part"));
        let io = |e: std::io::Error| refuse(500, "internal", e.to_string());
        let mut f = tokio::fs::File::create(&tmp).await.map_err(io)?;
        let mut h = Sha256::new();
        let mut n: u64 = 0;
        let mut head: Vec<u8> = Vec::new();
        let mut s = body.into_data_stream();
        let out: Result<(), Refusal> = async {
            while let Some(chunk) = s.next().await {
                let chunk = chunk.map_err(|e| refuse(400, "bad_body", e.to_string()))?;
                n += chunk.len() as u64;
                if n > want {
                    return Err(refuse(413, "too_large", "more bytes than the bundle's audio.bytes"));
                }
                if head.len() < 16 {
                    head.extend_from_slice(&chunk[..chunk.len().min(16 - head.len())]);
                }
                h.update(&chunk);
                f.write_all(&chunk).await.map_err(io)?;
            }
            if n != want {
                return Err(refuse(400, "bad_length", format!("{n} bytes, the bundle says {want}")));
            }
            if !sniff(mime, &head) {
                return Err(refuse(415, "bad_audio", format!("the bytes are not {mime}")));
            }
            if hex::encode(h.clone().finalize()) != sha {
                return Err(refuse(400, "sha_mismatch", "the bytes do not hash to the sha256 in the path"));
            }
            f.flush().await.map_err(io)?;
            f.sync_all().await.map_err(io)?;
            Ok(())
        }
        .await;
        drop(f);
        match out {
            Ok(()) => std::fs::rename(&tmp, self.audio_path(sha)).map_err(io),
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                Err(e)
            }
        }
    }

    /// `/c/<name>`, for cards.rs: None when there is no such collection (the card route then answers as it always has).
    pub fn collection_page(&self, name: &str, method: &Method, headers: &HeaderMap) -> Option<Response<Body>> {
        let (name, json) = match name.strip_suffix(".json") {
            Some(n) => (n, true),
            None => (name, false),
        };
        let col = self.collection(name)?;
        let tracks: Vec<Record> = col.tracks.iter().filter_map(|s| self.record(s)).filter(|r| self.has_audio(&r.sha256)).collect();
        if json {
            let v = json!({"name": col.name, "title": col.title, "note": col.note,
                "tracks": tracks.iter().map(|r| summary(&self.origin, r)).collect::<Vec<_>>(), "album": page::album_text(&col, &tracks)});
            return Some(text_reply(method, headers, "application/json; charset=utf-8", serde_json::to_string_pretty(&v).unwrap() + "\n"));
        }
        Some(text_reply(method, headers, "text/html; charset=utf-8", page::collection(&self.origin, &col, &tracks)))
    }
}

/// How many public programs were forked from this track's BeatScript steps (the lineage index's count; plays are
/// counted from the access log: tools/analytics, `query tracks`).
pub fn forks(r: &Record) -> usize {
    let Some(l) = beatscript_serve::lineage::installed() else { return 0 };
    r.bundle.lineage.nodes.iter().filter(|n| !n.private).filter_map(|n| n.id.strip_prefix("cid:")).map(|c| l.fork_count(c)).sum()
}

pub fn summary(origin: &str, r: &Record) -> Value {
    json!({"forks": forks(r), "sha256": r.sha256, "title": r.bundle.title, "url": format!("{origin}/t/{}", r.sha256),
        "audio": format!("{origin}/t/{}/audio", r.sha256), "mime": r.bundle.audio.mime, "seconds": r.bundle.audio.seconds,
        "licence": r.effective.state, "licences": r.effective.licences, "leaf": r.bundle.leaf, "published_at": crate::feedback::rfc3339(r.published_at)})
}

fn text_reply(method: &Method, headers: &HeaderMap, ctype: &'static str, body: String) -> Response<Body> {
    let mut h = HeaderMap::new();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(ctype));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=60"));
    let etag = format!("\"{}\"", content::sha_hex(body.as_bytes(), 16));
    h.insert(header::ETAG, HeaderValue::from_str(&etag).unwrap());
    content::serve(h, &content::Req { method, headers }, body.len() as u64, Some(Bytes::from(body)))
}

// ---------- routes ----------

type St = State<Arc<Tracks>>;

pub fn routes(app: &AppState) -> Router {
    let cfg = &app.cfg;
    let dir: PathBuf = cfg.flag("tracks", &cfg.data_dir().join("tracks").to_string_lossy()).into();
    let key_hex = cfg.flag("publisher-key", "");
    let key = if key_hex.trim().is_empty() {
        None
    } else {
        match parse_key(&key_hex) {
            Some(k) => Some(k),
            None => {
                eprintln!("beatscript-serve: -publisher-key is not an Ed25519 public key (64 hex digits): publishing is off");
                None
            }
        }
    };
    let max_file = (cfg.flag_num("tracks-max-file-mb", 200).max(1) as u64) << 20;
    let max_total = (cfg.flag_num("tracks-max-mb", 10240).max(1) as u64) << 20;
    let t = Arc::new(Tracks::new(dir, key, max_file, max_total, &cfg.public_url).expect("tracks dir"));
    let _ = app.tracks.set(t.clone());
    let a = app.clone();
    let publish = any(move |st: St, req: Request| {
        let a = a.clone();
        async move { publish(st, a, req).await }
    });
    Router::new()
        .route("/api/publish", publish)
        .route("/api/publish/audio/{sha}", any(put_audio))
        .route("/api/tracks", get(list))
        .route("/t/{name}", get(track))
        .route("/t/{sha}/audio", get(audio))
        .route("/tracks.css", get(css))
        .with_state(t)
}

fn now() -> i64 {
    crate::feedback::unix_now()
}

fn reply(status: u16, v: Value) -> Response<Body> {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "application/json; charset=utf-8")
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::from(serde_json::to_string(&v).unwrap() + "\n"))
        .unwrap()
}

async fn publish(State(t): St, app: AppState, req: Request) -> Response<Body> {
    if req.method() != Method::POST {
        return ApiError::new(405, "method_not_allowed", "POST a signed bundle").response();
    }
    let body = match axum::body::to_bytes(req.into_body(), MAX_BUNDLE).await {
        Ok(b) => b,
        Err(_) => return ApiError::new(413, "too_large", format!("a bundle is at most {MAX_BUNDLE} bytes")).response(),
    };
    let r = tokio::task::spawn_blocking(move || {
        let store = |cid: &str, text: &str| -> Result<bool, String> {
            let mut meta = serde_json::Map::new();
            meta.insert("license".into(), json!("CC0-1.0"));
            meta.insert("visibility".into(), json!("public"));
            meta.insert("created".into(), json!(crate::store::rfc3339_now()));
            meta.insert("source".into(), json!("publish"));
            app.store.put_new(cid, text, Value::Object(meta), crate::go_json).map(|n| n.is_some()).map_err(|e| e.to_string())
        };
        t.publish(&body, now(), &store)
    })
    .await;
    match r {
        Ok(Ok((s, v))) => reply(s, v),
        Ok(Err(e)) => ApiError::from(e).response(),
        Err(e) => ApiError::internal(e.to_string()).response(),
    }
}

async fn put_audio(State(t): St, UrlPath(sha): UrlPath<String>, req: Request) -> Response<Body> {
    if req.method() != Method::PUT {
        return ApiError::new(405, "method_not_allowed", "PUT the audio").response();
    }
    let rec = match t.audio_gate(&sha, req.headers(), now()) {
        Ok(r) => r,
        Err(e) => return ApiError::from(e).response(),
    };
    let len = req.headers().get(header::CONTENT_LENGTH).and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok());
    match t.put_audio(&rec, len, req.into_body()).await {
        Ok((s, v)) => reply(s, v),
        Err(e) => ApiError::from(e).response(),
    }
}

async fn list(State(t): St) -> Response<Body> {
    // the fork counts may rescan the programs store: off the async threads
    let v = tokio::task::spawn_blocking(move || t.list().iter().map(|r| summary(&t.origin, r)).collect::<Vec<Value>>()).await.unwrap_or_default();
    reply(200, json!({"tracks": v}))
}

async fn track(State(t): St, UrlPath(name): UrlPath<String>, req: Request) -> Response<Body> {
    let (sha, json) = match name.strip_suffix(".json") {
        Some(s) => (s.to_string(), true),
        None => (name.clone(), false),
    };
    let Some(r) = t.record(&sha).filter(|r| t.has_audio(&r.sha256)) else {
        return ApiError::new(404, "not_found", "no such track").response();
    };
    if json {
        let mut v = serde_json::to_value(&r).unwrap();
        v["usage"] = json!({"forks": forks(&r), "plays": "counted from the access log (tools/analytics: query tracks)"});
        v["bundle_signed"] = json!({"domain": String::from_utf8_lossy(BUNDLE_DOMAIN), "note": "sig is Ed25519 over domain + base64-decoded bundle"});
        return text_reply(req.method(), req.headers(), "application/json; charset=utf-8", serde_json::to_string_pretty(&v).unwrap() + "\n");
    }
    text_reply(req.method(), req.headers(), "text/html; charset=utf-8", page::track(&t.origin, &r))
}

async fn audio(State(t): St, UrlPath(sha): UrlPath<String>, req: Request) -> Response<Body> {
    let Some(r) = t.record(&sha).filter(|r| t.has_audio(&r.sha256)) else {
        return ApiError::new(404, "not_found", "no such track").response();
    };
    let Ok(f) = std::fs::File::open(t.audio_path(&sha)) else { return ApiError::new(404, "not_found", "no such track").response() };
    let size = f.metadata().map(|m| m.len()).unwrap_or(0);
    let mut h = HeaderMap::new();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_str(&r.bundle.audio.mime).unwrap());
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=31536000, immutable"));
    h.insert(header::ETAG, HeaderValue::from_str(&format!("\"{sha}\"")).unwrap());
    if r.effective.state == "cc0" {
        h.insert("x-content-license", HeaderValue::from_static("CC0-1.0"));
    }
    let head = req.method() == Method::HEAD;
    let map = if size > 0 && !head { unsafe { memmap2::Mmap::map(&f) }.ok().map(Bytes::from_owner) } else { None };
    content::serve(h, &content::Req { method: req.method(), headers: req.headers() }, size, map)
}

async fn css() -> Response<Body> {
    Response::builder()
        .header(header::CONTENT_TYPE, "text/css; charset=utf-8")
        .header(header::CACHE_CONTROL, "public, max-age=3600")
        .body(Body::from(page::STYLE))
        .unwrap()
}
