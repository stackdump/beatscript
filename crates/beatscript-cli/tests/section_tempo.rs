//! A section's tempo, and a tempo ramp, in `beatscript render` (and `check`'s seconds).
//!
//! The render-tempo regression (2026-12-20): the CLI clocked the whole render at the program's first tempo. A
//! section's `tempo 60` did slow the engine (its nets carry the tempo), but every beat the CLI placed in time (the
//! render's length, `--from-bar`, the section loads, the control lines) was turned into frames at the first tempo.
//! So after a slower section the next one loaded early and the song was cut at `bars × 240 / first tempo` seconds:
//! 4 bars at 120 + 4 at 60 + 4 at 120 (32 s) rendered as 24 s, its second section cut to 2 of its 4 bars and its
//! third loading at 16 s. These tests read the onsets back out of the audio (as section_grid.rs does).

#![allow(dead_code)]

#[path = "../src/render.rs"]
mod render;

use std::time::Instant;

use render::{Events, Format, Options};

const SR: u32 = 48_000;
const TOL_MS: f64 = 5.0;

/// 4 bars at 120, 4 at 60, 4 at 120: 8 + 16 + 8 = 32 s.
const STEPS: &str = "#! beatscript 2\ntempo 120\nsection one 4 bars {\n  deck A: kick x ~ x ~ kit=drums\n}\nsection two 4 bars {\n  tempo 60\n  deck A: kick x ~ ~ ~ kit=drums\n}\nsection three 4 bars {\n  tempo 120\n  deck A: kick x x x x kit=drums\n}\narrange one two three\nend after three\n";

fn compiled(text: &str) -> djlive::compile::Compiled {
    render::check_text(text).unwrap_or_else(|e| panic!("{}: {}", e.code, e.message))
}

/// The render's mono samples (f32) at [`SR`], and its summary.
fn render(text: &str) -> (Vec<f32>, render::Summary) {
    let o = Options { sr: SR, format: Format::F32le, ..Options::default() };
    let mut pcm: Vec<u8> = Vec::new();
    let mut err: Vec<u8> = Vec::new();
    let s = {
        let mut ev = Events::new(&mut err);
        render::render_to(text, &o, &mut pcm, &mut ev, Instant::now()).unwrap_or_else(|e| panic!("render failed: {} {}", e.code, e.message))
    };
    let x = pcm
        .chunks_exact(8)
        .map(|f| {
            let l = f32::from_le_bytes([f[0], f[1], f[2], f[3]]);
            let r = f32::from_le_bytes([f[4], f[5], f[6], f[7]]);
            0.5 * (l + r)
        })
        .collect();
    (x, s)
}

/// Onsets, in seconds: the first sample over a tenth of the peak after at least 60 ms under it.
fn onsets(x: &[f32]) -> Vec<f64> {
    let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(peak > 0.0, "the render is silent");
    let thr = 0.1 * peak;
    let gap = (0.06 * f64::from(SR)) as usize;
    let mut out = Vec::new();
    let mut last: Option<usize> = None;
    for (i, v) in x.iter().enumerate() {
        if v.abs() > thr {
            if last.map_or(true, |l| i - l > gap) {
                out.push(i as f64 / f64::from(SR));
            }
            last = Some(i);
        }
    }
    out
}

/// The onsets against the times they should be at: every one within the tolerance, and as many.
fn assert_onsets(got: &[f64], want: &[f64]) {
    let off: Vec<String> = got.iter().zip(want).filter(|(g, w)| ((*g - *w) * 1000.0).abs() > TOL_MS).map(|(g, w)| format!("{g:.4} (want {w:.4})")).collect();
    assert!(got.len() == want.len() && off.is_empty(), "{} onsets, want {}; off the grid: {off:?}\ngot  {got:.3?}\nwant {want:.3?}", got.len(), want.len());
}

