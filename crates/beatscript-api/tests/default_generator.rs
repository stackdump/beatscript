//! No default lags the seeded generator: a default is what a new listener hears first.
//!
//! A default (the radio's station, what "Insert as reference" writes, a completion, an example to copy out of the docs or the
//! MCP tools' text) is on the latest version, [`GENERATOR_VERSION`]. A version older than it is right only where a thing must
//! stay the same (a saved program, a frozen test, a track picked on purpose), and then it is in [`PINS`], with why. So a new
//! generator version cannot ship half way: raising the constant fails here, at every place that still says the old one.
//!
//! After a bump: `BEATSCRIPT_BLESS=1 cargo test -p beatscript-api --test default_generator --test station` moves them all (read
//! the diff: a genre's parts and sections can differ between versions), then scripts/regenerate.sh.
//!
//! The page's behaviour is held in site/test/generate-unit.mjs (every default, by calling it), the MCP tools' in
//! beatscript-serve (mcp/tools.rs), the completions' in beatscriptls (tests/gen_complete.rs).

use std::path::{Path, PathBuf};

use beatscript_api::generate::GENERATOR_VERSION;

/// What counts as naming a version in a file.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Rule {
    /// Any `gen@N` or `seeded@N` outside a comment (and outside a Rust file's `#[cfg(test)]`): text a person sees, or a call that runs.
    Code,
    /// A call that can be copied, `gen@N GENRE ...`: prose may name an old version, an example may not.
    Calls,
}

/// The surfaces: a file, or a directory (walked) and the endings read in it.
const SURFACES: &[(&str, &[&str], Rule)] = &[
    // the site: the home page, the editor, Generate, Insert as reference, the radio, the embeds and the npm packages
    ("site/web", &["js", "html", "json"], Rule::Code),
    ("site/embed", &["js", "md"], Rule::Code),
    ("site/player/src", &["js", "ts"], Rule::Code),
    ("site/player/README.md", &[], Rule::Calls),
    ("site/studio/src", &["js", "ts"], Rule::Code),
    ("site/studio/README.md", &[], Rule::Calls),
    // the programs the pickers and list_examples offer, and the templates genre_template answers
    ("site/examples", &["beatscript", "json"], Rule::Calls),
    ("examples/beatscript", &["beatscript", "md"], Rule::Calls),
    ("crates/djlive/templates", &["beatscript"], Rule::Calls),
    // the engine's hints, the editor's completions and hovers, the MCP tools, the server's pages
    ("crates/djlive/src", &["rs"], Rule::Code),
    ("crates/djlive/grammar.ebnf", &[], Rule::Calls),
    ("crates/beatscriptls/src", &["rs"], Rule::Code),
    ("crates/beatscript-serve/src", &["rs"], Rule::Code),
    ("crates/beatscript-api/src", &["rs"], Rule::Code),
    ("crates/djweb/src", &["rs"], Rule::Code),
    ("editors", &["js", "json", "md"], Rule::Calls),
    // the docs people and assistants copy from (llms.txt and the cheat sheet are made of these)
    ("README.md", &[], Rule::Calls),
    ("docs/BEATSCRIPT.md", &[], Rule::Calls),
    ("docs/SCHEMA.md", &[], Rule::Calls),
    ("docs/beatscriptls.md", &[], Rule::Calls),
    ("docs/beatscript", &["md"], Rule::Calls),
    ("docs/skills", &["md"], Rule::Calls),
    ("docs/connector-directory", &["md"], Rule::Calls),
    ("site/docs-src", &["md"], Rule::Calls),
];

