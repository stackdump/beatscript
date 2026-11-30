//! Round trip (docs/blocks.md, "Invariants"): a program read into blocks writes back the formatter's text, byte for byte,
//! and so has the CID of the program it was read from.

mod common;
use beatscript_blocks::generated::PieceKind;
use beatscript_blocks::Workspace;

#[test]
fn every_example_and_generated_program_round_trips() {
    let env = beatscript_blocks::env::env();
    let corpus = common::corpus();
    assert!(corpus.len() >= 70, "the corpus is the examples and 20 generated programs: {}", corpus.len());
    let mut bad = Vec::new();
    for (name, src) in &corpus {
        let want_text = djlive::format::format(src, &env).unwrap();
        let want_cid = beatscript_blocks::env::cid_of(src).unwrap();
        let ws = Workspace::from_text(src).unwrap_or_else(|d| panic!("{name}: {d}"));
        if ws.to_text() != want_text {
            bad.push(format!("{name}: the text differs"));
        }
        if ws.cid() != want_cid {
            bad.push(format!("{name}: the CID differs"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn generated_programs_are_modelled_but_for_v2() {
    // v1 covers what `generate` emits: the only raw pieces in its programs are v2's (evolve)
    for (name, src) in common::generated() {
        let ws = Workspace::from_text(&src).unwrap();
        let t = ws.tree();
        for id in t.live() {
            let p = t.get(id);
            if p.kind == PieceKind::Raw {
                let first = p.text.split_whitespace().next().unwrap_or("");
                assert!(matches!(first, "evolve" | "sing" | "control:"), "{name}: a raw piece v1 should model: {}", p.text.lines().next().unwrap_or(""));
            }
            assert_ne!(p.kind, PieceKind::RawValue, "{name}: a raw value v1 should model: {}", p.text);
        }
    }
}

#[test]
fn comments_and_headers_survive() {
    let src = "#! beatscript 2\n#! name: test\n# a note\ntempo 120  # fast\n\nsection a 4 bars {\n  # inside\n  deck A: kick x ~ x ~\n}  # after\narrange a\n";
    let ws = Workspace::from_text(src).unwrap();
    let env = beatscript_blocks::env::env();
    assert_eq!(ws.to_text(), djlive::format::format(src, &env).unwrap());
    assert!(ws.to_text().contains("# inside"));
    assert!(ws.to_text().contains("# fast"));
    assert_eq!(ws.tree().headers.len(), 2);
}
