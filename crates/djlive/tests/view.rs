//! The timeline view (djlive::view, docs/BEATSCRIPT.md "The timeline view"): goldens for five CC0 programs, the same bytes for
//! a reformatted copy and for the raw and the canonical text of every CC0 program (the view is a function of the CID), a section
//! played twice, a program that plays on, the drawing's extent past the song, the tempo and the song's seconds, `every` chips
//! (whole and finer than a bar) and their cap, a ramp's length, private samples, and the ruler step, the tap snap, the section
//! and the playhead at their edges; the program's clock (both ways through the tempo map, a song that loops going round, the
//! status words) against check and the view on every CC0 program. `BEATSCRIPT_BLESS=1 cargo test -p djlive --test view` rewrites the goldens
//! (tests/fixtures/view/*.json).

mod common;

use common::{reformat, Rng};
use djlive::view::{ruler_step, snap_bar, view, Clock, View, CLOCK_SCHEMA, MAX_REPEATS, PLAYS_ON_BARS, RULER_MAX_STEP, RULER_MIN_PX, SCHEMA};

/// The goldens: CC0 programs of this repo (a name, the file from the workspace root).
const GOLDENS: [(&str, &str); 5] = [
    // placed parts, a part mute chip
    ("placed", "examples/beatscript/placed.beatscript"),
    // an audio value (stems, cc0) on a deck, cue points, a looped arrange, filter ramps
    ("audio-stems", "examples/beatscript/audio-stems.beatscript"),
    // a private sample on the loop row routed to the vocoder, def calls, placed parts
    ("acid-chant", "crates/beatscript-api/tests/timeline/acid-chant.bs"),
    // time words finer than a bar: `every 1/2 bar from 1`, a ramp `over 2 beats`, `at bar 7 beat 5/2`
    ("timing", "examples/beatscript/timing.beatscript"),
    // a program that plays on, with `every 1/16 bar` (capped at MAX_REPEATS)
    ("follow", "examples/beatscript/follow.beatscript"),
];

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn ok(src: &str) -> View {
    view(src).unwrap_or_else(|e| panic!("no view: {e}\n{src}"))
}

/// Every example that checks with nothing to look names up in (a `gen@`, an `import` or a stored program needs a host).
fn examples() -> Vec<(String, String)> {
    examples_in("examples/beatscript")
}

fn examples_in(rel: &str) -> Vec<(String, String)> {
    let dir = root().join(rel);
    let mut out: Vec<(String, String)> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "beatscript"))
        .map(|p| (format!("{rel}/{}", p.file_name().unwrap().to_string_lossy()), std::fs::read_to_string(&p).unwrap()))
        .filter(|(_, t)| djlive::check(t).ok())
        .collect();
    out.sort();
    out
}

/// Every CC0 program of the repo that checks with no host: examples/beatscript, examples/, site/examples and the goldens.
fn every_cc0_program() -> Vec<(String, String)> {
    let mut all = examples_in("examples/beatscript");
    all.extend(examples_in("examples"));
    all.extend(examples_in("site/examples"));
    all.extend(GOLDENS.iter().map(|(n, r)| (n.to_string(), read(r))));
    all
}

#[test]
fn golden_views() {
    let bless = std::env::var("BEATSCRIPT_BLESS").is_ok();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/view");
    std::fs::create_dir_all(&dir).unwrap();
    for (name, rel) in GOLDENS {
        let want = format!("{}\n", ok(&read(rel)).to_json());
        let path = dir.join(format!("{name}.json"));
        if bless {
            std::fs::write(&path, &want).unwrap();
            continue;
        }
        let have = std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("{}: no golden; run with BEATSCRIPT_BLESS=1", path.display()));
        assert_eq!(have, want, "{name}: the view changed (BEATSCRIPT_BLESS=1 cargo test -p djlive --test view rewrites the goldens)");
    }
}

#[test]
fn the_json_has_its_keys_in_order_and_says_null_never_nan() {
    let j = ok(&read(GOLDENS[1].1)).to_json();
    assert!(j.starts_with(&format!("{{\"schema\":\"{SCHEMA}\",\"cid\":\"z")), "{j}");
    let keys = ["\"cid\"", "\"version\"", "\"tempo\"", "\"tempo_changes\"", "\"song_bars\"", "\"seconds\"", "\"extent\"", "\"plays_on\"", "\"loops\"", "\"sections\"", "\"lanes\"", "\"blocks\"", "\"chips\""];
    let at: Vec<usize> = keys.iter().map(|k| j.find(k).unwrap_or_else(|| panic!("no {k}"))).collect();
    assert!(at.windows(2).all(|w| w[0] < w[1]), "keys out of order: {j}");
    assert!(j.contains("{\"name\":\"intro\",\"play\":0,\"start\":0,\"bars\":8}"), "{j}");
    assert!(j.contains("\"lanes\":[{\"id\":"), "{j}");
    // an audio lane is its deck (timeline.rs gives it no role): `A`, as beatscript.app labels it
    assert!(j.contains("{\"id\":\"A.eden\",\"kind\":\"audio\",\"label\":\"A\",\"target\":\"A\",\"role\":null,\"inst\":null,\"route\":null}"), "{j}");
    assert!(!j.contains("NaN") && !j.contains("Infinity"), "{j}");
    // a tempo with a fraction prints as JS prints it
    assert!(j.contains("\"tempo\":133.47,"), "{j}");
    // a program with no tempo says null, and no seconds (check says none: the decks keep their own)
    assert!(ok("deck A: kick x ~ x ~\nend at bar 4\n").to_json().contains("\"tempo\":null,\"tempo_changes\":false,\"song_bars\":4,\"seconds\":null,\"extent\":4,"));
    // nothing an editor needs: no span, line or column, no diagnostics
    for k in ["\"span\"", "\"line\"", "\"col\"", "\"diagnostics\"", "\"text\""] {
        assert!(!j.contains(k), "{k} in the view: {j}");
    }
}

