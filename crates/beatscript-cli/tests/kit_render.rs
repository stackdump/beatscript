//! `kit=` is heard: `beatscript render` plays the drum kit a part names.
//!
//! Found by the daily loop (2026-12-21): `kit=drums`, `kit=drums-808` and `kit=drums-cr78` rendered byte-identical audio. The
//! render (and the page) hand `kit=NAME` to the engine as `setKit`, which looked for an installed sampled kit of that
//! name, found none, and played the default kit. Every BeatScript kit is a synth kit, so no `kit=` was ever heard.

#![allow(dead_code)]

#[path = "../src/render.rs"]
mod render;

use std::time::Instant;

use render::{Events, Format, Options};

fn render(text: &str) -> Vec<u8> {
    let o = Options { sr: 48_000, format: Format::F32le, ..Options::default() };
    let mut pcm: Vec<u8> = Vec::new();
    let mut err: Vec<u8> = Vec::new();
    {
        let mut ev = Events::new(&mut err);
        render::render_to(text, &o, &mut pcm, &mut ev, Instant::now()).unwrap_or_else(|e| panic!("render failed: {} {}", e.code, e.message));
    }
    pcm
}

fn one(param: &str) -> String {
    format!("#! beatscript 2\ntempo 120\nsection one 1 bars {{\n  deck A: kick x ~ ~ ~ ~ ~ ~ ~ {param} | snare ~ ~ ~ ~ x ~ ~ ~ {param} | hihat ~ ~ x ~ ~ ~ x ~ {param}\n}}\narrange one\nend after one\n")
}

/// Each kit renders its own sound; `kit=drums` is the default kit.
#[test]
fn every_kit_renders_its_own_sound() {
    let mut heard: Vec<(&str, Vec<u8>)> = Vec::new();
    for kit in djlive::seed::KITS {
        let pcm = render(&one(&format!("kit={kit}")));
        if let Some((same, _)) = heard.iter().find(|(_, p)| *p == pcm) {
            panic!("kit={kit} renders the same bytes as kit={same}");
        }
        heard.push((kit, pcm));
    }
    assert!(heard[0].0 == "drums" && heard[0].1 == render(&one("")), "kit=drums is the default kit");
}

/// A kit set in a later section is heard there, from its first bar.
#[test]
fn a_later_section_changes_the_kit() {
    let two = |second: &str| format!("#! beatscript 2\ntempo 120\nsection sa 2 bars {{\n  deck A: kick x ~ ~ ~ kit=drums\n}}\nsection sb 2 bars {{\n  deck A: kick x ~ ~ ~ kit={second}\n}}\narrange sa sb\nend after sb\n");
    let (same, other) = (render(&two("drums")), render(&two("drums-808")));
    assert_eq!(same.len(), other.len());
    // 2 bars at 120 = 4 s of 48 kHz stereo f32
    let line = 4 * 48_000 * 8;
    assert!(same[..line] == other[..line], "the first section plays its own kit to the bar line");
    let ms20 = 48 * 20 * 8;
    assert!(same[line..line + 10 * ms20] != other[line..line + 10 * ms20], "the second section's first kick is an 808");
}

/// A kit is the deck's (`setKit`): where a deck's parts name different ones, the last part's is heard on all of them.
#[test]
fn a_decks_last_kit_is_the_one_heard() {
    let two = |a: &str, b: &str| render(&format!("#! beatscript 2\ntempo 120\nsection one 1 bars {{\n  deck A: kick x ~ ~ ~ kit={a} | hihat ~ x ~ x kit={b}\n}}\narrange one\nend after one\n"));
    assert!(two("drums-808", "drums-cr78") == two("drums-cr78", "drums-cr78"));
    assert!(two("drums-cr78", "drums-808") == two("drums-808", "drums-808"));
}
