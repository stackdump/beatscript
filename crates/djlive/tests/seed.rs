//! `seed(genre, n[, structure])` (seed.rs, docs/BEATSCRIPT.md "Start from a seed"):
//! - the track a seed names is the original beats composer's: the generator's model CID is the one its JavaScript wrote;
//! - its BeatScript plays the notes the generator plays: every onset and pitch, bar by bar, for a sample of genres,
//!   seeds and structures (velocity and length are a part's, so those are near, not exact; measured below);
//! - expand(p) plays as p does, and the CID of p (unexpanded) is stable;
//! - `seed@2(...)` (seeds v2) is the v1 track and its genre's swing, in every place a seed stands; a bare `seed(...)` stays v1;
//!   both are pinned (tests/fixtures/seed/seed-pins.txt);
//! - check's errors and warnings.

use std::collections::BTreeSet;

use djengine::json::JsonValue;
use djlive::compile::Compiled;
use djlive::diag::Severity;
use djlive::seed;

fn compiled(src: &str) -> Compiled {
    let c = djlive::check(src);
    let errs: Vec<String> = c.diagnostics.iter().filter(|d| d.is_error()).map(|d| format!("{:?} {}", d.span, d.message)).collect();
    c.compiled.unwrap_or_else(|| panic!("{src}\n{errs:#?}"))
}

/// (bar from 0, step, role, note) of every hit a compiled song plays, from its timeline.
fn played(c: &Compiled) -> BTreeSet<(u32, u8, String, u8)> {
    let mut out = BTreeSet::new();
    for seg in &c.segments {
        for deck in seg.decks.values() {
            for p in &deck.parts {
                for k in 0..seg.bars {
                    for h in &p.cycles[k as usize % p.cycles.len()] {
                        out.insert((seg.start + k, h.step, p.role.clone(), h.note));
                    }
                }
            }
        }
    }
    out
}

fn generated(t: &seed::Track) -> BTreeSet<(u32, u8, String, u8)> {
    let mut out = BTreeSet::new();
    for p in &t.parts {
        for (b, bar) in p.bars.iter().enumerate() {
            for (s, slot) in bar.iter().enumerate() {
                for n in slot {
                    out.insert((b as u32, s as u8, p.role.to_string(), n.note));
                }
            }
        }
    }
    out
}

fn fixture() -> Vec<JsonValue> {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/seed/beats-projects.json")).unwrap();
    JsonValue::parse(&text).unwrap().get("rows").and_then(JsonValue::as_array).unwrap().clone()
}

fn row(r: &JsonValue) -> (String, u32, String, String) {
    let s = |k: &str| r.get(k).and_then(JsonValue::as_str).unwrap().to_string();
    (s("genre"), r.get("seed").and_then(JsonValue::as_f64).unwrap() as u32, s("structure"), s("modelCID"))
}

/// The track of a seed is the project beats' own JavaScript generates: the same model CID, for every one of the
/// fixture's genres at seed 42 and a few structures at seed 1.
#[test]
fn a_seed_is_the_track_beats_generates() {
    let rows = fixture();
    assert!(rows.len() >= 19);
    for r in &rows {
        let (g, n, st, cid) = row(r);
        let t = seed::track(&g, n, &st);
        assert_eq!(t.model_sha, cid, "seed({g}, {n}, {st}): not beats' project");
        assert_eq!(t.tempo, r.get("tempo").and_then(JsonValue::as_f64).unwrap(), "seed({g}, {n}, {st}) tempo");
    }
}

