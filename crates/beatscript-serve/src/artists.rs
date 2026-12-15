//! Artists: an owner-only lane for publishing generated takes (docs/ARTISTS.md).
//!
//! A program with a generated sample (`sample NAME from ace ...`, djlive ace.rs) is private: it must say `use restricted`, the
//! share path never stores it and its audio never leaves the booth that made it. That stays so for everyone. The one
//! exception is an **artist**: a signing identity the server's own config grants the `artist` role, by Ed25519 public key,
//! with a slug and a display name ([`Grants`], `-artists <file>`, default `<data>/artists.json`). An artist may publish a
//! take: the program text (canonical, its `ace` line and `pin=` as written), the take's audio (the very file `pin=` names) and
//! the receipt (how it was made: source, caption, seed, strength, steps, shift, crop, voice, gate, model revision), under a
//! licence the artist declares at publish (CC0 only: the site stores only Creative Commons material, [`LICENCES`]).
//!
//! **Write path** (both steps signed by a granted key; any other key, however well it signs, is refused `403 not_artist`):
//!
//! 1. `POST /api/artist/publish`: `{"v":1,"key":<hex>,"sig":<hex>,"bundle":<base64>}` (the envelope of tracks.rs), `sig`
//!    over [`BUNDLE_DOMAIN`] + the bundle's exact bytes. The server compiles the program itself, refuses a text that is not
//!    canonical or not the CID it says, finds the `ace` sample the receipt names, requires its `pin=` to be the audio's sha256
//!    and the receipt to agree with the line (and its request hash) wherever the line says a value. No audio byte is
//!    accepted before a bundle naming it is.
//! 2. `PUT /api/artist/audio/<sha256>`: the bytes, with `X-Publish-Key`, `X-Publish-Time`, `X-Publish-Sig` over
//!    `beatscript-artist-audio-v1\n<sha256>\n<time>`, streamed through [`crate::tracks::store_audio`] (the one place audio is
//!    written) to `<tracks>/audio/<sha256>`.
//!
//! `POST /api/artist/draft` (anyone; nothing stored, nothing signed): the program's canonical text, its CID and the receipt
//! the server reads off its `ace` line, as the unsigned bundle a client then signs. The server never holds a private key.
//!
//! **Read** (anyone): `/a/<slug>` (the artist page: name, logo, every published take with its player, receipt, program text
//! and lineage links; JSON-LD for the artist and each take), `/a/<slug>.json`, `/a/<slug>.jsonld`, `/a/<slug>/<sha256>` (one
//! take), `.json`, `/a/<slug>/<sha256>/audio`, `/a/<slug>/logo.svg`, `/api/artists`. `/p/<CID>` of a published take's
//! program (never in the programs store: it says `use restricted`) answers with a redirect to its take.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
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

use crate::tracks::{self, clean, is_sha256, parse_key, refuse, reply, text_reply, Audio, Envelope, Refusal, MIMES, SKEW};
use crate::{content, ApiError, AppState};

mod page;
#[cfg(test)]
mod tests;

pub const BUNDLE_DOMAIN: &[u8] = b"beatscript-artist-publish-v1\n";
pub const AUDIO_DOMAIN: &str = "beatscript-artist-audio-v1";
/// The role a grant must carry to publish.
pub const ROLE: &str = "artist";
/// The licences an artist may declare: CC0 only for now (the site stores only Creative Commons material; tracks.rs's
/// publisher lane is cc0-only too).
pub const LICENCES: [&str; 1] = ["cc0"];
pub const CC0_IRI: &str = "https://creativecommons.org/publicdomain/zero/1.0/";
const MAX_BUNDLE: usize = 256 << 10;
const MAX_DRAFT: usize = 96 << 10;
/// `voice=` and `gate=` as the language says them (djlive ace.rs): checked here too when the receipt states the worker's
/// default because the line did not say one.
pub const VOICES: [&str; 4] = ["none", "male", "female", "duet"];
pub const GATES: [&str; 3] = ["key", "tempo", "key+tempo"];

// ---------- the grant ----------

/// `<data>/artists.json` (or `-artists <file>`): who may publish takes. Server-side config, never in the repository.
#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub artists: Vec<Artist>,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Artist {
    /// the path segment: `/a/<slug>`
    pub slug: String,
    /// the display name
    pub name: String,
    /// signing identities, as accounts name them: `ed25519:<64 hex>`
    pub keys: Vec<String>,
    /// `artist` lets the keys publish; an entry without it is listed nowhere and publishes nothing
    #[serde(default)]
    pub roles: Vec<String>,
    /// one or two plain sentences for the page
    #[serde(default)]
    pub about: String,
    /// links to the artist elsewhere (schema.org `sameAs`)
    #[serde(default)]
    pub same_as: Vec<String>,
    /// a file on the server (SVG or PNG) for the logo; none: a plain wordmark of the name
    #[serde(default)]
    pub logo: Option<PathBuf>,
}

pub fn is_slug(s: &str) -> bool {
    let b = s.as_bytes();
    (1..=32).contains(&b.len()) && b[0].is_ascii_alphanumeric() && b.iter().all(|c| matches!(c, b'a'..=b'z' | b'0'..=b'9' | b'-'))
}

/// The grants, checked: every key parses, no key is granted twice, every slug is a slug and unique.
#[derive(Clone, Debug, Default)]
pub struct Grants {
    pub artists: Vec<Artist>,
    by_key: HashMap<[u8; 32], usize>,
}

