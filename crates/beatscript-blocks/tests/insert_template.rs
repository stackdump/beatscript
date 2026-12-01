//! `insert_template`: a phone's "add" puts a palette template where a drop would, without a pointer; the text still reads.

use beatscript_blocks::*;

const SRC: &str = "#! beatscript 2\ntempo 124\nkey am\n\nsection verse 8 bars {\n  deck A: kick x ~ ~ ~ x ~ ~ ~\n}\narrange verse\n";
const VP: Viewport = Viewport { x: 0.0, y: 0.0, w: 1400.0, h: 900.0, scale: 1.0, play: None };

fn item(w: &Workspace, text: &str) -> u32 {
    w.palette_templates().into_iter().find(|t| t.2 == text).unwrap_or_else(|| panic!("no template {text}")).1
}

fn id_of(w: &mut Workspace, label_start: &str) -> u32 {
    w.layout(VP).pieces.iter().find(|p| p.label.starts_with(label_start)).unwrap_or_else(|| panic!("no piece {label_start}")).piece_id
}

#[test]
fn a_statement_goes_right_after_the_anchor() {
    let mut w = Workspace::from_text(SRC).unwrap();
    w.layout(VP);
    let cid = w.cid();
    let anchor = id_of(&mut w, "key");
    let t = item(&w, "swing 0.1");
    let fx = w.insert_template(t, Some(anchor));
    assert!(fx.error.is_none(), "{:?}", fx.error);
    assert!(fx.text_changed);
    let text = w.to_text();
    let k = text.find("key am").unwrap();
    assert!(text[k..].contains("swing 0.1"), "{text}");
    assert!(text.find("swing 0.1").unwrap() > k && text.find("swing 0.1").unwrap() < text.find("section").unwrap(), "{text}");
    w.undo();
    assert_eq!(w.cid(), cid, "undo puts the program back");
}

#[test]
fn a_statement_with_no_anchor_goes_to_the_end() {
    let mut w = Workspace::from_text(SRC).unwrap();
    w.layout(VP);
    let t = item(&w, "tempo 120");
    assert!(w.insert_template(t, None).error.is_none());
    assert!(w.to_text().trim_end().ends_with("tempo 120"), "{}", w.to_text());
}

#[test]
fn a_part_goes_into_the_deck_line_it_is_added_to() {
    let mut w = Workspace::from_text(SRC).unwrap();
    w.layout(VP);
    let deck = id_of(&mut w, "deck A");
    let t = item(&w, "snare ~ ~ ~ ~ x ~ ~ ~");
    let fx = w.insert_template(t, Some(deck));
    assert!(fx.error.is_none(), "{:?}", fx.error);
    assert!(w.to_text().contains("snare"), "{}", w.to_text());
}

#[test]
fn a_part_with_nowhere_to_go_is_refused_and_nothing_changes() {
    let mut w = Workspace::from_text(SRC).unwrap();
    w.layout(VP);
    let cid = w.cid();
    let t = item(&w, "snare ~ ~ ~ ~ x ~ ~ ~");
    let fx = w.insert_template(t, None);
    assert!(fx.error.is_some());
    assert_eq!(w.cid(), cid);
}