/// `arrange from seed(...)` plays every note the generator plays, where it plays it, and nothing else.
#[test]
fn its_beatscript_plays_the_generators_notes() {
    let mut vel_err = (0u64, 0u64);
    for r in fixture() {
        let (g, n, st, _) = row(&r);
        let src = format!("arrange from seed({g}, {n}, {st})\n");
        let c = compiled(&src);
        let t = seed::track(&g, n, &st);
        let want = generated(&t);
        let got = played(&c);
        let missing: Vec<_> = want.difference(&got).take(5).collect();
        let extra: Vec<_> = got.difference(&want).take(5).collect();
        assert!(missing.is_empty() && extra.is_empty(), "seed({g}, {n}, {st}): {} notes, missing {missing:?}, extra {extra:?}", want.len());
        if t.looped {
            assert!(c.looped && c.end.is_none(), "seed({g}, {n}, loop) goes round");
        } else {
            assert_eq!(c.end, Some(t.bars), "seed({g}, {n}, {st}) length");
        }
        assert_eq!(c.tempo, Some(t.tempo));
        // velocities: a part's range and its accents, so near (reported, and held to a loose bound)
        for seg in &c.segments {
            for deck in seg.decks.values() {
                for p in &deck.parts {
                    let pt = t.part(&p.role).unwrap();
                    for k in 0..seg.bars {
                        for h in &p.cycles[k as usize % p.cycles.len()] {
                            let src_note = pt.bars[(seg.start + k) as usize][h.step as usize].iter().find(|x| x.note == h.note).unwrap();
                            vel_err.0 += u64::from(src_note.vel.abs_diff(h.vel));
                            vel_err.1 += 1;
                        }
                    }
                }
            }
        }
    }
    let mean = vel_err.0 as f64 / vel_err.1 as f64;
    eprintln!("velocity: mean |error| {mean:.1} over {} notes", vel_err.1);
    assert!(mean < 12.0, "velocities drifted: mean |error| {mean:.1}");
}

/// expand(p) is plain BeatScript that plays as p plays; p's own CID is of its text with the references in it.
#[test]
fn expand_plays_the_same_and_the_reference_keeps_its_cid() {
    let progs = [
        "arrange from seed(techno, 42)\n",
        "tempo 126\nkey am\nsection intro from seed(house, 42)[1..8]\nsection drop from seed(house, 42)[17..28]\narrange intro drop\n",
        "tempo 140\ndeck A: kick x x x x | bass seed(trance, 42).bass[17..24] inst=fm-bass\ndeck B: arp seed(trance, 42)[17..20]\n",
        "let riff = seed(dnb, 1, loop).bass[1..4]\nsection groove 8 bars {\n  deck A: bass riff\n}\narrange groove groove\n",
    ];
    for p in progs {
        let c = compiled(p);
        let e = match seed::expand(p) {
            Some(Ok(e)) => e,
            other => panic!("{p}: {other:?}"),
        };
        // (a `# from seed(...)` comment says where it came from; no reference is left)
        assert!(seed::expand(&e.text).is_none(), "{}", e.text);
        let ce = compiled(&e.text);
        assert_eq!(played(&c), played(&ce), "{p}");
        let env = |c: &Compiled| c.segments.iter().map(|s| (s.name.clone(), s.start, s.bars, s.decks.values().map(|d| d.envelope(0).js_stringified()).collect::<Vec<_>>())).collect::<Vec<_>>();
        assert_eq!(env(&c), env(&ce), "{p}: the nets differ");
        assert_eq!((c.tempo, c.key, c.end, c.looped), (ce.tempo, ce.key, ce.end, ce.looped));
        // the reference's CID is of the reference, not of what it stands for
        assert_ne!(c.cid, ce.cid);
        assert!(c.text.contains("seed("), "{}", c.text);
        // and the canonical text is a program that is the same program
        let again = compiled(&c.text);
        assert_eq!(again.cid, c.cid);
        assert_eq!(played(&again), played(&c));
    }
}