impl Grants {
    pub fn from_config(c: Config) -> Result<Grants, String> {
        let mut g = Grants::default();
        let mut slugs = HashSet::new();
        for a in c.artists {
            if !is_slug(&a.slug) {
                return Err(format!("artist slug {:?}: 1-32 of a-z, 0-9 and -", a.slug));
            }
            if !slugs.insert(a.slug.clone()) {
                return Err(format!("artist {} twice", a.slug));
            }
            if a.name.trim().is_empty() || !clean(&a.name, 80) || !clean(&a.about, 600) {
                return Err(format!("artist {}: a name (at most 80 characters) is needed", a.slug));
            }
            if !a.roles.iter().any(|r| r == ROLE) {
                continue;
            }
            for k in &a.keys {
                let Some(vk) = k.strip_prefix("ed25519:").and_then(parse_key) else {
                    return Err(format!("artist {}: key {k:?} is not ed25519:<64 hex>", a.slug));
                };
                if g.by_key.insert(*vk.as_bytes(), g.artists.len()).is_some() {
                    return Err(format!("key {k} is granted twice"));
                }
            }
            g.artists.push(a);
        }
        Ok(g)
    }

    pub fn load(path: &std::path::Path) -> Result<Grants, String> {
        let raw = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let c: Config = serde_json::from_slice(&raw).map_err(|e| format!("{}: {e}", path.display()))?;
        Grants::from_config(c)
    }

    pub fn by_slug(&self, slug: &str) -> Option<&Artist> {
        self.artists.iter().find(|a| a.slug == slug)
    }

    /// The artist a key is granted to (None: not an artist).
    pub fn of_key(&self, k: &VerifyingKey) -> Option<&Artist> {
        self.by_key.get(k.as_bytes()).map(|i| &self.artists[*i])
    }

    /// The artist an account id (`ed25519:<hex>`) is, for the MCP tool's refusal before anything is signed.
    pub fn of_uid(&self, uid: &str) -> Option<&Artist> {
        uid.strip_prefix("ed25519:").and_then(parse_key).and_then(|k| self.of_key(&k))
    }
}

/// The key that signed, if it is a granted artist's, and the artist; else the refusal (a key that is no artist's is
/// `403 not_artist`, however well it signs).
fn verify<'g>(g: &'g Grants, sent_key: &str, sig_hex: &str, msg: &[u8]) -> Result<&'g Artist, Refusal> {
    let Some(k) = parse_key(sent_key) else { return Err(refuse(401, "bad_key", "not an Ed25519 public key")) };
    let Some(a) = g.of_key(&k) else {
        return Err(refuse(403, "not_artist", "only a signing key this site grants the artist role may publish a program with a generated sample; every other such program stays private (`use restricted`)"));
    };
    let Ok(sb) = hex::decode(sig_hex.trim()) else { return Err(refuse(401, "bad_signature", "the signature is not hex")) };
    let Ok(sig) = Signature::from_slice(&sb) else { return Err(refuse(401, "bad_signature", "not an Ed25519 signature")) };
    k.verify_strict(msg, &sig).map_err(|_| refuse(401, "bad_signature", "the signature does not verify"))?;
    Ok(a)
}

// ---------- the bundle ----------

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Bundle {
    pub v: u32,
    /// unix seconds, when the artist signed it
    pub signed_at: i64,
    /// the artist's slug: the key must be granted to it
    pub artist: String,
    pub title: String,
    /// the program, canonical, as its CID is of (its `ace` line and `pin=` included)
    pub program: String,
    pub cid: String,
    /// the licence the artist declares for the take and the program: `cc0`
    pub licence: String,
    /// the take: the file the `ace` sample's `pin=` names
    pub audio: Audio,
    pub receipt: Receipt,
    /// a line or two about the take, shown on its page
    #[serde(default)]
    pub note: String,
}

/// How the take was made. Where the program's `ace` line says a value, the receipt must say the same; where the line leaves
/// it to the worker (steps, shift, voice ...), the receipt says what the worker used.
#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    /// the `ace` sample's name in the program
    pub sample: String,
    /// the line's request hash (djlive `AceClip::request`, hex)
    pub request: String,
    pub mode: String,
    /// what it was made from, as the line says it: `{"program": CID}`, `{"gen": "gen@7 acid seed=42"}`, `{"section": ..}` ...
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Value>,
    /// the prompt the model was given
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption: Option<String>,
    pub seed: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strength: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steps: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shift: Option<f64>,
    /// the beats of the source, `[from, to)`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crop: Option<[u32; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gate: Option<String>,
    /// the model's revision, as the worker reports it
    pub model_rev: String,
    /// which take was kept: its round (0: when the program was evaluated; a gate that passed no take, or `every`, adds one) and its
    /// index in the round, and the seed it was made with, `seed + takes * round + take` (djlive `AceClip::seed_of`)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub round: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub take: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub take_seed: Option<u64>,
    /// what the take measured (the gate's reading)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measured: Option<Measured>,
    /// how the take was mastered, if it was (the published file is the mastered one: `pin=` names it)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub master: Option<String>,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Measured {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bpm: Option<f64>,
}

