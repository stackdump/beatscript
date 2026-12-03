//! The tempo map (docs/ROUNDTRIP.md, section 15). CC0 fixtures whose tempo moves (`tempo-ramp`: 120, a ramp to 132
//! over 8 bars, 132; `tempo-step`: 124, then 130 from bar 12), written with extension F3 and rendered by the renderer
//! that follows the curve, are treated as audio that is not a render: the recovered map is within 0.5% of the program's
//! tempo in every bar and its bar lines within 30 ms of the program's, and the F3 lines it writes make a program of the
//! same length. Steady renders come out as one tempo. A beats file (what Beat This! wrote for the fixture's render,
//! `fixtures/beats/`) puts the bars of a fixture with open hats on the off-beats only on the beats, where the crate's
//! own tracker locks half a beat off, and gives the bar phase where the tracker's beats are right but its bars are not; and the same file path recovers the ramp. A whole recovery of the ramp writes the
//! map's lines, and its render keeps the source's bar lines.
//!
//! Needs a built `beatscript` (set BEATSCRIPT_CLI, or build it in this workspace), so it is `#[ignore]`d:
//!
//!     cargo test --release -p beatscript-round -- --ignored --nocapture

use std::path::Path;

use beatscript_round::beatscript::{self, BeatscriptCli};
use beatscript_round::recover::{analyze, recover_song, Channel, Options};
use beatscript_round::tempomap::{self, Map};
use beatscript_round::wav::Pcm;

const RAMP: &str = include_str!("../fixtures/tempo-ramp.beatscript");
const STEP: &str = include_str!("../fixtures/tempo-step.beatscript");
const OFFBEAT: &str = include_str!("../fixtures/offbeat-hats.beatscript");

fn cli() -> Option<BeatscriptCli> {
    let bin = BeatscriptCli::find_bin();
    if !bin.exists() {
        eprintln!("no beatscript at {} (build it or set BEATSCRIPT_CLI): skipping", bin.display());
        return None;
    }
    let dir = std::env::temp_dir().join(format!("beatscript-round-tempo-{}", std::process::id()));
    Some(BeatscriptCli::new(bin, &dir).unwrap())
}

fn mix_of(pcm: &Pcm) -> Vec<Channel> {
    vec![Channel { name: "mix".into(), pcm: pcm.clone(), roles: Channel::roles_for("mix") }]
}

/// The program's own tempo map: seconds at a (fractional) bar.
fn truth_secs(text: &str, bar: f64) -> f64 {
    let env = djhost::beatscript_env::BeatscriptEnv::new(None);
    let c = djlive::compile::check_with(text, &env.env()).compiled.unwrap();
    c.tempo_map().seconds_at_f(bar)
}

/// Every bar's mean tempo within `tol` of the truth's, every bar line within 30 ms; the worst of each.
fn compare(name: &str, text: &str, m: &Map, tol: f64) -> (f64, f64) {
    let (mut worst_t, mut worst_b) = (0f64, 0f64);
    for b in 0..m.nbars {
        let want = 240.0 / (truth_secs(text, (b + 1) as f64) - truth_secs(text, b as f64));
        let got = 240.0 / (m.secs((b + 1) as f64) - m.secs(b as f64));
        // and at each beat within the bar: the curve, not only its mean
        for q in 0..4 {
            let x = b as f64 + q as f64 / 4.0;
            let w = 60.0 / (truth_secs(text, x + 0.25) - truth_secs(text, x));
            let g = 60.0 / (m.secs(x + 0.25) - m.secs(x));
            worst_t = worst_t.max((g / w - 1.0).abs());
        }
        worst_t = worst_t.max((got / want - 1.0).abs());
        worst_b = worst_b.max((m.at(b as f64) - truth_secs(text, b as f64)).abs());
    }
    worst_b = worst_b.max((m.at(m.nbars as f64) - truth_secs(text, m.nbars as f64)).abs());
    eprintln!("{name}: {} | worst tempo error {:.3}%, worst bar line {:.1} ms", m.text(), worst_t * 100.0, worst_b * 1000.0);
    assert!(worst_t < tol, "{name}: a tempo off by {:.3}%: {}", worst_t * 100.0, m.text());
    assert!(worst_b < 0.030, "{name}: a bar line off by {:.1} ms: {}", worst_b * 1000.0, m.text());
    (worst_t, worst_b)
}

