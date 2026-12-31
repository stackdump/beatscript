//! The booth's desk calls on any host: what `do trick`, `do key` and the sample deck's `deck seek` / `stem_level` / `pitch` /
//! `pitch_range` lines come to on a host that is not the desktop booth (docs/beatscript/desk-calls.md).
//!
//! The desktop booth runs these on its control registry, with a stems deck beside the engine. Every other surface (the offline
//! render, `beatscript render`, beatscript.app's page, the phone) has the engine and no stems deck. This is their one reading:
//!
//! * [`trick_params`]: a `trick on` / `off` / `toggle` / `knob` call as the engine's own `trick` live op, `quant` and all, which is
//!   what the booth's `trick` noun runs. The page has the same in JavaScript (engine-calls.js `trickParams`; tests/browser_calls.rs
//!   of beatscript-cli holds the two together).
//! * [`play`]: any desk call on a live engine. A call that needs audio the deck does not hold is not an error: it answers with a
//!   notice, and the program plays on.
//! * [`missing_reels`]: the decks a program plays from a split track (its stems, a "reel") and never writes a part for, so a host
//!   without that audio can say which stems are not heard.

use std::collections::{BTreeMap, BTreeSet};

use djengine::fx::tricks::TrickKind;
use djengine::json::{JsonObject, JsonValue};
use djengine::host::deck::engine::Engine;
use djlive::compile::{Call, Compiled, Control, Effect};
use djlive::diag::Span;

/// The stems of a split track, in mixer order.
pub const STEMS: [&str; 4] = ["drums", "bass", "other", "vocals"];

/// The stem a word names: a stem, or the part of a net deck it holds (`kick` is in `drums`), as the booth's stems deck reads it.
pub fn stem_of(word: &str) -> Option<&'static str> {
    match word.trim().to_ascii_lowercase().as_str() {
        "drums" | "drum" | "kick" | "snare" | "hihat" | "clap" => Some("drums"),
        "bass" => Some("bass"),
        "other" | "harmony" | "arp" => Some("other"),
        "vocals" | "vocal" | "vox" | "mic" | "melody" => Some("vocals"),
        _ => None,
    }
}

fn text<'a>(p: &'a JsonValue, k: &str) -> Option<&'a str> {
    p.get(k).and_then(JsonValue::as_str).map(str::trim).filter(|s| !s.is_empty())
}

/// A number, or a string that is one.
fn num(p: &JsonValue, k: &str) -> Option<f64> {
    let v = p.get(k)?;
    v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok())).filter(|x: &f64| x.is_finite())
}

/// A `trick` call's params as the engine's `trick` live op takes them: the same keys, the deck in capitals. None: not a call that
/// fires a trick on the engine (`status`, a kind it does not know, a `td3_*` kind, which plays the hardware's MIDI).
pub fn trick_params(p: &JsonValue) -> Option<JsonValue> {
    let action = text(p, "action")?;
    if !matches!(action, "on" | "off" | "toggle" | "knob") {
        return None;
    }
    let word = text(p, "kind").or((action == "knob").then_some("filter"))?;
    let kind = TrickKind::parse(word).filter(|k| !k.is_gear())?;
    if action == "knob" && (kind != TrickKind::Filter || num(p, "value").is_none()) {
        return None;
    }
    let mut o = JsonObject::new();
    for (k, v) in p.as_object()?.iter() {
        if !matches!(v, JsonValue::Null) {
            o.set(k, v.clone());
        }
    }
    o.set("kind", JsonValue::str(word));
    if let Some(d) = text(p, "deck") {
        o.set("deck", JsonValue::str(d.to_uppercase()));
    }
    Some(JsonValue::Object(o))
}

/// `do acid ...`, and a program's knob turned while its 303 plays: the engine's `acid` live op, with only what that op reads
/// (engine-calls.js `acid`). None when it turns nothing, or names a deck that is not A or B.
pub fn acid_params(p: &JsonValue) -> Option<JsonValue> {
    let deck = text(p, "deck").map_or_else(|| "A".to_string(), |d| d.trim().to_uppercase());
    if !matches!(deck.as_str(), "A" | "B") || text(p, "action").is_some_and(|a| a != "set") {
        return None;
    }
    let mut o = JsonObject::new();
    for k in ["cutoff", "res", "env", "accent", "drive", "tone", "sweep"] {
        if let Some(v) = num(p, k).filter(|v| v.is_finite()) {
            o.set(k, JsonValue::Number(v));
        }
    }
    if o.is_empty() {
        return None;
    }
    o.set("deck", JsonValue::str(deck));
    if let Some(part) = text(p, "part") {
        o.set("part", JsonValue::str(part));
    }
    Some(JsonValue::Object(o))
}

