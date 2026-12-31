//! The `listen` tool: what a program sounds like, without the audio. beatscript's `listen` (crates/beatscript-cli/src/listen.rs, linked
//! in by path as the render is) renders it offline through the same engine and answers a small JSON summary: loudness per
//! deck, part and section, the parts that have notes and are not heard (and why, when the mixer says), the detected tempo
//! and key next to the declared ones, and clipping.
//!
//! The mix as well (crates/beatscript-cli/src/mix.rs): bands, centroid and stereo image per part and on the master, the
//! master's true peak, crest, PLR, short-term maximum and loudness range, the clashes between parts, the master against a
//! delivery target (`targets`), and with `compare` (the previous version, by CID or text) what changed and which warnings
//! were fixed or introduced. The loop that uses it is docs/beatscript/polish.md (`/docs/polish`).
//!
//! Read-only and open to everyone (no sign-in): it stores nothing. It is limited like `render` (per caller an hour, four
//! times that per address), at most [`CONCURRENT`] run at once, and answers are cached by (CID, section, bars, targets), so
//! asking again is free (a compare is two listens, each cached). A child of `tools` so it shares the argument rules and the
//! checker.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::{bad, is_cid, name_ok, needs_fixing, private, q, sprop, tool, Args, Caller, Fail, Rep, Tools, CID_PAT, IP_CEILING, NAME_PAT, R};
use crate::mcp::limiter::Limiter;

/// Listens running at once (each is a render or a few: CPU for seconds).
pub const CONCURRENT: usize = 2;
/// Answers kept.
const CACHE: usize = 256;
/// Bars a listen renders at most (from the program's start), and seconds of audio its part renders may take.
const MAX_BARS: u32 = 96;
const PART_BUDGET_SECONDS: f64 = 240.0;

pub struct Listen {
    per_hour: usize,
    lim: Limiter,
    lim_ip: Limiter,
    running: AtomicUsize,
    cache: Mutex<HashMap<String, (Instant, Value)>>,
}

impl Listen {
    pub fn new(per_hour: usize) -> Listen {
        let hour = Duration::from_secs(3600);
        Listen { per_hour, lim: Limiter::new(per_hour, hour), lim_ip: Limiter::new(IP_CEILING * per_hour, hour), running: AtomicUsize::new(0), cache: Mutex::new(HashMap::new()) }
    }

    fn cached(&self, key: &str) -> Option<Value> {
        self.cache.lock().unwrap().get(key).map(|(_, v)| v.clone())
    }

    fn keep(&self, key: String, v: Value) {
        let mut c = self.cache.lock().unwrap();
        if c.len() >= CACHE {
            if let Some(old) = c.iter().min_by_key(|(_, (t, _))| *t).map(|(k, _)| k.clone()) {
                c.remove(&old);
            }
        }
        c.insert(key, (Instant::now(), v));
    }
}

