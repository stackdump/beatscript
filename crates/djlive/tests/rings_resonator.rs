//! Rings and the resonator (docs/beatscript/ext-rings.md, ext-resonator.md): `against(p, q, ...)` stacks rings over one
//! slot and plays their hits where they fall (an `offset` in 960ths of a step on a binding), an arp's `on=` ring plays a
//! note a hit, a chance on a ring is the program's seeded toss, the resonator voice's knobs ride on the bindings, and the
//! `resonator` control line drives the insert through `inserts`. A program without them compiles to what it did.

use djengine::json::JsonValue;
use djlive::ast::Deck;
use djlive::compile::check;
use djlive::runtime::{Grid, Live, LiveHost};

fn compiled(src: &str) -> djlive::compile::Compiled {
    let c = check(src);
    assert!(c.ok(), "{src:?}: {:?}", c.diagnostics.iter().map(|d| d.message.clone()).collect::<Vec<_>>());
    c.compiled.unwrap()
}

fn errors(src: &str) -> Vec<String> {
    check(src).diagnostics.iter().filter(|d| d.is_error()).map(|d| d.message.clone()).collect()
}

fn warnings(src: &str) -> Vec<String> {
    check(src).diagnostics.iter().filter(|d| !d.is_error()).map(|d| d.message.clone()).collect()
}

/// Every binding of a deck's nets at phase 0 whose net's name starts with `role` (spilled notes go to `role-b`, ...):
/// (step, offset in 960ths, note, binding), in time order.
fn notes(src: &str, deck: Deck, role: &str) -> Vec<(usize, i64, i64, JsonValue)> {
    let c = compiled(src);
    let env = c.decks[&deck].envelope(0);
    let nets = env.get("nets").and_then(JsonValue::as_object).unwrap();
    let mut out = Vec::new();
    for (name, net) in nets.iter() {
        if !(name == role || name.starts_with(&format!("{role}-"))) {
            continue;
        }
        let ts = net.get("transitions").and_then(JsonValue::as_object).unwrap();
        for (id, t) in ts.iter() {
            if let Some(m) = t.get("midi") {
                let step: usize = id[1..].parse().unwrap();
                let off = m.get("offset").and_then(JsonValue::as_i64).unwrap_or(0);
                let note = m.get("note").and_then(JsonValue::as_i64).unwrap_or(-1);
                out.push((step, off, note, m.clone()));
            }
        }
    }
    out.sort_by_key(|(s, o, n, _)| (*s, *o, *n));
    out
}

fn onsets(src: &str, role: &str) -> Vec<f64> {
    notes(src, Deck::A, role).iter().map(|(s, o, _, _)| *s as f64 + *o as f64 / 960.0).collect()
}

#[test]
fn three_against_four_plays_the_threes_between_the_sixteenths() {
    // one bar: the 4 on steps 0 4 8 12, the 3 on 0, 5.333, 10.667 (the two on step 0 are one hit of the hihat)
    let on = onsets("deck A: hihat against(3, 4)\n", "hihat");
    let want = [0.0, 4.0, 5.0 + 1.0 / 3.0, 8.0, 10.0 + 2.0 / 3.0, 12.0];
    let got = on.clone();
    assert_eq!(got.len(), want.len(), "{on:?}");
    for (g, w) in got.iter().zip(want) {
        assert!((g - w).abs() < 1.0 / 960.0 + 1e-9, "{on:?}");
    }
    // a whole-step hit carries no offset, so a ring on the grid is what it always was
    let plain = notes("deck A: hihat against(4, 8)\n", Deck::A, "hihat");
    assert!(plain.iter().all(|(_, o, _, m)| *o == 0 && m.get("offset").is_none()), "{plain:?}");
    // and no warning that a note was snapped to the grid
    assert!(warnings("deck A: hihat against(3, 4)\n").iter().all(|w| !w.contains("snap")), "{:?}", warnings("deck A: hihat against(3, 4)\n"));
}

#[test]
fn five_against_eight_and_patterns_are_rings_too() {
    let on = onsets("deck A: hihat against(5, e(3,8))\n", "hihat");
    // five: 0, 3.2, 6.4, 9.6, 12.8; e(3,8): steps 0, 6, 12 of the bar (eighths 0 3 6)
    for w in [0.0, 3.2, 6.4, 9.6, 12.8, 6.0, 12.0] {
        assert!(on.iter().any(|g| (g - w).abs() < 1.0 / 960.0 + 1e-9), "{w} not in {on:?}");
    }
    assert!(compiled("deck A: hihat against([x ~ x], [x x ~ x ~])\n").decks.contains_key(&Deck::A));
    // in a group it divides its slot: the second half of the bar
    let half = onsets("deck A: hihat [~ against(3, 2)]\n", "hihat");
    assert!(half.iter().all(|g| *g >= 8.0), "{half:?}");
}