/// A section's tempo is a step on the render's clock: 32 s, and each section's kicks on the grid its own tempo gives
/// (one at 120: every second from 0; two at 60: every bar of 4 s from 8; three at 120: every half second from 24).
#[test]
fn a_slower_section_plays_all_its_bars_and_the_next_lands_on_its_bar_line() {
    let (x, s) = render(STEPS);
    assert_eq!(s.frames, 32 * u64::from(SR), "the render is 32 s: {} s", s.seconds);
    let mut want: Vec<f64> = (0..8).map(f64::from).collect();
    want.extend([8.0, 12.0, 16.0, 20.0]);
    want.extend((0..16).map(|k| 24.0 + 0.5 * f64::from(k)));
    // (the onset reader finds the attack a few samples after the step)
    let got: Vec<f64> = onsets(&x).into_iter().map(|t| t - 0.004).collect();
    assert_onsets(&got, &want);
}

/// The blind pass's probe (2026-12-21): 112, then a 4-bar section at 96, back to 112, a 6-bar one at 96, one that keeps 96, and
/// 140. The buggy render took each tempo change two beats before its bar line (where the section's nets were asked for) and
/// played 3 bars of a 4-bar section at 96. Every bar of every section is played, and every kick (one a beat) is on the map's
/// grid: the last of each slower section and the first of the next within the tolerance.
#[test]
fn a_tempo_change_is_on_its_bar_line_and_every_bar_of_a_short_section_plays() {
    let text = "#! beatscript 2\ntempo 112\nsection sa 4 bars {\n  deck A: kick x x x x kit=drums\n}\nsection sb 4 bars {\n  tempo 96\n  deck A: kick x x x x kit=drums\n}\nsection sc 4 bars {\n  tempo 112\n  deck A: kick x x x x kit=drums\n}\nsection sd 6 bars {\n  tempo 96\n  deck A: kick x x x x kit=drums\n}\nsection se 4 bars {\n  deck A: kick x x x x kit=drums\n}\nsection sf 4 bars {\n  tempo 140\n  deck A: kick x x x x kit=drums\n}\narrange sa sb sc sd se sf\nend after sf\n";
    let c = compiled(text);
    let map = c.tempo_map();
    let beats = 26 * 4;
    let (x, s) = render(text);
    assert!((s.frames as f64 - map.total_seconds(26u32) * f64::from(SR)).abs() <= 1.0, "{} s, the map says {}", s.seconds, map.total_seconds(26u32));
    let want: Vec<f64> = (0..beats).map(|b| map.seconds_at(djlive::rat::Rat::new(b, 4).unwrap())).collect();
    let got: Vec<f64> = onsets(&x).into_iter().map(|t| t - 0.004).collect();
    assert_onsets(&got, &want);
    // (so each section has its bars' kicks: 16, 16, 16, 24, 16, 16)
    for seg in &c.segments {
        let (a, b) = (map.seconds_at(seg.start) - 0.002, map.seconds_at(seg.start + seg.bars) - 0.002);
        assert_eq!(got.iter().filter(|t| **t >= a && **t < b).count() as u32, seg.bars * 4, "section {}", seg.name);
    }
}

/// `--from-bar` on a tempo-changing program is the tail of the full render, from the second its bar line is at.
#[test]
fn a_seek_past_a_slower_section_is_the_tail_of_the_full_render() {
    let (full, _) = render(STEPS);
    let o = Options { sr: SR, format: Format::F32le, from_bar: 8, ..Options::default() };
    let (mut pcm, mut err) = (Vec::<u8>::new(), Vec::<u8>::new());
    let s = render::render_to(STEPS, &o, &mut pcm, &mut Events::new(&mut err), Instant::now()).unwrap_or_else(|e| panic!("{}", e.message));
    // bar 8 is at 24 s (8 bars at 120 and 60), not at 16 s (8 bars at the first tempo)
    assert_eq!(s.frames, 8 * u64::from(SR));
    let tail: Vec<f32> = pcm.chunks_exact(8).map(|f| 0.5 * (f32::from_le_bytes([f[0], f[1], f[2], f[3]]) + f32::from_le_bytes([f[4], f[5], f[6], f[7]]))).collect();
    assert!(tail[..] == full[24 * SR as usize..], "the seek is not the full render's tail");
}