#[test]
fn the_goldens_say_what_check_says() {
    let v = ok(&read(GOLDENS[2].1));
    let c = djlive::check(&read(GOLDENS[2].1)).compiled.unwrap();
    assert_eq!(v.cid, c.cid);
    assert_eq!(v.cid, djlive::program_cid(&c.text));
    assert_eq!(v.version, 2);
    assert_eq!(v.tempo, Some(136.0));
    assert_eq!((v.song_bars, v.extent, v.plays_on, v.loops), (Some(32), 32, false, false));
    assert_eq!((v.tempo_changes, v.seconds), (false, Some(56.471)), "32 bars at 136, to the millisecond, as check says");
    assert_eq!(v.seconds, c.report_seconds());
    let secs: Vec<(&str, u32, u32, u32)> = v.sections.iter().map(|s| (s.name.as_str(), s.play, s.start, s.bars)).collect();
    assert_eq!(secs, [("intro", 0, 0, 8), ("chant", 1, 8, 8), ("drop", 2, 16, 16)]);
    // the lanes are timeline.rs's, in its order, each labelled
    let lanes: Vec<(&str, &str, &str)> = v.lanes.iter().map(|l| (l.id.as_str(), l.kind, l.label.as_str())).collect();
    assert_eq!(lanes[0], ("B.bass", "part", "B · bass · acid"));
    assert!(lanes.contains(&("row.vox_a", "audio", "row · vox_a · → vocoder")), "{lanes:?}");
    assert!(lanes.contains(&("ctl.master", "control", "master")), "{lanes:?}");
    assert_eq!(v.lanes.len(), c.timeline.lanes.len());
    assert_eq!(v.blocks.len(), c.timeline.blocks.len());
    assert_eq!(v.chips.len(), c.timeline.chips.len());
    // the placed bass: two blocks of the drop's play
    let bass: Vec<(u32, u32, u32, &str)> = v.blocks.iter().filter(|b| b.lane == "B.bass").map(|b| (b.play, b.start, b.bars, b.label.as_str())).collect();
    assert_eq!(bass, [(0, 0, 8, "bass acid_a inst=acid"), (1, 8, 8, "bass acid_a inst=acid"), (2, 16, 8, "bass acid_b inst=acid"), (2, 24, 8, "bass acid_a inst=acid")]);
    // blocks lane by lane, in lane order, by start within a lane
    let order: Vec<usize> = v.blocks.iter().map(|b| v.lanes.iter().position(|l| l.id == b.lane).unwrap()).collect();
    assert!(order.windows(2).all(|w| w[0] <= w[1]), "{order:?}");
    assert!(v.blocks.windows(2).all(|w| w[0].lane != w[1].lane || w[0].start <= w[1].start));
    // the mute chip of the drop: at its bar, for 2 bars
    let mute = v.chips.iter().find(|c| c.call == "mute").unwrap();
    assert_eq!((mute.lane.as_str(), mute.at.as_slice(), mute.bars), ("ctl.A", &[28.0][..], Some(2.0)));
    assert_eq!(mute.label, "at bar 12 for 2 bars: deck A: mute kick");
}

#[test]
fn a_private_sample_is_its_name_and_private_never_its_text() {
    let v = ok(&read(GOLDENS[2].1));
    let vox: Vec<&djlive::view::VBlock> = v.blocks.iter().filter(|b| b.lane == "row.vox_a").collect();
    assert_eq!(vox.len(), 2);
    for b in vox {
        assert!(b.private);
        assert_eq!(b.label, "vox_a · private");
    }
    assert!(v.blocks.iter().filter(|b| b.lane != "row.vox_a").all(|b| !b.private));
    // a stems set that says it is cc0 is no secret
    let s = ok(&read(GOLDENS[1].1));
    let eden: Vec<&djlive::view::VBlock> = s.blocks.iter().filter(|b| b.lane == "A.eden").collect();
    assert_eq!(eden.len(), 3);
    assert!(eden.iter().all(|b| !b.private && b.label.contains("eden")), "{eden:?}");
    // the same sample with no licence (a local file's default, restricted-private) is private; with an open one it is not, even
    // in a restricted program
    let prog = |tag: &str| {
        format!("#! beatscript 2\nuse restricted\ntempo 120\nsample vox from \"sha256:{}\"{tag} else bright-pluck\nsection verse 4 bars {{\n  row: clip vox\n  deck A: kick x ~ x ~\n}}\narrange verse\n", "b".repeat(64))
    };
    for (tag, private) in [("", true), (" license restricted-private", true), (" license cc0", false), (" license cc-by", false), (" license all-rights-reserved", false)] {
        let v = ok(&prog(tag));
        let b = v.blocks.iter().find(|b| b.lane == "row.vox").unwrap_or_else(|| panic!("no row lane: {v:?}"));
        assert_eq!(b.private, private, "{tag:?}");
        assert_eq!(b.label == "vox · private", private, "{tag:?}: {}", b.label);
    }
    // a spoken sample is no asset (say.rs): its clip is drawn as written, never as private
    let say = ok(&read("examples/beatscript/say-phonon-140.beatscript"));
    let hands = say.blocks.iter().find(|b| b.lane == "row.hands").expect("the spoken clip's row");
    assert!(!hands.private && hands.label.starts_with("row: clip hands"), "{hands:?}");
}

