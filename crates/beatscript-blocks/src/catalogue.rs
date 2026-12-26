//! The pickers: every fixed set of words a field can take, and the one API a host fills for the sets only it knows.
//!
//! Two sources, never a hand-written list:
//! - **the grammar**: every alternation in `grammar.ebnf` that has literal words (`generated::ALTERNATIONS`, written by
//!   `src/codegen.rs`): roles, param names, shapes, waves, cmp operators, an action's words, a duration's units ... A new word
//!   in the grammar is a new option here once `blocks-codegen` has run (`tests/drift.rs` fails until it has), and
//!   `tests/pickers.rs` holds every alternation to a picker.
//! - **the host**: voices, kits, macros and stored snippets are not in the grammar. They default to what the engine knows
//!   ([`HostSets`] from `beatscript_api::web_env()` and `djlive::macros`) and a host replaces any of them with
//!   [`set_host`] (`Workspace`-independent; the web calls `set_catalogue`, Android `setCatalogue`).
//!
//! [`catalogue_json`] is both, as one JSON document, for a host that draws its own pickers.

use crate::generated::{Alternation, ALTERNATIONS};
use serde::{Deserialize, Serialize};
use std::sync::RwLock;

/// The alternation with this id (`role`, `action#delay`), if the grammar has it.
pub fn alternation(id: &str) -> Option<&'static Alternation> {
    ALTERNATIONS.iter().find(|a| a.id == id)
}

/// The words of an alternation that are one word each (`linear`, `exp`, ...); none when there is no such alternation.
pub fn bare(id: &str) -> &'static [&'static str] {
    alternation(id).map(|a| a.bare).unwrap_or(&[])
}

/// The words that start a longer alternative (`trim` of `"trim" change`).
pub fn lead(id: &str) -> &'static [&'static str] {
    alternation(id).map(|a| a.lead).unwrap_or(&[])
}

/// Every word of an alternation, bare ones first, then those that start a longer alternative (`step` of `step INT`).
pub fn words(id: &str) -> Vec<String> {
    alternation(id).map(|a| a.bare.iter().chain(a.lead.iter()).map(|w| w.to_string()).collect()).unwrap_or_default()
}

/// A stored program the host can name: `import` and `load` take it by name or CID.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snippet {
    pub name: String,
    #[serde(default)]
    pub cid: String,
}

/// The sets only a host knows. A field that is `None` is the engine's own.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostSets {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voices: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kits: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub macros: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snippets: Option<Vec<Snippet>>,
}

static HOST: RwLock<HostSets> = RwLock::new(HostSets { voices: None, kits: None, macros: None, snippets: None });

/// Replace any of the host's sets: `{"voices": [...], "kits": [...], "macros": [...], "snippets": [{"name", "cid"}]}`. A set
/// not named is left as it was; `null` puts the engine's own back. Returns an error text when the JSON is not that.
pub fn set_host(json: &str) -> Result<(), String> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| format!("the catalogue is not JSON: {e}"))?;
    let obj = v.as_object().ok_or("the catalogue is a JSON object")?;
    let mut host = HOST.write().map_err(|_| "the catalogue is busy".to_string())?;
    for (k, val) in obj {
        match k.as_str() {
            "voices" => host.voices = opt(val)?,
            "kits" => host.kits = opt(val)?,
            "macros" => host.macros = opt(val)?,
            "snippets" => host.snippets = opt(val)?,
            _ => {}
        }
    }
    Ok(())
}

fn opt<T: serde::de::DeserializeOwned>(v: &serde_json::Value) -> Result<Option<T>, String> {
    if v.is_null() {
        return Ok(None);
    }
    serde_json::from_value(v.clone()).map(Some).map_err(|e| format!("a catalogue set is the wrong shape: {e}"))
}

/// Forget everything a host set (tests, and a host that reloads).
pub fn reset_host() {
    if let Ok(mut h) = HOST.write() {
        *h = HostSets::default();
    }
}

pub fn voices() -> Vec<String> {
    HOST.read().ok().and_then(|h| h.voices.clone()).unwrap_or_else(|| beatscript_api::web_env().catalog.voices.clone())
}

