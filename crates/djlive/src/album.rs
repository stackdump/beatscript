//! Albums: `album "Title" by "Artist" { note "..."  play <cid> "a note"  ... }` is a set with a head (docs/beatscript/album.md).
//! It plays as its set does (set.rs: one timeline, track after track, a `mix` where one is written); what it adds is what an
//! album is for: the title, the artist and the notes (canonical, so in the CID: an edited note is a new version, dated and
//! pinned), and the **provenance** of every track, which this module derives from the tracks themselves.
//!
//! Each fact says how it is known, so a reader can tell a fact from a claim:
//!
//! - `derived`: worked out here from the text (a track's CID is the CID of its text; a generator call is the program the
//!   generator prints for it; a sample's rights are what its line says);
//! - `record`: what the host has on record for the program (the store's licence and visibility, [`crate::env::Snippets::license`]);
//! - `claim`: what a header line of the track says of itself (`#! author:`, `#! license:`, `#! forked-from:`): said, not checked;
//! - `unknown`: nothing here says. Never guessed, never CC0 by default.
//!
//! The rule for sharing (the server stores only Creative Commons programs): an album is **public** only when every track is
//! here, is a program whose licence is known and Creative Commons, and uses nothing restricted. Otherwise `check` says it is
//! private, and why, by track number: never a private track's title.
//!
//! Pure, like the rest of the crate.

use djengine::json::{JsonObject, JsonValue};

use crate::ast::AlbumHead;

/// The header keys of a track's text an album reports as its claims about itself.
pub const CLAIM_KEYS: [&str; 6] = ["name", "author", "license", "forked-from", "generator", "visibility"];

/// One source a track uses (a sample, a spoken sample, a generator call, a borrowed program, a theme).
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    /// `sample`, `speech`, `call`, `borrowed`, `vendored`.
    pub kind: &'static str,
    pub name: String,
    /// The CID it resolves to, when known.
    pub cid: Option<String>,
    /// Its rights as its line says (`cc0`, `restricted-private`), or the speech model's voice; None: not said.
    pub license: Option<String>,
}

/// One track of an album, as the album reports it.
#[derive(Clone, Debug, PartialEq)]
pub struct AlbumTrack {
    /// 1-based, in the album's order (a missing track keeps its number).
    pub n: usize,
    /// The exact version: the CID the album pins. Derived (the pin is the CID of the text).
    pub cid: String,
    /// What the host calls it (a stored program's name), else None: the page shows the short CID.
    pub title: Option<String>,
    /// The album's note on it (canonical).
    pub note: Option<String>,
    /// The host has its text: false for a track the album plays on without.
    pub here: bool,
    /// Where it starts on the album's timeline and how long it plays, in bars (None when it is not here).
    pub start: Option<u32>,
    pub bars: Option<u32>,
    /// Who or what made it, as far as this text knows: `generator` (the track is a generator call: derived), else `unknown`
    /// (a host with a record refines it: a person, a model, mixed).
    pub made_by: &'static str,
    /// The generator call and generator version, for a generated track.
    pub call: Option<String>,
    pub generator: Option<String>,
    /// The licence (SPDX id) and how it is known: `record`, `claim` or `unknown` (the id is None).
    pub license: Option<String>,
    pub license_how: &'static str,
    /// The host's record says the program is not public.
    pub private_record: bool,
    /// It uses a restricted sound (a sample with no open licence).
    pub restricted: bool,
    pub sources: Vec<Source>,
    /// The track's own header lines among [`CLAIM_KEYS`], as written: claims.
    pub claims: Vec<(String, String)>,
}

