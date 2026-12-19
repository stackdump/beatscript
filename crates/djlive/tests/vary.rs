//! `vary(p, depth)` / `vary(p, depth, seed)` / `vary(p, depth, seed, bars)`: a line that writes a new bar every bar over a
//! fixed skeleton (docs/BEATSCRIPT.md, "Pattern transforms"). The skeleton of `p` (accented steps, steps on the beat,
//! slides) stays as written; each bar re-picks the share `depth` of the other notes among the notes of the key, near the
//! note it replaces, toward the section's numeral chord when it has one (else the key's triad on the skeleton note before).
//! Only the pitch changes: every note stays on its step. Decided by a hash of (seed, bar, step, note), so the same text is
//! the same notes and the same CID.

mod common;

use std::collections::BTreeSet;

use common::{reformat, Rng};
use djlive::ast::Deck;
use djlive::compile::{check, Compiled};
use djlive::diag::Diagnostic;

fn ok(src: &str) -> Compiled {
    let c = check(src);
    c.compiled.unwrap_or_else(|| panic!("does not compile:\n{}", djlive::diag::render_all(&c.diagnostics, src)))
}

fn errors(src: &str) -> Vec<Diagnostic> {
    let c = check(src);
    assert!(c.compiled.is_none(), "should not compile: {src}");
    c.diagnostics.into_iter().filter(Diagnostic::is_error).collect()
}

/// One hit: (step, note, accent, slide).
type H = (u8, u8, bool, bool);

/// A program of one bass part in D major over a 16-bar section.
fn prog(part: &str) -> String {
    format!("#! beatscript 2\ntempo 124\nkey d\nlet rd = d2! ~ a1 d2 f#2 ~ a1 ~ d2 ~ e2 f#2^ g2 ~ a2 b2\nlet rd2 = d2! ~ b1 d2 e2 ~ b1 ~ d2 ~ c#2 d2^ e2 ~ f#2 a2\nlet rd3 = g1! ~ d2 g1 b1 ~ d2 ~ g1 ~ a1 b1^ d2 ~ e2 f#2\nsection run 16 bars {{\n  deck A: {part}\n}}\narrange run\n")
}

/// The hits of the bass, one list per bar of its cycle.
fn bars(c: &Compiled) -> Vec<Vec<H>> {
    let part = c.segments[0].decks[&Deck::A].parts.iter().find(|p| p.role == "bass").expect("a bass");
    part.cycles.iter().map(|b| b.iter().map(|h| (h.step, h.note, h.accent, h.slide)).collect()).collect()
}

fn hits_of(part: &str) -> Vec<Vec<H>> {
    bars(&ok(&prog(part)))
}

/// The written line `rd`, one bar.
fn written() -> Vec<H> {
    let b = hits_of("bass rd");
    assert_eq!(b.len(), 1, "`rd` is one bar");
    b[0].clone()
}

/// The skeleton of a bar: its accents, its slides and the steps on the beat.
fn skeleton(bar: &[H]) -> Vec<H> {
    bar.iter().copied().filter(|h| h.2 || h.3 || h.0 % 4 == 0).collect()
}

const D_MAJOR: [u8; 7] = [2, 4, 6, 7, 9, 11, 1];

// ---------------------------------------------------------------------------------------------------------------
// determinism

#[test]
fn the_same_text_is_the_same_notes_and_the_same_cid() {
    let src = prog("bass vary(rd, 0.4, 7)");
    let (a, b) = (ok(&src), ok(&src));
    assert_eq!(a.cid, b.cid);
    assert_eq!(bars(&a), bars(&b));
    assert_eq!(a.decks[&Deck::A].net_cid(), b.decks[&Deck::A].net_cid());
    // written out another way: the same program
    let mut rng = Rng(0x5eed_7a11);
    for _ in 0..8 {
        let other = reformat(&src, &mut rng);
        let c = ok(&other);
        assert_eq!(c.cid, a.cid, "{other}");
        assert_eq!(bars(&c), bars(&a), "{other}");
    }
}

