//! `late=`, `strum=` and `tilt=` on a part (docs/BEATSCRIPT.md, "Playing like a hand"): where each step really falls, how a
//! chord is spread and how its last note compares with its first. They are written on the notes' bindings (`"nudge"`, ms) and on
//! the net (`"ahead"`, ms) only when set, so a program without them compiles to exactly what it did.

use std::collections::BTreeMap;

use djengine::json::JsonValue;
use djlive::ast::Deck;
use djlive::compile::{check, Compiled};

fn compiled(src: &str) -> Compiled {
    let c = check(src);
    assert!(c.ok(), "{src:?}: {:?}", c.diagnostics.iter().map(|d| d.message.clone()).collect::<Vec<_>>());
    c.compiled.unwrap()
}

fn one_error(src: &str) -> String {
    let c = check(src);
    let e: Vec<String> = c.diagnostics.iter().filter(|d| d.is_error()).map(|d| d.message.clone()).collect();
    assert_eq!(e.len(), 1, "{src:?}: {e:?}");
    e[0].clone()
}

fn warnings(src: &str) -> Vec<String> {
    compiled(src).warnings.iter().map(|d| d.message.clone()).collect()
}

/// step -> (note, nudge, velocity), from the lowest note up.
type Played = BTreeMap<usize, Vec<(i64, i64, i64)>>;

/// (A chord is one net a voice: `harmony`, `harmony-b`, ...)
fn of(env: &JsonValue, role: &str) -> Played {
    let mut out = Played::new();
    for (name, net) in env.get("nets").and_then(JsonValue::as_object).unwrap().iter() {
        if name != role && !name.strip_prefix(role).is_some_and(|r| r.starts_with('-')) {
            continue;
        }
        for (id, t) in net.get("transitions").and_then(JsonValue::as_object).unwrap().iter() {
            let Some(m) = t.get("midi") else { continue };
            let int = |k: &str| m.get(k).and_then(JsonValue::as_i64);
            out.entry(id[1..].parse().unwrap()).or_default().push((int("note").unwrap(), int("nudge").unwrap_or(0), int("velocity").unwrap()));
        }
    }
    out.values_mut().for_each(|v| v.sort_unstable());
    out
}

fn played(src: &str, deck: Deck, role: &str) -> Played {
    of(&compiled(src).decks[&deck].envelope(0), role)
}

fn ahead(ir: &djlive::compile::DeckIr) -> i64 {
    ir.envelope(0).get("ahead").and_then(JsonValue::as_i64).unwrap_or(0)
}

const HATS: &str = "deck A: hihat x x x x x x x x x x x x x x x x";

#[test]
fn they_read_and_print_as_written() {
    for t in [
        "deck A: hihat x x x x late=-5..10\n",
        "deck A: hihat x x x x late=8 vel=60..90\n",
        "deck B: harmony chord(am7) ~ ~ ~ late=-20..-4 strum=-9..-3 tilt=-20\n",
        "deck B: harmony chord(am7) ~ ~ ~ strum=3..9 tilt=16\n",
    ] {
        assert_eq!(compiled(t).text, t);
    }
    // they reserve nothing
    assert!(check("let late = [x ~ x ~]\ndeck A: hihat late\n").ok());
    assert!(check("section strum 1 bars {\n  deck A: hihat x\n}\nsection tilt 1 bars {\n  deck A: hihat x\n}\narrange strum tilt\n").ok());
}

#[test]
fn each_step_has_its_own_place_inside_the_range_and_always_the_same_one() {
    let src = format!("{HATS} late=2..12\n");
    let p = played(&src, Deck::A, "hihat");
    let ms: Vec<i64> = p.values().map(|v| v[0].1).collect();
    assert_eq!(ms.len(), 16);
    assert!(ms.iter().all(|m| (2..=12).contains(m)), "{ms:?}");
    assert!(ms.iter().collect::<std::collections::BTreeSet<_>>().len() > 4, "{ms:?}");
    assert_eq!(p, played(&src, Deck::A, "hihat"));
    // another seed is another hand; another velocity is the same hand
    assert_ne!(p, played(&format!("{HATS} late=2..12 seed=9\n"), Deck::A, "hihat"));
    let louder = played(&format!("{HATS} late=2..12 vel=40\n"), Deck::A, "hihat");
    assert_eq!(ms, louder.values().map(|v| v[0].1).collect::<Vec<_>>());
    // the grid is as it was: the same steps, the same velocities
    assert!(p.keys().eq(played(&format!("{HATS}\n"), Deck::A, "hihat").keys()));
    // one number is that number, on every step; 0 is the net without it
    assert!(played(&format!("{HATS} late=8\n"), Deck::A, "hihat").values().all(|v| v[0].1 == 8));
    assert_eq!(compiled(&format!("{HATS} late=0\n")).decks[&Deck::A].net_cid(), compiled(&format!("{HATS}\n")).decks[&Deck::A].net_cid());
}

