//! The corpus the tests read: every example program, and 20 `generate` outputs across genres.
#![allow(dead_code)]

pub fn examples() -> Vec<(String, String)> {
    let mut out = dir_programs(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/beatscript"), "");
    // the site's own examples: what beatscript.app opens from its example list
    out.extend(dir_programs(concat!(env!("CARGO_MANIFEST_DIR"), "/../../site/examples"), "site/"));
    out
}

fn dir_programs(dir: &str, prefix: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut paths: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().and_then(|x| x.to_str()) == Some("beatscript")).collect();
    paths.sort();
    for p in paths {
        out.push((format!("{prefix}{}", p.file_name().unwrap().to_string_lossy()), std::fs::read_to_string(&p).unwrap()));
    }
    out
}

pub fn generated() -> Vec<(String, String)> {
    use beatscript_api::generate::{generate, genres, GenRequest};
    let gs = genres();
    assert!(gs.len() >= 10, "the generator has genres: {gs:?}");
    gs.iter()
        .cycle()
        .take(20)
        .enumerate()
        .map(|(i, g)| {
            let req = GenRequest { genre: g.clone(), bpm: None, key: String::new(), length: ["short", "standard", "long"][i % 3].into(), seed: format!("{}", 1000 + i * 37), ending: if i % 4 == 3 { "loop".into() } else { String::new() } };
            (format!("gen-{i:02}-{g}"), generate(&req).unwrap_or_else(|e| panic!("generate {g}: {e}")).text)
        })
        .collect()
}

/// The programs the web can read (`import` needs a snippet store the web has not).
pub fn corpus() -> Vec<(String, String)> {
    let env = beatscript_blocks::env::env();
    examples().into_iter().chain(generated()).filter(|(_, src)| djlive::format::format(src, &env).is_ok()).collect()
}
