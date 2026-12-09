//! Albums (docs/beatscript/album.md): `album "Title" by "Artist" { note "..."  play <cid> "a note" }` is a set with a head.
//! What is pinned here: the head and the notes are canonical and in the CID, the tracks and their order are, a set's CID
//! is the one it always had, a track this host does not have is played on without (and still pinned), and the album says
//! where each track comes from and whether it may be shared, by number, never by a private title.

use djlive::env::{Env, StaticSnippets};

const ALPHA: &str = "# alpha\ntempo 124\nkey am\ndeck A: kick x ~ ~ ~ x ~ ~ ~ vel=100 | bass a2 ~ ~ ~ vel=100\nend at bar 8\n";
const BETA: &str = "# beta\ntempo 124\nkey em\ndeck B: kick x ~ x ~ vel=100 | melody e4 ~ g4 ~ vel=100\nend at bar 8\n";
const GAMMA: &str = "#! license: all-rights-reserved\n# gamma\ntempo 124\nkey am\ndeck A: kick x x x x vel=90\nend at bar 4\n";

fn store(progs: &[(&str, &str)]) -> StaticSnippets {
    let mut s = StaticSnippets::default();
    for (name, text) in progs {
        let c = djlive::check(text).compiled.unwrap_or_else(|| panic!("{name} does not compile"));
        s.items.push((name.to_string(), c.cid, c.text));
    }
    s
}

fn cid_of(s: &StaticSnippets, name: &str) -> String {
    s.items.iter().find(|(n, _, _)| n == name).unwrap().1.clone()
}

fn compile(text: &str, snips: &StaticSnippets) -> djlive::Check {
    djlive::compile::check_with(text, &Env { snippets: Some(snips), ..Env::default() })
}

fn ok(text: &str, snips: &StaticSnippets) -> djlive::Compiled {
    let c = compile(text, snips);
    assert!(c.compiled.is_some(), "{:?}", c.diagnostics.iter().map(|d| d.message.clone()).collect::<Vec<_>>());
    c.compiled.unwrap()
}

fn album(c: &djlive::Compiled) -> &djlive::album::AlbumReport {
    c.set.as_ref().and_then(|s| s.album.as_ref()).expect("an album report")
}

const ALBUM: &str = "#! beatscript 2\nalbum \"Two Rooms\" by \"Nobody\" {\n  note \"Made in one evening.\"\n  play alpha \"where it started\"\n  play beta\n}\n";

#[test]
fn an_album_is_canonical_with_its_head_and_notes_and_its_tracks_pinned() {
    let s = store(&[("alpha", ALPHA), ("beta", BETA)]);
    let c = ok(ALBUM, &s);
    let (a, b) = (cid_of(&s, "alpha"), cid_of(&s, "beta"));
    assert_eq!(c.text, format!("#! beatscript 2\nalbum \"Two Rooms\" by \"Nobody\" {{\n  note \"Made in one evening.\"\n  play {a} \"where it started\"\n  play {b}\n}}\n"));
    // the canonical text is a fixed point, and spacing, quotes, a name for a CID and comments do not move the CID
    assert_eq!(ok(&c.text, &s).cid, c.cid);
    let messy = "#! beatscript 2\n#! name: anything\n# a comment\nalbum   \"Two Rooms\"   by \"Nobody\"   {\n\n  note   \"Made in one evening.\"\n\n  play \"alpha\"   \"where it started\"   # why\n   play beta\n }\n";
    assert_eq!(ok(messy, &s).cid, c.cid);
}

#[test]
fn the_title_the_artist_the_notes_the_tracks_and_their_order_are_all_in_the_cid() {
    let s = store(&[("alpha", ALPHA), ("beta", BETA)]);
    let base = ok(ALBUM, &s).cid;
    for edit in [
        ALBUM.replace("Two Rooms", "Two Rooms (b-sides)"),
        ALBUM.replace(" by \"Nobody\"", ""),
        ALBUM.replace("Nobody", "Somebody"),
        ALBUM.replace("Made in one evening.", "Made in two evenings."),
        ALBUM.replace("  note \"Made in one evening.\"\n", ""),
        ALBUM.replace(" \"where it started\"", ""),
        ALBUM.replace("play alpha \"where it started\"\n  play beta", "play beta\n  play alpha \"where it started\""),
        ALBUM.replace("play beta\n", "play beta\n  play alpha\n"),
    ] {
        assert_ne!(ok(&edit, &s).cid, base, "this edit must move the CID:\n{edit}");
    }
    // a changed track is a changed album
    let s2 = store(&[("alpha", &ALPHA.replace("a2", "c3")), ("beta", BETA)]);
    assert_ne!(ok(ALBUM, &s2).cid, base);
}