/// Whether `noun action` is a desk call [`play`] carries out.
pub fn is_desk_call(noun: &str, p: &JsonValue) -> bool {
    match (noun, text(p, "action")) {
        ("trick", _) => trick_params(p).is_some(),
        ("acid", _) => acid_params(p).is_some(),
        ("deck", Some("seek" | "stem_level" | "pitch" | "pitch_range")) | ("key", Some("lock" | "tempo")) => true,
        _ => false,
    }
}

/// Carry a desk call out on `e`. `Ok(None)`: done. `Ok(Some(notice))`: accepted, and why nothing is heard of it here (the deck does
/// not hold the audio it is for). `Err`: the call is wrong, as the booth says it is.
pub fn play(e: &mut Engine, noun: &str, p: &JsonValue) -> Result<Option<String>, String> {
    let action = text(p, "action").unwrap_or("");
    let at = format!("{noun} {action}");
    if noun == "trick" {
        let q = trick_params(p).ok_or_else(|| format!("{at}: not a trick the engine plays"))?;
        return e.apply_live_op("trick", &q).map(|()| None).map_err(|w| format!("{at}: {w}"));
    }
    if noun == "acid" {
        let q = acid_params(p).ok_or_else(|| "acid: a deck (A or B) and a knob to turn: cutoff, res, env, accent, drive, tone or sweep".to_string())?;
        return e.apply_live_op("acid", &q).map(|()| None);
    }
    let deck = text(p, "deck").map_or_else(|| e.focus.clone(), str::to_uppercase);
    let (sample, net) = match e.deck(&deck) {
        Some(d) => (d.sample.is_some(), d.is_net()),
        None => return Err(format!("{at}: no deck {deck:?}")),
    };
    let need = |k: &str| num(p, k).ok_or_else(|| format!("{at} needs `{k}`, a number"));
    // a deck with neither a net nor audio on it: the reel is not here
    let empty = || Ok(Some(format!("deck {deck} has no audio on it here (its stems are not on this device)")));
    match (noun, action) {
        ("deck", "seek") => {
            let s = need("seconds")?;
            if sample {
                // (seconds of the deck's own audio; no host but the booth stretches it for key lock)
                let at = (s * e.sample_rate).max(0.0);
                e.seek(&deck, at);
                return Ok(None);
            }
            if net {
                return Ok(Some(format!("deck {deck} plays the program's own parts: a seek moves only a deck of audio")));
            }
            empty()
        }
        ("deck", "stem_level") => {
            let stem = text(p, "stem").ok_or_else(|| format!("{at} needs `stem`: drums, bass, other or vocals"))?;
            stem_of(stem).ok_or_else(|| format!("{at}: {stem:?} is not a stem (drums, bass, other or vocals)"))?;
            need("value")?;
            if sample || net {
                return Ok(Some(format!("deck {deck} holds no separate stems here: its {stem} level is not set")));
            }
            empty()
        }
        ("deck", "pitch") => {
            e.set_pitch(&deck, need("value")?.clamp(-1.0, 1.0));
            Ok(None)
        }
        ("deck", "pitch_range") => {
            e.set_pitch_range(&deck, need("value")?);
            Ok(None)
        }
        // a net deck's pitch never moves with its tempo: locked as it is. A deck of audio is stretched only on the booth
        ("key", "lock") => {
            let on = p.get("on").and_then(JsonValue::as_bool).unwrap_or(true);
            Ok((sample && on).then(|| format!("deck {deck}: no key lock for audio here, so its pitch moves with its tempo")))
        }
        ("key", "tempo") => {
            let bpm = need("bpm")?;
            if !(20.0..=400.0).contains(&bpm) {
                return Err(format!("{at}: bpm {bpm}: 20-400"));
            }
            if !sample && !net {
                return empty();
            }
            e.set_tempo(&deck, bpm);
            Ok(None)
        }
        _ => Err(format!("{at}: not a desk call")),
    }
}

