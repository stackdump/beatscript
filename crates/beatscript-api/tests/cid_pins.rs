// rename-to-beatscript: keep (reads the legacy .btw extension too)
//! Every BeatScript program in the repo keeps its CIDs: the program's, each net's and each song net's, and a CID of
//! every envelope `nets` hands the player. `tests/cid-pins.json` was written before the expression marks
//! (ghost `.`, flam `&`, ratchet `:N`, `glide=`, `decay=`, `pitch-drop=`) existed, so a program that does not use
//! them is proved to compile to exactly what it did. `BEATSCRIPT_BLESS=1 cargo test -p beatscript-api --test cid_pins` rewrites
//! the file (only ever for a program that is new, or one whose change is meant).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use djengine::cid;
use djengine::json::{JsonObject, JsonValue};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

/// Every `.beatscript` and `.live` file under the repo's examples, docs and test fixtures.
fn programs() -> Vec<PathBuf> {
    let mut out = Vec::new();
    for dir in ["examples", "docs", "crates/beatscript-api/tests", "crates/djlive/tests", "crates/djlive/examples"] {
        walk(&root().join(dir), &mut out);
    }
    out.sort();
    out
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, out);
        } else if matches!(p.extension().and_then(|x| x.to_str()), Some("beatscript" | "btw" | "live")) {
            out.push(p);
        }
    }
}

fn pin(text: &str) -> JsonValue {
    let r = beatscript_api::check_report(text);
    let check = r.get("check").cloned().unwrap_or(r.clone());
    let mut o = JsonObject::new();
    for k in ["ok", "cid", "nets", "song_nets"] {
        o.set(k, check.get(k).cloned().unwrap_or(JsonValue::Null));
    }
    let nets = JsonValue::parse(&beatscript_api::nets_json(text, true)).expect("nets answers JSON");
    o.set("envelopes", JsonValue::str(cid::share_cid(&nets)));
    JsonValue::Object(o)
}

#[test]
fn every_program_in_the_repo_keeps_its_cids() {
    let path = root().join("crates/beatscript-api/tests/cid-pins.json");
    let mut have: BTreeMap<String, JsonValue> = BTreeMap::new();
    for p in programs() {
        let rel = p.strip_prefix(root()).unwrap().to_string_lossy().replace('\\', "/");
        let text = std::fs::read_to_string(&p).unwrap();
        have.insert(rel, pin(&text));
    }
    assert!(have.len() >= 40, "found only {} programs", have.len());
    if std::env::var("BEATSCRIPT_BLESS").is_ok() {
        // one program a line, so a diff of the file names the program that moved
        let lines: Vec<String> = have.iter().map(|(k, v)| format!("  {}: {}", JsonValue::str(k.as_str()).js_stringified(), v.js_stringified())).collect();
        std::fs::write(&path, format!("{{\n{}\n}}\n", lines.join(",\n"))).unwrap();
        return;
    }
    let want = JsonValue::parse(&std::fs::read_to_string(&path).expect("tests/cid-pins.json")).unwrap();
    let want = want.as_object().expect("an object");
    let mut moved = Vec::new();
    for (k, v) in want.iter() {
        match have.get(k) {
            Some(h) if h == v => {}
            Some(h) => moved.push(format!("{k}: was {} now {}", v.js_stringified(), h.js_stringified())),
            None => moved.push(format!("{k}: pinned but no longer in the repo")),
        }
    }
    assert!(moved.is_empty(), "programs whose CIDs moved:\n{}", moved.join("\n"));
}

/// Lineage header lines (`#! root:`, `#! from:`, `#! variety:`, `#! verdict:`; djlive::tree) are comments to the language: every
/// pinned program, with a full set of them written into its header block, has exactly the pin it has without them (its CID, every
/// net's and song net's, every envelope), and checks as it did. Only the canonical text makes a CID, and it has none of them.
#[test]
fn lineage_header_lines_never_move_a_cid() {
    let a = "z4EBG9j9np3XWihrjc8J6Pm3UaJtbMRqxCyT5QtXK87KVFexdQh";
    let (take, stem) = (format!("sha256:{}", "a".repeat(64)), format!("sha256:{}", "b".repeat(64)));
    let lines = format!(
        "#! root: ace prompt=\"dusty breakbeat, warm rhodes\" model=ace-step-v1-3.5b mode=make seed=7\n#! root: {a}\n\
         #! from: {stem} kind=split contributes=stems stem=drums of={take} verdict=keep\n#! from: {a} kind=cut contributes=parts,tempo,key\n\
         #! variety: night\n#! verdict: star\n"
    );
    header_lines_keep_every_pin(&lines);
}

