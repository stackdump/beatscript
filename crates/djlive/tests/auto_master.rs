//! The auto master in the language and the runtime (docs/beatscript/auto-master.md): which programs get it, what a player is
//! told and when, and that no program's text or CID moves.

use djengine::json::JsonValue;
use djlive::compile::{check, AutoMaster, Compiled};
use djlive::runtime::{Grid, Live, LiveHost};

const HEAD: &str = "#! beatscript 2\ntempo 120\nkey am\n";
const BODY: &str = "deck A: kick x ~ x ~ | hihat x*8\ndeck B: bass a1 ~ a1 ~\n";

fn compiled(lines: &str) -> Compiled {
    let text = format!("{HEAD}{lines}{BODY}");
    let c = check(&text);
    c.compiled.unwrap_or_else(|| panic!("{text}\n{:?}", c.diagnostics))
}

fn on(word: &str, written: bool) -> AutoMaster {
    AutoMaster::On { word: word.into(), written }
}

#[test]
fn a_program_without_a_master_of_its_own_gets_it() {
    // the performance on the master is not a master
    for lines in ["", "master: level 0.8\n", "master: drive 0.4\n", "master: reverb 0.2\n", "master: filter lp 800\n", "at bar 2: master: level 0.5\n"] {
        assert_eq!(compiled(lines).auto_master(), on("on", false), "{lines}");
    }
}

#[test]
fn a_program_with_its_own_master_keeps_it() {
    for lines in [
        "master: trim -2db\n",
        "master: comp 0.4\n",
        "master: loudness -12lufs\n",
        "master: limit -2dbtp\n",
        "master: tape 0.2\n",
        "master: tilt dark\n",
        "master: noise 0.1\n",
        "at bar 4: master: comp 0.4\n",
        "master: trim -6 -> 0 over 4 bars\n",
    ] {
        assert_eq!(compiled(lines).auto_master(), AutoMaster::Own, "{lines}");
    }
}

#[test]
fn the_line_decides_over_everything_else() {
    assert_eq!(compiled("master: auto off\n").auto_master(), AutoMaster::Off);
    assert_eq!(compiled("master: auto\n").auto_master(), on("on", true));
    assert_eq!(compiled("master: auto acid\n").auto_master(), on("acid", true));
    assert_eq!(compiled("master: limit -2dbtp\nmaster: auto techno\n").auto_master(), on("techno", true));
}

#[test]
fn the_line_is_checked() {
    let bad = |l: &str| check(&format!("{HEAD}{l}{BODY}")).diagnostics.into_iter().filter(|d| d.is_error()).map(|d| format!("{} {}", d.message, d.help.unwrap_or_default())).collect::<Vec<_>>().join("; ");
    assert!(bad("master: auto tecno\n").contains("techno"), "{}", bad("master: auto tecno\n"));
    assert!(bad("deck A: auto off\n").contains("master"), "{}", bad("deck A: auto off\n"));
}

/// The sound changes; what a program is does not.
#[test]
fn no_program_changes_its_text_or_cid() {
    // (pinned before the auto master was)
    let c = compiled("");
    assert_eq!(c.cid, "z4EBG9jC3TopjRhnmfKNqweSd8u5BqgnrTkph6uyDCJG6fF45Nm");
    assert_ne!(c.cid, compiled("master: auto off\n").cid, "a line is part of the program");
    // `master: auto` has one spelling
    assert_eq!(compiled("master: auto\n").cid, compiled("master: auto on\n").cid);
}

#[derive(Default)]
struct Fake {
    beat: f64,
    playing: bool,
    calls: Vec<(f64, String)>,
}

impl LiveHost for Fake {
    fn grid(&self) -> Option<Grid> {
        self.playing.then(|| Grid { deck: "A".into(), beat: self.beat, bpm: 120.0 })
    }
    fn playing(&self, _: &str) -> bool {
        self.playing
    }
    fn load_net(&mut self, _: &str, _: &JsonValue) -> Result<(), String> {
        Ok(())
    }
    fn set_playing(&mut self, _: &str, on: bool) {
        self.playing = on;
    }
    fn set_sound(&mut self, _: &str, _: &str, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn call(&mut self, noun: &str, params: &JsonValue) -> Result<JsonValue, String> {
        if noun == "mixer" {
            self.calls.push((self.beat, params.canonical_js()));
        }
        Ok(JsonValue::Null)
    }
}

fn run(live: &mut Live, h: &mut Fake, beats: f64) {
    let end = h.beat + beats;
    while h.beat < end {
        live.service(h);
        h.beat += 0.25;
    }
}

#[test]
fn a_player_is_told_as_a_program_starts_and_as_it_stops() {
    let text = |l: &str| format!("{HEAD}{l}{BODY}");
    let start = |w: &str| format!(r#"{{"master_auto":"{w}","master_auto_restart":true}}"#);
    let (mut live, mut h) = (Live::new(), Fake::default());
    assert!(live.eval(&text("master: level 0.9\n")).ok);
    run(&mut live, &mut h, 8.0);
    assert_eq!(h.calls[0], (0.0, start("on")), "before the program's own lines");
    // an edit that leaves the master alone says nothing; one that changes it does not start the rider again
    h.calls.clear();
    assert!(live.eval(&text("master: level 0.9\ndeck A: level 0.7\n")).ok);
    run(&mut live, &mut h, 8.0);
    assert!(!h.calls.iter().any(|c| c.1.contains("master_auto")), "{:?}", h.calls);
    assert!(live.eval(&text("master: level 0.9\nmaster: auto acid\n")).ok);
    run(&mut live, &mut h, 8.0);
    let auto: Vec<_> = h.calls.iter().filter(|c| c.1.contains("master_auto")).collect();
    assert!(!auto.is_empty() && auto.iter().all(|c| c.1 == r#"{"master_auto":"acid"}"#), "{auto:?}");
    // stopped: whatever plays next is not mastered
    h.calls.clear();
    live.stop_with(&mut h);
    assert_eq!(h.calls.iter().map(|c| c.1.clone()).collect::<Vec<_>>(), vec![start("off")]);
}

#[test]
fn a_program_that_starts_says_off_when_it_has_its_own_master() {
    // (the track before it may have had the auto master)
    let (mut live, mut h) = (Live::new(), Fake::default());
    assert!(live.eval(&format!("{HEAD}master: comp 0.4\n{BODY}")).ok);
    run(&mut live, &mut h, 1.0);
    assert!(h.calls[0].1.contains(r#""master_auto":"off""#), "{:?}", h.calls);
}
