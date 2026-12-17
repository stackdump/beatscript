//! `deck A: shift N`: a deck's displacement in its section (docs/BEATSCRIPT.md "Deck shift"). Every part the deck plays there
//! (a `let`'s or an inline pattern, drums, bass, chords) moves N sixteenth steps later (N < 0: earlier), carried across the bar
//! lines: the deck's cycle is one ring of `period * 16` steps, turned by N. Unlike `rot`, which turns each bar inside itself.

use djlive::ast::Deck;
use djlive::compile::{check, Compiled};
use djlive::diag::{render_all, Diagnostic};

fn ok(src: &str) -> Compiled {
    let c = check(src);
    assert!(c.ok(), "{}\n{}", src, render_all(&c.diagnostics, src));
    c.compiled.unwrap()
}

fn errors(src: &str) -> Vec<Diagnostic> {
    let c = check(src);
    assert!(!c.ok(), "expected an error:\n{src}");
    c.diagnostics.into_iter().filter(Diagnostic::is_error).collect()
}

/// The hits of `role` on `deck` in the segment named `seg`, bar by bar through the segment: (bar, step, note).
fn hits(c: &Compiled, seg: &str, deck: Deck, role: &str) -> Vec<(u32, u8, u8)> {
    let s = c.segments.iter().find(|s| s.name == seg).unwrap_or_else(|| panic!("no segment {seg}"));
    let ir = &s.decks[&deck];
    let p = ir.parts.iter().find(|p| p.role == role).unwrap_or_else(|| panic!("no {role} part"));
    let mut out = Vec::new();
    for bar in 0..s.bars {
        let cyc = &p.cycles[bar as usize % p.cycles.len()];
        let mut bar_hits: Vec<(u32, u8, u8)> = cyc.iter().map(|h| (bar, h.step, h.note)).collect();
        bar_hits.sort();
        out.extend(bar_hits);
    }
    out
}

fn steps_of_bar(h: &[(u32, u8, u8)], bar: u32) -> Vec<u8> {
    h.iter().filter(|x| x.0 == bar).map(|x| x.1).collect()
}

fn one_section(body: &str, bars: u32) -> String {
    format!("#! beatscript 2\ntempo 120\nkey am\nsection s {bars} bars {{\n{body}}}\narrange {{ s }} end\n")
}

const FOUR: &str = "x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ x ~ ~ ~";

#[test]
fn four_on_the_floor_shifted_two_lands_on_the_offbeat_sixteenths() {
    let src = one_section(&format!("  deck A: kick {FOUR} kit=drums\n  deck A: shift +2\n"), 4);
    let c = ok(&src);
    let h = hits(&c, "s", Deck::A, "kick");
    for bar in 0..4 {
        assert_eq!(steps_of_bar(&h, bar), vec![2, 6, 10, 14], "bar {bar}");
    }
}

#[test]
fn a_hit_on_step_15_is_carried_into_the_next_bar() {
    // a 2-bar cycle: a hit on the last step of its first bar, nothing in its second
    let lets = "let last = ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ x\nlet none = ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~\n";
    let src = format!("#! beatscript 2\ntempo 120\n{lets}section s 4 bars {{\n  deck A: kick <last none>\n  deck A: shift 2\n}}\narrange {{ s }} end\n");
    let c = ok(&src);
    let h = hits(&c, "s", Deck::A, "kick");
    // step 15 + 2 is step 1 of the NEXT bar: bars 1 and 3, never 0 and 2 (where `rot 2` would put it)
    assert_eq!(h.iter().map(|x| (x.0, x.1)).collect::<Vec<_>>(), vec![(1, 1), (3, 1)]);
}

