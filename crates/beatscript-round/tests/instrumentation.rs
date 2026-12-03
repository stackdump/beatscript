//! Sections that differ only in instrumentation (docs/ROUNDTRIP.md, section 12): the CC0 fixture `instrumentation`
//! plays the same drums and pad for 32 bars and brings a bass in and out every 8 (groove, bassline, groove, bassline).
//! Rendered with its stems (each deck's parts alone) and treated as audio that is not a render:
//!
//! - the mix's bar types alone make it one section (a 16-bar alternation); with the stems' activity the sections are
//!   the original's four, the two grooves one section and the two basslines another;
//! - the recovered program writes no bass in the grooves;
//! - with the drums 6 dB quieter in the grooves than in the basslines (a level per section), the recovered program's
//!   section levels keep that difference (`dynamics`).
//!
//! Needs a built `beatscript` (set BEATSCRIPT_CLI, or build it in this workspace), and the recovery takes minutes, so
//! it is `#[ignore]`d:
//!
//!     cargo test --release -p beatscript-round -- --ignored --nocapture

use beatscript_round::beatscript::BeatscriptCli;
use beatscript_round::recover::{analyze, recover_song, Channel, Options};

const FIXTURE: &str = include_str!("../fixtures/instrumentation.beatscript");
const PAD: &str = " | harmony chord(am) inst=warm-pad";

/// The stems of a program written like the fixture: drums (deck A), bass, other (the pad), each rendered alone.
fn stems(cli: &BeatscriptCli, text: &str) -> Vec<Channel> {
    let drums: String = text.lines().filter(|l| !l.starts_with("  deck B:")).map(|l| format!("{l}\n")).collect();
    let bass: String = text
        .lines()
        .filter(|l| !l.starts_with("  deck A:"))
        .map(|l| if l == "  deck B: harmony chord(am) inst=warm-pad" { "  deck B: bass ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ inst=sub-bass".to_string() } else { l.replace(PAD, "") })
        .map(|l| format!("{l}\n"))
        .collect();
    let other: String = text.lines().filter(|l| !l.starts_with("  deck A:")).map(|l| format!("{}\n", l.replace("bass bass_p inst=sub-bass | ", ""))).collect();
    [("drums", drums), ("bass", bass), ("other", other)]
        .into_iter()
        .map(|(name, t)| Channel { name: name.into(), pcm: cli.render(&t).unwrap_or_else(|e| panic!("{name}: {e}\n{t}")), roles: Channel::roles_for(name) })
        .collect()
}

fn spans(seg: &beatscript_round::structure::Segmentation) -> Vec<(usize, usize, usize)> {
    seg.sections.clone()
}

#[test]
#[ignore = "needs a built beatscript and takes minutes: cargo test --release -p beatscript-round -- --ignored"]
fn sections_follow_the_stems() {
    let bin = BeatscriptCli::find_bin();
    if !bin.exists() {
        eprintln!("no beatscript at {} (build it or set BEATSCRIPT_CLI): skipping", bin.display());
        return;
    }
    let dir = std::env::temp_dir().join(format!("beatscript-round-instrumentation-{}", std::process::id()));
    let cli = BeatscriptCli::new(bin, &dir).unwrap();

    // 1. Structure alone: bar types, then bar types and activity.
    let mix = cli.render(FIXTURE).unwrap();
    let chans = stems(&cli, FIXTURE);
    let mut opts = Options { perceptual: true, ..Options::default() };
    opts.activity = false;
    let without = analyze(&chans, &mix, &opts).unwrap().label_sections();
    eprintln!("bar types alone: {:?}", spans(&without));
    assert_eq!(without.sections.len(), 1, "the mix's bar types alone join the passages: {:?}", without.sections);
    opts.activity = true;
    let an = analyze(&chans, &mix, &opts).unwrap();
    for l in an.log.iter().filter(|l| l.starts_with("activity")) {
        eprintln!("{l}");
    }
    let with = an.label_sections();
    eprintln!("with activity: {:?}", spans(&with));
    let b: Vec<(usize, usize)> = with.sections.iter().map(|s| (s.0, s.1)).collect();
    assert_eq!(b, vec![(0, 8), (8, 16), (16, 24), (24, 32)]);
    let d: Vec<usize> = with.sections.iter().map(|s| s.2).collect();
    assert!(d[0] == d[2] && d[1] == d[3] && d[0] != d[1], "groove, bassline, groove, bassline: {d:?}");

    // 2. A recovery of the same with the grooves' drums 6 dB down: the bass rests in the grooves, and the grooves'
    // deck A level stays under the basslines'.
    let quiet = FIXTURE
        .replace("  deck B: harmony chord(am) inst=warm-pad\n}", "  deck B: harmony chord(am) inst=warm-pad\n  deck A: level 0.4\n}")
        .replace("  deck B: bass bass_p inst=sub-bass | harmony chord(am) inst=warm-pad\n}", "  deck B: bass bass_p inst=sub-bass | harmony chord(am) inst=warm-pad\n  deck A: level 0.8\n}");
    assert_eq!(quiet.matches("deck A: level").count(), 2, "{quiet}");
    let mix = cli.render(&quiet).unwrap();
    let chans = stems(&cli, &quiet);
    let opts = Options { perceptual: true, sound: false, verbose: true, jobs: 3, ..Options::default() };
    let rep = recover_song(chans, &mix, &cli, &opts, None).unwrap();
    eprintln!("{}", rep.text);
    let b: Vec<(usize, usize)> = rep.sections.iter().map(|s| (s.start, s.end)).collect();
    assert_eq!(b, vec![(0, 8), (8, 16), (16, 24), (24, 32)]);
    let names: Vec<&str> = rep.sections.iter().map(|s| s.name.as_str()).collect();
    assert!(names[0] == names[2] && names[1] == names[3] && names[0] != names[1], "{names:?}");
    // each section's body
    let body = |name: &str| -> String {
        let start = rep.text.find(&format!("section {name} ")).unwrap_or_else(|| panic!("no section {name}"));
        rep.text[start..].split("\n}\n").next().unwrap().to_string()
    };
    let (groove, bassline) = (body(names[0]), body(names[1]));
    assert!(!groove.contains(" bass "), "no bass in the groove:\n{groove}");
    assert!(bassline.contains(" bass "), "a bass in the bassline:\n{bassline}");
    let level = |b: &str| -> f64 { b.lines().find_map(|l| l.trim().strip_prefix("deck A: level ").and_then(|x| x.parse().ok())).unwrap_or(0.8) };
    let (lg, lb) = (level(&groove), level(&bassline));
    let diff = 20.0 * (lb / lg).log10();
    eprintln!("deck A level: groove {lg}, bassline {lb}: {diff:.1} dB apart (the original: 6.0 dB)");
    assert!((diff - 6.0).abs() < 2.0, "the grooves' drums are 6 dB under the basslines' in the original; recovered {diff:.1} dB");
    let _ = std::fs::remove_dir_all(&dir);
}
