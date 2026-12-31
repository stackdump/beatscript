//! `comp(changes, rhythm)`, `fit(tune, changes)` and `pick(n, ...)` (comp.rs): a rhythm over a row of chords, a tune over it, and a
//! knob that chooses.

use djlive::ast::Deck;
use djlive::check;
use djlive::comp::{holds, voicing};
use djlive::music::Chord;

fn said(src: &str) -> Vec<String> {
    check(src).diagnostics.iter().map(|d| format!("{} {}", d.message, d.help.clone().unwrap_or_default())).collect()
}

/// (step over the whole cycle, notes) of the first part of deck B.
fn steps(src: &str) -> Vec<(usize, Vec<u8>)> {
    let c = check(src);
    assert!(c.ok(), "{src}: {:?}", said(src));
    let mut out: Vec<(usize, Vec<u8>)> = Vec::new();
    for (bar, hits) in c.compiled.unwrap().decks[&Deck::B].parts[0].cycles.iter().enumerate() {
        for h in hits {
            let at = bar * 16 + usize::from(h.step);
            match out.last_mut() {
                Some((t, n)) if *t == at => n.push(h.note),
                _ => out.push((at, vec![h.note])),
            }
        }
    }
    for s in &mut out {
        s.1.sort_unstable();
    }
    out
}

fn same(a: &str, b: &str) {
    assert_eq!(steps(a), steps(b), "{a}\n{b}");
}

#[test]
fn a_rhythm_plays_the_chord_that_sounds() {
    // a rest goes on with the chord before, over the bar line and round the end of the row
    same("deck B: harmony comp(<am9 ~ d13 ~>, [x ~ ~ x])\n", "deck B: harmony <[chord(am9) ~ ~ chord(am9)] [chord(am9) ~ ~ chord(am9)] [chord(d13) ~ ~ chord(d13)] [chord(d13) ~ ~ chord(d13)]>\n");
    same("deck B: harmony comp(<~ am7>, x)\n", "deck B: harmony <chord(am7) [chord(am7)]>\n");
    same("deck B: harmony comp([am7 ~ d7 g7], [x x x x x x x x])\n", "deck B: harmony [chord(am7)*4 chord(d7)*2 chord(g7)*2]\n".replace("chord(am7)*4 chord(d7)*2 chord(g7)*2", "chord(am7) chord(am7) chord(am7) chord(am7) chord(d7) chord(d7) chord(g7) chord(g7)").as_str());
    // two lengths: three chords under a rhythm of two bars come round in six
    assert_eq!(steps("deck B: bass comp(<c f g>, <x [x x]>)\n").len(), 9);
    // numerals, read in the key, in the octave the symbols are in
    same("key am\ndeck B: harmony comp(<i V7>, [x x])\n", "key am\ndeck B: harmony comp(<am e7>, [x x])\n");
}

#[test]
fn a_push_takes_the_next_chord_early_and_the_last_one_the_first() {
    let src = |push: &str| format!("deck B: bass comp(<c f>, [x ~ ~ ~ ~ ~ x x]{push})\n");
    let notes = |push: &str| steps(&src(push)).into_iter().map(|s| s.1[0]).collect::<Vec<_>>();
    assert_eq!(notes(""), [36, 36, 36, 41, 41, 41]);
    assert_eq!(notes(", push=2"), [36, 36, 41, 41, 41, 36]);
    assert_eq!(notes(", push=4"), [36, 41, 41, 41, 36, 36]);
    // where the chord changes inside a bar too
    assert_eq!(steps("deck B: bass comp([c f], [x x x x x x x x], push=2)\n").into_iter().map(|s| s.1[0]).collect::<Vec<_>>(), [36, 36, 36, 41, 41, 41, 41, 36]);
}

#[test]
fn a_number_is_a_tone_of_the_chord_and_low_is_the_lowest_root() {
    same("deck B: bass comp(<am9 dm7b5>, deg(1 3 5 5,))\n", "deck B: bass <[a2 c3 e3 e2] [d2 f2 g#2 g#1]>\n");
    same("deck B: bass comp(<c d a>, [1 5], low=e1)\n", "deck B: bass <[c2 g1] [d2 a1] [a1 e1]>\n");
    same("deck B: melody comp(<c9sus4 cmaj9>, [3 7 9])\n", "deck B: melody <[f4 a#4 d5] [e4 b4 d5]>\n");
    // and the lowest note: a tone goes under its root when there is room
    same("deck B: bass comp(<a c g>, [1 5], low=e2)\n", "deck B: bass <[a2 e2] [c3 g2] [g2 d3]>\n");
    // a chord that comes in on a hit is heard by its root, an anticipation too
    same("deck B: bass comp([c g], [1 5 5 1], land=root)\n", "deck B: bass [c2 g2 g2 g2]\n");
    same("deck B: bass comp([c g], [1 ~ ~ 5 5 ~ ~ 5], push=2, land=root)\n", "deck B: bass [c2 ~ ~ g2 g2 ~ ~ c2]\n");
    // an arp steps up the chord, a hit a note
    same("deck B: arp comp(am7, [x x ~ x x x])\n", "deck B: arp [a4 c5 ~ e5 g5 a4]\n");
}