#[test]
fn a_two_bar_cycle_keeps_its_bar_order() {
    let lets = "let one = x ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~\nlet two = x ~ ~ ~ ~ ~ ~ ~ x ~ ~ ~ ~ ~ ~ ~\n";
    let src = format!("#! beatscript 2\ntempo 120\n{lets}section s 4 bars {{\n  deck A: kick <one two>\n  deck A: shift 2\n}}\narrange {{ s }} end\n");
    let c = ok(&src);
    let h = hits(&c, "s", Deck::A, "kick");
    assert_eq!(steps_of_bar(&h, 0), vec![2]);
    assert_eq!(steps_of_bar(&h, 1), vec![2, 10]);
    assert_eq!(steps_of_bar(&h, 2), vec![2]);
    assert_eq!(steps_of_bar(&h, 3), vec![2, 10]);
}

/// Every hit of the part, as (absolute step in the segment, note), turned by `n` steps on the ring of the deck's period.
fn turned(h: &[(u32, u8, u8)], n: i64, ring: i64) -> Vec<(i64, u8)> {
    let mut v: Vec<(i64, u8)> = h.iter().map(|&(b, s, note)| ((i64::from(b) * 16 + i64::from(s) + n).rem_euclid(ring), note)).collect();
    v.sort();
    v
}

fn flat(h: &[(u32, u8, u8)]) -> Vec<(i64, u8)> {
    let mut v: Vec<(i64, u8)> = h.iter().map(|&(b, s, note)| (i64::from(b) * 16 + i64::from(s), note)).collect();
    v.sort();
    v
}

#[test]
fn inline_patterns_chords_and_bass_all_move() {
    let parts = "  deck A: harmony <i VI> | bass a1 ~ ~ a1 ~ ~ c2 ~ e2 ~ ~ ~ g1 ~ ~ ~ | hihat ~ x ~ x\n";
    let plain = ok(&one_section(parts, 2));
    for n in [1i64, 3, -1, 15, -15] {
        let shifted = ok(&one_section(&format!("{parts}  deck A: shift {n}\n"), 2));
        for role in ["harmony", "bass", "hihat"] {
            let a = hits(&plain, "s", Deck::A, role);
            let b = hits(&shifted, "s", Deck::A, role);
            assert_eq!(flat(&b), turned(&a, n, 32), "{role} shift {n}");
        }
    }
}

#[test]
fn negative_shift_pulls_the_downbeat_into_the_bar_before() {
    let src = one_section(&format!("  deck A: kick {FOUR}\n  deck A: shift -1\n"), 2);
    let h = hits(&ok(&src), "s", Deck::A, "kick");
    assert_eq!(steps_of_bar(&h, 0), vec![3, 7, 11, 15]);
    assert_eq!(steps_of_bar(&h, 1), vec![3, 7, 11, 15]);
}

#[test]
fn shift_zero_and_no_shift_play_the_same_nets() {
    let body = format!("  deck A: kick {FOUR} | bass <a1 c2>\n");
    let plain = ok(&one_section(&body, 4));
    let zero = ok(&one_section(&format!("{body}  deck A: shift 0\n"), 4));
    assert_eq!(plain.segments[0].decks, zero.segments[0].decks);
    assert_eq!(plain.net_cids(), zero.net_cids());
    // the text is not the same, so the program is not
    assert_ne!(plain.cid, zero.cid);
}

#[test]
fn only_its_deck_and_its_section_move() {
    let src = format!(
        "#! beatscript 2\ntempo 120\nsection sa 2 bars {{\n  deck A: kick {FOUR}\n  deck B: kick {FOUR}\n  deck A: shift 2\n}}\nsection sb 2 bars {{\n  deck A: kick {FOUR}\n}}\narrange {{ sa sb }} end\n"
    );
    let c = ok(&src);
    assert_eq!(steps_of_bar(&hits(&c, "sa", Deck::A, "kick"), 0), vec![2, 6, 10, 14]);
    assert_eq!(steps_of_bar(&hits(&c, "sa", Deck::B, "kick"), 0), vec![0, 4, 8, 12]);
    assert_eq!(steps_of_bar(&hits(&c, "sb", Deck::A, "kick"), 0), vec![0, 4, 8, 12]);
}

