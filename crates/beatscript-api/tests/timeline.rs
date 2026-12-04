//! The `timeline` report of `check` (djlive timeline.rs): lanes, blocks and chips with the spans of the text that makes them.
//! The worked example is docs/TIMELINE.md's `acid-chant`, which uses all three extensions.

use beatscript_api::check_report;
use djengine::json::JsonValue;

const ACID: &str = include_str!("timeline/acid-chant.bs");

fn arr<'a>(v: &'a JsonValue, k: &str) -> &'a [JsonValue] {
    v.get(k).and_then(JsonValue::as_array).unwrap_or_else(|| panic!("{k} missing in {}", v.js_stringified()))
}
fn s<'a>(v: &'a JsonValue, k: &str) -> &'a str {
    v.get(k).and_then(JsonValue::as_str).unwrap_or_else(|| panic!("{k} missing in {}", v.js_stringified()))
}
fn n(v: &JsonValue, k: &str) -> i64 {
    v.get(k).and_then(JsonValue::as_i64).unwrap_or_else(|| panic!("{k} missing in {}", v.js_stringified()))
}

fn report() -> JsonValue {
    let r = check_report(ACID);
    assert_eq!(r.get("ok").and_then(JsonValue::as_bool), Some(true), "{}", r.get("diagnostics").unwrap().js_stringified());
    r
}

#[test]
fn the_worked_example_checks_and_is_32_bars() {
    let r = report();
    assert_eq!(n(&r, "song_bars"), 32);
}

#[test]
fn lanes_are_decks_roles_and_the_audio_row() {
    let r = report();
    let t = r.get("timeline").unwrap();
    let lanes: Vec<(String, String)> = arr(t, "lanes").iter().map(|l| (s(l, "id").to_string(), s(l, "kind").to_string())).collect();
    for want in [("B.bass", "part"), ("A.hihat", "part"), ("A.kick", "part"), ("A.snare", "part"), ("row.vox_a", "audio")] {
        assert!(lanes.iter().any(|(i, k)| i == want.0 && k == want.1), "{want:?} in {lanes:?}");
    }
    let audio = arr(t, "lanes").iter().find(|l| s(l, "id") == "row.vox_a").unwrap();
    assert_eq!(s(audio, "route"), "vocoder");
    let bass = arr(t, "lanes").iter().find(|l| s(l, "id") == "B.bass").unwrap();
    assert_eq!(s(bass, "inst"), "acid");
}

#[test]
fn a_placed_part_is_one_block_with_the_span_it_was_written() {
    let r = report();
    let t = r.get("timeline").unwrap();
    // the hats of the intro: bars 6 to 8 of the song
    let hats: Vec<&JsonValue> = arr(t, "blocks").iter().filter(|b| s(b, "lane") == "A.hihat" && s(b, "section") == "intro").collect();
    assert_eq!(hats.len(), 1, "{}", t.js_stringified());
    assert_eq!((n(hats[0], "start"), n(hats[0], "bars")), (6, 2));
    // the two bass halves of the drop are two blocks, side by side
    let bass: Vec<&JsonValue> = arr(t, "blocks").iter().filter(|b| s(b, "lane") == "B.bass" && s(b, "section") == "drop").collect();
    assert_eq!(bass.len(), 2);
    assert_eq!((n(bass[0], "start"), n(bass[0], "bars")), (16, 8));
    assert_eq!((n(bass[1], "start"), n(bass[1], "bars")), (24, 8));
    // an unplaced part fills its section, in one block
    let kick: Vec<&JsonValue> = arr(t, "blocks").iter().filter(|b| s(b, "lane") == "A.kick" && s(b, "section") == "drop").collect();
    assert_eq!(kick.len(), 1);
    assert_eq!((n(kick[0], "start"), n(kick[0], "bars")), (16, 16));
}

#[test]
fn every_block_points_at_the_text_that_makes_it() {
    let r = report();
    let t = r.get("timeline").unwrap();
    let lines: Vec<&str> = ACID.lines().collect();
    for b in arr(t, "blocks") {
        let (line, col, el, ec) = (n(b, "line") as usize, n(b, "col") as usize, n(b, "end_line") as usize, n(b, "end_col") as usize);
        assert!(line >= 1 && line <= lines.len() && el == line, "{}", b.js_stringified());
        let got: String = lines[line - 1].chars().skip(col - 1).take(ec - col).collect();
        let span = b.get("span").unwrap();
        let by_span = &ACID[n(span, "start") as usize..n(span, "end") as usize];
        assert_eq!(got, by_span, "{}", b.js_stringified());
        assert_eq!(by_span, b.get("text").or_else(|| b.get("let")).and_then(JsonValue::as_str).unwrap(), "{}", b.js_stringified());
        assert!(span.get("start16").is_some());
    }
}

#[test]
fn an_audio_block_names_its_sample_and_crop() {
    let r = report();
    let t = r.get("timeline").unwrap();
    let a: Vec<&JsonValue> = arr(t, "blocks").iter().filter(|b| s(b, "lane") == "row.vox_a").collect();
    assert_eq!(a.len(), 2);
    assert_eq!((n(a[0], "start"), n(a[0], "bars")), (8, 8));
    assert_eq!((n(a[1], "start"), n(a[1], "bars")), (16, 16));
    assert_eq!(s(a[0], "sample"), "vox_a");
    let crop: Vec<i64> = arr(a[1], "crop").iter().map(|x| x.as_i64().unwrap()).collect();
    assert_eq!(crop, vec![96, 128]);
}

#[test]
fn control_lines_are_chips() {
    let r = report();
    let t = r.get("timeline").unwrap();
    let chips = arr(t, "chips");
    let ramp = chips.iter().find(|c| s(c, "text").contains("filter lp")).expect("the filter ramp");
    assert_eq!(s(ramp, "lane"), "ctl.master");
    assert_eq!(n(ramp, "start"), 0);
    let mute = chips.iter().find(|c| s(c, "text").contains("mute kick")).expect("the mute");
    assert_eq!((n(mute, "start"), n(mute, "bars")), (28, 2));
}

#[test]
fn a_program_with_no_extension_still_has_a_timeline() {
    let r = check_report("#! beatscript 2\ntempo 120\nkey am\nsection intro 4 bars {\n  deck A: kick x ~ x ~\n}\narrange intro\n");
    let t = r.get("timeline").unwrap();
    assert_eq!(arr(t, "blocks").len(), 1);
    assert!(arr(t, "chips").is_empty());
}

#[test]
fn an_arrange_play_of_a_cut_section_reports_all_its_bars() {
    let text = "#! beatscript 2\ntempo 124\nkey am\nlet h = ~ x ~ x ~ x ~ x\nlet k = x ~ ~ ~ x ~ ~ ~\nsection groove 8 bars {\n  deck A: kick k\n  at bar 4 for 2 bars: deck A: hihat h\n}\narrange {\n  groove\n  ~ h rot 1\n  groove\n}\n";
    let r = check_report(text);
    assert_eq!(r.get("ok").and_then(JsonValue::as_bool), Some(true), "{}", r.get("diagnostics").unwrap().js_stringified());
    let plays = arr(r.get("arrange").unwrap(), "plays");
    assert_eq!(plays.len(), 2, "{}", r.get("arrange").unwrap().js_stringified());
    assert_eq!((n(&plays[0], "start_bar"), n(&plays[0], "bars")), (0, 8));
    assert_eq!((n(&plays[1], "start_bar"), n(&plays[1], "bars")), (8, 8));
    assert_eq!(n(&r, "song_bars"), 16);
}
