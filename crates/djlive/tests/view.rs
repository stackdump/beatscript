//! The timeline view (djlive::view, docs/BEATSCRIPT.md "The timeline view"): goldens for three CC0 programs, the same bytes for
//! a reformatted copy (the view is a function of the CID), a section played twice, a program that plays on, `every` chips and
//! their cap, private samples, and the ruler step and tap snap at their edges. `BEATSCRIPT_BLESS=1 cargo test -p djlive --test
//! view` rewrites the goldens (tests/fixtures/view/*.json).

mod common;

use common::{reformat, Rng};
use djlive::view::{ruler_step, snap_bar, view, View, MAX_REPEATS, PLAYS_ON_BARS, SCHEMA};

/// The goldens: CC0 programs of this repo (a name, the file from the workspace root).
const GOLDENS: [(&str, &str); 3] = [
    // placed parts, a part mute chip
    ("placed", "examples/beatscript/placed.beatscript"),
    // an audio value (stems, cc0) on a deck, cue points, a looped arrange, filter ramps
    ("audio-stems", "examples/beatscript/audio-stems.beatscript"),
    // a private sample on the loop row routed to the vocoder, def calls, placed parts
    ("acid-chant", "crates/beatscript-api/tests/timeline/acid-chant.bs"),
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
    let dir = root().join("examples/beatscript");
    let mut out: Vec<(String, String)> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "beatscript"))
        .map(|p| (p.file_name().unwrap().to_string_lossy().into_owned(), std::fs::read_to_string(&p).unwrap()))
        .filter(|(_, t)| djlive::check(t).ok())
        .collect();
    out.sort();
    out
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
    let keys = ["\"cid\"", "\"version\"", "\"tempo\"", "\"song_bars\"", "\"plays_on\"", "\"loops\"", "\"sections\"", "\"lanes\"", "\"blocks\"", "\"chips\""];
    let at: Vec<usize> = keys.iter().map(|k| j.find(k).unwrap_or_else(|| panic!("no {k}"))).collect();
    assert!(at.windows(2).all(|w| w[0] < w[1]), "keys out of order: {j}");
    assert!(j.contains("{\"name\":\"intro\",\"play\":0,\"start\":0,\"bars\":8}"), "{j}");
    assert!(j.contains("\"lanes\":[{\"id\":"), "{j}");
    // an audio lane is its deck (timeline.rs gives it no role): `A`, as beatscript.app labels it
    assert!(j.contains("{\"id\":\"A.eden\",\"kind\":\"audio\",\"label\":\"A\",\"target\":\"A\",\"role\":null,\"inst\":null,\"route\":null}"), "{j}");
    assert!(!j.contains("NaN") && !j.contains("Infinity"), "{j}");
    // a tempo with a fraction prints as JS prints it
    assert!(j.contains("\"tempo\":133.47,"), "{j}");
    // a program with no tempo says null
    assert!(ok("deck A: kick x ~ x ~\n").to_json().contains("\"tempo\":null,"));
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
    assert_eq!((v.song_bars, v.plays_on, v.loops), (32, false, false));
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
    // and every example that checks, written out again token by token with other whitespace, comments and spellings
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
    assert_eq!((v.song_bars, v.plays_on), (16, false));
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
}

#[test]
fn a_program_that_plays_on_is_drawn_in_its_window() {
    let v = ok("tempo 120\ndeck A: kick x ~ x ~\ndeck B: bass a1 ~ c2 ~\n");
    assert!(v.plays_on);
    assert_eq!(v.song_bars, PLAYS_ON_BARS);
    assert!(v.sections.is_empty());
    assert_eq!(v.section_at(0.0), None);
    // a part that plays the whole song (0 bars in check's report) fills the window
    assert!(v.blocks.iter().all(|b| (b.start, b.bars) == (0, PLAYS_ON_BARS)), "{:?}", v.blocks);
    assert!(v.to_json().contains("\"song_bars\":16,\"plays_on\":true,"));
    // something placed says how far to draw (beatscript.app's Timeline does the same): past the window, or short of it
    let w = ok("tempo 120\ndeck A: kick x ~ x ~\nat bar 20: master: filter lp 800\n");
    assert_eq!((w.plays_on, w.song_bars), (true, 20));
    assert_eq!(w.chips[0].at, [20.0]);
    assert!(w.blocks.iter().all(|b| b.bars == 20), "{:?}", w.blocks);
    let n = ok("tempo 120\ndeck A: kick x ~ x ~\nat bar 5 for 2 bars: master: filter lp 800\n");
    assert_eq!((n.plays_on, n.song_bars), (true, 7));
    // a song that ends is not played on
    let s = ok("tempo 120\nsection verse 4 bars {\n  deck A: kick x ~ x ~\n}\narrange verse\n");
    assert_eq!((s.plays_on, s.song_bars), (false, 4));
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
    let cases = [(64.0, 1), (32.0, 1), (31.9, 2), (16.0, 2), (15.0, 4), (8.0, 4), (7.9, 8), (4.0, 8), (2.0, 16), (1.0, 32), (0.5, 64), (0.1, 64), (1e-9, 64), (f64::INFINITY, 1)];
    for (px, step) in cases {
        assert_eq!(ruler_step(px), step, "{px} px a bar");
        if step < 64 {
            assert!(f64::from(step) * px >= 32.0);
        }
    }
    // no width to speak of: the widest step, never a panic or a loop
    for px in [0.0, -1.0, -0.0, f64::NAN, f64::NEG_INFINITY] {
        assert_eq!(ruler_step(px), 64, "{px}");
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
