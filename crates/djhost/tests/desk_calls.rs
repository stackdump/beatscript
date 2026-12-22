//! The booth's desk calls away from the booth (docs/beatscript/desk-calls.md): a trick is played by the render on the grid it asks
//! for, and a program that plays a split track the host does not have plays its own parts and says which stems are missing. The
//! programs here are CC0, written for these tests.

use djengine::json::JsonValue;
use djengine::session::arrangement::Arrangement;
use djhost::beatscript_render::{arrangement, arrangement_report, render, Render};
use djhost::desk_calls::{is_desk_call, missing_reels, play, trick_params};
use djlive::compile::Compiled;

const SR: f64 = 24_000.0;
/// One bar at 120 BPM.
const BAR: usize = 48_000;

/// A reel on deck A (no part of the program's own) under a bass line on deck B.
const REEL: &str = "#! beatscript 2\ntempo 120\nkey am\nsection one 4 bars {\n  deck B: bass a1 ~ e2 ~ | hihat ~ x ~ x\n  at bar 0: control: do deck pitch_range deck=A value=0.5\n  at bar 0: control: do key lock deck=A on=true\n  at bar 0: control: do key tempo deck=A bpm=120\n  at bar 0: control: do deck seek deck=A seconds=2\n  at bar 0: control: do deck play deck=A\n  at bar 1: control: do deck stem_level deck=A stem=vocals value=0\n  at bar 2: control: do deck stem_level deck=A stem=drums value=0.5\n  at bar 2: control: do deck seek deck=A seconds=6\n}\narrange one\nend after one\n";

fn compile(src: &str) -> Compiled {
    let c = djlive::check(src);
    c.compiled.unwrap_or_else(|| panic!("{src}\n{}", djlive::diag::render_all(&c.diagnostics, src)))
}

fn heard(src: &str) -> Render {
    render(&compile(src), SR, true).expect("it renders")
}

fn bed(line: &str) -> String {
    format!("#! beatscript 2\ntempo 120\nkey am\nsection one 4 bars {{\n  deck B: bass a1 a1 e2 g2\n  {line}\n}}\narrange one\nend after one\n")
}