#[test]
fn a_reformatted_copy_has_the_same_view_byte_for_byte() {
    // by hand: spacing, comments, header lines, a blank line
    let src = read(GOLDENS[0].1);
    let messy = src.replace("deck A: kick x ~ x ~\n", "deck A:   kick   x ~ x ~     # four on the floor, nearly\n\n").replace("tempo 124\n", "#! name: placed again\ntempo   124   # moderato\n");
    assert_ne!(messy, src);
    assert_eq!(ok(&messy).to_json(), ok(&src).to_json());
    // and every example that checks, written out again token by token with other whitespace, comments and spellings (the raw
    // and canonical text of every CC0 program: the_raw_and_the_canonical_text_have_one_view_and_one_check_would_not_do)
    let mut rng = Rng(0x5eed_7171_0000_0001);
    for (name, text) in examples().into_iter().chain(GOLDENS.iter().map(|(n, r)| (n.to_string(), read(r)))) {
        let want = ok(&text).to_json();
        for _ in 0..2 {
            let again = reformat(&text, &mut rng);
            let Ok(v) = view(&again) else { panic!("{name}: the reformatted copy does not check\n{again}") };
            assert_eq!(v.to_json(), want, "{name}: a reformatted copy has another view\n{again}");
        }
    }
}

/// CORE-1: the raw text and its canonical text have one view, byte for byte, for every CC0 program; and a view built from the raw
/// text's own check would not be that view (a block's label is the text at its span), which is why `view` checks the canonical
/// text again when it is given another text.
#[test]
fn the_raw_and_the_canonical_text_have_one_view_and_one_check_would_not_do() {
    let mut would_differ = Vec::new();
    for (name, text) in every_cc0_program() {
        let raw = djlive::check(&text).compiled.unwrap();
        let v = ok(&text);
        assert_eq!(v.to_json(), ok(&raw.text).to_json(), "{name}: the raw and the canonical text have other views");
        assert_eq!(v, djlive::view::of(&djlive::check(&raw.text).compiled.unwrap()), "{name}");
        if djlive::view::of(&raw).to_json() != v.to_json() {
            would_differ.push(name);
        }
    }
    // labels as the source spells them: `e(4,16)`, `x?`, against the canonical `e(4, 16)`, `x?0.5`
    assert!(!would_differ.is_empty(), "one check of the raw text would do: view() could skip its second check");
    let src = "deck A: kick e(4,16) | hihat ~ x ~ x?\n";
    let first = djlive::view::of(&djlive::check(src).compiled.unwrap());
    let v = ok(src);
    assert_eq!(first.blocks[0].label, "kick e(4,16)");
    assert_eq!(v.blocks[0].label, "kick e(4, 16)");
    assert_eq!(v.blocks[1].label, "hihat ~ x ~ x?0.5");
}

#[test]
fn the_view_is_the_same_every_time() {
    for (name, text) in examples() {
        let (a, b) = (ok(&text), ok(&text));
        assert_eq!(a, b, "{name}");
        assert_eq!(a.to_json(), b.to_json(), "{name}");
        // and its CID is check's
        assert_eq!(a.cid, djlive::check(&text).compiled.unwrap().cid, "{name}");
    }
}

#[test]
fn a_section_played_twice_is_two_plays() {
    let src = "#! beatscript 2\ntempo 120\nsection verse 4 bars {\n  deck A: kick x ~ x ~\n}\nsection hook 8 bars {\n  deck A: kick x x x x | snare ~ x ~ x\n}\narrange verse hook verse\n";
    let v = ok(src);
    let secs: Vec<(&str, u32, u32, u32)> = v.sections.iter().map(|s| (s.name.as_str(), s.play, s.start, s.bars)).collect();
    assert_eq!(secs, [("verse", 0, 0, 4), ("hook", 1, 4, 8), ("verse", 2, 12, 4)]);
    assert_eq!((v.song_bars, v.extent, v.plays_on), (Some(16), 16, false));
    let kick: Vec<(&str, u32, u32, u32)> = v.blocks.iter().filter(|b| b.lane == "A.kick").map(|b| (b.section.as_str(), b.play, b.start, b.bars)).collect();
    assert_eq!(kick, [("verse", 0, 0, 4), ("hook", 1, 4, 8), ("verse", 2, 12, 4)]);
    // section_at: the first section holding the bar
    assert_eq!(v.section_at(0.0).map(|s| s.play), Some(0));
    assert_eq!(v.section_at(3.99).map(|s| s.play), Some(0));
    assert_eq!(v.section_at(4.0).map(|s| s.play), Some(1));
    assert_eq!(v.section_at(12.5).map(|s| (s.name.as_str(), s.play)), Some(("verse", 2)));
    assert_eq!(v.section_at(16.0), None, "past the end");
    assert_eq!(v.section_at(-0.5), None);
    assert_eq!(v.section_at(f64::NAN), None);
    assert_eq!(v.section_at(f64::INFINITY), None);
    // section_index: the same section, as its index (a shell marks that row)
    assert_eq!((v.section_index(0.0), v.section_index(4.0), v.section_index(12.5), v.section_index(16.0), v.section_index(f64::NAN)), (Some(0), Some(1), Some(2), None, None));
    // the playhead: held to the song (16 bars); a tap snaps within it
    assert_eq!((v.playhead(3.5), v.playhead(16.0), v.playhead(40.0), v.playhead(-1.0), v.playhead(f64::NAN), v.playhead(f64::INFINITY)), (3.5, 16.0, 16.0, 0.0, 0.0, 16.0));
    assert_eq!((v.snap(3.5), v.snap(40.0), v.snap(-1.0)), (3, 15, 0));
}

