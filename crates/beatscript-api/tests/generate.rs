//! The seeded generator: determinism, the program checks, and its body is canonical.

use beatscript_api::generate::{genres, generate, GenRequest};
use djengine::json::JsonValue;

fn req(genre: &str, seed: &str) -> GenRequest {
    GenRequest { genre: genre.into(), seed: seed.into(), ..Default::default() }
}

fn check(text: &str) -> JsonValue {
    beatscript_api::check_report(text)
}

fn cid(text: &str) -> String {
    check(text).get("cid").and_then(JsonValue::as_str).unwrap_or("").to_string()
}

#[test]
fn same_seed_same_text_and_cid() {
    for seed in ["1234", "sunrise"] {
        let a = generate(&req("techno", seed)).unwrap();
        let b = generate(&req("techno", seed)).unwrap();
        assert_eq!(a.text, b.text);
        assert!(!cid(&a.text).is_empty());
        assert_eq!(cid(&a.text), cid(&b.text));
        assert!(a.text.contains(&format!("#! seed: {seed}\n")));
        assert!(a.text.contains(&format!("#! generator: seeded@{}\n", beatscript_api::generate::GENERATOR_VERSION)));
        assert!(a.text.starts_with("#! beatscript 2\n"), "the current generator writes BeatScript 2");
    }
}

#[test]
fn every_genre_length_and_many_seeds_check_and_are_canonical() {
    for g in genres() {
        for len in ["short", "standard", "long"] {
            for seed in ["1", "2", "77", "1234", "dusk", "4294967295"] {
                let r = GenRequest { genre: g.clone(), length: len.into(), seed: seed.into(), ..Default::default() };
                let out = generate(&r).unwrap();
                let rep = check(&out.text);
                assert_eq!(rep.get("ok").and_then(JsonValue::as_bool), Some(true), "{g} {len} {seed}:\n{}\n{}", out.text, rep.js_stringified());
                assert_eq!(rep.get("errors").and_then(JsonValue::as_i64), Some(0));
                // fmt does not change the body: the generator prints canonical BeatScript (2: the version line first)
                let f = JsonValue::parse(&beatscript_api::fmt_json(&out.text)).unwrap();
                let canon = f.get("canonical").and_then(JsonValue::as_str).unwrap().to_string();
                assert_eq!(canon, format!("{}{}", djlive::version::CANONICAL_HEAD, out.body), "{g} {len} {seed}: not canonical");
                assert_eq!(f.get("cid").and_then(JsonValue::as_str).unwrap(), cid(&out.text));
            }
        }
    }
}

/// The `key` line a program prints, asked for explicitly, makes the same program as asking for none: what regenerating from
/// a program's own text does (the phone's "next seed" reads `key` back from it). A genre whose home key is pentatonic or blues
/// prints it as the seven-note key it comes from (`key c`), so `key=c` must mean that genre's home key, hook and all.
#[test]
fn the_key_it_prints_asked_for_is_the_same_program() {
    for g in genres() {
        for len in ["short", "standard", "long", "loop"] {
            for seed in ["1", "54877", "dusk"] {
                let r = GenRequest { genre: g.clone(), length: len.into(), seed: seed.into(), ..Default::default() };
                let a = generate(&r).unwrap();
                let again = generate(&GenRequest { key: a.key.clone(), ..r.clone() }).unwrap();
                assert_eq!(again.text, a.text, "{g} {len} {seed}: key={} asked for is not the key left to the genre", a.key);
                // and the same through the key line the text says (what a reader of the program has)
                let line = a.body.lines().find_map(|l| l.strip_prefix("key ")).unwrap().to_string();
                assert_eq!(line, a.key, "{g} {len} {seed}");
            }
        }
    }
}

#[test]
fn different_seeds_different_programs() {
    let mut cids = std::collections::BTreeSet::new();
    for seed in 1..=12 {
        let out = generate(&req("house", &seed.to_string())).unwrap();
        cids.insert(cid(&out.text));
    }
    assert!(cids.len() >= 11, "only {} distinct programs from 12 seeds", cids.len());
    assert_ne!(cid(&generate(&req("techno", "a")).unwrap().text), cid(&generate(&req("techno", "b")).unwrap().text));
}

