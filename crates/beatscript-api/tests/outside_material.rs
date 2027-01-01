//! The rule: a program that names material from outside itself is restricted (djlive assets.rs; the list is the control registry's,
//! djhost control_registry/material.rs). Asked through the report every route reads (`check`), and the share link.

use beatscript_api::{check_json, known, share::share_json};
use djengine::json::JsonValue;
use djlive::compile::program_cid;

const HEAD: &str = "tempo 120\ndeck A: kick x ~ x ~\n";
const SHA: &str = "sha256:2d711642b726b04401627ca9fbac32f5c8530fb1903cc4db02258717921a4881";

fn check(t: &str) -> JsonValue {
    JsonValue::parse(&check_json(t)).unwrap()
}
fn flag(r: &JsonValue, k: &str) -> bool {
    r.get(k).and_then(JsonValue::as_bool).unwrap_or(false)
}
fn said(r: &JsonValue) -> Vec<(i64, i64, String)> {
    let n = |d: &JsonValue, k: &str| d.get(k).and_then(JsonValue::as_i64).unwrap_or(-1);
    let s = |d: &JsonValue, k: &str| d.get(k).and_then(JsonValue::as_str).unwrap_or("").to_string();
    r.get("diagnostics").and_then(JsonValue::as_array).unwrap().iter().filter(|d| s(d, "message").contains("is restricted")).map(|d| (n(d, "line"), n(d, "col"), format!("{} / {}", s(d, "message"), s(d, "help")))).collect()
}
fn link(t: &str) -> bool {
    flag(&JsonValue::parse(&share_json(t, None, false, "https://beatscript.app")).unwrap(), "ok")
}

/// Restricted, told so at `line`, with what to write; the CID it has is the one it has anyway; and once it says so, nothing more is said.
fn restricted(t: &str, line: i64) {
    let r = check(t);
    assert!(flag(&r, "ok"), "{t}\n{}", r.js_stringified());
    assert!(flag(&r, "restricted"), "{t}");
    let w = said(&r);
    assert!(w.iter().any(|(l, c, m)| *l == line && *c >= 1 && m.contains("use restricted")), "{t}\n{w:?}");
    assert!(!link(t), "no link: {t}");
    let d = check(&format!("use restricted\n{t}"));
    assert!(flag(&d, "ok") && flag(&d, "restricted") && said(&d).is_empty(), "{t}\n{:?}", said(&d));
}

#[test]
fn a_line_that_names_outside_material_makes_the_program_restricted() {
    for line in [
        "do deck file deck=A path=\"a.wav\"",
        "do deck stems deck=A path=\"/stems\"",
        "do lane load lane=1 path=\"a.wav\"",
        "do loops library_load id=\"abc\"",
        "do loops library_to_deck id=\"abc\" deck=A",
        "do loops library_row",
        "loops play id=\"abc\"",
        "do clips play id=\"abc\"",
        "do clips scene_launch name=\"one\"",
        "do vox dir dir=\"/vocals\"",
        "do vox play pad=1",
        "do btw check text=\"tempo 120\"",
        "do kits pad pad=1 file=\"a.wav\"",
        "pd705 select kit=\"mine\"",
        "do browse load path=\"a.wav\" to=A",
        "do browse load index=3 to=A",
        "do browse audition index=3",
        "do track load id=\"abc\" deck=A",
        "do track load \"abc\" deck=A",
        "do setlist load id=\"abc\"",
        "do queue add id=\"abc\"",
        "queue add abc",
        "do vocal load id=\"abc\"",
        "vocal load \"abc\"",
        "do net stream url=\"https://example.com/a.mp3\"",
        "do net track deck=A cid=\"abc\"",
        "do record replay id=\"abc\"",
        "do mashup load id=\"abc\"",
        "do mashup add spec=\"audio:abc\"",
        "do vocoder set modulator=\"library:abc\"",
        "do vocoder set carrier=\"clip:abc\" mix=0 -> 1 over 8 bars",
        "do analysis beats target=file path=\"a.wav\"",
        "do post process in=\"a.wav\" out=\"b.wav\"",
        "do log play path=\"a.json\"",
        "at bar 4: do deck file deck=A path=\"a.wav\"",
        "every 8 bars: do deck file deck=A path=\"a.wav\"",
    ] {
        restricted(&format!("{HEAD}{line}\n"), 3);
    }
}

