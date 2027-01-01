//! List the stored programs the storage gate would refuse today (read-only: nothing is changed or deleted).
//!
//! `cargo run -p beatscript-serve --example audit_store -- <data>/programs`

use std::path::PathBuf;
use std::sync::Arc;

/// The programs a stored program draws on are read from the same directory, as the server reads them from its store.
struct Dir(PathBuf);

impl djlive::env::Snippets for Dir {
    fn resolve(&self, query: &str) -> Result<(String, String), String> {
        let gone = || djlive::env::not_here(query);
        if !beatscript_api::known::is_cid(query) {
            return Err(gone());
        }
        let body = std::fs::read(self.0.join(format!("{query}.json"))).map_err(|_| gone())?;
        let v: serde_json::Value = serde_json::from_slice(&body).map_err(|_| gone())?;
        v["text"].as_str().map(|t| (query.to_string(), t.to_string())).ok_or_else(gone)
    }
}

fn main() {
    let dir = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "data/programs".into()));
    beatscript_api::known::set_source(Arc::new(Dir(dir.clone())));
    let bad = beatscript_serve::gate::audit_dir(&dir);
    let total = std::fs::read_dir(&dir).map(|rd| rd.flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".json")).count()).unwrap_or(0);
    for (name, why) in &bad {
        println!("{name}\t{why}");
    }
    eprintln!("{} of {total} stored programs would not be admitted today", bad.len());
}
