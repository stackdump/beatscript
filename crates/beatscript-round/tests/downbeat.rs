//! The downbeat of audio that does not start on one (docs/ROUNDTRIP.md, section 11): render CC0 examples, cut one,
//! two or three beats (and a few milliseconds) off the front, treat what is left as audio that is not a render, and
//! the first downbeat found must be where the original's next bar starts.
//!
//! Needs a built `beatscript` (set BEATSCRIPT_CLI, or build it in this workspace), so it is `#[ignore]`d:
//!
//!     cargo test --release -p beatscript-round -- --ignored --nocapture

use beatscript_round::beatscript::BeatscriptCli;
use beatscript_round::recover::{analyze, Channel, Options};
use beatscript_round::wav::Pcm;

fn cut(p: &Pcm, frames: usize) -> Pcm {
    Pcm { sr: p.sr, samples: p.samples[frames * 2..].to_vec() }
}

#[test]
#[ignore = "needs a built beatscript: cargo test --release -p beatscript-round -- --ignored"]
fn downbeat_after_a_cut() {
    let bin = BeatscriptCli::find_bin();
    if !bin.exists() {
        eprintln!("no beatscript at {} (build it or set BEATSCRIPT_CLI): skipping", bin.display());
        return;
    }
    let dir = std::env::temp_dir().join(format!("beatscript-round-downbeat-{}", std::process::id()));
    let beatscript = BeatscriptCli::new(bin, &dir).unwrap();
    let fixtures = [
        ("trance-138", include_str!("../../../examples/trance-138.beatscript"), 138.0),
        ("first-beat", include_str!("../fixtures/first-beat.beatscript"), 124.0),
        ("multi-arrange", include_str!("../../../examples/beatscript/multi-arrange.beatscript"), 124.0),
    ];
    let mut fails = Vec::new();
    for (name, text, bpm) in fixtures {
        let audio = beatscript.render(text).unwrap();
        let beat = 60.0 / bpm * 44100.0;
        let bar = 4.0 * beat;
        for k in 0..4 {
            let off = (k as f64 * beat + 0.013 * 44100.0).round() as usize;
            let a = cut(&audio, off);
            let ch = vec![Channel { name: "mix".into(), pcm: a.clone(), roles: Channel::roles_for("mix") }];
            let opts = Options { perceptual: true, ..Options::default() };
            let an = analyze(&ch, &a, &opts).unwrap();
            // the original's bar lines, in the cut audio's samples
            let want = (bar - off as f64).rem_euclid(bar);
            let err = (an.origin - want).abs().min(bar - (an.origin - want).abs());
            let line = format!("{name}, {k} beats cut: first downbeat {:.3} s, want {:.3} s (error {:.0} ms)", an.origin / 44100.0, want / 44100.0, err / 44.1);
            eprintln!("{line}");
            for l in an.log.iter().filter(|l| l.starts_with("downbeat vote") || l.starts_with("grid:")) {
                eprintln!("  {l}");
            }
            if err > 0.03 * 44100.0 {
                fails.push(line);
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(fails.is_empty(), "{fails:#?}");
}
