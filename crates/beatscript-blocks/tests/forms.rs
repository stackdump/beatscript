//! The forms past v1's first cut (src/forms.rs) are real pieces, not raw text, and keep the program's CID.

use beatscript_blocks::generated::PieceKind;
use beatscript_blocks::model::{piece_text, Place, SegKind};
use beatscript_blocks::*;

const REPEATS: &str = "#! beatscript 2\ntempo 120\n\nsection a 8 bars {\n  deck A: kick x ~ x ~\n  repeat 4 {  # $i is the pass\n    at bar $i * 2: master: reverb 0.2 + $i * 0.1 when $i % 2 == 0\n  }\n  repeat 2 every 4 bars {\n    at bar 0 for 2 bars: mix { A level 0.5 + $i * 0.2, master level 0.9 }\n    deck B: bass 1 ~ 1 ~\n  }\n  master: delay 0.3\n}\narrange a\n";

fn vp() -> Viewport {
    Viewport { x: 0.0, y: 0.0, w: 1600.0, h: 1000.0, scale: 1.0, play: None }
}

fn find(w: &Workspace, kind: PieceKind, text: &str) -> PieceId {
    let t = w.tree();
    t.live().into_iter().find(|id| t.get(*id).kind == kind && piece_text(t, *id).trim_start().starts_with(text)).unwrap_or_else(|| panic!("no {kind:?} {text:?}"))
}

#[test]
fn every_repeat_is_a_block_and_its_body_is_pieces() {
    let env = beatscript_blocks::env::env();
    let w = Workspace::from_text(REPEATS).unwrap();
    assert_eq!(w.to_text(), djlive::format::format(REPEATS, &env).unwrap());
    assert_eq!(w.cid(), beatscript_blocks::env::cid_of(REPEATS).unwrap());
    let t = w.tree();
    let repeats: Vec<_> = t.live().into_iter().filter(|id| t.get(*id).kind == PieceKind::Repeat).collect();
    assert_eq!(repeats.len(), 2);
    for r in &repeats {
        let p = t.get(*r);
        assert_eq!(p.category(), Category::Structure, "a repeat is coloured like a section");
        let Some(SegKind::Stack { items, accepts }) = p.segs.iter().map(|s| &s.kind).find(|k| matches!(k, SegKind::Stack { .. })) else { panic!("a repeat has a mouth") };
        assert_eq!(*accepts, "body_line");
        assert!(!items.is_empty());
        for c in items {
            assert!(!matches!(t.get(*c).kind, PieceKind::Raw | PieceKind::RawValue), "a raw line in a repeat: {}", piece_text(t, *c));
        }
    }
    assert!(t.live().iter().all(|id| !matches!(t.get(*id).kind, PieceKind::Raw | PieceKind::RawValue)), "nothing in this program is raw");
    // the counts are fields: `repeat 2 every 4 bars`
    let every = find(&w, PieceKind::Repeat, "repeat 2 every 4 bars");
    let fields: Vec<String> = t.get(every).children().iter().filter(|c| t.get(**c).kind == PieceKind::Field).map(|c| t.get(*c).text.clone()).collect();
    assert_eq!(fields, ["2", "4"]);
}

#[test]
fn a_statement_dragged_into_a_repeat_goes_in_its_body() {
    let mut w = Workspace::from_text(REPEATS).unwrap();
    w.layout(vp());
    let rep = find(&w, PieceKind::Repeat, "repeat 4");
    let delay = find(&w, PieceKind::Control, "master: delay");
    let seg = w.tree().get(rep).segs.iter().position(|s| matches!(s.kind, SegKind::Stack { .. })).unwrap();
    let want = Place::In { parent: rep, seg, index: 1 };
    let target = w.geometry().targets.iter().find(|t| t.place == want).cloned().expect("the repeat's mouth is a place to drop");
    let r = w.geometry().rects[&delay];
    let ev = |kind, x, y| PointerEvent { kind, x, y, pointer_id: 3 };
    w.pointer(ev(PointerKind::Down, r.x + 4.0, r.y + 4.0));
    w.pointer(ev(PointerKind::Move, r.x + 40.0, r.y + 40.0));
    w.pointer(ev(PointerKind::Move, target.x + 4.0, target.y + 4.0));
    let fx = w.pointer(ev(PointerKind::Up, target.x + 4.0, target.y + 4.0));
    assert!(fx.text_changed && !fx.snap_rejected, "{fx:?}");
    let text = w.to_text();
    assert!(text.contains("\n    master: delay 0.3\n  }\n  repeat 2 every 4 bars {"), "{text}");
    // the text it wrote reads back into the same program
    let again = Workspace::from_text(&text).unwrap();
    assert_eq!(again.cid(), w.cid());
    assert_eq!(again.to_text(), text);
    w.undo();
    assert_eq!(w.cid(), beatscript_blocks::env::cid_of(REPEATS).unwrap());
    // and a part is not a statement: the grammar keeps it out of a repeat's body
    let kick = find(&w, PieceKind::Part, "kick");
    let fx = w.move_piece(kick, Place::In { parent: rep, seg, index: 0 });
    assert!(fx.snap_rejected);
}

