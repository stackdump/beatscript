//! Rung 1 of docs/ROUNDTRIP.md: render first-beat, recover a program from the audio alone, and it must be the
//! same song (`same_as`), sample identical when rendered, with the original's own CID (in BeatScript 2).
//!
//! Needs a built `beatscript` (`cargo build --release -p beatscript-cli`, or `$BEATSCRIPT_CLI`) and takes a few minutes (hundreds of
//! renders), so it is `#[ignore]`d:
//!
//!     cargo test --release -p beatscript-round -- --ignored --nocapture

use beatscript_round::beatscript::{self, BeatscriptCli};
use beatscript_round::recover::{recover, Options};

#[test]
#[ignore = "needs a built beatscript and takes minutes: cargo test --release -p beatscript-round -- --ignored"]
fn first_beat_round_trips() {
    let bin = BeatscriptCli::find_bin();
    if !bin.exists() {
        eprintln!("no beatscript at {} (build it or set BEATSCRIPT_CLI): skipping", bin.display());
        return;
    }
    let dir = std::env::temp_dir().join(format!("beatscript-round-test-{}", std::process::id()));
    let beatscript = BeatscriptCli::new(bin, &dir).unwrap();
    let original = include_str!("../fixtures/first-beat.beatscript");

    // The audio is all the recovery sees; the program text is only the answer key.
    let audio = beatscript.render(original).unwrap();
    let mut opts = Options::default();
    opts.jobs = 3;
    opts.verbose = true;
    let rep = recover(&audio, &beatscript, &opts, Some(original)).unwrap();
    eprintln!("{}", rep.text);

    let l0 = rep.l0.clone().expect("a render is judged by its samples");
    assert!(l0.identical(), "L0: {l0:?}");
    let (same, diff) = rep.same_as.clone().unwrap();
    assert!(same, "L1: {diff:?}");
    // The recovery is written in BeatScript 2 and the fixture in BeatScript 1: the same program has a CID in each,
    // and check gives the other one as renamed_cid.
    let (ok_a, cid_a, _) = beatscript::check_cids(&rep.text).unwrap();
    let (ok_b, _, renamed_b) = beatscript::check_cids(original).unwrap();
    assert!(ok_a && ok_b);
    assert_eq!(cid_a, renamed_b, "the recovered program is the original program");
    assert!(rep.text.starts_with("#! beatscript 2\n"));
    let _ = std::fs::remove_dir_all(&dir);
}
