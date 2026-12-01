//! A `macro` line on the web (docs/beatscript/ext-control.md): it checks, and the browser plays it, as render and listen do (one
//! engine call on every host: djrust `Engine::fire_effect`, the `effects` live op). So `check` has no "does not play" warning for
//! it, and `snapshot::browser_plays` takes `effects fire` and `release`; the Effects window's other verbs are the booth's. The
//! page's `mapCall` (engine-calls.js, site/test/unit.mjs) says the same.

use djengine::json::JsonValue;

#[test]
fn check_says_nothing_of_a_macro_line_the_browser_plays_it() {
    let text = "deck A: kick x ~ x ~\nat bar 2: macro riser on A over 4 bars\n";
    let r = JsonValue::parse(&beatscript_api::check_json(text)).unwrap();
    assert_eq!(r.get("ok").and_then(JsonValue::as_bool), Some(true));
    let d = r.get("diagnostics").and_then(JsonValue::as_array).unwrap();
    assert!(!d.iter().any(|d| d.get("message").and_then(JsonValue::as_str).is_some_and(|m| m.contains("does not play"))), "{}", r.js_stringified());
    let e = |p: &str| beatscript_api::snapshot::browser_plays("effects", &JsonValue::parse(p).unwrap());
    assert_eq!(e(r#"{"action":"release","id":"tape_stop","target":"A"}"#), Ok(()));
    assert_eq!(e(r#"{"action":"fire","id":"riser","target":"A","bars":4}"#), Ok(()));
    assert!(e(r#"{"action":"tap","id":"riser"}"#).unwrap_err().contains("`effects tap`"));
}
