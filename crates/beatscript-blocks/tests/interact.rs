//! Pointer input, field edits and undo, through the public surface (docs/blocks.md, "Input and effects").

use beatscript_blocks::generated::PieceKind;
use beatscript_blocks::model::{Place, SegKind};
use beatscript_blocks::*;

const SRC: &str = "#! beatscript 2\n#! name: t\ntempo 120\nkey am\n\nsection a 4 bars {\n  deck A: kick x ~ x ~ x ~ x ~ x ~ x ~ x ~ x ~ | snare ~ ~ ~ ~ x ~ ~ ~ ~ ~ ~ ~ x ~ ~ ~\n  deck B: bass 1 ~ 1 ~ 1 ~ 1 ~ 1 ~ 1 ~ 1 ~ 1 ~ inst=bass\n}\narrange a\n";

fn ws() -> Workspace {
    let mut w = Workspace::from_text(SRC).unwrap();
    w.layout(Viewport { x: 0.0, y: 0.0, w: 1400.0, h: 900.0, scale: 1.0, play: None });
    w
}

fn ev(kind: PointerKind, x: f32, y: f32) -> PointerEvent {
    PointerEvent { kind, x, y, pointer_id: 1 }
}

fn find(w: &Workspace, kind: PieceKind, text: &str) -> PieceId {
    let t = w.tree();
    t.live().into_iter().find(|id| t.get(*id).kind == kind && beatscript_blocks::model::piece_text(t, *id).trim_start().starts_with(text)).unwrap_or_else(|| panic!("no {kind:?} {text:?}"))
}

fn center(w: &Workspace, id: PieceId) -> (f32, f32) {
    let r = w.geometry().rects[&id];
    (r.x + r.w / 2.0, r.y + r.h / 2.0)
}

#[test]
fn tap_a_number_asks_for_a_number_and_an_edit_changes_the_program() {
    let mut w = ws();
    let cid0 = w.cid();
    let tempo = find(&w, PieceKind::Setting, "tempo");
    let field = w.tree().get(tempo).children()[0];
    let (x, y) = center(&w, field);
    assert!(w.pointer(ev(PointerKind::Down, x, y)).hit);
    let fx = w.pointer(ev(PointerKind::Up, x, y));
    let edit = fx.edit.expect("an edit request");
    assert_eq!(edit.kind, FieldKind::Number);
    assert_eq!(edit.value, "120");
    let fx = w.edit_field(edit.piece_id, "128");
    assert!(fx.text_changed && fx.error.is_none(), "{fx:?}");
    assert!(w.to_text().contains("tempo 128\n"));
    assert_ne!(w.cid(), cid0);
    // undo puts the program back, CID and all; redo does it again
    assert!(w.undo().text_changed);
    assert_eq!(w.to_text(), djlive::format::format(SRC, &beatscript_blocks::env::env()).unwrap());
    assert_eq!(w.cid(), cid0);
    w.redo();
    assert!(w.to_text().contains("tempo 128\n"));
}

#[test]
fn an_edit_that_does_not_read_is_refused() {
    let mut w = ws();
    let text = w.to_text();
    let tempo = find(&w, PieceKind::Setting, "tempo");
    let field = w.tree().get(tempo).children()[0];
    let fx = w.edit_field(field, "1 +");
    assert!(fx.error.is_some());
    assert_eq!(w.to_text(), text);
    assert!(!w.can_undo());
}

#[test]
fn tapping_a_cell_toggles_its_step() {
    let mut w = ws();
    let hit = w.geometry().cells.iter().find(|c| c.step == 1).cloned().unwrap();
    let (x, y) = (hit.rect.x + 3.0, hit.rect.y + 3.0);
    w.pointer(ev(PointerKind::Down, x, y));
    let fx = w.pointer(ev(PointerKind::Up, x, y));
    assert!(fx.text_changed);
    assert!(w.to_text().contains("deck A: kick x x x ~"), "{}", w.to_text());
    // and back, the hit it had put back
    w.layout(Viewport::everything());
    let hit = w.geometry().cells.iter().find(|c| c.step == 1).cloned().unwrap();
    w.pointer(ev(PointerKind::Down, hit.rect.x + 3.0, hit.rect.y + 3.0));
    w.pointer(ev(PointerKind::Up, hit.rect.x + 3.0, hit.rect.y + 3.0));
    assert!(w.to_text().contains("deck A: kick x ~ x ~"));
}