/// The receipt fields a program's `ace` line may say, by the name the line's JSON (`AceClip::json`) gives them.
const STATED: [(&str, &str); 6] = [("strength", "strength"), ("steps", "steps"), ("shift", "shift"), ("crop", "crop"), ("voice", "voice"), ("gate", "gate")];

/// The program, compiled as the site compiles a shared text.
pub struct Compiled {
    pub canonical: String,
    pub cid: String,
    /// each `ace` sample, as `AceClip::json` gives it
    pub ace: Vec<Value>,
}

pub fn compile(text: &str) -> Result<Compiled, Refusal> {
    let env = beatscript_api::web_env();
    let chk = djlive::compile::check_with(text, &env.env());
    let Some(c) = chk.compiled else {
        let first = chk.diagnostics.iter().find(|d| d.is_error()).map_or_else(|| "it does not check".to_string(), |d| d.message.clone());
        return Err(refuse(422, "bad_program", format!("the program does not check: {first}")));
    };
    let ace = c.ace.iter().filter_map(|a| serde_json::from_str(&a.json().js_stringified()).ok()).collect();
    Ok(Compiled { canonical: c.text.clone(), cid: c.cid.clone(), ace })
}

fn num_eq(a: &Value, b: &Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) => (x - y).abs() < 1e-9,
        _ => a == b,
    }
}

fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w))),
        _ => num_eq(a, b),
    }
}

fn mismatch(field: &str, program: &Value, receipt: &Value) -> Refusal {
    let show = |v: &Value| if v.is_null() { "nothing".to_string() } else { v.to_string() };
    refuse(422, "receipt_mismatch", format!("the receipt's {field} is {}, but the program's ace line says {}", show(receipt), show(program)))
}

/// The receipt against the program's `ace` line: the sample, its request hash, mode, source, caption and seed always; the
/// stated params where the line says them. Ok(the line, as JSON).
pub fn check_receipt<'a>(c: &'a Compiled, r: &Receipt, audio_sha: &str) -> Result<&'a Value, Refusal> {
    let Some(clip) = c.ace.iter().find(|a| a["sample"] == r.sample.as_str()) else {
        let names: Vec<&str> = c.ace.iter().filter_map(|a| a["sample"].as_str()).collect();
        return Err(refuse(422, "receipt_mismatch", format!("the receipt names sample {:?}; the program's generated samples are {}", r.sample, names.join(", "))));
    };
    let pin = format!("sha256:{audio_sha}");
    if clip["pin"].as_str() != Some(pin.as_str()) {
        return Err(refuse(422, "pin_mismatch", format!("the take must be the file the line pins: `{}` says pin={}, the audio is {pin}", r.sample, clip["pin"])));
    }
    let rv = serde_json::to_value(r).unwrap_or(Value::Null);
    let get = |k: &str| rv.get(k).cloned().unwrap_or(Value::Null);
    for (field, key) in [("request", "request"), ("mode", "mode"), ("seed", "seed"), ("source", "source"), ("caption", "prompt")] {
        let (p, q) = (clip.get(key).cloned().unwrap_or(Value::Null), get(field));
        if !same(&p, &q) {
            return Err(mismatch(field, &p, &q));
        }
    }
    for (field, key) in STATED {
        let p = clip.get(key).cloned().unwrap_or(Value::Null);
        if !p.is_null() && !same(&p, &get(field)) {
            return Err(mismatch(field, &p, &get(field)));
        }
    }
    // the kept take: its seed follows from the line's seed and takes (seed + takes * round + take)
    if r.round.is_some() || r.take.is_some() || r.take_seed.is_some() {
        let takes = clip["takes"].as_u64().unwrap_or(1).max(1);
        let (round, take) = (u64::from(r.round.unwrap_or(0)), u64::from(r.take.unwrap_or(0)));
        if take >= takes {
            return Err(refuse(422, "receipt_mismatch", format!("the receipt keeps take {take}, but the line makes {takes} a round")));
        }
        let want = r.seed.wrapping_add(takes * round).wrapping_add(take);
        if r.take_seed.is_some_and(|s| s != want) {
            return Err(refuse(422, "receipt_mismatch", format!("the kept take's seed is {want} (seed + takes * round + take), not {}", r.take_seed.unwrap_or(0))));
        }
    }
    // what the worker used where the line said nothing: in range, as the line would have had to say it
    if r.steps.is_some_and(|s| !(1..=100).contains(&s)) || r.shift.is_some_and(|s| !(0.0..=10.0).contains(&s)) || r.strength.is_some_and(|s| !(0.0..=1.0).contains(&s)) {
        return Err(refuse(400, "bad_receipt", "steps is 1 to 100, shift 0 to 10, strength 0 to 1"));
    }
    if r.voice.as_deref().is_some_and(|v| !VOICES.contains(&v)) || r.gate.as_deref().is_some_and(|g| !GATES.contains(&g)) {
        return Err(refuse(400, "bad_receipt", format!("voice is one of {}; gate one of {}", VOICES.join(", "), GATES.join(", "))));
    }
    if r.crop.is_some_and(|[a, b]| b <= a) {
        return Err(refuse(400, "bad_receipt", "crop is [from, to) with to after from"));
    }
    let rev_ok = (1..=64).contains(&r.model_rev.len()) && r.model_rev.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'/' | b'@' | b':'));
    if !rev_ok {
        return Err(refuse(400, "bad_receipt", "model_rev is the model's revision (1-64 of letters, digits and ._-/@:)"));
    }
    if let Some(m) = &r.measured {
        if m.key.as_deref().is_some_and(|k| !clean(k, 32)) || m.bpm.is_some_and(|b| !(b.is_finite() && (20.0..=400.0).contains(&b))) {
            return Err(refuse(400, "bad_receipt", "measured: a key of at most 32 characters, a bpm of 20 to 400"));
        }
    }
    if r.master.as_deref().is_some_and(|m| !clean(m, 200)) || !clean(&r.sample, 64) {
        return Err(refuse(400, "bad_receipt", "master is at most 200 characters"));
    }
    Ok(clip)
}