#[test]
fn the_canonical_text_prints_the_call_as_written() {
    let a = ok(&prog("bass vary( rd ,0.40,7 )"));
    let b = ok(&prog("bass vary(rd, 0.4, 7)"));
    assert_eq!(a.cid, b.cid);
    let part = b.segments[0].decks[&Deck::A].parts.iter().find(|p| p.role == "bass").unwrap();
    // (the part's text is the line with its lets written out)
    assert!(part.text.starts_with("bass vary(") && part.text.ends_with(", 0.4, 7)"), "{}", part.text);
}

#[test]
fn another_seed_is_another_line_and_the_same_seed_the_same() {
    let a = hits_of("bass vary(rd, 0.5, 7)");
    let b = hits_of("bass vary(rd, 0.5, 8)");
    assert_ne!(a, b);
    assert_eq!(a, hits_of("bass vary(rd, 0.5, 7)"));
}

#[test]
fn bars_differ_from_one_another() {
    let b = hits_of("bass vary(rd, 0.6, 7)");
    let distinct: BTreeSet<_> = b.iter().cloned().collect();
    assert!(distinct.len() >= 6, "eight bars at depth 0.6 are mostly different bars: {}", distinct.len());
}

// ---------------------------------------------------------------------------------------------------------------
// what changes and what does not

#[test]
fn depth_zero_is_the_line_as_written_every_bar() {
    let w = written();
    let b = hits_of("bass vary(rd, 0, 7)");
    assert!(!b.is_empty());
    for (i, bar) in b.iter().enumerate() {
        assert_eq!(bar, &w, "bar {i}");
    }
}

#[test]
fn accents_beats_and_slides_never_change() {
    let w = written();
    let sk = skeleton(&w);
    assert_eq!(sk.iter().map(|h| h.0).collect::<Vec<_>>(), vec![0, 4, 8, 11, 12], "rd's skeleton");
    for depth in ["0.3", "0.7", "1"] {
        for seed in 0..12 {
            for (i, bar) in hits_of(&format!("bass vary(rd, {depth}, {seed})")).iter().enumerate() {
                for h in &sk {
                    assert!(bar.contains(h), "depth {depth} seed {seed} bar {i}: {h:?} is gone from {bar:?}");
                }
                // and nothing new lands on a beat
                for h in bar.iter().filter(|h| h.0 % 4 == 0) {
                    assert!(sk.contains(h), "depth {depth} seed {seed} bar {i}: {h:?} is new on a beat");
                }
            }
        }
    }
}

#[test]
fn re_picked_notes_are_notes_of_the_key_near_the_line() {
    let w = written();
    let (lo, hi) = (w.iter().map(|h| h.1).min().unwrap(), w.iter().map(|h| h.1).max().unwrap());
    for seed in 0..16 {
        for bar in hits_of(&format!("bass vary(rd, 1, {seed})")) {
            for h in &bar {
                assert!(D_MAJOR.contains(&(h.1 % 12)), "seed {seed}: {} is not in D major", h.1);
                assert!(h.1 + 7 >= lo && h.1 <= hi + 7, "seed {seed}: {} is more than a fifth from the line", h.1);
            }
        }
    }
}

#[test]
fn at_depth_one_every_passing_note_changes() {
    let w = written();
    let passing: Vec<H> = w.iter().copied().filter(|h| !skeleton(&w).contains(h)).collect();
    assert_eq!(passing.len(), 6);
    for seed in 0..8 {
        for (i, bar) in hits_of(&format!("bass vary(rd, 1, {seed})")).iter().enumerate() {
            for p in &passing {
                assert!(!bar.contains(p), "seed {seed} bar {i}: {p:?} was kept at depth 1");
            }
            assert_eq!(bar.len(), w.len(), "seed {seed} bar {i}: as many notes as the line");
        }
    }
}