#[test]
fn the_middle_of_a_range_comes_up_more_than_its_ends() {
    // (bars that are all alike come round as one, so each accents a step of its own)
    let bars: Vec<String> = (0..64).map(|i| format!("[{}]", (0..16).map(|s| if s == i % 16 { "x!" } else { "x" }).collect::<Vec<_>>().join(" "))).collect();
    let p = played(&format!("deck A: hihat <{}> late=0..100\n", bars.join(" ")), Deck::A, "hihat");
    let ms: Vec<i64> = p.values().map(|v| v[0].1).collect();
    assert!(ms.len() >= 256, "{}", ms.len());
    let mean = ms.iter().sum::<i64>() as f64 / ms.len() as f64;
    let inner = ms.iter().filter(|m| (25..=75).contains(*m)).count() as f64 / ms.len() as f64;
    assert!((45.0..=55.0).contains(&mean), "mean {mean}");
    assert!((0.68..=0.82).contains(&inner), "inner half {inner}");
}

#[test]
fn a_chord_moves_as_one_and_strums_from_either_side() {
    let line = |x: &str| format!("deck B: harmony chord(am7) ~ ~ ~ chord(dm7) ~ ~ ~ {x}\n");
    let together = played(&line("late=-9..20"), Deck::B, "harmony");
    assert_eq!(together.len(), 2);
    assert!(together.values().all(|v| v.len() == 4 && v.iter().all(|n| n.1 == v[0].1)), "{together:?}");
    let up = played(&line("strum=6"), Deck::B, "harmony");
    assert!(up.values().all(|v| v.iter().map(|n| n.1).eq([0, 6, 12, 18])), "{up:?}");
    let down = played(&line("strum=-6"), Deck::B, "harmony");
    assert!(down.values().all(|v| v.iter().map(|n| n.1).eq([18, 12, 6, 0])), "{down:?}");
    // a range is one gap a chord, not one a note
    for v in played(&line("strum=3..9"), Deck::B, "harmony").values() {
        let gap = v[1].1 - v[0].1;
        assert!((3..=9).contains(&gap) && v.windows(2).all(|w| w[1].1 - w[0].1 == gap), "{v:?}");
    }
    // the last string struck is the louder one, whichever way the hand goes
    let vels = |x: &str| played(&line(x), Deck::B, "harmony").values().next().unwrap().iter().map(|n| n.2).collect::<Vec<_>>();
    assert_eq!(vels("vel=80 tilt=30"), [80, 88, 96, 104]);
    assert_eq!(vels("vel=80 strum=-5 tilt=30"), [104, 96, 88, 80]);
    assert_eq!(vels("vel=80 tilt=-30"), [80, 72, 64, 56]);
}

#[test]
fn an_early_hand_holds_every_deck_and_section_back_alike() {
    let c = compiled(&format!("{HATS} late=-7..3\ndeck B: bass c2 ~ c2 ~ late=-2..2\n"));
    assert_eq!([ahead(&c.decks[&Deck::A]), ahead(&c.decks[&Deck::B])], [7, 7]);
    let src = format!("section one 1 bars {{\n  {HATS} late=-12..3\n}}\nsection two 1 bars {{\n  {HATS}\n  deck B: bass c2 ~ c2 ~\n}}\narrange one two\n");
    let c = compiled(&src);
    assert!(c.segments.iter().flat_map(|s| s.decks.values()).all(|ir| ahead(ir) == 12));
    // (and two sections played by different hands are no one part: a song is not the same song with one of them changed)
    assert!(c.song_nets().unwrap_err().contains("by hand"));
    // nothing early, nothing held
    let env = compiled(&format!("{HATS} late=0..9\n")).decks[&Deck::A].envelope(0).canonical_js();
    assert!(!env.contains("ahead") && env.contains("nudge"));
}

#[test]
fn the_errors_say_what_they_take() {
    assert!(one_error(&format!("{HATS} late=-80\n")).contains("-50 to 100"));
    assert!(one_error(&format!("{HATS} late=2.5\n")).contains("whole number"));
    assert!(one_error(&format!("{HATS} late=9..2\n")).contains("a range goes up"));
    assert!(one_error(&format!("{HATS} late=lazy\n")).contains("is a number"));
    assert!(one_error(&format!("{HATS} strum=4\n")).contains("notes of a chord"));
    assert!(one_error("deck B: harmony chord(am) ~ strum=70\n").contains("-60 to 60"));
    assert!(one_error("deck B: harmony chord(am) ~ tilt=1..2\n").contains("not a range"));
    assert!(warnings("deck B: bass c2 ~ e2 ~ strum=5\n").iter().any(|w| w.contains("never plays two at once")));
    assert!(warnings("deck B: harmony chord(am) ~ strum=5\n").is_empty());
}