/// The same reference, however it is spelt, is the same canonical text and CID; a different one is not.
#[test]
fn a_reference_is_spelt_one_way() {
    let a = compiled("arrange from seed(techno, 42)\n");
    let b = compiled("arrange   from seed( techno ,42 , standard )\n");
    assert_eq!(a.text, "arrange from seed(techno, 42)\n");
    assert_eq!(a.cid, b.cid);
    assert_ne!(a.cid, compiled("arrange from seed(techno, 43)\n").cid);
    assert_ne!(a.cid, compiled("arrange from seed(techno, 42, loop)\n").cid);
    let c = compiled("deck A: bass seed(techno, 42)[5..5]\n");
    assert!(c.text.contains("seed(techno, 42)[5]"), "{}", c.text);
}

/// Seeds v1 are frozen: the same reference is the same music in every build. The model CID, the expansion and the program
/// CID of `arrange from seed(techno, 42)` are pinned; a change to the generator that moves them is seeds v2.
#[test]
fn seeds_v1_are_pinned() {
    let t = seed::track("techno", 42, "standard");
    assert_eq!(t.name, "techno · Rusted Spine");
    let golden = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/seed/techno-42.beatscript")).unwrap();
    let e = match seed::expand("arrange from seed(techno, 42)\n") {
        Some(Ok(e)) => e,
        other => panic!("{other:?}"),
    };
    if std::env::var("BEATSCRIPT_BLESS").is_ok() {
        std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/seed/techno-42.beatscript"), &e.text).unwrap();
    } else {
        assert_eq!(e.text, golden, "seed(techno, 42) no longer writes out as it did: that is seeds v2 (BEATSCRIPT_BLESS=1 only if it is meant)");
    }
    // the program CID of the one-line reference
    assert_eq!(compiled("arrange from seed(techno, 42)\n").cid, "z4EBG9jEPpNLAqXAf6Rz4KkpfPnEWFKNhK2vxXhx2Hqzcx3CcoE");
    // and the written-out program is a program of its own, which plays the same
    assert_eq!(played(&compiled(&golden)), played(&compiled("arrange from seed(techno, 42)\n")));
}

/// Seeds v1 are written out straight: the beats project carries its genre's swing on its own 0..100 scale (jazz 60, house 20),
/// which v1's writer never turned into BeatScript's 0..1 `swing`, so no seed says one. That is part of what v1 means; a writer
/// that said it would be seeds v2 (docs/beatscript/ext-ffi.md, "Swing": proposals for it). `gen@2 jazz ...` says its swing.
#[test]
fn seeds_v1_write_no_swing() {
    let mut swung = 0;
    for g in seed::GENRES {
        let t = seed::track(g, 7, "standard");
        swung += usize::from(t.swing > 0.0);
        let e = match seed::expand(&format!("arrange from seed({g}, 7)\n")) {
            Some(Ok(e)) => e.text,
            other => panic!("{other:?}"),
        };
        assert!(!e.lines().any(|l| l.starts_with("swing")), "seed({g}, 7) (project swing {}) wrote a swing line: that is seeds v2", t.swing);
    }
    assert!(swung >= 10, "only {swung} genres swing in the beats tables");
}

/// An expansion's lines without its `# from` comments and its `swing` line: what v1 and v2 share.
fn shared(text: &str) -> Vec<String> {
    text.lines().filter(|l| !l.trim_start().starts_with("# from") && !l.starts_with("swing ")).map(str::to_string).collect()
}

fn expanded(src: &str) -> String {
    match seed::expand(src) {
        Some(Ok(e)) => e.text,
        other => panic!("{src}: {other:?}"),
    }
}

