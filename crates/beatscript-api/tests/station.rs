//! Radio: stations (docs/beatscript/radio.md), with the seeded generator installed:
//! - determinism: the same station and position give the same track CID (and expanded CID) twice, through the library and
//!   through the JSON answer;
//! - retuning a knob keeps position N, and tempo, key and forms keep the walk;
//! - every track of a chapter and every segue checks clean, in every form, in a dense genre and a sparse one;
//! - the segue is a cross with its own CID, unlike either track's;
//! - a set steps a generator call with `next`;
//! - the example station checks.
//!
//! The listen numbers (locality: a neighbour's tracks are measurably close) are crates/beatscript-cli/src/radio_listen.rs.

use beatscript_api::generate::GENERATOR_VERSION;
use djengine::json::JsonValue;
use djlive::diag::Severity;

const RADIO: &str = "tempo 128\nkey am\nstation {\n  from gen@2 techno seed=42\n  next seed=~\n  forms seeded passacaglia rondo fugue\n}\n";

fn env() -> djlive::env::Env<'static> {
    beatscript_api::web_env().env()
}

fn check(src: &str) -> djlive::compile::Check {
    beatscript_api::generate::install();
    djlive::compile::check_with(src, &env())
}

/// The warnings and errors of a check (not its notes).
fn complaints(c: &djlive::compile::Check) -> Vec<String> {
    c.diagnostics.iter().filter(|d| d.severity != Severity::Info).map(|d| format!("{:?}: {}", d.severity, d.message)).collect()
}

fn ask(req: &str) -> JsonValue {
    let v = JsonValue::parse(&beatscript_api::station_json(req)).expect("the answer is JSON");
    assert_eq!(v.get("ok").and_then(JsonValue::as_bool), Some(true), "{req}\n{}", v.js_stringified());
    v
}

fn req(station: &str, more: &str) -> String {
    format!("{{\"station\": {}{more}}}", JsonValue::str(station).js_stringified())
}

fn s<'a>(v: &'a JsonValue, path: &[&str]) -> &'a str {
    let mut at = v;
    for p in path {
        at = match p.parse::<usize>() {
            Ok(i) => &at.as_array().expect("an array")[i],
            Err(_) => at.get(p).unwrap_or_else(|| panic!("no {p} in {}", at.js_stringified())),
        };
    }
    at.as_str().unwrap_or_else(|| panic!("{path:?} is no string"))
}

#[test]
fn a_station_program_checks_and_compiles_to_its_track_0() {
    let c = check(RADIO);
    assert!(complaints(&c).is_empty(), "{:#?}", complaints(&c));
    let comp = c.compiled.expect("it compiles");
    assert_eq!(comp.text, RADIO, "the canonical text is the station's");
    let report = comp.station.as_ref().expect("a station report");
    assert_eq!(report.tracks.len(), 4, "the first chapter, one track of each form");
    assert!(report.segue.is_some());
    assert_eq!(comp.tempo, Some(128.0));
    // it plays its track 0: the generator's techno seed 42 at 128 in A minor
    let t0 = djlive::station::read(RADIO).unwrap().track(0).unwrap();
    let alone = check(&t0.text).compiled.expect("track 0 compiles");
    assert_eq!(comp.song_bars(), alone.song_bars());
    let note = c.diagnostics.iter().find(|d| d.severity == Severity::Info && d.message.starts_with("station techno")).expect("the station's note");
    assert!(note.message.contains("forms seeded passacaglia rondo fugue"), "{}", note.message);
    // the report in the check answer
    let rep = beatscript_api::check_report(RADIO);
    assert_eq!(rep.get("ok").and_then(JsonValue::as_bool), Some(true));
    // a station that does not say its tempo and key has the from call's own
    let plain = check("station {\n  from gen@2 house seed=7\n}\n");
    assert!(complaints(&plain).is_empty(), "{:#?}", complaints(&plain));
    let st = plain.compiled.unwrap().station.unwrap().station;
    assert!(st.tempo.is_none() && st.key.is_none(), "the station says neither: {st:?}");
    assert!(st.tempo_heard().is_some() && st.key_heard().is_some(), "its tracks play at the from call's own: {st:?}");
    // the station's CID is of its text as written, in the check and in the answer
    let plain_src = "station {\n  from gen@2 house seed=7\n}\n";
    assert_eq!(st.cid(), djlive::station::read(plain_src).unwrap().cid());
    let a = ask(&req(plain_src, ", \"n\": 2"));
    assert_eq!(s(&a, &["station", "cid"]), st.cid());
    assert!(s(&a, &["tracks", "0", "text"]).starts_with(&format!("#! station: {} track 2\n", st.cid())));
    // a notch of the tempo it does not say turns the from call's own, and writes it
    let up = ask(&req(plain_src, ", \"retune\": {\"tempo\": \"+1\"}"));
    let t = up.get("station").unwrap().get("tempo").and_then(JsonValue::as_f64).unwrap();
    assert_eq!(t, st.tempo_heard().unwrap() + 2.0);
    assert!(s(&up, &["station", "text"]).starts_with(&format!("tempo {}", t as i64)));
}

