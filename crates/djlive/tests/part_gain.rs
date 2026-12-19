//! `gain=` on a part (docs/BEATSCRIPT.md, "Parameters"): the part's level in dB on top of its velocities, carried on
//! every note's binding as `"gain"` only when set, so a program without it compiles to exactly what it did. Written
//! `gain=+6db`, `gain=-3db` or `gain=6`; printed `gain=+6db`. Not a reserved word.

use djengine::json::JsonValue;
use djlive::ast::Deck;
use djlive::compile::check;

fn compiled(src: &str) -> djlive::compile::Compiled {
    let c = check(src);
    assert!(c.ok(), "{src:?}: {:?}", c.diagnostics.iter().map(|d| d.message.clone()).collect::<Vec<_>>());
    c.compiled.unwrap()
}

fn canon(src: &str) -> String {
    compiled(src).text
}

fn one_error(src: &str) -> String {
    let c = check(src);
    let e: Vec<String> = c.diagnostics.iter().filter(|d| d.is_error()).map(|d| d.message.clone()).collect();
    assert_eq!(e.len(), 1, "{src:?}: {e:?}");
    e[0].clone()
}

fn bindings(src: &str, deck: Deck, role: &str) -> Vec<JsonValue> {
    let c = compiled(src);
    let env = c.decks[&deck].envelope(0);
    let net = env.get("nets").and_then(|n| n.get(role)).unwrap_or_else(|| panic!("no net {role} in {}", env.js_stringified()));
    net.get("transitions").and_then(JsonValue::as_object).unwrap().iter().filter_map(|(_, t)| t.get("midi").cloned()).collect()
}

#[test]
fn gain_reads_with_or_without_its_sign_and_unit_and_prints_with_both() {
    let t = "deck A: harmony <I IV> gain=+6db inst=warm-pad\n";
    assert_eq!(canon(t), t);
    for src in ["deck A: harmony <I IV> inst=warm-pad gain=6\n", "deck A: harmony <I IV> inst=warm-pad gain=6db\n", "deck A: harmony <I IV> gain=+6 inst=warm-pad\n"] {
        assert_eq!(canon(src), t, "{src:?}");
    }
    assert_eq!(canon("deck A: hihat x*8 gain=-3db\n"), "deck A: hihat x*8 gain=-3db\n");
    let once = canon("deck A: kick x ~ x ~ gain=-12\n");
    assert_eq!(canon(&once), once);
}

#[test]
fn gain_is_on_every_note_of_the_part_and_only_when_set() {
    let b = bindings("deck A: hihat x x. x x gain=+4db\n", Deck::A, "hihat");
    assert_eq!(b.len(), 4);
    assert!(b.iter().all(|m| m.get("gain").and_then(JsonValue::as_i64) == Some(4)), "{b:?}");
    // the velocities are as they were
    assert_eq!(b.iter().map(|m| m.get("velocity").and_then(JsonValue::as_i64).unwrap()).collect::<Vec<_>>(), [100, 40, 100, 100]);
    let plain = bindings("deck A: hihat x x. x x\n", Deck::A, "hihat");
    assert!(plain.iter().all(|m| m.get("gain").is_none()));
    // 0 dB is no gain at all: the binding is the plain one
    assert_eq!(bindings("deck A: hihat x x. x x gain=0\n", Deck::A, "hihat"), plain);
    let t = bindings("deck B: bass d2 ~ a1 ~ inst=acid gain=-6db cutoff=200\n", Deck::B, "bass");
    assert!(t.iter().all(|m| m.get("gain").and_then(JsonValue::as_i64) == Some(-6) && m.get("cutoff").is_some()));
}

#[test]
fn a_section_may_set_its_own_gain() {
    let src = "section one 1 bars {\n  deck A: harmony <I> inst=warm-pad gain=+8db\n}\nsection two 1 bars {\n  deck A: harmony <I> inst=warm-pad\n}\narrange one two\n";
    assert!(check(src).ok(), "{:?}", check(src).diagnostics.iter().map(|d| d.message.clone()).collect::<Vec<_>>());
}

#[test]
fn the_errors_say_what_gain_takes() {
    assert!(one_error("deck A: hihat x*4 gain=30\n").contains("-24 to 24"));
    assert!(one_error("deck A: hihat x*4 gain=1.5\n").contains("whole number"));
    assert!(one_error("deck A: hihat x*4 gain=-3..3\n").contains("one level"));
    assert!(one_error("deck A: hihat x*4 gain=loud\n").contains("number"));
    assert!(one_error("deck A: hihat x*4 gain=3 gain=4\n").contains("twice"));
    // a misspelling is pointed at it
    let c = check("deck A: hihat x*4 gian=3\n");
    assert!(c.diagnostics.iter().any(|d| d.help.as_deref().is_some_and(|h| h.contains("gain"))), "{:?}", c.diagnostics);
}

#[test]
fn gain_is_not_a_reserved_word() {
    assert!(check("let gain = x ~ x ~\ndeck A: kick gain\n").ok());
    assert!(check("section gain 1 bars {\n  deck A: kick x*4\n}\narrange gain\n").ok());
}