/// tools/list's entry.
pub fn tool_def(p: &str, max_prog: usize, per_hour: usize) -> Value {
    let desc = format!(
        "Measure what a program sounds like, without the audio: it is rendered offline through render's engine and answered as a \
JSON summary. Use it to find out why a part cannot be heard, or how the mix sits, before or after an edit.\n\n\
Answers the loudness of each deck, part and section; silent (parts that have notes and are not heard, with the reason); the tempo \
and key heard against the declared ones; the mix (bands, stereo width, true peak, clashes between parts) against a delivery target \
(targets) and its balance against the genre's (balance, before and after the auto master); and warnings, each with the BeatScript line that would fix it. With compare (the previous version's CID or text) it says \
what changed, and which warnings were fixed or introduced.\n\n\
Give exactly one of text, cid or example; section and bars narrow it. Read-only: nothing is stored, no sign-in. At most {per_hour} new \
listens an hour per caller (a repeat is answered from the cache), programs of at most {max_prog} bytes, and {MAX_BARS} bars from the \
start. Every field: {p}/docs/mcp#listen. Polishing a mix with it: {p}/docs/polish.md."
    );
    tool(
        "listen",
        "Listen to a program (a summary, no audio)",
        desc,
        [true, false, true, false],
        vec![
            ("text", sprop("The program text. It must pass check. Not stored.", &[("maxLength", json!(max_prog))])),
            ("cid", sprop("CID of a stored program or an example.", &[("maxLength", json!(100)), ("pattern", json!(CID_PAT))])),
            ("example", sprop("Name of an example, from list_examples.", &[("maxLength", json!(64)), ("pattern", json!(NAME_PAT))])),
            ("section", sprop("Listen to this section only (its name in the program).", &[("maxLength", json!(64))])),
            ("bars", json!({"type": "integer", "minimum": 1, "maximum": MAX_BARS, "description": "At most this many bars of the window, from its start."})),
            ("targets", sprop("The delivery target the master is measured against: streaming (default: -14 LUFS, -1 dBTP), apple (-16, -1), broadcast (-23, -1), club (-8, -0.3), or LUFS/dBTP such as -12/-1.", &[("maxLength", json!(32))])),
            ("genre", json!({"type": "string", "enum": djengine::fx::master_targets::GENRES.iter().map(|g| g.name).collect::<Vec<_>>(), "description": "The genre whose balance targets the mix is held to (default: the one the program names; with none, broad targets, and `balance.genre_from` says so). It judges only: it never changes the sound."})),
            ("compare", sprop("The previous version to compare with: a CID or the program's text. The answer gains `compare` (what changed, and the warnings fixed and introduced); the same section, bars and targets are used for both.", &[("maxLength", json!(max_prog))])),
        ],
        &[],
    )
}

impl Tools {
    pub(super) fn listen_tool(&self, c: &Caller, a: Args) -> R {
        a.only(&["text", "cid", "example", "section", "bars", "targets", "genre", "compare"])?;
        let mut text = a.str("text", self.max_prog)?.unwrap_or_default();
        let cid = a.str("cid", 100)?.unwrap_or_default();
        let example = a.str("example", 64)?.unwrap_or_default();
        let n = [!text.trim().is_empty(), !cid.is_empty(), !example.is_empty()].iter().filter(|b| **b).count();
        if n != 1 {
            return Err(bad("give exactly one of text, cid, example"));
        }
        let section = a.str("section", 64)?.filter(|s| !s.trim().is_empty()).map(|s| s.trim().to_string());
        let bars = a.num("bars", 1.0, f64::from(MAX_BARS))?.map(|b| b as u32);
        let targets = match a.str("targets", 32)?.filter(|s| !s.trim().is_empty()) {
            Some(t) => crate::mix::Targets::parse(&t).map_err(bad)?,
            None => crate::mix::Targets::default(),
        };
        let genre = match a.str("genre", 32)?.filter(|s| !s.trim().is_empty()) {
            Some(g) => Some(djengine::fx::master_targets::genre(g.trim()).ok_or_else(|| bad(format!("argument \"genre\" has no balance targets: {}", q(&g))))?.name),
            None => None,
        };
        let compare = a.str("compare", self.max_prog)?.filter(|s| !s.trim().is_empty());
        if !cid.is_empty() {
            text = self.listen_text_of(&cid)?;
        } else if !example.is_empty() {
            if !name_ok(&example) {
                return Err(bad("argument \"example\" is an example name, as list_examples gives"));
            }
            text = self.example_text(&example).ok_or_else(|| Fail::new(404, "not_found", format!("no example is named {}; list_examples gives the names", q(&example))))?;
        }
        let mut v = self.listen_one(c, &text, section.clone(), bars, &targets, genre)?;
        if let Some(before) = compare {
            let before = before.trim();
            let prev_text = if is_cid(before) { self.listen_text_of(before)? } else { before.to_string() };
            let prev = self.listen_one(c, &prev_text, section, bars, &targets, genre).map_err(|mut e| {
                e.err.message = format!("compare: {}", e.err.message);
                e
            })?;
            let as_js = |v: &Value| {
                let mut v = v.clone();
                if let Some(o) = v.as_object_mut() {
                    for k in ["cached", "compare"] {
                        o.remove(k);
                    }
                }
                djengine::json::JsonValue::parse(&v.to_string()).map_err(|e| Fail::new(500, "internal", format!("{e:?}")))
            };
            let cmp = crate::mix::compare(&as_js(&prev)?, &as_js(&v)?);
            v["compare"] = serde_json::from_str(&cmp.js_stringified()).map_err(|e| Fail::new(500, "internal", e.to_string()))?;
        }
        Ok(v)
    }