/// The source a take was made from, when it is a stored program: its CID.
pub fn source_program(r: &Receipt) -> Option<&str> {
    r.source.as_ref().and_then(|s| s.get("program")).and_then(Value::as_str)
}

/// Everything checked of a signed bundle, `who` the artist the key is granted to. Ok(the program, compiled).
pub fn check_bundle(b: &Bundle, who: &Artist, max_file: u64, max_program: usize) -> Result<Compiled, Refusal> {
    if b.v != 1 {
        return Err(refuse(400, "bad_version", "bundle v must be 1"));
    }
    if b.artist != who.slug {
        return Err(refuse(403, "wrong_artist", format!("this key publishes as {}, not {}", who.slug, b.artist)));
    }
    if b.title.trim().is_empty() || !clean(&b.title, 200) || !clean(&b.note, 2000) {
        return Err(refuse(400, "bad_bundle", "a title (at most 200 characters, no controls) is needed; a note is at most 2000"));
    }
    if !LICENCES.contains(&b.licence.as_str()) {
        return Err(refuse(422, "licence_refused", format!("licence {:?}: an artist publishes under {} (the site stores only Creative Commons material)", b.licence, LICENCES.join(", "))));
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
    if b.program.len() > max_program {
        return Err(refuse(413, "too_large", format!("the program is {} bytes; the limit is {max_program}", b.program.len())));
    }
    let c = compile(&b.program)?;
    if c.canonical != b.program {
        return Err(refuse(422, "not_canonical", "the program must be sent as its canonical text (POST /api/artist/draft gives it)"));
    }
    if c.cid != b.cid {
        return Err(refuse(422, "cid_mismatch", format!("that text is program {}, not {}", c.cid, b.cid)));
    }
    if c.ace.is_empty() {
        return Err(refuse(422, "no_ace", "the program has no generated sample: share it through the ordinary path"));
    }
    check_receipt(&c, &b.receipt, &a.sha256)?;
    Ok(c)
}

/// The envelope's signature (by a granted key) and the bundle it carries.
pub fn open_envelope<'g>(g: &'g Grants, env: &Envelope) -> Result<(&'g Artist, Bundle), Refusal> {
    if env.v != 1 {
        return Err(refuse(400, "bad_version", "envelope v must be 1"));
    }
    let raw = base64::engine::general_purpose::STANDARD.decode(env.bundle.trim()).map_err(|_| refuse(400, "bad_bundle", "bundle is not base64"))?;
    let mut msg = BUNDLE_DOMAIN.to_vec();
    msg.extend_from_slice(&raw);
    let who = verify(g, &env.key, &env.sig, &msg)?;
    let b: Bundle = serde_json::from_slice(&raw).map_err(|e| refuse(400, "bad_bundle", format!("bundle: {e}")))?;
    Ok((who, b))
}

/// The unsigned bundle for a program and its take: the canonical text, the CID and the receipt read off the `ace` line the
/// take's sha256 is pinned in. The client adds what the line cannot say (the model revision, what the take measured, how
/// it was mastered), then signs.
pub fn draft(text: &str, audio: Audio, artist: &str, title: &str, model_rev: &str, max_program: usize) -> Result<Value, Refusal> {
    if text.len() > max_program {
        return Err(refuse(413, "too_large", format!("the program is {} bytes; the limit is {max_program}", text.len())));
    }
    if !is_sha256(&audio.sha256) {
        return Err(refuse(400, "bad_audio", "audio.sha256 must be 64 lowercase hex digits"));
    }
    let c = compile(text)?;
    let pin = format!("sha256:{}", audio.sha256);
    let Some(clip) = c.ace.iter().find(|a| a["pin"].as_str() == Some(pin.as_str())) else {
        return Err(refuse(422, "pin_mismatch", format!("no generated sample of the program says pin=\"{pin}\": pin the take first")));
    };
    let s = |k: &str| clip.get(k).filter(|v| !v.is_null()).cloned();
    let r = Receipt {
        sample: clip["sample"].as_str().unwrap_or("").into(),
        request: clip["request"].as_str().unwrap_or("").into(),
        mode: clip["mode"].as_str().unwrap_or("").into(),
        source: s("source"),
        caption: s("prompt").and_then(|v| v.as_str().map(str::to_string)),
        seed: clip["seed"].as_u64().unwrap_or(0),
        strength: s("strength").and_then(|v| v.as_f64()),
        steps: s("steps").and_then(|v| v.as_u64()).map(|v| v as u32),
        shift: s("shift").and_then(|v| v.as_f64()),
        crop: s("crop").and_then(|v| serde_json::from_value(v).ok()),
        voice: s("voice").and_then(|v| v.as_str().map(str::to_string)),
        gate: s("gate").and_then(|v| v.as_str().map(str::to_string)),
        model_rev: model_rev.into(),
        round: None,
        take: None,
        take_seed: None,
        measured: None,
        master: None,
    };
    let b = Bundle { v: 1, signed_at: 0, artist: artist.into(), title: title.into(), program: c.canonical.clone(), cid: c.cid.clone(), licence: "cc0".into(), audio, receipt: r, note: String::new() };
    Ok(json!({"bundle": b, "cid": c.cid, "sample": clip["sample"], "sign": {"domain": String::from_utf8_lossy(BUNDLE_DOMAIN), "how": "set signed_at (unix seconds) and anything the line cannot say (receipt.model_rev, measured, master; note), serialise the bundle, sign domain + those exact bytes with the artist's Ed25519 key, POST {v:1,key,sig,bundle:base64} to /api/artist/publish, then PUT the audio to /api/artist/audio/<sha256>"}}))
}

