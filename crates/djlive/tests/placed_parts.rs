//! X1: a part line takes `at POS [for DUR]:` inside a section (docs/BEATSCRIPT.md, "Placed parts"; src/placed.rs).
//!
//! The pins: a placed part lowers to the stretches of one section, each stretch's nets are the nets the same stretch written
//! by hand would have, an alternation keeps its phase from the section's first bar, a program with no placed part is not
//! touched, and every refusal names its line.

use djlive::compile::{check, Check, Compiled};
use djlive::parse::parse;
use djlive::print::canonical;

fn ok_check(src: &str) -> Check {
    let c = check(src);
    let errs: Vec<String> = c.diagnostics.iter().filter(|d| d.is_error()).map(|d| format!("{}: {}", d.position(src).0, d.message)).collect();
    assert!(errs.is_empty() && c.compiled.is_some(), "{errs:?}\n{src}");
    c
}

fn ok(src: &str) -> Compiled {
    ok_check(src).compiled.unwrap()
}

fn error(src: &str) -> String {
    let c = check(src);
    let errs: Vec<String> = c.diagnostics.iter().filter(|d| d.is_error()).map(|d| d.message.clone()).collect();
    assert!(!errs.is_empty(), "expected an error:\n{src}");
    errs.join(" | ")
}