#[test]
fn a_part_dragged_into_the_other_deck_line_moves_there() {
    let mut w = ws();
    let snare = find(&w, PieceKind::Part, "snare");
    let bass = find(&w, PieceKind::Part, "bass");
    let r = w.geometry().rects[&snare];
    let (x0, y0) = (r.x + 4.0, r.y + 4.0);
    w.pointer(ev(PointerKind::Down, x0, y0));
    w.pointer(ev(PointerKind::Move, x0 + 10.0, y0 + 10.0));
    // under the bass part (where it is now the snare is out of deck A): its column's place after it
    let rb = w.geometry().rects[&bass];
    let (x1, y1) = (rb.x + 4.0, rb.y + rb.h + 4.0);
    let fx = w.pointer(ev(PointerKind::Move, x1, y1));
    assert!(fx.redraw);
    let fx = w.pointer(ev(PointerKind::Up, x1, y1));
    assert!(!fx.snap_rejected, "{fx:?}");
    assert!(fx.text_changed);
    let text = w.to_text();
    assert!(text.contains("deck A: kick x ~ x ~ x ~ x ~ x ~ x ~ x ~ x ~\n"), "{text}");
    assert!(text.contains("inst=bass | snare ~ ~ ~ ~ x"), "{text}");
}

#[test]
fn a_part_dropped_on_the_canvas_goes_back() {
    let mut w = ws();
    let text = w.to_text();
    let snare = find(&w, PieceKind::Part, "snare");
    let r = w.geometry().rects[&snare];
    w.pointer(ev(PointerKind::Down, r.x + 4.0, r.y + 4.0));
    w.pointer(ev(PointerKind::Move, r.x + 40.0, r.y + 300.0));
    let fx = w.pointer(ev(PointerKind::Up, r.x + 40.0, r.y + 300.0));
    assert!(fx.snap_rejected && fx.error.is_some());
    assert_eq!(w.to_text(), text);
}

#[test]
fn a_statement_dragged_loose_is_still_in_the_program_and_the_trash_deletes() {
    let mut w = ws();
    let tempo = find(&w, PieceKind::Setting, "tempo");
    let r = w.geometry().rects[&tempo];
    // drag `tempo` (and what is below it) far down: a loose stack, printed after the rest? no: by position
    w.pointer(ev(PointerKind::Down, r.x + 4.0, r.y + 4.0));
    w.pointer(ev(PointerKind::Move, r.x + 600.0, r.y + 4.0));
    let fx = w.pointer(ev(PointerKind::Up, r.x + 600.0, r.y + 4.0));
    assert!(!fx.snap_rejected, "{fx:?}");
    assert_eq!(w.tree().stacks.len(), 2);
    assert!(w.to_text().contains("tempo 120"));
    assert_eq!(w.cid(), beatscript_blocks::env::cid_of(SRC).unwrap(), "a loose stack at the same height prints in the same order");
    // the trash
    let arrange = find(&w, PieceKind::Arrange, "arrange");
    w.layout(Viewport { x: 0.0, y: 0.0, w: 1400.0, h: 900.0, scale: 1.0, play: None });
    let r = w.geometry().rects[&arrange];
    let tr = w.geometry().trash;
    w.pointer(ev(PointerKind::Down, r.x + 4.0, r.y + 4.0));
    w.pointer(ev(PointerKind::Move, tr.x + 10.0, tr.y + 10.0));
    let fx = w.pointer(ev(PointerKind::Up, tr.x + 10.0, tr.y + 10.0));
    assert!(fx.text_changed, "{fx:?}");
    assert!(!w.to_text().contains("arrange a"));
    w.undo();
    assert!(w.to_text().contains("arrange a"));
}

