//! Focus (click-to-zoom with a breadcrumb back out) and collapse, on a program whose green pieces nest five and more
//! levels deep (docs/blocks.md, "Focus and collapse"). Neither is ever an edit: the text and the CID stay as they were.

mod common;

use beatscript_blocks::generated::PieceKind;
use beatscript_blocks::*;

/// The case Matt found hard to read: a melody whose cycle holds a degrade() of a group of a cycle of a group of a cycle
/// of a group, beside an every() of two arp()s.
const DEEP: &str = "#! beatscript 2\ntempo 124\nkey am\n\nsection verse 8 bars {\n  deck A: kick x~4 x~4 x~4 x~4 | hihat ~ x ~ x ~ x ~ x\n  deck B: melody <[a4 c5] degrade([e5 <g4 [b4 <d5 [f5 a5]>]>], 0.2, 3) every(4, arp(i, up, 8), arp(iv, down, 8))> inst=pluck\n}\narrange verse\n";

const VP: Viewport = Viewport { x: 0.0, y: 0.0, w: 1400.0, h: 900.0, scale: 1.0, play: None };

fn ws() -> Workspace {
    let mut w = Workspace::from_text(DEEP).unwrap();
    w.layout(VP);
    w
}

fn ev(kind: PointerKind, x: f32, y: f32) -> PointerEvent {
    PointerEvent { kind, x, y, pointer_id: 1 }
}

fn tap(w: &mut Workspace, x: f32, y: f32) -> Effects {
    assert!(w.pointer(ev(PointerKind::Down, x, y)).hit, "nothing at ({x}, {y})");
    w.pointer(ev(PointerKind::Up, x, y))
}

fn find(w: &Workspace, kind: PieceKind, text: &str) -> PieceId {
    let t = w.tree();
    t.live().into_iter().find(|id| t.get(*id).kind == kind && beatscript_blocks::model::piece_text(t, *id).trim_start().starts_with(text)).unwrap_or_else(|| panic!("no {kind:?} {text:?}"))
}

/// A point on the piece's own band (its top padding, clear of the pieces inside it and of its toggle).
fn band(w: &Workspace, id: PieceId) -> (f32, f32) {
    let r = w.geometry().rects[&id];
    (r.x + r.w / 2.0, r.y + 2.0)
}

/// How deep the green (pattern-coloured) pieces nest in a program.
fn green_depth(w: &Workspace) -> usize {
    let t = w.tree();
    t.live()
        .into_iter()
        .map(|id| {
            let mut n = 0;
            let mut cur = Some(id);
            while let Some(c) = cur {
                if t.get(c).category() == Category::Pattern {
                    n += 1;
                }
                cur = t.parent_of(c);
            }
            n
        })
        .max()
        .unwrap_or(0)
}

#[test]
fn the_test_program_nests_green_five_levels_and_more() {
    assert!(green_depth(&ws()) >= 5, "{}", green_depth(&ws()));
}

#[test]
fn a_tap_on_a_nested_piece_focuses_on_it_and_the_breadcrumb_leads_back_out() {
    let mut w = ws();
    let (text, cid) = (w.to_text(), w.cid());
    let degrade = find(&w, PieceKind::Call, "degrade(");
    let (x, y) = band(&w, degrade);
    let fx = tap(&mut w, x, y);
    assert!(fx.focus_changed && fx.redraw, "{fx:?}");
    assert_eq!(w.focus(), Some(degrade));
    let dl = w.layout(VP);
    assert_eq!(dl.focus, Some(degrade));
    // only the focused piece is laid out, under the breadcrumb, where the program starts
    assert!(dl.pieces.iter().all(|p| p.piece_id == degrade || w.tree().subtree(degrade).contains(&p.piece_id)));
    assert_eq!(dl.bounds, w.geometry().rects[&degrade]);
    assert!(dl.bounds.y >= layout::ORIGIN.1 + layout::CRUMB_BAR);
    // Program > section > deck B > melody > its pattern > the cycle > degrade(...)
    let labels: Vec<&str> = dl.crumbs.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(labels[0], "Program");
    assert_eq!(dl.crumbs[0].piece_id, 0);
    assert_eq!(dl.crumbs.last().unwrap().piece_id, degrade);
    // short words for each step, so the whole way out fits
    assert_eq!(labels, vec!["Program", "section verse", "deck B", "melody", "pattern", "<\u{2026}>", "degrade()"]);
    // a tap on a piece inside the focus goes deeper
    let inner = find(&w, PieceKind::Cycle, "<g4");
    let (x, y) = band(&w, inner);
    assert!(tap(&mut w, x, y).focus_changed);
    assert_eq!(w.focus(), Some(inner));
    let dl = w.layout(VP);
    assert_eq!(dl.crumbs.last().unwrap().piece_id, inner);
    // a crumb goes back to its piece, "Program" to the whole program
    let back = dl.crumbs.iter().find(|c| c.piece_id == degrade).expect("degrade( is on the way back out").rect;
    assert!(tap(&mut w, back.x + 4.0, back.y + 4.0).focus_changed);
    assert_eq!(w.focus(), Some(degrade));
    let dl = w.layout(VP);
    let home = dl.crumbs[0].rect;
    assert!(tap(&mut w, home.x + 4.0, home.y + 4.0).focus_changed);
    assert_eq!(w.focus(), None);
    let dl = w.layout(VP);
    // at the program the bar holds only "Program" and the branch it came up from, dimmed (the way back down)
    assert!(dl.focus.is_none() && dl.crumbs.iter().filter(|c| !c.ahead).count() == 1 && dl.crumbs.iter().any(|c| c.ahead && c.piece_id == degrade));
    // none of it was an edit
    assert_eq!((w.to_text(), w.cid()), (text, cid));
    assert!(!w.can_undo());
}