/// The licence states (Matt's policy of Dec 9: `license=` on a `from:` line, a state or an SPDX id, and `#! distribution: none`)
/// are header lines too: every pinned program, with a parent in each state, an SPDX id and the distribution line written into
/// its header block, has exactly its pin, and checks as it did (a licence note is never an error).
#[test]
fn licence_states_never_move_a_cid() {
    let a = "z4EBG9j9np3XWihrjc8J6Pm3UaJtbMRqxCyT5QtXK87KVFexdQh";
    let sha = |c: char| format!("sha256:{}", c.to_string().repeat(64));
    let lines = format!(
        "#! root: ace prompt=\"warm rhodes\" mode=make seed=3\n#! from: {} kind=take license=cc0\n#! from: {} kind=split stem=drums of={} license=CC-BY-4.0\n\
         #! from: {} kind=take license=licensed\n#! from: {} kind=take license=nfd\n#! from: {} kind=take license=unknown\n#! from: {} kind=take\n\
         #! from: {a} kind=fork license=CC0-1.0\n#! distribution: none\n",
        sha('a'),
        sha('b'),
        sha('a'),
        sha('c'),
        sha('d'),
        sha('e'),
        sha('f')
    );
    header_lines_keep_every_pin(&lines);
}

/// Every pinned program with `lines` written into its header block keeps its pin (see the two tests above).
fn header_lines_keep_every_pin(lines: &str) {
    let path = root().join("crates/beatscript-api/tests/cid-pins.json");
    let want = JsonValue::parse(&std::fs::read_to_string(&path).expect("tests/cid-pins.json")).unwrap();
    let want = want.as_object().expect("an object").clone();
    let mut checked = 0;
    let mut moved = Vec::new();
    for p in programs() {
        let rel = p.strip_prefix(root()).unwrap().to_string_lossy().replace('\\', "/");
        let Some(pinned) = want.get(&rel) else { continue };
        let text = std::fs::read_to_string(&p).unwrap();
        // after the version line, which stays first, and before every other line (so inside the header block)
        let with = match text.split_once('\n') {
            Some((first, rest)) if first.trim_start().starts_with("#! beatscript") || first.trim_start().starts_with("#! btw") => format!("{first}\n{lines}{rest}"),
            _ => format!("{lines}{text}"),
        };
        let got = pin(&with);
        if pinned.get("ok") == Some(&JsonValue::Bool(true)) {
            if &got != pinned {
                moved.push(format!("{rel}: pinned {} with lineage {}", pinned.js_stringified(), got.js_stringified()));
            }
        } else {
            // a program that does not check has no CID: its pin's envelope is its diagnostics, whose lines move with six more
            // header lines above them; it must still not check, have no CID and no nets, and have the same errors, the same messages
            // in the same order (each `lines.lines().count()` lines lower)
            let same = |k: &str| got.get(k) == pinned.get(k);
            let errs = |t: &str| -> Vec<String> {
                let r = JsonValue::parse(&beatscript_api::nets_json(t, true)).unwrap();
                let ds = r.get("diagnostics").and_then(|d| d.as_array()).cloned().unwrap_or_default();
                ds.iter().filter(|d| d.get("severity").and_then(|s| s.as_str()) == Some("error")).map(|d| d.get("message").map(|m| m.js_stringified()).unwrap_or_default()).collect()
            };
            if !(same("ok") && same("cid") && same("nets") && same("song_nets")) || errs(&with) != errs(&text) || errs(&text).is_empty() {
                moved.push(format!("{rel}: pinned {} with lineage {} (errors {:?} -> {:?})", pinned.js_stringified(), got.js_stringified(), errs(&text), errs(&with)));
            }
        }
        checked += 1;
    }
    assert!(checked >= 40, "checked only {checked} programs");
    assert!(moved.is_empty(), "lineage header lines moved a pin:\n{}", moved.join("\n"));
}

/// The worked example of docs/BEATSCRIPT.md "Lineage" (examples/beatscript/lineage-cross.beatscript): it checks, the report's
/// `tree` reads its two roots and two parents as a cross, and its CID is the one the same text has with no lineage line.
#[test]
fn the_lineage_example_is_a_cross_with_the_cid_of_its_music() {
    let text = std::fs::read_to_string(root().join("examples/beatscript/lineage-cross.beatscript")).unwrap();
    let bare: String = text.lines().filter(|l| !["#! root:", "#! from:", "#! variety:", "#! verdict:"].iter().any(|k| l.starts_with(k))).map(|l| format!("{l}\n")).collect();
    assert_ne!(bare, text);
    assert_eq!(pin(&text), pin(&bare));
    let r = JsonValue::parse(&beatscript_api::check_json(&text)).unwrap();
    assert_eq!(r.get("ok"), Some(&JsonValue::Bool(true)), "{}", r.js_stringified());
    let tree = r.get("tree").expect("a tree for a program with lineage lines");
    assert_eq!(tree.get("cross"), Some(&JsonValue::Bool(true)));
    assert_eq!(tree.get("roots").and_then(|v| v.as_array()).map(|a| a.len()), Some(2));
    assert_eq!(tree.get("from").and_then(|v| v.as_array()).map(|a| a.len()), Some(2));
    assert_eq!(tree.get("variety").and_then(|v| v.as_str()), Some("night"));
    assert!(JsonValue::parse(&beatscript_api::check_json(&bare)).unwrap().get("tree").is_none(), "no lineage, no tree");
}
