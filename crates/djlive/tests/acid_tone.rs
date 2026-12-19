//! `tone=` on an acid part (docs/BEATSCRIPT.md, "Expression marks"): the acid voice's oscillator from a sine (0) to its
//! 303 saw (100), a knob like `cutoff=`: a round, dark bass that still takes `!` (accent) and `^` (slide). Carried on
//! every note's binding as `"tone"` only when set, so a program without it compiles to what it did.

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

fn bindings(src: &str) -> Vec<JsonValue> {
    let c = compiled(src);
    let env = c.decks[&Deck::B].envelope(0);
    let net = env.get("nets").and_then(|n| n.get("bass")).unwrap();
    net.get("transitions").and_then(JsonValue::as_object).unwrap().iter().filter_map(|(_, t)| t.get("midi").cloned()).collect()
}

#[test]
fn tone_is_on_every_note_with_the_marks_and_reads_back() {
    let src = "deck B: bass d2! ~ d2 a1^ e2 ~ inst=acid cutoff=180 tone=20\n";
    assert_eq!(compiled(src).text, "deck B: bass d2! ~ d2 a1^ e2 ~ cutoff=180 inst=acid tone=20\n");
    let b = bindings(src);
    assert_eq!(b.len(), 4);
    assert!(b.iter().all(|m| m.get("tone").and_then(JsonValue::as_i64) == Some(20)), "{b:?}");
    // the accent rides in the velocity and the slide on the note, as on any acid part
    assert!(b.iter().any(|m| m.get("velocity").and_then(JsonValue::as_i64) == Some(127)));
    assert!(b.iter().any(|m| m.get("slide").and_then(JsonValue::as_bool) == Some(true)));
    let e = djengine::pflow::NoteExpr::from_json(&b[0]);
    assert_eq!((e.acid.tone, e.acid.cutoff_hz), (Some(20), 180));
    // tone=0 is said (a sine is a turn of the knob)
    assert!(bindings("deck B: bass d2 ~ inst=acid tone=0\n").iter().all(|m| m.get("tone").and_then(JsonValue::as_i64) == Some(0)));
    // none: the bindings an acid part always had
    assert!(bindings("deck B: bass d2 ~ inst=acid\n").iter().all(|m| m.get("tone").is_none()));
}

#[test]
fn the_errors_and_the_warning() {
    assert!(one_error("deck B: bass d2 ~ inst=acid tone=101\n").contains("0 to 100"));
    assert!(one_error("deck B: bass d2 ~ inst=acid tone=10..20\n").contains("one number"));
    assert!(one_error("deck A: kick x ~ tone=10\n").contains("tonal part"));
    let c = check("deck B: bass d2 ~ inst=sub-bass tone=10\n");
    assert!(c.ok() && c.diagnostics.iter().any(|d| !d.is_error() && d.message.contains("knob of the acid voice")), "{:?}", c.diagnostics);
    // not a reserved word
    assert!(check("let tone = d2 ~ d2 ~\ndeck B: bass tone inst=acid tone=30\n").ok());
}
