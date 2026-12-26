//! A program as a pflow net (djlive::pflow_net, `beatscript net`): the bytes and CIDs of a few programs, what pflow's own engines
//! said of them read back in the programs' words, and what holds for every example.
//!
//! The nets are in tests/fixtures/pflow/NAME.net.json (UPDATE_GOLDEN=1 rewrites them) and pflow's answers in NAME.answers.json,
//! written by scripts/pflow-net-answers.mjs from a pflow-xyz server built from its main: nothing here calls anything.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

use beatscript_api::{check_report, net_document, net_json};
use djengine::json::JsonValue;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/pflow").join(name)
}

fn read(p: PathBuf) -> String {
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn json(text: &str) -> JsonValue {
    JsonValue::parse(text).unwrap_or_else(|e| panic!("{e:?}: {}", &text[..text.len().min(200)]))
}

/// The programs pflow was asked about: name -> text.
fn programs() -> Vec<(String, String)> {
    let v = json(&read(fixture("programs.json")));
    keys(&v).into_iter().map(|k| (k.clone(), read(root().join(s(&v, &k))))).collect()
}

fn answer(text: &str) -> JsonValue {
    let v = json(&net_json(text));
    assert_eq!(v.get("ok"), Some(&JsonValue::Bool(true)), "{}", net_json(text));
    v
}

/// Every example and every program pflow was asked about, with its answer: made once (sealing is slow in a debug build), side by side.
fn answers() -> &'static [(String, String, JsonValue)] {
    static ALL: OnceLock<Vec<(String, String, JsonValue)>> = OnceLock::new();
    ALL.get_or_init(|| {
        let own: Vec<(String, String)> = programs().into_iter().filter(|p| p.0 == "lost-outro").chain(examples()).collect();
        let next = AtomicUsize::new(0);
        let done = Mutex::new(Vec::new());
        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| {
                    while let Some((name, text)) = own.get(next.fetch_add(1, Ordering::Relaxed)) {
                        let a = net_json(text);
                        done.lock().unwrap().push((name.clone(), text.clone(), json(&a)));
                    }
                });
            }
        });
        let mut v = done.into_inner().unwrap();
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v
    })
}

fn keys(v: &JsonValue) -> Vec<String> {
    match v {
        JsonValue::Object(o) => o.iter().map(|(k, _)| k.to_string()).collect(),
        _ => panic!("not an object"),
    }
}

fn s(v: &JsonValue, k: &str) -> String {
    v.get(k).and_then(JsonValue::as_str).unwrap_or_else(|| panic!("no {k}")).to_string()
}

fn list(v: &JsonValue, k: &str) -> Vec<JsonValue> {
    match v.get(k) {
        Some(JsonValue::Array(a)) => a.clone(),
        // (Go writes an empty list as null)
        None | Some(JsonValue::Null) => vec![],
        _ => panic!("{k} is not a list"),
    }
}

fn texts(v: &JsonValue, k: &str) -> Vec<String> {
    list(v, k).iter().filter_map(|x| x.as_str().map(str::to_string)).collect()
}

/// The map of one kind of element: id -> the program's terms.
fn map(a: &JsonValue, kind: &str) -> BTreeMap<String, Vec<String>> {
    let m = a.get("members").and_then(|m| m.get(kind)).expect("members");
    keys(m).into_iter().map(|k| (k.clone(), texts(m, &k))).collect()
}

fn examples() -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = std::fs::read_dir(root().join("examples/beatscript"))
        .expect("examples")
        .map(|e| e.expect("entry").path())
        .filter(|p| p.extension().is_some_and(|x| x == "beatscript"))
        .map(|p| (p.file_stem().unwrap().to_string_lossy().into_owned(), read(p)))
        .collect();
    v.sort();
    v
}

#[test]
fn the_nets_are_the_goldens_and_pflow_computes_their_cids() {
    let nets: Vec<(String, String, String)> = programs().into_iter().map(|(n, t)| (n.clone(), net_document(&t), t)).collect();
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        for (name, doc, _) in &nets {
            std::fs::write(fixture(&format!("{name}.net.json")), format!("{doc}\n")).expect("write");
        }
    }
    for (name, doc, text) in nets {
        let path = fixture(&format!("{name}.net.json"));
        assert_eq!(doc, read(path).trim_end(), "{name}: the net changed, and its CID with it");
        let answers = json(&read(fixture(&format!("{name}.answers.json"))));
        assert_eq!(s(&answer(&text), "cid"), s(&answers, "cid"), "{name}: pflow_cid says otherwise");
    }
}

