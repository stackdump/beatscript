//! Follow in the Blocks view (docs/blocks.md, "Follow"): what sounds is outlined, the containers it plays in are lit,
//! collapsed pieces holding it open while it sounds and fold again after, and never a change to the text.

use beatscript_blocks::generated::PieceKind;
use beatscript_blocks::*;

const DEEP: &str = "#! beatscript 2\ntempo 124\nkey am\n\nsection verse 8 bars {\n  deck A: kick x~4 x~4 x~4 x~4 | hihat ~ x ~ x ~ x ~ x\n  deck B: melody <[a4 c5] degrade([e5 <g4 [b4 <d5 [f5 a5]>]>], 0.2, 3) every(4, arp(i, up, 8), arp(iv, down, 8))> inst=pluck\n}\n\nsection drop 8 bars {\n  deck A: kick x~4 x~4 x~4 x~4\n}\narrange verse drop\n";

const VP: Viewport = Viewport { x: 0.0, y: 0.0, w: 1400.0, h: 900.0, scale: 1.0, play: None };

fn ws() -> Workspace {
    let mut w = Workspace::from_text(DEEP).unwrap();
    w.layout(VP);
    w
}

fn find(w: &Workspace, kind: PieceKind, text: &str) -> PieceId {
    let t = w.tree();
    t.live().into_iter().find(|id| t.get(*id).kind == kind && beatscript_blocks::model::piece_text(t, *id).trim_start().starts_with(text)).unwrap_or_else(|| panic!("no {kind:?} {text:?}"))
}

/// The byte span of the first `what` in the workspace's text at or after `after`.
fn span(w: &Workspace, what: &str, after: &str) -> [usize; 2] {
    let t = w.to_text();
    let from = t.find(after).unwrap();
    let s = from + t[from..].find(what).unwrap();
    [s, s + what.len()]
}

fn kinds(dl: &DisplayList, k: HighlightKind) -> Vec<PieceId> {
    dl.ops.iter().filter_map(|o| match o { Op::Highlight { piece_id, kind, .. } if *kind == k => Some(*piece_id), _ => None }).collect()
}

#[test]
fn the_sounding_line_is_outlined_and_its_section_lit() {
    let mut w = ws();
    let cid = w.cid();
    let deck_b = find(&w, PieceKind::DeckLine, "deck B");
    let verse = find(&w, PieceKind::Section, "section verse");
    let st = w.follow(FollowInput { step: Some(3), spans: vec![span(&w, "section verse", ""), span(&w, "deck B", "section verse")] });
    assert!(st.redraw);
    assert_eq!(st.sounding, vec![deck_b]);
    assert_eq!(st.active, vec![verse]);
    assert_eq!(st.section, Some(w.geometry().rects[&verse]));
    assert_eq!(st.sounding_rect, Some(w.geometry().rects[&deck_b]));
    let dl = w.layout(VP);
    assert_eq!(kinds(&dl, HighlightKind::Sounding), vec![deck_b]);
    assert_eq!(kinds(&dl, HighlightKind::Active), vec![verse]);
    // the playhead is the step it was given
    assert!(dl.ops.iter().any(|o| matches!(o, Op::Cell { playing: true, step: 3, .. })));
    // the same again draws nothing new
    let again = w.follow(FollowInput { step: Some(3), spans: vec![span(&w, "section verse", ""), span(&w, "deck B", "section verse")] });
    assert!(!again.redraw);
    // stopped: nothing lit
    let off = w.follow(FollowInput::default());
    assert!(off.redraw && off.sounding.is_empty() && off.active.is_empty());
    let dl = w.layout(VP);
    assert!(kinds(&dl, HighlightKind::Sounding).is_empty() && kinds(&dl, HighlightKind::Active).is_empty());
    assert_eq!(w.cid(), cid);
}

