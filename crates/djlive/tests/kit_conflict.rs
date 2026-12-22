//! A deck has one drum kit, and the last one its parts name is heard on all of them (beatscript-cli tests/kit_render.rs
//! `a_decks_last_kit_is_the_one_heard`): `check` warns at each `kit=` that is not heard.

use djlive::compile::check;
use djlive::diag::Severity;

/// The kit warnings of a program that must check: (the text each points at, its message).
fn said(src: &str) -> Vec<(String, String)> {
    let c = check(src);
    assert!(c.ok(), "{src}\n{:?}", c.diagnostics);
    c.diagnostics
        .iter()
        .filter(|d| d.message.contains("a deck has one drum kit"))
        .map(|d| {
            assert_eq!(d.severity, Severity::Warning);
            (src[d.span.start..d.span.end].to_string(), d.message.clone())
        })
        .collect()
}

#[test]
fn each_kit_that_is_not_heard_is_said_where_it_is_written() {
    let w = said("deck A: kick x ~ ~ ~ kit=drums-808 | snare ~ x ~ x kit=drums | hihat x*8 kit=drums-cr78\n");
    assert_eq!(w.iter().map(|(at, _)| at.as_str()).collect::<Vec<_>>(), ["drums-808", "drums"], "{w:?}");
    assert_eq!(w[0].1, "`drums-808` on `kick` is not heard: a deck has one drum kit, and deck A plays the last one named, `drums-cr78`");
    // the last named is the one heard, whichever it is
    let w = said("deck B: kick x ~ ~ ~ kit=drums-cr78 | hihat x*8 kit=drums-808\n");
    assert_eq!(w.len(), 1);
    assert!(w[0].0 == "drums-cr78" && w[0].1.ends_with("deck B plays the last one named, `drums-808`"), "{w:?}");
}

#[test]
fn a_deck_with_one_kit_says_nothing() {
    for src in [
        "deck A: kick x ~ ~ ~ | hihat x*8\n",
        "deck A: kick x ~ ~ ~ kit=drums-808 | hihat x*8 kit=drums-808\n",
        // a part that names none plays the deck's
        "deck A: kick x ~ ~ ~ kit=drums-808 | hihat x*8 | bass a1 ~ c2 ~\n",
        // `synth:NAME` is the same kit
        "deck A: kick x ~ ~ ~ kit=synth:drums-808 | hihat x*8 kit=drums-808\n",
        // each deck has its own
        "deck A: kick x ~ ~ ~ kit=drums-808\ndeck B: hihat x*8 kit=drums-cr78\n",
        // and so has each section
        "section one 1 bars {\n  deck A: kick x ~ ~ ~ kit=drums-808\n}\nsection two 1 bars {\n  deck A: kick x ~ ~ ~ kit=drums-cr78\n}\narrange one two\n",
    ] {
        assert_eq!(said(src), [], "{src}");
    }
}

/// `sound=kit:NAME` sets the deck's kit too.
#[test]
fn a_kit_named_by_sound_counts() {
    let w = said("deck A: kick x ~ ~ ~ kit=drums-808 | hihat x*8 sound=kit:drums-cr78\n");
    assert_eq!(w.len(), 1, "{w:?}");
    assert!(w[0].0 == "drums-808" && w[0].1.ends_with("`drums-cr78`"), "{w:?}");
}

/// A section played in several generations, one of them with a right copy, says it once.
#[test]
fn it_is_said_once_and_a_right_copy_adds_nothing() {
    let src = "key am\nlet p = x ~ x ~\nsection s 1 bars {\n  deck A: kick p kit=drums-808 | hihat x*8 kit=drums-cr78\n}\narrange {\n  s\n  ~ p jux rev\n  s\n}\n";
    let w = said(src);
    assert_eq!(w.len(), 1, "{w:?}");
    assert_eq!(said(&src.replace("drums-cr78", "drums-808")), []);
}

/// It is a warning only: the canonical text keeps every kit as written.
#[test]
fn the_text_and_its_cid_are_as_they_were() {
    let c = check("deck A: kick x ~ ~ ~ kit=drums-808 | hihat x*8 kit=drums-cr78\n").compiled.unwrap();
    assert!(c.text.contains("kit=drums-808") && c.text.contains("kit=drums-cr78"), "{}", c.text);
    assert_eq!(check(&c.text).compiled.unwrap().cid, c.cid);
}

/// A form whose own drums name two kits (`canon`) says nothing where it is only referred to: the `kit=` is not in that text.
/// Written out, it is, and says so.
#[test]
fn a_references_own_kits_are_not_the_programs_to_change() {
    let env = djlive::env::Env::none();
    let src = "arrange from template(canon, @mgm_pease_porridge_hot)\n";
    assert_eq!(said(src), []);
    let (text, _, _) = djlive::template::expand_all(src, &env).unwrap().unwrap();
    let w = said(&text);
    assert!(!w.is_empty() && w.iter().all(|(at, m)| at == "drums" && m.ends_with("`drums-lofi`")), "{w:?}");
}