    /// The text of a stored program or an example, by CID.
    fn listen_text_of(&self, cid: &str) -> Result<String, Fail> {
        if !is_cid(cid) {
            return Err(bad("argument \"cid\" is not a CID (it starts with z)"));
        }
        match self.stored(cid) {
            Some((t, ..)) => Ok(t),
            None => match self.app.examples.list.iter().find(|e| e.cid == cid).and_then(|e| self.example_text(&e.name)) {
                Some(t) => Ok(t),
                None => Err(Fail::new(404, "not_found", format!("no stored program has CID {cid}. Pass its text as `text`."))),
            },
        }
    }

    /// One listen: checked, from the cache or rendered (and counted against the limits).
    fn listen_one(&self, c: &Caller, text: &str, section: Option<String>, bars: Option<u32>, targets: &crate::mix::Targets, genre: Option<&'static str>) -> R {
        let rep = self.check_program(c, text)?;
        if !Rep(&rep).ok() {
            return Err(needs_fixing(&rep, "it cannot be listened to"));
        }
        if let Some(e) = private(&rep, "it is not rendered here") {
            return Err(e);
        }
        let pcid = rep["cid"].as_str().unwrap_or("").to_string();
        let auto = djengine::fx::master_auto::AUTO_VERSION;
        // (the genre a `#! genre:` header names is not in the CID, so what the answer was held to is part of the key)
        let held = djlive::compile::check(text).compiled.and_then(|p| crate::listen::balance::genre_of(&p, text, genre).name).unwrap_or("");
        let key = format!("{pcid}|{}|{}|{}|{held}|{auto}", section.as_deref().unwrap_or(""), bars.map_or(String::new(), |b| b.to_string()), targets.key());
        if let Some(v) = (!pcid.is_empty()).then(|| self.listen.cached(&key)).flatten() {
            let mut v = v;
            v["cached"] = json!(true);
            return Ok(v);
        }
        let l = &self.listen;
        if let Err(r) = l.lim.allow(&c.key).and_then(|_| self.ip_ceiling(&l.lim_ip, c)) {
            return Err(Fail::from(crate::ApiError::new(429, "rate_limited", format!("at most {} new listens an hour; the same program again is answered from the cache", l.per_hour)).retry(r)));
        }
        if l.running.fetch_add(1, Ordering::SeqCst) >= CONCURRENT {
            l.running.fetch_sub(1, Ordering::SeqCst);
            return Err(Fail::from(crate::ApiError::new(429, "busy", "the listeners are busy; try again in a few seconds").retry(5)));
        }
        struct Done<'a>(&'a AtomicUsize);
        impl Drop for Done<'_> {
            fn drop(&mut self) {
                self.0.fetch_sub(1, Ordering::SeqCst);
            }
        }
        let _done = Done(&l.running);
        let opts = crate::listen::ListenOptions { section, bars, max_bars: MAX_BARS, budget_seconds: PART_BUDGET_SECONDS, sr: crate::listen::SR, targets: targets.clone(), genre: genre.map(str::to_string), parts: true };
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| crate::listen::listen(text, &opts)));
        let v = match r {
            Ok(Ok(v)) => v,
            Ok(Err(e)) if e.code == "usage" => return Err(bad(e.message)),
            Ok(Err(e)) if e.code == "restricted" || e.code == "uses_assets" => return Err(Fail::new(422, e.code, e.message)),
            Ok(Err(e)) => return Err(Fail::new(422, "listen_failed", e.message)),
            Err(_) => return Err(Fail::new(500, "internal", "the listen could not complete; try again")),
        };
        let mut v: Value = serde_json::from_str(&v.js_stringified()).map_err(|e| Fail::new(500, "internal", e.to_string()))?;
        v["license"] = json!("CC0-1.0");
        if let Some(n) = crate::spoken::said(text) {
            v["spoken_note"] = json!(n);
        }
        if !pcid.is_empty() {
            l.keep(key, v.clone());
        }
        v["cached"] = json!(false);
        Ok(v)
    }
}