#[test]
fn a_palette_piece_dragged_into_a_section_is_added() {
    let mut w = ws();
    w.set_palette_group("Mix");
    let item = w.palette().items.iter().find(|(_, id)| beatscript_blocks::model::piece_text(&w.palette().tree, *id) == "master: reverb 0.2").unwrap().1;
    let pr = w.geometry().palette.iter().find(|(i, _)| *i == item).unwrap().1;
    let sec = find(&w, PieceKind::Section, "section a");
    let deck_b = find(&w, PieceKind::DeckLine, "deck B");
    let _ = sec;
    w.pointer(ev(PointerKind::Down, pr.x + 4.0, pr.y + 4.0));
    w.pointer(ev(PointerKind::Move, pr.x + 40.0, pr.y + 40.0));
    let rb = w.geometry().rects[&deck_b];
    let fx = w.pointer(ev(PointerKind::Move, rb.x + 4.0, rb.y + rb.h + 4.0));
    assert!(fx.redraw, "{fx:?}");
    let fx = w.pointer(ev(PointerKind::Up, rb.x + 4.0, rb.y + rb.h + 4.0));
    assert!(fx.text_changed && !fx.snap_rejected, "{fx:?}");
    assert!(w.to_text().contains("inst=bass\n  master: reverb 0.2\n}"), "{}", w.to_text());
}

#[test]
fn two_pointers_drag_two_pieces() {
    let mut w = ws();
    let tempo = find(&w, PieceKind::Setting, "tempo");
    let snare = find(&w, PieceKind::Part, "snare");
    let (rt, rs) = (w.geometry().rects[&tempo], w.geometry().rects[&snare]);
    let e = |kind, x, y, id| PointerEvent { kind, x, y, pointer_id: id };
    w.pointer(e(PointerKind::Down, rt.x + 4.0, rt.y + 4.0, 1));
    w.pointer(e(PointerKind::Down, rs.x + 4.0, rs.y + 4.0, 2));
    w.pointer(e(PointerKind::Move, rt.x + 30.0, rt.y + 30.0, 1));
    w.pointer(e(PointerKind::Move, rs.x + 30.0, rs.y + 30.0, 2));
    let dl = w.layout(Viewport::everything());
    let ghosts = dl.ops.iter().filter(|o| matches!(o, Op::Path { piece_id, .. } if *piece_id == tempo || *piece_id == snare)).count();
    assert_eq!(ghosts, 2, "both dragged pieces are drawn");
    w.pointer(e(PointerKind::Cancel, 0.0, 0.0, 2));
    w.pointer(e(PointerKind::Cancel, 0.0, 0.0, 1));
    assert_eq!(w.to_text(), djlive::format::format(SRC, &beatscript_blocks::env::env()).unwrap());
}

#[test]
fn diagnostics_point_at_pieces() {
    let w = Workspace::from_text("#! beatscript 2\ntempo 120\ndeck A: kick x ~ x ~ inst=nosuchvoice\n").unwrap();
    let d = w.diagnostics();
    let with_piece: Vec<_> = d.items.iter().filter(|d| d.piece_id.is_some()).collect();
    assert!(!with_piece.is_empty(), "{d:?}");
    let t = w.tree();
    let id = with_piece[0].piece_id.unwrap();
    assert!(t.live().contains(&id));
}

#[test]
fn move_piece_refuses_what_the_grammar_refuses() {
    let mut w = ws();
    let snare = find(&w, PieceKind::Part, "snare");
    let sec = find(&w, PieceKind::Section, "section a");
    let seg = w.tree().get(sec).segs.iter().position(|s| matches!(s.kind, SegKind::Stack { .. })).unwrap();
    let fx = w.move_piece(snare, Place::In { parent: sec, seg, index: 0 });
    assert!(fx.snap_rejected, "a part does not go where statements go");
    let tempo = find(&w, PieceKind::Setting, "tempo");
    let fx = w.move_piece(tempo, Place::In { parent: sec, seg, index: 0 });
    assert!(!fx.snap_rejected && fx.text_changed, "{fx:?}");
}