#[test]
fn a_tap_on_a_top_level_statement_still_selects_it() {
    let mut w = ws();
    let tempo = find(&w, PieceKind::Setting, "tempo");
    let r = w.geometry().rects[&tempo];
    let fx = tap(&mut w, r.x + 3.0, r.y + r.h / 2.0);
    assert!(!fx.focus_changed && w.focus().is_none());
    assert!(w.layout(VP).ops.iter().any(|o| matches!(o, Op::Highlight { piece_id, kind: HighlightKind::Selected, .. } if *piece_id == tempo)));
}

#[test]
fn collapse_folds_a_piece_to_one_row_and_its_toggle_opens_it_again() {
    let mut w = ws();
    let (text, cid) = (w.to_text(), w.cid());
    let degrade = find(&w, PieceKind::Call, "degrade(");
    let open = w.geometry().rects[&degrade];
    let dl = w.layout(VP);
    let b = dl.pieces.iter().find(|p| p.piece_id == degrade).unwrap();
    assert!(b.collapsible && !b.collapsed);
    // a group of plain notes has no toggle: there is nothing to fold
    let notes = find(&w, PieceKind::Group, "[a4 c5]");
    assert!(!dl.pieces.iter().find(|p| p.piece_id == notes).unwrap().collapsible);
    assert!(w.set_collapsed(notes, true).error.is_some());

    assert!(w.set_collapsed(degrade, true).redraw);
    let dl = w.layout(VP);
    let b = dl.pieces.iter().find(|p| p.piece_id == degrade).unwrap();
    assert!(b.collapsed);
    let shut = w.geometry().rects[&degrade];
    assert!(shut.w < open.w && shut.h <= open.h, "{shut:?} vs {open:?}");
    // what it holds is not laid out, and it says what it is
    let kids = w.tree().subtree(degrade);
    assert!(!dl.pieces.iter().any(|p| p.piece_id != degrade && kids.contains(&p.piece_id)));
    assert!(dl.ops.iter().any(|o| matches!(o, Op::Text { piece_id, text, .. } if *piece_id == degrade && text.starts_with("degrade("))));
    assert_eq!(w.collapsed(), vec![degrade]);
    // a tap on its toggle opens it
    let t = w.geometry().toggles.iter().find(|(id, _)| *id == degrade).unwrap().1;
    let fx = tap(&mut w, t.x + t.w / 2.0, t.y + t.h / 2.0);
    assert!(fx.redraw && !fx.text_changed && !fx.focus_changed);
    assert!(w.collapsed().is_empty());
    assert_eq!(w.geometry().rects[&degrade], open);
    // and the toggle closes it again (open, it sits at the middle of the taller piece)
    let t = w.geometry().toggles.iter().find(|(id, _)| *id == degrade).unwrap().1;
    let fx = tap(&mut w, t.x + t.w / 2.0, t.y + t.h / 2.0);
    assert!(fx.redraw && w.collapsed() == vec![degrade]);
    assert_eq!((w.to_text(), w.cid()), (text, cid));
    assert!(!w.can_undo());
}

