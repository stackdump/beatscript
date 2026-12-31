//! `knob` and `next` (docs/beatscript/ext-box.md): a program's own knobs, and the program that comes after it.

use djlive::compile::check;
use djlive::knobs::{next_lap, turn};

const BOX: &str = "#! beatscript 2\nknob cutoff = 460 in 90..3400 exp\nknob song = 7 in 0..999999\nknob lap = 0 in 0..9999\ntempo 126 + song % 15\nkey em\ndeck B: bass e2 ~ e2 g2 inst=acid-bass cutoff=cutoff res=83\nsection groove 4 bars { deck A: kick x x x x }\narrange groove\nnext lap=+1\n";

fn compiled(text: &str) -> djlive::compile::Compiled {
    let c = check(text);
    assert!(c.compiled.is_some(), "{:?}\n{text}", c.diagnostics.iter().map(|d| &d.message).collect::<Vec<_>>());
    c.compiled.unwrap()
}

fn refused(text: &str) -> String {
    let c = check(text);
    assert!(c.compiled.is_none(), "it was taken:\n{text}");
    c.diagnostics.iter().filter(|d| d.is_error()).map(|d| d.message.clone()).collect::<Vec<_>>().join(" / ")
}

#[test]
fn the_canonical_text_keeps_the_names_and_reads_back_the_same() {
    let c = compiled(BOX);
    for line in ["knob cutoff = 460 in 90..3400 exp", "tempo 126 + song % 15", "cutoff=cutoff", "next lap=+1"] {
        assert!(c.text.contains(line), "{line}:\n{}", c.text);
    }
    let again = compiled(&c.text);
    assert_eq!((again.text, again.cid), (c.text, c.cid));
    assert_eq!(c.tempo, Some(133.0));
    assert_eq!(c.knobs.len(), 3);
}

#[test]
fn a_knob_plays_what_the_number_plays() {
    let written = BOX.replace("cutoff=cutoff", "cutoff=460").replace("126 + song % 15", "133");
    let (a, b) = (compiled(BOX), compiled(&written));
    let nets = |c: &djlive::compile::Compiled| c.net_cids();
    assert_eq!(nets(&a), nets(&b));
    assert_ne!(a.cid, b.cid);
}

#[test]
fn turning_a_knob_is_changing_the_number_in_the_text() {
    let c = compiled(BOX);
    let turned = turn(&c.text, &[("cutoff", 900.0)]).unwrap();
    assert_eq!(turned, c.text.replace("cutoff = 460", "cutoff = 900"));
    let t = compiled(&turned);
    assert_ne!(t.net_cids(), c.net_cids());
    // held to the range, whole where the knob is whole, and back again is the same program
    assert!(turn(&c.text, &[("cutoff", 9e9)]).unwrap().contains("cutoff = 3400 in"));
    assert!(turn(&c.text, &[("cutoff", 512.4)]).unwrap().contains("cutoff = 512 in"));
    assert_eq!(compiled(&turn(&turned, &[("cutoff", 460.0)]).unwrap()).cid, c.cid);
    assert!(turn(&c.text, &[("res", 3.0)]).is_err());
}

#[test]
fn the_dial_goes_by_ratios_when_it_says_so() {
    let k = &compiled(BOX).knobs[0];
    assert!((k.at(0.5) - (90.0f64 * 3400.0).sqrt().round()).abs() < 1.0);
    assert_eq!((k.at(0.0), k.at(1.0)), (90.0, 3400.0));
    assert!((k.at(k.position()) - k.value).abs() <= 1.0);
}

#[test]
fn next_is_the_same_program_a_step_on() {
    let c = compiled(BOX);
    let one = next_lap(&c.text).unwrap();
    assert_eq!(one, c.text.replace("lap = 0", "lap = 1"));
    assert_eq!(next_lap(&c.text.replace("lap = 0", "lap = 9999")).unwrap(), c.text);
    // a draw: the same from the same number, in the range, and it goes somewhere
    let drawn = c.text.replace("next lap=+1", "next song=~");
    let (a, b) = (next_lap(&drawn).unwrap(), next_lap(&drawn).unwrap());
    assert_eq!(a, b);
    assert_ne!(a, drawn);
    let mut seen = std::collections::BTreeSet::new();
    let mut t = drawn;
    for _ in 0..200 {
        t = next_lap(&t).unwrap();
        seen.insert(compiled(&t).knobs[1].value as i64);
    }
    assert!(seen.len() > 190, "{} songs in 200 laps", seen.len());
}