#[test]
fn a_program_that_plays_on_is_drawn_in_its_window() {
    let v = ok("tempo 120\ndeck A: kick x ~ x ~\ndeck B: bass a1 ~ c2 ~\n");
    assert!(v.plays_on);
    // it has no length: the song's bars and seconds say so; the drawing is the window
    assert_eq!((v.song_bars, v.seconds, v.extent), (None, None, PLAYS_ON_BARS));
    assert!(v.sections.is_empty());
    assert_eq!(v.section_at(0.0), None);
    // a part that plays the whole song (0 bars in check's report) fills the window
    assert!(v.blocks.iter().all(|b| (b.start, b.bars) == (0, PLAYS_ON_BARS)), "{:?}", v.blocks);
    assert!(v.to_json().contains("\"tempo\":120,\"tempo_changes\":false,\"song_bars\":null,\"seconds\":null,\"extent\":16,\"plays_on\":true,"), "{}", v.to_json());
    // the playhead goes round the drawing; a tap snaps within it
    assert_eq!((v.playhead(17.5), v.playhead(16.0), v.playhead(3.0), v.playhead(f64::INFINITY)), (1.5, 0.0, 3.0, 0.0));
    assert_eq!(v.snap(99.0), 15);
    // something placed past the window draws further, its own bar included; something short of it leaves the window
    let w = ok("tempo 120\ndeck A: kick x ~ x ~\nat bar 20: master: filter lp 800\n");
    assert_eq!((w.plays_on, w.song_bars, w.extent), (true, None, 21));
    assert_eq!(w.chips[0].at, [20.0]);
    assert!(w.blocks.iter().all(|b| b.bars == 21), "{:?}", w.blocks);
    let n = ok("tempo 120\ndeck A: kick x ~ x ~\nat bar 5 for 2 bars: master: filter lp 800\n");
    assert_eq!((n.plays_on, n.extent), (true, PLAYS_ON_BARS));
    // a song that ends is not played on
    let s = ok("tempo 120\nsection verse 4 bars {\n  deck A: kick x ~ x ~\n}\narrange verse\n");
    assert_eq!((s.plays_on, s.song_bars, s.extent, s.seconds), (false, Some(4), 4, Some(8.0)));
}

/// The song's length and the drawing's are two things (CORE-9): a chip placed past the end of an arranged song is drawn, and the
/// song is still as long as its arrangement (what a host takes for its length).
#[test]
fn a_chip_past_the_songs_end_is_drawn_and_the_song_keeps_its_length() {
    let v = ok("tempo 120\nsection verse 4 bars {\n  deck A: kick x ~ x ~\n}\narrange verse\nat bar 10: master: filter lp 800\nat bar 2 for 20 bars: master: delay 0.2\n");
    assert_eq!((v.song_bars, v.seconds, v.plays_on), (Some(4), Some(8.0), false));
    assert_eq!(v.extent, 22, "the delay holds to bar 22");
    let at: Vec<(&str, &[f64], Option<f64>)> = v.chips.iter().map(|c| (c.call.as_str(), c.at.as_slice(), c.bars)).collect();
    assert_eq!(at, [("filter", &[10.0][..], None), ("delay", &[2.0][..], Some(20.0))]);
    assert!(v.chips.iter().all(|c| c.at.iter().all(|&a| a < f64::from(v.extent))), "every chip is inside the drawing");
    // a chip alone past the end: its bar is drawn (bars 0 to 10)
    let one = ok("tempo 120\nsection verse 4 bars {\n  deck A: kick x ~ x ~\n}\narrange verse\nat bar 10: master: filter lp 800\n");
    assert_eq!((one.song_bars, one.extent), (Some(4), 11));
    // the blocks are the song's: the drawing does not stretch them
    assert!(one.blocks.iter().all(|b| b.start + b.bars <= 4), "{:?}", one.blocks);
    // the playhead stops at the song's end, not the drawing's
    assert_eq!(one.playhead(9.0), 4.0);
}

/// `tempo` is the one tempo a song plays at; `tempo_changes` says it moves; `seconds` is check's, through the tempo map.
#[test]
fn the_tempo_is_one_number_or_says_it_moves() {
    let steady = ok("tempo 124\nsection main 8 bars {\n  deck A: kick x ~ x ~\n}\narrange main\n");
    assert_eq!((steady.tempo, steady.tempo_changes, steady.seconds), (Some(124.0), false, Some(15.484)));
    // a section's own tempo: no one tempo, and the seconds go through the map (4 bars at 120, 4 at 60)
    let moves = ok("tempo 120\nsection verse 4 bars {\n  deck A: kick x ~ x ~\n}\nsection ballad 4 bars {\n  tempo 60\n  deck A: kick x ~ x ~\n}\narrange verse ballad\n");
    assert_eq!((moves.tempo, moves.tempo_changes, moves.song_bars, moves.seconds), (None, true, Some(8), Some(24.0)));
    // a curve
    let curve = ok("tempo 100 -> 130 over 8 bars\nsection main 8 bars {\n  deck A: kick x ~ x ~\n}\narrange main\n");
    assert_eq!((curve.tempo, curve.tempo_changes), (None, true));
    let c = djlive::check("tempo 100 -> 130 over 8 bars\nsection main 8 bars {\n  deck A: kick x ~ x ~\n}\narrange main\n").compiled.unwrap();
    assert_eq!(curve.seconds, c.report_seconds());
    assert_eq!(curve.seconds, Some((c.tempo_map().total_seconds(8u32) * 1000.0).round() / 1000.0));
    // no tempo at all: the host's clock, and no seconds
    let none = ok("section main 8 bars {\n  deck A: kick x ~ x ~\n}\narrange main\n");
    assert_eq!((none.tempo, none.tempo_changes, none.song_bars, none.seconds), (None, false, Some(8), None));
}