/// `seed@2(...)` (seeds v2) is the v1 track and its genre's swing: the beats project's 0..100 written as BeatScript's 0..1, held to
/// 0.6 as the seeded generator prints it (jazz 0.6, house 0.2), and nothing else changes; a straight genre writes none, so its
/// written-out program is v1's (one expanded CID). A bare `seed(...)` stays v1.
#[test]
fn seed_at_2_writes_the_genres_swing_and_nothing_else() {
    let mut swung = 0;
    for g in seed::GENRES {
        let t = seed::track(g, 7, "standard");
        let (v1, v2) = (expanded(&format!("arrange from seed({g}, 7)\n")), expanded(&format!("arrange from seed@2({g}, 7)\n")));
        assert_eq!(shared(&v1), shared(&v2), "seed@2({g}, 7) changed more than its swing");
        let want = (t.swing / 100.0).clamp(0.0, 0.6);
        let lines: Vec<&str> = v2.lines().filter(|l| l.starts_with("swing ")).collect();
        assert_eq!(seed::swing_of(&t, 2), (want > 0.0).then_some(want), "{g}");
        assert_eq!(seed::swing_of(&t, 1), None, "{g}: v1 writes no swing");
        assert!(v2.starts_with(&format!("# from seed@2({g}, 7): ")) && v2.lines().next().unwrap().ends_with("seeds v2"), "{v2}");
        let (c1, c2) = (compiled(&v1), compiled(&v2));
        assert_eq!(played(&c1), played(&c2), "{g}: the notes are v1's");
        if want > 0.0 {
            swung += 1;
            assert_eq!(lines, [format!("swing {}", djlive::print::num(want))], "{g} (project swing {})", t.swing);
            assert_eq!(c2.swing, Some(want));
            assert_ne!(c1.cid, c2.cid, "{g}");
        } else {
            assert!(lines.is_empty(), "{g} is straight: {lines:?}");
            assert_eq!(c1.cid, c2.cid, "{g}: a straight genre's v2 is v1's program");
        }
        // the program as written keeps its version: its own CID
        assert_ne!(compiled(&format!("arrange from seed({g}, 7)\n")).cid, compiled(&format!("arrange from seed@2({g}, 7)\n")).cid);
    }
    assert!(swung >= 10, "only {swung} genres swing");
    assert!(expanded("arrange from seed@2(jazz, 7)\n").contains("\nswing 0.6\n"));
    assert!(expanded("arrange from seed@2(house, 7)\n").contains("\nswing 0.2\n"));
}

/// One spelling: `seed@1(...)` is `seed(...)` and prints bare (as `macro@1` does); `seed@2` keeps its version, in every place a
/// seed stands. The program's own `swing` wins over the track's, as its `tempo` and `key` do.
#[test]
fn seed_at_2_is_spelt_with_its_version_and_stands_where_a_seed_does() {
    let a = compiled("arrange from seed@1(techno, 42)\n");
    assert_eq!(a.text, "arrange from seed(techno, 42)\n");
    assert_eq!(a.cid, compiled("arrange from seed(techno, 42)\n").cid);
    let b = compiled("arrange from seed@2( house , 7 , loop )[1..2]\n");
    assert_eq!(b.text, "arrange from seed@2(house, 7, loop)[1..2]\n");
    assert_eq!(b.swing, Some(0.2));
    // a section, a part line and a let: the v1 track's bars (a setting never comes with a piece), each place its own text
    for (v2, v1) in [
        ("section intro from seed@2(jazz, 7)[1..8]\narrange intro\n", "section intro from seed(jazz, 7)[1..8]\narrange intro\n"),
        ("deck A: bass seed@2(jazz, 7).bass[1..4] inst=fm-bass\n", "deck A: bass seed(jazz, 7).bass[1..4] inst=fm-bass\n"),
        ("let riff = seed@2(jazz, 7).bass[1..4]\ndeck A: bass riff\n", "let riff = seed(jazz, 7).bass[1..4]\ndeck A: bass riff\n"),
        ("deck A: bass seed@2(jazz, 7)[5]\n", "deck A: bass seed(jazz, 7)[5]\n"),
    ] {
        let (c2, c1) = (compiled(v2), compiled(v1));
        assert_eq!(c2.text, v2, "{v2}");
        assert_eq!(played(&c2), played(&c1), "{v2}");
        assert_eq!(c2.swing, None, "{v2}: a piece brings no swing");
        assert_ne!(c2.cid, c1.cid, "{v2}");
        assert_eq!(shared(&expanded(v2)), shared(&expanded(v1)), "{v2}");
    }
    // the program's own swing (and tempo, key) win
    let own = expanded("swing 0.1\narrange from seed@2(jazz, 7)\n");
    assert_eq!(own.lines().filter(|l| l.starts_with("swing ")).collect::<Vec<_>>(), ["swing 0.1"], "{own}");
    // what it resolves to (refs' pin) is the piece as a program of its own: the whole track with its swing
    let r = seed::resolve("seed@2(jazz, 7)", None).unwrap();
    assert_eq!(r.call, "seed@2(jazz, 7)");
    assert!(r.text.contains("\nswing 0.6\n"), "{}", r.text);
    assert_ne!(r.cid, seed::resolve("seed(jazz, 7)", None).unwrap().cid);
    assert_eq!(seed::generator_of(&r.call), "seeds@v2");
    assert_eq!(seed::generator_of("seed(jazz, 7).bass[1..4]"), "seeds@v1");
}

