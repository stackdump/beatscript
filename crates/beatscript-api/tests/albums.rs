//! An album checked as a host checks it (docs/beatscript/album.md): the example album against the site's examples, the
//! `album` object of the check report, a generated track's provenance, and a host with a licence record.

use std::sync::Arc;

use djengine::json::JsonValue as Value;

const ALBUM: &str = include_str!("../../../examples/beatscript/album-first-light.beatscript");

/// The site's examples (site/examples), told to the host as a page is told what it fetched: name, CID, canonical text.
fn examples() -> Vec<(String, String, String)> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../site/examples");
    let mut out = Vec::new();
    for name in ["first-beat", "acid-line", "trance-138"] {
        let text = std::fs::read_to_string(format!("{dir}/{name}.beatscript")).unwrap();
        let rep = check(&text);
        out.push((name.to_string(), s(&rep, "cid").unwrap().to_string(), s(&rep, "canonical").unwrap().to_string()));
    }
    out
}

fn check(text: &str) -> Value {
    Value::parse(&beatscript_api::check_json(text)).unwrap()
}

/// `v` at a path of keys and indexes (`"tracks/0/cid"`), Null where there is nothing.
fn at<'a>(v: &'a Value, path: &str) -> &'a Value {
    static NULL: Value = Value::Null;
    let mut cur = v;
    for k in path.split('/') {
        cur = match k.parse::<usize>() {
            Ok(i) => cur.at(i),
            Err(_) => cur.get(k),
        }
        .unwrap_or(&NULL);
    }
    cur
}

fn s<'a>(v: &'a Value, path: &str) -> Option<&'a str> {
    at(v, path).as_str()
}

fn b(v: &Value, path: &str) -> Option<bool> {
    at(v, path).as_bool()
}

#[test]
fn the_example_album_checks_against_the_site_examples_with_its_provenance() {
    beatscript_api::generate::install();
    let ex = examples();
    // a host whose store has them, with the licence the repository gives its examples (CC0, public)
    let mut store = djlive::env::StaticSnippets::default();
    for (n, c, t) in &ex {
        store.items.push((n.clone(), c.clone(), t.clone()));
        store.licenses.push((c.clone(), "CC0-1.0".into(), true));
    }
    beatscript_api::known::set_source(Arc::new(store));
    let rep = check(ALBUM);
    assert_eq!(b(&rep, "ok"), Some(true), "{}", at(&rep, "diagnostics").js_stringified());
    let a = at(&rep, "album");
    assert_eq!(s(a, "title"), Some("First Light"));
    assert_eq!(s(a, "artist"), Some("BeatScript examples"));
    assert_eq!(s(a, "note"), Some("Three public examples, from four lines to a whole track."));
    assert_eq!(at(a, "tracks").as_array().map(Vec::len), Some(3));
    for (i, (name, cid, _)) in ex.iter().enumerate() {
        let t = at(a, &format!("tracks/{i}"));
        assert_eq!(s(t, "cid"), Some(cid.as_str()), "the album pins the example's CID");
        assert_eq!(s(t, "title"), Some(name.as_str()));
        assert_eq!(s(t, "license/id"), Some("CC0-1.0"));
        assert_eq!(s(t, "license/how"), Some("record"));
        assert_eq!(s(t, "made/by"), Some("unknown"), "nothing on record says who made it");
        assert_eq!(b(t, "here"), Some(true));
    }
    // track after track, no gap: first-beat is 8 bars, acid-line 16
    let starts: Vec<Option<i64>> = (0..3).map(|i| at(a, &format!("tracks/{i}/start")).as_i64()).collect();
    assert_eq!(starts, [Some(0), Some(8), Some(24)]);
    assert_eq!(at(a, "licenses").strings(), Some(vec!["CC0-1.0".to_string()]));
    assert_eq!(b(a, "mixed_licenses"), Some(false));
    assert_eq!(b(a, "public"), Some(true), "{}", at(a, "private").js_stringified());
    // its own header claims are reported as claims
    assert!(at(a, "claims").as_array().unwrap().iter().any(|c| s(c, "key") == Some("license") && s(c, "value") == Some("CC0-1.0")));
    // a set of the same tracks has no album object
    let set = format!("#! beatscript 2\nset {{\n  play {}\n}}\n", ex[0].1);
    assert!(check(&set).get("album").is_none());
}

#[test]
fn a_generated_track_says_its_call_and_its_generator() {
    beatscript_api::generate::install();
    let rep = check("#! beatscript 2\nalbum \"Seeds\" {\n  play gen@2 techno seed=42 \"the first seed\"\n  next seed=+1 \"one on\"\n}\n");
    assert_eq!(b(&rep, "ok"), Some(true), "{}", at(&rep, "diagnostics").js_stringified());
    let t = at(&rep, "album/tracks");
    assert_eq!(s(t, "0/made/by"), Some("generator"));
    assert_eq!(s(t, "0/made/how"), Some("derived"));
    assert!(s(t, "0/made/call").unwrap().starts_with("gen@2 techno seed=42"));
    assert!(s(t, "0/made/generator").unwrap().starts_with("seeded@"));
    assert!(s(t, "1/made/call").unwrap().starts_with("gen@2 techno seed=43"));
    assert_eq!(s(t, "1/note"), Some("one on"));
    // the generator's output is CC0, derived from the call: an album of generated tracks is public
    assert_eq!((s(t, "0/license/id"), s(t, "0/license/how")), (Some("CC0-1.0"), Some("derived")));
    assert_eq!(b(&rep, "album/public"), Some(true), "{}", at(&rep, "album/private").js_stringified());
}
