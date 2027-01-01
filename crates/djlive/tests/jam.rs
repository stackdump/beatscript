//! `jam(pool, density[, seed][, bars])`: a drawn line that keeps changing, and the hat's `open` and `crash`
//! (docs/BEATSCRIPT.md, "Generators").

use djlive::ast::Deck;
use djlive::compile::{check, Compiled};

fn ok(src: &str) -> Compiled {
    let c = check(src);
    c.compiled.unwrap_or_else(|| panic!("does not compile:\n{}", djlive::diag::render_all(&c.diagnostics, src)))
}

fn refused(src: &str) -> String {
    let c = check(src);
    assert!(c.compiled.is_none(), "should not compile: {src}");
    c.diagnostics.iter().filter(|d| d.is_error()).map(|d| d.message.clone()).collect::<Vec<_>>().join(" / ")
}

/// (step, note, accent, slide)
type H = (u8, u8, bool, bool);

fn bars(part: &str) -> Vec<Vec<H>> {
    let c = ok(&format!("#! beatscript 2\ntempo 124\nkey em\ndeck B: {part}\n"));
    c.decks[&Deck::B].parts[0].cycles.iter().map(|b| b.iter().map(|h| (h.step, h.note, h.accent, h.slide)).collect()).collect()
}

const LINE: &str = "bass jam([1 1 1 3 4 5 7], 0.74, 7)";

#[test]
fn a_line_lasts_and_mutates_a_few_steps_at_a_time() {
    let b = bars(LINE);
    assert_eq!(b.len(), 32, "it comes round in 32 bars");
    let step = |bar: &[H], s: u8| bar.iter().find(|h| h.0 == s).copied();
    for (i, w) in b.windows(2).enumerate() {
        let moved = (0..16).filter(|s| step(&w[0], *s).map(|h| (h.1, h.2)) != step(&w[1], *s).map(|h| (h.1, h.2))).count();
        if (i + 1) % 4 == 0 {
            assert!(moved <= 3, "bar {}: {moved} steps changed", i + 1);
        } else {
            assert_eq!(w[0], w[1], "bar {} is not a mutation bar", i + 1);
        }
    }
    let lines: std::collections::BTreeSet<_> = b.iter().collect();
    assert!(lines.len() >= 5, "{} different bars in 32", lines.len());
}

#[test]
fn a_new_line_after_thirty_two_bars_and_the_home_note_first() {
    let b = bars("bass jam([1 1 1 3 4 5 7], 0.74, 7, 64)");
    assert_eq!(b.len(), 64);
    assert_ne!(b[31], b[32]);
    let home = b[0][0];
    for (i, bar) in b.iter().enumerate() {
        assert_eq!((bar[0].0, bar[0].1), (0, home.1), "bar {i} starts at home");
    }
}

#[test]
fn a_line_goes_on_from_any_bar_of_it() {
    let whole = bars("bass jam([1 1 1 3 4 5 7], 0.74, 7, 64)");
    assert_eq!(bars("bass jam([1 1 1 3 4 5 7], 0.74, 7, 32, 32)"), whole[32..]);
    // one phrase of it, kept: its four bars are the same bar
    let kept = bars("bass jam([1 1 1 3 4 5 7], 0.74, 7, 4, 20)");
    assert!(kept.iter().all(|b| *b == whole[20]), "{kept:?}");
    assert_ne!(bars("bass jam([1 1 1 3 4 5 7], 0.74, 7, 64, 64)"), whole, "the next 64 bars are others");
}

#[test]
fn it_is_the_density_and_the_notes_it_was_given() {
    let mut hits = 0;
    let (mut accents, mut slides) = (0, 0);
    let pcs: std::collections::BTreeSet<u8> = [4, 7, 9, 11, 2].into();
    for seed in 0..40 {
        let b = bars(&format!("bass jam([1 1 1 3 4 5 7], 0.74, {seed}, 1)"));
        for (i, h) in b[0].iter().enumerate() {
            assert!(pcs.contains(&(h.1 % 12)), "{} is not in the pool", h.1);
            if h.3 {
                let next = b[0].get(i + 1).map_or(16 + b[0][0].0, |n| n.0);
                assert_eq!(next, h.0 + 1, "a slide goes into the next step");
            }
            accents += usize::from(h.2);
            slides += usize::from(h.3);
        }
        hits += b[0].len();
    }
    let share = hits as f64 / (40.0 * 16.0);
    assert!((0.70..0.82).contains(&share), "{share}");
    assert!((0.22..0.38).contains(&(accents as f64 / hits as f64)) && (0.10..0.28).contains(&(slides as f64 / hits as f64)), "{accents} {slides} of {hits}");
    assert_eq!(bars("bass jam([1 5], 0, 7, 1)")[0].len(), 1);
    assert_eq!(bars("bass jam([1 5], 1, 7, 1)")[0].len(), 16);
}