/// Same program, same bytes, same CID: and a program is its canonical text, so a comment or a blank line is not a change.
#[test]
fn comments_do_not_move_the_net() {
    for (name, text) in programs() {
        assert_eq!(net_json(&text), net_json(&text), "{name}");
        let (first, rest) = text.split_once('\n').expect("a program has lines");
        let commented = format!("{first}\n# another remark\n\n{rest}\n# and one more\n");
        let (a, b) = (answer(&text), answer(&commented));
        assert_eq!(s(&a, "program"), s(&b, "program"), "{name}: not the same program");
        assert_eq!(a.get("net"), b.get("net"), "{name}");
        assert_eq!(s(&a, "cid"), s(&b, "cid"), "{name}");
    }
}

/// What pflow_reachability says of a program, in the program's words.
/// What never happens, and what is so where the song comes to rest (None: it never does).
fn never_and_stops(name: &str) -> (BTreeSet<String>, Option<Vec<String>>) {
    let text = programs().into_iter().find(|p| p.0 == name).expect("a program pflow was asked about").1;
    let a = answer(&text);
    let (places, transitions) = (map(&a, "places"), map(&a, "transitions"));
    let r = json(&read(fixture(&format!("{name}.answers.json")))).get("reachability").expect("reachability").clone();
    assert_eq!(r.get("complete"), Some(&JsonValue::Bool(true)), "{name}: a search cut short answers nothing");
    let never = texts(&r, "dead_transitions").iter().flat_map(|t| transitions[t].clone()).collect();
    let count = r.get("deadlocks").and_then(JsonValue::as_i64).expect("a count");
    assert!(count < 2, "{name}: it stops in {count} different ways, and the answer has only the first");
    let stops = r.get("first_deadlock").map(|m| keys(m).iter().filter(|p| m.get(p) != Some(&JsonValue::int(0))).flat_map(|p| places[p].clone()).collect());
    assert_eq!(stops.is_some(), count == 1, "{name}");
    (never, stops)
}

/// "Does every section get played, and can the song get stuck?", answered by pflow's engine and read back through the map.
#[test]
fn pflow_says_which_section_is_never_played() {
    // the set loops: nothing leads to `close`, so the outro never starts; and the song never stops
    let (never, stops) = never_and_stops("lost-outro");
    assert_eq!(never, BTreeSet::from(["song/arrangement close starts".to_string(), "song/section outro starts".to_string()]));
    assert_eq!(stops, None);
}

/// Where a song can come to rest is its end, and nowhere before it.
#[test]
fn pflow_says_a_song_only_stops_at_its_end() {
    let mut ended = 0;
    for (name, _) in programs() {
        let (_, stops) = never_and_stops(&name);
        if let Some(at) = stops {
            assert!(at.iter().any(|t| t.starts_with("song/ended at ")), "{name} stops at {at:?}");
            assert!(!at.iter().any(|t| t.ends_with(" plays") || t.ends_with(" is running")), "{name} ends with something going: {at:?}");
            ended += 1;
        }
    }
    assert_eq!(ended, 3, "multi-arrange, showcase and hand-dubstep end; launch and lost-outro play on");
}

/// What the map claims of the net (`constraints`), pflow proves; and it answers "do the two basses ever play at once".
#[test]
fn pflow_proves_what_the_map_claims() {
    for (name, _) in programs() {
        let verdicts = list(&json(&read(fixture(&format!("{name}.answers.json")))), "verdicts");
        assert!(!verdicts.is_empty(), "{name}");
        for v in verdicts.iter().filter(|v| s(v, "kind") == "invariant") {
            assert_eq!(s(v, "status"), "proved", "{name}: {}", s(v, "name"));
        }
    }
}

/// The words of nets have no place in the map: a reader of a verdict reads their program.
const NET_WORDS: [&str; 34] = [
    "place", "places", "transition", "transitions", "arc", "arcs", "token", "tokens", "marking", "markings", "net", "nets", "petri", "fire", "fires", "fired", "firing", "enabled", "inhibitor",
    "deadlock", "deadlocks", "dead", "live", "liveness", "bounded", "reachable", "reachability", "invariant", "invariants", "siphon", "trap", "incidence", "state", "node",
];

