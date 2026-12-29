//! Nothing a program writes is ignored without a word (the silent no-op audit, 2026-12-22): what the engine can play is
//! heard in the render, and what it cannot is a warning at its line and column. No stored program stops checking: each of
//! these was accepted before and still is.

#![allow(dead_code)]

#[path = "../src/render.rs"]
mod render;

use std::time::Instant;

use djengine::json::JsonValue;
use render::{Events, Format, Options};

/// The render's samples (f32, interleaved) and the `notes` of its start event.
fn render(text: &str) -> (Vec<f32>, String) {
    let o = Options { sr: 48_000, format: Format::F32le, ..Options::default() };
    let mut pcm: Vec<u8> = Vec::new();
    let mut err: Vec<u8> = Vec::new();
    {
        let mut ev = Events::new(&mut err);
        render::render_to(text, &o, &mut pcm, &mut ev, Instant::now()).unwrap_or_else(|e| panic!("render failed: {} {}\n{text}", e.code, e.message));
    }
    let start = String::from_utf8(err).unwrap().lines().filter_map(|l| JsonValue::parse(l).ok()).find(|j| j.get("event").and_then(JsonValue::as_str) == Some("start")).expect("a start event");
    let notes = start.get("notes").map(|n| n.js_stringified()).unwrap_or_default();
    (pcm.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect(), notes)
}

fn one(line: &str) -> String {
    format!("#! beatscript 2\ntempo 120\nsection one 2 bars {{\n  deck A: {line}\n}}\narrange one\nend after one\n")
}

/// The page's check: (line, column, message) of every warning; an error fails the test.
fn warnings(text: &str) -> Vec<(i64, i64, String)> {
    let raw = beatscript_api::check_json(text);
    let r = JsonValue::parse(&raw).unwrap();
    assert_eq!(r.get("ok").and_then(JsonValue::as_bool), Some(true), "a stored program that says this still checks:\n{text}\n{raw}");
    let n = |d: &JsonValue, k: &str| d.get(k).and_then(JsonValue::as_i64).unwrap_or(-1);
    r.get("diagnostics").and_then(JsonValue::as_array).unwrap().iter().map(|d| (n(d, "line"), n(d, "col"), d.get("message").and_then(JsonValue::as_str).unwrap_or("").to_string())).collect()
}

/// `text` warns at the place `at` is written, saying `says`.
fn warns(text: &str, at: &str, says: &str) {
    let off = text.find(at).unwrap_or_else(|| panic!("`{at}` is not in the program"));
    let line = text[..off].matches('\n').count() as i64 + 1;
    let col = (off - text[..off].rfind('\n').map_or(0, |i| i + 1)) as i64 + 1;
    let w = warnings(text);
    assert!(w.iter().any(|(l, c, m)| *l == line && *c == col && m.contains(says)), "no warning at {line}:{col} saying `{says}`:\n{text}\n{w:?}");
}

fn quiet(text: &str) {
    let w = warnings(text);
    assert!(w.is_empty(), "{text}\n{w:?}");
}

// ---- what is heard now ----

#[test]
fn a_pad_whose_decay_meets_its_attack_is_heard() {
    let rms = |x: &[f32]| (x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / x.len() as f64).sqrt();
    // four steps: long enough to be the sample it always was
    let plain = rms(&render(&one("harmony c4 ~ e4 ~ g4 ~ e4 ~ inst=warm-pad len=4")).0);
    // warm-pad's attack is 200 ms, dark-pad's 250: a note's decay of the same cancelled it
    for (voice, params) in [("warm-pad", ""), ("am-pad", "len=2"), ("warm-pad", "decay=200"), ("warm-pad", "decay=190"), ("dark-pad", "len=2"), ("dark-pad", "decay=250")] {
        let near = rms(&render(&one(&format!("harmony c4 ~ e4 ~ g4 ~ e4 ~ inst={voice} {params}"))).0);
        let db = 20.0 * (near / plain).log10();
        assert!((-6.0..6.0).contains(&db), "{voice} {params} is {db:.1} dB against a four-step warm-pad");
    }
}

#[test]
fn every_expression_on_a_resonator_a_plucked_and_a_sung_voice_is_heard() {
    for (voice, params) in [
        ("resonator-string", ["gain=-6db", "len=8", "glide=80", "pitch-drop=12"].as_slice()),
        ("acoustic-guitar", ["pitch-drop=12", "glide=80"].as_slice()),
        ("voice-robot", ["pitch-drop=12", "glide=80"].as_slice()),
    ] {
        let line = |p: &str| one(&format!("melody c4^ ~ g4 ~ e4^ ~ c5 ~ inst={voice} {p}"));
        let plain = render(&line("")).0;
        for p in params {
            assert!(render(&line(p)).0 != plain, "{voice}: `{p}` changes nothing");
        }
    }
}

#[test]
fn the_stingers_have_voices_of_their_own() {
    let mut heard: Vec<(&str, Vec<f32>)> = vec![("saw", render(&one("melody c4 ~ ~ ~ inst=unbound")).0)];
    for v in ["airhorn", "booj", "metallic", "noise-hit"] {
        let t = one(&format!("melody c4 ~ ~ ~ inst={v}"));
        quiet(&t);
        let pcm = render(&t).0;
        if let Some((same, _)) = heard.iter().find(|(_, p)| *p == pcm) {
            panic!("inst={v} is inst={same}");
        }
        heard.push((v, pcm));
    }
}

#[test]
fn each_kit_has_its_own_clap() {
    let mut heard: Vec<(&str, Vec<f32>)> = Vec::new();
    for kit in djlive::seed::KITS {
        let pcm = render(&one(&format!("clap x ~ ~ ~ kit={kit}"))).0;
        if let Some((same, _)) = heard.iter().find(|(_, p)| *p == pcm) {
            panic!("kit={kit}'s clap is kit={same}'s");
        }
        heard.push((kit, pcm));
    }
}