/// Ramps: a section's `tempo 120 -> 90 over 4 bars`, and a timed `at bar 4: tempo 120 -> 90 over 4 bars` in a program with no
/// sections. The render is as long as the tempo map says, to a frame or so, and every beat's kick is where the map puts it.
#[test]
fn a_ramp_is_as_long_as_the_tempo_map_and_its_beats_are_where_the_map_says() {
    for (name, text) in [
        ("a section's ramp", "#! beatscript 2\ntempo 120\nsection intro 4 bars {\n  deck A: kick x x x x kit=drums\n}\nsection ramp1 4 bars {\n  tempo 120 -> 90 over 4 bars\n  deck A: kick x x x x kit=drums\n}\nsection outro 4 bars {\n  deck A: kick x x x x kit=drums\n}\narrange intro ramp1 outro\nend after outro\n"),
        ("a timed ramp", "#! beatscript 2\ntempo 120\ndeck A: kick x x x x kit=drums\nat bar 4: tempo 120 -> 90 over 4 bars\nend at bar 12\n"),
    ] {
        let c = compiled(text);
        assert!(c.tempo_map().drives(), "{name}");
        let total = c.tempo_map().total_seconds(12u32);
        let (x, s) = render(text);
        assert!((s.frames as f64 - total * f64::from(SR)).abs() <= 1.0, "{name}: {} frames, the map says {} s ({} frames)", s.frames, total, total * f64::from(SR));
        let want: Vec<f64> = (0..48).map(|b| c.tempo_map().seconds_at(djlive::rat::Rat::new(b, 4).unwrap())).collect();
        let got: Vec<f64> = onsets(&x).into_iter().map(|t| t - 0.004).collect();
        assert_onsets(&got, &want);
    }
}

/// `check`'s seconds go through the tempo map: 32 for the three sections (it said 24, the bars at the first tempo).
#[test]
fn check_says_the_seconds_the_tempo_map_gives() {
    let rep = beatscript_api::check_report(STEPS);
    assert_eq!(rep.get("seconds").and_then(djengine::json::JsonValue::as_f64), Some(32.0), "{}", rep.js_stringified());
    // one tempo: bars × 240 / tempo, as it was
    let flat = beatscript_api::check_report("#! beatscript 2\ntempo 140\nsection intro 4 bars {\n  deck A: kick x x x x\n}\narrange intro\nend after intro\n");
    assert_eq!(flat.get("seconds").and_then(djengine::json::JsonValue::as_f64), Some(6.857));
}

/// The CLI's lazy arrangement of a tempo-changing program is the desktop's (`djhost::beatscript_render::arrangement`): the same
/// section loads with the same nets (made at the tempo the curve gives them), the same tempo-fader moves, every event with the
/// same `bpm`, and the same start tempo.
#[test]
fn the_lazy_arrangement_of_a_tempo_curve_is_the_desktops() {
    for text in [
        STEPS,
        "#! beatscript 2\ntempo 120\nsection intro 4 bars {\n  deck A: kick x x x x kit=drums\n}\nsection ramp1 4 bars {\n  tempo 120 -> 90 over 4 bars\n  deck A: kick x x x x kit=drums\n  deck B: bass c2 ~ c2 ~\n}\nsection outro 4 bars {\n  deck B: bass c2 ~ c2 ~\n}\narrange intro ramp1 outro\n",
        "#! beatscript 2\ntempo 100 -> 140 over 4 bars\nsection intro 4 bars {\n  deck A: kick x x x x\n}\nsection ramp1 4 bars {\n  deck A: kick x x x x\n}\narrange intro ramp1\n",
    ] {
        let c = compiled(text);
        assert!(c.controls.is_empty() && c.tempo_map().drives());
        let (mut official, official_beats) = djhost::beatscript_render::arrangement(&c);
        // the desktop's arrangement starts with the auto master; the CLI sets it as it starts, before its first event
        if let Some(djengine::json::JsonValue::Array(es)) = official.get("events").cloned() {
            let (auto, rest): (Vec<_>, Vec<_>) = es.into_iter().partition(|e| e.get("text").and_then(djengine::json::JsonValue::as_str) == Some(djhost::beatscript_render::AUTO_MASTER_TEXT));
            assert_eq!(auto.len(), 1);
            if let djengine::json::JsonValue::Object(o) = &mut official {
                o.set("events", djengine::json::JsonValue::Array(rest));
            }
        }
        let (mine, mine_beats) = render::full_arrangement(&c);
        assert_eq!(mine_beats, official_beats);
        assert_eq!(mine.json().js_stringified(), official.js_stringified(), "{text}");
        // and the CLI's clock is the arrangement's own (`Arrangement::seconds_at`, what the desktop's render reads) at every event
        let (a, _) = djengine::session::arrangement::Arrangement::from_json(&official).unwrap();
        let clock = render::Tempo::of(&c, 16).clock(f64::from(SR));
        for e in &a.events {
            let (theirs, ours) = ((a.seconds_at(e.at) * f64::from(SR)).round() as i64, clock.frame_of(e.at));
            assert!((theirs - ours).abs() <= 1, "beat {}: the arrangement says frame {theirs}, the CLI's clock {ours}", e.at);
        }
    }
}