/// A version this build has not got is refused at the head, naming the ones it has; a `#! seeds: v2` line is refused with the
/// spelling that pins (a comment is outside the CID).
#[test]
fn an_unknown_seed_version_is_refused_with_the_ones_there_are() {
    let d = diags("arrange from seed@3(techno, 42)\n");
    assert!(d.iter().any(|(s, at, m)| *s == Severity::Error && at == "seed@3" && m.contains("seed (v1) and seed@2") && m.contains("seed@2(techno, 42)")), "{d:?}");
    assert_eq!(d.iter().filter(|(s, _, _)| *s == Severity::Error).count(), 1, "one mistake, one error: {d:?}");
    let d = diags("#! seeds: v2\narrange from seed(techno, 42)\n");
    assert!(d.iter().any(|(s, _, m)| *s == Severity::Error && m.contains("seeds v1") && m.contains("seed@2(techno, 42)") && m.contains("outside the CID")), "{d:?}");
    // a mistake inside seed@2's parentheses is the same error as a seed's
    let d = diags("arrange from seed@2(tecno, 42)\n");
    assert!(d.iter().any(|(s, at, m)| *s == Severity::Error && at == "tecno" && m.contains("`techno`")), "{d:?}");
    // the head is quoted as written, and the help is the reference's own arguments at the version there is
    let d = diags("arrange from seed@99999999999(jazz, 7, loop)\n");
    assert!(d.iter().any(|(s, at, m)| *s == Severity::Error && at == "seed@99999999999" && m.contains("not `seed@99999999999`") && m.contains("seed@2(jazz, 7, loop)")), "{d:?}");
    // a head whose `(` does not touch it, or that has none, is refused as that, with the reference it would be
    for (src, at, help) in [
        ("arrange from seed@2 (jazz, 7)\n", "seed@2", "seed@2(jazz, 7)"),
        ("section intro from seed@2 ( house , 7 )\narrange intro\n", "seed@2", "seed@2(house, 7)"),
        ("arrange from seed@2\n", "seed@2", "seed@2(jazz, 7)"),
        ("arrange from seed (techno, 42)\n", "seed", "seed(techno, 42)"),
    ] {
        let d = diags(src);
        assert!(d.iter().any(|(s, a, m)| *s == Severity::Error && a == at && m.contains(&format!("`{at}`")) && m.ends_with(help)), "{src}: {d:?}");
    }
}