/// The rule reads the program written out: a def that fills the value in, a section, a let, a scene.
#[test]
fn the_written_out_program_is_what_is_judged() {
    restricted(&format!("{HEAD}def cue(d, f) {{\n  do deck file deck=$d path=$f\n}}\ncue(A, \"a.wav\")\n"), 4);
    // a value that only the call makes material
    restricted(&format!("{HEAD}def talk(m) {{\n  do vocoder set modulator=$m\n}}\ntalk(\"library:abc\")\n"), 4);
    // one that nobody calls is still in the text
    restricted(&format!("{HEAD}def cue(d) {{\n  do deck file deck=$d path=\"a.wav\"\n}}\n"), 4);
    restricted("tempo 120\nsection one 4 bars {\n  deck A: kick x ~ x ~\n  do track load \"abc\" deck=B\n}\narrange one\n", 4);
}

#[test]
fn a_content_address_is_an_error_until_the_program_says_it_is_restricted() {
    for line in [format!("do deck file deck=A asset=\"{SHA}\""), format!("do clips play asset=\"{SHA}\""), format!("do deck stems deck=A asset=\"{SHA}\"")] {
        let r = check(&format!("{HEAD}{line}\n"));
        assert!(!flag(&r, "ok") && flag(&r, "restricted") && flag(&r, "uses_assets"), "{line}");
        assert_eq!(said(&r).len(), 1, "{line}: {:?}", said(&r));
        assert!(flag(&check(&format!("use restricted\n{HEAD}{line}\n")), "ok"), "{line}");
    }
}

/// A program is as restricted as what it draws on.
#[test]
fn what_a_program_draws_on_restricts_it() {
    let know = |t: &str| {
        let r = check(t);
        let canon = r.get("canonical").and_then(JsonValue::as_str).unwrap_or_else(|| panic!("{t}\n{}", r.js_stringified())).to_string();
        let cid = program_cid(&canon);
        known::know(&cid, &canon).unwrap();
        cid
    };
    let song = |first: &str, line: &str| format!("#! beatscript 2\n{first}tempo 120\nlet hit = x ~ x ~\nsection drop 4 bars {{\n  deck A: kick x ~ x ~ | bass c2 ~ c2 ~\n{line}}}\narrange drop\n");
    let open = know(&song("", ""));
    let says = know(&song("use restricted\n", ""));
    let names = know(&song("", "  do deck file deck=B path=\"a.wav\"\n"));
    for (src, want) in [(&open, false), (&says, true), (&names, true)] {
        for (what, t, line) in [
            ("an import", format!("#! beatscript 2\nimport {src}\ntempo 120\ndeck A: kick hit\n"), 2),
            ("a set", format!("#! beatscript 2\nset {{\n  play {src}\n}}\n"), 3),
            ("a borrowed part", format!("#! beatscript 2\ntempo 120\ndeck A: bass {src}.drop\n"), 3),
        ] {
            let r = check(&t);
            assert!(flag(&r, "ok"), "{what}\n{t}\n{}", r.js_stringified());
            assert_eq!(flag(&r, "restricted"), want, "{what}\n{t}");
            assert_eq!(link(&t), !want, "{what}");
            if want {
                assert!(said(&r).iter().any(|(l, _, _)| *l == line), "{what}: {:?}", said(&r));
            }
        }
    }
}

/// A program drawn on is judged as it is written out, whichever way its line is spelled; and a name the program gives to a sample of
/// its own is that sample only where a sample is meant.
#[test]
fn a_spelling_changes_nothing() {
    for line in ["do track load \"abc\" deck=B", "queue add abc", "vocal load \"abc\""] {
        let canon = check(&format!("#! beatscript 2\ntempo 120\nlet hit = x ~ x ~\ndeck A: kick hit\n{line}\n"));
        let canon = canon.get("canonical").and_then(JsonValue::as_str).unwrap().to_string();
        let cid = program_cid(&canon);
        known::know(&cid, &canon).unwrap();
        restricted(&format!("#! beatscript 2\nimport {cid}\ntempo 120\ndeck A: kick hit\n"), 2);
        restricted(&format!("sample abc from say \"hi\"\n{HEAD}{line}\n"), 4);
    }
}

