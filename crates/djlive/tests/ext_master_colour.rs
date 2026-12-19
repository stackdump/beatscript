//! The master bus's colour (docs/BEATSCRIPT.md "Colour: a standing mix character"): `master: tape 0.3` (or `off`),
//! `master: tone -0.4` (or `dark`, `bright`, `flat`), `master: noise 0.2` (or `off`). Each compiles to a `mixer` call with
//! a `master_*` param, which every player sends as the engine's `master_bus` live op (djrust `fx::bus_color`), as the
//! master bus's other lines are. Each ramps and holds; a section's own line overrides the program's for that section;
//! the words are free names everywhere but on a `master:` line, and a program with none of them keeps its CID.

use djengine::json::JsonValue;
use djlive::compile::{Call, Compiled, Effect, Timing};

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
    let c = ok(&format!(
        "{HEAD}master: tape 0.3\nmaster: tape off\nmaster: tone -0.4\nmaster: tone dark\nmaster: tone bright\nmaster: tone flat\nmaster: noise 0.2\nmaster: noise off\n"
    ));
    let want: [(&str, f64); 8] = [
        ("master_tape", 0.3),
        ("master_tape", 0.0),
        ("master_tone", -0.4),
        ("master_tone", -0.5),
        ("master_tone", 0.5),
        ("master_tone", 0.0),
        ("master_noise", 0.2),
        ("master_noise", 0.0),
    ];
    for (i, (k, v)) in want.iter().enumerate() {
        let cs = calls(&c, i);
        assert_eq!(cs.len(), 1);
        assert_eq!(cs[0].noun, "mixer");
        assert_eq!(cs[0].params.get(k), Some(&JsonValue::Number(*v)), "line {i}: {}", cs[0].text());
    }
}

#[test]
fn a_whole_character_with_the_reverb_and_the_compressor() {
    // the "smear" of a cover: reverb (the decks' strip reverb), glue (the bus compressor), tape, tone, noise
    let c = ok(&format!("{HEAD}master: reverb 0.3\nmaster: comp 0.5\nmaster: tape 0.25\nmaster: tone dark\nmaster: noise 0.3\n"));
    assert_eq!(c.controls.len(), 5);
    let again = ok(&c.text);
    assert_eq!(again.cid, c.cid);
    for line in ["master: tape 0.25\n", "master: tone dark\n", "master: noise 0.3\n"] {
        assert!(c.text.contains(line), "{line:?} in\n{}", c.text);
    }
}

#[test]
fn the_canonical_text_is_a_fixed_point() {
    let c = ok(&format!("{HEAD}master: tone -0.25\nmaster: tape 30%\nmaster: noise 0.10\n"));
    for line in ["master: tone -0.25\n", "master: tape 0.3\n", "master: noise 0.1\n"] {
        assert!(c.text.contains(line), "{line:?} in\n{}", c.text);
    }
    assert_eq!(ok(&c.text).cid, c.cid);
}

#[test]
fn every_knob_ramps() {
    let c = ok(&format!("{HEAD}master: tape 0 -> 0.6 over 8 bars\nmaster: tone -1 -> 0.5 over 4 bars exp\nmaster: noise 0.1 -> 0.4 over 16 bars\n"));
    let Effect::Ramp(r) = &c.controls[0].effect else { panic!("a ramp") };
    assert_eq!((r.noun.as_str(), r.field.as_str(), r.from, r.to), ("mixer", "master_tape", 0.0, 0.6));
    match &c.controls[1].effect {
        Effect::Ramp(r) => assert_eq!((r.field.as_str(), r.from, r.to), ("master_tone", -1.0, 0.5)),
        other => panic!("a ramp: {other:?}"),
    }
    let Effect::Ramp(r) = &c.controls[2].effect else { panic!("a ramp") };
    assert_eq!((r.field.as_str(), r.from, r.to), ("master_noise", 0.1, 0.4));
}