#[test]
fn against_says_what_it_takes() {
    assert!(errors("deck A: hihat against(3)\n").iter().any(|e| e.contains("against() takes")), "{:?}", errors("deck A: hihat against(3)\n"));
    assert!(!errors("deck A: hihat against(3, 0)\n").is_empty());
    assert!(!errors("deck A: hihat against(3, am)\n").is_empty());
    assert!(!errors("deck A: hihat against(3, 4, seed=2)\n").is_empty());
    // a word of the language: not a let's name
    assert!(!errors("let against = [x x]\n").is_empty());
}

#[test]
fn a_chance_on_a_ring_is_the_programs_seeded_toss() {
    let src = "deck A: hihat against(3, [x?0.5 x?0.5 x?0.5 x?0.5 x?0.5 x?0.5 x?0.5 x?0.5]) seed=7\n";
    let bar1 = |src: &str| onsets(src, "hihat").into_iter().filter(|g| *g < 16.0).collect::<Vec<f64>>();
    let a = bar1(src);
    assert_eq!(a, bar1(src), "the same text is the same hits");
    assert!(a.len() >= 3 && a.len() < 11, "the three always, some of the eight: {a:?}");
    let other = bar1(&src.replace("seed=7", "seed=8"));
    assert_ne!(a, other, "another seed tosses again");
}

#[test]
fn an_arp_on_a_ring_plays_a_note_a_hit_and_comes_round_at_its_own_length() {
    // four notes over e(3,8): bar 1 plays notes 1 2 3, bar 2 plays 4 1 2, bar 3 plays 3 4 1
    let src = "key c\ndeck A: arp arp(cmaj7, up, on=e(3,8))\n";
    let c = compiled(src);
    let p = c.decks[&Deck::A].parts.iter().find(|p| p.role == "arp").unwrap();
    let per_bar: Vec<Vec<u8>> = p.cycles.iter().take(3).map(|hits| hits.iter().map(|h| h.note).collect()).collect();
    assert_eq!(per_bar.len(), 3, "{per_bar:?}");
    let all: Vec<u8> = per_bar.concat();
    assert_eq!(all.len(), 9, "{per_bar:?}");
    for (i, n) in all.iter().enumerate() {
        assert_eq!(*n, all[i % 4], "the note ring is four long: {per_bar:?}");
    }
    assert_ne!(per_bar[0], per_bar[1], "it drifts against the bar: {per_bar:?}");
    // its rhythm is the ring's
    let steps: Vec<u8> = p.cycles[0].iter().map(|h| h.step).collect();
    assert_eq!(steps, vec![0, 6, 12]);
    // a ring of `against(...)` keeps its places between the sixteenths
    let on = onsets("key c\ndeck A: arp arp(c, up, on=against(3, 2))\n", "arp");
    assert!(on.iter().any(|g| (g - 16.0 / 3.0).abs() < 1.0 / 960.0 + 1e-9), "{on:?}");
}

#[test]
fn an_arps_dropped_hit_does_not_move_the_tune() {
    // a chance gates whether a hit sounds, not which note it is: what is kept is the note it would have been
    let full = compiled("key c\ndeck A: arp arp(c, up, on=[x x x x x x x x]) seed=3\n");
    let gated = compiled("key c\ndeck A: arp arp(c, up, on=[x x?0.5 x x?0.5 x x?0.5 x x?0.5]) seed=3\n");
    let f = &full.decks[&Deck::A].parts[0].cycles[0];
    let g = &gated.decks[&Deck::A].parts[0].cycles[0];
    assert!(g.len() < f.len() && g.len() >= 4, "{} {}", g.len(), f.len());
    for h in g {
        let same = f.iter().find(|x| x.step == h.step).unwrap();
        assert_eq!(h.note, same.note, "step {}", h.step);
    }
}

#[test]
fn the_resonator_voices_knobs_ride_on_its_bindings() {
    let src = "deck A: melody c3 e3 g3 c4 inst=resonator-bell bright=70 structure=40 exciter=impulse mix=10 decay=2500\n";
    let ns = notes(src, Deck::A, "melody");
    assert_eq!(ns.len(), 4);
    for (_, _, _, m) in &ns {
        assert_eq!(m.get("bright").and_then(JsonValue::as_i64), Some(70));
        assert_eq!(m.get("structure").and_then(JsonValue::as_i64), Some(40));
        assert_eq!(m.get("mix").and_then(JsonValue::as_i64), Some(10));
        assert_eq!(m.get("exciter").and_then(JsonValue::as_str), Some("impulse"));
        assert_eq!(m.get("decay").and_then(JsonValue::as_i64), Some(2500));
    }
    // unset, nothing rides
    let plain = notes("deck A: melody c3 e3 inst=resonator-string\n", Deck::A, "melody");
    assert!(plain.iter().all(|(_, _, _, m)| m.get("bright").is_none() && m.get("exciter").is_none()));
    // the canonical text keeps them, in name order
    let c = compiled("deck A: melody c3 inst=resonator-bar mix=5 bright=60\n");
    assert!(c.text.contains("bright=60") && c.text.contains("mix=5"), "{}", c.text);
}