/// The deliberate pins: (a path, or the start of one; what the line has in it, "" for any; why it stays). An entry that nothing needs fails.
const PINS: &[(&str, &str, &str)] = &[
    // saved programs: the version is in the text, so in the CID, which tests and links name
    ("examples/beatscript/techno-radio.beatscript", "", "a saved station: its CID and its tracks' are pinned in tests and in docs/beatscript/radio.md"),
    ("examples/beatscript/two-beds-and-a-theme.beatscript", "", "a saved example, its CID pinned: the two beds were picked by ear on gen@2"),
    ("examples/beatscript/vendored-beds.beatscript", "", "a saved example of beds written out, with the CID each came from"),
    ("examples/beatscript/cross-two-seeds.beatscript", "", "a saved example, its CID pinned: the two seeds were picked by ear on gen@1"),
    ("examples/beatscript/rondo-of-passacaglias.beatscript", "", "a saved example, its CID pinned: the seed was picked by ear on gen@1"),
    ("examples/beatscript/borrowed-by-name.beatscript", "", "a saved example, its CID pinned"),
    ("examples/beatscript/README.md", "", "says what the saved examples beside it are made of"),
    ("docs/beatscript/radio.md", "", "the worked example at the end: the saved techno-radio station, its table and tracks as they are"),
    // what a version is, said in words
    ("crates/beatscript-serve/src/mcp/tools.rs", "The version of the seeded generator, as gen@N names", "the generate tool's `generator` argument, listing what each version is"),
    ("crates/djlive/src/grammar/generate.rs", "=> pick(rng, &[", "the grammar's fuzzer: any version is a word of the language, old ones and the bare gen with them"),
    // design records: what was built and measured at the time, not a page to copy from
    ("docs/beatscript/ext-ace.md", "", "a design record, with the calls it was built and measured on"),
    ("docs/beatscript/ext-ffi.md", "", "the design record of the generator call, written at gen@2"),
    ("docs/beatscript/ext-roles.md", "", "the design record of the forms' roles, with the CIDs of its gen@1 examples"),
    ("docs/beatscript/ext-template.md", "", "the design record of the forms, with a printed resolution table"),
];