#[test]
fn inputs_are_honoured_and_checked() {
    let r = GenRequest { genre: "trance".into(), bpm: Some(150.0), key: "f#m".into(), length: "short".into(), seed: "9".into(), ..Default::default() };
    let out = generate(&r).unwrap();
    assert!(out.body.starts_with("tempo 150\nkey f#m\n"), "{}", out.body);
    assert!(generate(&GenRequest { genre: "polka".into(), ..Default::default() }).is_err());
    assert!(generate(&GenRequest { key: "h".into(), ..Default::default() }).is_err());
    let j = JsonValue::parse(&beatscript_api::generate_json(r#"{"genre":"dnb","seed":42}"#)).unwrap();
    assert_eq!(j.get("ok").and_then(JsonValue::as_bool), Some(true));
    assert_eq!(j.get("seed").and_then(JsonValue::as_str), Some("42"));
}

/// Swing: a genre that swings in the beats tables (`swing`, 0..100: jazz 60, blues 50, house 20 ...) prints the program-wide
/// `swing` setting on BeatScript's 0..1 scale (the table's value / 100, at most 0.6), and a straight genre prints none. Every
/// version has done so since seeded@1 (docs/beatscript/ext-ffi.md, "Swing"); `seed(...)`, another generator, does not.
#[test]
fn a_swung_genre_prints_its_swing_in_every_version() {
    let tables = djengine::gen::tables::BeatsTables::shared();
    let mut swung = Vec::new();
    for g in genres() {
        let table = tables.genres.get(&g).map_or(0.0, |d| d.swing);
        let want = (table / 100.0).clamp(0.0, 0.6);
        for v in beatscript_api::generate::VERSIONS {
            let Ok(out) = beatscript_api::generate::generate_version(v, &req(&g, "42")) else { continue };
            let lines: Vec<&str> = out.body.lines().filter(|l| l.starts_with("swing ")).collect();
            let heard = check(&out.text).get("swing").and_then(JsonValue::as_f64);
            if want > 0.0 {
                assert_eq!(lines.len(), 1, "seeded@{v} {g} (table swing {table}):\n{}", out.body);
                assert_eq!(heard, Some(want), "seeded@{v} {g}: {lines:?}");
                assert!(out.body.starts_with(&format!("tempo {}\nkey {}\nswing ", djlive::print::num(out.bpm), out.key)), "seeded@{v} {g}:\n{}", out.body);
            } else {
                assert!(lines.is_empty() && heard.is_none(), "seeded@{v} {g} is straight (table swing {table}) and says {lines:?}");
            }
        }
        if want > 0.0 {
            swung.push(g);
        }
    }
    // (the walk met the swung genres it is about)
    for g in ["jazz", "blues", "bossa", "lofi", "funk", "house"] {
        assert!(swung.iter().any(|s| s == g), "{g} does not swing: {swung:?}");
    }
}

#[test]
fn reads_like_beatscript() {
    // seeded@4: euclid lets, a def for the groove, markov leads
    let out = beatscript_api::generate::generate_version(4, &req("techno", "1234")).unwrap();
    for needle in ["let pulse = e(", "arp(", "voice-lead", "markov(", "def groove(", "section ", "arrange ", " -> ", "every(4, [fill]"] {
        assert!(out.text.contains(needle), "missing {needle:?} in\n{}", out.text);
    }
    // seeded@5: the genre's patterns written out, a hook of four bars, no markov, no def
    for (g, needles) in [
        ("house", &["let four = x ~ ~ ~ x", "let backbeat = ", "let chords = <i", "let hook1 = ", "let hook = <hook1 hook2 hook3 hook4>", "let roll = <x*2", "len=16", "voice-lead=on", "master: filter hp ", " -> ", "slow(hook1, 2)", "section drop 16 bars"][..]),
        ("trance", &["let arps = <arp(i, ", "inst=trance-lead", "section breakdown "][..]),
        ("blues", &["let chords = <I7 I7 I7 I7 IV7 IV7 I7 I7 V7 IV7 I7 V7>", "let motif = ", "section verse 12 bars"][..]),
        ("jazz", &["section head 8 bars", "section bridge 8 bars", "section solo 16 bars"][..]),
    ] {
        let out = generate(&req(g, "1234")).unwrap();
        for needle in needles {
            assert!(out.text.contains(needle), "{g}: missing {needle:?} in\n{}", out.text);
        }
        for absent in ["markov(", "def ", "evolve", "macro "] {
            assert!(!out.text.contains(absent), "{g}: {absent:?} in\n{}", out.text);
        }
    }
}

/// seeded@5's progressions start at home: the first chord of every genre's `chords` is the tonic (i or I, with or without
/// a seventh), or, in jazz and bossa, a ii-V that reaches it on the third chord. Every genre has a hook, and no line
/// transposes by semitones (which leaves the key) or thins a pitched part by chance (`degrade` keys its draws on the pitch,
/// so a `key` line would change the rhythm).
#[test]
fn seeded_5_starts_at_home_and_its_hook_answers() {
    let tonic = |c: &str| matches!(c, "i" | "I" | "i7" | "I7" | "Imaj7" | "i9");
    for g in genres() {
        for seed in ["1", "2", "3", "77", "dusk"] {
            let out = generate(&req(&g, seed)).unwrap();
            let chords = out.body.lines().find_map(|l| l.strip_prefix("let chords = <")).unwrap_or_else(|| panic!("{g} {seed}: no chords"));
            let seq: Vec<&str> = chords.trim_end_matches('>').split(' ').collect();
            let two_five = matches!(g.as_str(), "jazz" | "bossa") && seq[0].starts_with("ii") && seq[1].starts_with('V') && tonic(seq[2]);
            assert!(tonic(seq[0]) || two_five, "{g} {seed}: starts on {}", seq[0]);
            assert!(out.body.contains("let hook = <"), "{g} {seed}: no hook");
            assert!(!out.body.contains("transpose"), "{g} {seed}: a semitone transpose leaves the key");
            for l in out.body.lines().filter(|l| l.contains("melody ") || l.contains("bass ") || l.contains("harmony ")) {
                assert!(!l.contains("degrade("), "{g} {seed}: {l}");
            }
        }
    }
}

// ---- the key: one line moves the whole song

use djlive::ast::Deck;
use djlive::compile::Compiled;

/// Every pitched part of every segment of the program, as (segment, deck, role, bar, step) -> the pitch classes
/// sounding there, so a program and its transposition can be laid side by side. Drums have no pitch to compare.
fn pitch_classes(text: &str) -> std::collections::BTreeMap<String, Vec<u8>> {
    let c: Compiled = djlive::compile::check(text).compiled.unwrap_or_else(|| panic!("does not compile:\n{text}"));
    let mut out = std::collections::BTreeMap::new();
    for (i, seg) in c.segments.iter().enumerate() {
        for (deck, ir) in &seg.decks {
            for p in ir.parts.iter().filter(|p| matches!(p.role.as_str(), "bass" | "melody" | "harmony" | "arp")) {
                for (bar, hits) in p.cycles.iter().enumerate() {
                    let mut by_step: std::collections::BTreeMap<u8, Vec<u8>> = std::collections::BTreeMap::new();
                    for h in hits {
                        by_step.entry(h.step).or_default().push(h.note % 12);
                    }
                    for (step, mut pcs) in by_step {
                        pcs.sort_unstable();
                        pcs.dedup();
                        out.insert(format!("{i}:{} {} {} bar {bar} step {step}", seg.name, if *deck == Deck::A { "A" } else { "B" }, p.role), pcs);
                    }
                }
            }
        }
    }
    out
}

fn up(pcs: &[u8], k: u8) -> Vec<u8> {
    let mut v: Vec<u8> = pcs.iter().map(|p| (p + k) % 12).collect();
    v.sort_unstable();
    v
}

/// `am` seven semitones up is `em`: the tonic's name moved, the mode word kept.
fn key_up(key: &str, k: usize) -> String {
    const NAMES: [&str; 12] = ["c", "c#", "d", "d#", "e", "f", "f#", "g", "g#", "a", "a#", "b"];
    let split = if key.len() > 1 && matches!(key.as_bytes()[1], b'#' | b'b') { 2 } else { 1 };
    let (tonic, mode) = key.split_at(split);
    let pc = match tonic {
        "db" => 1,
        "eb" => 3,
        "gb" => 6,
        "ab" => 8,
        "bb" => 10,
        t => NAMES.iter().position(|n| *n == t).unwrap(),
    };
    format!("{}{mode}", NAMES[(pc + k) % 12])
}

#[test]
fn a_key_change_moves_every_pitched_note_of_every_genre() {
    // The old generator wrote the chords and the arps as absolute chord symbols: a `key` line moved the bass and the
    // melody and left the pad and the arp where they were (half the song).
    let (mut pads, mut arps) = (0, 0);
    for g in genres() {
        for seed in ["1", "77"] {
            let r = GenRequest { genre: g.clone(), seed: seed.into(), ..Default::default() };
            let out = generate(&r).unwrap();
            let before = pitch_classes(&out.text);
            pads += before.keys().filter(|k| k.contains(" harmony ")).count();
            arps += before.keys().filter(|k| k.contains(" arp ")).count();
            for k in [1usize, 5, 7] {
                let moved = out.text.replacen(&format!("\nkey {}\n", out.key), &format!("\nkey {}\n", key_up(&out.key, k)), 1);
                assert_ne!(moved, out.text);
                let after = pitch_classes(&moved);
                assert_eq!(before.len(), after.len(), "{g} {seed} +{k}");
                for (place, pcs) in &before {
                    assert_eq!(up(pcs, k as u8), after[place], "{g} {seed} +{k}: {place} did not move with the key\n{}", out.text);
                }
            }
        }
    }
    // (so the walk did meet the pads and the arps it is about)
    assert!(pads > 100 && arps > 100, "{pads} pad steps, {arps} arp steps");
}

#[test]
fn a_section_that_says_its_own_key_moves_as_a_whole() {
    let out = generate(&req("trance", "9")).unwrap();
    let before = pitch_classes(&out.text);
    // the first section that has a pad
    let name = out.text.lines().filter_map(|l| l.strip_prefix("section ")).map(|l| l.split(' ').next().unwrap()).find(|n| before.keys().any(|k| k.contains(&format!(":{n} B harmony")))).expect("a section with a pad").to_string();
    let header = out.text.lines().find(|l| l.starts_with(&format!("section {name} "))).unwrap().to_string();
    let lift = key_up(&out.key, 3);
    let text = out.text.replacen(&format!("{header}\n"), &format!("{header}\n  key {lift}\n"), 1);
    let after = pitch_classes(&text);
    for (place, pcs) in &before {
        let moves = place.split(' ').next().unwrap().ends_with(&format!(":{name}"));
        let want = if moves { up(pcs, 3) } else { pcs.clone() };
        assert_eq!(after[place], want, "{place} (section {name} says `key {lift}`)");
    }
}

#[test]
fn the_chords_and_the_arps_say_no_pitch() {
    for g in genres() {
        let out = beatscript_api::generate::generate_version(4, &req(&g, "5")).unwrap();
        let v5 = generate(&req(&g, "5")).unwrap();
        for l in v5.body.lines().filter(|l| l.starts_with("let ")) {
            // every pitch is a degree, a numeral or an arp of a numeral: no note names, no chord symbols
            let rhs = l.split_once(" = ").map_or("", |(_, r)| r);
            assert!(!rhs.contains("chord(") && !rhs.contains("markov("), "{g}: {l}");
            assert!(!rhs.split(|c: char| !c.is_ascii_alphanumeric() && c != '#').any(|w| w.len() >= 2 && matches!(w.as_bytes()[0], b'a'..=b'g') && w[1..].chars().all(|c| c.is_ascii_digit() || c == '#')), "{g}: a note name in {l}");
        }
        assert!(v5.body.contains("harmony ") && v5.body.contains("voice-lead=on"), "{g}");
        for l in out.body.lines().filter(|l| l.starts_with("let chords") || l.starts_with("let arps") || l.starts_with("let lead")) {
            assert!(!l.contains("chord(") && !l.contains("markov(a") && !l.contains("markov(c") && !l.contains("markov(d") && !l.contains("markov(e") && !l.contains("markov(f") && !l.contains("markov(g") && !l.contains("markov(b"), "{g}: {l}");
        }
        assert!(out.body.contains("harmony chords") && out.body.contains("voice-lead=on"), "{g}");
    }
}

#[test]
fn ending_loop_adds_a_loop_line_and_end_keeps_the_cid() {
    for g in genres() {
        for len in ["short", "standard", "long"] {
            let base = GenRequest { genre: g.clone(), length: len.into(), seed: "7".into(), ..Default::default() };
            let plain = generate(&base).unwrap();
            // the default and an explicit `end` print the same program: every existing CID is unchanged
            let ended = generate(&GenRequest { ending: "end".into(), ..base.clone() }).unwrap();
            assert_eq!(plain.text, ended.text);
            assert!(!plain.body.lines().any(|l| l.trim() == "loop"));
            let looped = generate(&GenRequest { ending: "loop".into(), ..base.clone() }).unwrap();
            assert_eq!(looped.body, format!("{}loop\n", plain.body), "{g} {len}");
            assert!(looped.body.trim_end().ends_with("\nloop"));
            let rep = check(&looped.text);
            assert_eq!(rep.get("ok").and_then(JsonValue::as_bool), Some(true), "{g} {len}:\n{}\n{}", looped.text, rep.js_stringified());
            assert_eq!(rep.get("errors").and_then(JsonValue::as_i64), Some(0));
            let f = JsonValue::parse(&beatscript_api::fmt_json(&looped.text)).unwrap();
            let canon = f.get("canonical").and_then(JsonValue::as_str).unwrap().to_string();
            assert_eq!(canon, format!("{}{}", djlive::version::CANONICAL_HEAD, looped.body), "{g} {len}: not canonical");
        }
    }
}

#[test]
fn ending_is_validated_and_needs_generator_3() {
    assert!(generate(&GenRequest { ending: "forever".into(), ..Default::default() }).is_err());
    assert!(beatscript_api::generate::generate_version(1, &GenRequest { ending: "loop".into(), ..Default::default() }).is_err());
    assert!(beatscript_api::generate::generate_version(2, &GenRequest { ending: "loop".into(), ..Default::default() }).is_err());
    let j = beatscript_api::generate::generate_json(r#"{"genre":"techno","seed":3,"ending":"loop"}"#);
    assert!(j.contains("loop"), "{j}");
}

/// The `loop` length: a program made to repeat. Its arrange ends in `loop` and nothing else ends it, it has no intro or outro
/// and plays each section once, each section is the standard song's (the same deck lines), it checks with no errors and is
/// canonical, and the same seed is the same text and CID.
#[test]
fn loop_length_is_a_seamless_loop_for_every_genre() {
    use beatscript_api::generate::{generate_version, GENERATOR_VERSION, LOOP_LENGTH};
    for g in genres() {
        for seed in ["1", "7", "77", "1234", "dusk", "4294967295"] {
            let r = GenRequest { genre: g.clone(), length: LOOP_LENGTH.into(), seed: seed.into(), ..Default::default() };
            let out = generate(&r).unwrap();
            let again = generate(&r).unwrap();
            assert_eq!(out.text, again.text, "{g} {seed}: not deterministic");
            assert_eq!(cid(&out.text), cid(&again.text));
            assert_eq!(out.length, "loop");
            assert!(out.text.contains("#! length: loop\n"), "{g} {seed}");
            assert!(out.text.starts_with("#! beatscript 2\n#! name: "), "{g} {seed}: the version line, then the name");
            let lines: Vec<&str> = out.body.lines().collect();
            let n = lines.len();
            assert!(lines[n - 2].starts_with("arrange ") && lines[n - 1] == "loop", "{g} {seed}: the arrange ends in loop:\n{}", out.body);
            assert!(!lines.iter().any(|l| l.trim() == "end" || l.trim_end().ends_with(" end")), "{g} {seed}: no end:\n{}", out.body);
            let order: Vec<&str> = lines[n - 2]["arrange ".len()..].split(' ').collect();
            assert!(!order.contains(&"intro") && !order.contains(&"outro"), "{g} {seed}: {order:?}");
            let uniq: std::collections::BTreeSet<_> = order.iter().collect();
            assert_eq!(uniq.len(), order.len(), "{g} {seed}: a section twice: {order:?}");
            // every section sets the whole master state, so the pass after the wrap hears what the first pass heard
            for sec in out.body.split("\nsection ").skip(1) {
                let block = sec.split("\n}\n").next().unwrap();
                assert!(block.contains("master: filter"), "{g} {seed}: no filter in {block}");
                assert!(block.contains("master: reverb"), "{g} {seed}: no reverb in {block}");
            }
            // the sections play the standard song's deck lines
            let std = generate(&GenRequest { length: String::new(), ..r.clone() }).unwrap();
            for l in out.body.lines().filter(|l| l.starts_with("  deck ") || l.starts_with("  groove(") || l.starts_with("  band(")) {
                assert!(std.body.contains(l), "{g} {seed}: {l} is not the standard song's");
            }
            let rep = check(&out.text);
            assert_eq!(rep.get("ok").and_then(JsonValue::as_bool), Some(true), "{g} {seed}:\n{}\n{}", out.text, rep.js_stringified());
            assert_eq!(rep.get("errors").and_then(JsonValue::as_i64), Some(0));
            let f = JsonValue::parse(&beatscript_api::fmt_json(&out.text)).unwrap();
            let canon = f.get("canonical").and_then(JsonValue::as_str).unwrap().to_string();
            assert_eq!(canon, format!("{}{}", djlive::version::CANONICAL_HEAD, out.body), "{g} {seed}: not canonical");
            // ending=loop says the same; the latest generator is the default
            assert_eq!(generate(&GenRequest { ending: "loop".into(), ..r.clone() }).unwrap().text, out.text);
            assert_eq!(generate_version(GENERATOR_VERSION, &r).unwrap().text, out.text);
        }
    }
}

#[test]
fn loop_length_refusals_and_its_parts_call() {
    use beatscript_api::generate::{gen_call, generate_version, loop_parts_call};
    let r = GenRequest { genre: "techno".into(), length: "loop".into(), seed: "42".into(), ..Default::default() };
    // a loop always loops, and BeatScript 1 generators have no loop
    assert!(generate(&GenRequest { ending: "end".into(), ..r.clone() }).is_err());
    assert!(generate_version(1, &r).is_err());
    assert!(generate_version(2, &r).is_err());
    assert!(generate_version(3, &r).is_ok());
    let g = generate(&r).unwrap();
    let c = cid(&g.text);
    assert_eq!(gen_call(5, &r, &g, &c), None, "gen@N has no loop length");
    assert_eq!(loop_parts_call(5, &r, &g).as_deref(), Some("gen@5 techno seed=42"));
    assert_eq!(loop_parts_call(4, &r, &generate_version(4, &r).unwrap()).as_deref(), Some("gen@4 techno seed=42"));
    let parts = beatscript_api::generate::parts_of(&g.text, "gen@5 techno seed=42", true, Some("bass"), None).unwrap();
    assert!(parts[0].let_text.is_some(), "{:?}", parts[0]);
    let j = JsonValue::parse(&beatscript_api::generate_json(r#"{"genre":"house","seed":5,"length":"loop"}"#)).unwrap();
    assert_eq!(j.get("ok").and_then(JsonValue::as_bool), Some(true));
    assert_eq!(j.get("length").and_then(JsonValue::as_str), Some("loop"));
}

/// seeded@6 is seeded@5 mixed (generate_v5.rs `Mix`): both decks trimmed, the duck wherever a section has the kick and the
/// bass together, the bass's root out of the kick's sub (oct 1 from E up, 2 under it), a build's high-pass sweep with its
/// resonance held down, a lighter drive; seeded@5 has none of it, and its text is otherwise the same lines.
#[test]
fn seeded_6_is_seeded_5_mixed() {
    use beatscript_api::generate::generate_version;
    for g in genres() {
        for seed in ["1", "2", "51859"] {
            let r = req(&g, seed);
            let v5 = generate_version(5, &r).unwrap().text;
            let v6 = generate_version(6, &r).unwrap().text;
            assert!(v6.contains("#! generator: seeded@6\n") && v5.contains("#! generator: seeded@5\n"));
            assert_eq!(check(&v6).get("ok").and_then(JsonValue::as_bool), Some(true), "{g} {seed}:\n{v6}");
            assert!(v6.contains("\ndeck A: trim ") && v6.contains("\ndeck B: trim "), "{g} {seed}: no trims\n{v6}");
            assert!(!v5.contains("trim") && !v5.contains("duck B under") && !v5.contains("master: resonance"), "{g} {seed}: seeded@5 changed\n{v5}");
            assert!(v6.contains("\nmaster: drive 0.4\n"), "{g} {seed}");
            // every section whose deck A has a kick and deck B a bass ducks B under the kick, unless the genre is a chill one
            let chill = g == "ambient";
            for sec in v6.split("\nsection ").skip(1) {
                let body = sec.split("\n}").next().unwrap_or("");
                let kick = body.lines().any(|l| l.trim_start().starts_with("deck A:") && l.contains(" kick "));
                let bass = body.lines().any(|l| l.trim_start().starts_with("deck B:") && (l.contains(": bass ") || l.contains("| bass ")));
                assert_eq!(body.contains("duck B under A.kick "), kick && bass && !chill, "{g} {seed} section {}", sec.lines().next().unwrap_or(""));
                if body.contains("master: filter hp ") {
                    assert!(body.contains("master: resonance 0.15"), "{g} {seed}: a build's sweep without its resonance");
                }
            }
            // the bass's octave is 1 or more (2 for a tonic under E, plus the genre's own lift)
            for l in v6.lines().filter(|l| l.contains("bass ") && l.contains("inst=")) {
                for seg in l.split('|').filter(|s| s.trim_start().starts_with("bass ") || s.contains("deck B: bass ")) {
                    if let Some(o) = seg.split_whitespace().find_map(|w| w.strip_prefix("oct=")) {
                        assert!(o.parse::<i64>().unwrap() >= 1, "{g} {seed}: {seg}");
                    }
                }
            }
        }
    }
}

/// seeded@8 is seeded@7 balanced (generate_v5.rs `Balance`): the same patterns, voices, sections and arrange, with other
/// velocities, deck trims, levels, filter ramps and (acid) the bass an octave lower, and the genre said to the auto master.
#[test]
fn seeded_8_is_seeded_7_balanced() {
    use beatscript_api::generate::generate_version;
    let shape = |t: &str| -> String {
        // (without its `mix { }` block: trap's EQ)
        let t = t.split_once("\nmix {\n").map_or(t.to_string(), |(a, b)| format!("{a}\n{}", b.split_once("}\n").expect("the block ends").1));
        t.lines()
            .filter(|l| !l.starts_with("#! generator: ") && !l.starts_with("master: auto ") && !l.contains(": trim ") && !l.contains(": level ") && !l.contains("filter lp"))
            .map(|l| l.split(' ').map(|w| if w.starts_with("vel=") { "vel=" } else if l.contains("inst=acid-bass") && w.starts_with("oct=") { "oct=" } else { w }).collect::<Vec<_>>().join(" "))
            .collect::<Vec<_>>()
            .join("\n")
    };
    for g in genres() {
        for seed in ["1", "2", "3", "51859"] {
            let r = req(&g, seed);
            let (v7, v8) = (generate_version(7, &r).unwrap().text, generate_version(8, &r).unwrap().text);
            assert!(!v7.contains("master: auto") && v8.contains("#! generator: seeded@8\n") && v8.contains(&format!("\nmaster: auto {g}\n")), "{g} {seed}:\n{v8}");
            assert_eq!(check(&v8).get("ok").and_then(JsonValue::as_bool), Some(true), "{g} {seed}:\n{v8}");
            assert_eq!(shape(&v7), shape(&v8), "{g} {seed}: seeded@8 is not seeded@7 balanced");
        }
    }
}

/// seeded@9 is seeded@8 without `master: drive` (generate_v5.rs `Clean`): the same patterns, voices, sections and arrange, with
/// other velocities, deck trims, kit EQ and build levels, and dnb's bass an octave lower. Nothing in it distorts a whole deck.
#[test]
fn seeded_9_is_seeded_8_without_the_distortion() {
    use beatscript_api::generate::generate_version;
    let shape = |t: &str, dnb: bool| -> String {
        let t = t.split_once("\nmix {\n").map_or(t.to_string(), |(a, b)| format!("{a}\n{}", b.split_once("}\n").expect("the block ends").1));
        t.lines()
            .filter(|l| !l.starts_with("#! generator: ") && !l.starts_with("master: drive ") && !l.contains(": trim ") && !l.contains(": level "))
            .map(|l| l.split(" | ").map(|p| p.split(' ').map(|w| if w.starts_with("vel=") { "vel=" } else if dnb && p.contains("bass ") && w.starts_with("oct=") { "oct=" } else { w }).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join(" | "))
            .collect::<Vec<_>>()
            .join("\n")
    };
    for g in genres() {
        for seed in ["1", "2", "3", "51859"] {
            let r = req(&g, seed);
            let (v8, v9) = (generate_version(8, &r).unwrap().text, generate_version(9, &r).unwrap().text);
            assert!(v8.contains("\nmaster: drive 0.4\n") && !v9.contains(": drive ") && v9.contains("#! generator: seeded@9\n") && v9.contains(&format!("\nmaster: auto {g}\n")), "{g} {seed}:\n{v9}");
            assert_eq!(check(&v9).get("ok").and_then(JsonValue::as_bool), Some(true), "{g} {seed}:\n{v9}");
            assert_eq!(shape(&v8, g == "dnb"), shape(&v9, g == "dnb"), "{g} {seed}: seeded@9 is not seeded@8 at other levels");
        }
    }
}

/// seeded@7 is seeded@6 voiced (generate_v5.rs `Mix::voice_gain`, `Mix::cast`, `separate`): line for line the same text, its
/// pitched parts differing only in their velocities (from the voice table), a voice that cannot reach its role's level swapped
/// for the role's first one that can, and the chords' or the hook's octave, so the chords sit at least two octaves under the
/// hook.
#[test]
fn seeded_7_is_seeded_6_voiced() {
    use beatscript_api::generate::generate_version;
    // the text with every vel=, oct= and inst= value and the generator line blanked
    let shape = |t: &str| -> String {
        t.lines()
            .filter(|l| !l.starts_with("#! generator: "))
            .map(|l| l.split(' ').map(|w| ["vel=", "oct=", "inst="].iter().find(|p| w.starts_with(**p)).map_or(w, |p| p)).collect::<Vec<_>>().join(" "))
            .collect::<Vec<_>>()
            .join("\n")
    };
    // the octaves of the deck-B parts of `role`
    let octs = |t: &str, role: &str| -> Vec<i64> {
        t.lines()
            .filter_map(|l| l.trim_start().strip_prefix("deck B: "))
            .flat_map(|l| l.split(" | "))
            .filter(|seg| seg.split_whitespace().next() == Some(role))
            .filter_map(|seg| seg.split_whitespace().find_map(|w| w.strip_prefix("oct=")).and_then(|o| o.parse().ok()))
            .collect()
    };
    for g in genres() {
        for seed in ["1", "2", "3", "51859"] {
            let r = req(&g, seed);
            let v6 = generate_version(6, &r).unwrap().text;
            let v7 = generate_version(7, &r).unwrap().text;
            assert!(v7.contains("#! generator: seeded@7\n"), "{g} {seed}");
            assert_eq!(check(&v7).get("ok").and_then(JsonValue::as_bool), Some(true), "{g} {seed}:\n{v7}");
            assert_eq!(shape(&v6), shape(&v7), "{g} {seed}: seeded@7 is not seeded@6 with other velocities, voices and octaves");
            let (harm, mel) = (octs(&v7, "harmony"), octs(&v7, "melody"));
            if let (Some(h), Some(m)) = (harm.iter().max(), mel.iter().min()) {
                assert!(m - h >= 2, "{g} {seed}: the chords at oct {h}, the hook at oct {m}");
            }
            // the muted pluck cannot reach a hook's level: it is never one in seeded@7
            for l in v7.lines().filter(|l| l.contains("melody ")) {
                for seg in l.split(" | ").filter(|s| s.trim_start().trim_start_matches("deck B: ").starts_with("melody ")) {
                    assert!(!seg.contains("inst=muted-pluck"), "{g} {seed}: {seg}");
                }
            }
        }
    }
}
