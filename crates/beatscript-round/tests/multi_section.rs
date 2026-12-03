//! Structure discovery on a render (docs/ROUNDTRIP.md, section 10): render the CC0 example `multi-arrange`
//! (intro 2 bars, build 2, a 4-bar drop played twice, outro 2: 14 bars), recover a program from the audio alone,
//! and the sections must fall where the original's do, in its order, with the intro and the outro (the same bars)
//! recovered as one section played twice.
//!
//! Needs a built `beatscript` and takes minutes, so it is `#[ignore]`d:
//!
//!     cargo test --release -p beatscript-round -- --ignored --nocapture

use beatscript_round::beatscript::BeatscriptCli;
use beatscript_round::recover::{recover, Options};

#[test]
#[ignore = "needs a built beatscript and takes minutes: cargo test --release -p beatscript-round -- --ignored"]
fn multi_arrange_sections() {
    let bin = BeatscriptCli::find_bin();
    if !bin.exists() {
        eprintln!("no beatscript at {} (build it or set BEATSCRIPT_CLI): skipping", bin.display());
        return;
    }
    let dir = std::env::temp_dir().join(format!("beatscript-round-sections-{}", std::process::id()));
    let beatscript = BeatscriptCli::new(bin, &dir).unwrap();
    let original = include_str!("../../../examples/beatscript/multi-arrange.beatscript");

    let audio = beatscript.render(original).unwrap();
    let mut opts = Options::default();
    opts.jobs = 3;
    opts.verbose = true;
    let rep = recover(&audio, &beatscript, &opts, Some(original)).unwrap();
    eprintln!("{}", rep.text);

    assert!(rep.exact, "a render is recognised as one");
    assert_eq!(rep.bars, 14);
    let spans: Vec<(usize, usize)> = rep.sections.iter().map(|s| (s.start, s.end)).collect();
    // intro | build | drop drop | outro: the drop's two plays may be one section or two
    let joined = vec![(0, 2), (2, 4), (4, 12), (12, 14)];
    let split = vec![(0, 2), (2, 4), (4, 8), (8, 12), (12, 14)];
    assert!(spans == joined || spans == split, "sections {spans:?}");
    let names: Vec<&str> = rep.sections.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names.first(), names.last(), "intro and outro are the same bars: {names:?}");
    assert!(rep.text.starts_with("#! beatscript 2\n"));
    assert!(rep.text.contains("\narrange "));
    for s in &rep.sections {
        assert!(s.scores.mean() > 0.95, "section {} bars {}-{}: {}", s.name, s.start + 1, s.end, s.scores.text());
    }
    let _ = std::fs::remove_dir_all(&dir);
}