// ---------- the store ----------

/// What is kept for a take, `<tracks>/artists/<sha256>.json`.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Record {
    pub sha256: String,
    pub artist: String,
    pub envelope: Envelope,
    pub bundle: Bundle,
    /// the source program's licence on this site when the take was published: `cc0`, or `unheld` (the site does not hold it:
    /// the artist's declaration stands), or `none` (not made from a stored program)
    pub source_licence: String,
    pub published_at: i64,
    pub updated_at: i64,
}

/// A program CID's licence on this site, from its stored lineage (`cc0`, `licensed`, `nfd`, or `unknown` when not held).
pub type LicenceOf = Arc<dyn Fn(&str) -> String + Send + Sync>;

/// The source a take was made from, when it is a program this site holds, must be CC0 here; one the site does not hold rests on
/// the artist's declaration (`unheld`); a take not made from a stored program has none to look up (`none`).
pub fn source_gate(r: &Receipt, licence_of: &LicenceOf) -> Result<String, Refusal> {
    let Some(cid) = source_program(r) else { return Ok("none".into()) };
    match licence_of(cid).as_str() {
        "cc0" => Ok("cc0".into()),
        "unknown" => Ok("unheld".into()),
        other => Err(refuse(422, "source_licence", format!("the take is made from program {cid}, which this site holds as {other}: only a CC0 source may be published"))),
    }
}

pub struct Artists {
    dir: PathBuf,
    grants: Grants,
    max_file: u64,
    max_total: u64,
    max_program: usize,
    origin: String,
    licence_of: std::sync::RwLock<LicenceOf>,
    write: Mutex<()>,
    uploading: Mutex<HashSet<String>>,
    /// each published program's CID, to its take's sha256 (for `/p/<CID>`)
    cids: std::sync::RwLock<HashMap<String, String>>,
}

impl Artists {
    pub fn new(dir: PathBuf, grants: Grants, max_file: u64, max_total: u64, max_program: usize, origin: &str) -> std::io::Result<Artists> {
        for d in ["artists", "audio", "tmp"] {
            std::fs::create_dir_all(dir.join(d))?;
        }
        let unheld: LicenceOf = Arc::new(|_: &str| "unknown".to_string());
        Ok(Artists {
            dir,
            grants,
            max_file,
            max_total,
            max_program,
            origin: origin.trim_end_matches('/').to_string(),
            licence_of: std::sync::RwLock::new(unheld),
            write: Mutex::new(()),
            uploading: Mutex::new(HashSet::new()),
            cids: Default::default(),
        })
        .map(|a| {
            let idx: HashMap<String, String> = a.grants.artists.iter().flat_map(|x| a.takes(&x.slug)).map(|r| (r.bundle.cid.clone(), r.sha256.clone())).collect();
            *a.cids.write().unwrap() = idx;
            a
        })
    }

    pub fn set_licence_of(&self, f: LicenceOf) {
        *self.licence_of.write().unwrap() = f;
    }

    pub fn grants(&self) -> &Grants {
        &self.grants
    }

    /// Whether any artist is granted (the MCP tool is listed only then).
    pub fn enabled(&self) -> bool {
        !self.grants.artists.is_empty()
    }

    pub fn max_program(&self) -> usize {
        self.max_program
    }

    fn rec_path(&self, sha: &str) -> PathBuf {
        self.dir.join("artists").join(format!("{sha}.json"))
    }
    pub fn audio_path(&self, sha: &str) -> PathBuf {
        self.dir.join("audio").join(sha)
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

    /// An artist's takes whose audio is here, newest first.
    pub fn takes(&self, slug: &str) -> Vec<Record> {
        let mut out: Vec<Record> = std::fs::read_dir(self.dir.join("artists"))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().to_str().and_then(|n| n.strip_suffix(".json")).map(str::to_string))
            .filter_map(|sha| self.record(&sha))
            .filter(|r| r.artist == slug && self.has_audio(&r.sha256))
            .collect();
        out.sort_by(|a, b| b.published_at.cmp(&a.published_at).then(a.sha256.cmp(&b.sha256)));
        out
    }

    /// The page of the take a published program is the program of (for `/p/<CID>`), once its audio is here.
    pub fn take_url_of_cid(&self, cid: &str) -> Option<String> {
        let sha = self.cids.read().unwrap().get(cid).cloned()?;
        self.record(&sha).filter(|r| r.bundle.cid == cid && self.has_audio(&r.sha256) && self.grants.by_slug(&r.artist).is_some()).map(|r| self.take_url(&r))
    }

