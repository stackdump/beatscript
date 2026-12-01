//! Dump the formatted text of every example program and of 20 generate outputs (for developing the piece model).
use beatscript_api::generate::{generate, genres, GenRequest};
fn main() {
    let env = beatscript_blocks::env::env();
    let out = std::path::Path::new("target/blocks-dump");
    std::fs::create_dir_all(out).unwrap();
    for e in std::fs::read_dir("../../examples/beatscript").unwrap() {
        let p = e.unwrap().path();
        if p.extension().and_then(|x| x.to_str()) != Some("beatscript") { continue }
        let src = std::fs::read_to_string(&p).unwrap();
        match djlive::format::format(&src, &env) {
            Ok(t) => std::fs::write(out.join(p.file_name().unwrap()), t).unwrap(),
            Err(d) => println!("{}: does not format: {}", p.display(), d.first().map(|d| d.message.clone()).unwrap_or_default()),
        }
    }
    let gs = genres();
    for (i, g) in gs.iter().cycle().take(20).enumerate() {
        let req = GenRequest { genre: g.clone(), bpm: None, key: String::new(), length: ["short", "standard", "long"][i % 3].into(), seed: format!("{}", 1000 + i * 37), ending: String::new() };
        match generate(&req) {
            Ok(gen) => std::fs::write(out.join(format!("gen-{i:02}-{g}.beatscript")), djlive::format::format(&gen.text, &env).unwrap_or_else(|_| format!("UNFORMATTABLE\n{}", gen.text))).unwrap(),
            Err(e) => println!("gen {g}: {e}"),
        }
    }
}
