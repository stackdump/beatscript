//! The generated piece kinds and snapping table are the grammar's (docs/blocks.md, "Generated from grammar.ebnf").

#[test]
fn generated_rs_is_the_grammars() {
    let want = beatscript_blocks::codegen::generate(djlive::grammar::SOURCE).unwrap_or_else(|e| panic!("{e}"));
    let have = include_str!("../src/generated.rs");
    assert!(have == want, "src/generated.rs is out of date with crates/djlive/grammar.ebnf: run `cargo run -p beatscript-blocks --bin blocks-codegen`");
}

#[test]
fn every_v1_reachable_production_has_a_piece_or_falls_back_to_raw() {
    let g = djlive::grammar::grammar();
    let problems = beatscript_blocks::codegen::coverage_problems(&g);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    // and the walk really reaches the productions v1 is about
    let r = beatscript_blocks::codegen::reachable(&g);
    for n in ["setting", "let", "def", "section", "arrange", "headed", "part", "pattern", "call", "param", "control", "invoke"] {
        assert!(r.contains(n), "`{n}` is reachable from statement");
    }
}

#[test]
fn every_piece_kind_names_a_nonterminal_of_the_grammar() {
    use beatscript_blocks::generated::{PieceKind, NONTERMINALS};
    for k in PieceKind::ALL {
        let nt = k.nonterminal();
        assert!(nt.is_empty() || NONTERMINALS.contains(&nt), "{k:?} stands for `{nt}`, which the grammar does not have");
    }
}
