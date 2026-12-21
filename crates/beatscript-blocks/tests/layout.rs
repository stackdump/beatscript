//! The display list (docs/blocks.md, "The display list"): snapshot tests of a few small programs, and what every layout
//! of the corpus holds to. `BLESS=1 cargo test -p beatscript-blocks --test layout` rewrites the snapshots.

mod common;
use beatscript_blocks::*;

const VP: Viewport = Viewport { x: 0.0, y: 0.0, w: 1200.0, h: 800.0, scale: 1.0, play: None };

fn snapshot(name: &str, src: &str) {
    let mut ws = Workspace::from_text(src).unwrap();
    let dl = ws.layout(VP);
    let json = serde_json::to_string_pretty(&dl).unwrap() + "\n";
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots").join(format!("{name}.json"));
    if std::env::var("BLESS").is_ok() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &json).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("{} is missing: BLESS=1 writes it", path.display()));
    assert!(want == json, "the display list of {name} changed: BLESS=1 rewrites tests/snapshots/{name}.json after a look at the difference");
}

#[test]
fn snapshot_settings_and_a_deck_line() {
    snapshot("settings-deck", "#! beatscript 2\ntempo 128\nkey am\ndeck A: kick x ~ x ~ x ~ x ~ x ~ x ~ x ~ x ~ | hihat ~ x ~ x vel=60..90\n");
}

#[test]
fn snapshot_a_section_with_calls_and_a_ramp() {
    snapshot("section-calls", "#! beatscript 2\nsection drop 8 bars {\n  master: filter lp 800 -> 9100 over 8 bars exp\n  deck B: bass <1 5> inst=sub-bass | melody markov(0.4, 7) inst=square-lead\n}\narrange drop\n");
}

#[test]
fn snapshot_raw_and_comments() {
    snapshot("raw-comments", "#! beatscript 2\n# a note\ntempo 120  # fast\nsection a 4 bars {\n  deck A: kick x ~ x ~\n  evolve every 4 bars {\n    kick: rotate 1\n    for 4 gens\n  }\n}\narrange {\n  a\n}\n");
}

#[test]
fn every_layout_of_the_corpus_is_drawable_and_covers_every_piece() {
    for (name, src) in common::corpus() {
        let mut ws = Workspace::from_text(&src).unwrap();
        let dl = ws.layout(Viewport::everything());
        let mut paths = 0;
        for op in &dl.ops {
            match op {
                Op::Path { d, bbox, .. } => {
                    paths += 1;
                    assert!(d.starts_with('M') && d.ends_with('Z'), "{name}: a path is closed: {d}");
                    assert!(d.chars().all(|c| c.is_ascii_digit() || " .-MLQAZ".contains(c)), "{name}: a path uses M L Q A Z only: {d}");
                    assert!(bbox.w > 0.0 && bbox.h > 0.0, "{name}: a path has a box");
                }
                Op::Text { text, size, .. } => assert!(*size > 0.0 && !text.contains('\n'), "{name}: a text op is one line"),
                Op::Cell { w, h, .. } => assert!(*w > 0.0 && *h > 0.0),
                Op::Highlight { .. } => {}
            }
        }
        assert!(paths > 0, "{name}");
        // every printed piece has a place on the canvas, so a host can find it
        let t = ws.tree();
        for id in t.live() {
            assert!(ws.geometry().rects.contains_key(&id), "{name}: piece {id} ({:?}) is not laid out", t.get(id).kind);
        }
    }
}

/// A def's `$name` and the parameter it names are drawn in the Variable colour; a written-out value stays a white field.
/// Colour only: the text and the CID are the program's own.
#[test]
fn variables_have_their_own_colour() {
    use beatscript_blocks::generated::PieceKind;
    let src = "#! beatscript 2\ntempo 140\n\ndef wub(rate, bars) {\n  deck A: bass c1 ~ c1 ~\n  repeat $bars every $rate bars {\n    master: filter lp 300 -> 2800 over $rate bars\n  }\n}\nsection drop 4 bars {\n  wub(1, 4)\n}\narrange drop\n";
    let env = beatscript_blocks::env::env();
    let mut ws = Workspace::from_text(src).unwrap();
    assert_eq!(ws.to_text(), djlive::format::format(src, &env).unwrap());
    assert_eq!(ws.cid(), beatscript_blocks::env::cid_of(src).unwrap());
    let dl = ws.layout(Viewport::everything());
    let t = ws.tree();
    let fill_of = |text: &str| -> Vec<(Category, Rgba)> {
        let ids: Vec<_> = t.live().into_iter().filter(|id| t.get(*id).kind == PieceKind::Field && t.get(*id).text == text).collect();
        assert!(!ids.is_empty(), "no field {text}");
        dl.ops.iter().filter_map(|o| match o { Op::Path { piece_id, fill, category, .. } if ids.contains(piece_id) => Some((*category, *fill)), _ => None }).collect()
    };
    let var = (Category::Variable, beatscript_blocks::layout::color(Category::Variable));
    for v in ["$bars", "$rate", "rate", "bars"] {
        let got = fill_of(v);
        assert!(!got.is_empty() && got.iter().all(|g| *g == var), "{v}: {got:?}");
    }
    for v in ["140", "300", "1", "4"] {
        assert!(fill_of(v).iter().all(|(c, f)| *c == Category::Value && *f == beatscript_blocks::layout::FIELD_FILL), "{v} is a plain value");
    }
    assert_ne!(var.1, beatscript_blocks::layout::color(Category::Settings));
    assert_ne!(var.1, beatscript_blocks::layout::FIELD_FILL);
}