/// The map's F3 lines make a program as long as the map says, and that checks.
fn lines_check(m: &Map) {
    let text = format!("#! beatscript 2\n{}\ndeck A: kick x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ x ~ ~ ~\nend at bar {}\n", m.lines().join("\n"), m.nbars);
    let (ok, _) = beatscript::check(&text).unwrap();
    assert!(ok, "{text}");
    let (secs, _) = beatscript::length(&text).unwrap();
    let want = m.secs(m.nbars as f64);
    eprintln!("  lines: {} -> length {secs:.4} s, the map's {want:.4} s", m.lines().join(" / "));
    assert!((secs - want).abs() < 0.002, "the program's length {secs} against the map's {want}\n{text}");
}

#[test]
#[ignore = "needs a built beatscript: cargo test --release -p beatscript-round -- --ignored"]
fn ramp_and_step_are_recovered() {
    let Some(cli) = cli() else { return };
    for (name, text, bars) in [("tempo-ramp", RAMP, 32.0), ("tempo-step", STEP, 24.0)] {
        let audio = cli.render(text).unwrap();
        // the render follows the curve: as long as the program's map says
        let want = truth_secs(text, bars);
        assert!((audio.seconds() - want).abs() < 0.001, "{name}: rendered {} s, the map says {want} s", audio.seconds());
        let opts = Options { perceptual: true, ..Options::default() };
        let an = analyze(&mix_of(&audio), &audio, &opts).unwrap();
        assert!(!an.map.is_constant(), "{name}: {}", an.map.text());
        assert!(an.warped.is_some(), "{name}: the bars are read off the audio warped to a steady grid");
        compare(name, text, &an.map, 0.005);
        lines_check(&an.map);
    }
}

#[test]
#[ignore = "needs a built beatscript: cargo test --release -p beatscript-round -- --ignored"]
fn steady_renders_have_one_tempo() {
    let Some(cli) = cli() else { return };
    let fixtures = [
        ("first-beat", include_str!("../fixtures/first-beat.beatscript")),
        ("multi-arrange", include_str!("../../../examples/beatscript/multi-arrange.beatscript")),
        ("trance-138", include_str!("../../../examples/trance-138.beatscript")),
        ("instrumentation", include_str!("../fixtures/instrumentation.beatscript")),
        ("rests-and-holds", include_str!("../fixtures/rests-and-holds.beatscript")),
        ("offbeat-hats", OFFBEAT),
    ];
    let mut fails = Vec::new();
    for (name, text) in fixtures {
        let audio = cli.render(text).unwrap();
        for perceptual in [true, false] {
            let opts = Options { perceptual, ..Options::default() };
            let an = analyze(&mix_of(&audio), &audio, &opts).unwrap();
            eprintln!("{name}{}: {} (exact grid: {})", if perceptual { " as other audio" } else { "" }, an.map.text(), an.exact);
            if !an.map.is_constant() || an.warped.is_some() {
                fails.push(format!("{name} (perceptual {perceptual}): {}", an.map.text()));
            }
        }
    }
    assert!(fails.is_empty(), "{fails:#?}");
}

fn beats_file(name: &str) -> tempomap::Beats {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/beats").join(format!("{name}.bt.beats.txt"));
    tempomap::read_beats(&p).unwrap_or_else(|e| panic!("{e}"))
}

