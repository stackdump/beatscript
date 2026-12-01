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

#[test]
fn a_pick_up_and_a_drop_back_in_place_changes_nothing() {
    use beatscript_blocks::{PointerEvent, PointerKind, Viewport};
    let mut tried = 0;
    for (name, src) in common::corpus() {
        let mut ws = Workspace::from_text(&src).unwrap();
        let text0 = ws.to_text();
        let cid0 = ws.cid();
        ws.layout(Viewport::everything());
        // every top-level statement and every part, picked up by its corner and put back where it was
        let t = ws.tree().clone();
        let movers: Vec<u32> = t.live().into_iter().filter(|id| ws.draggable(*id) == Some(*id) && matches!(t.get(*id).kind, PieceKind::Part | PieceKind::Setting | PieceKind::DeckLine | PieceKind::Section | PieceKind::Let)).take(12).collect();
        for m in movers {
            ws.layout(Viewport::everything());
            let Some(r) = ws.geometry().rects.get(&m).copied() else { continue };
            let (x, y) = (r.x + 3.0, r.y + 3.0);
            let e = |kind, x, y| PointerEvent { kind, x, y, pointer_id: 7 };
            ws.pointer(e(PointerKind::Down, x, y));
            ws.pointer(e(PointerKind::Move, x + 30.0, y + 30.0));
            ws.pointer(e(PointerKind::Move, x, y));
            let fx = ws.pointer(e(PointerKind::Up, x, y));
            tried += 1;
            if fx.text_changed {
                let now = ws.to_text();
                let diff: Vec<String> = text0.lines().zip(now.lines()).filter(|(a, b)| a != b).map(|(a, b)| format!("- {a}\n+ {b}")).take(4).collect();
                panic!("{name}: piece {m} ({:?}) put back where it was changed the text:\n{}\n(lines {} -> {})", t.get(m).kind, diff.join("\n"), text0.lines().count(), now.lines().count());
            }
            assert_eq!(ws.to_text(), text0, "{name}");
        }
        assert_eq!(ws.cid(), cid0, "{name}");
    }
    assert!(tried > 300, "{tried}");
}