#[test]
fn only_the_pitch_changes_every_note_stays_on_its_step() {
    // Matt, 2026-12-19: vary moves no onsets (timing is `deck A: shift N`'s): bar for bar the steps, accents and slides are
    // the line's, in order, and only notes differ
    let w = written();
    let shape: Vec<(u8, bool, bool)> = w.iter().map(|h| (h.0, h.2, h.3)).collect();
    for depth in ["0.4", "1"] {
        for seed in 0..32 {
            for (i, bar) in hits_of(&format!("bass vary(rd, {depth}, {seed})")).iter().enumerate() {
                let got: Vec<(u8, bool, bool)> = bar.iter().map(|h| (h.0, h.2, h.3)).collect();
                assert_eq!(got, shape, "depth {depth} seed {seed} bar {i}: the steps moved");
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// the chord: the section's numerals', else the key's triad on the skeleton

/// A bass line in A minor varied at depth 1 with `seed`, in a section whose deck B plays `harmony` (none when empty).
fn minor(harmony: &str, seed: u32) -> Vec<Vec<H>> {
    let b = if harmony.is_empty() { String::new() } else { format!("  deck B: harmony {harmony}\n") };
    bars(&ok(&format!("#! beatscript 2\ntempo 124\nkey am\nsection run 8 bars {{\n  deck A: bass vary([a1! ~ c2 e2 a1 ~ b1 c2 a1 ~ d2 e2 a1 ~ f2 g2], 1, {seed})\n{b}}}\narrange run\n")))
}

/// The pitch classes the passing notes (off the beat: the line has no accent off it and no slide) took over 24 seeds.
fn passing_pcs(harmony: &str) -> Vec<u8> {
    (0..24).flat_map(|seed| minor(harmony, seed).into_iter().flatten().filter(|h| h.0 % 4 != 0).map(|h| h.1 % 12)).collect()
}

#[test]
fn with_a_numeral_in_the_section_vary_picks_toward_its_chord() {
    // `harmony V` in A minor is E major (E G# B): its leading tone G# is not in the key, and vary may now pick it, and
    // picks the chord's tones more often than the line without it does
    let with = passing_pcs("V");
    let without = passing_pcs("");
    assert!(with.contains(&8), "the section's V brings G#: {with:?}");
    let chord = |pcs: &[u8]| pcs.iter().filter(|p| [4u8, 8, 11].contains(p)).count() as f64 / pcs.len() as f64;
    assert!(chord(&with) > chord(&without) + 0.1, "E G# B: {:.2} with the numeral, {:.2} without", chord(&with), chord(&without));
    // a numeral that changes per bar is read per bar: `<i iv>` alternates A minor and D minor
    for seed in 0..8 {
        let b = minor("<i iv>", seed);
        let picks = |bar: usize| b[bar].iter().filter(|h| h.0 % 4 != 0).map(|h| h.1 % 12).collect::<Vec<u8>>();
        let d_minor = [2u8, 5, 9];
        assert!(picks(0).iter().all(|p| [9u8, 11, 0, 2, 4, 5, 7].contains(p)), "seed {seed}: in key");
        assert!(b.len() == 8 && picks(1).iter().all(|p| [9u8, 11, 0, 2, 4, 5, 7].contains(p) || d_minor.contains(p)));
    }
}

#[test]
fn with_no_numeral_vary_keeps_to_the_key_and_the_skeletons_triad() {
    // no harmony, and a harmony written as a chord symbol (not a numeral): the section has no numeral chord, so every
    // re-picked note is a note of A minor, as it always was
    for harmony in ["", "chord(e)"] {
        let pcs = passing_pcs(harmony);
        assert!(!pcs.is_empty());
        assert!(pcs.iter().all(|p| [9u8, 11, 0, 2, 4, 5, 7].contains(p)), "`{harmony}`: {pcs:?} leaves A minor");
    }
    // and the same text with and without a drum deck beside it is the same line: only a numeral changes the chord
    assert_eq!(minor("", 3), bars(&ok("#! beatscript 2\ntempo 124\nkey am\nsection run 8 bars {\n  deck A: bass vary([a1! ~ c2 e2 a1 ~ b1 c2 a1 ~ d2 e2 a1 ~ f2 g2], 1, 3)\n  deck B: kick x ~ x ~\n}\narrange run\n")));
}

#[test]
fn the_cycle_is_eight_bars_or_the_bars_given() {
    assert_eq!(hits_of("bass vary(rd, 0.4, 7)").len(), 8);
    assert_eq!(hits_of("bass vary(rd, 0.4)").len(), 8, "the seed is the part's when left out");
    assert_eq!(hits_of("bass vary(rd, 0.4, 7, 4)").len(), 4);
    assert_eq!(hits_of("bass vary(rd, 0.4, 7, 1)").len(), 1);
    // with the line's own cycle: the two come round together
    assert_eq!(hits_of("bass vary([<rd rd2 rd3>], 0.4, 7)").len(), 24);
    assert_eq!(hits_of("bass vary([<rd rd2>], 0.4, 7, 4)").len(), 4);
}

#[test]
fn the_bar_count_repeats() {
    let b = hits_of("bass vary(rd, 0.5, 3, 2)");
    assert_eq!(b.len(), 2);
    assert_ne!(b[0], b[1]);
}

#[test]
fn a_hit_in_a_tonal_part_is_its_root() {
    // `x` in a bass is the key's root at the part's octave: a passing one may be re-picked
    let b = hits_of("bass vary([x ~ x x x ~ x ~ x ~ x x x ~ x x], 1, 5) oct=2");
    let root = b[0].iter().find(|h| h.0 == 0).unwrap().1;
    assert!(b.iter().flatten().any(|h| h.1 != root), "some passing hit becomes another note");
    for bar in &b {
        for h in bar {
            assert!(D_MAJOR.contains(&(h.1 % 12)));
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// what it says

fn says(part: &str, what: &str) {
    let errs = errors(&prog(part));
    assert!(errs.iter().any(|d| d.message.contains(what)), "{part}: wanted {what:?}, got {:?}", errs.iter().map(|d| &d.message).collect::<Vec<_>>());
}

#[test]
fn bad_arguments_say_so() {
    says("bass vary(rd)", "vary() takes 2 to 4");
    says("bass vary(rd, 0.4, 7, 8, 9)", "vary() takes 2 to 4");
    says("bass vary(rd, 1.5, 7)", "0 to 1");
    says("bass vary(rd, -0.2, 7)", "0 to 1");
    says("bass vary(rd, 0.4, 2.5)", "the seed is a whole number");
    says("bass vary(rd, 0.4, 7, 0)", "the bar count");
    says("bass vary(rd, 0.4, 7, 65)", "the bar count");
    says("bass vary(rd, 0.4, 7, 2.5)", "the bar count");
    says("bass vary(rd, lots, 7)", "the share of passing notes");
}

#[test]
fn a_drum_part_is_told_to_use_degrade_or_maybe() {
    let errs = errors(&prog("hihat vary([x*16], 0.3, 4)"));
    let d = errs.iter().find(|d| d.message.contains("vary()")).expect("a vary diagnostic");
    assert!(d.message.contains("drum"), "{}", d.message);
    let help = format!("{d:?}");
    assert!(help.contains("degrade") && help.contains("maybe"), "{help}");
}

#[test]
fn vary_is_not_a_name_a_let_can_take() {
    let errs = errors("#! beatscript 2\nlet vary = c2 ~ e2 ~\ndeck A: bass vary\n");
    assert!(errs.iter().any(|d| d.message.contains("generator or transform")), "{:?}", errs.iter().map(|d| &d.message).collect::<Vec<_>>());
}
