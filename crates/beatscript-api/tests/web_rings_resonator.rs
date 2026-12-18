//! The page plays rings and the resonator: `check` on the browser's engine (the web build's registry) has no "the browser
//! does not play this" for `against(...)`, an arp's `on=`, the resonator voice and its knobs, or the resonator insert line,
//! as it has none for the filter. The two examples are held to it whole.

use beatscript_api::run::Run;
use djengine::json::JsonValue;

fn warnings(t: &str) -> Vec<String> {
    let ev = Run::new().check(t);
    assert_eq!(ev.get("ok").and_then(JsonValue::as_bool), Some(true), "{}", ev.js_stringified());
    ev.get("diagnostics").unwrap().as_array().unwrap().iter().filter(|d| d.get("severity").and_then(JsonValue::as_str) == Some("warning")).map(|d| d.get("message").and_then(JsonValue::as_str).unwrap().to_string()).collect()
}

#[test]
fn the_browser_plays_rings_and_the_resonator() {
    for t in [
        "deck A: hihat against(3, [x x?0.5 x x?0.5])\ndeck B: arp arp(am7, up, on=e(3,8))\n",
        "deck B: melody a3 c4 e4 ~ inst=resonator-bell bright=60 structure=40 exciter=impulse mix=5 decay=3000\n",
        "deck A: kick x ~ x ~\ndeck A: resonator bell\ndeck A: resonator a2 0.2 -> 0.6 over 8 bars\ndeck A: resonator decay 0.6\ndeck A: resonator bright 0.4\nat bar 8: deck A: resonator off\n",
        "deck A: kick x ~ x ~\nmaster: resonator membrane\nmaster: resonator e2 0.3\n",
        include_str!("../../../examples/beatscript/rings-three-against-four.beatscript"),
        include_str!("../../../examples/beatscript/resonator-bells-and-strings.beatscript"),
    ] {
        let w = warnings(t);
        assert!(w.iter().all(|w| !w.contains("does not play this")), "{t}\n{w:?}");
    }
}