#[test]
fn what_is_not_a_knob_says_so() {
    let with = |a: &str, b: &str| {
        assert!(BOX.contains(a));
        BOX.replace(a, b)
    };
    assert!(refused(&with("460 in 90..3400", "46 in 90..3400")).contains("outside"));
    assert!(refused(&with("in 90..3400 exp", "in 0..3400 exp")).contains("over 0"));
    assert!(refused(&with("in 0..9999", "in 9999..0")).contains("lower"));
    assert!(refused(&with("knob song", "knob seed")).contains("cannot be a name"));
    assert!(refused(&with("next lap", "next laps")).contains("no knob `laps`"));
    assert!(refused(&with("next lap=+1", "next lap=+0")).contains("nowhere"));
    assert!(refused(&with("next lap=+1", "next lap=+1\nloop")).contains("either"));
    // a place that keeps only a written number, and a `let`, which keeps only the number
    assert!(refused(&with("groove 4 bars", "groove lap bars")).contains("lap"));
    assert!(refused(&with("key em", "let n = song * 2\nkey em")).contains("lost in it"));
}

#[test]
fn a_knob_in_a_guard_and_in_a_def_keeps_its_name() {
    let t = BOX.replace("arrange groove", "deck B: melody e4 ~ ~ ~ when song % 2 == 1\ndef hit(v) { deck A: clap ~ x ~ x gain=lap }\nhit(1)\narrange groove");
    let c = compiled(&t);
    assert!(c.text.contains("when song % 2 == 1") && c.text.contains("gain=lap"), "{}", c.text);
    assert_ne!(compiled(&turn(&c.text, &[("song", 8.0)]).unwrap()).net_cids(), c.net_cids());
}

// ---- while it plays

use djengine::json::JsonValue;
use djlive::env::Env;
use djlive::runtime::{Grid, Live, LiveHost};

#[derive(Default)]
struct Host {
    beat: Option<f64>,
    on: std::collections::BTreeSet<String>,
    loads: Vec<(f64, String, String)>,
    calls: Vec<(f64, String, String)>,
}

impl LiveHost for Host {
    fn grid(&self) -> Option<Grid> {
        self.beat.map(|beat| Grid { deck: "A".into(), beat, bpm: 126.0 })
    }
    fn playing(&self, deck: &str) -> bool {
        self.on.contains(deck)
    }
    fn load_net(&mut self, deck: &str, envelope: &JsonValue) -> Result<(), String> {
        self.loads.push((self.beat.unwrap_or(-1.0), deck.into(), envelope.canonical_js()));
        Ok(())
    }
    fn set_playing(&mut self, deck: &str, on: bool) {
        if on {
            self.on.insert(deck.into());
        } else {
            self.on.remove(deck);
        }
    }
    fn call(&mut self, noun: &str, params: &JsonValue) -> Result<JsonValue, String> {
        self.calls.push((self.beat.unwrap_or(-1.0), noun.into(), params.canonical_js()));
        Ok(JsonValue::Null)
    }
}

/// Runs `text` for `beats`, a pass every sixteenth of a beat, `each` called before every pass.
fn play(text: &str, beats: usize, mut each: impl FnMut(&mut Live, &mut Host, f64)) -> (Live, Host) {
    let (mut live, mut host) = (Live::new(), Host::default());
    assert!(live.eval(text).ok);
    live.service(&mut host);
    for i in 0..beats * 16 {
        let beat = i as f64 / 16.0;
        host.beat = Some(beat);
        each(&mut live, &mut host, beat);
        live.service(&mut host);
    }
    (live, host)
}

#[test]
fn a_turn_is_heard_at_once_and_written_down_on_the_line() {
    let (live, host) = play(BOX, 12, |l, h, beat| {
        if beat == 5.0 {
            assert!(l.turn(h, &[("cutoff", 900.0)], &Env::none()).unwrap().ok);
        }
    });
    let acid: Vec<_> = host.calls.iter().filter(|c| c.1 == "acid").collect();
    assert_eq!(acid.len(), 1, "{acid:?}");
    assert_eq!(acid[0].0, 5.0);
    assert!(acid[0].2.contains("\"cutoff\":900") && acid[0].2.contains("\"part\":\"bass\"") && acid[0].2.contains("\"deck\":\"B\""), "{}", acid[0].2);
    // the net that lands next is the program at 900, and that program is what runs
    let load = host.loads.iter().find(|l| l.0 >= 5.0 && l.1 == "B").expect("the edit loads");
    assert!(load.0 < 8.0 && load.2.contains("\"cutoff\":900"));
    assert!(live.running_text().unwrap().contains("knob cutoff = 900 in"));
}

#[test]
fn turned_back_before_the_line_it_is_the_program_it_was() {
    let (live, host) = play(BOX, 12, |l, h, beat| {
        // (late in the bar: the first turn is still staged when the second comes)
        if beat == 7.25 {
            l.turn(h, &[("cutoff", 900.0)], &Env::none()).unwrap();
        }
        if beat == 7.5 {
            l.turn(h, &[("cutoff", 460.0)], &Env::none()).unwrap();
        }
    });
    let to: Vec<bool> = host.calls.iter().filter(|c| c.1 == "acid").map(|c| c.2.contains("\"cutoff\":460")).collect();
    assert_eq!(to, [false, true]);
    assert_eq!(live.running_cid(), Some(compiled(BOX).cid.as_str()));
}