#[test]
fn the_songs_own_parts_move_in_a_shifted_section_and_a_song_level_shift_is_every_sections() {
    // a part outside every section plays in each: a section's shift moves it there
    let src = format!("#! beatscript 2\ntempo 120\ndeck A: hihat ~ ~ x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ x ~\nsection sa 1 bars {{\n  deck A: kick {FOUR}\n  deck A: shift 1\n}}\nsection sb 1 bars {{\n  deck A: kick {FOUR}\n}}\narrange {{ sa sb }} end\n");
    let c = ok(&src);
    assert_eq!(steps_of_bar(&hits(&c, "sa", Deck::A, "hihat"), 0), vec![3, 7, 11, 15]);
    assert_eq!(steps_of_bar(&hits(&c, "sb", Deck::A, "hihat"), 0), vec![2, 6, 10, 14]);
    // a shift outside every section is every section's, and a section's own replaces it
    let src = format!("#! beatscript 2\ntempo 120\ndeck A: shift 2\nsection sa 1 bars {{\n  deck A: kick {FOUR}\n}}\nsection sb 1 bars {{\n  deck A: kick {FOUR}\n  deck A: shift -1\n}}\narrange {{ sa sb }} end\n");
    let c = ok(&src);
    assert_eq!(steps_of_bar(&hits(&c, "sa", Deck::A, "kick"), 0), vec![2, 6, 10, 14]);
    assert_eq!(steps_of_bar(&hits(&c, "sb", Deck::A, "kick"), 0), vec![3, 7, 11, 15]);
}

#[test]
fn a_program_with_no_sections_shifts_its_deck() {
    let src = format!("#! beatscript 2\ntempo 120\ndeck A: kick <[{FOUR}] [x ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ x]>\ndeck A: shift 1\n");
    let c = ok(&src);
    let p = c.decks[&Deck::A].parts.iter().find(|p| p.role == "kick").unwrap();
    let bar = |i: usize| p.cycles[i].iter().map(|h| h.step).collect::<Vec<_>>();
    // the second bar's step 15 comes round to the first bar's step 0
    assert_eq!(bar(0), vec![0, 1, 5, 9, 13]);
    assert_eq!(bar(1), vec![1]);
}

#[test]
fn the_canonical_text_drops_the_plus_and_is_a_fixed_point() {
    let c = ok(&one_section(&format!("  deck A: kick {FOUR}\n  deck A: shift +2\n"), 1));
    assert!(c.text.contains("deck A: shift 2\n"), "{}", c.text);
    assert_eq!(ok(&c.text).cid, c.cid);
    let c = ok(&one_section(&format!("  deck A: kick {FOUR}\n  deck A: shift -3\n"), 1));
    assert!(c.text.contains("deck A: shift -3\n"), "{}", c.text);
    assert_eq!(ok(&c.text).cid, c.cid);
}

#[test]
fn shift_is_still_a_name() {
    // `shift` is no reserved word: it names a let, a section, a def
    ok(&format!("#! beatscript 2\ntempo 120\nlet shift = {FOUR}\nsection s 1 bars {{\n  deck A: kick shift\n}}\narrange {{ s }} end\n"));
    ok(&format!("#! beatscript 2\ntempo 120\nsection shift 1 bars {{\n  deck A: kick {FOUR}\n}}\narrange {{ shift }} end\n"));
    ok(&format!("#! beatscript 2\ntempo 120\ndef shift(d) {{\n  deck $d: kick {FOUR}\n}}\nsection s 1 bars {{\n  shift(A)\n}}\narrange {{ s }} end\n"));
    // a scalar `let shift` is put in place of its name everywhere but where the word is the deck's verb
    let c = ok(&format!("#! beatscript 2\ntempo 120\nlet shift = 2\nsection s 1 bars {{\n  deck A: kick {FOUR}\n  deck A: shift shift\n}}\narrange {{ s }} end\n"));
    assert_eq!(steps_of_bar(&hits(&c, "s", Deck::A, "kick"), 0), vec![2, 6, 10, 14]);
}