#[test]
fn moving_the_row_moves_the_chords_and_not_the_register() {
    same("deck B: harmony comp(transpose(<c69 a7b9>, 5), [x x])\n", "deck B: harmony comp(<f69 d7b9>, [x x])\n");
    same("deck B: bass comp(octave(c, 1), [1 5])\n", "deck B: bass [c3 g3]\n");
    same("deck B: bass comp(c, transpose([1 x 5], 2))\n", "deck B: bass [d2 d2 a2]\n");
}

#[test]
fn three_voices_say_the_chord() {
    let v = |c: &str, n: usize| voicing(&Chord::parse(c).unwrap().intervals, n);
    assert_eq!(v("c69", 3), [4, 9, 14]);
    assert_eq!(v("cm11", 3), [3, 10, 17]);
    assert_eq!(v("c13", 3), [4, 10, 21]);
    assert_eq!(v("cmaj9#11", 3), [4, 11, 18]);
    assert_eq!(v("c7b9", 3), [4, 10, 13]);
    assert_eq!(v("cdim7", 3), [3, 6, 9]);
    assert_eq!(v("c13", 2), [4, 10]);
    assert_eq!(v("c", 3), [0, 4, 7]);
    assert_eq!(v("c", 1), [4]);
    // led, they stay in the middle of the octave and never rub, over a long row
    let row = "<cmaj9 [bm7b5 e7b9] am69 [dm9 g13] fmaj9#11 [fmmaj9 a#9] [em11 a7b13] [d9sus4 g7b9]>";
    for (at, notes) in steps(&format!("deck B: harmony comp({row}, [x x x x], voices=3) voice-lead\n")) {
        assert_eq!(notes.len(), 3, "{at}");
        assert!(notes.windows(2).all(|w| w[1] - w[0] > 1), "{at}: {notes:?}");
        assert!(notes[0] >= 48 && notes[2] <= 74, "{at}: {notes:?}");
    }
}

#[test]
fn a_tune_is_fitted_to_its_chords() {
    let hold = |c: &str| (0..12).filter(|k| holds(&Chord::parse(c).unwrap(), *k)).collect::<Vec<_>>();
    assert_eq!(hold("cmaj9"), [2, 4, 7, 9, 11]);
    assert_eq!(hold("cm7"), [0, 2, 3, 5, 7, 10]);
    assert_eq!(hold("cm9"), [0, 2, 5, 7, 10]);
    assert_eq!(hold("c7"), [0, 2, 4, 7, 9, 10]);
    assert_eq!(hold("c7b9"), [0, 1, 4, 7, 10]);
    assert_eq!(hold("cm7b5"), [0, 3, 5, 6, 10]);
    assert_eq!(hold("cdim7"), [0, 3, 6, 9]);
    // a long c over cmaj7 rubs with its b: it goes to the b; a short one passes
    same("deck B: melody fit([c5 ~ ~ ~], cmaj7)\n", "deck B: melody [b4 ~ ~ ~]\n");
    same("deck B: melody fit([c5 d5 ~ ~ ~ ~ ~ ~], cmaj7)\n", "deck B: melody [c5 d5 ~ ~ ~ ~ ~ ~]\n");
    // unless it is outside the chord's scale
    same("deck B: melody fit([e5 d5 ~ ~ ~ ~ ~ ~], cm7)\n", "deck B: melody [d#5 d5 ~ ~ ~ ~ ~ ~]\n");
    // it answers to every chord it sounds over
    assert_eq!(steps("deck B: melody fit([g4 ~], <c7>)\n"), [(0, vec![67])]);
    let both = i32::from(steps("deck B: melody fit([e4 ~], [c7 f7])\n")[0].1[0]);
    assert!(holds(&Chord::parse("c7").unwrap(), both) && holds(&Chord::parse("f7").unwrap(), both - 5), "{both}");
    // marks and accents stay on the notes
    let c = check("deck B: melody fit([c5! ~ e5^ ~], <cmaj7 fmaj7>)\n").compiled.unwrap();
    let bar = &c.decks[&Deck::B].parts[0].cycles[0];
    assert!(bar[0].vel > bar[1].vel && bar[1].slide);
}

