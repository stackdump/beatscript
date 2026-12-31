//! `master: crush` is the Master's insert crush (docs/BEATSCRIPT.md, "Control"), on the site as on the booth: the render of a
//! program with one is held to the loudness the booth's own render of the same text has (stackdump/djrust-vevr-se 2ea6cc17,
//! `djapp render-btw P OUT --float32`, on djrust b63a534; BS.1770 gated). Until 2026-12-26 the site played it on each deck's
//! FX unit, 0.11 LU louder at 0.6 and 0.51 at 1. When this repo moves to another djrust, measure the booth's numbers again.

#![allow(dead_code)]

#[path = "../src/render.rs"]
mod render;

use std::time::Instant;

use render::{Events, Format, Options};

const SR: u32 = 48_000;
/// How far the site may be from the booth, LU.
const TOLERANCE: f64 = 0.1;

/// The two decks of site/test/parity/repros, 8 bars, and one control line after them (07-master-crush is `master: crush 0.6`).
/// The auto master is off: the booth's numbers are from before it, and it would level the crush's loudness.
fn repro(line: &str) -> String {
    format!("tempo 128\nmaster: auto off\ndeck A: kick x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ | hihat ~ ~ x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ x ~ | clap ~ ~ ~ ~ x ~ ~ ~ ~ ~ ~ ~ x ~ ~ ~\ndeck B: bass a1 ~ a1 ~ c2 ~ a1 ~ e1 ~ a1 ~ g1 ~ a1 ~ inst=sub-bass | harmony <chord(am) chord(f) chord(c) chord(g)> inst=warm-pad\nend at bar 8\n{line}\n")
}

fn lufs(text: &str) -> f64 {
    let o = Options { sr: SR, format: Format::F32le, ..Options::default() };
    let (mut pcm, mut err): (Vec<u8>, Vec<u8>) = (Vec::new(), Vec::new());
    {
        let mut ev = Events::new(&mut err);
        render::render_to(text, &o, &mut pcm, &mut ev, Instant::now()).unwrap_or_else(|e| panic!("{text}: {}", e.message));
    }
    let side = |at: usize| -> Vec<f32> { pcm.chunks_exact(8).map(|c| f32::from_le_bytes(c[at..at + 4].try_into().unwrap())).collect() };
    djengine::musicality::loudness::IntegratedLoudness::integrated(&side(0), Some(&side(4)), f64::from(SR)).expect("a loudness")
}

fn parity(line: &str, booth: f64) {
    let site = lufs(&repro(line));
    assert!((site - booth).abs() <= TOLERANCE, "`{line}`: site {site:.2} LUFS against the booth's {booth:.2}");
}

#[test]
fn a_master_crush_is_as_loud_on_the_site_as_on_the_booth() {
    parity("master: crush 0.6", -13.06);
}

#[test]
fn a_full_master_crush_is_as_loud_on_the_site_as_on_the_booth() {
    parity("master: crush 1", -12.97);
}

#[test]
fn a_master_crush_ramp_is_as_loud_on_the_site_as_on_the_booth() {
    parity("master: crush 0 -> 1 over 8 bars", -13.03);
}

/// A held crush lets go: the program is back to its plain sound, as on the booth.
#[test]
fn a_held_master_crush_lets_go_as_on_the_booth() {
    parity("at bar 2 for 2 bars: master: crush 1", -12.95);
}