/// A piece of a swung seed@2 (a section, a part line, a let) brings its notes and never its swing, the whole program's
/// setting: check says so, with the line that would bring it, unless the program says its own; the whole track does not need
/// it, nor a straight genre, nor a bare seed.
#[test]
fn a_piece_of_a_swung_seed_at_2_says_its_swing_is_the_programs() {
    let hint = |src: &str| -> Vec<String> { djlive::check(src).diagnostics.into_iter().filter(|d| d.severity == Severity::Info && d.message.contains("not its swing")).map(|d| format!("{} {}", d.message, d.help.unwrap_or_default())).collect() };
    for src in ["section intro from seed@2(jazz, 7)[1..8]\narrange intro\n", "deck A: bass seed@2(jazz, 7).bass[1..4]\n", "let riff = seed@2(jazz, 7).bass[1..4]\ndeck A: bass riff\n"] {
        let h = hint(src);
        assert_eq!(h.len(), 1, "{src}: {h:?}");
        assert!(h[0].contains("seed@2(jazz, 7") && h[0].contains("only `arrange from` writes it") && h[0].contains("swing 0.6"), "{src}: {h:?}");
        assert!(djlive::check(src).ok(), "{src}: a hint, not an error");
    }
    for src in [
        "arrange from seed@2(jazz, 7)\n",
        "swing 0.3\nsection intro from seed@2(jazz, 7)[1..8]\narrange intro\n",
        "section intro from seed@2(techno, 42)[1..8]\narrange intro\n",
        "section intro from seed(jazz, 7)[1..8]\narrange intro\n",
    ] {
        assert!(hint(src).is_empty(), "{src}: {:?}", hint(src));
    }
    assert_eq!(seed::swing_of_call("seed@2(jazz, 7).bass[1..4]"), Some(0.6));
    assert_eq!(seed::swing_of_call("seed(jazz, 7)"), None);
    assert_eq!(seed::swing_of_call("seed@2(techno, 42)"), None);
}

/// seeds v2 are pinned as v1 are: what a sample of programs (swung and straight genres, each place, a structure) and the same
/// programs with a bare `seed(...)` compile to, unexpanded and written out. `BEATSCRIPT_BLESS=1` rewrites the pins, only when meant.
#[test]
fn seeds_v2_and_v1_are_pinned() {
    let progs = [
        "arrange from seed@2(jazz, 7)\n",
        "arrange from seed(jazz, 7)\n",
        "arrange from seed@2(house, 7)\n",
        "arrange from seed(house, 7)\n",
        "arrange from seed@2(lofi, 3)\n",
        "arrange from seed@2(bossa, 1, loop)\n",
        "arrange from seed@2(techno, 42)\n",
        "arrange from seed(techno, 42)\n",
        "arrange from seed@2(trance, 7)\n",
        "section intro from seed@2(blues, 7)[1..8]\narrange intro\n",
        "deck A: bass seed@2(funk, 7).bass[1..4]\n",
    ];
    let got: String = progs
        .iter()
        .map(|p| {
            let c = compiled(p);
            format!("{} -> {} {}\n", p.trim_end().replace('\n', " / "), c.cid, compiled(&expanded(p)).cid)
        })
        .collect();
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/seed/seed-pins.txt");
    if std::env::var("BEATSCRIPT_BLESS").is_ok() {
        std::fs::write(path, &got).unwrap();
    } else {
        let want = std::fs::read_to_string(path).expect("the pins (BEATSCRIPT_BLESS=1 writes them)");
        assert_eq!(got, want, "a seed no longer writes out as it did: that is a new seeds version");
    }
}

fn diags(src: &str) -> Vec<(Severity, String, String)> {
    djlive::check(src).diagnostics.into_iter().map(|d| (d.severity, d.span.text(src).to_string(), format!("{} {}", d.message, d.help.unwrap_or_default()))).collect()
}

