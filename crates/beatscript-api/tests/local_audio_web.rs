//! A recording from the listener's own device in the browser (docs/beatscript/audio.md, "In the browser"): what the page is
//! told of a program that names one (`audio_json`), what `check` says of it, and the look a bar ahead (`Run::ahead`) that lets the
//! audio thread start it on the bar line. The page's half is site/web/js/local-audio.js and engine.js.

use beatscript_api::run::{GridIn, Run};
use djengine::json::JsonValue;

const H: &str = "0e5f0000000000000000000000000000000000000000000000000000000000aa";

fn song(tail: &str) -> String {
    format!(
        "#! beatscript 2\nuse restricted\ntempo 120\nlet tape = audio \"sha256:{H}\" bpm 100 key am offset 0.5s\ncue tape.drop at 12.25s\n\
         section one 2 bars {{\n  deck A: tape\n  deck B: kick x ~ x ~\n}}\nsection two 2 bars {{\n  deck B: kick x x x x\n}}\nsection three 2 bars {{\n  deck A: tape @drop\n  deck B: kick x ~ x ~\n}}\narrange one two three\n{tail}"
    )
}

fn json(s: &str) -> JsonValue {
    JsonValue::parse(s).unwrap_or_else(|e| panic!("{s}: {e:?}"))
}

fn messages(text: &str) -> Vec<String> {
    let r = json(&beatscript_api::check_json(text));
    assert_eq!(r.get("ok").and_then(JsonValue::as_bool), Some(true), "{}", r.js_stringified());
    r.get("diagnostics").and_then(JsonValue::as_array).unwrap().iter().filter_map(|d| d.get("message").and_then(JsonValue::as_str)).map(str::to_string).collect()
}

/// The `deck` calls of a list of commands, as `action seconds`.
fn deck_calls(cmds: &JsonValue) -> Vec<String> {
    cmds.as_array()
        .unwrap()
        .iter()
        .filter(|c| c.get("noun").and_then(JsonValue::as_str) == Some("deck"))
        .map(|c| {
            let p = c.get("params").unwrap();
            let s = p.get("seconds").and_then(JsonValue::as_f64).map(|s| format!(" {s}")).unwrap_or_default();
            format!("{}{s}", p.get("action").and_then(JsonValue::as_str).unwrap())
        })
        .collect()
}

fn grid(beat: f64) -> GridIn {
    GridIn { deck: "B".into(), beat, bpm: 120.0, playing: [("A".to_string(), true), ("B".to_string(), true)].into() }
}