#[test]
fn the_resonator_knobs_are_checked() {
    assert!(errors("deck A: melody c3 inst=resonator exciter=bow\n").iter().any(|e| e.contains("exciter")));
    assert!(!errors("deck A: melody c3 inst=resonator bright=140\n").is_empty());
    assert!(!errors("deck A: kick x inst=resonator bright=40\n").is_empty());
    // on another voice: a warning, and it plays as it would without
    let w = warnings("deck A: melody c3 inst=lead bright=40\n");
    assert!(w.iter().any(|w| w.contains("resonator")), "{w:?}");
    assert!(warnings("deck A: melody c3 inst=resonator-bell bright=40\n").iter().all(|w| !w.contains("knob of the resonator")));
}

#[test]
fn the_resonator_voices_are_instruments() {
    for v in ["resonator", "resonator-string", "resonator-bell", "resonator-bar", "resonator-membrane", "nylon-string", "upright-bass"] {
        assert!(djlive::compile::is_resonator(v), "{v}");
        assert!(check(&format!("deck A: melody c3 inst={v}\n")).ok(), "{v}");
    }
    assert!(!djlive::compile::is_resonator("lead"));
}

// ---- the insert, on a fake host

#[derive(Default)]
struct Fake {
    beat: f64,
    calls: Vec<(f64, String, String)>,
}

impl LiveHost for Fake {
    fn grid(&self) -> Option<Grid> {
        Some(Grid { deck: "A".into(), beat: self.beat, bpm: 120.0 })
    }
    fn playing(&self, _deck: &str) -> bool {
        true
    }
    fn load_net(&mut self, _deck: &str, _env: &JsonValue) -> Result<(), String> {
        Ok(())
    }
    fn set_playing(&mut self, _deck: &str, _on: bool) {}
    fn call(&mut self, noun: &str, params: &JsonValue) -> Result<JsonValue, String> {
        self.calls.push((self.beat, noun.into(), params.canonical_js()));
        Ok(JsonValue::Null)
    }
}

fn run(src: &str, bars: usize) -> Vec<String> {
    let mut h = Fake { beat: 8.0, ..Fake::default() };
    let mut live = Live::new();
    let r = live.eval(src);
    assert!(r.ok, "{src:?}");
    for _ in 0..bars * 16 {
        h.beat += 0.25;
        live.service(&mut h);
    }
    h.calls.iter().filter(|c| c.1 == "inserts").map(|c| c.2.clone()).collect()
}

#[test]
fn the_resonator_line_drives_the_insert() {
    let calls = run("deck A: resonator bell\ndeck A: resonator c3 0.4\n", 2);
    let all = calls.join("\n");
    // the body: bell is the second of four, 1/3
    assert!(calls.iter().any(|c| c.contains("\"param\":\"resonator.model\"") && c.contains("0.333")), "{all}");
    // the pitch: c3 is MIDI 48, (48 - 24) / 72
    assert!(calls.iter().any(|c| c.contains("\"param\":\"resonator.pitch\"") && c.contains("\"value\":0.333")), "{all}");
    assert!(calls.iter().any(|c| c.contains("\"effect\":\"resonator\"") && c.contains("\"on\":true")), "{all}");
    assert!(calls.iter().any(|c| c.contains("\"param\":\"resonator.mix\"") && c.contains("\"value\":0.4")), "{all}");
    let off = run("deck A: resonator off\n", 1);
    assert!(off.iter().any(|c| c.contains("\"effect\":\"resonator\"") && c.contains("\"on\":false")), "{off:?}");
    let knobs = run("deck A: resonator decay 0.7\ndeck A: resonator bright 0.2\n", 1);
    assert!(knobs.iter().any(|c| c.contains("resonator.decay") && c.contains("0.7")), "{knobs:?}");
    assert!(knobs.iter().any(|c| c.contains("resonator.bright") && c.contains("0.2")), "{knobs:?}");
}

#[test]
fn the_resonator_line_ramps_and_is_checked() {
    assert!(check("deck A: resonator e2 0.1 -> 0.6 over 8 bars\n").ok());
    assert!(check("master: resonator a2 0.3\n").ok());
    assert!(!errors("deck A: resonator\n").is_empty());
    assert!(!errors("deck A: resonator wood\n").is_empty());
    assert!(!errors("deck A: resonator c 0.4\n").is_empty(), "a pitch needs its octave");
    assert!(!errors("deck A: resonator c9 0.4\n").is_empty(), "out of range");
    assert!(!errors("deck A: resonator c3 4\n").is_empty(), "0 to 1");
    // its canonical text is itself
    for t in ["deck A: resonator bell\n", "deck A: resonator c3 0.4\n", "deck A: resonator off\n", "deck A: resonator decay 0.6\n"] {
        assert_eq!(compiled(t).text, t);
    }
}