#[test]
fn every_chips_repeat_to_their_sections_end_and_are_capped() {
    // inside a section: from its first repeat (`every 2 bars` fires 2 bars in) to the end of its play, the next play of the same
    // section on its own
    let src = "tempo 120\nsection verse 8 bars {\n  deck A: kick x ~ x ~\n  every 2 bars: master: filter lp 800\n}\nsection hook 4 bars {\n  deck A: kick x x x x\n}\narrange verse hook verse\n";
    let v = ok(src);
    let at: Vec<&[f64]> = v.chips.iter().filter(|c| c.call == "filter").map(|c| c.at.as_slice()).collect();
    assert_eq!(at, [&[2.0, 4.0, 6.0][..], &[14.0, 16.0, 18.0][..]]);
    // outside every section: to the song's end
    let g = ok("tempo 120\nsection verse 8 bars {\n  deck A: kick x ~ x ~\n}\narrange verse verse\nevery 4 bars from 2: master: delay 0.2\n");
    let d = g.chips.iter().find(|c| c.call == "delay").unwrap();
    assert_eq!(d.at, [2.0, 6.0, 10.0, 14.0]);
    // a long song with `every 1 bars` stops at MAX_REPEATS
    let long = "tempo 120\nsection verse 128 bars {\n  deck A: kick x ~ x ~\n  every 1 bars: master: filter lp 800\n}\narrange verse\n";
    let l = ok(long);
    let c = l.chips.iter().find(|c| c.call == "filter").unwrap();
    assert_eq!(c.at.len(), MAX_REPEATS);
    assert!(c.at.windows(2).all(|w| w[1] - w[0] == 1.0), "{:?}", c.at);
    assert!(c.at[MAX_REPEATS - 1] < 127.0, "stopped by the cap, not the section's end");
    // a chip with no `every` is one mark
    assert!(ok(&read(GOLDENS[0].1)).chips.iter().all(|c| c.at.len() == 1));
}

/// A step finer than a bar repeats by itself (BSAPP-14): `every 2 beats` every half bar, `every 1/16 bar` every sixteenth, capped;
/// check's report still says the whole bars it always said (`every: 1`).
#[test]
fn every_chips_finer_than_a_bar_repeat_by_their_own_step() {
    let half = "tempo 120\nsection verse 4 bars {\n  deck A: kick x ~ x ~\n  every 2 beats from 1: master: delay 0.2\n}\nsection hook 4 bars {\n  deck A: kick x x x x\n}\narrange verse hook\n";
    let v = ok(half);
    let d = v.chips.iter().find(|c| c.call == "delay").unwrap();
    assert_eq!(d.at, [1.0, 1.5, 2.0, 2.5, 3.0, 3.5], "every half bar from bar 1 to the verse's end");
    let c = djlive::check(half).compiled.unwrap();
    let ch = c.timeline.chips.iter().find(|c| c.call == "delay").unwrap();
    assert_eq!((ch.every, ch.step), (Some(1), Some(0.5)), "the report keeps its whole bars; the view has the step");
    assert!(c.timeline.to_json(&c.text).js_stringified().contains("\"every\":1,"), "check's report is unchanged");
    // a sixteenth of a bar, in a program that plays on: from its first sixteenth, capped at MAX_REPEATS (it was one mark)
    let f = ok(&read("examples/beatscript/follow.beatscript"));
    let r = f.chips.iter().find(|c| c.call == "reverb").unwrap();
    assert_eq!(r.at.len(), MAX_REPEATS);
    assert!(r.at.iter().enumerate().all(|(k, &x)| x == (k + 1) as f64 / 16.0), "{:?}", r.at);
    // timing.beatscript: `every 1/2 bar from 1` in the drop (bars 4 to 12): bar 5, 5.5 ... 11.5
    let t = ok(&read("examples/beatscript/timing.beatscript"));
    let lv = t.chips.iter().find(|c| c.call == "level").unwrap();
    assert_eq!(lv.at.first().copied(), Some(5.0));
    assert_eq!(lv.at.last().copied(), Some(11.5));
    assert!(lv.at.windows(2).all(|w| w[1] - w[0] == 0.5), "{:?}", lv.at);
}

/// A ramp's chip lasts its `over` (a `for` wins where a line has both).
#[test]
fn a_ramp_chip_lasts_its_over() {
    let v = ok("tempo 120\nsection main 8 bars {\n  deck A: kick x ~ x ~\n  master: filter lp 300 -> 2k over 8 bars\n  at bar 2: master: reverb 0.1 -> 0.7 over 2 beats\n  at bar 4 for 1 bars: master: delay 0.1 -> 0.5 over 2 bars\n  at bar 6: master: level 0.5\n}\narrange main\n");
    let bars: Vec<(&str, Option<f64>)> = v.chips.iter().map(|c| (c.call.as_str(), c.bars)).collect();
    assert_eq!(bars, [("filter", Some(8.0)), ("reverb", Some(0.5)), ("delay", Some(1.0)), ("level", None)]);
    let t = ok(&read("examples/beatscript/timing.beatscript"));
    assert_eq!(t.chips.iter().find(|c| c.call == "filter").map(|c| c.bars), Some(Some(0.5)), "`over 2 beats`");
}

#[test]
fn a_text_that_does_not_check_has_no_view_and_says_where() {
    let e = view("tempo 120\ndeck A: kick x ~ x ~\ndeck B: bass a1 inst=\n").unwrap_err();
    assert_eq!(e.line, 3, "{e}");
    assert!(e.col > 0, "{e}");
    assert!(e.to_string().starts_with("3:"), "{e}");
    assert!(view("").is_ok() || view("").is_err(), "an empty text never panics");
}