    pub fn take_url(&self, r: &Record) -> String {
        format!("{}/a/{}/{}", self.origin, r.artist, r.sha256)
    }

    fn audio_bytes_used(&self) -> u64 {
        std::fs::read_dir(self.dir.join("audio")).into_iter().flatten().flatten().filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum()
    }

    fn write_atomic(&self, path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
        let tmp = self.dir.join("tmp").join(format!("{}.{}", path.file_name().unwrap().to_string_lossy(), std::process::id()));
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(&tmp, path)
    }

    /// Step 1: a signed bundle. Ok((status, answer)).
    pub fn publish(&self, body: &[u8], now: i64) -> Result<(u16, Value), Refusal> {
        if !self.enabled() {
            return Err(refuse(404, "not_found", "no artist is granted on this server"));
        }
        let env: Envelope = serde_json::from_slice(body).map_err(|e| refuse(400, "bad_envelope", format!("envelope: {e}")))?;
        let (who, b) = open_envelope(&self.grants, &env)?;
        if (now - b.signed_at).abs() > SKEW {
            return Err(refuse(401, "stale_signature", format!("signed_at is more than {SKEW} s from the server's clock")));
        }
        check_bundle(&b, who, self.max_file, self.max_program)?;
        let source_licence = source_gate(&b.receipt, &self.licence_of.read().unwrap().clone())?;
        let sha = b.audio.sha256.clone();
        let _w = self.write.lock().unwrap();
        let old = self.record(&sha);
        if let Some(o) = &old {
            if o.artist != b.artist {
                return Err(refuse(409, "audio_taken", "this audio is another artist's take"));
            }
            if o.bundle.signed_at >= b.signed_at {
                if o.envelope.bundle == env.bundle {
                    return Ok((200, self.answer(&sha, false)));
                }
                return Err(refuse(409, "stale_bundle", "a newer bundle for this take is already published"));
            }
            if o.bundle.audio.bytes != b.audio.bytes || o.bundle.audio.mime != b.audio.mime {
                return Err(refuse(409, "audio_mismatch", "this take was published with another size or type"));
            }
        }
        if !self.has_audio(&sha) && self.audio_bytes_used() + b.audio.bytes > self.max_total {
            return Err(refuse(507, "tracks_full", "the tracks store is full"));
        }
        let rec = Record {
            sha256: sha.clone(),
            artist: b.artist.clone(),
            envelope: env,
            bundle: b,
            source_licence,
            published_at: old.as_ref().map_or(now, |o| o.published_at),
            updated_at: now,
        };
        self.write_atomic(&self.rec_path(&sha), &serde_json::to_vec_pretty(&rec).unwrap()).map_err(|e| refuse(500, "internal", e.to_string()))?;
        self.cids.write().unwrap().insert(rec.bundle.cid.clone(), sha.clone());
        Ok((if old.is_some() { 200 } else { 201 }, self.answer(&sha, old.is_none())))
    }

    fn answer(&self, sha: &str, created: bool) -> Value {
        let r = self.record(sha);
        json!({
            "sha256": sha,
            "created": created,
            "needs_audio": !self.has_audio(sha),
            "audio_put": format!("{}/api/artist/audio/{sha}", self.origin),
            "url": r.as_ref().map(|r| self.take_url(r)),
            "artist": r.as_ref().map(|r| format!("{}/a/{}", self.origin, r.artist)),
            "licence": r.as_ref().map(|r| r.bundle.licence.clone()),
            "cid": r.as_ref().map(|r| r.bundle.cid.clone()),
        })
    }

    /// Step 2's checks before a byte is read: a granted key's signature, and an accepted bundle of that artist naming the audio.
    pub fn audio_gate(&self, sha: &str, h: &HeaderMap, now: i64) -> Result<Record, Refusal> {
        if !self.enabled() {
            return Err(refuse(404, "not_found", "no artist is granted on this server"));
        }
        let hv = |n: &str| h.get(n).and_then(|v| v.to_str().ok()).unwrap_or("").trim().to_string();
        let ts: i64 = hv("x-publish-time").parse().map_err(|_| refuse(401, "bad_signature", "X-Publish-Time is unix seconds"))?;
        let who = verify(&self.grants, &hv("x-publish-key"), &hv("x-publish-sig"), format!("{AUDIO_DOMAIN}\n{sha}\n{ts}").as_bytes())?;
        if (now - ts).abs() > SKEW {
            return Err(refuse(401, "stale_signature", format!("X-Publish-Time is more than {SKEW} s from the server's clock")));
        }
        if !is_sha256(sha) {
            return Err(refuse(400, "bad_audio", "the path names a sha256 (64 lowercase hex digits)"));
        }
        let Some(rec) = self.record(sha) else { return Err(refuse(409, "no_bundle", "publish the signed bundle that names this take first")) };
        if rec.artist != who.slug {
            return Err(refuse(403, "wrong_artist", "this take is another artist's"));
        }
        Ok(rec)
    }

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
            return Err(refuse(409, "busy", "this take is being uploaded"));
        }
        let r = tracks::store_audio(&self.dir, &sha, want, &rec.bundle.audio.mime, body).await;
        self.uploading.lock().unwrap().remove(&sha);
        r?;
        Ok((201, self.answer(&sha, true)))
    }

    /// `/api/artists`, `/a/<slug>.json`: an artist and their takes, as data.
    pub fn artist_json(&self, a: &Artist) -> Value {
        let takes: Vec<Value> = self.takes(&a.slug).iter().map(|r| self.take_json(r)).collect();
        json!({"slug": a.slug, "name": a.name, "about": a.about, "url": format!("{}/a/{}", self.origin, a.slug), "logo": format!("{}/a/{}/logo.svg", self.origin, a.slug), "same_as": a.same_as, "tracks": takes})
    }

    pub fn take_json(&self, r: &Record) -> Value {
        let b = &r.bundle;
        json!({"sha256": r.sha256, "title": b.title, "artist": r.artist, "url": self.take_url(r),
            "audio": format!("{}/a/{}/{}/audio", self.origin, r.artist, r.sha256), "mime": b.audio.mime, "seconds": b.audio.seconds,
            "licence": b.licence, "licence_url": CC0_IRI, "cid": b.cid, "program": b.program, "receipt": b.receipt, "note": b.note,
            "source_licence": r.source_licence, "published_at": crate::feedback::rfc3339(r.published_at)})
    }
}

