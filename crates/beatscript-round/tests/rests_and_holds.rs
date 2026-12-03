//! The rhythm of the tonal parts (docs/ROUNDTRIP.md, section 14): the CC0 fixture `rests-and-holds` has a bass with
//! rests and held notes, a pad holding two chords a bar and a plucked riff between them. Rendered with its stems (drums;
//! the bass; the pad and the riff) and treated as audio that is not a render, the recovered bass starts its notes on
//! the original's steps (onset F at least 0.8 on the bar it plays most) and writes rests and holds, where reading the
//! stem by pitch step by step wrote a note on every voiced step.
//!
//! Needs a built `beatscript` (set BEATSCRIPT_CLI, or build it in this workspace), and the recovery with the sound fit
//! takes minutes, so it is `#[ignore]`d:
//!
//!     cargo test --release -p beatscript-round -- --ignored --nocapture

use beatscript_round::beatscript::BeatscriptCli;
use beatscript_round::recover::{recover_song, Channel, Options};

const FIXTURE: &str = include_str!("../fixtures/rests-and-holds.beatscript");
const DECK_B: &str = "deck B: bass bass_p inst=sub-bass len=1 | harmony pad_p inst=warm-pad | melody riff_p inst=bright-pluck len=1";

fn stems(cli: &BeatscriptCli) -> Vec<Channel> {
    let drums = FIXTURE.replace(&format!("{DECK_B}\n"), "");
    let bass = FIXTURE.replace("deck A: kick kick_p | hihat hat_p\n", "").replace(DECK_B, "deck B: bass bass_p inst=sub-bass len=1");
    let other = FIXTURE.replace("deck A: kick kick_p | hihat hat_p\n", "").replace(DECK_B, "deck B: harmony pad_p inst=warm-pad | melody riff_p inst=bright-pluck len=1");
    [("drums", drums), ("bass", bass), ("other", other)]
        .into_iter()
        .map(|(name, t)| Channel { name: name.into(), pcm: cli.render(&t).unwrap_or_else(|e| panic!("{name}: {e}\n{t}")), roles: Channel::roles_for(name) })
        .collect()
}

/// Every bass bar the program writes (a `let bass_*` or a bass part written in place), as the steps that start a note.
fn bass_bars(text: &str) -> Vec<Vec<usize>> {
    let mut out = Vec::new();
    for line in text.lines() {
        let l = line.trim();
        if l.starts_with('#') {
            continue;
        }
        let terms: Vec<&str> = if let Some(r) = l.strip_prefix("let bass_") {
            r.split_once('=').map(|x| x.1.split_whitespace().collect()).unwrap_or_default()
        } else if let Some(i) = l.find(" bass ").or_else(|| l.find(":bass ")) {
            l[i + 6..].split_whitespace().collect()
        } else {
            continue;
        };
        if terms.len() < 16 || terms[0].starts_with("bass_") || terms[0].starts_with('<') {
            continue;
        }
        out.push((0..16).filter(|s| terms[*s] != "~").collect());
    }
    out
}

fn onset_f(a: &[usize], b: &[usize]) -> f64 {
    let hit = a.iter().filter(|x| b.contains(x)).count() as f64;
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    2.0 * hit / (a.len() + b.len()) as f64
}

#[test]
#[ignore = "needs a built beatscript and takes minutes: cargo test --release -p beatscript-round -- --ignored"]
fn tonal_rhythm_follows_the_stems() {
    let bin = BeatscriptCli::find_bin();
    if !bin.exists() {
        eprintln!("no beatscript at {} (build it or set BEATSCRIPT_CLI): skipping", bin.display());
        return;
    }
    let dir = std::env::temp_dir().join(format!("beatscript-round-rests-{}", std::process::id()));
    let cli = BeatscriptCli::new(bin, &dir).unwrap();
    let mix = cli.render(FIXTURE).unwrap();
    let chans = stems(&cli);
    let opts = Options { perceptual: true, verbose: true, jobs: 3, ..Options::default() };
    let rep = recover_song(chans, &mix, &cli, &opts, None).unwrap();
    eprintln!("{}", rep.text);
    for (n, j) in &rep.judged {
        eprintln!("judge {n}: {}", j.text());
    }
    // the truth's steps in the recovered grid's frame: the grid is the beat tracker's, and a first downbeat a few steps
    // off the original's bar line moves every part alike (what is tested here is the parts' rhythm against that grid)
    let step = 15.0 / rep.bpm;
    let shift = ((rep.origin / step).round() as i64).rem_euclid(16) as usize;
    eprintln!("first downbeat {:.3} s: the original's steps move by {shift}", rep.origin);
    let truth: Vec<usize> = [0usize, 6, 8, 11, 14].iter().map(|s| (s + 16 - shift) % 16).collect();
    let bars = bass_bars(&rep.text);
    assert!(!bars.is_empty(), "no bass written:\n{}", rep.text);
    let best = bars.iter().map(|b| onset_f(b, &truth)).fold(0.0, f64::max);
    eprintln!("bass bars (note starts): {bars:?}; best onset F against {truth:?}: {best:.2}");
    assert!(best >= 0.8, "the bass's notes start on the original's steps: {bars:?} against {truth:?}");
    assert!(rep.text.lines().any(|l| l.contains("bass") && l.contains('^')), "the bass holds a note to the next (`^`):\n{}", rep.text);
    let _ = std::fs::remove_dir_all(&dir);
}