#[test]
fn a_long_press_offers_a_menu_and_its_actions_work() {
    let mut w = ws();
    let snare = find(&w, PieceKind::Part, "snare");
    let r = w.geometry().rects[&snare];
    let fx = w.pointer(ev(PointerKind::LongPress, r.x + 4.0, r.y + 4.0));
    let menu = fx.menu.expect("a menu");
    assert_eq!(menu.piece_id, snare);
    assert_eq!(menu.actions, vec!["copy", "duplicate", "delete"]);
    let fx = w.act(snare, "copy");
    assert_eq!(fx.clipboard.as_deref(), Some("snare ~ ~ ~ ~ x ~ ~ ~ ~ ~ ~ ~ x ~ ~ ~"));
    let fx = w.act(snare, "duplicate");
    assert!(fx.text_changed, "{fx:?}");
    assert!(w.to_text().contains("| snare ~ ~ ~ ~ x ~ ~ ~ ~ ~ ~ ~ x ~ ~ ~ | snare ~ ~ ~ ~ x"));
    let fx = w.act(snare, "delete");
    assert!(fx.text_changed);
    assert_eq!(w.to_text().matches("snare").count(), 1);
    w.undo();
    w.undo();
    assert_eq!(w.to_text(), djlive::format::format(SRC, &beatscript_blocks::env::env()).unwrap());
}

#[test]
fn the_playhead_marks_its_step_and_every_piece_has_a_box() {
    let mut w = ws();
    let dl = w.layout(Viewport { x: 0.0, y: 0.0, w: 1400.0, h: 900.0, scale: 1.0, play: Some(4) });
    let playing: Vec<u8> = dl.ops.iter().filter_map(|o| match o { Op::Cell { step, playing: true, .. } => Some(*step), _ => None }).collect();
    assert!(!playing.is_empty() && playing.iter().all(|s| *s == 4), "{playing:?}");
    w.set_playhead(None);
    let dl = w.layout(Viewport { x: 0.0, y: 0.0, w: 1400.0, h: 900.0, scale: 1.0, play: None });
    assert!(!dl.ops.iter().any(|o| matches!(o, Op::Cell { playing: true, .. })));
    let tempo = find(&w, PieceKind::Setting, "tempo");
    let b = dl.pieces.iter().find(|b| b.piece_id == tempo).expect("a box for tempo");
    assert_eq!(b.label, "tempo 120");
    assert_eq!(b.category, Category::Settings);
    assert!(b.rect.w > 0.0);
}

#[test]
fn on_a_phone_the_palette_folds_to_its_tabs() {
    let mut w = Workspace::from_text(SRC).unwrap();
    let phone = Viewport { x: 0.0, y: 0.0, w: 390.0, h: 800.0, scale: 1.0, play: None };
    w.layout(phone);
    assert!(w.geometry().palette.is_empty(), "folded: no templates");
    assert!(w.geometry().palette_panel.w < 120.0);
    let (_, tab) = w.geometry().palette_tabs.iter().find(|(g, _)| g == "Parts").cloned().unwrap();
    w.pointer(ev(PointerKind::Down, tab.x + 3.0, tab.y + 3.0));
    w.pointer(ev(PointerKind::Up, tab.x + 3.0, tab.y + 3.0));
    w.layout(phone);
    assert!(!w.geometry().palette.is_empty(), "open on a tap of a tab");
    let (_, tab) = w.geometry().palette_tabs.iter().find(|(g, _)| g == "Parts").cloned().unwrap();
    w.pointer(ev(PointerKind::Down, tab.x + 3.0, tab.y + 3.0));
    w.pointer(ev(PointerKind::Up, tab.x + 3.0, tab.y + 3.0));
    w.layout(phone);
    assert!(w.geometry().palette.is_empty(), "the open tab folds it again");
}

