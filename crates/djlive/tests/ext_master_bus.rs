//! The master bus (docs/BEATSCRIPT.md "The master bus"): `master: trim +2db`, `master: comp 0.5` (or `on` / `off`),
//! `master: loudness -14lufs` (or `off`), `master: limit -1dbtp` (or `off`). Each compiles to a `mixer` call with a
//! `master_*` param, which every player turns into the engine's `master_bus` live op (djrust `host::deck::master_bus`): the
//! browser, the offline render, the booth's render. The trim and the compressor ramp; every one of them holds (`for N bars`)
//! and is put back at the bus's resting value. The words are free names everywhere else, and a program with no master line
//! keeps its CID.

use djengine::json::JsonValue;
use djlive::compile::{Call, Compiled, Effect};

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

const HEAD: &str = "#! beatscript 2\ntempo 124\ndeck A: kick x ~ x ~\n";

#[test]
fn each_line_is_a_mixer_call_with_its_master_param() {
    let c = ok(&format!("{HEAD}master: trim +2db\nmaster: comp 0.6\nmaster: comp on\nmaster: comp off\nmaster: loudness -14lufs\nmaster: loudness off\nmaster: limit -1.5dbtp\nmaster: limit off\n"));
    let want: [(&str, JsonValue); 8] = [
        ("master_trim", JsonValue::Number(2.0)),
        ("master_comp", JsonValue::Number(0.6)),
        ("master_comp", JsonValue::Number(0.5)),
        ("master_comp", JsonValue::Number(0.0)),
        ("master_loudness", JsonValue::Number(-14.0)),
        ("master_loudness", JsonValue::str("off")),
        ("master_limit", JsonValue::Number(-1.5)),
        ("master_limit", JsonValue::str("off")),
    ];
    for (i, (k, v)) in want.iter().enumerate() {
        let cs = calls(&c, i);
        assert_eq!(cs.len(), 1);
        assert_eq!(cs[0].noun, "mixer");
        assert_eq!(cs[0].params.get(k), Some(v), "line {i}: {}", cs[0].text());
    }
}

#[test]
fn the_canonical_text_says_the_units_and_is_a_fixed_point() {
    let c = ok(&format!("{HEAD}master: trim 2\nmaster: loudness -14\nmaster: limit -1\nmaster: comp 0.5\n"));
    for line in ["master: trim 2db\n", "master: loudness -14lufs\n", "master: limit -1dbtp\n", "master: comp 0.5\n"] {
        assert!(c.text.contains(line), "{line:?} in\n{}", c.text);
    }
    let again = ok(&c.text);
    assert_eq!(again.cid, c.cid);
}

#[test]
fn the_trim_and_the_compressor_ramp() {
    let c = ok(&format!("{HEAD}master: trim -3db -> +2db over 8 bars\nmaster: comp 0 -> 1 over 4 bars exp\n"));
    let Effect::Ramp(r) = &c.controls[0].effect else { panic!("a ramp") };
    assert_eq!((r.noun.as_str(), r.field.as_str(), r.from, r.to), ("mixer", "master_trim", -3.0, 2.0));
    let Effect::Ramp(r) = &c.controls[1].effect else { panic!("a ramp") };
    assert_eq!((r.field.as_str(), r.from, r.to), ("master_comp", 0.0, 1.0));
}

#[test]
fn a_held_line_goes_back_to_the_bus_at_rest() {
    let c = ok(&format!("{HEAD}at bar 2 for 2 bars: master: comp 0.8\nat bar 4 for 1 bar: master: loudness -12lufs\nat bar 6 for 1 bar: master: limit -3dbtp\nat bar 8 for 1 bar: master: trim -4db\n"));
    let back = |i: usize| c.controls[i].undo[0].params.clone();
    assert_eq!(back(0).get("master_comp"), Some(&JsonValue::Number(0.0)));
    assert_eq!(back(1).get("master_loudness"), Some(&JsonValue::str("off")));
    assert_eq!(back(2).get("master_limit"), Some(&JsonValue::Number(-1.0)));
    assert_eq!(back(3).get("master_trim"), Some(&JsonValue::Number(0.0)));
}

#[test]
fn a_wrong_line_says_what_is_right() {
    let has = |src: &str, want: &[&str]| {
        let e = errors(&format!("{HEAD}{src}\n"));
        assert!(e.iter().any(|m| want.iter().all(|w| m.contains(w))), "{src}: {e:?}");
    };
    has("deck A: comp 0.5", &["master bus"]);
    has("master: trim 13db", &["-12 dB to +12 dB"]);
    has("master: comp 1.5", &["0 to 1"]);
    has("master: loudness -40lufs", &["-30lufs to -6lufs"]);
    has("master: limit 2dbtp", &["-12dbtp to 0dbtp"]);
    has("master: limit -1 -> -3 over 4 bars", &["set, not moved"]);
    has("master: loudness on", &["target", "-14lufs"]);
    has("control: comp 0.5", &["master: comp 0.5"]);
}

#[test]
fn the_words_are_free_names_elsewhere() {
    ok("#! beatscript 2\ntempo 124\nlet limit = x ~ ~ ~\ndeck A: kick limit\n");
    ok("#! beatscript 2\ntempo 124\nsection comp 4 bars {\n  deck A: kick x ~ ~ ~\n}\nsection loudness 4 bars {\n  deck A: kick x ~ x ~\n}\narrange comp loudness\n");
}

#[test]
fn a_program_with_no_master_line_keeps_its_cid() {
    // pinned before the master bus: the grammar grew, the text of this program did not
    let c = ok("#! beatscript 2\ntempo 124\ndeck A: kick x ~ x ~ | hihat ~ x ~ x\nmaster: level 0.9\ndeck A: trim -2db\n");
    let again = ok(&c.text);
    assert_eq!(c.cid, again.cid);
    assert!(!c.text.contains("lufs") && !c.text.contains("dbtp"));
}