fn words(t: &str) -> BTreeSet<String> {
    t.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect()
}

#[test]
fn the_map_uses_no_net_words() {
    let mut read = 0;
    for (name, text, a) in answers() {
        if a.get("ok") != Some(&JsonValue::Bool(true)) {
            continue;
        }
        // a program may call a section what it likes: its own words are its own
        let theirs = words(text);
        let mut said: Vec<String> = map(a, "places").into_values().chain(map(a, "transitions").into_values()).flatten().collect();
        said.extend(list(a.get("members").expect("members"), "constraints").iter().map(|c| s(c, "id")));
        said.extend(list(a, "left_out").iter().flat_map(|l| [s(l, "what"), s(l, "why")]));
        let net = a.get("net").expect("net");
        for kind in ["places", "transitions"] {
            let m = net.get(kind).expect("elements");
            said.extend(keys(m).iter().map(|k| s(m.get(k).expect("element"), "label")));
        }
        for t in &said {
            for w in words(t) {
                assert!(!NET_WORDS.contains(&w.as_str()) || theirs.contains(&w), "{name}: `{w}` in {t:?}");
            }
        }
        read += said.len();
    }
    assert!(read > 1000, "only {read} labels were read");
}

/// Every example is a net pflow's schema takes, inside the sizes its hosted tools take, or is refused by name.
#[test]
fn every_example_fits_pflow() {
    let mut fit = 0;
    for (name, _, a) in answers() {
        if a.get("ok") != Some(&JsonValue::Bool(true)) {
            assert!(a.get("error").is_some() || a.get("diagnostics").is_some(), "{name}: refused with no reason");
            continue;
        }
        let net = a.get("net").expect("net");
        let (places, transitions) = (net.get("places").expect("places"), net.get("transitions").expect("transitions"));
        let (p, t): (BTreeSet<String>, BTreeSet<String>) = (keys(places).into_iter().collect(), keys(transitions).into_iter().collect());
        assert!(p.is_disjoint(&t), "{name}: an id is both");
        assert!(p.iter().chain(&t).all(|i| !i.is_empty() && i.len() <= 128 && i.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')), "{name}");
        for (m, ids) in [(places, &p), (transitions, &t)] {
            for i in ids {
                let l = s(m.get(i).expect("element"), "label");
                assert!((1..=100).contains(&l.chars().count()) && !l.contains('\n'), "{name}: {i}: {l:?}");
            }
        }
        for arc in list(net, "arcs") {
            let (from, to) = (s(&arc, "source"), s(&arc, "target"));
            assert!(p.contains(&from) && t.contains(&to) || t.contains(&from) && p.contains(&to), "{name}: {from} -> {to}");
        }
        // the map covers the net exactly
        assert_eq!(map(a, "places").into_keys().collect::<BTreeSet<_>>(), p, "{name}");
        assert_eq!(map(a, "transitions").into_keys().collect::<BTreeSet<_>>(), t, "{name}");
        assert!(map(a, "places").values().chain(map(a, "transitions").values()).all(|v| !v.is_empty()), "{name}: an element with no words");
        assert!(p.len() <= 300 && t.len() <= 300, "{name}: {} and {}", p.len(), t.len());
        fit += 1;
    }
    assert!(fit > 10, "only {fit} examples were lowered");
}

/// A control line is in the map or in `left_out`, with its line number: never in neither.
#[test]
fn every_control_line_is_in_the_map_or_left_out() {
    for (name, text, a) in answers() {
        if a.get("ok") != Some(&JsonValue::Bool(true)) {
            continue;
        }
        let mut lines: BTreeSet<usize> = BTreeSet::new();
        for t in map(a, "transitions").into_values().flatten() {
            if let Some(n) = t.strip_prefix("control/line ").and_then(|r| r.split(|c: char| !c.is_ascii_digit()).next()).and_then(|n| n.parse().ok()) {
                lines.insert(n);
            }
        }
        for l in list(a, "left_out") {
            assert!(!s(&l, "why").is_empty(), "{name}");
            lines.extend(list(&l, "lines").iter().filter_map(|n| n.as_f64()).map(|n| n as usize));
        }
        let compiled = djlive::compile::check(text).compiled.unwrap_or_else(|| panic!("{name}: {:?}", check_report(text)));
        for c in &compiled.controls {
            let n = djlive::diag::line_col(&compiled.source, c.span.start).0;
            assert!(lines.contains(&n), "{name}: line {n} ({}) is nowhere", c.key);
        }
    }
}

/// A line that is not covered is named, with the reason, in plain words.
#[test]
fn what_is_left_out_is_said() {
    let a = answer("#! beatscript 2\ntempo 124\nsection verse 4 bars {\n  deck A: kick x ~ x ~\n  deck B: bass a1\n  duck B under A.kick 6db\n}\narrange verse\n");
    let left: Vec<String> = list(&a, "left_out").iter().map(|l| format!("{}: {}", s(l, "what"), s(l, "why"))).collect();
    assert!(left.iter().any(|l| l.contains("duck") && l.contains("not covered yet")), "{left:?}");
    assert!(left.iter().any(|l| l.starts_with("the notes, patterns and sounds")), "{left:?}");
    assert!(left.iter().any(|l| l.starts_with("the tempo")), "{left:?}");
}

#[test]
fn a_program_with_errors_is_not_a_net() {
    let a = json(&net_json("#! beatscript 2\nsection {\n"));
    assert_eq!(a.get("ok"), Some(&JsonValue::Bool(false)));
    assert!(!list(&a, "diagnostics").is_empty());
    assert_eq!(net_document("#! beatscript 2\nsection {\n"), net_json("#! beatscript 2\nsection {\n"));
}

/// Two short songs whose nets can be read whole: one that ends early, and one that goes back to a later bar.
#[test]
fn a_moment_says_all_that_happens_on_its_bar() {
    let two = "section verse 2 bars {\n  deck A: kick x ~ x ~\n}\nsection chorus 2 bars {\n  deck A: kick x ~ x ~ | bass a1\n  at bar 1: master: filter lp 400\n}\nsection coda 2 bars {\n  deck A: snare ~ x\n}\n";
    let a = answer(&format!("#! beatscript 2\ntempo 124\n{two}arrange verse chorus coda\n"));
    let t = map(&a, "transitions");
    assert_eq!(t["to_bar2"], ["song/bar 2", "song/section chorus starts", "deck A/bass comes in"]);
    assert_eq!(t["to_bar3"].len(), 2, "{:?}", t["to_bar3"]);
    assert!(t["to_bar3"][1].starts_with("control/line "), "{:?}", t["to_bar3"]);
    assert_eq!(t["to_bar4"], ["song/bar 4", "song/section coda starts", "deck A/bass drops out", "deck A/kick drops out", "deck A/snare comes in"]);
    assert_eq!(t["to_end"], ["song/bar 6", "song/the song ends", "deck A/snare drops out"]);

    let a = answer(&format!("#! beatscript 2\ntempo 124\n{two}arrange open: verse then rest_of\narrange rest_of: chorus coda loop\nstart open\n"));
    let t = map(&a, "transitions");
    assert_eq!(t["again"], ["song/bar 6", "song/back to bar 2", "song/section chorus starts", "deck A/bass comes in", "deck A/kick comes in", "deck A/snare drops out"]);
    assert!(!t.contains_key("to_end"));
}

/// A section played twice is the same section: its line is one line, that starts twice.
#[test]
fn a_section_played_twice_shares_its_lines() {
    let a = answer("#! beatscript 2\ntempo 124\nsection verse 4 bars {\n  deck A: kick x ~ x ~\n  master: filter lp 400 -> 8000 over 2 bars\n}\nsection chorus 2 bars {\n  deck A: kick x\n}\narrange verse chorus verse\n");
    let running: Vec<String> = map(&a, "places").into_values().flatten().filter(|t| t.ends_with(" is running")).collect();
    assert_eq!(running.len(), 1, "{running:?}");
    assert!(running[0].starts_with("control/line 5 (master: filter"), "{running:?}");
    let starts = map(&a, "transitions").into_values().flatten().filter(|t| t.starts_with("control/line 5 ") && t.ends_with(" starts")).count();
    assert_eq!(starts, 2);
}
