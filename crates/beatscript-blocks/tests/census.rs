//! What is still raw over the corpus (`cargo test -p beatscript-blocks --test census -- --nocapture` prints it), and a
//! floor under v1's coverage so a change that loses a form fails.

mod common;
use beatscript_blocks::generated::PieceKind;
use beatscript_blocks::Workspace;
use std::collections::BTreeMap;

#[test]
fn coverage_census() {
    let (mut stmts, mut raws, mut values) = (0usize, 0usize, 0usize);
    let mut by_word: BTreeMap<String, (usize, String)> = BTreeMap::new();
    for (name, src) in common::corpus() {
        let ws = Workspace::from_text(&src).unwrap_or_else(|d| panic!("{name}: {d}"));
        let t = ws.tree();
        for id in t.live() {
            let p = t.get(id);
            let raw = matches!(p.kind, PieceKind::Raw | PieceKind::RawValue);
            if p.is_statement() && p.kind != PieceKind::Comment {
                stmts += 1;
                if p.kind == PieceKind::Raw {
                    raws += 1;
                }
            }
            if p.kind == PieceKind::RawValue {
                values += 1;
            }
            if raw {
                let line = p.text.lines().next().unwrap_or("").trim().to_string();
                let mut word = line.split([' ', '(']).next().unwrap_or("").to_string();
                if p.kind == PieceKind::RawValue {
                    word = format!("(value) {word}");
                }
                let e = by_word.entry(word).or_insert((0, String::new()));
                e.0 += 1;
                if e.1.is_empty() {
                    e.1 = format!("{name}: {}", line.chars().take(100).collect::<String>());
                }
            }
        }
    }
    let mut v: Vec<_> = by_word.into_iter().collect();
    v.sort_by(|a, b| b.1 .0.cmp(&a.1 .0));
    for (w, (n, ex)) in &v {
        println!("{n:>4}  {w:<20} {ex}");
    }
    let pct = 100.0 * (stmts - raws) as f64 / stmts as f64;
    println!("statements {stmts}, raw {raws}, raw values {values}: {pct:.1}% modelled");
    // the floor: what is left raw is music from elsewhere (seed slices) and host-only lines (docs/blocks.md)
    assert!(pct >= 99.5, "coverage fell to {pct:.1}%");
    assert!(raws <= 6, "{raws} raw statements");
}