#[test]
fn the_ruler_steps_by_powers_of_two_so_labels_have_room() {
    // the steps a song of a few hundred bars uses are as they were: 1, 2, 4 ... 64
    let cases = [(64.0, 1), (32.0, 1), (31.9, 2), (16.0, 2), (15.0, 4), (8.0, 4), (7.9, 8), (4.0, 8), (2.0, 16), (1.0, 32), (0.5, 64), (f64::INFINITY, 1)];
    for (px, step) in cases {
        assert_eq!(ruler_step(px), step, "{px} px a bar");
        assert!(f64::from(step) * px >= RULER_MIN_PX);
    }
    // a long song on a narrow strip goes on doubling (AND-1): 128, 256 ... never labels closer than 32 px
    assert_eq!((ruler_step(0.25), ruler_step(0.1), ruler_step(0.01)), (128, 512, 4096));
    assert_eq!(ruler_step(1e-9), RULER_MAX_STEP, "the widest step");
    assert_eq!(RULER_MAX_STEP, 1 << 31);
    // any length a u32 counts, on any strip 64 px wide or more: labels at least 32 px apart, and few of them
    for bars in [1u32, 16, 64, 100, 1824, 100_000, 1 << 24, i32::MAX as u32, u32::MAX] {
        for width in [64.0, 120.0, 390.0, 800.0, 1440.0, 2252.0] {
            let px = width / f64::from(bars);
            let step = ruler_step(px);
            assert!(f64::from(step) * px >= RULER_MIN_PX, "{bars} bars on {width} px: step {step}");
            let labels = f64::from(bars) / f64::from(step);
            assert!(labels <= width / RULER_MIN_PX + 1.0, "{bars} bars on {width} px: {labels} labels");
        }
    }
    // no width to speak of: the widest step, never a panic or a loop
    for px in [0.0, -1.0, -0.0, f64::NAN, f64::NEG_INFINITY] {
        assert_eq!(ruler_step(px), RULER_MAX_STEP, "{px}");
    }
}

#[test]
fn a_tap_snaps_to_its_bars_start_inside_the_song() {
    assert_eq!(snap_bar(0.0, 48), 0);
    assert_eq!(snap_bar(0.99, 48), 0);
    assert_eq!(snap_bar(1.0, 48), 1);
    assert_eq!(snap_bar(46.5, 48), 46);
    assert_eq!(snap_bar(47.0, 48), 47);
    assert_eq!(snap_bar(47.999, 48), 47);
    // beyond the end: the last bar
    assert_eq!(snap_bar(48.0, 48), 47);
    assert_eq!(snap_bar(1e12, 48), 47);
    assert_eq!(snap_bar(f64::INFINITY, 48), 47);
    // before the start, or no number: the first
    assert_eq!(snap_bar(-0.5, 48), 0);
    assert_eq!(snap_bar(-1e12, 48), 0);
    assert_eq!(snap_bar(f64::NEG_INFINITY, 48), 0);
    assert_eq!(snap_bar(f64::NAN, 48), 0);
    // a song of one bar, or of none
    assert_eq!(snap_bar(5.0, 1), 0);
    assert_eq!(snap_bar(5.0, 0), 0);
    assert_eq!(snap_bar(f64::NAN, 0), 0);
    assert_eq!(snap_bar(3.7, u32::MAX), 3);
}

/// A `gen@` call needs the seeded generator, which djlive does not hold: with none installed (this process installs none) the
/// view refuses it, as `check` does. The hosts install it (beatscript_api::view, the booth's call and the page's), so a `gen@`
/// program draws the same everywhere (crates/beatscript-api/tests/view.rs).
#[test]
fn a_gen_program_needs_the_hosts_generator() {
    let gen = "#! beatscript 2\ntempo 128\nkey c\nlet bed = gen@2 techno seed=42 section=drop part=bass\nsection groove 4 bars {\n  deck A: bass bed\n}\narrange groove\n";
    assert!(!djlive::check(gen).ok());
    assert!(view(gen).is_err());
}

fn clock(src: &str) -> Clock {
    let chk = djlive::check(src);
    let msgs: Vec<String> = chk.diagnostics.iter().map(|d| d.message.clone()).collect();
    Clock::of(&chk.compiled.unwrap_or_else(|| panic!("it does not check: {msgs:?}\n{src}")))
}

/// 4 bars at 120 (2 s a bar), then a section of 4 at 60 (4 s a bar).
const TWO_TEMPOS: &str = "tempo 120\nsection verse 4 bars {\n  deck A: kick x ~ x ~\n}\nsection ballad 4 bars {\n  tempo 60\n  deck A: kick x ~ x ~\n}\narrange verse ballad\n";