/// `get`: the reported mixer (`mixer`, or null from a page or phone too old to send it) and what it means, as `warnings`:
/// a playing deck the listener cannot hear ("deck B inaudible: the crossfader is all the way to A ..."), a deck heard
/// through the vocoder. The reasons are listen's ([`crate::listen::inaudible`]), so both tools say the same thing.
pub(super) fn mixer_report(out: &mut serde_json::Map<String, Value>) {
    let m = match out.get("mixer") {
        Some(m @ Value::Object(_)) => m.clone(),
        _ => {
            out.insert("mixer".into(), Value::Null);
            return;
        }
    };
    let Ok(jv) = djengine::json::JsonValue::parse(&m.to_string()) else { return };
    let playing = out.get("playing").and_then(Value::as_bool).unwrap_or(false);
    let mut warnings: Vec<Value> = Vec::new();
    if let Some(decks) = m.get("decks").and_then(Value::as_object) {
        for (name, d) in decks {
            // a deck that is not playing is silent on purpose
            if !playing || d.get("playing").and_then(Value::as_bool) == Some(false) {
                continue;
            }
            let Some(mix) = crate::listen::deck_mix_from_json(&jv, name) else { continue };
            if let Some((_, why)) = crate::listen::inaudible(name, &mix) {
                warnings.push(json!(format!("deck {name} inaudible: {why}")));
            } else if mix.vocoder {
                warnings.push(json!(format!("deck {name} is heard through the vocoder (it is the carrier), not on its own")));
            }
        }
    }
    out.insert("warnings".into(), Value::Array(warnings));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_warns_of_a_deck_the_crossfader_shuts() {
        let mut out = serde_json::Map::new();
        out.insert("playing".into(), json!(true));
        out.insert("mixer".into(), json!({"crossfader": 0.0, "master": 1.0, "decks": {
            "A": {"playing": true, "volume": 0.8, "mute": false, "crossfade_gain": 1.0, "kills": [], "filter": 0.5, "insert_filter": null, "vocoder": false},
            "B": {"playing": true, "volume": 0.8, "mute": false, "crossfade_gain": 0.0, "kills": [], "filter": 0.5, "insert_filter": null, "vocoder": false}}}));
        mixer_report(&mut out);
        let w = out["warnings"].as_array().unwrap();
        assert_eq!(w.len(), 1, "{w:?}");
        assert!(w[0].as_str().unwrap().starts_with("deck B inaudible: the crossfader is all the way to A"), "{w:?}");
    }

    #[test]
    fn an_old_client_gets_null_and_no_warning() {
        let mut out = serde_json::Map::new();
        out.insert("playing".into(), json!(true));
        mixer_report(&mut out);
        assert_eq!(out["mixer"], Value::Null);
        assert!(out.get("warnings").is_none());
    }

    #[test]
    fn a_stopped_deck_is_not_a_warning() {
        let mut out = serde_json::Map::new();
        out.insert("playing".into(), json!(true));
        out.insert("mixer".into(), json!({"crossfader": 0.0, "master": 1.0, "decks": {"B": {"playing": false, "volume": 0.0, "crossfade_gain": 0.0}}}));
        mixer_report(&mut out);
        assert!(out["warnings"].as_array().unwrap().is_empty());
    }

    #[test]
    fn the_tool_is_listed() {
        let d = tool_def("https://beatscript.app", 16384, 30);
        assert_eq!(d["name"], "listen");
        assert_eq!(d["annotations"]["readOnlyHint"], true);
    }
}
