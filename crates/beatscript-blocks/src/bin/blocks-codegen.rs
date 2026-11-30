//! Writes `src/generated.rs` from `crates/djlive/grammar.ebnf` (docs/blocks.md, "Generated from grammar.ebnf").
//!
//!   cargo run -p beatscript-blocks --bin blocks-codegen            # rewrite the file
//!   cargo run -p beatscript-blocks --bin blocks-codegen -- --check # exit 1 when the file is out of date
//!
//! The generator is `src/codegen.rs`, compiled in here on its own, so a broken `generated.rs` can always be rewritten.

#[path = "../codegen.rs"]
#[allow(dead_code)]
mod codegen;

fn main() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = root.join("src/generated.rs");
    let text = match codegen::generate(djlive::grammar::SOURCE) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("blocks-codegen: {e}");
            std::process::exit(2);
        }
    };
    if std::env::args().any(|a| a == "--check") {
        if std::fs::read_to_string(&out).ok().as_deref() != Some(text.as_str()) {
            eprintln!("blocks-codegen: {} is out of date: run `cargo run -p beatscript-blocks --bin blocks-codegen`", out.display());
            std::process::exit(1);
        }
        return;
    }
    std::fs::write(&out, text).expect("write src/generated.rs");
    println!("wrote {}", out.display());
}