#[test]
fn the_page_is_told_the_files_and_their_tempo() {
    let r = json(&beatscript_api::audio_json(&song("")));
    assert_eq!(
        r.js_stringified(),
        json(&format!(r#"{{"ok":true,"tempo":120,"files":[{{"name":"tape","kind":"audio","sha256":"{H}","bpm":100,"key":"am","offset":0.5,"keylock":false,"license":"restricted-private"}}]}}"#)).js_stringified()
    );
    assert_eq!(beatscript_api::audio_json("tempo 120\ndeck A: kick x ~ x ~\n"), r#"{"ok":true,"tempo":120,"files":[]}"#);
    assert_eq!(beatscript_api::audio_json("deck A: kcik x"), r#"{"ok":false,"tempo":null,"files":[]}"#);
}

#[test]
fn check_takes_one_file_at_another_tempo_and_warns_of_what_the_page_does_not_play() {
    assert!(!messages(&song("")).iter().any(|m| m.contains("does not play this")), "{:?}", messages(&song("")));
    let locked = song("").replace("offset 0.5s", "offset 0.5s keylock");
    assert!(messages(&locked).iter().any(|m| m.contains("does not play this") && m.contains("keylock")), "{:?}", messages(&locked));
    let stems = song("").replace("= audio", "= stems");
    assert!(messages(&stems).iter().any(|m| m.contains("does not play this") && m.contains("a set of stems")), "{:?}", messages(&stems));
    // a net's deck still has no `deck tempo` here
    let net = messages("tempo 120\ndeck A: kick x ~ x ~\ndo deck tempo deck=A bpm=130\n");
    assert!(net.iter().any(|m| m.contains("`deck tempo`")), "{net:?}");
}

#[test]
fn it_is_private_and_not_for_the_server() {
    let r = json(&beatscript_api::check_json(&song("")));
    for k in ["uses_assets", "restricted"] {
        assert_eq!(r.get(k).and_then(JsonValue::as_bool), Some(true), "{k}");
    }
}

/// Run the song to its end a quarter beat at a time: what each bar line fired, and what the pass before it looked ahead to.
fn walk(run: &mut Run, beats: f64) -> Vec<(i64, Vec<String>, Vec<String>)> {
    let mut out = Vec::new();
    let mut ahead: JsonValue = JsonValue::Null;
    let mut beat = 0.0;
    while beat < beats {
        let cmds = run.service(Some(&grid(beat)));
        let line = beat % 4.0 == 0.0 && beat > 0.0;
        if line {
            let told = ahead.get("calls").map(deck_calls).unwrap_or_default();
            if let Some(b) = ahead.get("bar").and_then(JsonValue::as_f64) {
                assert_eq!(b, beat / 4.0, "the bar it named");
            }
            out.push(((beat / 4.0) as i64, deck_calls(&cmds), told));
        }
        ahead = run.ahead();
        beat += 0.25;
    }
    out
}

#[test]
fn a_bar_ahead_it_says_what_the_line_will_ask() {
    let mut run = Run::new();
    assert_eq!(run.eval(&song("")).get("ok").and_then(JsonValue::as_bool), Some(true));
    assert_eq!(run.ahead(), JsonValue::Null, "nothing runs");
    let first = run.service(None);
    assert_eq!(deck_calls(&first), ["file", "tempo", "seek 0.5", "play"], "the start is not looked ahead to: it is at once");
    let lines = walk(&mut run, 20.0);
    for (bar, fired, told) in &lines {
        assert_eq!(fired, told, "bar {bar}");
    }
    let at = |b: i64| lines.iter().find(|l| l.0 == b).unwrap().1.clone();
    assert_eq!(at(2), ["pause"]);
    assert_eq!(at(4), ["seek 12.25", "play"]);
}

#[test]
fn round_a_loop_it_says_the_first_bar_again() {
    let mut run = Run::new();
    assert_eq!(run.eval(&song("loop\n")).get("ok").and_then(JsonValue::as_bool), Some(true), "{}", run.eval(&song("loop\n")).js_stringified());
    run.service(None);
    let lines = walk(&mut run, 60.0);
    for (bar, fired, told) in &lines {
        assert_eq!(fired, told, "bar {bar}");
    }
    assert_eq!(lines.iter().filter(|l| l.1.ends_with(&["seek 0.5".into(), "play".into()])).map(|l| l.0).collect::<Vec<_>>(), [6, 12]);
}

/// A net that is the last one playing keeps the clock to its last line, so it is not stopped ahead of it. With a recording in the
/// program the audio thread's clock goes on without it (audio-deck.js), so it is: else its next hit is heard in the recording's section.
#[test]
fn a_net_that_leaves_the_recording_alone_is_stopped_on_its_line() {
    let text = song("").replace("  deck A: tape @drop\n  deck B: kick x ~ x ~\n", "  deck A: tape @drop\n");
    let mut run = Run::new();
    let ev = run.eval(&text);
    assert_eq!(ev.get("ok").and_then(JsonValue::as_bool), Some(true), "{}", ev.js_stringified());
    run.service(None);
    let mut said = Vec::new();
    for k in 0..80 {
        let beat = f64::from(k) / 4.0;
        for c in run.service(Some(&grid(beat))).as_array().unwrap() {
            if matches!(c.get("op").and_then(JsonValue::as_str), Some("stop_next")) {
                said.push(beat);
            }
        }
    }
    assert_eq!(said, [12.0], "asked for in the bar before bar 4");
}