struct Hit {
    path: String,
    line: usize,
    text: String,
    /// Where the version's digits are in the line.
    at: std::ops::Range<usize>,
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn walk(p: &Path, endings: &[&str], out: &mut Vec<PathBuf>) {
    if p.is_file() {
        // (a tests.rs is a module of tests: frozen, like tests/)
        if p.file_name().is_some_and(|n| n == "tests.rs") {
            return;
        }
        if endings.is_empty() || p.extension().and_then(|e| e.to_str()).is_some_and(|e| endings.contains(&e)) {
            out.push(p.to_path_buf());
        }
        return;
    }
    let skip = |n: &str| ["node_modules", "dist", "testdata", "tests", "docs"].contains(&n);
    let mut v: Vec<PathBuf> = std::fs::read_dir(p).unwrap_or_else(|e| panic!("{}: {e}", p.display())).map(|e| e.unwrap().path()).collect();
    v.sort();
    for c in v {
        if !(c.is_dir() && c.file_name().and_then(|n| n.to_str()).is_some_and(skip)) {
            walk(&c, endings, out);
        }
    }
}

/// The versions a line names, older or newer, as (version, where its digits are).
fn versions(line: &str, rule: Rule) -> Vec<(u32, std::ops::Range<usize>)> {
    let mut out = Vec::new();
    for word in ["gen@", "seeded@"] {
        if rule == Rule::Calls && word == "seeded@" {
            continue;
        }
        for (i, _) in line.match_indices(word) {
            let s = i + word.len();
            let e = s + line[s..].bytes().take_while(u8::is_ascii_digit).count();
            let Ok(v) = line[s..e].parse::<u32>() else { continue };
            if v == 0 {
                continue; // `gen@0 error`, the parser's own mark for a call it could not read
            }
            // a call: a space, then a genre (a word, GENRE, <genre>, a snippet's ${1:techno}, `...`)
            let mut rest = line[e..].chars();
            let genre = rest.as_str().strip_prefix(' ').map(|r| r.trim_start_matches(['<', '$', '{', '1', ':']));
            let call = genre.is_some_and(|g| {
                let w: String = g.chars().take_while(char::is_ascii_alphanumeric).collect();
                g.starts_with("...") || w == "GENRE" || w == "genre" || beatscript_api::generate::genres().contains(&w)
            });
            if rule == Rule::Code || (call && rest.next().is_some()) {
                out.push((v, s..e));
            }
        }
    }
    out
}

/// The lines of each `#[cfg(test)]` item (a module, a function, a `use`), and only those: what comes after one is read. An item
/// ends where a line closes it at its own indent.
fn test_lines(src: &str) -> Vec<std::ops::Range<usize>> {
    let lines: Vec<&str> = src.lines().collect();
    let mut out = Vec::new();
    let mut n = 0;
    while n < lines.len() {
        if lines[n].trim() != "#[cfg(test)]" {
            n += 1;
            continue;
        }
        let start = n;
        while n < lines.len() && lines[n].trim_start().starts_with("#[") {
            n += 1;
        }
        let Some(item) = lines.get(n) else { break };
        let indent = &item[..item.len() - item.trim_start().len()];
        if !(item.ends_with(';') || item.ends_with('}') || item.ends_with(',')) {
            n += 1;
            while n < lines.len() && !lines[n].strip_prefix(indent).is_some_and(|l| l.starts_with('}')) {
                n += 1;
            }
        }
        n += 1;
        out.push(start..n);
    }
    out
}

#[test]
fn only_the_tests_of_a_file_are_passed_over() {
    let src = "a\n#[cfg(test)]\nmod t {\n    b\n}\nc\n    #[cfg(test)]\n    #[allow(x)]\n    fn f() {\n        d\n    }\n    e\n#[cfg(test)]\nuse g;\nh\n";
    let skipped = test_lines(src);
    let read: Vec<&str> = src.lines().enumerate().filter(|(n, _)| !skipped.iter().any(|t| t.contains(n))).map(|(_, l)| l.trim()).collect();
    assert_eq!(read, ["a", "c", "e", "h"]);
}

/// Every place on the surfaces that names a version older than the latest.
fn behind() -> Vec<Hit> {
    let root = root();
    let mut hits = Vec::new();
    for (at, endings, rule) in SURFACES {
        let mut files = Vec::new();
        walk(&root.join(at), endings, &mut files);
        assert!(!files.is_empty(), "{at} has no files: SURFACES is out of date");
        for f in files {
            let path = f.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
            let src = std::fs::read_to_string(&f).unwrap();
            let tests = if *rule == Rule::Code && path.ends_with(".rs") { test_lines(&src) } else { Vec::new() };
            for (n, line) in src.lines().enumerate() {
                if tests.iter().any(|t| t.contains(&n)) {
                    continue;
                }
                let t = line.trim_start();
                // (the player's own header is its usage, so it is read)
                if *rule == Rule::Code && !path.starts_with("site/player/") && ["//", "/*", "* ", "*/"].iter().any(|c| t.starts_with(c)) {
                    continue;
                }
                for (v, at) in versions(line, *rule) {
                    if v != GENERATOR_VERSION {
                        hits.push(Hit { path: path.clone(), line: n + 1, text: line.to_string(), at });
                    }
                }
            }
        }
    }
    hits
}

fn pinned(h: &Hit, pin: &(&str, &str, &str)) -> bool {
    h.path.starts_with(pin.0) && h.text.contains(pin.1)
}

#[test]
fn no_default_lags_the_latest_generator() {
    if std::env::var_os("BEATSCRIPT_BLESS").is_some() {
        // the last hit of a line first, so the ones before it stay where they are
        for h in behind().iter().rev().filter(|h| !PINS.iter().any(|p| pinned(h, p))) {
            let f = root().join(&h.path);
            let src = std::fs::read_to_string(&f).unwrap();
            let start: usize = src.split_inclusive('\n').take(h.line - 1).map(str::len).sum();
            let next = format!("{}{GENERATOR_VERSION}{}", &src[..start + h.at.start], &src[start + h.at.end..]);
            std::fs::write(&f, next).unwrap();
        }
    }
    let late: Vec<String> = behind().iter().filter(|h| !PINS.iter().any(|p| pinned(h, p))).map(|h| format!("{}:{}: {}", h.path, h.line, h.text.trim().chars().take(160).collect::<String>())).collect();
    assert!(
        late.is_empty(),
        "{} places name a generator version that is not the latest, gen@{GENERATOR_VERSION}. A default moves with it (BEATSCRIPT_BLESS=1 cargo test -p beatscript-api --test default_generator rewrites them); a pin made on purpose goes in PINS, with why:\n{}",
        late.len(),
        late.join("\n")
    );
}

#[test]
fn every_pin_is_needed_and_says_why() {
    let hits = behind();
    for p in PINS {
        assert!(p.2.len() > 20, "{} {:?}: say why it is pinned", p.0, p.1);
        assert!(hits.iter().any(|h| pinned(h, p)), "nothing at {} with {:?} names an older version: take the pin out of PINS", p.0, p.1);
    }
}

/// The two tracks a new visitor meets that are not generated: hand-written, picked on purpose (the home page's Play, the empty
/// editor), so no version of the generator is behind them. One that becomes a generated track must be on the latest.
#[test]
fn the_first_tracks_are_hand_written_or_on_the_latest_generator() {
    for f in ["landing-track.js", "starter.js"] {
        let src = std::fs::read_to_string(root().join("site/web/js").join(f)).unwrap();
        for (v, _) in src.lines().flat_map(|l| versions(l, Rule::Code)) {
            assert_eq!(v, GENERATOR_VERSION, "{f} is a track of an older generator");
        }
    }
}