/// The page agrees: the live runtime the browser runs (`beatscript_api::run::Run`, djweb's `BeatscriptRun`) counts bars on
/// the engine's clock and sets the tempo from the map each pass. Driven on an ideal engine (its beat moves at the last tempo
/// it was set to, a pass every millisecond), each section's bar line comes at a second the render has its first kick on, and
/// the song ends where the render does.
#[test]
fn the_page_starts_each_section_on_the_second_the_render_does() {
    use beatscript_api::run::Run;
    use djengine::json::JsonValue;
    let c = compiled(STEPS);
    let mut run = Run::new();
    let ev = run.eval(STEPS);
    assert_eq!(ev.get("ok").and_then(JsonValue::as_bool), Some(true));
    let dt = 0.001;
    let (mut t, mut beat, mut bpm) = (0.0f64, 0.0f64, 120.0f64);
    let mut playing = false;
    // the second each load was issued at
    let mut loads: Vec<f64> = Vec::new();
    // the second the clock crossed each section's bar line, and the song's last
    let mut lines: Vec<f64> = c.segments.iter().map(|s| f64::from(s.start) * 4.0).collect();
    lines.push(f64::from(c.song_bars().unwrap()) * 4.0);
    let mut crossed: Vec<Option<f64>> = vec![None; lines.len()];
    while t < 40.0 {
        let grid = if playing { format!("{{\"deck\":\"A\",\"beat\":{beat},\"bpm\":{bpm},\"playing\":{{\"A\":true}}}}") } else { "null".into() };
        let out = JsonValue::parse(&run.service_str(&grid).unwrap()).unwrap();
        for cmd in out.as_array().unwrap() {
            let param = |k: &str| cmd.get("params").and_then(|p| p.get(k)).cloned();
            match cmd.get("op").and_then(JsonValue::as_str) {
                Some("play") if cmd.get("on").and_then(JsonValue::as_bool) == Some(true) => playing = true,
                Some("load_net") => loads.push(t),
                Some("call") if cmd.get("noun").and_then(JsonValue::as_str) == Some("deck") && param("action").as_ref().and_then(JsonValue::as_str) == Some("tempo") => {
                    bpm = param("bpm").as_ref().and_then(JsonValue::as_f64).unwrap();
                }
                _ => {}
            }
        }
        if playing {
            let next = beat + dt * bpm / 60.0;
            for (k, line) in lines.iter().enumerate() {
                if crossed[k].is_none() && beat <= *line && next > *line {
                    crossed[k] = Some(t + (line - beat) * 60.0 / bpm);
                }
            }
            beat = next;
        }
        t += dt;
    }
    let page: Vec<f64> = crossed.iter().map(|c| c.expect("the page reached the line")).collect();
    // (the page's own clock is the tempo map's, to the pass)
    for (p, want) in page.iter().zip([0.0, 8.0, 24.0, 32.0]) {
        assert!((p - want).abs() < 0.002, "the page: {page:?}");
    }
    // the page loads a section a bar ahead on its own clock: two's nets in bar 3 (6..8 s), three's in bar 7 (20..24 s)
    assert_eq!(loads.len(), 3, "{loads:?}");
    assert!(loads[1] >= 6.0 - 1e-6 && loads[1] < 8.0 && loads[2] >= 20.0 - 1e-6 && loads[2] < 24.0, "{loads:?}");
    // the render: a kick on each of the page's section starts (every section's pattern opens with one), and as long
    let (x, s) = render(STEPS);
    let ons: Vec<f64> = onsets(&x).into_iter().map(|t| t - 0.004).collect();
    for (k, p) in page[..page.len() - 1].iter().enumerate() {
        assert!(ons.iter().any(|o| ((o - p) * 1000.0).abs() <= TOL_MS), "section {k}: the page starts it at {p:.3} s, the render has no kick there: {ons:.3?}");
    }
    let end = page[page.len() - 1];
    assert!((s.seconds - end).abs() < 0.002, "the page ends at {end:.3} s, the render at {:.3} s", s.seconds);
}