#[test]
fn a_collapsed_statement_is_one_row_that_counts_what_it_holds() {
    let mut w = ws();
    let section = find(&w, PieceKind::Section, "section verse");
    w.set_collapsed(section, true);
    let dl = w.layout(VP);
    let r = w.geometry().rects[&section];
    assert!(r.h <= layout::ROW_H + 1.0, "{r:?}");
    assert!(dl.ops.iter().any(|o| matches!(o, Op::Text { piece_id, text, .. } if *piece_id == section && text.contains("2 lines"))));
    // the statement below it moves up to meet it
    let arrange = find(&w, PieceKind::Arrange, "arrange");
    assert!((w.geometry().rects[&arrange].y - (r.y + r.h)).abs() < 1.0);
}

#[test]
fn a_focused_piece_is_drawn_open_even_when_collapsed() {
    let mut w = ws();
    let degrade = find(&w, PieceKind::Call, "degrade(");
    w.set_collapsed(degrade, true);
    assert!(w.set_focus(Some(degrade)).focus_changed);
    let dl = w.layout(VP);
    assert!(!dl.pieces.iter().find(|p| p.piece_id == degrade).unwrap().collapsed);
    assert!(dl.pieces.len() > 5);
    // back out: still collapsed in the program
    w.set_focus(None);
    let dl = w.layout(VP);
    assert!(dl.pieces.iter().find(|p| p.piece_id == degrade).unwrap().collapsed);
}

#[test]
fn inside_a_focus_cells_toggle_and_the_focused_piece_does_not_drag() {
    let mut w = ws();
    let section = find(&w, PieceKind::Section, "section verse");
    w.set_focus(Some(section));
    w.layout(VP);
    // a hihat cell still toggles
    let cell = w.geometry().cells[1].clone();
    let fx = tap(&mut w, cell.rect.x + 3.0, cell.rect.y + 3.0);
    assert!(fx.text_changed, "{fx:?}");
    w.undo();
    let text = w.to_text();
    // a drag on the focused section's own head moves nothing
    let r = w.geometry().rects[&section];
    let (x, y) = (r.x + r.w - 20.0, r.y + 6.0);
    w.pointer(ev(PointerKind::Down, x, y));
    w.pointer(ev(PointerKind::Move, x + 200.0, y + 300.0));
    let fx = w.pointer(ev(PointerKind::Up, x + 200.0, y + 300.0));
    assert!(!fx.text_changed);
    assert_eq!(w.to_text(), text);
    assert_eq!(w.focus(), Some(section));
}

#[test]
fn inside_a_focus_a_statement_dropped_off_any_slot_goes_back() {
    let mut w = ws();
    let section = find(&w, PieceKind::Section, "section verse");
    w.set_focus(Some(section));
    w.layout(VP);
    let text = w.to_text();
    let deck = find(&w, PieceKind::DeckLine, "deck A");
    let r = w.geometry().rects[&deck];
    let (x, y) = (r.x + 6.0, r.y + 6.0);
    w.pointer(ev(PointerKind::Down, x, y));
    w.pointer(ev(PointerKind::Move, x + 30.0, y + 30.0));
    w.pointer(ev(PointerKind::Move, 1200.0, 800.0));
    let fx = w.pointer(ev(PointerKind::Up, 1200.0, 800.0));
    assert!(fx.snap_rejected && fx.error.is_some(), "{fx:?}");
    assert_eq!(w.to_text(), text);
}

#[test]
fn a_focus_whose_piece_is_deleted_goes_back_to_the_program() {
    let mut w = ws();
    let deck = find(&w, PieceKind::DeckLine, "deck B");
    w.set_focus(Some(deck));
    w.layout(VP);
    let fx = w.act(deck, "delete");
    assert!(fx.text_changed && fx.focus_changed, "{fx:?}");
    assert_eq!(w.focus(), None);
    // undo brings the piece back; the view stays on the program
    let fx = w.undo();
    assert!(fx.text_changed && !fx.focus_changed);
}

#[test]
fn focus_refuses_what_is_not_a_piece_of_the_program() {
    let mut w = ws();
    assert!(w.set_focus(Some(999_999)).error.is_some());
    let tempo = find(&w, PieceKind::Setting, "tempo");
    let field = w.tree().get(tempo).children()[0];
    assert!(w.set_focus(Some(field)).error.is_some());
    assert_eq!(w.focus(), None);
}