#[test]
fn a_row_is_as_rich_as_a_number_says() {
    for (n, row) in [("0", "c6 dm7 g7 e7 am6"), ("0.3", "cmaj7 dm9 g9 e7b9 am7"), ("0.5", "cmaj9 dm9 g13 e7b9 am9"), ("1", "cmaj9#11 dm11 g13 e7b13 ammaj9")] {
        same(&format!("deck B: harmony comp(rich(<c dm7 g7 e7b9 am>, {n}), [x x])\n"), &format!("deck B: harmony comp(<{row}>, [x x])\n"));
    }
    // a chord with no ladder stays, a moved row stays moved
    same("deck B: harmony comp(transpose(rich(<cdim7 f>, 1), 2), x)\n", "deck B: harmony comp(<ddim7 gmaj9#11>, x)\n");
    for (src, want) in [("deck B: bass rich(<c f>, 0.5)\n", "a row of chords, and here"), ("deck B: harmony comp(rich(c, 2), x)\n", "0 to 1")] {
        assert!(said(src).iter().any(|m| m.contains(want)), "{src}: {:?}", said(src));
    }
    // every step of every ladder is a chord there is
    for (q, steps) in djlive::comp::LADDERS {
        assert!(Chord::parse(&format!("c{q}")).is_some());
        assert!(steps[0].0 == 0.0 && steps.windows(2).all(|w| w[0].0 < w[1].0) && steps.iter().all(|s| Chord::parse(&format!("c{}", s.1)).is_some()), "{q}");
    }
}

#[test]
fn a_number_picks_a_pattern_or_a_chord_and_a_knob_is_a_number() {
    for (n, want) in [("0", "[x ~]"), ("0.9", "[x ~]"), ("1", "[x x]"), ("2", "[x x x x]"), ("7", "[x x x x]")] {
        same(&format!("deck B: bass pick({n}, [x ~], [x x], [x x x x])\n"), &format!("deck B: bass {want}\n"));
    }
    let box_of = |spice: &str| format!("knob spice = {spice} in 0..1\ndeck B: harmony comp(<pick(spice * 3, c6, cmaj7, cmaj9) g7>, [x x])\n");
    for (v, chord) in [("0", "c6"), ("0.34", "cmaj7"), ("1", "cmaj9")] {
        same(&box_of(v), &format!("deck B: harmony comp(<{chord} g7>, [x x])\n"));
    }
    // only the pattern it plays counts for how long the part is
    assert_eq!(check("deck B: bass pick(0, <c2 d2>, <c2 d2 e2>)\n").compiled.unwrap().decks[&Deck::B].period, 2);
    same("deck B: bass rotate(comp(c, [1 ~ 5 ~]), 1)\n", "deck B: bass [~ c2 ~ g2]\n");
}

#[test]
fn the_text_is_a_fixed_point_with_chords_spelled_one_way() {
    let c = check("deck B: harmony comp(<Bb13 Ebmaj9#11 bb7>, [x ~ x], push=2, voices=3)\n");
    assert!(c.ok(), "{:?}", c.diagnostics);
    let text = c.compiled.unwrap().text;
    assert_eq!(text, "deck B: harmony comp([<a#13 d#maj9#11 a#7>], [x ~ x], push=2, voices=3)\n".replace("[<", "<").replace(">]", ">"));
    assert_eq!(check(&text).compiled.unwrap().text, text);
}

#[test]
fn the_names_are_free_and_what_is_wrong_is_said() {
    let src = "let comp = c2 e2\nlet pick = g2 ~\nsection fit 1 bars {\n  deck B: bass comp | melody pick\n}\narrange fit\n";
    assert!(check(src).ok(), "{:?}", said(src));
    for (src, want) in [
        ("deck A: kick comp(am7, [x x])\n", "a drum part has none"),
        ("deck B: harmony comp(am7)\n", "comp() takes 2"),
        ("deck B: harmony comp([x x], [x x])\n", "a row of chords is chords and rests"),
        ("deck B: harmony comp([1 4], [x x])\n", "a row of chords is chords and rests"),
        ("deck B: harmony comp(am7, [c4 x])\n", "not a step of a comp()'s rhythm"),
        ("deck B: harmony comp(chord(am7), [x x])\n", "makes notes"),
        ("deck B: harmony comp(am7, [x x], push=9)\n", "0 to 8"),
        ("deck B: harmony comp(am7, [x x], voices=0)\n", "1 to 6"),
        ("deck B: harmony comp(am7, [x x], low=3)\n", "low= is a note"),
        ("deck B: harmony comp(am7, [x x], swing=1)\n", "is not a setting of comp()"),
        ("deck B: harmony comp([~ ~], [x x])\n", "there is no chord here"),
        ("deck B: bass pick(1)\n", "at least one pattern"),
        ("deck B: harmony comp(am15, [x x])\n", "is not a chord"),
    ] {
        let s = said(src);
        assert!(!check(src).ok() && s.iter().any(|m| m.contains(want)), "{src}: {s:?}");
    }
}
