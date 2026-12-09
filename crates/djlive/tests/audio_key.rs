//! Key-follow (docs/beatscript/flip.md): a recording whose `key` does not share its notes with the key in force where a deck
//! plays it is a warning that names the notes that rub and the key to write.

use djlive::compile::check;

const H: &str = "0e5f3a1c9b2d4e6f8a0b1c2d3e4f5a6b7c8d9e0f1a2b3c4d5e6f7a8b9c0d1e2f";

fn warnings(src: &str) -> Vec<(String, Option<String>)> {
    let c = check(src);
    let errs: Vec<String> = c.diagnostics.iter().filter(|d| d.is_error()).map(|d| d.message.clone()).collect();
    assert!(errs.is_empty(), "{errs:?}\n{src}");
    c.diagnostics.iter().filter(|d| !d.is_error() && d.message.contains("on the wheel")).map(|d| (d.message.clone(), d.help.clone())).collect()
}

fn prog(song_key: &str, value: &str, section_key: &str) -> String {
    let sk = if section_key.is_empty() { String::new() } else { format!("  key {section_key}\n") };
    format!(
        "#! beatscript 2\nuse restricted\ntempo 133.47\nkey {song_key}\nlet crank = stems \"sha256:{H}\" {value}\ncue crank.hook at 12.5s\nsection groove 8 bars {{\n{sk}  deck A: crank vocals @hook\n  deck B: kick x ~ x ~ | bass 1 ~ 5 ~\n}}\narrange groove\n"
    )
}

#[test]
fn an_a_minor_vocal_over_d_minor_rubs() {
    // tonight's clash: the Crank That vocal (A minor, 93.32 BPM, key-locked to 133.47) over Garden of Acid's D minor
    let w = warnings(&prog("dm", "bpm 93.32 key am keylock", ""));
    assert_eq!(w.len(), 1, "{w:?}");
    let (m, help) = &w[0];
    assert!(m.contains("A minor") && m.contains("D minor") && m.contains("adjacent"), "{m}");
    assert!(m.contains("its B rub against the key's Bb"), "{m}");
    assert_eq!(help.as_deref(), Some("key am (or c) where it plays, so the bass and the pads follow it"));
}

#[test]
fn the_same_key_or_its_relative_is_quiet() {
    assert!(warnings(&prog("am", "bpm 133.47 key am", "")).is_empty());
    assert!(warnings(&prog("c", "bpm 133.47 key am", "")).is_empty());
    // a section's own key is the key in force there
    assert!(warnings(&prog("dm", "bpm 133.47 key am", "am")).is_empty());
    assert_eq!(warnings(&prog("am", "bpm 133.47 key am", "dm")).len(), 1);
    // no key said: nothing to compare
    assert!(warnings(&prog("dm", "bpm 133.47", "")).is_empty());
}

#[test]
fn a_change_of_speed_without_keylock_moves_the_key_it_is_heard_in() {
    // 166.84 -> 133.47 is 0.8x: about four semitones down, so an A minor vocal is heard in F minor
    assert!(warnings(&prog("fm", "bpm 166.84 key am", "")).is_empty());
    let w = warnings(&prog("am", "bpm 166.84 key am", ""));
    assert_eq!(w.len(), 1);
    assert!(w[0].0.contains("heard -4 semitones") && w[0].0.contains("F minor"), "{:?}", w[0]);
    // with keylock the pitch is kept
    assert!(warnings(&prog("am", "bpm 166.84 key am keylock", "")).is_empty());
}