// ---------- routes ----------

type St = State<Arc<Artists>>;

pub fn routes(app: &AppState) -> Router {
    let cfg = &app.cfg;
    let dir: PathBuf = cfg.flag("tracks", &cfg.data_dir().join("tracks").to_string_lossy()).into();
    let path: PathBuf = cfg.flag("artists", &cfg.data_dir().join("artists.json").to_string_lossy()).into();
    let grants = if path.is_file() {
        Grants::load(&path).unwrap_or_else(|e| {
            eprintln!("beatscript-serve: artists: {e}: no artist is granted");
            Grants::default()
        })
    } else {
        Grants::default()
    };
    let max_file = (cfg.flag_num("tracks-max-file-mb", 200).max(1) as u64) << 20;
    let max_total = (cfg.flag_num("tracks-max-mb", 10240).max(1) as u64) << 20;
    // a published program is canonical text with its ace line: the site's program limit, at least 16 KiB
    let max_program = cfg.max_program_bytes.max(16384);
    let a = Arc::new(Artists::new(dir, grants, max_file, max_total, max_program, &cfg.public_url).expect("tracks dir"));
    let lin = crate::lineage(app);
    a.set_licence_of(Arc::new(move |cid: &str| tracks::licence_from(&lin, cid).state));
    let _ = app.artists.set(a.clone());
    Router::new()
        .route("/api/artist/publish", any(publish))
        .route("/api/artist/audio/{sha}", any(put_audio))
        .route("/api/artist/draft", any(draft_route))
        .route("/api/artists", get(list))
        .route("/a/{name}", get(artist_page))
        .route("/a/{slug}/{name}", get(take_page))
        .route("/a/{slug}/{sha}/audio", get(audio))
        .route("/artists.css", get(css))
        .with_state(a)
}

fn now() -> i64 {
    crate::feedback::unix_now()
}

async fn publish(State(a): St, req: Request) -> Response<Body> {
    if req.method() != Method::POST {
        return ApiError::new(405, "method_not_allowed", "POST a signed bundle").response();
    }
    let body = match axum::body::to_bytes(req.into_body(), MAX_BUNDLE).await {
        Ok(b) => b,
        Err(_) => return ApiError::new(413, "too_large", format!("a bundle is at most {MAX_BUNDLE} bytes")).response(),
    };
    // compiling the program and the licence lookup: off the async threads
    match tokio::task::spawn_blocking(move || a.publish(&body, now())).await {
        Ok(Ok((s, v))) => reply(s, v),
        Ok(Err(e)) => ApiError::from(e).response(),
        Err(e) => ApiError::internal(e.to_string()).response(),
    }
}