#[test]
fn check_names_what_is_wrong() {
    // an unknown genre: an error with the nearest names
    let d = diags("arrange from seed(tecno, 42)\n");
    assert!(d.iter().any(|(s, at, m)| *s == Severity::Error && at == "tecno" && m.contains("`techno`")), "{d:?}");
    // bars outside the track
    let d = diags("deck A: bass seed(techno, 42)[50..70]\n");
    assert!(d.iter().any(|(s, at, m)| *s == Severity::Error && at == "[50..70]" && m.contains("56 bars")), "{d:?}");
    // a part the genre does not have: a warning, and the part is silent
    let c = djlive::check("deck B: arp seed(techno, 42)[1..4]\n");
    assert!(c.ok());
    assert!(c.diagnostics.iter().any(|d| d.severity == Severity::Warning && d.message.contains("has no arp")), "{:?}", c.diagnostics);
    // a part that is no role
    let d = diags("deck A: bass seed(techno, 42).bas[1..4]\n");
    assert!(d.iter().any(|(s, at, m)| *s == Severity::Error && at == "bas" && m.contains("`.bass`")), "{d:?}");
    // a let says which part
    let d = diags("let riff = seed(techno, 42)[1..4]\n");
    assert!(d.iter().any(|(s, _, m)| *s == Severity::Error && m.contains("say which")), "{d:?}");
    // a structure the generator does not have
    let d = diags("arrange from seed(techno, 42, huge)\n");
    assert!(d.iter().any(|(s, at, _)| *s == Severity::Error && at == "huge"), "{d:?}");
    // bars that run backwards, a seed that is no whole number
    assert!(diags("deck A: bass seed(techno, 42)[8..1]\n").iter().any(|(s, _, m)| *s == Severity::Error && m.contains("backwards")));
    assert!(diags("deck A: bass seed(techno, 4.5)\n").iter().any(|(s, _, m)| *s == Severity::Error && m.contains("whole number")));
    // somewhere a pattern does not go
    assert!(diags("master: filter lp seed(techno, 42)\n").iter().any(|(s, _, _)| *s == Severity::Error));
    // a version this BeatScript does not have
    let d = diags("#! seeds: v2\narrange from seed(techno, 42)\n");
    assert!(d.iter().any(|(s, _, m)| *s == Severity::Error && m.contains("seeds v1")), "{d:?}");
    assert!(djlive::check("#! seeds: v1\narrange from seed(techno, 42)\n").ok());
    // an error inside what a seed wrote out is at the reference (a part said twice on one deck)
    let src = "deck A: bass seed(techno, 42)[17..20] | bass x\n";
    let c = djlive::check(src);
    for d in c.diagnostics.iter().filter(|d| d.is_error()) {
        assert!(d.span.end <= src.len(), "{d:?}");
    }
}

/// A part's own params win over the ones the seed would write; the rest are written.
#[test]
fn a_part_keeps_its_own_params() {
    let e = match seed::expand("deck A: bass seed(techno, 42)[17..20] inst=fm-bass\n") {
        Some(Ok(e)) => e.text,
        other => panic!("{other:?}"),
    };
    assert!(e.contains("inst=fm-bass") && !e.contains("inst=reese"), "{e}");
    assert!(e.contains("vel="), "{e}");
    // a voice whose name starts with a digit cannot be written: its letter-named kin stands in
    let e = match seed::expand("deck A: bass seed(dubstep, 42)[17..20]\n") {
        Some(Ok(e)) => e.text,
        other => panic!("{other:?}"),
    };
    assert!(e.contains("inst=sub-bass"), "{e}");
    assert!(djlive::check(&e).ok());
}

/// Every genre's whole track, at a seed the fixture has not got, checks and is within the language's bounds.
#[test]
fn every_genre_checks() {
    for g in seed::GENRES {
        let c = compiled(&format!("arrange from seed({g}, 7)\n"));
        let e = match seed::expand(&format!("arrange from seed({g}, 7)\n")) {
            Some(Ok(e)) => e.text,
            other => panic!("{other:?}"),
        };
        assert!(e.len() < 16 * 1024, "seed({g}, 7) writes out {} bytes", e.len());
        assert!(c.end.is_some());
    }
}
