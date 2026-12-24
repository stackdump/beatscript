//! Sections land on the grid: a render's section changes keep every step where the bar lines say.
//!
//! The section-slip regression (2026-12): each section after the first played one sixteenth later than the one
//! before it (five 4-bar sections of the same kick read +0, +1, +2, +3, +4 sixteenths), the last sixteenth before
//! every section change was silent, and each section after the first started on its own last bar. The engine's
//! hand-over at a bar line (djrust `WaveRunner::do_tick`, `Engine::retarget`) did it: a part's `kit=` / `sound=`
//! re-prepared the section's net from the playing section's place, one step short of the bar line. These tests
//! render through the same path as `beatscript render` (and `djctl btw render`: `djhost::deck::offline`) and read
//! the onsets back out of the audio.

#![allow(dead_code)]

#[path = "../src/render.rs"]
mod render;

use std::time::Instant;

use render::{Events, Format, Options};

const SR: u32 = 48_000;
const BPM: f64 = 140.0;
/// A kick is on the grid when its onset is this close to its step (the onset reader finds the attack within a
/// millisecond or so of where the engine put it).
const TOL_MS: f64 = 5.0;

/// `n` sections of `bars` bars each, every one the same deck A line, played in order.
fn sections(n: usize, bars: u32, lets: &str, line: &str) -> String {
    let mut t = format!("#! beatscript 2\ntempo {BPM}\n{lets}");
    let names: Vec<String> = (1..=n).map(|k| format!("sec{k}")).collect();
    for name in &names {
        t.push_str(&format!("section {name} {bars} bars {{\n  deck A: {line}\n}}\n"));
    }
    t.push_str(&format!("arrange {{ {} }} end\n", names.join(" ")));
    t
}