#[test]
fn every_form_of_a_chapter_and_every_segue_checks_clean_in_a_dense_and_a_sparse_genre() {
    let now = "tempo 128\nkey am\nstation {\n  from gen@2 techno seed=42\n  next seed=~\n  forms seeded passacaglia rondo fugue\n}\n".replace("gen@2", &format!("gen@{GENERATOR_VERSION}"));
    let sparse = now.replace("techno", "jazz");
    for station in [
        now.as_str(),
        sparse.as_str(),
        "tempo 126\nkey dm\nstation {\n  from gen@2 house seed=7\n  forms seeded passacaglia canon rondo fugue theme-and-variations cross\n}\n",
        "station {\n  from gen@2 ambient seed=11\n  next seed=~\n  forms seeded passacaglia canon rondo fugue theme-and-variations cross\n}\n",
        "station {\n  from gen@2 trap seed=3\n  next seed=+5\n  forms cross fugue\n}\n",
    ] {
        let c = check(station);
        assert!(complaints(&c).is_empty(), "{station}\n{:#?}", complaints(&c));
        let st = djlive::station::read(station).unwrap().with_defaults().unwrap();
        for t in st.tracks(0, st.forms.len() as u64 + 1).unwrap() {
            let ct = check(&t.text);
            assert!(complaints(&ct).is_empty(), "track {} {}\n{}\n{:#?}", t.n, t.form, t.text, complaints(&ct));
        }
        for n in [0u64, 1, 5] {
            let sg = st.segue(n).unwrap();
            let cs = check(&sg.text);
            assert!(complaints(&cs).is_empty(), "segue {n}\n{}\n{:#?}", sg.text, complaints(&cs));
        }
    }
}

