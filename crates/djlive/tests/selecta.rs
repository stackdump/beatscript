//! The DJ tier, Selecta (docs/BEATSCRIPT.md "The DJ tier: Selecta", docs/dj-language.md taste calls 6 to 8): a deck's stems
//! (`mute | unmute | solo STEM`), its loop (`loop N beats | off`), its beat jump (`jump N beats | N bars`) and the cue points of a
//! sample (`cue SAMPLE.NAME at bar N [beat B]`). Each lowers to the registry's deck verbs, `for` puts each back, check says
//! `needs: booth` of a program that uses one and of no other, every error says where and what would fix it, and the words stay
//! free names, so the programs written before keep their CIDs (tests/cid_pins.rs in beatscript-api holds them).

use djengine::json::JsonValue;
use djlive::compile::{check, Compiled, Effect};

fn compiled(src: &str) -> Compiled {
    let c = check(src);
    c.compiled.unwrap_or_else(|| panic!("does not compile:\n{src}\n{}", djlive::diag::render_all(&c.diagnostics, src)))
}

/// The first error of a program that must not compile: its message, its help and the text it points at.
fn error(src: &str) -> (String, String, String) {
    let c = check(src);
    assert!(c.compiled.is_none(), "compiles, and should not:\n{src}");
    let d = c.diagnostics.iter().find(|d| d.is_error()).expect("an error");
    (d.message.clone(), d.help.clone().unwrap_or_default(), src[d.span.start..d.span.end].to_string())
}

/// Every call a program's controls make, as `noun key=value ...` in the params' order, then ` | undo ...` for what puts it back.
fn calls(c: &Compiled) -> Vec<String> {
    let one = |noun: &str, p: &JsonValue| {
        let mut s = noun.to_string();
        if let JsonValue::Object(o) = p {
            for (k, v) in o.iter() {
                s.push_str(&format!(" {k}={}", v.js_stringified().trim_matches('"')));
            }
        }
        s
    };
    let mut out = Vec::new();
    for ctl in &c.controls {
        let Effect::Calls(cs) = &ctl.effect else { continue };
        for x in cs {
            out.push(one(&x.noun, &x.params));
        }
        for u in &ctl.undo {
            out.push(format!("| undo {}", one(&u.noun, &u.params)));
        }
    }
    out
}

/// The tier on two generated decks (kept here, not in examples/: a program in the repo's examples is pinned by tests/cid_pins.rs,
/// and this batch adds no pin).
const SELECTA: &str = r#"#! beatscript 2
# Selecta, the DJ tier (docs/BEATSCRIPT.md "The DJ tier: Selecta", docs/dj-language.md): a deck's stems, a slip loop and a
# beat jump, on two generated decks. check says `needs: booth` of it: the booth plays these lines, a host that is no booth
# says what it would not play.
tempo 124
key am

let kicks = x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ x ~ ~ ~
let hats = ~ ~ x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ x ~
let line = a2 ~ a2 c3 ~ a2 e3 ~ a2 ~ g2 ~ a2 ~ c3 ~
let lead = ~ ~ e4 ~ c4 ~ ~ a3 ~ ~ e4 ~ g4 ~ e4 ~

deck A: kick kicks | hihat hats vel=50..80 | bass line inst=sub-bass | melody lead inst=pwm-lead
deck B: kick kicks | harmony <chord(am) chord(f) chord(c) chord(g)> inst=warm-pad | arp arp(am7, up, 8)

# the drums alone for the first phrase, then the rest back
for 8 bars: deck A: solo drums
# the lead out for four bars, and back
at bar 12 for 4 bars: deck A: mute vocals
# a four-beat slip loop on B, let go when its two bars are up
at bar 16 for 2 bars: deck B: loop 4 beats
# eight beats back on B, in its place in the beat
at bar 24: deck B: jump -8 beats
end at bar 32
"#;

const HEAD: &str = "#! beatscript 2\ntempo 124\nkey am\ndeck A: kick x ~ x ~ | bass a2 ~ c3 ~ | melody e4 ~ ~ ~\ndeck B: kick x ~ x ~ | harmony chord(am) | arp arp(am7, up, 8)\n";

#[test]
fn the_example_checks_and_needs_the_booth() {
    let src = SELECTA;
    let c = compiled(src);
    assert!(c.booth, "the DJ tier is the booth's");
    let all = calls(&c);
    // `for 8 bars: deck A: solo drums`: the other three stems' roles off, and back on
    for r in ["bass", "melody", "harmony", "arp"] {
        assert!(all.contains(&format!("deck action=role deck=A role={r} on=false")), "{all:#?}");
        assert!(all.contains(&format!("| undo deck action=role deck=A role={r} on=true")), "{all:#?}");
    }
    for r in ["kick", "snare", "hihat", "clap"] {
        assert!(!all.iter().any(|l| l.contains(&format!("role={r} "))), "solo drums leaves the drums as they are: {all:#?}");
    }
    assert!(all.contains(&"deck action=loop deck=B op=beats beats=4".to_string()), "{all:#?}");
    assert!(all.contains(&"| undo deck action=loop deck=B op=exit".to_string()), "{all:#?}");
    assert!(all.contains(&"deck action=jump deck=B beats=-8".to_string()), "{all:#?}");
    // the canonical text keeps what was written
    for l in ["for 8 bars: deck A: solo drums", "at bar 12 for 4 bars: deck A: mute vocals", "at bar 16 for 2 bars: deck B: loop 4 beats", "at bar 24: deck B: jump -8 beats"] {
        assert!(c.text.contains(l), "{l} not in\n{}", c.text);
    }
}