/// The render's mono samples (f32), at [`SR`].
fn render(text: &str) -> Vec<f32> {
    let o = Options { sr: SR, format: Format::F32le, ..Options::default() };
    let mut pcm: Vec<u8> = Vec::new();
    let mut err: Vec<u8> = Vec::new();
    {
        let mut ev = Events::new(&mut err);
        render::render_to(text, &o, &mut pcm, &mut ev, Instant::now()).unwrap_or_else(|e| panic!("render failed: {} {}", e.code, e.message));
    }
    pcm.chunks_exact(8)
        .map(|f| {
            let l = f32::from_le_bytes([f[0], f[1], f[2], f[3]]);
            let r = f32::from_le_bytes([f[4], f[5], f[6], f[7]]);
            0.5 * (l + r)
        })
        .collect()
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

fn step_s() -> f64 {
    60.0 / BPM / 4.0
}

/// Each onset as (its step from the top, its distance from that step in ms).
fn on_grid(ons: &[f64]) -> Vec<(i64, f64)> {
    ons.iter()
        .map(|t| {
            let k = (t / step_s()).round();
            (k as i64, (t - k * step_s()) * 1000.0)
        })
        .collect()
}

/// Five 4-bar sections of the same four-on-the-floor kick: 80 kicks, every one on a beat, within the tolerance.
/// `kit=drums` is what made the slip (a part's kit is set right after its section's net is loaded).
#[test]
fn five_sections_of_four_stay_on_the_grid() {
    let text = sections(5, 4, "let four = x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ x ~ ~ ~\n", "kick four kit=drums");
    let x = render(&text);
    let hits = on_grid(&onsets(&x));
    let late: Vec<String> = hits.iter().filter(|(k, ms)| k % 4 != 0 || ms.abs() > TOL_MS).map(|(k, ms)| format!("bar {} step {} {ms:+.1} ms", k / 16, k % 16)).collect();
    assert!(late.is_empty(), "kicks off the grid: {late:?}");
    let steps: Vec<i64> = hits.iter().map(|(k, _)| *k).collect();
    let want: Vec<i64> = (0..80).map(|b| b * 4).collect();
    assert_eq!(steps, want, "one kick on every beat of the 20 bars");
}

/// The same without `kit=` (no sound choice to set after the load): it was on the grid already, and stays so.
#[test]
fn sections_without_a_kit_stay_on_the_grid() {
    let text = sections(5, 4, "let four = x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ x ~ ~ ~\n", "kick four");
    let hits = on_grid(&onsets(&render(&text)));
    assert_eq!(hits.len(), 80);
    assert!(hits.iter().all(|(k, ms)| k % 4 == 0 && ms.abs() <= TOL_MS), "{hits:?}");
}

/// The last sixteenth of the bar before a section change plays: a hit on step 15 of every bar is heard 20 times.
#[test]
fn the_last_sixteenth_before_a_section_plays() {
    let text = sections(5, 4, "let last = ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ x\n", "kick last kit=drums");
    let hits = on_grid(&onsets(&render(&text)));
    let steps: Vec<i64> = hits.iter().map(|(k, _)| *k).collect();
    let want: Vec<i64> = (0..20).map(|b| b * 16 + 15).collect();
    assert_eq!(steps, want, "step 15 of every bar");
    assert!(hits.iter().all(|(_, ms)| ms.abs() <= TOL_MS), "{hits:?}");
}

/// Every section starts on its own first bar: a 4-bar cycle of 1, 2, 3 and 4 kicks reads 1 2 3 4 in each of three
/// sections (the slip had section one play its first bar twice and the others start on their last).
#[test]
fn each_section_starts_on_its_first_bar() {
    let lets = "let k1 = x ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~\nlet k2 = x ~ ~ ~ x ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~\nlet k3 = x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ ~ ~ ~ ~\nlet k4 = x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ x ~ ~ ~\nlet cyc = <k1 k2 k3 k4>\n";
    let text = sections(3, 4, lets, "kick cyc kit=drums");
    let hits = on_grid(&onsets(&render(&text)));
    let mut per_bar = [0usize; 12];
    for (k, ms) in &hits {
        assert!(ms.abs() <= TOL_MS, "bar {} step {} {ms:+.1} ms", k / 16, k % 16);
        per_bar[(k / 16) as usize] += 1;
    }
    assert_eq!(per_bar, [1, 2, 3, 4, 1, 2, 3, 4, 1, 2, 3, 4]);
}

/// `deck A: shift 2` (docs/BEATSCRIPT.md "Deck shift"): three 4-bar sections of the same kick, each with its deck shifted two
/// sixteenths: every kick sounds on steps 2, 6, 10 and 14 of its bar, within the tolerance of the grid.
#[test]
fn a_shifted_deck_plays_two_sixteenths_late() {
    let text = sections(3, 4, "let four = x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ x ~ ~ ~\n", "kick four kit=drums\n  deck A: shift 2");
    let hits = on_grid(&onsets(&render(&text)));
    let steps: Vec<i64> = hits.iter().map(|(k, _)| *k).collect();
    let want: Vec<i64> = (0..48).map(|b| b * 4 + 2).collect();
    assert_eq!(steps, want, "a kick two sixteenths after every beat of the 12 bars");
    assert!(hits.iter().all(|(_, ms)| ms.abs() <= TOL_MS), "{hits:?}");
}

/// A hit on the last sixteenth, shifted 2, is carried over the bar line to step 1 of the next bar; the first bar of each
/// section opens with it too (the tail of the section's cycle, what its loop played just before).
#[test]
fn a_shift_carries_the_last_sixteenth_over_the_bar_line() {
    let text = sections(3, 4, "let last = ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ x\n", "kick last kit=drums\n  deck A: shift 2");
    let hits = on_grid(&onsets(&render(&text)));
    let steps: Vec<i64> = hits.iter().map(|(k, _)| *k).collect();
    let want: Vec<i64> = (0..12).map(|b| b * 16 + 1).collect();
    assert_eq!(steps, want, "step 1 of every bar");
    assert!(hits.iter().all(|(_, ms)| ms.abs() <= TOL_MS), "{hits:?}");
}

/// Two 4-bar sections, one deck in the first and both in the second: the kicks each bar has, heard on the grid. The deck that
/// was there plays one kick a bar, then four; the one that comes in plays with its first.
fn kicks_when_a_deck_comes_in(there: char, comes_in: char) -> Vec<usize> {
    let text = format!(
        "#! beatscript 2\ntempo {BPM}\nsection one 4 bars {{\n  deck {there}: kick x ~ ~ ~\n}}\nsection two 4 bars {{\n  deck {there}: kick x x x x\n  deck {comes_in}: kick x ~ ~ ~\n}}\narrange {{ one two }} end\n"
    );
    let mut per_bar = vec![0usize; 8];
    for (k, ms) in on_grid(&onsets(&render(&text))) {
        assert!(ms.abs() <= TOL_MS, "deck {comes_in} in: bar {} step {} {ms:+.1} ms", k / 16, k % 16);
        per_bar[(k / 16) as usize] += 1;
    }
    per_bar
}

/// A deck that comes in mid-song does not hold the other one back (daily loop, 2026-12-23): deck A coming in over deck B, deck B
/// played section one for a fifth bar and section two from its second bar, since B's load waited behind A's start. Either way
/// round, each section plays its own bars.
#[test]
fn a_deck_that_comes_in_does_not_hold_the_other_back() {
    assert_eq!(kicks_when_a_deck_comes_in('A', 'B'), [1, 1, 1, 1, 4, 4, 4, 4], "deck B in over deck A");
    assert_eq!(kicks_when_a_deck_comes_in('B', 'A'), [1, 1, 1, 1, 4, 4, 4, 4], "deck A in over deck B");
}

/// The sections' moves come to the engine in the order of their beats (the render hands them over one at a time and stops at
/// the first that is not due, so one out of order keeps those behind it waiting): decks in, out and both, with a tempo curve too.
#[test]
fn the_sections_moves_are_in_order() {
    let (a, b) = ("  deck A: kick x x x x\n", "  deck B: bass c2 ~ c2 ~\n");
    let ab = format!("{a}{b}");
    for tempo in ["tempo 120\n", "tempo 120 -> 132 over 6 bars\n"] {
        let secs: String = [b, ab.as_str(), a, ab.as_str(), b, a].iter().enumerate().map(|(i, s)| format!("section s{i} 2 bars {{\n{s}}}\n")).collect();
        let c = render::check_text(&format!("#! beatscript 2\n{tempo}{secs}arrange {{ s0 s1 s2 s3 s4 s5 }} end\n")).unwrap_or_else(|e| panic!("{}", e.message));
        let at = render::section_moves(&c);
        assert!(at.len() > 12, "{at:?}");
        assert!(at.windows(2).all(|w| w[0].0 <= w[1].0), "out of order: {at:?}");
    }
}