#[test]
fn nesting_alternates_the_fill_so_levels_read() {
    let mut w = ws();
    let dl = w.layout(VP);
    let fill = |id: PieceId| {
        dl.ops.iter().find_map(|o| match o {
            Op::Path { piece_id, fill, .. } if *piece_id == id => Some(*fill),
            _ => None,
        })
    };
    let degrade = find(&w, PieceKind::Call, "degrade(");
    let parent = w.tree().parent_of(degrade).unwrap();
    assert_eq!(w.tree().get(parent).category(), Category::Pattern);
    assert_ne!(fill(degrade), fill(parent));
}

#[test]
fn across_the_corpus_collapse_and_focus_never_change_the_text_and_always_lay_out() {
    for (name, src) in common::corpus() {
        let mut w = Workspace::from_text(&src).unwrap();
        let (text, cid) = (w.to_text(), w.cid());
        let dl = w.layout(VP);
        let folds: Vec<PieceId> = dl.pieces.iter().filter(|p| p.collapsible).map(|p| p.piece_id).collect();
        for id in &folds {
            assert!(w.set_collapsed(*id, true).error.is_none(), "{name}: {id}");
        }
        let dl = w.layout(VP);
        assert!(!dl.pieces.is_empty(), "{name}");
        // focus on some nested pieces
        let nested: Vec<PieceId> = w.tree().live().into_iter().filter(|id| w.tree().parent_of(*id).is_some() && !matches!(w.tree().get(*id).kind, PieceKind::Field)).take(12).collect();
        for id in nested {
            assert!(w.set_focus(Some(id)).error.is_none(), "{name}: {id}");
            let dl = w.layout(VP);
            assert!(dl.bounds.w > 0.0 && dl.bounds.h > 0.0, "{name}: {id}");
            assert_eq!(dl.crumbs.last().map(|c| c.piece_id), Some(id), "{name}");
        }
        w.set_focus(None);
        for id in &folds {
            w.set_collapsed(*id, false);
        }
        assert_eq!((w.to_text(), w.cid()), (text, cid), "{name}");
    }
}

/// The trash is a bin, not a way out: in a focus a tap on it does nothing (an X reads as "close"; the hosts' back control,
/// Escape and a tap on empty canvas leave a focus, and a tap on a crumb goes up to it). A piece dragged onto it is still deleted.
#[test]
fn the_trash_is_not_a_way_out_of_a_focus() {
    let mut w = ws();
    let (text, cid) = (w.to_text(), w.cid());
    let degrade = find(&w, PieceKind::Call, "degrade(");
    let (x, y) = band(&w, degrade);
    assert!(tap(&mut w, x, y).focus_changed);
    assert_eq!(w.focus(), Some(degrade));
    let dl = w.layout(VP);
    let x = dl.trash;
    let (tx, ty) = (x.x + x.w / 2.0, x.y + x.h / 2.0);
    w.pointer(ev(PointerKind::Down, tx, ty));
    let fx = w.pointer(ev(PointerKind::Up, tx, ty));
    assert!(!fx.focus_changed, "{fx:?}");
    assert_eq!(w.focus(), Some(degrade), "still in the focus");
    // the breadcrumb is the way up: the Program crumb leaves it
    let dl = w.layout(VP);
    let program = dl.crumbs.iter().find(|c| c.piece_id == 0).expect("a Program crumb").rect;
    assert!(tap(&mut w, program.x + program.w / 2.0, program.y + program.h / 2.0).focus_changed);
    assert_eq!(w.focus(), None);
    assert_eq!((w.to_text(), w.cid()), (text, cid));
    assert!(!w.can_undo());
}

/// With the trash off (a phone's sheet) nothing is drawn or hit there.
#[test]
fn with_the_trash_off_nothing_is_drawn_or_hit_there() {
    let mut w = ws();
    let on = w.layout(VP);
    assert!(on.trash.w > 0.0);
    w.set_trash(false);
    let off = w.layout(VP);
    assert!(off.trash.x < -1000.0 && off.trash.w == 0.0);
    assert!(off.ops.len() < on.ops.len());
}