#[test]
fn a_set_keeps_its_cid_and_an_album_is_not_the_set_of_its_tracks() {
    let s = store(&[("alpha", ALPHA), ("beta", BETA)]);
    let set = "#! beatscript 2\nset {\n  play alpha\n  play beta\n}\n";
    let c = ok(set, &s);
    // the canonical text of a set is what it was before albums (no head, no notes)
    assert_eq!(c.text, format!("#! beatscript 2\nset {{\n  play {}\n  play {}\n}}\n", cid_of(&s, "alpha"), cid_of(&s, "beta")));
    assert!(c.set.as_ref().unwrap().album.is_none());
    let alb = ok("#! beatscript 2\nalbum \"x\" {\n  play alpha\n  play beta\n}\n", &s);
    assert_ne!(alb.cid, c.cid);
    // both play the same timeline: track after track, no gap, no overlap
    let (st, at) = (c.set.as_ref().unwrap(), alb.set.as_ref().unwrap());
    assert_eq!(st.total_bars, at.total_bars);
    assert_eq!(st.tracks.iter().map(|t| (t.start, t.bars)).collect::<Vec<_>>(), at.tracks.iter().map(|t| (t.start, t.bars)).collect::<Vec<_>>());
    assert_eq!(at.tracks[1].start, 8);
}

#[test]
fn a_set_track_may_carry_a_note_and_a_plain_set_is_unchanged_by_the_rule() {
    let s = store(&[("alpha", ALPHA), ("beta", BETA)]);
    let with = ok("set {\n  play alpha \"first\"\n  play beta\n}\n", &s);
    let without = ok("set {\n  play alpha\n  play beta\n}\n", &s);
    assert_ne!(with.cid, without.cid);
    assert!(with.text.contains(" \"first\"\n"));
}

#[test]
fn the_album_reports_its_head_its_tracks_and_their_provenance() {
    let mut s = store(&[("alpha", ALPHA), ("beta", BETA)]);
    let (a, b) = (cid_of(&s, "alpha"), cid_of(&s, "beta"));
    s.licenses = vec![(a.clone(), "CC0-1.0".into(), true), (b.clone(), "CC-BY-4.0".into(), true)];
    let c = ok(ALBUM, &s);
    let r = album(&c);
    assert_eq!((r.title.as_str(), r.artist.as_deref(), r.note.as_deref()), ("Two Rooms", Some("Nobody"), Some("Made in one evening.")));
    assert_eq!(r.tracks.len(), 2);
    let t = &r.tracks[0];
    assert_eq!((t.n, t.cid.as_str(), t.title.as_deref(), t.note.as_deref(), t.here), (1, a.as_str(), Some("alpha"), Some("where it started"), true));
    assert_eq!((t.start, t.bars, t.license.as_deref(), t.license_how), (Some(0), Some(8), Some("CC0-1.0"), "record"));
    assert_eq!(t.made_by, "unknown", "a saved program says nothing of who made it: never guessed");
    // two licences, shown as they are: never folded into one
    assert_eq!(r.licenses(), ["CC0-1.0", "CC-BY-4.0"]);
    assert!(r.public());
    let j = r.to_json();
    assert_eq!(j.get("mixed_licenses").and_then(|v| v.as_bool()), Some(true));
    assert_eq!(j.get("tracks").and_then(|t| t.at(0)).and_then(|t| t.get("license")).and_then(|l| l.get("how")).and_then(|h| h.as_str()), Some("record"));
}

#[test]
fn a_licence_nothing_records_is_unknown_and_keeps_the_album_private() {
    let s = store(&[("alpha", ALPHA), ("beta", BETA)]);
    let c = compile(ALBUM, &s);
    let r = album(c.compiled.as_ref().unwrap()).clone();
    assert_eq!(r.licenses(), ["unknown"]);
    assert!(!r.public());
    assert_eq!(r.private_reasons()[0], "track 1's licence is not known here");
    // check says so, as a note (it plays: it is not an error)
    assert!(c.diagnostics.iter().any(|d| !d.is_error() && d.message.starts_with("this album is private")));
}

#[test]
fn a_track_that_is_not_creative_commons_makes_the_album_private_and_its_title_is_never_said() {
    let mut s = store(&[("alpha", ALPHA), ("my secret track", GAMMA)]);
    let (a, g) = (cid_of(&s, "alpha"), cid_of(&s, "my secret track"));
    s.licenses = vec![(a, "CC0-1.0".into(), true), (g, "all-rights-reserved".into(), false)];
    let c = compile("album \"Mixed\" {\n  play alpha\n  play \"my secret track\"\n}\n", &s);
    let r = album(c.compiled.as_ref().unwrap()).clone();
    assert!(!r.public());
    assert_eq!(r.private_reasons(), ["track 2 is private"]);
    for d in &c.diagnostics {
        assert!(!d.message.contains("secret"), "a private title leaked: {}", d.message);
    }
    assert_eq!(r.to_json().get("public").and_then(|v| v.as_bool()), Some(false));
    // (the report itself is the owner's, on the owner's machine, and names the track as that machine knows it; what is said
    // as a reason or a diagnostic, and so may be quoted elsewhere, names it by number only)
    assert!(r.private_reasons().iter().all(|m| !m.contains("secret")));
}