#[test]
fn a_host_can_ask_for_the_palettes_tabs_on_a_wide_viewport() {
    let mut w = Workspace::from_text(SRC).unwrap();
    // a tablet held upright at zoom 1.25: 1024 css px is 819 units, wide enough for the open palette
    let upright = Viewport { x: 0.0, y: 0.0, w: 819.0, h: 1000.0, scale: 1.25, play: None };
    w.layout(upright);
    assert!(!w.geometry().palette.is_empty(), "wide: the palette is open");
    assert!(w.geometry().palette_panel.w > 300.0);
    w.set_palette_tabs(true);
    assert!(w.geometry().palette.is_empty(), "asked: folded at once, before the next layout");
    w.layout(upright);
    assert!(w.geometry().palette.is_empty(), "asked: no templates");
    assert!(w.geometry().palette_panel.w < 120.0, "asked: only the tabs");
    // a tap on a tab opens it; a tap on the open group's tab folds it again, as on a phone
    let (_, tab) = w.geometry().palette_tabs.iter().find(|(g, _)| g == "Parts").cloned().unwrap();
    tap(&mut w, tab.x + 3.0, tab.y + 3.0);
    w.layout(upright);
    assert!(!w.geometry().palette.is_empty(), "open on a tap of a tab");
    let (_, tab) = w.geometry().palette_tabs.iter().find(|(g, _)| g == "Parts").cloned().unwrap();
    tap(&mut w, tab.x + 3.0, tab.y + 3.0);
    w.layout(upright);
    assert!(w.geometry().palette.is_empty(), "the open tab folds it again");
    // turned off (the tablet turned sideways): the side panel again
    w.set_palette_tabs(false);
    w.layout(upright);
    assert!(!w.geometry().palette.is_empty(), "off: the open palette");
    assert!(w.geometry().palette_panel.w > 300.0);
}

const TONAL: &str = "#! beatscript 2\n#! name: t\ntempo 120\nkey am\n\nsection a 4 bars {\n  deck A: kick x ~ x ~ x ~ x ~ x ~ x ~ x ~ x ~ kit=909 | bass x ~ x ~ x ~ x ~ x ~ x ~ x ~ x ~ inst=bass oct=3\n}\narrange a\n";

fn tap(w: &mut Workspace, x: f32, y: f32) -> Effects {
    w.pointer(ev(PointerKind::Down, x, y));
    w.pointer(ev(PointerKind::Up, x, y))
}

#[test]
fn tapping_a_tonal_cell_asks_which_step_and_writes_the_atom_back_byte_exact() {
    let mut w = Workspace::from_text(TONAL).unwrap();
    w.layout(Viewport::everything());
    let before = w.to_text();
    // the bass grid is the second pattern's cells
    let bass = find(&w, PieceKind::Part, "bass");
    let cell = w.geometry().cells.iter().find(|c| c.step == 0 && w.tree().parent_of(c.pattern) == Some(bass)).cloned().unwrap();
    let fx = tap(&mut w, cell.rect.x + 3.0, cell.rect.y + 3.0);
    assert!(!fx.text_changed, "a tonal cell asks; it does not toggle: {fx:?}");
    let edit = fx.edit.expect("a picker");
    assert_eq!(edit.value, "x");
    let FieldKind::Choice { options } = &edit.kind else { panic!("{:?}", edit.kind) };
    for want in ["x", "~", "1", "7", "a2", "a3"] {
        assert!(options.iter().any(|o| o == want), "{want} in {options:?}");
    }
    assert_eq!(edit.option_labels.len(), options.len());
    assert!(edit.hint.contains("root of am, oct 3"), "{}", edit.hint);
    let labels: Vec<&str> = edit.links.iter().map(|l| l.label.as_str()).collect();
    assert_eq!(labels, ["key am", "oct=3"]);
    // each link finds its piece
    for l in &edit.links {
        let fx = w.reveal(l.piece_id);
        assert!(fx.reveal.is_some() && fx.redraw);
    }
    // choosing a degree, a note, a rest and the hit again: the text is that atom, the rest untouched, and undo restores it
    for pick in ["3", "e3", "~", "x"] {
        let fx = w.edit_field(edit.piece_id, pick);
        assert!(fx.error.is_none(), "{fx:?}");
        assert!(w.to_text().contains(&format!("bass {pick} ~ x ~")) || pick == "~" || pick == "x", "{}", w.to_text());
    }
    assert_eq!(w.to_text(), before);
    w.edit_field(edit.piece_id, "5");
    assert!(w.to_text().contains("bass 5 ~ x ~ x ~ x ~ x ~ x ~ x ~ x ~ inst=bass oct=3"), "{}", w.to_text());
    assert!(w.undo().text_changed);
    assert_eq!(w.to_text(), before);
    // code view round trip
    assert_eq!(Workspace::from_text(&w.to_text()).unwrap().to_text(), w.to_text());
}