// ---- the stems a program plays and a host may not have

/// A deck a program plays from a split track and writes no part for.
#[derive(Clone, Debug, PartialEq)]
pub struct MissingReel {
    pub deck: String,
    /// The stems the program names (`stem_level stem=vocals`), in mixer order; empty: it only seeks or tunes the deck.
    pub stems: Vec<&'static str>,
    /// The first line that needs it.
    pub span: Span,
}

impl MissingReel {
    /// `deck A plays stems that are not on this phone (vocals; ...)`: one sentence, `here` naming the host.
    pub fn notice(&self, here: &str) -> String {
        let named = match self.stems.as_slice() {
            [] => "the program names none of them".to_string(),
            s => format!("the program sets {}", s.join(", ")),
        };
        format!("deck {} plays a split track (stems: {}) that is not on {here}, so it is silent; {named}. The program's own parts play", self.deck, STEMS.join(", "))
    }
}

/// The calls a control line makes (a moving value's first), and the ones that put it back.
fn calls_of(ctl: &Control) -> Vec<Call> {
    let mut v = match &ctl.effect {
        Effect::Calls(cs) => cs.clone(),
        Effect::Ramp(r) => r.prelude.iter().cloned().chain([r.at(0.0)]).collect(),
        Effect::Lfo(l) => l.prelude.iter().cloned().chain([l.call_at(0.0)]).collect(),
        Effect::Performed(p) => match p.at_half() {
            Some(Effect::Calls(cs)) => cs,
            _ => Vec::new(),
        },
        Effect::Duck(_) | Effect::Mix(_) => Vec::new(),
    };
    v.extend(ctl.undo.iter().cloned());
    v
}

/// The decks `c` writes a part for, anywhere in it.
fn net_decks(c: &Compiled) -> BTreeSet<String> {
    c.decks.keys().chain(c.segments.iter().flat_map(|s| s.decks.keys())).map(|d| d.name().to_string()).collect()
}

fn deck_param(p: &JsonValue) -> Option<String> {
    text(p, "deck").map(str::to_uppercase)
}

/// The decks of `c` that need a split track the program cannot carry: one it seeks or sets stems on, loads nothing onto and writes
/// no part for. In deck order.
pub fn missing_reels(c: &Compiled) -> Vec<MissingReel> {
    let nets = net_decks(c);
    let mut loaded: BTreeSet<String> = BTreeSet::new();
    let mut found: BTreeMap<String, (BTreeSet<usize>, Span)> = BTreeMap::new();
    for ctl in &c.controls {
        for call in calls_of(ctl).iter().filter(|x| x.noun == "deck") {
            let Some(deck) = deck_param(&call.params) else { continue };
            match text(&call.params, "action") {
                Some("load" | "file" | "stems") => {
                    loaded.insert(deck);
                }
                Some(a @ ("seek" | "stem_level")) => {
                    let e = found.entry(deck).or_insert_with(|| (BTreeSet::new(), ctl.span));
                    if a == "stem_level" {
                        e.0.extend(text(&call.params, "stem").and_then(stem_of).and_then(|s| STEMS.iter().position(|x| *x == s)));
                    }
                }
                _ => {}
            }
        }
    }
    found
        .into_iter()
        .filter(|(d, _)| !nets.contains(d) && !loaded.contains(d))
        .map(|(deck, (stems, span))| MissingReel { deck, stems: stems.into_iter().map(|i| STEMS[i]).collect(), span })
        .collect()
}

/// Whether a call only works a reel deck's audio: with the reel missing there is nothing for it to be heard on, and
/// [`MissingReel::notice`] stands for it.
fn only_the_reels(call: &Call, reels: &[MissingReel]) -> bool {
    let on_reel = deck_param(&call.params).is_some_and(|d| reels.iter().any(|r| r.deck == d));
    on_reel && matches!((call.noun.as_str(), text(&call.params, "action")), ("deck", Some("seek" | "stem_level" | "pitch" | "pitch_range")) | ("key", Some("lock" | "tempo")))
}

/// Whether every call of a control line is one [`missing_reels`]'s notice stands for.
pub fn stands_for(ctl: &Control, reels: &[MissingReel]) -> bool {
    let v = calls_of(ctl);
    !v.is_empty() && v.iter().all(|x| only_the_reels(x, reels))
}