impl AlbumTrack {
    /// Why the track keeps the album from being public, if it does: by number, never by title.
    pub fn private_reason(&self) -> Option<String> {
        let n = self.n;
        if !self.here {
            return Some(format!("track {n} is not here, so its licence cannot be checked"));
        }
        if self.restricted {
            return Some(format!("track {n} uses a restricted sound"));
        }
        if self.private_record || self.claims.iter().any(|(k, v)| k == "visibility" && !v.trim().eq_ignore_ascii_case("public")) {
            return Some(format!("track {n} is private"));
        }
        match self.license.as_deref().map(djengine::rights::License::parse) {
            None => Some(format!("track {n}'s licence is not known here")),
            Some(Some(djengine::rights::License::Cc0 | djengine::rights::License::CcBy4)) => None,
            Some(_) => Some(format!("track {n} is {}, not Creative Commons", self.license.as_deref().unwrap_or("?"))),
        }
    }

    pub fn to_json(&self) -> JsonValue {
        let opt = |v: &Option<String>| v.clone().map_or(JsonValue::Null, JsonValue::str);
        let mut made = JsonObject::new();
        made.set("by", JsonValue::str(self.made_by));
        made.set("how", JsonValue::str(if self.made_by == "unknown" { "unknown" } else { "derived" }));
        if let Some(c) = &self.call {
            made.set("call", JsonValue::str(c.clone()));
        }
        if let Some(g) = &self.generator {
            made.set("generator", JsonValue::str(g.clone()));
        }
        let mut lic = JsonObject::new();
        lic.set("id", opt(&self.license));
        lic.set("how", JsonValue::str(self.license_how));
        let sources: Vec<JsonValue> = self
            .sources
            .iter()
            .map(|s| {
                let mut o = JsonObject::new();
                o.set("kind", JsonValue::str(s.kind));
                o.set("name", JsonValue::str(s.name.clone()));
                o.set("cid", opt(&s.cid));
                o.set("license", opt(&s.license));
                JsonValue::Object(o)
            })
            .collect();
        let claims: Vec<JsonValue> = self
            .claims
            .iter()
            .map(|(k, v)| {
                let mut o = JsonObject::new();
                o.set("key", JsonValue::str(k.clone()));
                o.set("value", JsonValue::str(v.clone()));
                JsonValue::Object(o)
            })
            .collect();
        let mut o = JsonObject::new();
        o.set("n", JsonValue::int(self.n as i64));
        o.set("cid", JsonValue::str(self.cid.clone()));
        o.set("title", opt(&self.title));
        o.set("note", opt(&self.note));
        o.set("here", self.here.into());
        o.set("start", self.start.map_or(JsonValue::Null, |b| JsonValue::int(i64::from(b))));
        o.set("bars", self.bars.map_or(JsonValue::Null, |b| JsonValue::int(i64::from(b))));
        o.set("made", JsonValue::Object(made));
        o.set("license", JsonValue::Object(lic));
        o.set("restricted", self.restricted.into());
        o.set("sources", JsonValue::Array(sources));
        o.set("claims", JsonValue::Array(claims));
        o.set("public", self.private_reason().is_none().into());
        JsonValue::Object(o)
    }
}

/// What `check` says of an album: its head, its tracks with their provenance, its licences and whether it may be shared.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct AlbumReport {
    pub title: String,
    pub artist: Option<String>,
    pub note: Option<String>,
    pub tracks: Vec<AlbumTrack>,
    /// The album text's own header claims (`#! forked-from:` its parent album, `#! license:` of the selection and the notes,
    /// `#! author:`).
    pub claims: Vec<(String, String)>,
}

impl AlbumReport {
    pub fn new(head: &AlbumHead, src: &str) -> AlbumReport {
        AlbumReport { title: head.title.clone(), artist: head.artist.clone(), note: head.note.clone(), tracks: Vec::new(), claims: claims_of(src) }
    }

    /// Every reason the album is not public, in track order (empty: it may be stored and shared).
    pub fn private_reasons(&self) -> Vec<String> {
        self.tracks.iter().filter_map(AlbumTrack::private_reason).collect()
    }

    pub fn public(&self) -> bool {
        self.private_reasons().is_empty()
    }