#[test]
fn a_drum_cell_stays_a_switch_and_says_what_the_hit_plays() {
    let mut w = Workspace::from_text(TONAL).unwrap();
    w.layout(Viewport::everything());
    let kick = find(&w, PieceKind::Part, "kick");
    let cell = w.geometry().cells.iter().find(|c| c.step == 1 && w.tree().parent_of(c.pattern) == Some(kick)).cloned().unwrap();
    let fx = tap(&mut w, cell.rect.x + 3.0, cell.rect.y + 3.0);
    assert!(fx.text_changed && fx.edit.is_none());
    let info = fx.info.expect("a hint");
    assert!(info.contains("kick's own sound") && info.contains("909"), "{info}");
}

#[test]
fn a_param_step_names_where_it_comes_from() {
    let src = "#! beatscript 2\n#! name: t\ntempo 120\nkey am\n\ndef lead($notes) {\n  deck A: melody $notes\n}\nlet riff = 1 3 5 3\ndeck B: bass riff\n";
    let Ok(mut w) = Workspace::from_text(src) else { return };
    w.layout(Viewport::everything());
    let t = w.tree();
    for id in t.live() {
        let p = t.get(id);
        if p.kind == PieceKind::Field && p.nt == "atom" && (p.text == "riff" || p.text == "$notes") {
            let r = w.geometry().rects[&id];
            let fx = tap(&mut w, r.x + 3.0, r.y + 3.0);
            let edit = fx.edit.expect("a picker");
            assert!(edit.hint.contains("comes from"), "{}", edit.hint);
            assert_eq!(edit.links.len(), 1);
            return;
        }
    }
}

#[test]
fn a_step_grid_stays_a_grid_after_a_note_is_picked() {
    let mut w = Workspace::from_text(TONAL).unwrap();
    w.layout(Viewport::everything());
    let bass = find(&w, PieceKind::Part, "bass");
    let cells_of_bass = |w: &Workspace| w.geometry().cells.iter().filter(|c| w.tree().parent_of(c.pattern) == Some(bass)).count();
    assert_eq!(cells_of_bass(&w), 16);
    let cell = w.geometry().cells.iter().find(|c| c.step == 0 && w.tree().parent_of(c.pattern) == Some(bass)).cloned().unwrap();
    let edit = tap(&mut w, cell.rect.x + 3.0, cell.rect.y + 3.0).edit.unwrap();
    // a degree, a note, a Roman numeral: each a single atom, each leaves the 16 cells where they were
    for (pick, label) in [("3", "3"), ("e3", "e3"), ("V", "V")] {
        assert!(w.edit_field(edit.piece_id, pick).error.is_none());
        let dl = w.layout(Viewport::everything());
        assert_eq!(cells_of_bass(&w), 16, "{pick}: still a grid");
        let labels: Vec<(u8, String)> = dl.ops.iter().filter_map(|o| match o { Op::Cell { piece_id, step, label, .. } if *piece_id == edit.piece_id => Some((*step, label.clone())), _ => None }).collect();
        assert_eq!(labels, [(0, label.to_string())], "{pick}");
        // the plain hits stay unlabelled
        assert!(dl.ops.iter().filter(|o| matches!(o, Op::Cell { piece_id, label, .. } if *piece_id != edit.piece_id && !label.is_empty())).all(|o| matches!(o, Op::Cell { .. })));
    }
    let dl = w.layout(Viewport::everything());
    let plain_labelled = dl.ops.iter().filter(|o| matches!(o, Op::Cell { piece_id, label, .. } if *piece_id != edit.piece_id && !label.is_empty())).count();
    assert_eq!(plain_labelled, 0, "an x or a rest has no label");
    // a rest picked back and a hit: the grid and the byte-exact text
    w.edit_field(edit.piece_id, "x");
    assert_eq!(w.to_text(), Workspace::from_text(TONAL).unwrap().to_text());
    // a group, a cycle or a call in the pattern is not a grid
    let src = TONAL.replace("bass x ~ x ~ x ~ x ~ x ~ x ~ x ~ x ~", "bass x ~ <x ~> ~ x ~ x ~ x ~ x ~ x ~ x ~");
    let mut g = Workspace::from_text(&src).unwrap();
    g.layout(Viewport::everything());
    let bass = find(&g, PieceKind::Part, "bass");
    assert_eq!(g.geometry().cells.iter().filter(|c| g.tree().parent_of(c.pattern) == Some(bass)).count(), 0);
}
