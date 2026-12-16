//! The page's checker on the full ace call (docs/beatscript/ext-ace.md "The full call"): beatscript.app checks the line, warns
//! at it that `ace` needs the desktop booth, and plays nothing for it. `BEATSCRIPT_ACE_PROGRAM=<file>` checks that program
//! instead of the one here.

const DARK: &str = r#"#! beatscript 2
use restricted
tempo 140
key am
sample dark from ace remix program z4EBG9j37QBGtpgBbGG2nLFDQ3nvwq1FdePDEjcZDiSLtHVbRVy "dark acid techno, minor key, 303 acid lines, four-to-the-floor, driving, hypnotic, 140 bpm, A minor" crop=0..420 gate=key+tempo seed=2088584737 shift=1.0 steps=8 strength=0.5 voice=none takes=1
section cover 105 bars {
  row: clip dark
}
arrange cover
"#;

#[test]
fn the_page_checks_the_full_call_warns_and_plays_nothing() {
    let text = std::env::var_os("BEATSCRIPT_ACE_PROGRAM").map(|p| std::fs::read_to_string(p).expect("the program")).unwrap_or_else(|| DARK.to_string());
    let out = djweb::beatscript_check(&text);
    println!("{out}");
    use djrust::json::JsonValue;
    let j = JsonValue::parse(&out).expect("JSON");
    assert_eq!(j.get("ok").and_then(JsonValue::as_bool), Some(true), "{out}");
    let s = |d: &JsonValue, k: &str| d.get(k).and_then(JsonValue::as_str).unwrap_or("").to_string();
    let said: Vec<String> = j.get("diagnostics").and_then(JsonValue::as_array).into_iter().flatten().map(|d| format!("{}: {}", s(d, "severity"), s(d, "message"))).collect();
    assert!(said.iter().any(|m| m.starts_with("warning") && m.contains("`ace` needs the desktop booth: here `dark` is checked, and nothing is made or played")), "{said:?}");
    assert!(said.iter().any(|m| m.starts_with("warning") && m.contains("`dark` plays nothing here")), "{said:?}");
    assert!(!said.iter().any(|m| m.starts_with("error")), "{said:?}");
}