/// A line's target (`master:`, `deck A:`, `deck $deck:`) is a label: a dark tab behind bold words, the deck a word in it
/// (still its own field to tap), not a white field. Drawing only: the text and the CID are the program's own.
#[test]
fn line_targets_are_labels() {
    use beatscript_blocks::generated::PieceKind;
    let src = "#! beatscript 2\ntempo 140\n\ndef groove(deck) {\n  deck $deck: kick x ~ ~ ~\n}\nsection drop 4 bars {\n  deck A: kick x ~ x ~\n  master: filter lp 300 -> 2800 over 4 bars\n  deck B: level 0.5\n  groove(A)\n}\narrange drop\n";
    let env = beatscript_blocks::env::env();
    let mut ws = Workspace::from_text(src).unwrap();
    assert_eq!(ws.to_text(), djlive::format::format(src, &env).unwrap());
    assert_eq!(ws.cid(), beatscript_blocks::env::cid_of(src).unwrap());
    let dl = ws.layout(Viewport::everything());
    let tabs: Vec<Rect> = dl.ops.iter().filter_map(|o| match o { Op::Path { category: Category::Label, bbox, .. } => Some(*bbox), _ => None }).collect();
    let inside = |x: f32, y: f32| tabs.iter().any(|r| x >= r.x && x <= r.x + r.w && y >= r.y - 4.0 && y <= r.y + r.h + 4.0);
    // every target word is bold and on a tab: master:, deck (x4: three deck lines and a deck control), :
    // the words a statement draws (not a field's own text: the def's parameter named deck is a variable, not a target)
    let fields: std::collections::BTreeSet<PieceId> = ws.tree().live().into_iter().filter(|id| ws.tree().get(*id).kind == PieceKind::Field).collect();
    let words: Vec<(String, f32, f32, bool)> = dl.ops.iter().filter_map(|o| match o { Op::Text { text, x, y, bold, piece_id, .. } if !fields.contains(piece_id) => Some((text.clone(), *x, *y, *bold)), _ => None }).collect();
    for w in ["master:", "deck"] {
        let hits: Vec<_> = words.iter().filter(|t| t.0 == w).collect();
        assert!(!hits.is_empty(), "no {w}");
        assert!(hits.iter().all(|t| t.3 && inside(t.1 + 1.0, t.2 - 4.0)), "{w} is a bold word on a tab: {hits:?}");
    }
    assert_eq!(tabs.len(), 4, "deck $deck:, deck A:, master:, deck B: {tabs:?}");
    // the deck in a target is a bold word, not a white field pill, and it is still a field with a place to tap
    let t = ws.tree();
    let decks: Vec<_> = t.live().into_iter().filter(|id| t.get(*id).kind == PieceKind::Field && t.get(*id).nt == "deck").collect();
    assert_eq!(decks.len(), 3, "$deck, A, B");
    for d in &decks {
        assert!(!dl.ops.iter().any(|o| matches!(o, Op::Path { piece_id, .. } if piece_id == d)), "deck {} has no pill", t.get(*d).text);
        assert!(dl.ops.iter().any(|o| matches!(o, Op::Text { piece_id, bold: true, .. } if piece_id == d)), "deck {} is a bold word", t.get(*d).text);
    }
    let var = dl.ops.iter().find_map(|o| match o { Op::Text { text, color, .. } if text == "$deck" => Some(*color), _ => None });
    assert_eq!(var, Some(beatscript_blocks::layout::color(Category::Variable)), "a $deck in a target keeps the variable colour");
}

#[test]
fn the_hosts_chrome_before_its_first_layout_folds_the_palette_on_every_program() {
    // the page sets its chrome on a new workspace before it has laid one out (blocks.js `_chrome`: set_palette, set_trash,
    // set_palette_tabs, whose relayout uses the workspace's own starting viewport). The 'capacity overflow' trap that came
    // through this path in WebKit was the page's (two inits of the package at once, js/blocks-model.js singleFlight), not
    // this arithmetic: it holds for every program, and the next real layout replaces that geometry
    let mut tried = 0;
    for (name, src) in common::corpus().into_iter().chain([("empty".to_string(), String::new())]) {
        let Ok(mut ws) = Workspace::from_text(&src) else { continue };
        ws.set_palette(true);
        ws.set_trash(true);
        ws.set_palette_tabs(true);
        let g = ws.geometry();
        assert!(g.palette.is_empty(), "{name}: folded to its tabs at once");
        assert!(!g.palette_tabs.is_empty() && g.palette_panel.w > 0.0 && g.palette_panel.w < 120.0, "{name}: only the tabs");
        assert!(g.rects.values().all(|r| r.x.is_finite() && r.y.is_finite() && r.w >= 0.0 && r.h >= 0.0), "{name}: a piece's box");
        let dl = ws.layout(Viewport { x: 0.0, y: 0.0, w: 667.2, h: 955.2, scale: 1.25, play: None });
        assert!(!dl.ops.is_empty(), "{name}: the first real layout draws");
        assert!(ws.geometry().palette_panel.h > 955.0, "{name}: the real viewport's height");
        tried += 1;
    }
    assert!(tried >= 70, "{tried}");
}