#[test]
fn each_construct_lowers_to_the_deck_verbs() {
    let cases: &[(&str, &[&str])] = &[
        ("deck A: mute vocals", &["deck action=role deck=A role=melody on=false"]),
        ("deck B: unmute bass", &["deck action=role deck=B role=bass on=true"]),
        ("deck A: mute drums", &["deck action=role deck=A role=kick on=false", "deck action=role deck=A role=snare on=false", "deck action=role deck=A role=hihat on=false", "deck action=role deck=A role=clap on=false"]),
        ("deck A: solo other", &["deck action=role deck=A role=kick on=false", "deck action=role deck=A role=snare on=false", "deck action=role deck=A role=hihat on=false", "deck action=role deck=A role=clap on=false", "deck action=role deck=A role=bass on=false", "deck action=role deck=A role=melody on=false"]),
        ("deck A: loop 1/2 beats", &["deck action=loop deck=A op=beats beats=0.5"]),
        ("deck A: loop off", &["deck action=loop deck=A op=exit"]),
        ("deck A: jump 16 bars", &["deck action=jump deck=A beats=64"]),
        ("deck B: jump -2 beats", &["deck action=jump deck=B beats=-2"]),
        // a bare `mute` is the strip's, as it always was
        ("deck A: mute", &["mixer deck=A mute=true"]),
    ];
    for (line, want) in cases {
        let c = compiled(&format!("{HEAD}at bar 4: {line}\n"));
        assert_eq!(calls(&c), want.iter().map(|s| s.to_string()).collect::<Vec<_>>(), "{line}");
        assert_eq!(c.booth, *line != "deck A: mute", "{line}");
    }
}

#[test]
fn a_program_without_the_tier_does_not_need_the_booth() {
    let c = compiled(&format!("{HEAD}at bar 4: deck A: mute\nat bar 8: deck A: filter lp 400\nloop\n"));
    assert!(!c.booth);
}

#[test]
fn a_cue_point_is_declared_once_on_a_sample_and_a_jump_to_it_waits_for_the_grid() {
    let sample = "use restricted\nsample tune from \"sha256:0000000000000000000000000000000000000000000000000000000000000000\" license restricted-private else bright-pluck\n";
    // declared on a sample: it checks, and needs the booth
    let c = compiled(&format!("{HEAD}{sample}cue tune.drop at bar 32 beat 2\n"));
    assert!(c.booth);
    assert!(c.text.contains("cue tune.drop at bar 32 beat 2"), "{}", c.text);
    // on no sample
    let (m, h, at) = error(&format!("{HEAD}cue tune.drop at bar 32\n"));
    assert!(m.contains("no sample of this program"), "{m}");
    assert!(h.contains("sample tune from"), "{h}");
    assert_eq!(at, "tune");
    // twice
    let (m, _, at) = error(&format!("{HEAD}{sample}cue tune.drop at bar 32\ncue tune.drop at bar 40\n"));
    assert!(m.contains("a cue point already, at bar 32"), "{m}");
    assert_eq!(at, "drop");
    // a jump to one that is not declared says the nearest
    let (m, h, at) = error(&format!("{HEAD}{sample}cue tune.drop at bar 32\nat bar 4: deck A: jump tune.dorp\n"));
    assert!(m.contains("no cue point"), "{m}");
    assert!(h.contains("jump tune.drop"), "{h}");
    assert_eq!(at, "tune.dorp");
    // a jump to a declared one is refused, with what to write meanwhile
    let (m, h, at) = error(&format!("{HEAD}{sample}cue tune.drop at bar 32\nat bar 4: deck A: jump tune.drop\n"));
    assert!(m.contains("beat grid"), "{m}");
    assert!(h.contains("jump 16 bars"), "{h}");
    assert_eq!(at, "tune.drop");
}

#[test]
fn every_error_points_at_its_place_and_says_the_fix() {
    let cases: &[(&str, &str, &str, &str)] = &[
        ("at bar 4: deck A: mute vocal", "not one of a deck's stems", "mute vocals", "vocal"),
        ("at bar 4: deck A: solo", "takes the stem it keeps", "solo drums", ""),
        ("at bar 4: master: solo drums", "needs a deck", "", "master"),
        ("at bar 4: deck A: loop 0 beats", "more than 0 beats", "loop 4 beats", "0"),
        ("at bar 4: deck A: loop 4", "counted in beats", "loop 4 beats", ""),
        ("at bar 4: deck A: jump 0 beats", "a jump goes somewhere", "jump -8 beats", "0"),
        ("at bar 4: deck A: jump 8", "counted in beats or bars", "jump 8 beats", ""),
        ("at bar 4: deck A: jump", "takes how far", "jump -8 beats", ""),
        ("for 4 bars: deck A: jump 8 beats", "can be put back", "", ""),
    ];
    for (line, msg, help, at) in cases {
        let (m, h, a) = error(&format!("{HEAD}{line}\n"));
        assert!(m.contains(msg), "{line}: {m}");
        assert!(h.contains(help), "{line}: {h}");
        if !at.is_empty() {
            assert_eq!(&a, at, "{line}");
        }
    }
}

#[test]
fn the_words_stay_free_names() {
    // a section and a let named for the tier's words, and the song's `loop`, read as they always did
    let c = compiled("#! beatscript 2\ntempo 124\nlet solo = x ~ x ~\nsection jump 4 bars {\n  deck A: kick solo\n}\nsection cue 4 bars {\n  deck A: kick x x x x\n}\narrange jump cue\nloop\n");
    assert!(!c.booth);
    assert!(c.looped);
}
