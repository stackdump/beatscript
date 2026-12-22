//! The timeline view as the hosts build it (beatscript_api::view, docs/BEATSCRIPT.md "The timeline view"): its length is check's
//! (one rule, `Compiled::report_bars` and `report_seconds`), a `gen@` program draws the same bytes in the booth's call and the
//! page's, and a program that borrows a stored one draws where the host knows that program (the page), and nowhere else (the
//! booth). The known programs are one process-wide table, so the story that tells them is one test.

mod support;

use std::path::{Path, PathBuf};

use beatscript_api::{check_json, known, view};
use support::*;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn programs_in(rel: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = std::fs::read_dir(root().join(rel))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "beatscript"))
        .map(|p| (format!("{rel}/{}", p.file_name().unwrap().to_string_lossy()), std::fs::read_to_string(&p).unwrap()))
        .collect();
    out.sort();
    out
}

/// The view's `song_bars` and `seconds` are what `check` reports, for every CC0 program the booth's call draws.
#[test]
fn the_views_length_and_seconds_are_checks() {
    let mut drawn = 0;
    let mut all = programs_in("examples/beatscript");
    all.extend(programs_in("examples"));
    all.extend(programs_in("site/examples"));
    all.extend(corpus());
    for (name, text) in all {
        let r = parse(&check_json(&text));
        let Ok(v) = view::view(&text) else { continue };
        assert!(b(&r, "ok"), "{name}: the view draws what check refuses");
        assert_eq!(v.cid, s(&r, "cid"), "{name}");
        let bars = get(&r, "song_bars").as_i64().filter(|&b| b > 0);
        assert_eq!(v.song_bars.map(i64::from), bars, "{name}: song_bars");
        assert_eq!(v.plays_on, bars.is_none(), "{name}");
        let secs = get(&r, "seconds").as_f64();
        assert_eq!(v.seconds, if v.plays_on { None } else { secs }, "{name}: seconds");
        assert!(v.extent >= v.song_bars.unwrap_or(1), "{name}: the drawing holds the song");
        drawn += 1;
    }
    assert!(drawn > 60, "{drawn} programs drawn");
}

/// CORE-7 and BSAPP-2: the same text, the same view, in the booth's call and the page's; a program that borrows a stored one by
/// CID draws on the page once the page knows that program, and never in the booth (which knows none).
#[test]
fn the_page_and_the_booth_draw_one_view_and_the_page_draws_what_its_check_accepts() {
    known::forget_all();
    // a generated program: both install the seeded generator, so both draw it, byte for byte
    let gen = "#! beatscript 2\ntempo 128\nkey c\nlet bed = gen@2 techno seed=42 section=drop part=bass\nsection groove 4 bars {\n  deck A: bass bed\n}\narrange groove\n";
    let booth = view::view(gen).expect("the booth draws a gen@ program").to_json();
    assert_eq!(view::view_known(gen).expect("the page draws it").to_json(), booth);
    assert!(b(&parse(&check_json(gen)), "ok"));

    // borrowed-by-name (CC0) names the drop of hand-dubstep-140 v2 by its CID (its BeatScript 1 one: know() keeps both), and the
    // bass of a gen@1 seed
    let stored = djlive::check(&read("site/examples/hand-dubstep-140-v2.beatscript")).compiled.expect("hand-dubstep-140 v2 checks");
    let text = read("examples/beatscript/borrowed-by-name.beatscript");
    let named = [stored.cid.clone(), djlive::compile::renamed_cid(&stored.text)];
    assert!(named.iter().any(|c| text.contains(&format!("use {c}.drop as hook"))), "borrowed-by-name borrows hand-dubstep-140 v2 by its CID: {named:?}");
    // the page knows nothing yet: its check and its view say the program is not here, at the same place
    let r = parse(&check_json(&text));
    assert!(!b(&r, "ok"));
    let e = view::view_known(&text).unwrap_err();
    assert!(djlive::env::is_not_here(&e.message), "{e}");
    // told the program (what `/api/programs/<cid>` answers), the check passes and the view draws it
    known::know(&stored.cid, &stored.text).unwrap();
    let r = parse(&check_json(&text));
    assert!(b(&r, "ok"), "{}", r.js_stringified());
    let v = view::view_known(&text).expect("the page draws what its check accepts");
    assert_eq!(v.cid, s(&r, "cid"));
    assert_eq!(v.song_bars.map(i64::from), Some(n(&r, "song_bars")));
    let names: Vec<&str> = v.sections.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["intro", "hook", "intro@2", "hook"], "the second intro is the one `~ walk_* rot 2` turns");
    assert!(v.lanes.iter().any(|l| l.id == "A.bass"), "{:?}", v.lanes);
    // its tempo map (the second a tapped bar starts at) comes from the same check
    let c = view::checked_known(&text).unwrap();
    assert_eq!(djlive::view::of(&c), v);
    assert_eq!(c.tempo_map().seconds_at_f(8.0), 8.0 * 240.0 / 140.0);
    // the booth knows no programs: no view, whatever the page was told
    assert!(djlive::env::is_not_here(&view::view(&text).unwrap_err().message));
    // a program that borrows nothing: the page's view is the booth's
    let plain = read("site/examples/hand-dubstep-140-v2.beatscript");
    assert_eq!(view::view_known(&plain).unwrap().to_json(), view::view(&plain).unwrap().to_json());
    known::forget_all();
    assert!(view::view_known(&text).is_err());
}