fn rms(x: &[f32]) -> f64 {
    (x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt()
}

/// The difference between two renders in each bar.
fn by_bar(a: &Render, b: &Render) -> Vec<f64> {
    let d: Vec<f32> = a.audio.left.iter().zip(&b.audio.left).map(|(x, y)| x - y).collect();
    d.chunks(BAR).map(rms).collect()
}

fn json(s: &str) -> JsonValue {
    JsonValue::parse(s).unwrap()
}

#[test]
fn a_trick_is_in_the_render_on_the_bar_its_quant_says() {
    let plain = heard(&bed(""));
    let now = heard(&bed("at bar 1: control: do trick on kind=riser deck=B bars=2 amount=0.6 quant=now"));
    let d = by_bar(&now, &plain);
    assert!(d[0] < 1e-6 && d[1] > 1e-4 && d[2] > d[1], "now: from bar 1, rising: {d:?}");
    assert!(now.refused.is_empty() && now.beside.is_empty() && now.missing.is_empty(), "{:?} {:?}", now.refused, now.beside);
    // the riser's own grid is the bar, and the line is made on the bar line: the next one
    let own = by_bar(&heard(&bed("at bar 1: control: do trick on kind=riser deck=B bars=2 amount=0.6")), &plain);
    assert!(own[0] < 1e-6 && own[1] < 1e-6 && own[2] > 1e-4, "its own grid: from bar 2: {own:?}");
    // let go where the line says
    let held = by_bar(&heard(&bed("at bar 1 for 1 bars: trick on kind=stutter deck=B div=8 quant=now")), &plain);
    assert!(held[0] < 1e-6 && held[1] > 1e-3 && held[3] < held[1] / 10.0, "a hold is let go: {held:?}");
}

#[test]
fn every_trick_the_engine_has_changes_the_render() {
    let plain = heard(&bed(""));
    for k in ["stutter", "delay", "wash", "verb_freeze", "tape_stop", "spin_back", "half_time", "double_time", "filter", "riser", "pump"] {
        let amount = if k == "filter" { " amount=-0.9" } else { "" };
        let r = heard(&bed(&format!("at bar 1 for 2 bars: trick on kind={k} deck=B{amount} quant=now")));
        assert!(r.refused.is_empty(), "{k}: {:?}", r.refused);
        let d = by_bar(&r, &plain);
        assert!(d[0] < 1e-6 && d[1..].iter().any(|x| *x > 1e-4), "{k} is heard, from bar 1: {d:?}");
    }
}

#[test]
fn a_program_with_no_desk_call_is_the_arrangement_it_was() {
    // the events of a plain program and of one with a duck and a mix: no trick but the duck's pump
    let c = compile("tempo 124\nsection one 4 bars {\n  deck A: kick x ~ x ~\n  deck B: bass c2\n  duck B under A.kick 6db\n  at bar 1: deck A: level 0.5\n}\narrange one\n");
    let (j, _) = arrangement(&c);
    let (a, bad) = Arrangement::from_json(&j).unwrap();
    assert_eq!(bad, 0);
    let tricks: Vec<String> = a.events.iter().filter(|e| e.op.op() == "trick").map(|e| e.op.json().canonical_js()).collect();
    // (its `trick off` is on the song's last bar line, where the render ends)
    assert_eq!(tricks, [r#"{"action":"on","amount":0.499,"deck":"B","div":16,"kind":"pump","op":"trick","source":"A"}"#]);
}

#[test]
fn a_missing_reel_is_named_and_the_programs_own_parts_play_as_without_it() {
    let c = compile(REEL);
    let m = missing_reels(&c);
    assert_eq!(m.len(), 1, "{m:?}");
    assert_eq!((m[0].deck.as_str(), m[0].stems.as_slice()), ("A", ["drums", "vocals"].as_slice()));
    let said = m[0].notice("this phone");
    assert!(said.contains("deck A") && said.contains("drums, bass, other, vocals") && said.contains("not on this phone") && said.contains("sets drums, vocals"), "{said}");
    let r = heard(REEL);
    assert_eq!(r.missing, m);
    assert!(r.refused.is_empty(), "{:?}", r.refused);
    assert!(r.beside.is_empty(), "the reel's lines are the notice's: {:?}", r.beside);
    // the same sound as the program without its reel lines
    let own: String = REEL.lines().filter(|l| !l.contains("control:")).map(|l| format!("{l}\n")).collect();
    let o = heard(&own);
    assert!(rms(&o.audio.left) > 1e-3);
    assert_eq!(r.audio.left, o.audio.left);
    assert_eq!(r.audio.right, o.audio.right);
    // the report still names each line for a caller that lists them
    assert_eq!(arrangement_report(&c).2.kinds().get("deck seek"), Some(&2));
}

#[test]
fn a_deck_with_parts_or_a_load_of_its_own_waits_for_no_reel() {
    let own = bed("at bar 1: control: do deck seek deck=B seconds=1");
    assert!(missing_reels(&compile(&own)).is_empty());
    let r = heard(&own);
    assert_eq!(r.beside.len(), 1, "it is still said that the line is not heard: {:?}", r.beside);
    let loads = bed("at bar 0: control: do deck load deck=A spec=\"techno:42\"\n  at bar 1: control: do deck seek deck=A seconds=1");
    assert!(missing_reels(&compile(&loads)).is_empty());
}

#[test]
fn a_desk_call_on_a_live_engine_is_done_or_says_why_nothing_is_heard() {
    use djhost::deck::offline::{arrangement_conductor, stand_on_start, ArrangeRenderOptions};
    let (j, _) = arrangement(&compile(REEL));
    let (arr, _) = Arrangement::from_json(&j).unwrap();
    let mut cond = arrangement_conductor(&arr, &ArrangeRenderOptions { sample_rate: SR, ..Default::default() });
    let _ = stand_on_start(&mut cond, &arr, None, None);
    cond.pump();
    let e = cond.engine_mut();
    // deck A holds nothing, deck B the program's net
    for (noun, p) in [("deck", r#"{"action":"seek","deck":"A","seconds":4}"#), ("deck", r#"{"action":"stem_level","deck":"a","stem":"vocals","value":0}"#), ("key", r#"{"action":"tempo","deck":"A","bpm":140}"#)] {
        assert!(is_desk_call(noun, &json(p)));
        let said = play(e, noun, &json(p)).unwrap().unwrap_or_else(|| panic!("{noun} {p} says nothing"));
        assert!(said.contains("deck A has no audio"), "{said}");
    }
    assert_eq!(play(e, "key", &json(r#"{"action":"lock","deck":"A","on":true}"#)), Ok(None));
    assert_eq!(play(e, "key", &json(r#"{"action":"lock","deck":"B","on":true}"#)), Ok(None));
    assert_eq!(play(e, "deck", &json(r#"{"action":"pitch_range","deck":"B","value":0.5}"#)), Ok(None));
    assert_eq!(e.deck("B").unwrap().pitch_range, 0.5);
    assert_eq!(play(e, "deck", &json(r#"{"action":"pitch","deck":"B","value":-0.5}"#)), Ok(None));
    assert_eq!(e.deck("B").unwrap().pitch, -0.5);
    assert!(play(e, "deck", &json(r#"{"action":"seek","deck":"B","seconds":4}"#)).unwrap().unwrap().contains("own parts"));
    assert_eq!(play(e, "trick", &json(r#"{"action":"on","deck":"B","kind":"riser","bars":4,"quant":"now"}"#)), Ok(None));
    assert!(e.trick_on("B", djengine::fx::tricks::TrickKind::Riser));
    // a wrong call is an error, as on the booth
    for (noun, p) in [
        ("deck", r#"{"action":"seek","deck":"A"}"#),
        ("deck", r#"{"action":"seek","deck":"Z","seconds":1}"#),
        ("deck", r#"{"action":"stem_level","deck":"A","stem":"tuba","value":1}"#),
        ("key", r#"{"action":"tempo","deck":"A","bpm":4}"#),
        ("trick", r#"{"action":"on","deck":"B","kind":"nosuch"}"#),
    ] {
        assert!(play(e, noun, &json(p)).is_err(), "{noun} {p}");
    }
}

#[test]
fn a_call_that_is_no_trick_of_the_engines_is_not_read_as_one() {
    assert!(trick_params(&json(r#"{"action":"on","kind":"td3_slide","deck":"A"}"#)).is_none(), "the hardware's");
    assert!(trick_params(&json(r#"{"action":"status"}"#)).is_none());
    assert!(trick_params(&json(r#"{"action":"on","deck":"A"}"#)).is_none());
    assert_eq!(trick_params(&json(r#"{"action":"on","kind":"stutter","deck":"b","quant":"now"}"#)).unwrap().canonical_js(), r#"{"action":"on","deck":"B","kind":"stutter","quant":"now"}"#);
}
