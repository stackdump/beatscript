//! `trim` (docs/BEATSCRIPT.md "Control"): a deck strip's trim, a clean gain before its fader, written in dB (`deck A: trim -3db`)
//! and ramped and held like `level`. It compiles to the mixer's `gain` knob (0 to 1, 0.5 = unity), which every player turns into
//! `2^((knob - 0.5) * 2)`: the browser, the offline render, the Android app and the booth. It is a free name everywhere else,
//! the master has none, and a line that is wrong says its range and the nearest value.

use djengine::json::JsonValue;
use djlive::compile::{trim_knob, Call, Compiled, Effect};

fn ok(src: &str) -> Compiled {
    let c = djlive::check(src);
    c.compiled.unwrap_or_else(|| panic!("{src}\n{}", djlive::diag::render_all(&c.diagnostics, src)))
}

fn errors(src: &str) -> Vec<String> {
    djlive::check(src).diagnostics.iter().filter(|d| d.is_error()).map(|d| format!("{} | {}", d.message, d.help.clone().unwrap_or_default())).collect()
}

fn calls(c: &Compiled, i: usize) -> Vec<Call> {
    match &c.controls[i].effect {
        Effect::Calls(cs) => cs.clone(),
        other => panic!("not plain calls: {other:?}"),
    }
}

fn num(v: &JsonValue, k: &str) -> Option<f64> {
    v.get(k).and_then(JsonValue::as_f64)
}

/// The gain the engine makes of a knob (djrust `trim_for_gain`), in dB.
fn knob_db(k: f64) -> f64 {
    20.0 * 2f64.powf((k - 0.5) * 2.0).log10()
}

#[test]
fn a_trim_is_the_mixers_gain_knob_in_db() {
    let c = ok("tempo 128\ndeck A: kick x ~ ~ ~\ndeck A: trim -3db\ndeck B: trim 2.5db\ndeck A: trim 0db\n");
    let a = calls(&c, 0);
    assert_eq!((a.len(), a[0].noun.as_str(), a[0].params.get("deck").and_then(JsonValue::as_str)), (1, "mixer", Some("A")));
    let k = num(&a[0].params, "gain").unwrap();
    assert!((knob_db(k) + 3.0).abs() < 0.001, "{k} is {} dB", knob_db(k));
    assert!((knob_db(num(&calls(&c, 1)[0].params, "gain").unwrap()) - 2.5).abs() < 0.001);
    assert_eq!(num(&calls(&c, 2)[0].params, "gain"), Some(0.5));
    // the knob's ends are an octave of gain either way
    assert!(trim_knob(-6.0) > 0.0 && trim_knob(6.0) < 1.0);
}

#[test]
fn a_trim_says_its_unit_in_the_canonical_text_and_may_leave_it_out() {
    let c = ok("tempo 128\ndeck A: kick x ~ ~ ~\ndeck A: trim -3\ndeck B: trim -6db -> 1.5db over 4 bars\n");
    assert!(c.text.contains("deck A: trim -3db\n"), "{}", c.text);
    assert!(c.text.contains("deck B: trim -6db -> 1.5db over 4 bars\n"), "{}", c.text);
    let again = ok(&c.text);
    assert_eq!(again.cid, c.cid, "the canonical text is a fixed point");
}

#[test]
fn a_trim_ramps_in_db_and_a_held_one_goes_back_to_unity() {
    let c = ok("tempo 128\ndeck A: kick x ~ ~ ~\ndeck B: trim -6db -> 6db over 8 bars\nat bar 2 for 2 bars: deck A: trim -4db\n");
    let Effect::Ramp(r) = &c.controls[0].effect else { panic!("a ramp") };
    assert_eq!((r.noun.as_str(), r.field.as_str()), ("mixer", "gain"));
    assert!((knob_db(r.from) + 6.0).abs() < 0.001 && (knob_db(r.to) - 6.0).abs() < 0.001, "{} {}", r.from, r.to);
    let undo = &c.controls[1].undo;
    assert_eq!(undo.len(), 1, "{undo:?}");
    assert_eq!((undo[0].noun.as_str(), num(&undo[0].params, "gain")), ("mixer", Some(0.5)));
}

#[test]
fn a_wrong_trim_says_its_range_and_whose_it_is() {
    let e = errors("tempo 128\ndeck A: kick x ~ ~ ~\ndeck A: trim 9db\n");
    assert!(e.iter().any(|m| m.contains("-6 dB to +6 dB") && m.contains("6db")), "{e:?}");
    // the master has a trim of its own since the master bus: -12 dB to +12 dB
    ok("tempo 128\ndeck A: kick x ~ ~ ~\nmaster: trim 2db\n");
    let e = errors("tempo 128\ndeck A: kick x ~ ~ ~\nmaster: trim 20db\n");
    assert!(e.iter().any(|m| m.contains("-12 dB to +12 dB") && m.contains("12db")), "{e:?}");
}

#[test]
fn trim_is_a_free_name_elsewhere() {
    // a let (a part's pattern) and a section may still be called trim
    ok("tempo 128\nlet trim = x ~ ~ ~\ndeck A: kick trim\n");
    ok("tempo 128\nsection trim 4 bars {\n  deck A: kick x ~ ~ ~\n}\narrange trim\n");
}