#[test]
fn a_held_line_goes_back_to_no_colour() {
    let c = ok(&format!("{HEAD}at bar 2 for 2 bars: master: tape 0.8\nat bar 4 for 1 bar: master: tone dark\nat bar 6 for 1 bar: master: noise 0.5\n"));
    let back = |i: usize| c.controls[i].undo[0].params.clone();
    assert_eq!(back(0).get("master_tape"), Some(&JsonValue::Number(0.0)));
    assert_eq!(back(1).get("master_tone"), Some(&JsonValue::Number(0.0)));
    assert_eq!(back(2).get("master_noise"), Some(&JsonValue::Number(0.0)));
}

/// Where a once-only line lands: a program's own line (no time word) at the start, a section's at its bar.
fn bar(t: &Timing) -> u32 {
    match t {
        Timing::Now => 0,
        Timing::At(b) => *b,
        other => panic!("not a once-only line: {other:?}"),
    }
}

#[test]
fn a_section_overrides_the_program_for_itself() {
    // the program's character at the start; a drier, brighter verse; a wetter, darker drop
    let src = "#! beatscript 2\ntempo 124\nmaster: tape 0.3\nmaster: tone -0.2\nsection verse 4 bars {\n  deck A: kick x ~ x ~\n  master: tone 0.1\n  master: reverb 0.1\n}\nsection drop 4 bars {\n  deck A: kick x x x x\n  master: tone -0.6\n  master: reverb 0.4\n}\narrange verse drop verse\n";
    let c = ok(src);
    // every tone line lands where it says: the program's at bar 0, each section's at its first bar, every time it plays
    let tones: Vec<(u32, f64)> = c
        .controls
        .iter()
        .filter_map(|ctl| match &ctl.effect {
            Effect::Calls(cs) => cs.iter().find_map(|k| k.params.get("master_tone").and_then(JsonValue::as_f64)).map(|v| (bar(&ctl.timing), v)),
            _ => None,
        })
        .collect();
    assert!(tones.contains(&(0, -0.2)), "{tones:?}");
    assert!(tones.contains(&(0, 0.1)), "{tones:?}");
    assert!(tones.contains(&(4, -0.6)), "{tones:?}");
    assert!(tones.contains(&(8, 0.1)), "{tones:?}");
}

#[test]
fn a_wrong_line_says_what_is_right() {
    let has = |src: &str, want: &[&str]| {
        let e = errors(&format!("{HEAD}{src}\n"));
        assert!(e.iter().any(|m| want.iter().all(|w| m.contains(w))), "{src}: {e:?}");
    };
    has("deck A: tape 0.5", &["colour", "master: tape 0.3"]);
    has("deck B: tone dark", &["colour"]);
    has("master: tape 1.5", &["0 to 1"]);
    has("master: noise -0.1", &["0 to 1"]);
    has("master: tone 2", &["-1 (dark) to 1 (bright)"]);
    has("master: tone -1.5 -> 0 over 4 bars", &["-1 (dark) to 1 (bright)"]);
    has("control: tape 0.3", &["master: tape 0.3"]);
}

#[test]
fn the_words_are_free_names_elsewhere() {
    ok("#! beatscript 2\ntempo 124\nlet tape = x ~ ~ ~\nlet noise = ~ x ~ x\ndeck A: kick tape | hihat noise\n");
    ok("#! beatscript 2\ntempo 124\nsection tone 4 bars {\n  deck A: kick x ~ ~ ~\n}\nsection noise 4 bars {\n  deck A: kick x ~ x ~\n}\narrange tone noise\n");
}

#[test]
fn a_program_with_no_colour_line_keeps_its_cid() {
    // the text and CID of a program written before the colour lines: the grammar grew, this program did not
    let src = "#! beatscript 2\ntempo 124\ndeck A: kick x ~ x ~ | hihat ~ x ~ x\nmaster: reverb 0.2\nmaster: comp 0.5\n";
    let c = ok(src);
    assert_eq!(c.cid, ok(&c.text).cid);
    assert_eq!(c.cid, PINNED_CID, "the CID of a program with no colour line moved");
}

/// `a_program_with_no_colour_line_keeps_its_cid`'s program, its CID on main before the colour lines (beatscript 65cca0a).
const PINNED_CID: &str = "z4EBG9j2RqPCMXr5JmeCiq5BU3h2gwo9VRo9d5x1YFqt994BA28";