#[test]
fn a_knob_can_be_the_seed() {
    let src = |lap: &str| format!("#! beatscript 2\nknob song = 7 in 0..99999\nknob lap = {lap} in 0..9999\ntempo 124\nkey em\ndeck B: bass jam([1 3 5], 0.7, song * 10000 + lap)\n");
    let (a, b) = (ok(&src("0")), ok(&src("1")));
    assert!(a.text.contains("song * 10000 + lap"), "{}", a.text);
    assert_eq!(ok(&a.text).cid, a.cid);
    assert_ne!(a.net_cids(), b.net_cids());
    let written = ok("#! beatscript 2\ntempo 124\nkey em\ndeck B: bass jam([1 3 5], 0.7, 70001)\n");
    assert_eq!(b.net_cids(), written.net_cids());
}

#[test]
fn a_let_or_a_def_may_still_be_called_jam() {
    let a = ok("#! beatscript 2\ntempo 124\nkey em\nlet jam = 1 ~ 3 ~\ndeck B: bass jam\n");
    let b = ok("#! beatscript 2\ntempo 124\nkey em\ndeck B: bass 1 ~ 3 ~\n");
    assert_eq!(a.net_cids(), b.net_cids());
    ok("#! beatscript 2\ntempo 124\nkey em\ndef jam(n) {\n  deck B: bass 1 ~ $n ~\n}\njam(3)\n");
    ok("#! beatscript 2\ntempo 124\nkey em\nsection jam 4 bars {\n  deck B: bass 1 ~ 3 ~\n}\narrange jam\n");
}

#[test]
fn what_is_wrong_is_said() {
    let p = |part: &str| format!("#! beatscript 2\ntempo 124\nkey em\ndeck B: {part}\n");
    assert!(refused(&p("hihat jam([1 3], 0.7)")).contains("a drum part has none"));
    assert!(refused(&p("bass jam([1 3], 1.7)")).contains("0 to 1"));
    assert!(refused(&p("bass jam([1 3], 0.7, 7, 65)")).contains("from 1 to 64"));
    assert!(refused(&p("bass jam([1 3])")).contains("jam()"));
    assert!(refused(&p("bass jam([~ ~], 0.7)")).contains("no notes"));
}

#[test]
fn open_and_crash_are_sounds_of_a_hat() {
    let b = bars("hihat x ~ open ~ crash ~ open ~ kit=drums-606");
    let notes: Vec<u8> = b[0].iter().map(|h| h.1).collect();
    assert_eq!(notes, [42, 49, 57, 49]);
    // the notes a hat part could always write
    assert_eq!(bars("hihat x ~ c#3 ~")[0].iter().map(|h| h.1).collect::<Vec<_>>(), bars("hihat x ~ open ~")[0].iter().map(|h| h.1).collect::<Vec<_>>());
    // a let of that name is still a let, and a tonal part has no such word
    let c = ok("#! beatscript 2\ntempo 124\nkey em\nlet open = x x ~ ~\ndeck A: hihat open\n");
    assert_eq!(c.decks[&Deck::A].parts[0].cycles[0].len(), 2);
    assert!(refused("#! beatscript 2\ntempo 124\nkey em\ndeck B: bass open ~\n").contains("is not a step"));
    // a kit without a crash says so
    let said = |src: &str| check(src).diagnostics.iter().any(|d| d.message.contains("has no crash of its own"));
    assert!(said("#! beatscript 2\ntempo 124\ndeck A: hihat crash ~ kit=drums-808\n"));
    assert!(!said("#! beatscript 2\ntempo 124\ndeck A: kick x ~ kit=drums-606 | hihat crash ~\n"));
    // and so are the acoustic kit's stick and shaker, on any drum part
    let b = bars("snare rim ~ rim! x kit=drums-brushes");
    assert_eq!(b[0].iter().map(|h| h.1).collect::<Vec<_>>(), [37, 37, 38]);
    let words = |kit: &str| check(&format!("#! beatscript 2\ntempo 124\ndeck A: snare rim ~ | clap shaker x {kit}\n")).diagnostics.iter().filter(|d| d.message.contains("of its own")).count();
    assert_eq!((words("kit=drums-brushes"), words("kit=drums-808"), words("")), (0, 2, 2));
}