/// The breadcrumb keeps the branch it came up from, dimmed to the right of the focus: a tap on one goes back down to it, and
/// only going down a different branch drops it.
#[test]
fn the_breadcrumb_keeps_the_trail_you_came_up_from() {
    let mut w = ws();
    let (text, cid) = (w.to_text(), w.cid());
    let degrade = find(&w, PieceKind::Call, "degrade(");
    let (x, y) = band(&w, degrade);
    assert!(tap(&mut w, x, y).focus_changed);
    let inner = find(&w, PieceKind::Cycle, "<g4");
    let (x, y) = band(&w, inner);
    assert!(tap(&mut w, x, y).focus_changed);
    assert_eq!(w.focus(), Some(inner));
    assert!(w.layout(VP).crumbs.iter().all(|c| !c.ahead), "nothing is ahead at the deepest view");
    // up two levels: the program, with the whole branch dimmed beside it
    assert!(w.focus_up().focus_changed);
    assert!(w.focus_up().focus_changed || w.focus().is_none());
    while w.focus().is_some() {
        w.focus_up();
    }
    let dl = w.layout(VP);
    let ahead: Vec<_> = dl.crumbs.iter().filter(|c| c.ahead).map(|c| c.piece_id).collect();
    assert!(ahead.contains(&degrade) && ahead.contains(&inner), "{ahead:?}");
    assert!(dl.crumbs.iter().filter(|c| !c.ahead).all(|c| c.piece_id == 0), "only Program is the way out at the top");
    // a tap on a dimmed crumb goes back down to it, the rest stays dimmed
    let c = dl.crumbs.iter().find(|c| c.piece_id == degrade).unwrap().rect;
    assert!(tap(&mut w, c.x + c.w / 2.0, c.y + c.h / 2.0).focus_changed);
    assert_eq!(w.focus(), Some(degrade));
    let dl = w.layout(VP);
    assert!(dl.crumbs.iter().any(|c| c.ahead && c.piece_id == inner), "the deeper crumb is still there");
    let c = dl.crumbs.iter().find(|c| c.piece_id == inner).unwrap().rect;
    assert!(tap(&mut w, c.x + c.w / 2.0, c.y + c.h / 2.0).focus_changed);
    assert_eq!(w.focus(), Some(inner));
    // going down a different branch drops the trail
    while w.focus().is_some() {
        w.focus_up();
    }
    let every = find(&w, PieceKind::Call, "every(");
    let (x, y) = band(&w, every);
    assert!(tap(&mut w, x, y).focus_changed);
    assert!(w.layout(VP).crumbs.iter().all(|c| !c.ahead), "another branch: the old trail is gone");
    assert_eq!((w.to_text(), w.cid()), (text, cid));
    assert!(!w.can_undo(), "views are not edits");
}

/// Back and forward step through the views visited in order, are disabled at the ends, and change nothing in the program.
#[test]
fn back_and_forward_step_through_the_views_visited() {
    let mut w = ws();
    let (text, cid) = (w.to_text(), w.cid());
    assert_eq!(w.history(), (false, false));
    let degrade = find(&w, PieceKind::Call, "degrade(");
    let (x, y) = band(&w, degrade);
    tap(&mut w, x, y);
    let inner = find(&w, PieceKind::Cycle, "<g4");
    let (x, y) = band(&w, inner);
    tap(&mut w, x, y);
    assert!(w.set_focus(Some(degrade)).focus_changed); // up to degrade again
    assert_eq!(w.focus(), Some(degrade));
    // visited: program, degrade, inner, degrade
    assert_eq!(w.history(), (true, false), "forward is disabled at the newest view");
    assert!(w.focus_back().focus_changed);
    assert_eq!(w.focus(), Some(inner));
    assert!(w.focus_back().focus_changed);
    assert_eq!(w.focus(), Some(degrade));
    assert!(w.focus_back().focus_changed);
    assert_eq!(w.focus(), None);
    assert_eq!(w.history(), (false, true));
    assert!(!w.focus_back().focus_changed, "back is disabled at the oldest view");
    assert!(w.layout(VP).can_forward && !w.layout(VP).can_back);
    for want in [Some(degrade), Some(inner), Some(degrade)] {
        assert!(w.focus_forward().focus_changed);
        assert_eq!(w.focus(), want);
    }
    assert!(!w.focus_forward().focus_changed);
    // the bar's ‹ and › are live buttons under the same rules
    w.focus_back();
    let dl = w.layout(VP);
    assert!(dl.can_back && dl.can_forward);
    assert_eq!((w.to_text(), w.cid()), (text, cid));
    assert!(!w.can_undo());
}
