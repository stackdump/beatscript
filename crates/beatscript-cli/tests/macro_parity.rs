//! Macros and a sung line, heard: site/test/parity/repros/29-macros-sing.beatscript (a filter sweep, a stutter, a pump, a riser
//! and a tape stop, each on its own bars, over a groove whose deck B sings) rendered by `beatscript render` (the stream, `listen`
//! and the stems) beside the same program without its `macro` lines, and without its `sing` line. Each macro must change its
//! own bars by an amount a listener hears (the step-by-step level, below), and nothing before the first one; the sung line must
//! be heard. The page's engine is held to the same program by site/test/parity/macros.mjs (headless Chrome, the real wasm) and
//! the phone by stackdump/beatscript-app's macro tests: one engine call on every host, djrust `Engine::fire_effect`.

use std::io::Write;
use std::process::{Command, Stdio};

const PROGRAM: &str = include_str!("../../../site/test/parity/repros/29-macros-sing.beatscript");
const SR: f64 = 48_000.0;
const BPM: f64 = 128.0;
/// Below this a step is silence, on both sides alike.
const FLOOR_DB: f64 = -80.0;

/// Each macro of the program: (id, the first bar it is heard on, counted from 1, its bars). `at bar N` is 0-based
/// (docs/BEATSCRIPT.md: `at bar 1` is the first bar after the start), so `at bar 3` is heard from the fourth bar.
const MACROS: [(&str, usize, usize); 5] = [("filter", 4, 2), ("stutter", 7, 1), ("pump", 9, 2), ("riser", 12, 2), ("tape_stop", 15, 2)];

fn without(text: &str, what: &str) -> String {
    text.lines().filter(|l| !l.contains(what)).map(|l| format!("{l}\n")).collect()
}

/// `beatscript render --format s16le` of `text`: interleaved stereo frames as f32.
fn render(text: &str) -> Vec<[f32; 2]> {
    let mut p = Command::new(env!("CARGO_BIN_EXE_beatscript"))
        .args(["render", "--sr", "48000", "--format", "s16le", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    p.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
    let out = p.wait_with_output().unwrap();
    assert!(out.status.success(), "render: {}", String::from_utf8_lossy(&out.stderr));
    out.stdout.chunks_exact(4).map(|c| [f32::from(i16::from_le_bytes([c[0], c[1]])) / 32768.0, f32::from(i16::from_le_bytes([c[2], c[3]])) / 32768.0]).collect()
}

/// Each sixteenth step of bar `bar` (1-based): its level and its brightness (the level of the signal's first difference, a
/// rising high-pass: what a filter sweep or a riser moves while the level stays put), dB.
fn steps(pcm: &[[f32; 2]], bar: usize) -> Vec<(f64, f64)> {
    let step = 60.0 / BPM / 4.0 * SR;
    let db = |e: f64| (10.0 * e.max(1e-20).log10()).max(FLOOR_DB);
    (0..16)
        .map(|s| {
            let from = (((bar - 1) * 16 + s) as f64 * step) as usize;
            let to = ((((bar - 1) * 16 + s + 1) as f64) * step) as usize;
            let w = &pcm[from.min(pcm.len())..to.min(pcm.len())];
            let n = 2.0 * w.len().max(1) as f64;
            let e = w.iter().map(|f| f64::from(f[0]).powi(2) + f64::from(f[1]).powi(2)).sum::<f64>() / n;
            let hf = w.windows(2).map(|p| f64::from(p[1][0] - p[0][0]).powi(2) + f64::from(p[1][1] - p[0][1]).powi(2)).sum::<f64>() / n;
            (db(e), db(hf))
        })
        .collect()
}

/// How far bar `bar` of `a` is from `b`'s: the mean |dB| difference of its sixteen steps, in level or in brightness, the larger.
fn step_db(a: &[[f32; 2]], b: &[[f32; 2]], bar: usize) -> f64 {
    step_diff(a, b, bar).0
}

/// (mean, largest) |dB| difference of bar `bar`'s sixteen steps, in level or in brightness, the larger of each.
fn step_diff(a: &[[f32; 2]], b: &[[f32; 2]], bar: usize) -> (f64, f64) {
    let (x, y) = (steps(a, bar), steps(b, bar));
    let d: Vec<(f64, f64)> = x.iter().zip(&y).map(|(p, q)| ((p.0 - q.0).abs(), (p.1 - q.1).abs())).collect();
    let mean = (d.iter().map(|v| v.0).sum::<f64>() / 16.0).max(d.iter().map(|v| v.1).sum::<f64>() / 16.0);
    let most = d.iter().map(|v| v.0.max(v.1)).fold(0.0, f64::max);
    (mean, most)
}

/// A macro is heard on its bars: on one of them its steps move by 0.3 dB on average (the bars before any macro move by
/// none: the renders are the same to the sample) and by 2 dB or more at its strongest step.
fn heard((mean, most): (f64, f64)) -> bool {
    mean > 0.3 && most >= 2.0
}

#[test]
fn every_macro_is_heard_on_its_bars_and_the_sung_line_is_heard() {
    let full = render(PROGRAM);
    let plain = render(&without(PROGRAM, "macro "));
    let unsung = render(&without(PROGRAM, " sing "));
    assert_eq!(full.len(), plain.len(), "the macros do not change the length");
    let mut report = Vec::new();
    // before the first macro the two renders are the same
    for bar in 1..=3 {
        let d = step_db(&full, &plain, bar);
        report.push(format!("bar {bar} (no macro): {d:.3} dB"));
        assert!(d < 0.05, "bar {bar} has no macro, but the renders differ by {d:.3} dB a step");
    }
    let mut quiet = Vec::new();
    for (id, first, bars) in MACROS {
        let d = (first..first + bars).map(|b| step_diff(&full, &plain, b)).fold((0.0, 0.0), |m: (f64, f64), v| (m.0.max(v.0), m.1.max(v.1)));
        report.push(format!("macro {id} (bars {first}..{}): {:.2} dB a step, {:.1} dB at most", first + bars - 1, d.0, d.1));
        if !heard(d) {
            quiet.push(id);
        }
    }
    assert!(quiet.is_empty(), "not heard on their bars: {quiet:?}\n{}", report.join("\n"));
    // the sung line: deck B with its voice against deck B without
    let sung = (1..=16).map(|b| step_db(&full, &unsung, b)).fold(0.0, f64::max);
    report.push(format!("sing: {sung:.2} dB a step at most"));
    assert!(sung > 0.5, "the sung line is not heard: {sung:.2} dB\n{}", report.join("\n"));
    eprintln!("{}", report.join("\n"));
}