#[test]
fn follow_opens_what_it_needs_and_folds_it_again_but_never_what_the_user_opened() {
    let mut w = ws();
    let text = w.to_text();
    let verse = find(&w, PieceKind::Section, "section verse");
    let drop = find(&w, PieceKind::Section, "section drop");
    let deck_b = find(&w, PieceKind::DeckLine, "deck B");
    w.set_collapsed(verse, true);
    w.set_collapsed(deck_b, true);
    w.set_collapsed(drop, true);
    // deck B sounds inside the folded verse: both open while it does
    let st = w.follow(FollowInput { step: Some(0), spans: vec![span(&w, "section verse", ""), span(&w, "deck B", "section verse")] });
    assert_eq!(st.opened, vec![verse, deck_b].into_iter().collect::<std::collections::BTreeSet<_>>().into_iter().collect::<Vec<_>>());
    let dl = w.layout(VP);
    let shut = |dl: &DisplayList, id| dl.pieces.iter().find(|p| p.piece_id == id).map(|p| p.collapsed);
    assert_eq!(shut(&dl, verse), Some(false));
    assert_eq!(shut(&dl, deck_b), Some(false));
    assert_eq!(shut(&dl, drop), Some(true));
    // the user opens the drop by hand while the verse plays
    w.toggle_collapsed(drop);
    // the drop plays: the verse and deck B fold again; the drop stays open (the user's)
    let st = w.follow(FollowInput { step: Some(0), spans: vec![span(&w, "section drop", ""), span(&w, "deck A", "section drop")] });
    assert!(st.opened.is_empty(), "{st:?}");
    let dl = w.layout(VP);
    assert_eq!(shut(&dl, verse), Some(true));
    assert_eq!(shut(&dl, drop), Some(false));
    // and when it stops, nothing changes the user's choice
    w.follow(FollowInput::default());
    assert_eq!(shut(&w.layout(VP), drop), Some(false));
    assert_eq!(w.to_text(), text);
    assert!(!w.can_undo());
}

#[test]
fn the_user_can_fold_what_follow_holds_open_and_it_stays_folded_while_it_plays() {
    let mut w = ws();
    let verse = find(&w, PieceKind::Section, "section verse");
    w.set_collapsed(verse, true);
    let input = || FollowInput { step: Some(0), spans: vec![] };
    let mut i = input();
    i.spans = vec![span(&w, "section verse", ""), span(&w, "deck B", "section verse")];
    assert_eq!(w.follow(i.clone()).opened, vec![verse]);
    // a tap on its toggle folds it, and follow leaves it so
    assert!(w.toggle_collapsed(verse).redraw);
    assert!(w.follow(i.clone()).opened.is_empty());
    assert_eq!(w.layout(VP).pieces.iter().find(|p| p.piece_id == verse).map(|p| p.collapsed), Some(true));
    // once something else plays and the verse comes round again, follow opens it again
    let mut j = input();
    j.spans = vec![span(&w, "section drop", "")];
    w.follow(j);
    assert_eq!(w.follow(i).opened, vec![verse]);
}

#[test]
fn a_focus_that_holds_nothing_sounding_asks_to_be_left() {
    let mut w = ws();
    let drop = find(&w, PieceKind::Section, "section drop");
    let degrade = find(&w, PieceKind::Call, "degrade(");
    w.set_focus(Some(drop));
    w.layout(VP);
    let verse = vec![span(&w, "section verse", ""), span(&w, "deck B", "section verse")];
    assert!(w.follow(FollowInput { step: Some(0), spans: verse.clone() }).leave_focus);
    // a focus inside the line that sounds is in view: stay
    w.set_focus(Some(degrade));
    w.layout(VP);
    assert!(!w.follow(FollowInput { step: Some(0), spans: verse }).leave_focus);
}

#[test]
fn spans_off_the_text_are_ignored() {
    let mut w = ws();
    let n = w.to_text().len();
    let st = w.follow(FollowInput { step: None, spans: vec![[n + 5, n + 9], [9, 3]] });
    assert!(st.sounding.is_empty() && st.active.is_empty());
}