#[test]
fn a_track_this_host_does_not_have_is_played_on_without_and_still_pinned() {
    let s = store(&[("alpha", ALPHA), ("beta", BETA)]);
    let other = store(&[("x", "tempo 100\ndeck A: kick x ~ ~ ~\nend at bar 2\n")]);
    let gone = cid_of(&other, "x");
    let text = format!("album \"Holes\" {{\n  play alpha\n  mix 2 bars with crossfade\n  play {gone} \"lost\"\n  play beta\n}}\n");
    let c = compile(&text, &s);
    let comp = c.compiled.as_ref().unwrap_or_else(|| panic!("{:?}", c.diagnostics));
    let msgs: Vec<&str> = c.diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert!(msgs.iter().any(|m| m.starts_with("track 2 (") && m.ends_with("is not here: the album plays on without it")), "{msgs:?}");
    assert!(msgs.iter().any(|m| *m == "this mix is left out: a track beside it is not here"), "{msgs:?}");
    // the missing track keeps its place and its pin; the timeline is the two that are here
    assert!(comp.text.contains(&format!("play {gone} \"lost\"")));
    let r = album(comp);
    assert_eq!(r.tracks.iter().map(|t| (t.n, t.here)).collect::<Vec<_>>(), [(1, true), (2, false), (3, true)]);
    assert_eq!(comp.set.as_ref().unwrap().tracks.len(), 2);
    assert!(r.private_reasons().contains(&"track 2 is not here, so its licence cannot be checked".to_string()));
    // where the track is, the album is the same album
    let mut both = s.clone();
    both.items.extend(other.items);
    assert_eq!(ok(&text, &both).cid, comp.cid);
    // a name that matches nothing is still an error: check can know that one
    let e = compile("album \"Holes\" {\n  play nothing-by-this-name\n}\n", &s);
    assert!(e.diagnostics.iter().any(|d| d.is_error()));
    // in a set a missing track is still an error, as it always was
    let e = compile(&format!("set {{\n  play alpha\n  play {gone}\n}}\n"), &s);
    assert!(e.diagnostics.iter().any(|d| d.is_error()));
}

#[test]
fn an_album_with_none_of_its_tracks_here_says_so() {
    let s = store(&[("alpha", ALPHA)]);
    let other = store(&[("x", "tempo 100\ndeck A: kick x ~ ~ ~\nend at bar 2\n")]);
    let c = compile(&format!("album \"Elsewhere\" {{\n  play {}\n}}\n", cid_of(&other, "x")), &s);
    assert!(c.diagnostics.iter().any(|d| d.is_error() && d.message == "none of the album's 1 track is here: it has nothing to play here"));
}

#[test]
fn the_album_reader_refuses_what_it_should() {
    let s = store(&[("alpha", ALPHA)]);
    let err = |t: &str| compile(t, &s).diagnostics.iter().filter(|d| d.is_error()).map(|d| d.message.clone()).collect::<Vec<_>>();
    assert!(!err("album \"\" {\n  play alpha\n}\n").is_empty(), "an empty title");
    assert!(!err("album \"T\" by {\n  play alpha\n}\n").is_empty(), "`by` with no artist");
    assert!(!err("album \"T\" {\n  play alpha\n  note \"late\"\n}\n").is_empty(), "a note after a track");
    assert!(!err("set {\n  note \"a set has no note line\"\n  play alpha\n}\n").is_empty());
    assert!(!err("album \"T\" {\n}\n").is_empty(), "an empty album");
    // `album` is no reserved word: a let, a section or a def may be called `album`, as before
    assert!(compile("let album = 3\ntempo 120\ndeck A: kick x*album\n", &s).diagnostics.iter().all(|d| !d.is_error()));
    assert!(compile("let note = 0.5\ntempo 120\ndeck A: kick x ~ x ~ vel=100\n", &s).diagnostics.iter().all(|d| !d.is_error()));
}

#[test]
fn a_note_with_quotes_and_backslashes_reads_back_to_itself() {
    let s = store(&[("alpha", ALPHA)]);
    let c = ok("album \"Say \\\"hi\\\"\" {\n  play alpha \"a \\\\ and a \\\"quote\\\"\"\n}\n", &s);
    assert_eq!(ok(&c.text, &s).cid, c.cid);
    let r = album(&c);
    assert_eq!(r.title, "Say \"hi\"");
    assert_eq!(r.tracks[0].note.as_deref(), Some("a \\ and a \"quote\""));
}