#[test]
fn the_other_forms_are_pieces_too() {
    let src = "#! beatscript 2\nuse restricted\nuse z4EBG9j9cjqaYU5uVNFH6YKAMoiyPfNkof87KEXjPNPpAhJzDhi.drop as hook\nassert ends\nassert length < 2m\n\ndef changes() out: chords {\n  emit <chord(am7) chord(fmaj7)>\n}\n\ndef walker(oct) in: chords out: bass {\n  deck B: harmony $chords oct=$oct\n  emit [a2 ~ a2 ~]\n}\n\nwire changes.out -> walker.chords\n\nsection a 8 bars {\n  deck A: kick x ~ x ~\n  deck B: sing \"hold the lan-tern\" on melody bars=2 voice=robot\n  duck B under A.kick 6db attack=5ms release=120ms\n  mix {\n    A level 0.85\n    B eq low -6\n  }\n  evolve every 4 bars {\n    kick: rotate 1 | thin 0.1 seed=3 when gen % 2 == 1\n    for 8 gens\n  }\n  at bar 2: control: macro riser on A over 4 bars\n  control: crossfader 0.3 -> 0.7 over 4 bars\n  at bar 4: control: freeze phrase bars=1\n  do vocoder set mix=0 -> 1 over 8 bars log\n  walker(1)\n}\n\nsection b from seed(techno, 42)[1..4]\narrange open: a then b\narrange b: b loop 2\nstart open\nlaunch a on pad(1) next phrase 16\nend after b\n";
    let env = beatscript_blocks::env::env();
    let w = Workspace::from_text(src).unwrap_or_else(|d| panic!("{d}"));
    assert_eq!(w.to_text(), djlive::format::format(src, &env).unwrap());
    assert_eq!(w.cid(), beatscript_blocks::env::cid_of(src).unwrap());
    let t = w.tree();
    let raw: Vec<String> = t.live().into_iter().filter(|id| matches!(t.get(*id).kind, PieceKind::Raw | PieceKind::RawValue)).map(|id| piece_text(t, id)).collect();
    assert!(raw.is_empty(), "raw: {raw:#?}");
    for k in [PieceKind::Use, PieceKind::Assert, PieceKind::Emit, PieceKind::Wire, PieceKind::Evolve, PieceKind::Rule, PieceKind::Op, PieceKind::MixLine, PieceKind::Start, PieceKind::Launch, PieceKind::End] {
        assert!(t.live().iter().any(|id| t.get(*id).kind == k), "no {k:?}");
    }
    // a layout draws every one of them
    let mut w = w;
    let dl = w.layout(vp());
    assert!(dl.pieces.len() > 60, "{}", dl.pieces.len());
}

#[test]
fn arrange_combinations_are_pieces() {
    let src = "#! beatscript 2\nsection riff 4 bars {\n  deck A: kick x ~ x ~\n}\nsection verse 4 bars {\n  deck A: kick x x x x\n}\narrange riff stack(then(riff, riff), verse) silence verse\n";
    let w = Workspace::from_text(src).unwrap_or_else(|d| panic!("{d}"));
    assert_eq!(w.cid(), beatscript_blocks::env::cid_of(src).unwrap());
    let t = w.tree();
    assert_eq!(t.live().iter().filter(|id| t.get(**id).kind == PieceKind::Combine).count(), 2);
    assert!(t.live().iter().all(|id| t.get(*id).kind != PieceKind::Raw));
}
