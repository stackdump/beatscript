//! X3: `deck A: mute|unmute|solo ROLE`, the word widened from a stem to a part's role (docs/BEATSCRIPT.md, "Part mute").
//! It lowers to the registry's `deck mute_part`; a stem's name keeps the lowering it had.

use djlive::compile::{check, Compiled, Effect};
use djlive::parse::parse;
use djlive::print::canonical;

const HEAD: &str = "#! beatscript 2\ntempo 124\nkey am\nsection s 16 bars {\n  deck A: kick x ~ x ~ | snare ~ x ~ x | hihat x*8\n  deck B: bass a2 ~ c3 ~ | arp arp(am7, up, 8)\n";

fn compiled(src: &str) -> Compiled {
    let c = check(src);
    let errs: Vec<String> = c.diagnostics.iter().filter(|d| d.is_error()).map(|d| d.message.clone()).collect();
    assert!(errs.is_empty(), "{errs:?}\n{src}");
    c.compiled.expect("compiled")
}

fn calls(c: &Compiled) -> Vec<String> {
    c.controls.iter().filter_map(|k| if let Effect::Calls(cs) = &k.effect { Some(cs.iter().map(|x| x.text()).collect::<Vec<_>>()) } else { None }).flatten().collect()
}

fn body(line: &str) -> Compiled {
    compiled(&format!("{HEAD}  {line}\n}}\narrange s\n"))
}

#[test]
fn a_part_role_lowers_to_mute_part() {
    let cases: &[(&str, &str)] = &[
        ("at bar 4: deck A: mute kick", "deck {\"action\":\"mute_part\",\"deck\":\"A\",\"on\":true,\"role\":\"kick\"}"),
        ("at bar 4: deck A: unmute hihat", "deck {\"action\":\"mute_part\",\"deck\":\"A\",\"on\":false,\"role\":\"hihat\"}"),
        ("at bar 4: deck B: solo arp", "deck {\"action\":\"mute_part\",\"deck\":\"B\",\"on\":false,\"role\":\"arp\",\"solo\":true}"),
    ];
    for (line, want) in cases {
        let c = body(line);
        let got = calls(&c);
        assert_eq!(got.len(), 1, "{line}: {got:?}");
        assert_eq!(&got[0], want, "{line}");
    }
}

#[test]
fn a_timed_part_mute_is_put_back_by_for() {
    let c = body("at bar 8 for 4 bars: deck B: mute bass");
    // `bass` is a stem as well as a role: it keeps the stem's lowering (the same part)
    assert!(calls(&c).iter().any(|l| l.contains("\"role\":\"bass\"") && l.contains("\"on\":false")), "{:?}", calls(&c));
    let c = body("at bar 8 for 4 bars: deck A: mute snare");
    let k = c.controls.iter().find(|k| matches!(&k.effect, Effect::Calls(cs) if cs.iter().any(|x| x.text().contains("mute_part")))).expect("the mute");
    assert_eq!(k.hold.map(|d| d.canonical()), Some("4 bars".to_string()));
    assert!(k.undo.iter().any(|u| u.text().contains("mute_part") && u.text().contains("\"on\":false")), "{:?}", k.undo.iter().map(|u| u.text()).collect::<Vec<_>>());
}

#[test]
fn a_stems_name_keeps_the_lowering_it_had() {
    let c = body("at bar 4: deck A: mute drums");
    assert_eq!(calls(&c).len(), 4);
    assert!(calls(&c).iter().all(|l| l.contains("\"action\":\"role\"")), "{:?}", calls(&c));
}

#[test]
fn a_word_that_is_no_part_says_the_roles_and_stems() {
    let c = check(&format!("{HEAD}  at bar 4: deck A: mute snar\n}}\narrange s\n"));
    let d = c.diagnostics.iter().find(|d| d.is_error()).expect("an error");
    assert!(d.message.contains("not one of a deck's stems or parts"), "{}", d.message);
    assert!(d.help.as_deref().unwrap_or("").contains("snare"), "{:?}", d.help);
}

#[test]
fn it_needs_a_deck_and_prints_as_written() {
    let c = check(&format!("{HEAD}  at bar 4: master: mute kick\n}}\narrange s\n"));
    assert!(c.diagnostics.iter().any(|d| d.is_error() && d.message.contains("needs a deck")), "{:?}", c.diagnostics);
    let once = canonical(&parse(&format!("{HEAD}  at bar 4 for 2 bars: deck A: solo kick\n}}\narrange s\n")).program);
    assert!(once.contains("at bar 4 for 2 bars: deck A: solo kick"), "{once}");
    assert_eq!(canonical(&parse(&once).program), once);
}