/// What a booth does with such a program is what it did: it compiles to the same calls, no file is looked for, and its picture has no
/// private block.
#[test]
fn it_plays_and_draws_as_it_did() {
    let t = format!("sample hi from say \"hi\"\n{HEAD}deck B: clap ~ x\ndo deck file deck=B path=\"a.wav\"\nqueue add abc\n");
    let env = beatscript_api::web_env();
    let c = djlive::compile::check_with(&t, &env.env()).compiled.unwrap();
    let calls: Vec<String> = c.controls.iter().flat_map(|l| match &l.effect {
        djlive::compile::Effect::Calls(cs) => cs.iter().map(|c| format!("{} {}", c.noun, c.params.js_stringified())).collect::<Vec<_>>(),
        _ => Vec::new(),
    }).collect();
    assert_eq!(calls.len(), 2, "{calls:?}");
    assert!(calls[0].contains("a.wav") && calls[1].contains("abc"), "{calls:?}");
    assert!(c.rights.restricted() && !c.rights.private_sounds() && !c.rights.uses_assets());
    assert!(djlive::view::of(&c).blocks.iter().all(|b| !b.private));
}

/// What the program makes itself, what the engine makes from a seed, and the DJ's own hands are not outside material.
#[test]
fn what_is_the_programs_own_restricts_nothing() {
    for line in [
        "deck B: load techno:42",
        "load pair dnb:2602 group 2",
        "do deck load deck=B spec=\"techno:42\"",
        "do loopsets load_pair spec=\"dnb:2602\" group=2",
        "do mashup add spec=\"techno:42\"",
        "do vocal create \"hands up\" bars=4",
        "do vocoder set modulator=B carrier=A mix=0 -> 1 over 8 bars",
        "do vocoder set modulator=\"input:mic\"",
        "do trick on kind=delay deck=B beats=0.75",
        "do browse search query=\"kick\"",
        "do loops play slot=2",
        "master: filter lp 300 -> 2k over 8 bars",
        "do config set key=\"td3.offset_ms\" value=3",
        "queue next",
    ] {
        let t = format!("{HEAD}{line}\n");
        let r = check(&t);
        assert!(flag(&r, "ok"), "{t}\n{}", r.js_stringified());
        assert!(!flag(&r, "restricted"), "{t}\n{}", r.js_stringified());
    }
    // an open sample played by name is the sample its own line named
    let r = check(&format!("sample harp from \"{SHA}\" license cc0 else bright-pluck\n{HEAD}do vocoder set modulator=\"clip:harp\"\n"));
    assert!(flag(&r, "ok") && flag(&r, "uses_assets") && !flag(&r, "restricted"), "{}", r.js_stringified());
}

/// Every program this repo publishes, and a song and a station of every genre, are as public as they were: only the ones that say they
/// are restricted are.
#[test]
fn the_examples_and_the_generator_are_public() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut dirs = vec![root.join("examples"), root.join("site"), root.join("docs")];
    let mut seen = 0;
    while let Some(d) = dirs.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                dirs.push(p);
            } else if p.extension().is_some_and(|x| x == "beatscript") {
                let t = std::fs::read_to_string(&p).unwrap();
                let r = check(&t);
                seen += 1;
                let declared = t.contains("use restricted") || t.contains("visibility: private") || t.contains("restricted-private") || t.contains(" from ace ");
                assert!(!flag(&r, "restricted") || declared, "{}: {:?}", p.display(), said(&r));
            }
        }
    }
    assert!(seen > 100, "{seen}");
    for g in ["techno", "house", "dnb", "trance", "acid", "funk", "dubstep", "garage", "electro", "metal", "reggae", "deephouse", "speedcore"] {
        for seed in 1..4 {
            for t in [format!("#! beatscript 2\narrange from gen@8 {g} seed={seed}\n"), format!("#! beatscript 2\nstation {{\n  from gen@8 {g} seed={seed}\n}}\n")] {
                let r = check(&t);
                assert!(flag(&r, "ok"), "{t}{}", r.js_stringified());
                assert!(!flag(&r, "restricted"), "{t}");
            }
        }
    }
}