/// Frames to render before the next step of a deck's net comes that is `ticks` away (deck-clock.js `framesTo`).
fn frames_to(ticks: f64, bpm: f64, sr: f64) -> usize {
    ((ticks * sr * 60.0 / bpm / 4.0 - 1e-6).ceil() as usize).saturating_sub(1)
}

/// The page's own engine, natively: the live runtime (`beatscript_api::run::Run`, djweb's `BeatscriptRun`) serviced every 25 ms
/// of engine time with the grid the engine reports (deck A's beat and tempo, as engine.js `grid()`), and its commands applied to
/// the same djrust engine the way the page applies them: a `load_net` is a load of the raw nets, a `play` a play, a `sound` and a
/// `call` through `browser.rs` (engine-calls.js `mapCall`), the program's tempo as deck-clock.js keeps it: a net's own, or the
/// load's `tempo`, from the bar line it lands on. One deck (what two do on a line is site/test/playback-browser.mjs's).
fn page_render(text: &str, seconds: f64) -> Vec<f32> {
    use beatscript_api::run::Run;
    use djengine::json::JsonValue;
    use djengine::session::action::DeckAction;
    use djengine::session::arrangement::{ArrangeOp, Arrangement};
    use djengine::session::DeckSource;
    use djhost::deck::offline::{arrangement_conductor, stand_on_start, ArrangeRenderOptions};
    let sr = f64::from(SR);
    let arr = Arrangement::new(120.0, Default::default(), Vec::new());
    let mut cond = arrangement_conductor(&arr, &ArrangeRenderOptions { sample_rate: sr, ..Default::default() });
    let _ = stand_on_start(&mut cond, &arr, None, None);
    let mut page = render::browser::Browser::new(sr);
    let mut run = Run::new();
    assert_eq!(run.eval(text).get("ok").and_then(JsonValue::as_bool), Some(true));
    let pass = (0.025 * sr) as usize;
    let want = (seconds * sr) as usize;
    let mut out = Vec::with_capacity(want);
    // deck A's place, in ticks: the counter names the step that plays from 1, and is the next net's already (0) in the last step
    // before it; and the tempo it keeps until its next line, with the one from there
    let mut last: Option<f64> = None;
    let mut hold: Option<(f64, f64)> = None;
    while out.len() < want {
        let (st, tempo) = {
            let d = cond.engine().deck("A").unwrap();
            let raw = d.mirror.tick() as f64 + d.mirror.tick_phase() - 1.0;
            let place = if raw >= 0.0 { raw } else { last.map_or(0.0, |l| ((l / 16.0).floor() + 1.0) * 16.0 + raw) };
            (d.playing.then_some(place), d.mirror.tempo())
        };
        let grid = st.map_or("null".to_string(), |p| format!("{{\"deck\":\"A\",\"beat\":{},\"bpm\":{tempo},\"playing\":{{\"A\":true}}}}", p / 4.0));
        let cmds = JsonValue::parse(&run.service_str(&grid).unwrap()).unwrap();
        for c in cmds.as_array().unwrap() {
            let s = |k: &str| c.get(k).and_then(JsonValue::as_str).unwrap_or("").to_string();
            let e = cond.engine_mut();
            match s("op").as_str() {
                "load_net" => {
                    let _ = e.apply_arrange_op(&ArrangeOp::Deck(DeckAction::Load { deck: s("deck"), source: DeckSource::RawNets(c.get("envelope").cloned().unwrap()) }));
                    let to = c.get("tempo").and_then(JsonValue::as_f64).unwrap_or(e.deck("A").unwrap().base_tempo);
                    if st.is_some() {
                        let from = hold.map_or(tempo, |h| h.0);
                        e.set_tempo("A", from);
                        hold = Some((from, to));
                    }
                }
                "play" => {
                    let _ = e.apply_arrange_op(&ArrangeOp::Deck(DeckAction::Play { deck: s("deck"), on: c.get("on").and_then(JsonValue::as_bool).unwrap_or(false) }));
                }
                "sound" => page.sound(e, &s("deck"), &s("role"), &s("option")),
                "call" => {
                    let m = page.call(e, &s("noun"), c.get("params").unwrap_or(&JsonValue::Null));
                    for op in m.ops {
                        if let render::browser::Op::Tempo { bpm, .. } = op {
                            e.set_tempo("A", bpm);
                            hold = hold.map(|h| (bpm, h.1));
                        }
                    }
                }
                _ => {}
            }
        }
        let end = (out.len() + pass).min(want);
        while out.len() < end {
            let place = {
                let d = cond.engine().deck("A").filter(|d| d.playing).unwrap();
                let raw = d.mirror.tick() as f64 + d.mirror.tick_phase() - 1.0;
                if raw >= 0.0 {
                    last = Some(raw);
                    raw
                } else {
                    last.map_or(0.0, |l| ((l / 16.0).floor() + 1.0) * 16.0 + raw)
                }
            };
            let mut n = end - out.len();
            if let Some((from, to)) = hold {
                let left = 16.0 - place % 16.0;
                match frames_to(left, from, sr) {
                    0 => {
                        cond.engine_mut().set_tempo("A", to);
                        hold = None;
                    }
                    k => {
                        n = n.min(k);
                        if left > 1.0 {
                            n = n.min(frames_to(left - 1.0, from, sr) + 1);
                        } else {
                            cond.engine_mut().set_tempo("A", from);
                        }
                    }
                }
            }
            let (l, r) = cond.step_frames(n);
            out.extend(l.iter().zip(r).map(|(a, b)| 0.5 * (a + b)));
        }
    }
    out
}

