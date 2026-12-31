//! The master bus's EQ (docs/BEATSCRIPT.md "The master bus"): `master: low +3db`, `mid`, `high`, -9 dB to +9 dB, the listener's EQ
//! written down. Each compiles to a `mixer` call with a `master_*` param; each ramps, swings and holds as `trim` does. On a deck the
//! same words are still its strip's knobs, 0 to 1.

use djengine::json::JsonValue;
use djlive::compile::{Compiled, Effect};

fn ok(src: &str) -> Compiled {
    let c = djlive::check(src);
    c.compiled.unwrap_or_else(|| panic!("{src}\n{}", djlive::diag::render_all(&c.diagnostics, src)))
}

const HEAD: &str = "#! beatscript 2\ntempo 124\ndeck A: kick x ~ x ~\n";

fn with(lines: &str) -> Compiled {
    ok(&format!("{HEAD}{lines}"))
}

fn sent(c: &Compiled, i: usize) -> String {
    match &c.controls[i].effect {
        Effect::Calls(cs) if cs.len() == 1 => format!("{} {}", cs[0].noun, cs[0].params.canonical_js()),
        other => panic!("not one call: {other:?}"),
    }
}

#[test]
fn each_band_is_a_mixer_call_in_db() {
    let c = with("master: low +3db\nmaster: mid -2.5\nmaster: high 9db\nmaster: low 0\ndeck A: low 0.3\n");
    let want = [r#"mixer {"master_low":3}"#, r#"mixer {"master_mid":-2.5}"#, r#"mixer {"master_high":9}"#, r#"mixer {"master_low":0}"#, r#"mixer {"deck":"A","low":0.3}"#];
    for (i, w) in want.iter().enumerate() {
        assert_eq!(sent(&c, i), *w);
    }
}

#[test]
fn one_spelling_and_the_deck_keeps_its_own() {
    let c = with("master: low +3db\nmaster: mid -2.50\nmaster: high 0 -> +6db over 4 bars\nat bar 8 for 2 bars: master: low -9\ndeck A: low 0.3\n");
    for line in ["master: low 3db\n", "master: mid -2.5db\n", "master: high 0db -> 6db over 4 bars\n", "at bar 8 for 2 bars: master: low -9db\n", "deck A: low 0.3\n"] {
        assert!(c.text.contains(line), "{line:?} in\n{}", c.text);
    }
    let again = ok(&c.text);
    assert_eq!((again.cid, &again.text), (c.cid.clone(), &c.text));
    assert_eq!(with("master: low +3db\n").cid, with("master: low 3\n").cid);
    // a deck's band never took a unit, and does not now
    assert!(djlive::check(&format!("{HEAD}deck A: low 0.5db\n")).compiled.is_none());
}

#[test]
fn a_band_ramps_swings_and_goes_back_flat() {
    let c = with("master: low -9db -> 9db over 8 bars\nmaster: mid 0db -> 3db over 4 bars exp\nmaster: high lfo sine 2 bars center=1 depth=4\nat bar 2 for 2 bars: master: low 6db\nfor 4 bars: master: high -3db\n");
    for (i, want) in [(0, ("master_low", -9.0, 9.0)), (1, ("master_mid", 0.0, 3.0))] {
        let Effect::Ramp(r) = &c.controls[i].effect else { panic!("a ramp") };
        assert_eq!((r.noun.as_str(), r.field.as_str(), r.from, r.to), ("mixer", want.0, want.1, want.2));
    }
    let Effect::Lfo(l) = &c.controls[2].effect else { panic!("an lfo") };
    assert_eq!((l.field.as_str(), l.center, l.depth), ("master_high", 1.0, 4.0));
    assert_eq!(c.controls[3].undo[0].params.get("master_low"), Some(&JsonValue::Number(0.0)));
    assert_eq!(c.controls[4].undo[0].params.get("master_high"), Some(&JsonValue::Number(0.0)));
    assert_eq!(ok(&c.text).cid, c.cid);
}

#[test]
fn a_section_sets_its_own_and_a_def_may_hold_one() {
    let src = "#! beatscript 2\ntempo 124\nmaster: low 2db\ndef lift(n) { master: high $n }\nsection verse 4 bars {\n  deck A: kick x ~ x ~\n  master: low -3db\n}\nsection drop 4 bars {\n  deck A: kick x x x x\n  lift(4)\n}\narrange verse drop\n";
    let c = ok(src);
    let all: Vec<String> = (0..c.controls.len()).map(|i| sent(&c, i)).collect();
    for w in [r#"mixer {"master_low":2}"#, r#"mixer {"master_low":-3}"#, r#"mixer {"master_high":4}"#] {
        assert!(all.iter().any(|x| x == w), "{w} in {all:?}");
    }
    assert_eq!(ok(&c.text).cid, c.cid);
}

#[test]
fn a_wrong_line_says_what_is_right() {
    let has = |line: &str, want: &[&str]| {
        let e: Vec<String> = djlive::check(&format!("{HEAD}{line}\n")).diagnostics.iter().filter(|d| d.is_error()).map(|d| format!("{} | {}", d.message, d.help.clone().unwrap_or_default())).collect();
        assert!(e.iter().any(|m| want.iter().all(|w| m.contains(w))), "{line}: {e:?}");
    };
    has("master: low 9.5db", &["-9 dB to +9 dB", "the nearest is 9db"]);
    has("master: high -12", &["-9 dB to +9 dB", "the nearest is -9db"]);
    has("master: mid 0 -> 10 over 4 bars", &["-9 dB to +9 dB"]);
    has("master: low knob(1)", &["a number of dB"]);
    has("low 3", &["deck A: low 0.5", "master: low +3db"]);
    has("control: low 3", &["master: low +3db"]);
    has("deck A: low 3", &["0 to 1"]);
    // an lfo that swings past the range is held at it, with a word
    assert!(djlive::check(&format!("{HEAD}master: low lfo sine 1 bar center=6 depth=6\n")).diagnostics.iter().any(|d| d.message.contains("held at the edge")));
}

/// A program without the words is the program it was.
#[test]
fn no_cid_moves() {
    assert_eq!(ok("#! beatscript 2\ntempo 120\nkey am\ndeck A: kick x ~ x ~ | hihat x*8\ndeck B: bass a1 ~ a1 ~\n").cid, "z4EBG9jC3TopjRhnmfKNqweSd8u5BqgnrTkph6uyDCJG6fF45Nm");
}