    /// The licences of the tracks, each once, in track order (`unknown` for a track whose licence is not known here).
    pub fn licenses(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for t in &self.tracks {
            let id = t.license.clone().unwrap_or_else(|| "unknown".to_string());
            if !out.contains(&id) {
                out.push(id);
            }
        }
        out
    }

    /// The sentence `check` says of a private album: what it may still do, and the reasons.
    pub fn private_note(&self) -> Option<String> {
        let r = self.private_reasons();
        if r.is_empty() {
            return None;
        }
        let shown: Vec<&str> = r.iter().take(4).map(String::as_str).collect();
        let more = if r.len() > shown.len() { format!(" (and {} more)", r.len() - shown.len()) } else { String::new() };
        Some(format!("this album is private: it plays here and on your own devices, and is not stored or shared publicly: {}{more}", shown.join("; ")))
    }

    pub fn to_json(&self) -> JsonValue {
        let mut o = JsonObject::new();
        o.set("title", JsonValue::str(self.title.clone()));
        o.set("artist", self.artist.clone().map_or(JsonValue::Null, JsonValue::str));
        o.set("note", self.note.clone().map_or(JsonValue::Null, JsonValue::str));
        o.set("tracks", JsonValue::Array(self.tracks.iter().map(AlbumTrack::to_json).collect()));
        let lic = self.licenses();
        o.set("licenses", JsonValue::Array(lic.iter().cloned().map(JsonValue::str).collect()));
        o.set("mixed_licenses", (lic.len() > 1).into());
        o.set("missing", JsonValue::int(self.tracks.iter().filter(|t| !t.here).count() as i64));
        o.set("public", self.public().into());
        o.set("private", JsonValue::Array(self.private_reasons().into_iter().map(JsonValue::str).collect()));
        o.set(
            "claims",
            JsonValue::Array(
                self.claims
                    .iter()
                    .map(|(k, v)| {
                        let mut c = JsonObject::new();
                        c.set("key", JsonValue::str(k.clone()));
                        c.set("value", JsonValue::str(v.clone()));
                        JsonValue::Object(c)
                    })
                    .collect(),
            ),
        );
        JsonValue::Object(o)
    }
}

/// The header lines of `text` among [`CLAIM_KEYS`], as written.
pub fn claims_of(text: &str) -> Vec<(String, String)> {
    crate::linked::header_lines(text).into_iter().filter(|h| CLAIM_KEYS.contains(&h.key.as_str()) && !h.value.is_empty()).map(|h| (h.key, h.value)).collect()
}

/// The sources a compiled track uses: its samples (with the rights their lines say), its spoken samples (the speech model's
/// voice), and what its text calls, borrows or vendored (refs.rs).
pub fn sources_of(comp: &crate::compile::Compiled, text: &str) -> Vec<Source> {
    let mut out = Vec::new();
    for a in &comp.rights.assets {
        out.push(Source { kind: "sample", name: a.label(), cid: None, license: Some(a.rights.id().to_string()) });
    }
    for s in &comp.speech {
        out.push(Source { kind: "speech", name: s.name.clone(), cid: None, license: Some(format!("voice {}", s.voice.name)) });
    }
    for b in crate::refs::based_on(text, &crate::refs::from_lines(text).into_iter().map(|l| format!("from: {l}")).collect::<Vec<_>>()) {
        let kind = match b.how {
            "called" => "call",
            "vendored" => "vendored",
            _ => "borrowed",
        };
        out.push(Source { kind, name: b.call, cid: b.cid, license: None });
    }
    out
}

/// Is `s` a whole program CID (`z`, then base58, as long as a sha-256 CIDv1 is): what an album may pin without the text here.
pub fn is_full_cid(s: &str) -> bool {
    const B58: &str = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
    s.starts_with('z') && (46..=60).contains(&s.len()) && s.chars().all(|c| B58.contains(c))
}