/// What a stretch plays, with no spans (they are where the text happened to be): each deck's parts, their text and hits.
fn shape(decks: &std::collections::BTreeMap<djlive::ast::Deck, djlive::compile::DeckIr>) -> String {
    decks
        .iter()
        .map(|(d, ir)| {
            let parts: Vec<String> = ir.parts.iter().map(|p| format!("{} {:?} {:?} {}", p.role, p.instrument, p.cycles, p.text)).collect();
            format!("{}[{}]", d.name(), parts.join(";"))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn sections(c: &Compiled) -> Vec<(String, u32, u32, bool)> {
    c.segments.iter().map(|s| (s.name.clone(), s.start, s.bars, s.chain)).collect()
}

const SONG: &str = "\
#! beatscript 2
tempo 136
key am
let acid_a = a1 ~ c2 ~ e2 ~ a1 ~
let acid_b = a1 ~ ~ ~ g1 ~ ~ ~
section intro 8 bars {
  deck B: bass acid_a inst=acid
  at bar 6 for 2 bars: deck A: hihat x*8
}
section drop 16 bars {
  deck A: kick x ~ ~ ~
  at bar 0 for 8 bars: deck B: bass acid_b inst=acid
  at bar 8 for 8 bars: deck B: bass acid_a inst=acid
}
arrange intro drop
";

#[test]
fn a_placed_part_cuts_its_section_into_stretches_of_one_section() {
    let c = ok(SONG);
    assert_eq!(
        sections(&c),
        vec![
            ("intro".into(), 0, 6, false),
            ("intro".into(), 6, 2, true),
            ("drop".into(), 8, 8, false),
            ("drop".into(), 16, 8, true),
        ]
    );
    // the song is as long as it was written
    assert_eq!(c.song_bars(), Some(24));
}

#[test]
fn a_stretch_plays_what_the_same_stretch_written_by_hand_plays() {
    let c = ok(SONG);
    // intro, bars 0..6: the bass alone; bars 6..8: the bass and the hats
    let by_hand_a = ok("tempo 136\nkey am\nlet acid_a = a1 ~ c2 ~ e2 ~ a1 ~\nsection s 6 bars {\n  deck B: bass acid_a inst=acid\n}\narrange s\n");
    assert_eq!(shape(&c.segments[0].decks), shape(&by_hand_a.segments[0].decks));
    let by_hand_b = ok("tempo 136\nkey am\nlet acid_a = a1 ~ c2 ~ e2 ~ a1 ~\nsection s 2 bars {\n  deck B: bass acid_a inst=acid\n  deck A: hihat x*8\n}\narrange s\n");
    assert_eq!(shape(&c.segments[1].decks), shape(&by_hand_b.segments[0].decks));
    // drop: kick + acid_b, then kick + acid_a
    let drop_a = ok("tempo 136\nkey am\nlet acid_b = a1 ~ ~ ~ g1 ~ ~ ~\nsection s 8 bars {\n  deck A: kick x ~ ~ ~\n  deck B: bass acid_b inst=acid\n}\narrange s\n");
    assert_eq!(shape(&c.segments[2].decks), shape(&drop_a.segments[0].decks));
    let drop_b = ok("tempo 136\nkey am\nlet acid_a = a1 ~ c2 ~ e2 ~ a1 ~\nsection s 8 bars {\n  deck A: kick x ~ ~ ~\n  deck B: bass acid_a inst=acid\n}\narrange s\n");
    assert_eq!(shape(&c.segments[3].decks), shape(&drop_b.segments[0].decks));
}

#[test]
fn a_placement_inside_its_section_is_one_stretch_when_it_fills_it() {
    // a part that fills its section whole, placed, plays exactly as the unplaced line does
    let placed = ok("tempo 120\nsection s 4 bars {\n  at bar 0 for 4 bars: deck A: kick x ~ x ~\n}\narrange s\n");
    let plain = ok("tempo 120\nsection s 4 bars {\n  deck A: kick x ~ x ~\n}\narrange s\n");
    assert_eq!(sections(&placed), sections(&plain));
    assert_eq!(shape(&placed.segments[0].decks), shape(&plain.segments[0].decks));
}

#[test]
fn no_for_runs_to_the_sections_end() {
    let c = ok("tempo 120\nsection s 8 bars {\n  deck A: kick x ~ x ~\n  at bar 5: deck B: bass a1 ~ a1 ~\n}\narrange s\n");
    assert_eq!(sections(&c), vec![("s".into(), 0, 5, false), ("s".into(), 5, 3, true)]);
}

#[test]
fn an_alternation_keeps_its_phase_from_the_sections_first_bar() {
    // `<a b>` is a on even bars, b on odd ones, counted from the section's first bar: placed at bar 1 it opens on b
    let placed = ok("tempo 120\nlet pa = c2 ~ ~ ~\nlet pb = e2 ~ ~ ~\nsection s 4 bars {\n  deck B: arp pa\n  at bar 1 for 2 bars: deck A: bass <pa pb>\n}\narrange s\n");
    let whole = ok("tempo 120\nlet pa = c2 ~ ~ ~\nlet pb = e2 ~ ~ ~\nsection s 4 bars {\n  deck B: arp pa\n  deck A: bass <pa pb>\n}\narrange s\n");
    // the placed stretch (bars 1..3) is the second stretch; its A-deck net is the whole line's net, rotated one bar
    assert_eq!(placed.segments[1].start, 1);
    let rotated = shape(&placed.segments[1].decks);
    let from_start = shape(&whole.segments[0].decks);
    assert_ne!(rotated, from_start, "the placed stretch opens on bar 1 of the alternation, not bar 0");
    // and the same stretch at bar 2 (phase 2) is the net from bar 0 again: the cycle is two bars long
    let at2 = ok("tempo 120\nlet pa = c2 ~ ~ ~\nlet pb = e2 ~ ~ ~\nsection s 4 bars {\n  deck B: arp pa\n  at bar 2 for 2 bars: deck A: bass <pa pb>\n}\narrange s\n");
    assert_eq!(shape(&at2.segments[1].decks), from_start);
}

#[test]
fn the_canonical_text_keeps_the_placement_and_is_a_fixed_point() {
    let once = canonical(&parse(SONG).program);
    assert!(once.contains("at bar 6 for 2 bars: deck A: hihat x*8"), "{once}");
    assert!(once.contains("at bar 8 for 8 bars: deck B: bass acid_a inst=acid"), "{once}");
    assert_eq!(canonical(&parse(&once).program), once);
}

#[test]
fn a_program_with_no_placed_part_is_lowered_as_it_was() {
    let c = ok("tempo 120\nsection sa 4 bars {\n  deck A: kick x ~ x ~\n}\nsection sb 4 bars {\n  deck A: snare ~ x ~ x\n}\narrange sa sb\n");
    assert_eq!(sections(&c), vec![("sa".into(), 0, 4, false), ("sb".into(), 4, 4, false)]);
}

#[test]
fn a_placed_part_outside_a_section_is_refused() {
    let m = error("tempo 120\nat bar 4: deck A: kick x ~ x ~\n");
    assert!(m.contains("belongs in a `section`"), "{m}");
}

#[test]
fn a_placement_past_the_end_or_too_long_names_the_most_that_fits() {
    let m = error("tempo 120\nsection s 4 bars {\n  at bar 4 for 1 bars: deck A: kick x ~ x ~\n}\narrange s\n");
    assert!(m.contains("past the end of `s`"), "{m}");
    let m = error("tempo 120\nsection s 4 bars {\n  at bar 2 for 4 bars: deck A: kick x ~ x ~\n}\narrange s\n");
    assert!(m.contains("does not fit") && m.contains("the most that fits is 2"), "{m}");
}

#[test]
fn a_placement_is_whole_bars() {
    let m = error("tempo 120\nsection s 4 bars {\n  at bar 1 beat 2: deck A: kick x ~ x ~\n}\narrange s\n");
    assert!(m.contains("bar line"), "{m}");
    let m = error("tempo 120\nsection s 4 bars {\n  at bar 1 for 2 beats: deck A: kick x ~ x ~\n}\narrange s\n");
    assert!(m.contains("whole bars"), "{m}");
}

#[test]
fn other_time_words_still_cannot_hold_a_part() {
    for t in ["every 2 bars", "on phrase", "after s", "for 2 bars"] {
        let m = error(&format!("tempo 120\nsection s 4 bars {{\n  {t}: deck A: kick x ~ x ~\n}}\narrange s\n"));
        assert!(m.contains("cannot hold a part") || m.contains("starts with `at`"), "{t}: {m}");
    }
}

#[test]
fn two_placed_parts_of_one_role_that_overlap_warn_and_the_later_plays() {
    let src = "tempo 120\nsection s 8 bars {\n  at bar 0 for 6 bars: deck B: bass a1 ~ a1 ~\n  at bar 4 for 4 bars: deck B: bass c2 ~ c2 ~\n}\narrange s\n";
    let ck = ok_check(src);
    let c = ck.compiled.as_ref().unwrap();
    let w: Vec<&str> = ck.diagnostics.iter().filter(|d| !d.is_error()).map(|d| d.message.as_str()).collect();
    assert!(w.iter().any(|m| m.contains("two `bass` parts overlap on deck B from bar 4 for 2 bars")), "{w:?}");
    // bars 4..6 play the later line: the stretch's net is the later part's
    let later = ok("tempo 120\nsection s 2 bars {\n  deck B: bass c2 ~ c2 ~\n}\narrange s\n");
    let at4 = c.segments.iter().find(|s| s.start == 4).expect("a stretch at bar 4");
    assert_eq!(shape(&at4.decks), shape(&later.segments[0].decks));
}

#[test]
fn a_section_stacked_with_another_cannot_place_a_part() {
    let m = error("tempo 120\nsection sa 4 bars {\n  at bar 1 for 2 bars: deck A: kick x ~ x ~\n}\nsection sb 4 bars {\n  deck B: bass a1 ~ a1 ~\n}\narrange stack(sa, sb)\n");
    assert!(m.contains("plays with another section stacked with it"), "{m}");
}

#[test]
fn a_placed_part_in_a_def_is_placed_in_the_section_that_calls_it() {
    let c = ok("tempo 120\ndef hats() {\n  at bar 2 for 2 bars: deck A: hihat x*8\n}\nsection s 4 bars {\n  deck B: bass a1 ~ a1 ~\n  hats()\n}\narrange s\n");
    assert_eq!(sections(&c), vec![("s".into(), 0, 2, false), ("s".into(), 2, 2, true)]);
}
