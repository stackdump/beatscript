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

/// Arrange mutations: a C-block whose body is lines of section names and `~`/`@` mutation lines, and whose tail after the
/// `}` (`loop 4 then outro end`) is a foot of its own.
const MUTATIONS: &str = "#! beatscript 2\ntempo 126\n\nsection intro 4 bars {\n  deck A: kick x ~ ~ ~\n}\nsection drop 8 bars {\n  deck A: kick x ~ x ~\n}\nsection outro 4 bars {\n  deck A: kick x ~ ~ ~\n}\nlet hats = x x x x\nlet acid_a = c2 ~ c3 ~\nlet hoov = c4 e4 g4 ~\narrange {\n  intro drop\n  ~ acid_a rot 2 | accent 0.2, hoov up 2\n  drop\n  ~3 control off  # quiet from the third pass\n  @ hoov rev\n  drop\n} loop 4 then outro end\n";

#[test]
fn an_arrange_block_is_a_c_block_with_a_foot_and_keeps_its_cid() {
    let env = beatscript_blocks::env::env();
    let mut w = Workspace::from_text(MUTATIONS).unwrap();
    assert_eq!(w.to_text(), djlive::format::format(MUTATIONS, &env).unwrap());
    assert_eq!(w.cid(), beatscript_blocks::env::cid_of(MUTATIONS).unwrap());
    let t = w.tree();
    assert!(t.live().iter().all(|id| !matches!(t.get(*id).kind, PieceKind::Raw | PieceKind::RawValue)), "nothing in this program is raw");
    let block = find(&w, PieceKind::ArrangeBlock, "arrange {");
    assert_eq!(t.get(block).category(), Category::Structure);
    let Some(SegKind::Stack { items, accepts }) = t.get(block).segs.iter().map(|s| &s.kind).find(|k| matches!(k, SegKind::Stack { .. })) else { panic!("a mouth") };
    assert_eq!(*accepts, "arr_gap");
    let items = items.clone();
    let kinds: Vec<PieceKind> = items.iter().map(|c| t.get(*c).kind).collect();
    assert_eq!(kinds, vec![PieceKind::ArrLine, PieceKind::Mutation, PieceKind::ArrLine, PieceKind::Mutation, PieceKind::Mutation, PieceKind::ArrLine]);
    // the mutation's targets and ops are pieces: `acid_a` `rot 2 | accent 0.2`, `hoov` `up 2`
    let m = items[1];
    let ops: Vec<String> = t.subtree(m).into_iter().filter(|c| t.get(*c).kind == PieceKind::Op).map(|c| piece_text(t, c)).collect();
    assert_eq!(ops, vec!["rot 2", "accent 0.2", "up 2"]);
    // the foot: `loop`, a count field, `then`, the coda's names, `end`; drawn under the body
    let foot_count = t.get(block).children().into_iter().find(|c| t.get(*c).kind == PieceKind::Field && t.get(*c).text == "4").expect("the pass count is a field");
    let dl = w.layout(vp());
    let r = w.geometry().rects[&block];
    let body_bottom = items.iter().map(|c| w.geometry().rects[c].y + w.geometry().rects[c].h).fold(0.0f32, f32::max);
    let loop_y = dl.ops.iter().find_map(|o| match o { Op::Text { piece_id, text, y, .. } if *piece_id == block && text == "loop" => Some(*y), _ => None }).expect("the foot says loop");
    assert!(loop_y > body_bottom && loop_y < r.y + r.h, "the foot is under the body: {loop_y} in ({body_bottom}, {})", r.y + r.h);
    // the count edits like any number, and the text says so
    let fx = w.edit_field(foot_count, "6");
    assert!(fx.text_changed, "{fx:?}");
    assert!(w.to_text().contains("} loop 6 then outro end\n"));
    w.undo();
    assert_eq!(w.cid(), beatscript_blocks::env::cid_of(MUTATIONS).unwrap());
}

#[test]
fn an_arrange_block_takes_names_and_mutations_but_not_statements() {
    let mut w = Workspace::from_text(MUTATIONS).unwrap();
    w.layout(vp());
    let block = find(&w, PieceKind::ArrangeBlock, "arrange {");
    let si = w.tree().get(block).segs.iter().position(|s| matches!(s.kind, SegKind::Stack { .. })).unwrap();
    // a section's statement does not go in
    let deck = find(&w, PieceKind::DeckLine, "deck A: kick x ~ x ~");
    let text = w.to_text();
    let fx = w.move_piece(deck, Place::In { parent: block, seg: si, index: 0 });
    assert!(fx.error.is_some() && w.to_text() == text, "{fx:?}");
    // a mutation line moves within the body, and the program reads
    let m = find(&w, PieceKind::Mutation, "@ hoov rev");
    let fx = w.move_piece(m, Place::In { parent: block, seg: si, index: 0 });
    assert!(fx.error.is_none() && fx.text_changed, "{fx:?}");
    assert!(w.to_text().contains("arrange {\n  @ hoov rev\n"), "{}", w.to_text());
    w.undo();
    assert_eq!(w.to_text(), text);
}

