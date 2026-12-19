//! `swing=` on a part (docs/BEATSCRIPT.md, "Parameters"): the part's own swing on the program's `swing` scale, on top of
//! the program's: each odd sixteenth of the part carries `"late"` (hundredths of a sixteenth, the swing / 2) on its
//! binding, only when set, so a program without it compiles to exactly what it did.

use djengine::json::JsonValue;
use djlive::ast::Deck;
use djlive::compile::check;

fn compiled(src: &str) -> djlive::compile::Compiled {
    let c = check(src);
    assert!(c.ok(), "{src:?}: {:?}", c.diagnostics.iter().map(|d| d.message.clone()).collect::<Vec<_>>());
    c.compiled.unwrap()
}

fn one_error(src: &str) -> String {
    let c = check(src);
    let e: Vec<String> = c.diagnostics.iter().filter(|d| d.is_error()).map(|d| d.message.clone()).collect();
    assert_eq!(e.len(), 1, "{src:?}: {e:?}");
    e[0].clone()
}

/// (step, late) of each binding of the net.
fn lates(src: &str, deck: Deck, role: &str) -> Vec<(usize, Option<i64>)> {
    let c = compiled(src);
    let env = c.decks[&deck].envelope(0);
    let net = env.get("nets").and_then(|n| n.get(role)).unwrap_or_else(|| panic!("no net {role} in {}", env.js_stringified()));
    let mut out: Vec<(usize, Option<i64>)> = net.get("transitions").and_then(JsonValue::as_object).unwrap().iter().filter_map(|(id, t)| t.get("midi").map(|m| (id[1..].parse().unwrap(), m.get("late").and_then(JsonValue::as_i64)))).collect();
    out.sort_by_key(|(s, _)| *s);
    out
}

#[test]
fn swing_reads_and_prints_as_written() {
    for t in ["deck A: hihat x x x x x x x x x x x x x x x x swing=0.2\n", "deck A: hihat x x x x x x x x x x x x x x x x swing=0.15 vel=60..90\n"] {
        assert_eq!(compiled(t).text, t);
    }
}

#[test]
fn the_off_sixteenths_are_late_and_the_on_ones_are_not() {
    let l = lates("deck A: hihat x x x x x x x x x x x x x x x x swing=0.2\n", Deck::A, "hihat");
    assert_eq!(l.len(), 16);
    for (s, late) in l {
        assert_eq!(late, (s % 2 == 1).then_some(10), "step {s}");
    }
    // only the part that says it swings
    let src = "deck A: hihat x x x x x x x x x x x x x x x x swing=0.3 | clap ~ ~ ~ ~ x ~ ~ x ~ ~ ~ ~ x ~ ~ ~\n";
    assert!(lates(src, Deck::A, "clap").iter().all(|(_, l)| l.is_none()));
    assert!(lates(src, Deck::A, "hihat").iter().any(|(_, l)| *l == Some(15)));
    // a part with no swing, or a swing of 0, has the bindings it always had
    assert_eq!(lates("deck A: hihat x x x x x x x x x x x x x x x x swing=0\n", Deck::A, "hihat"), lates("deck A: hihat x x x x x x x x x x x x x x x x\n", Deck::A, "hihat"));
    assert!(lates("deck A: hihat x x x x x x x x x x x x x x x x\n", Deck::A, "hihat").iter().all(|(_, l)| l.is_none()));
    // a tonal part too
    let l = lates("deck B: bass d2 d2 d2 d2 d2 d2 d2 d2 d2 d2 d2 d2 d2 d2 d2 d2 swing=1\n", Deck::B, "bass");
    assert!(l.iter().all(|(s, late)| *late == (s % 2 == 1).then_some(50)) && l.iter().any(|(_, x)| x.is_some()), "{l:?}");
}

#[test]
fn each_section_swings_its_own() {
    let src = "section one 1 bars {\n  deck A: hihat x x x x x x x x x x x x x x x x swing=0.1\n}\nsection two 1 bars {\n  deck A: hihat x x x x x x x x x x x x x x x x swing=0.2\n}\narrange one two\n";
    let c = check(src);
    assert!(c.ok(), "{:?}", c.diagnostics.iter().map(|d| d.message.clone()).collect::<Vec<_>>());
}

#[test]
fn the_errors_say_what_swing_takes() {
    assert!(one_error("deck A: hihat x x x x x x x x x x x x x x x x swing=2\n").contains("0 to 1"));
    assert!(one_error("deck A: hihat x x x x x x x x x x x x x x x x swing=0.1..0.2\n").contains("one amount"));
    assert!(one_error("deck A: hihat x x x x x x x x x x x x x x x x swing=lazy\n").contains("one amount"));
    // the program's own swing is still the program's setting
    assert!(check("swing 0.2\ndeck A: hihat x x x x x x x x x x x x x x x x swing=0.1\n").ok());
}