#[test]
fn the_next_lap_comes_in_on_the_bar_line_and_every_lap_after_it() {
    // four bars a lap
    let mut at = Vec::new();
    let (live, host) = play(BOX, 16 * 3 + 2, |l, _, beat| {
        let t = l.running_text().unwrap_or("").to_string();
        let lap = t.split("knob lap = ").nth(1).and_then(|x| x.split(' ').next()).unwrap_or("?").to_string();
        if at.last().is_none_or(|(_, was)| *was != lap) {
            at.push((beat, lap));
        }
    });
    let laps: Vec<&str> = at.iter().map(|(_, l)| l.as_str()).collect();
    assert_eq!(laps, ["0", "1", "2", "3"], "{at:?}");
    // each goes to the decks in the last bar of the one before, so it lands on the line
    let loads: Vec<f64> = host.loads.iter().filter(|l| l.1 == "B").map(|l| l.0).collect();
    assert_eq!(loads.len(), 4, "{loads:?}");
    for (k, b) in loads.iter().enumerate().skip(1) {
        assert!((*b - (16.0 * k as f64 - 4.0)).abs() < 0.5, "{loads:?}");
    }
    assert!(live.is_running());
}

#[test]
fn a_turn_in_the_last_bar_is_not_lost_and_does_not_step_twice() {
    let (live, _) = play(BOX, 24, |l, h, beat| {
        if beat == 13.0 || beat == 15.5 {
            l.turn(h, &[("cutoff", 700.0 + beat)], &Env::none()).unwrap();
        }
    });
    let t = live.running_text().unwrap();
    assert!(t.contains("knob lap = 1 in") && t.contains("knob cutoff = 716 in"), "{t}");
}

#[test]
fn a_control_line_that_names_a_knob_is_said_again_when_it_moves() {
    let t = BOX.replace("knob song", "knob open = 2000 in 200..9000 exp\nknob song").replace("arrange groove", "master: filter lp open\narrange groove");
    let (_, host) = play(&t, 12, |l, h, beat| {
        if beat == 5.0 {
            l.turn(h, &[("open", 4000.0)], &Env::none()).unwrap();
        }
    });
    // (a filter line is two calls: the effect on, and where it stands)
    let said: Vec<_> = host.calls.iter().filter(|c| c.2.contains("filter.sweep")).map(|c| (c.0, c.2.clone())).collect();
    assert_eq!(said.iter().map(|s| s.0).collect::<Vec<_>>(), [-1.0, 8.0], "{:?}", host.calls);
    assert_ne!(said[0].1, said[1].1);
}

#[test]
fn a_knob_is_compared_as_the_number_it_is() {
    let says = |lap: u32| format!("#! beatscript 2\nknob lap = {lap} in 0..9\ntempo 120\ndeck A: kick x*4 | hihat [~ x]*4 when lap == 0\n");
    let bars = |lap: u32| {
        let c = check(&says(lap));
        assert!(c.compiled.is_some(), "{:?}", c.diagnostics);
        c.compiled.unwrap().decks.values().flat_map(|d| d.parts.iter()).count()
    };
    assert_ne!(bars(0), bars(1), "the line is there on lap 0 and not on lap 1");
}

#[test]
fn a_duck_is_keyed_by_a_kick_placed_later_in_its_section() {
    compiled("#! beatscript 2\ntempo 120\nsection a_lap 8 bars {\n  deck B: bass c2 ~ c2 ~\n  at bar 4 for 4 bars: deck A: kick x*4\n  duck B under A.kick 6db\n}\narrange a_lap\n");
    // another section's kick does not key it
    let says = refused("#! beatscript 2\ntempo 120\nsection a_lap 8 bars {\n  deck B: bass c2 ~ c2 ~\n  duck B under A.kick 6db\n}\nsection b_lap 8 bars {\n  deck A: kick x*4\n}\narrange a_lap b_lap\n");
    assert!(says.contains("nothing to key the duck"), "{says}");
}

/// A level in dB says its unit; after a knob's name it would be part of the name.
#[test]
fn a_knob_moves_a_level_in_db() {
    for line in ["master: low -3.5 + 7 * warm", "master: high 5 - 13 * warm", "master: trim warm", "master: low 0 -> 6 * warm over 4 bars", "deck A: kick x gain=6 * warm"] {
        let c = compiled(&format!("#! beatscript 2\nknob warm = 0.5 in 0..1\ntempo 120\n{line}\n"));
        assert!(c.text.contains("* warm") || c.text.contains("trim warm\n"), "{}", c.text);
        assert_eq!(compiled(&c.text).text, c.text);
    }
}