// ---- what cannot be heard is said, at its place ----

#[test]
fn a_voice_on_a_drum_part_is_warned_about() {
    warns(&one("kick x ~ ~ ~ inst=warm-pad"), "warm-pad", "is not a drum kit");
    warns(&one("hihat x ~ ~ ~ inst=reese"), "reese", "is not a drum kit");
    warns(&one("snare x ~ ~ ~ sound=synth:acid"), "synth:acid", "does nothing on a drum part");
    warns(&one("kick x ~ ~ ~ sound=inst:warm-pad"), "inst:warm-pad", "does nothing on a drum part");
    quiet(&one("kick x ~ ~ ~ inst=drums-808"));
    quiet(&one("kick x ~ ~ ~ sound=kit:drums-808"));
    quiet(&one("kick x ~ ~ ~ kit=drums-808"));
}

#[test]
fn a_sound_that_changes_nothing_is_warned_about() {
    warns(&one("melody c4 ~ ~ ~ sound=cat:nosuchthing"), "cat:nosuchthing", "does nothing");
    warns(&one("melody c4 ~ ~ ~ sound=sf:0:3"), "sf:0:3", "does nothing");
    warns(&one("bass c2 ~ ~ ~ sound=kit:drums-808"), "kit:drums-808", "does nothing on a tonal part");
    warns(&one("kick x ~ ~ ~ sound=kit:nosuchkit"), "kit:nosuchkit", "is not a drum kit");
    warns(&one("kick x ~ ~ ~ sound=cat:drums"), "cat:drums", "does nothing");
    quiet(&one("melody c4 ~ ~ ~ sound=synth:warm-pad"));
}

#[test]
fn unbound_is_no_longer_a_listed_voice_and_still_checks() {
    warns(&one("melody c4 ~ ~ ~ inst=unbound"), "unbound", "is not a voice");
    assert!(!beatscript_api::instruments_json().contains("\"unbound\""));
    // one voice is not two: a name that is no voice at all is still an error
    let raw = beatscript_api::check_json(&one("melody c4 ~ ~ ~ inst=nosuchvoice"));
    assert_eq!(JsonValue::parse(&raw).unwrap().get("ok").and_then(JsonValue::as_bool), Some(false));
}

#[test]
fn an_unknown_wheel_preset_is_said_by_the_check_and_by_the_render() {
    assert_eq!(beatscript_api::wheel::preset_ids(), djlive::docall::WHEEL_PRESETS, "djlive's list is the Wheel's");
    let t = |id: &str| format!("#! beatscript 2\ntempo 120\nsection one 1 bars {{\n  deck A: kick x ~ ~ ~\n}}\nwheel load preset={id}\nwheel play\narrange one\nend after one\n");
    warns(&t("musicbox"), "musicbox", "has no instrument `musicbox`");
    let (_, notes) = render(&t("musicbox"));
    assert!(notes.contains("musicbox"), "{notes}");
    for id in djlive::docall::WHEEL_PRESETS {
        quiet(&t(id));
    }
    assert!(!render(&t("music-box")).1.contains("no instrument"));
}

#[test]
fn what_the_page_does_not_play_is_said_for_an_lfo_and_a_duck_is_played() {
    let with = |l: &str| format!("#! beatscript 2\ntempo 120\nsection one 4 bars {{\n  deck A: kick x ~ x ~\n  deck B: bass c2 ~ ~ ~\n  {l}\n}}\narrange one\nend after one\n");
    // the pump is the engine's own, on the page as in the render (every_feature_is_heard.rs hears it on both)
    for l in ["duck B under A.kick 6db", "do trick on kind=pump deck=B source=A"] {
        let w = warnings(&with(l));
        assert!(!w.iter().any(|(_, _, m)| m.contains("does not play this")), "{l}: {w:?}");
    }
    for l in ["deck A: delay lfo sine 1 bar depth=0.2 center=0.3", "master: delay lfo sine 1 bar depth=0.2 center=0.3", "deck A: crush lfo sine 1 bar depth=0.2 center=0.3"] {
        let w = warnings(&with(l));
        assert!(w.iter().any(|(_, _, m)| m.contains("does not play this")), "{l}: {w:?}");
    }
    for l in ["deck A: filter lp lfo sine 1 bar depth=300 center=900", "deck A: level lfo sine 1 bar depth=0.2 center=0.6", "master: crush lfo sine 1 bar depth=0.2 center=0.3"] {
        let w = warnings(&with(l));
        assert!(!w.iter().any(|(_, _, m)| m.contains("does not play this")), "{l}: {w:?}");
    }
}

#[test]
fn a_kit_that_is_not_heard_is_said_and_one_the_engine_does_not_have_is_never_the_one_heard() {
    let unheard = |t: &str| warnings(t).into_iter().filter(|w| w.2.contains("a deck has one drum kit")).count();
    warns(&one("kick x ~ ~ ~ kit=drums-808 | hihat ~ x ~ x kit=drums-cr78"), "drums-808", "is not heard");
    warns(&one("kick x ~ ~ ~ sound=kit:drums-808 | hihat ~ x ~ x kit=drums-cr78"), "kit:drums-808", "is not heard");
    assert_eq!(unheard(&one("kick x ~ ~ ~ kit=drums-808 | hihat ~ x ~ x sound=kit:nosuchkit")), 0);
    assert_eq!(unheard(&one("kick x ~ ~ ~ kit=drums-808 | bass c2 ~ ~ ~ sound=kit:drums-cr78")), 0);
}