#[test]
#[ignore = "needs a built beatscript: cargo test --release -p beatscript-round -- --ignored"]
fn a_beats_file_puts_the_bars_on_the_beats() {
    let Some(cli) = cli() else { return };
    // open hats on the off-beats only: the tracker's beats are the hats; Beat This!'s are the beats
    let audio = cli.render(OFFBEAT).unwrap();
    let bar = 240.0 / 124.0;
    let off = |s: f64| -> f64 { let e = s.rem_euclid(bar); e.min(bar - e) };
    let tracked = analyze(&mix_of(&audio), &audio, &Options { perceptual: true, ..Options::default() }).unwrap();
    let opts = Options { perceptual: true, beats: Some(beats_file("offbeat-hats")), ..Options::default() };
    let an = analyze(&mix_of(&audio), &audio, &opts).unwrap();
    eprintln!("offbeat-hats: tracker: first downbeat {:.3} s ({:.0} ms off a bar line); beats file: {} ({:.0} ms off)", tracked.origin / 44100.0, off(tracked.origin / 44100.0) * 1000.0, an.map.text(), off(an.origin / 44100.0) * 1000.0);
    assert!(an.map.is_constant(), "{}", an.map.text());
    assert_eq!(an.map.constant_bpm(), Some(124.0), "{}", an.map.text());
    assert!(off(an.origin / 44100.0) < 0.030, "the beats file's first downbeat {:.3} s is not on a bar line", an.origin / 44100.0);
    // the tracker's beats are right but its bar phase is not (rests-and-holds: three beats into a bar); with the beats
    // file the bars are the file's, laid on the tracker's beats (they agree to well under an eighth of a beat)
    let text = include_str!("../fixtures/rests-and-holds.beatscript");
    let audio = cli.render(text).unwrap();
    let tracked = analyze(&mix_of(&audio), &audio, &Options { perceptual: true, ..Options::default() }).unwrap();
    let opts = Options { perceptual: true, beats: Some(beats_file("rests-and-holds")), ..Options::default() };
    let an = analyze(&mix_of(&audio), &audio, &opts).unwrap();
    eprintln!("rests-and-holds: tracker: first downbeat {:.3} s ({:.0} ms off a bar line); beats file: {} ({:.0} ms off)", tracked.origin / 44100.0, off(tracked.origin / 44100.0) * 1000.0, an.map.text(), off(an.origin / 44100.0) * 1000.0);
    assert!(an.map.source.contains("on the tracker's beats"), "{}", an.map.text());
    assert!(off(an.origin / 44100.0) < 0.030, "the first downbeat {:.3} s is not on a bar line", an.origin / 44100.0);
    // on the tracker's lattice (or at the very start, where a lattice point a hair before it is the first bar)
    let step = 15.0 / 124.0 * 44100.0;
    let frac = ((an.origin - tracked.origin) / step).rem_euclid(1.0);
    assert!(frac.min(1.0 - frac) < 0.01 || an.origin == 0.0, "not on the tracker's lattice: {:.3} s", an.origin / 44100.0);
    // the ramp and the step from Beat This!'s beats, as from the tracker's
    for (name, text) in [("tempo-ramp", RAMP), ("tempo-step", STEP)] {
        let audio = cli.render(text).unwrap();
        let opts = Options { perceptual: true, beats: Some(beats_file(name)), ..Options::default() };
        let an = analyze(&mix_of(&audio), &audio, &opts).unwrap();
        compare(&format!("{name}, beats file"), text, &an.map, 0.005);
    }
}

#[test]
#[ignore = "needs a built beatscript and takes minutes: cargo test --release -p beatscript-round -- --ignored"]
fn a_ramp_round_trips_on_its_map() {
    let Some(cli) = cli() else { return };
    let audio = cli.render(RAMP).unwrap();
    let opts = Options { perceptual: true, verbose: true, jobs: 3, ..Options::default() };
    let rep = recover_song(mix_of(&audio), &audio, &cli, &opts, None).unwrap();
    eprintln!("{}", rep.text);
    for (n, j) in &rep.judged {
        eprintln!("judge {n}: {}", j.text());
    }
    // the program says the map in F3's lines, checks, and its render is the source's length and follows its bar lines
    assert!(rep.text.lines().any(|l| l.starts_with("at bar 8: tempo 120 -> 132 over 8 bars")), "{}", rep.text);
    assert!(beatscript::check(&rep.text).unwrap().0);
    let curve = beatscript::tempo_curve(&rep.text).expect("a tempo curve");
    for b in 0..=rep.bars {
        let want = truth_secs(RAMP, b as f64) - truth_secs(RAMP, 0.0);
        assert!((curve.0[b] - want).abs() < 0.030, "bar {b}: the program's {} s against the source's {want} s", curve.0[b]);
    }
    assert!((rep.render.seconds() - truth_secs(RAMP, rep.bars as f64)).abs() < 0.030 + rep.origin, "render {} s", rep.render.seconds());
    let mix = rep.judged.iter().find(|(n, _)| n == "mix").unwrap().1.s();
    assert!(mix > 0.6, "mix S {mix}");
}