async fn put_audio(State(a): St, UrlPath(sha): UrlPath<String>, req: Request) -> Response<Body> {
    if req.method() != Method::PUT {
        return ApiError::new(405, "method_not_allowed", "PUT the take").response();
    }
    let rec = match a.audio_gate(&sha, req.headers(), now()) {
        Ok(r) => r,
        Err(e) => return ApiError::from(e).response(),
    };
    let len = req.headers().get(header::CONTENT_LENGTH).and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok());
    match a.put_audio(&rec, len, req.into_body()).await {
        Ok((s, v)) => reply(s, v),
        Err(e) => ApiError::from(e).response(),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DraftReq {
    pub program: String,
    pub audio: Audio,
    pub artist: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub model_rev: String,
}

async fn draft_route(State(a): St, req: Request) -> Response<Body> {
    if req.method() != Method::POST {
        return ApiError::new(405, "method_not_allowed", "POST {program, audio, artist, title, model_rev}").response();
    }
    if !a.enabled() {
        return ApiError::new(404, "not_found", "no artist is granted on this server").response();
    }
    let body = match axum::body::to_bytes(req.into_body(), MAX_DRAFT).await {
        Ok(b) => b,
        Err(_) => return ApiError::new(413, "too_large", format!("a draft request is at most {MAX_DRAFT} bytes")).response(),
    };
    let d: DraftReq = match serde_json::from_slice(&body) {
        Ok(d) => d,
        Err(e) => return ApiError::new(400, "bad_request", format!("draft: {e}")).response(),
    };
    if a.grants.by_slug(&d.artist).is_none() {
        return ApiError::new(404, "not_artist", format!("{:?} is no artist on this site", d.artist)).response();
    }
    let max = a.max_program;
    match tokio::task::spawn_blocking(move || draft(&d.program, d.audio, &d.artist, &d.title, &d.model_rev, max)).await {
        Ok(Ok(v)) => reply(200, v),
        Ok(Err(e)) => ApiError::from(e).response(),
        Err(e) => ApiError::internal(e.to_string()).response(),
    }
}

async fn list(State(a): St) -> Response<Body> {
    let v = tokio::task::spawn_blocking(move || a.grants.artists.iter().map(|x| a.artist_json(x)).collect::<Vec<Value>>()).await.unwrap_or_default();
    reply(200, json!({"artists": v}))
}

async fn artist_page(State(a): St, UrlPath(name): UrlPath<String>, req: Request) -> Response<Body> {
    let (slug, fmt) = match (name.strip_suffix(".jsonld"), name.strip_suffix(".json")) {
        (Some(s), _) => (s.to_string(), "ld"),
        (_, Some(s)) => (s.to_string(), "json"),
        _ => (name.clone(), "html"),
    };
    let Some(artist) = a.grants.by_slug(&slug).cloned() else { return ApiError::new(404, "not_found", "no such artist").response() };
    let (m, h) = (req.method().clone(), req.headers().clone());
    let a2 = a.clone();
    let body = tokio::task::spawn_blocking(move || {
        let takes = a2.takes(&artist.slug);
        match fmt {
            "json" => (serde_json::to_string_pretty(&a2.artist_json(&artist)).unwrap() + "\n", "application/json; charset=utf-8"),
            "ld" => (serde_json::to_string_pretty(&page::artist_ld(&a2.origin, &artist, &takes)).unwrap() + "\n", "application/ld+json; charset=utf-8"),
            _ => (page::artist(&a2.origin, &artist, &takes), "text/html; charset=utf-8"),
        }
    })
    .await;
    match body {
        Ok((b, ct)) => text_reply(&m, &h, ct, b),
        Err(e) => ApiError::internal(e.to_string()).response(),
    }
}

async fn take_page(State(a): St, UrlPath((slug, name)): UrlPath<(String, String)>, req: Request) -> Response<Body> {
    let Some(artist) = a.grants.by_slug(&slug).cloned() else { return ApiError::new(404, "not_found", "no such artist").response() };
    if name == "logo.svg" || name == "logo.png" {
        return logo(&artist, &name);
    }
    let (sha, json) = match name.strip_suffix(".json") {
        Some(s) => (s.to_string(), true),
        None => (name.clone(), false),
    };
    let Some(r) = a.record(&sha).filter(|r| r.artist == slug && a.has_audio(&r.sha256)) else {
        return ApiError::new(404, "not_found", "no such take").response();
    };
    if json {
        let mut v = serde_json::to_value(&r).unwrap();
        v["bundle_signed"] = json!({"domain": String::from_utf8_lossy(BUNDLE_DOMAIN), "note": "sig is Ed25519 over domain + base64-decoded bundle, by envelope.key, a key this site grants the artist role"});
        return text_reply(req.method(), req.headers(), "application/json; charset=utf-8", serde_json::to_string_pretty(&v).unwrap() + "\n");
    }
    text_reply(req.method(), req.headers(), "text/html; charset=utf-8", page::take(&a.origin, &artist, &r))
}

fn logo(artist: &Artist, name: &str) -> Response<Body> {
    let (bytes, ct): (Vec<u8>, &'static str) = match artist.logo.as_ref().and_then(|p| std::fs::read(p).ok().map(|b| (p.clone(), b))) {
        Some((p, b)) if p.extension().is_some_and(|e| e == "png") && b.starts_with(b"\x89PNG") => (b, "image/png"),
        Some((p, b)) if p.extension().is_some_and(|e| e == "svg") => (b, "image/svg+xml"),
        _ if name == "logo.svg" => (page::wordmark(&artist.name).into_bytes(), "image/svg+xml"),
        _ => return ApiError::new(404, "not_found", "no such logo").response(),
    };
    Response::builder()
        .header(header::CONTENT_TYPE, ct)
        .header(header::CACHE_CONTROL, "public, max-age=3600")
        // an SVG is an image here, never a document
        .header("content-security-policy", "default-src 'none'")
        .body(Body::from(bytes))
        .unwrap()
}

async fn audio(State(a): St, UrlPath((slug, sha)): UrlPath<(String, String)>, req: Request) -> Response<Body> {
    let Some(r) = a.record(&sha).filter(|r| r.artist == slug && a.has_audio(&r.sha256)) else {
        return ApiError::new(404, "not_found", "no such take").response();
    };
    let Ok(f) = std::fs::File::open(a.audio_path(&sha)) else { return ApiError::new(404, "not_found", "no such take").response() };
    let size = f.metadata().map(|m| m.len()).unwrap_or(0);
    let mut h = HeaderMap::new();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_str(&r.bundle.audio.mime).unwrap());
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=31536000, immutable"));
    h.insert(header::ETAG, HeaderValue::from_str(&format!("\"{sha}\"")).unwrap());
    if r.bundle.licence == "cc0" {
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