#[test]
fn named_and_bare_arrange_blocks_and_their_tails() {
    for (src, tail) in [
        ("arrange {\n  intro\n}\n", "}\n"),
        ("arrange {\n  intro\n} loop\n", "} loop\n"),
        ("arrange {\n  intro\n} end\n", "}\n"), // `end` is the default: the formatter drops it
        ("arrange {\n  intro\n  ~ hats thin 0.25\n} loop 2 then end\n", "} loop 2 then end\n"),
        ("arrange main: {\n  intro\n  ~ control on\n} then outro\n", "} then outro\n"),
    ] {
        let prog = format!("#! beatscript 2\ntempo 120\n\nsection intro 4 bars {{\n  deck A: kick x ~ ~ ~\n}}\nsection outro 4 bars {{\n  deck A: kick x ~ ~ ~\n}}\nlet hats = x x x x\n{src}");
        let w = Workspace::from_text(&prog).unwrap_or_else(|d| panic!("{src}: {d:?}"));
        assert_eq!(w.cid(), beatscript_blocks::env::cid_of(&prog).unwrap(), "{src}");
        assert!(w.to_text().ends_with(tail), "{src}");
        let t = w.tree();
        assert!(t.live().iter().any(|id| t.get(*id).kind == PieceKind::ArrangeBlock), "{src}: {}", w.to_text());
        assert!(t.live().iter().all(|id| t.get(*id).kind != PieceKind::Raw), "{src}");
    }
}

/// "dubstep 140 v4" (site/examples): its def repeats count in `$bars` and `$rate`, and its sections say `wheel play`
/// with no `do`. Both were raw text; both are pieces, and the program keeps its CID.
#[test]
fn param_counted_repeats_and_bare_registry_lines_are_pieces() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../site/examples/hand-dubstep-140-v4.beatscript")).unwrap();
    let env = beatscript_blocks::env::env();
    let w = Workspace::from_text(&src).unwrap();
    assert_eq!(w.to_text(), djlive::format::format(&src, &env).unwrap());
    assert_eq!(w.cid(), beatscript_blocks::env::cid_of(&src).unwrap());
    let t = w.tree();
    let raw: Vec<String> = t.live().into_iter().filter(|id| matches!(t.get(*id).kind, PieceKind::Raw | PieceKind::RawValue)).map(|id| piece_text(t, id)).collect();
    assert!(raw.is_empty(), "raw in dubstep v4: {raw:?}");
    let rep = find(&w, PieceKind::Repeat, "repeat $bars every $rate bars");
    let fields: Vec<String> = t.get(rep).children().iter().filter(|c| t.get(**c).kind == PieceKind::Field).map(|c| t.get(*c).text.clone()).collect();
    assert_eq!(fields, ["$bars", "$rate"]);
    let wheel = find(&w, PieceKind::Control, "wheel key transpose=1");
    assert!(matches!(&t.get(wheel).segs[0].kind, SegKind::Kw(k) if k == "wheel"), "the noun leads the piece");
}

/// The words the language gained in December: a deck's and the master's newer actions, a part's newer params, audio on a
/// deck, cues and clips on the loop row. A line with one is a piece whose values are fields, and the program keeps its CID.
#[test]
fn the_newer_words_are_pieces_and_a_param_is_not_a_step() {
    let env = beatscript_blocks::env::env();
    let src = "#! beatscript 2\ntempo 120\nkey am\nsection a 8 bars {\n  deck A: trim -3db\n  deck A: resonator bell\n  deck A: resonator decay 0.55\n  deck A: resonator a2 0.1 -> 0.45 over 8 bars\n  master: comp on\n  master: trim 1.5db\n  master: tape 0 -> 0.3 over 8 bars\n  master: noise 0.1\n  master: tilt dark\n  master: low 3db\n  master: mid -1.5db\n  master: high 0db -> 6db over 8 bars\n  master: loudness -14\n  master: limit off\n  deck B: bass 1 ~ 3 ~ tone=20 swing=0.2 gain=+6db\n}\narrange a\n";
    let mut w = Workspace::from_text(src).unwrap_or_else(|d| panic!("{d}"));
    assert_eq!(w.to_text(), djlive::format::format(src, &env).unwrap());
    assert_eq!(w.cid(), beatscript_blocks::env::cid_of(src).unwrap());
    let t = w.tree();
    let raw: Vec<String> = t.live().into_iter().filter(|id| matches!(t.get(*id).kind, PieceKind::Raw | PieceKind::RawValue)).map(|id| piece_text(t, id)).collect();
    assert!(raw.is_empty(), "raw: {raw:#?}");
    let bass = find(&w, PieceKind::Part, "bass");
    let t = w.tree();
    let params: Vec<String> = t.subtree(bass).into_iter().filter(|c| t.get(*c).kind == PieceKind::Param).map(|c| piece_text(t, c)).collect();
    assert_eq!(params.len(), 3, "{params:?}");
    let steps: Vec<String> = t.subtree(bass).into_iter().filter(|c| t.get(*c).nt == "atom").map(|c| t.get(c).text.clone()).collect();
    assert_eq!(steps, ["1", "~", "3", "~"], "a param is not a step of the pattern");
    // a word of a fixed set is a picker, and a pick writes back
    let on = t.live().into_iter().find(|id| t.get(*id).nt == "told" && t.get(*id).text == "on").expect("comp's word is a field");
    assert!(matches!(&t.get(on).field, Some(FieldKind::Choice { options }) if options.contains(&"off".to_string())));
    let fx = w.edit_field(on, "off");
    assert!(fx.error.is_none() && w.to_text().contains("master: comp off"), "{fx:?}");
}

#[test]
fn audio_on_a_deck_cues_and_row_clips_are_pieces() {
    for f in ["audio-stems", "say-phonon-140"] {
        let src = std::fs::read_to_string(format!("{}/../../examples/beatscript/{f}.beatscript", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let w = Workspace::from_text(&src).unwrap_or_else(|d| panic!("{f}: {d}"));
        assert_eq!(w.cid(), beatscript_blocks::env::cid_of(&src).unwrap());
        let t = w.tree();
        let raw: Vec<String> = t.live().into_iter().filter(|id| t.get(*id).kind == PieceKind::Raw).map(|id| piece_text(t, id)).filter(|s| !s.trim_start().starts_with("sample ")).collect();
        assert!(raw.is_empty(), "{f}: {raw:#?}");
    }
}