/// The clock turns the song's bars into seconds and back on the tempo map (a section's own tempo), says the status words a
/// position line reads, the tempo at a second, the bars a render of so many seconds holds and the bars a play of so many takes.
#[test]
fn the_clock_is_the_tempo_map_both_ways() {
    let c = clock(TWO_TEMPOS);
    assert_eq!([c.seconds_at(4.0), c.seconds_at(5.0), c.seconds_at(4.5), c.seconds_at(0.0), c.seconds_at(-1.0), c.seconds_at(f64::NAN)], [8.0, 12.0, 10.0, 0.0, 0.0, 0.0]);
    assert_eq!([c.bar_at(12.0), c.bar_at(10.0), c.bar_at(1.0), c.bar_at(0.0), c.bar_at(-3.0), c.bar_at(f64::NAN), c.bar_at(f64::INFINITY)], [5.0, 4.5, 0.5, 0.0, 0.0, 0.0, 0.0]);
    // a time a hair before a beat (a media clock's rounding of a seek) is on it; a beat's length before it is not
    assert_eq!(c.bar_at(12.0 - 5e-5), 5.0);
    assert!(c.bar_at(12.0 - 2e-4) < 5.0);
    assert_eq!([c.bpm_at(1.0), c.bpm_at(9.0), c.bpm_at(0.0)], [120.0, 60.0, 120.0]);
    // a render capped at 10 s holds 4 bars (the fifth ends at 12 s); at 24 s, all 8
    assert_eq!([c.bars_in(10.0), c.bars_in(24.0), c.bars_in(8.0), c.bars_in(0.0)], [4, 8, 4, 0]);
    // a play of 8 s is 4 bars, of 10 s the bar line after it, 5; nothing is 1
    assert_eq!([c.bars_for(8.0), c.bars_for(10.0), c.bars_for(0.0), c.bars_for(f64::NAN)], [4, 5, 1, 1]);
    // the status words: the section, the bar in it and its length; held to the bars there are
    let st = |t: f64, bars: u32| c.status_at(t, bars).to_json();
    assert_eq!(st(0.0, 8), r#"{"song_bar":1,"section":"verse","section_bar":1,"section_bars":4}"#);
    assert_eq!(st(9.5, 8), r#"{"song_bar":5,"section":"ballad","section_bar":1,"section_bars":4}"#);
    assert_eq!(st(12.0, 8), r#"{"song_bar":6,"section":"ballad","section_bar":2,"section_bars":4}"#, "bar 6 starts at 12 s");
    assert_eq!(st(24.0, 8), r#"{"song_bar":8,"section":"ballad","section_bar":4,"section_bars":4}"#, "the end is the last bar");
    assert_eq!(st(24.0, 0), st(24.0, 8), "0: the song's bars");
    assert_eq!(st(9.5, 3), r#"{"song_bar":3,"section":"verse","section_bar":3,"section_bars":4}"#, "a render of 3 bars");
    // a program with no sections: the bars, or none for one that plays on
    let flat = clock("tempo 120\ndeck A: kick x ~ x ~\n");
    assert_eq!(flat.status_at(5.0, 16).to_json(), r#"{"song_bar":3,"song_bars":16}"#);
    assert_eq!(flat.status_at(5.0, 0).to_json(), r#"{"song_bar":3}"#);
    // one tempo: a bar's start is that bar exactly, whatever the floating point (bar 41 at 140 is not 159.99999999999997 beats)
    let fixed = clock("tempo 140\nsection main 68 bars {\n  deck A: kick x ~ x ~\n}\narrange main\n");
    assert_eq!(fixed.run_beat((40.0 * 240.0) / 140.0), 160.0);
    assert_eq!(fixed.bar_at((40.0 * 240.0) / 140.0 - 2e-5), 40.0);
    assert_eq!(fixed.seconds_at(68.0), (68.0 * 240.0) / 140.0);
    // a program that says no tempo plays at 120, as the render plays it
    let none = clock("section main 8 bars {\n  deck A: kick x ~ x ~\n}\narrange main\n");
    assert_eq!((none.seconds_at(8.0), none.bar_at(3.0), none.bpm_at(3.0)), (16.0, 1.5, 120.0));
}

/// A song that loops goes round its tempo map each pass, as the runtime plays it: the runtime's bar counts on, the song's does
/// not, and the tempo at a second is the one of that pass.
#[test]
fn the_runtimes_count_goes_round_a_song_that_loops() {
    // one pass: 2 bars at 120 (4 s) and 2 at 60 (8 s), 12 s
    let src = "tempo 120\nsection verse 2 bars {\n  deck A: kick x ~ x ~\n}\nsection ballad 2 bars {\n  tempo 60\n  deck A: kick x ~ x ~\n}\narrange verse ballad\nloop\n";
    let c = clock(src);
    assert_eq!([c.run_seconds(4.0), c.run_seconds(5.0), c.run_seconds(6.5), c.run_seconds(8.0)], [12.0, 14.0, 18.0, 24.0]);
    assert_eq!([c.run_bar(12.0), c.run_bar(14.0), c.run_bar(18.0), c.run_bar(24.0 - 5e-5)], [4.0, 5.0, 6.5, 8.0]);
    assert_eq!([c.run_beat(14.0), c.bpm_at(14.0), c.bpm_at(20.0)], [20.0, 120.0, 60.0], "the second pass starts at 120 again");
    assert_eq!(c.bars_for(13.0), 5, "a play of 13 s ends on the bar line after it, in the second pass");
    // the song's count does not go round: past its end the last tempo holds
    assert_eq!([c.seconds_at(5.0), c.bar_at(14.0)], [16.0, 4.5]);
    // a song that does not loop: the runtime's count is the song's
    let once = clock(TWO_TEMPOS);
    for x in [0.5, 4.0, 7.25, 11.0] {
        assert_eq!(once.run_seconds(x), once.seconds_at(x));
    }
    for t in [1.0, 9.0, 23.0, 40.0] {
        assert_eq!(once.run_bar(t), once.bar_at(t));
    }
}

/// On every CC0 program: the song's length on the clock is check's seconds, every bar's start is that bar both ways (and in the
/// status words), and the status words' sections are the view's.
#[test]
fn every_programs_clock_agrees_with_check_and_its_view() {
    let mut timed = 0;
    for (name, src) in every_cc0_program() {
        let c = djlive::check(&src).compiled.unwrap();
        let k = Clock::of(&c);
        let v = ok(&src);
        let Some(bars) = v.song_bars else { continue };
        // check's seconds: the bars it plays (an `end` cuts the song short), one pass
        if let Some(secs) = v.seconds {
            let played = f64::from(c.end.map_or(bars, |e| e.min(bars)));
            assert!((k.seconds_at(played) - secs).abs() < 0.002, "{name}: {} against check's {secs}", k.seconds_at(played));
            timed += 1;
        }
        for b in 0..bars.min(300) {
            let t = k.seconds_at(f64::from(b));
            assert!((k.bar_at(t) - f64::from(b)).abs() < 1e-9, "{name}: bar {b} at {t} s is {}", k.bar_at(t));
            let st = k.status_at(t + 0.001, bars);
            assert_eq!(st.song_bar, b + 1, "{name}: bar {}", b + 1);
            let want = v.section_at(f64::from(b)).map(|s| (s.name.clone(), b + 1 - s.start, s.bars));
            assert_eq!(st.section, want, "{name}: bar {}", b + 1);
        }
    }
    assert!(timed >= 10, "{timed} programs timed");
}

/// The clock's answers at a spread of bars and seconds (bars and seconds as bits, so "the same" is to the last digit).
fn answers(c: &Clock, bars: u32) -> Vec<String> {
    let mut out = Vec::new();
    let end = f64::from(bars.max(16));
    let secs = c.run_seconds(end * 2.0).max(1.0);
    for i in 0..=200 {
        let x = end * 2.0 * f64::from(i) / 200.0;
        let t = secs * f64::from(i) / 200.0;
        out.push(format!(
            "{i}: {} {} {} {} {} {} {} {} {} {} {}",
            c.seconds_at(x).to_bits(),
            c.run_seconds(x).to_bits(),
            c.bar_at(t).to_bits(),
            c.run_bar(t).to_bits(),
            c.run_beat(t).to_bits(),
            c.bpm_at(t).to_bits(),
            c.bars_in(t),
            c.bars_for(t),
            c.status_at(t, 0).to_json(),
            c.status_at(t, bars / 2).to_json(),
            c.tempo().map_or(0, f64::to_bits),
        ));
    }
    for x in [-1.0, f64::NAN, f64::INFINITY, 1e12] {
        out.push(format!("{} {} {} {}", c.seconds_at(x).to_bits(), c.bar_at(x).to_bits(), c.run_bar(x).to_bits(), c.bars_for(x)));
    }
    out
}

/// A clock built where it is not read (a Worker) is handed on as its data, and the clock that data rebuilds answers everything
/// the same, to the bit, on every CC0 program and on each kind of tempo (a curve of each shape, a section's own tempo, a timed
/// tempo, a song that loops, none): without the program, and without a check.
#[test]
fn a_clocks_data_rebuilds_the_same_clock() {
    let mut progs = every_cc0_program();
    for (i, shape) in ["", " exp", " log", " s-curve", " step 4"].iter().enumerate() {
        progs.push((format!("curve{i}"), format!("tempo 100 -> 130 over 6 bars{shape}\nsection main 8 bars {{\n  deck A: kick x ~ x ~\n}}\narrange main\n")));
    }
    progs.push(("two-tempos".into(), TWO_TEMPOS.into()));
    progs.push(("two-tempos-loop".into(), format!("{TWO_TEMPOS}loop\n")));
    progs.push(("timed".into(), "tempo 120\nat bar 3 beat 2: tempo 90 -> 140 over 3/2 bar log\ndeck A: kick x ~ x ~\nend at bar 9\n".into()));
    progs.push(("no-tempo".into(), "section main 8 bars {\n  deck A: kick x ~ x ~\n}\narrange main\n".into()));
    progs.push(("plays-on".into(), "tempo 133\ndeck A: kick x ~ x ~\n".into()));
    let mut moving = 0;
    for (name, src) in progs {
        let chk = djlive::check(&src);
        let Some(c) = chk.compiled else { panic!("{name} does not check: {:?}", chk.diagnostics.iter().map(|d| d.message.clone()).collect::<Vec<_>>()) };
        let k = Clock::of(&c);
        let data = k.data();
        assert!(data.starts_with(&format!("{{\"schema\":\"{CLOCK_SCHEMA}\",\"tempos\":[")), "{name}: {data}");
        let back = Clock::from_data(&data).unwrap_or_else(|e| panic!("{name}: {e}\n{data}"));
        assert_eq!(back.data(), data, "{name}: the data of the rebuilt clock is the same");
        let bars = c.report_bars().unwrap_or(16);
        assert_eq!(answers(&back, bars), answers(&k, bars), "{name}");
        // its one tempo is the view's
        let v = djlive::view::of(&c);
        assert_eq!(k.tempo(), v.tempo, "{name}");
        if v.tempo_changes {
            moving += 1;
        }
    }
    assert!(moving >= 8, "{moving} programs whose tempo moves");
    // data that is not a clock's says so
    for bad in ["", "{}", "[1]", r#"{"schema":"beatscript.timeline-view/1"}"#, r#"{"schema":"beatscript.clock/1","tempos":[{"at":"1/0","from":120,"to":120,"over":"0/1","shape":"linear"}],"song_bars":null,"loops":false,"sections":[]}"#, r#"{"schema":"beatscript.clock/1","tempos":[{"at":"0/1","from":120,"to":120,"over":"0/1","shape":"wobble"}],"song_bars":null,"loops":false,"sections":[]}"#, r#"{"schema":"beatscript.clock/1","tempos":[],"song_bars":2.5,"loops":false,"sections":[]}"#] {
        assert!(Clock::from_data(bad).is_err(), "{bad}");
    }
    // the clock of a program that says no tempo: 120 a bar of 2 s, no one tempo, from data that names no tempo at all
    let none = Clock::from_data(r#"{"schema":"beatscript.clock/1","tempos":[],"song_bars":8,"loops":false,"sections":[]}"#).unwrap();
    assert_eq!((none.seconds_at(8.0), none.tempo(), none.bpm_at(3.0)), (16.0, None, 120.0));
}