/// The radio tunes to any genre on the latest generator, so every form and a segue must compile in every one (a rondo of an arp
/// the generator does not write did not, in ten genres).
#[test]
fn every_form_checks_clean_in_every_genre_on_the_latest_generator() {
    let genres = beatscript_api::generate::genres();
    let broken: Vec<String> = std::thread::scope(|sc| {
        let hands: Vec<_> = genres.chunks(genres.len().div_ceil(8)).map(|gs| sc.spawn(move || {
            let mut bad = Vec::new();
            for g in gs {
                let st = djlive::station::read(&format!("station {{\n  from gen@{GENERATOR_VERSION} {g} seed=42\n  next seed=~\n  forms seeded passacaglia canon rondo fugue theme-and-variations cross\n}}\n"));
                let st = st.unwrap().with_defaults().unwrap();
                let mut texts: Vec<(String, String)> = st.tracks(0, 7).unwrap().into_iter().map(|t| (t.form, t.text)).collect();
                texts.push(("segue".into(), st.segue(3).unwrap().text));
                bad.extend(texts.iter().filter_map(|(f, t)| complaints(&check(t)).iter().find(|c| c.starts_with("Error")).map(|c| format!("{g} {f}: {c}"))));
            }
            bad
        })).collect();
        hands.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    assert!(genres.len() >= 23 && broken.is_empty(), "{broken:#?}");
}

#[test]
fn position_n_is_the_same_track_twice_through_the_json_answer() {
    let a = ask(&req(RADIO, ", \"n\": 9, \"count\": 2, \"check\": true"));
    let b = ask(&req(RADIO, ", \"n\": 9, \"count\": 2, \"check\": true"));
    assert_eq!(a.js_stringified(), b.js_stringified(), "the same answer twice");
    assert_eq!(s(&a, &["station", "cid"]), djlive::station::read(RADIO).unwrap().cid());
    let t = djlive::station::read(RADIO).unwrap().track(9).unwrap();
    assert_eq!(s(&a, &["tracks", "0", "cid"]), t.cid);
    assert_eq!(a.get("tracks").unwrap().as_array().unwrap()[0].get("n").and_then(JsonValue::as_f64), Some(9.0));
    // the expanded CID (the written-out program) is the same twice too, and is not the recipe's
    let e = s(&a, &["tracks", "0", "check", "expanded_cid"]);
    assert_eq!(e, s(&b, &["tracks", "0", "check", "expanded_cid"]));
    assert_ne!(e, t.cid);
    for i in 0..2 {
        let ok = a.get("tracks").unwrap().as_array().unwrap()[i].get("check").unwrap().get("ok").and_then(JsonValue::as_bool);
        assert_eq!(ok, Some(true), "track {}", 9 + i);
    }
    // the same request with whitespace and comments in the station: the same station, the same tracks
    let spaced = format!("# radio\n{}", RADIO.replace("from gen@2", "from   gen@2"));
    let c = ask(&req(&spaced, ", \"n\": 9, \"count\": 2"));
    assert_eq!(s(&c, &["tracks", "0", "cid"]), t.cid);
    assert_eq!(s(&c, &["station", "cid"]), s(&a, &["station", "cid"]));
}

#[test]
fn retuning_keeps_position_n() {
    let n = 6;
    let base = ask(&req(RADIO, &format!(", \"n\": {n}")));
    let base_seed = base.get("tracks").unwrap().as_array().unwrap()[0].get("seed").and_then(JsonValue::as_f64).unwrap();
    for (knob, v, walk_kept) in [("tempo", "\"+1\"", true), ("key", "\"-1\"", true), ("forms", "\"+1\"", true), ("seed", "\"+1\"", false), ("step", "\"+1\"", false), ("tempo", "140", true)] {
        let r = ask(&req(RADIO, &format!(", \"n\": {n}, \"retune\": {{\"{knob}\": {v}}}")));
        assert_eq!(r.get("n").and_then(JsonValue::as_f64), Some(n as f64), "{knob}");
        let t = &r.get("tracks").unwrap().as_array().unwrap()[0];
        assert_eq!(t.get("n").and_then(JsonValue::as_f64), Some(n as f64), "{knob} keeps the position");
        assert_ne!(s(&r, &["station", "cid"]), s(&base, &["station", "cid"]), "{knob}: another station");
        assert_ne!(s(&r, &["tracks", "0", "cid"]), s(&base, &["tracks", "0", "cid"]), "{knob}: another track");
        let seed = t.get("seed").and_then(JsonValue::as_f64).unwrap();
        assert_eq!(seed == base_seed, walk_kept, "{knob}: the walk kept or moved");
        // the retuned station's own text gives the same track at n
        let again = ask(&req(s(&r, &["station", "text"]), &format!(", \"n\": {n}")));
        assert_eq!(s(&again, &["tracks", "0", "cid"]), s(&r, &["tracks", "0", "cid"]), "{knob}: the tuned station is a station");
    }
    // a locked knob is refused; the neighbours never turn one
    let v = JsonValue::parse(&beatscript_api::station_json(&req(RADIO, ", \"retune\": {\"tempo\": \"+1\"}, \"locks\": [\"tempo\"]"))).unwrap();
    assert_eq!(v.get("ok").and_then(JsonValue::as_bool), Some(false));
    assert!(s(&v, &["error"]).contains("locked"));
    let nb = ask(&req(RADIO, ", \"n\": 3, \"neighbours\": true, \"locks\": [\"key\", \"seed\"]"));
    let list = nb.get("neighbours").unwrap().as_array().unwrap();
    assert!(!list.is_empty());
    for x in list {
        let k = x.get("knob").and_then(JsonValue::as_str).unwrap();
        assert!(k != "key" && k != "seed", "{k} is locked");
        assert_eq!(x.get("track").unwrap().get("n").and_then(JsonValue::as_f64), Some(3.0), "{k}");
    }
}

#[test]
fn the_segue_is_a_cross_with_its_own_cid_and_checks_clean() {
    let a = ask(&req(RADIO, ", \"n\": 4, \"count\": 2, \"segue\": true, \"check\": true"));
    let segs = a.get("segues").unwrap().as_array().unwrap();
    assert_eq!(segs.len(), 2);
    let sg = &segs[0];
    assert_eq!(sg.get("form").and_then(JsonValue::as_str), Some("cross"));
    assert_eq!(sg.get("from").and_then(JsonValue::as_f64), Some(4.0));
    let cid = sg.get("cid").and_then(JsonValue::as_str).unwrap();
    assert!(cid.starts_with('z'));
    for t in a.get("tracks").unwrap().as_array().unwrap() {
        assert_ne!(t.get("cid").and_then(JsonValue::as_str), Some(cid), "the segue is its own program");
    }
    let chk = sg.get("check").unwrap();
    assert_eq!(chk.get("ok").and_then(JsonValue::as_bool), Some(true), "{}", chk.js_stringified());
    assert_eq!(chk.get("errors").unwrap().as_array().unwrap().len(), 0);
    assert_ne!(chk.get("expanded_cid").and_then(JsonValue::as_str), Some(cid));
    // its text, checked here, is clean, and twice the same
    let text = sg.get("text").and_then(JsonValue::as_str).unwrap();
    assert!(text.contains("arrange from template(cross, @"), "{text}");
    let c = check(text);
    assert!(complaints(&c).is_empty(), "{:#?}", complaints(&c));
    assert_eq!(c.compiled.unwrap().cid, cid);
    assert_eq!(djlive::station::read(RADIO).unwrap().segue(4).unwrap().cid, cid);
}

#[test]
fn a_set_steps_a_generator_call_with_next() {
    let src = "set {\n  play gen@2 techno seed=42\n  mix 16 bars with crossfade\n  next seed=+1\n  mix 8 bars with echo_out\n  next seed=~\n}\n";
    let c = check(src);
    assert!(complaints(&c).is_empty(), "{:#?}", complaints(&c));
    let comp = c.compiled.unwrap();
    let set = comp.set.expect("a set report");
    assert_eq!(set.tracks.len(), 3);
    let notes: Vec<&str> = c.diagnostics.iter().filter(|d| d.message.starts_with("next: ")).map(|d| d.message.as_str()).collect();
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(notes[0].starts_with("next: gen@2 techno seed=43 -> z"), "{}", notes[0]);
    let third = djlive::station::stepped_call("gen@2 techno seed=43", djlive::ast::SeedStep::Hash).unwrap();
    assert!(notes[1].starts_with(&format!("next: {third} -> z")), "{}", notes[1]);
    // a track is the generated program the call names: the second is seed 43's
    let g43 = djlive::gen::resolve_word("gen@2 techno seed=43", &djlive::gen::Host::default()).unwrap();
    assert_eq!(set.tracks[1].cid, g43.cid);
    // `next` after a saved program, or first, is an error
    let first = check("set {\n  next seed=+1\n}\n");
    assert!(first.diagnostics.iter().any(|d| d.is_error() && d.message.contains("`play` a generator call first")), "{:#?}", first.diagnostics);
}

#[test]
fn the_example_station_checks_clean() {
    let src = include_str!("../../../examples/beatscript/techno-radio.beatscript");
    let c = check(src);
    assert!(complaints(&c).is_empty(), "{:#?}", complaints(&c));
    let st = c.compiled.unwrap().station.unwrap();
    assert_eq!(st.station.forms, ["seeded", "passacaglia", "rondo", "fugue"]);
    assert_eq!(st.tracks.len(), 4);
}

#[test]
fn the_last_position_of_a_hashed_walk_answers_with_its_segue_and_neighbours() {
    let at = djlive::station::MAX_WALK;
    let a = ask(&req(RADIO, &format!(", \"n\": {at}, \"segue\": true, \"neighbours\": true")));
    assert_eq!(a.get("tracks").unwrap().as_array().unwrap()[0].get("n").and_then(JsonValue::as_f64), Some(at as f64));
    assert_eq!(a.get("segues").unwrap().as_array().unwrap().len(), 1);
    // a neighbour on the same walk (tempo) has the same seed there, worked out once
    let nb = a.get("neighbours").unwrap().as_array().unwrap().iter().find(|x| x.get("knob").and_then(JsonValue::as_str) == Some("tempo")).unwrap();
    assert_eq!(nb.get("track").unwrap().get("seed").and_then(JsonValue::as_f64), a.get("tracks").unwrap().as_array().unwrap()[0].get("seed").and_then(JsonValue::as_f64));
}

/// Each track of the answer is named as the seeded generator names its seed in the station's genre (`techno · Solar Colimit`,
/// what `generate` answers as `name`): the radio page titles a track by it, and a word seed (track 0 keeps the station's own
/// spelling) is named as the generator names the word. A neighbour's track is named the same way.
#[test]
fn each_track_is_named_as_the_generator_names_its_seed() {
    let gen_name = |genre: &str, seed: &str| beatscript_api::generate::generate(&beatscript_api::generate::GenRequest { genre: genre.into(), seed: seed.into(), ..Default::default() }).unwrap().name;
    for (station, genre) in [(RADIO.to_string(), "techno"), ("station {\n  from gen@2 lofi seed=sunrise\n}\n".to_string(), "lofi")] {
        let a = ask(&req(&station, ", \"n\": 0, \"count\": 3, \"neighbours\": true"));
        let tracks = a.get("tracks").unwrap().as_array().unwrap();
        let mut names = std::collections::BTreeSet::new();
        for (i, t) in tracks.iter().enumerate() {
            let name = t.get("name").and_then(JsonValue::as_str).unwrap_or_else(|| panic!("track {i} has no name: {}", t.js_stringified()));
            let seed = t.get("seed").and_then(JsonValue::as_f64).unwrap() as u32;
            assert_eq!(name, gen_name(genre, &seed.to_string()), "track {i}");
            assert_eq!(name, beatscript_api::station::track_name(genre, seed));
            assert!(name.starts_with(&format!("{genre} · ")), "{name}");
            names.insert(name.to_string());
        }
        assert_eq!(names.len(), tracks.len(), "each track its own name: {names:?}");
        let nb = &a.get("neighbours").unwrap().as_array().unwrap()[0];
        let nt = nb.get("track").unwrap();
        assert_eq!(nt.get("name").and_then(JsonValue::as_str).map(str::to_string), Some(beatscript_api::station::track_name(genre, nt.get("seed").and_then(JsonValue::as_f64).unwrap() as u32)));
    }
    // track 0 of a word seed: the generator's name for the word
    let a = ask(&req("station {\n  from gen@2 lofi seed=sunrise\n}\n", ""));
    assert_eq!(s(&a, &["tracks", "0", "name"]), gen_name("lofi", "sunrise"));
}

#[test]
fn a_bad_request_says_what_is_wrong() {
    for (r, says) in [
        ("{}".to_string(), "`station`"),
        (req(RADIO, ", \"count\": 99"), "`count`"),
        (req(RADIO, ", \"count\": 8, \"check\": true"), "with `check`"),
        (req(RADIO, ", \"nn\": 1"), "`nn` is no field"),
        (req(RADIO, ", \"retune\": {\"genre\": \"+1\"}"), "no notch"),
        (req(RADIO, ", \"locks\": [\"volume\"]"), "`volume` is no knob"),
        (req(RADIO, ", \"retune\": {\"genre\": \"technoo\"}"), "no genre of gen@2"),
        (req(RADIO, ", \"retune\": {\"genre\": \"techno section=drop\"}"), "no genre"),
        (req("station {\n  from gen@2 techno seed=42\n  forms seeded nope\n}\n", ""), "`nope` is no form"),
        (req(RADIO, ", \"n\": 20000"), "10000"),
    ] {
        let v = JsonValue::parse(&beatscript_api::station_json(&r)).unwrap();
        assert_eq!(v.get("ok").and_then(JsonValue::as_bool), Some(false), "{r}");
        let e = v.get("error").and_then(JsonValue::as_str).unwrap_or_default();
        assert!(e.contains(says), "{r}: {e}");
    }
}

/// The page's genre list (site/web/js/station-model.js SEEDED_GENRES: the radio's picker and next genre, and the landing's
/// and the generator panel's) is the generator's, in its order: a genre the generator gains is offered, or this fails.
#[test]
fn the_page_offers_every_genre_of_the_generator() {
    let js = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../site/web/js/station-model.js")).unwrap();
    let list = js.split_once("export const SEEDED_GENRES = [").and_then(|(_, r)| r.split_once(']')).expect("station-model.js has SEEDED_GENRES").0;
    let page: Vec<String> = list.split(',').map(|g| g.trim().trim_matches('\'').to_string()).filter(|g| !g.is_empty()).collect();
    assert_eq!(page, beatscript_api::generate::genres(), "station-model.js SEEDED_GENRES is not beatscript_api::generate::genres()");
}

fn site_js(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../site/web/js").join(name)
}

/// The radio always starts on the latest generator (Matt, 2026-12-30): the page's version is [`GENERATOR_VERSION`], from the one
/// file its default station, and every station it writes, takes it from. `BEATSCRIPT_BLESS=1` writes the file.
#[test]
fn the_radio_starts_on_the_latest_generator() {
    let (path, line) = (site_js("generator-version.js"), format!("export const GENERATOR_VERSION = {GENERATOR_VERSION};"));
    let have = std::fs::read_to_string(&path).unwrap();
    if std::env::var_os("BEATSCRIPT_BLESS").is_some() {
        let head = have.split_once("export const").expect("generator-version.js has its line").0;
        std::fs::write(&path, format!("{head}{line}\n")).unwrap();
    }
    let have = std::fs::read_to_string(&path).unwrap();
    assert!(have.lines().any(|l| l == line), "site/web/js/generator-version.js is behind the generator ({line}): regenerate it with `BEATSCRIPT_BLESS=1 cargo test -p beatscript-api --test station`");
    // and nothing on the page's way to a station names a version of its own
    let js = std::fs::read_to_string(site_js("station-model.js")).unwrap();
    let default = js.split_once("export const DEFAULT_STATION = `").and_then(|(_, r)| r.split_once('`')).expect("station-model.js has DEFAULT_STATION").0;
    assert!(default.contains("from ${LATEST_GENERATOR} techno seed=42"), "{default}");
    let code: String = js.lines().filter(|l| !matches!(l.trim_start().get(..1), Some("/" | "*"))).collect();
    let fixed = code.split("gen@").skip(1).find(|r| r.starts_with(|c: char| c.is_ascii_digit()));
    assert!(fixed.is_none(), "station-model.js names a generator version: gen@{}", fixed.unwrap_or_default());
}

/// What the radio opens on: site/web/js/station-model.js DEFAULT_STATION, at the latest generator.
fn radio_now() -> String {
    RADIO.replace("gen@2", &format!("gen@{GENERATOR_VERSION}"))
}

/// The default station (what the radio opens on) retuned to each genre, as the picker does it, answers; acid's track and
/// segue check too (a check is seconds, so not every genre's here).
#[test]
fn the_default_station_retunes_to_every_genre() {
    for g in beatscript_api::generate::genres() {
        let check = g == "acid";
        let v = ask(&req(&radio_now(), &format!(", \"n\": 0, \"check\": {check}, \"retune\": {{\"genre\": \"{g}\"}}")));
        assert_eq!(v.get("station").and_then(|s| s.get("genre")).and_then(JsonValue::as_str), Some(g.as_str()));
        for k in ["tracks", "segues"] {
            let one = &v.get(k).and_then(JsonValue::as_array).unwrap()[0];
            assert!(one.get("text").and_then(JsonValue::as_str).unwrap().contains(&format!("gen@{GENERATOR_VERSION} {g} seed=42")), "{g} {k}");
            assert!(!check || one.get("check").and_then(|c| c.get("ok")).and_then(JsonValue::as_bool) == Some(true), "{g} {k}: {}", one.js_stringified());
        }
    }
}

/// The radio's genre picker offers `genres_json` (the page wasm's `beatscript_genres`): every genre in it tunes a station of its
/// version, in the generator's order, and a version there is not has none.
#[test]
fn every_genre_the_picker_offers_is_a_station() {
    use beatscript_api::generate::{genres_json, GENERATOR_VERSION, VERSIONS};
    let list = |v: u32| -> Vec<String> { serde_json::from_str(&genres_json(v)).expect("a JSON array of names") };
    for v in VERSIONS {
        let genres = list(v);
        assert!(genres.iter().any(|g| g == "techno"), "gen@{v}: {genres:?}");
        for g in &genres {
            let ask = serde_json::json!({"station": format!("station {{\n  from gen@{v} techno seed=42\n}}\n"), "retune": {"genre": g}});
            let a: serde_json::Value = serde_json::from_str(&beatscript_api::station::station_json(&ask.to_string())).expect("an answer");
            assert!(a["ok"] == true && a["station"]["genre"] == g.as_str(), "gen@{v} {g}: {a}");
        }
    }
    assert!(list(GENERATOR_VERSION).len() >= 23);
    assert!(list(0).is_empty() && list(GENERATOR_VERSION + 1).is_empty());
}
