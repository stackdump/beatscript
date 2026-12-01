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