#[test]
fn bad_shifts_say_why() {
    let has = |src: &str, what: &str| {
        let e = errors(src);
        assert!(e.iter().any(|d| d.message.contains(what) || d.help.as_deref().is_some_and(|h| h.contains(what))), "{what}: {e:?}\n{src}");
    };
    let sec = |line: &str| one_section(&format!("  deck A: kick {FOUR}\n  {line}\n"), 4);
    has(&sec("deck A: shift 16"), "-15 to 15");
    has(&sec("deck A: shift -16"), "-15 to 15");
    has(&sec("deck A: shift 1.5"), "whole");
    has(&sec("deck A: shift"), "how many");
    has(&sec("deck A: shift two"), "how many");
    has(&sec("master: shift 2"), "deck");
    has(&sec("shift 2"), "deck");
    has(&sec("at bar 2: deck A: shift 2"), "time word");
    has(&sec("for 2 bars: deck A: shift 2"), "time word");
    has(&sec("deck A: shift 2\n  deck A: shift 1"), "twice");
    has(&sec("control: shift 2"), "deck");
}

#[test]
fn a_defs_shift_a_chance_part_and_a_jux_twin_all_move() {
    // a def's body may hold the deck's shift: it is the shift of the section that calls it
    let src = format!("#! beatscript 2\ntempo 120\ndef push(d, n) {{\n  deck $d: shift $n\n}}\nsection s 1 bars {{\n  deck A: kick {FOUR}\n  push(A, 3)\n}}\narrange {{ s }} end\n");
    assert_eq!(steps_of_bar(&hits(&ok(&src), "s", Deck::A, "kick"), 0), vec![3, 7, 11, 15]);
    // what a chance part may play moves with what it plays
    let body = "  deck A: hihat x*16?0.5 seed=7\n";
    let plain = ok(&one_section(body, 2));
    let shifted = ok(&one_section(&format!("{body}  deck A: shift 1\n"), 2));
    let p0 = &plain.segments[0].decks[&Deck::A].parts[0];
    let p1 = &shifted.segments[0].decks[&Deck::A].parts[0];
    assert!(!p0.may.0.is_empty());
    assert_eq!(p1.may.0, djlive::compile::shift_grid(&p0.may.0, 1));
    assert_eq!(p1.cycles, djlive::compile::shift_grid(&p0.cycles, 1));
    // a `jux`'d part's right copy moves with it
    let src = |shift: &str| format!("#! beatscript 2\ntempo 120\nkey am\nlet p = a3 c4 ~ e4 g4 ~ a4 ~\nsection s 1 bars {{\n  deck A: melody p\n{shift}}}\narrange {{\n  ~ p jux rev\n  s\n}}\n");
    let plain = ok(&src(""));
    let shifted = ok(&src("  deck A: shift 2\n"));
    let t0 = plain.segments[0].decks[&Deck::A].parts[0].twin.as_ref().expect("a twin");
    let t1 = shifted.segments[0].decks[&Deck::A].parts[0].twin.as_ref().expect("a twin");
    assert_eq!(t1.cycles, djlive::compile::shift_grid(&t0.cycles, 2));
}

#[test]
fn shift_is_highlighted_as_the_decks_verb_only() {
    use djlive::highlight::{highlight, Class};
    let src = "let shift = x ~ x ~\ndeck A: shift 2\ndeck B: kick shift\n";
    let classes = highlight(src);
    let at = |from: usize| classes.iter().find(|(s, _)| s.start == from).map(|(_, c)| *c);
    let verb = src.find("shift 2").unwrap();
    assert_eq!(at(verb), Some(Class::Action));
    assert_ne!(at(src.find("shift =").unwrap()), Some(Class::Action));
    assert_ne!(at(src.rfind("shift").unwrap()), Some(Class::Action));
}

#[test]
fn the_timeline_shows_the_shift_as_a_chip_of_its_deck() {
    let c = ok(&one_section(&format!("  deck A: kick {FOUR}\n  deck A: shift 2\n"), 4));
    let chip = c.timeline.chips.iter().find(|k| k.call == "shift").expect("a shift chip");
    assert_eq!(chip.lane, "ctl.A");
    assert_eq!(chip.text, "deck A: shift 2");
    assert_eq!(chip.section.as_deref(), Some("s"));
}