pub fn kits() -> Vec<String> {
    let k = HOST.read().ok().and_then(|h| h.kits.clone()).unwrap_or_else(|| beatscript_api::web_env().catalog.kits.clone());
    if k.is_empty() {
        djlive::seed::KITS.iter().map(|s| s.to_string()).collect()
    } else {
        k
    }
}

/// The DJ macro ids (`macro riser on A over 8 bars`).
pub fn macros() -> Vec<String> {
    HOST.read().ok().and_then(|h| h.macros.clone()).unwrap_or_else(|| djlive::macros::V1.iter().map(|m| m.id.to_string()).collect())
}

pub fn snippets() -> Vec<Snippet> {
    HOST.read().ok().and_then(|h| h.snippets.clone()).unwrap_or_default()
}

/// A param's value set when the host provides it: `inst=` voices, `kit=` kits.
pub fn param_source(name: &str) -> Option<Vec<String>> {
    match name {
        "inst" => Some(voices()),
        "kit" => Some(kits()),
        _ => None,
    }
}

/// What `sound=` takes: a role option (the catalogue's note on `sound=`): `own`, `synth`, `synth:NAME`, `inst:NAME`.
pub fn sounds() -> Vec<String> {
    let mut out = vec!["own".to_string(), "synth".to_string()];
    for v in voices() {
        out.push(format!("synth:{v}"));
        out.push(format!("inst:{v}"));
    }
    out
}

/// Numbers and the grammar's duration units: `1/2 bar`, `4 bars`, `2 beats` (the unit words are the grammar's `dur`).
pub fn durations() -> Vec<String> {
    let units = bare("dur");
    let unit = |plural: bool| units.iter().copied().find(|u| u.ends_with('s') == plural);
    let mut out = Vec::new();
    for (n, plural) in [("1/2", false), ("1", false), ("2", true), ("4", true), ("8", true), ("16", true), ("32", true)] {
        for u in units.iter().copied().filter(|u| u.starts_with("bar")) {
            if (u.ends_with('s')) == plural {
                out.push(format!("{n} {u}"));
            }
        }
        if let Some(u) = unit(plural).filter(|u| u.starts_with("beat")) {
            out.push(format!("{n} {u}"));
        }
    }
    out
}

/// The words a timing starts with (`every`, `on`, `at`, `after`, `before`, `for`), from the grammar's `when` and `timing`.
pub fn timing_words() -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for id in ["when", "timing"] {
        out.extend(words(id));
    }
    out.sort();
    out.dedup();
    out
}

/// A picker as the catalogue document lists it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Picker {
    pub id: String,
    pub rule: String,
    /// The alternatives that are one word each.
    pub words: Vec<String>,
    /// The words alternatives start with and go on from.
    pub lead: Vec<String>,
    /// The field also takes text that is none of these (a number, a name, a `$param`).
    pub open: bool,
}

/// One picker for each alternation in the grammar that has literal words.
pub fn pickers() -> Vec<Picker> {
    ALTERNATIONS
        .iter()
        .map(|a| Picker { id: a.id.to_string(), rule: a.rule.to_string(), words: a.bare.iter().map(|w| w.to_string()).collect(), lead: a.lead.iter().map(|w| w.to_string()).collect(), open: a.open })
        .collect()
}

/// The whole catalogue, as JSON: `{contract, grammar: [Picker], host: {voices, kits, macros, snippets}, fields: {...}}`. `fields`
/// says which host set fills which field (`inst` takes `voices`); a host that draws its own pickers reads it.
pub fn catalogue_json() -> String {
    let doc = serde_json::json!({
        "contract": crate::api::CONTRACT_VERSION,
        "grammar": pickers(),
        "host": { "voices": voices(), "kits": kits(), "macros": macros(), "snippets": snippets(), "sounds": sounds(), "durations": durations(), "keys": crate::vocab::keys() },
        "fields": { "inst": "voices", "kit": "kits", "macro": "macros", "sound": "sounds", "key": "keys", "dur": "durations", "import": "snippets", "load": "snippets" },
    });
    doc.to_string()
}