/// The page's engine on the three sections plays the grid the render does: each section at its own tempo from its bar line, though
/// its net is asked for a bar ahead and its tempo comes with it.
#[test]
fn the_page_engine_plays_the_grid_the_render_does() {
    let x = page_render(STEPS, 32.0);
    let got: Vec<f64> = onsets(&x).into_iter().map(|t| t - 0.004).collect();
    let mut want: Vec<f64> = (0..8).map(f64::from).collect();
    want.extend([8.0, 12.0, 16.0, 20.0]);
    want.extend((0..16).map(|k| 24.0 + 0.5 * f64::from(k)));
    assert_onsets(&got, &want);
}

/// A part's `kit=` on the page's engine: the kit the render plays, sample for sample, and a different one for each name
/// (djrust's `setKit` used to play the default for all of them: kit_render.rs).
#[test]
fn the_page_engine_plays_the_kit_the_render_does() {
    let mut heard: Vec<Vec<f32>> = Vec::new();
    for kit in ["drums", "drums-808", "drums-cr78"] {
        let text = format!("#! beatscript 2\ntempo 120\nsection one 2 bars {{\n  deck A: kick x ~ ~ ~ kit={kit} | hihat ~ x ~ x kit={kit}\n}}\narrange one\nend after one\n");
        let page = page_render(&text, 2.0);
        let (x, _) = render(&text);
        let first = page.iter().zip(&x).position(|(a, b)| a != b);
        assert_eq!(first, None, "kit={kit}: the page and the render part at sample {first:?}");
        assert!(!heard.contains(&page), "kit={kit} sounds as another kit does");
        heard.push(page);
    }
}
