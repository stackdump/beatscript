//! Audio as notation (docs/beatscript/audio.md): `let NAME = stems "sha256:…"`, `cue NAME.PLACE at 86.077s`, and `deck A: NAME
//! stems @cue` in a section, lowered to the booth's deck calls.

use djlive::compile::{check, Compiled, Effect, Timing};

fn canonical(src: &str) -> Option<String> {
    let p = djlive::parse::parse(src);
    if p.diagnostics.iter().any(|d| d.is_error()) {
        return None;
    }
    Some(djlive::print::canonical(&p.program))
}

const H: &str = "0e5f3a1c9b2d4e6f8a0b1c2d3e4f5a6b7c8d9e0f1a2b3c4d5e6f7a8b9c0d1e2f";
const H2: &str = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";

fn compiled(src: &str) -> Compiled {
    let c = check(src);
    let errs: Vec<String> = c.diagnostics.iter().filter(|d| d.is_error()).map(|d| format!("{} ({:?})", d.message, d.help)).collect();
    assert!(errs.is_empty(), "{errs:?}\n{src}");
    c.compiled.expect("compiled")
}

fn errors(src: &str) -> Vec<String> {
    check(src).diagnostics.iter().filter(|d| d.is_error()).map(|d| d.message.clone()).collect()
}

/// (bar, call text) of every deck call, in the order the controls are listed.
fn deck_calls(c: &Compiled) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for k in &c.controls {
        let at = match k.timing {
            Timing::Now => "now".to_string(),
            Timing::At(b) => b.to_string(),
            t => format!("{t:?}"),
        };
        if let Effect::Calls(cs) = &k.effect {
            for x in cs {
                if x.noun == "deck" {
                    out.push((at.clone(), x.text()));
                }
            }
        }
    }
    out
}

fn head() -> String {
    format!("#! beatscript 2\nuse restricted\ntempo 133.47\nkey dm\nlet eden = stems \"sha256:{H}\" bpm 133.47 key dm\ncue eden.verse at 86.077s\ncue eden.hook at 105.958s\n")
}

fn garden() -> String {
    format!(
        "{}section intro 8 bars {{\n  deck B: kick x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ x ~ ~ ~\n}}\nsection groove 16 bars {{\n  deck A: eden vocals @verse\n  at bar 8: deck A: eden vocals @hook\n  deck B: kick x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ x ~ ~ ~\n}}\nsection break 8 bars {{\n  deck B: hihat x x ~ x\n}}\narrange intro groove break\nloop\n",
        head()
    )
}

#[test]
fn the_declaration_and_the_line_are_canonical() {
    let src = garden();
    let c = check(&src);
    assert!(c.diagnostics.iter().all(|d| !d.is_error()), "{:?}", c.diagnostics);
    let canon = canonical(&src).expect("canonical");
    assert!(canon.contains(&format!("let eden = stems \"sha256:{H}\" bpm 133.47 key dm\n")), "{canon}");
    assert!(canon.contains("cue eden.verse at 86.077s\n"), "{canon}");
    assert!(canon.contains("  deck A: eden vocals @verse\n"), "{canon}");
    assert!(canon.contains("  at bar 8: deck A: eden vocals @hook\n"), "{canon}");
    // the canonical text reads back as itself
    assert_eq!(canonical(&canon).expect("again"), canon);
}

#[test]
fn stems_and_cue_in_either_order_print_one_way() {
    let a = canonical(&format!("{}deck A: eden @verse drums+bass\n", head())).unwrap();
    let b = canonical(&format!("{}deck A: eden drums+bass @verse\n", head())).unwrap();
    assert_eq!(a, b);
    assert!(a.contains("deck A: eden drums+bass @verse"), "{a}");
}

#[test]
fn garden_of_acid_lowers_to_the_deck_calls() {
    let c = compiled(&garden());
    let got = deck_calls(&c);
    let asset = format!("sha256:{H}");
    let want: Vec<(String, String)> = vec![
        // the intro: deck A rests
        ("0".into(), "deck {\"action\":\"pause\",\"deck\":\"A\"}".into()),
        // the groove: the verse, the vocals alone
        ("8".into(), "deck {\"action\":\"seek\",\"deck\":\"A\",\"seconds\":86.077}".into()),
        ("8".into(), "deck {\"action\":\"stem_select\",\"deck\":\"A\",\"quant\":\"now\",\"stem\":\"vocals\"}".into()),
        ("8".into(), "deck {\"action\":\"play\",\"deck\":\"A\"}".into()),
        // eight bars in: the hook
        ("16".into(), "deck {\"action\":\"seek\",\"deck\":\"A\",\"seconds\":105.958}".into()),
        ("16".into(), "deck {\"action\":\"stem_select\",\"deck\":\"A\",\"quant\":\"now\",\"stem\":\"vocals\"}".into()),
        ("16".into(), "deck {\"action\":\"play\",\"deck\":\"A\"}".into()),
        // the break: deck A rests
        ("24".into(), "deck {\"action\":\"pause\",\"deck\":\"A\"}".into()),
        // the load, once, when the program starts (the program's tempo is the source's: no `deck tempo`)
        ("now".into(), format!("deck {{\"action\":\"stems\",\"asset\":\"{asset}\",\"bpm\":133.47,\"deck\":\"A\"}}")),
    ];
    for w in &want {
        assert!(got.contains(w), "missing {w:?}\nin {got:#?}");
    }
    assert_eq!(got.len(), want.len(), "{got:#?}");
    // in a bar, the seek comes before the stems and the play
    let bar8: Vec<&String> = got.iter().filter(|(b, _)| b == "8").map(|(_, t)| t).collect();
    assert!(bar8[0].contains("seek") && bar8.last().unwrap().contains("play"), "{bar8:?}");
}

#[test]
fn all_stems_when_none_are_named_and_the_top_with_no_cue() {
    let c = compiled(&format!("{}section one 8 bars {{\n  deck A: eden\n}}\narrange one\n", head()));
    let got: Vec<String> = deck_calls(&c).into_iter().map(|(_, t)| t).collect();
    assert!(got.iter().any(|t| t.contains("\"seconds\":0")), "{got:#?}");
    let sel: Vec<&String> = got.iter().filter(|t| t.contains("stem_select")).collect();
    assert_eq!(sel.len(), 4, "{sel:#?}");
    assert!(sel[0].contains("\"stem\":\"drums\"") && !sel[0].contains("add"));
    assert!(sel[1..].iter().all(|t| t.contains("\"add\":")));
}

#[test]
fn a_cue_in_bars_counts_on_the_sources_grid() {
    // 120 BPM: a bar is 2 s; offset 0.5 s; bar 10 beat 2 is 10.5 bars = 21 s, + 0.5
    let src = format!("#! beatscript 2\nuse restricted\ntempo 120\nlet t = audio \"sha256:{H}\" bpm 120 offset 0.5s\ncue t.drop at bar 10 beat 2\nsection one 4 bars {{\n  deck A: t @drop\n}}\narrange one\n");
    let c = compiled(&src);
    let got: Vec<String> = deck_calls(&c).into_iter().map(|(_, t)| t).collect();
    assert!(got.iter().any(|t| t.contains("\"seconds\":21.5")), "{got:#?}");
    // one file: `deck file`, no stem selection
    assert!(got.iter().any(|t| t.contains("\"action\":\"file\"")), "{got:#?}");
    assert!(!got.iter().any(|t| t.contains("stem_select")), "{got:#?}");
}

#[test]
fn another_tempo_sets_the_deck_to_the_programs() {
    let src = format!("#! beatscript 2\nuse restricted\ntempo 128\nlet t = audio \"sha256:{H}\" bpm 120\nsection one 4 bars {{\n  deck A: t\n}}\narrange one\n");
    let got: Vec<String> = deck_calls(&compiled(&src)).into_iter().map(|(_, t)| t).collect();
    assert!(got.iter().any(|t| t == "deck {\"action\":\"tempo\",\"bpm\":128,\"deck\":\"A\"}"), "{got:#?}");
}

#[test]
fn for_n_bars_rests_the_deck_where_it_ends() {
    let src = format!("{}section one 16 bars {{\n  at bar 0 for 4 bars: deck A: eden @verse\n  at bar 8: deck A: eden @hook\n}}\narrange one\n", head());
    let got = deck_calls(&compiled(&src));
    assert!(got.contains(&("4".into(), "deck {\"action\":\"pause\",\"deck\":\"A\"}".into())), "{got:#?}");
}

#[test]
fn a_second_source_on_the_deck_loads_where_it_starts() {
    let src = format!("{}let other = stems \"sha256:{H2}\"\nsection one 4 bars {{\n  deck A: eden\n}}\nsection two 4 bars {{\n  deck A: other drums\n}}\narrange one two\nloop\n", head());
    let got = deck_calls(&compiled(&src));
    let loads: Vec<&(String, String)> = got.iter().filter(|(_, t)| t.contains("\"action\":\"stems\"")).collect();
    // once at the start (eden), at b (other), and at a again (round the loop: the deck holds other there)
    assert_eq!(loads.len(), 3, "{loads:#?}");
    assert!(loads.iter().any(|(b, t)| b == "4" && t.contains(H2)), "{loads:#?}");
    assert!(loads.iter().any(|(b, t)| b == "0" && t.contains(H)), "{loads:#?}");
}

#[test]
fn a_song_line_plays_the_whole_song_and_never_rests() {
    let src = format!("{}deck A: eden vocals\nsection one 4 bars {{\n  deck B: kick x\n}}\narrange one\n", head());
    let got = deck_calls(&compiled(&src));
    assert!(!got.iter().any(|(_, t)| t.contains("pause")), "{got:#?}");
}

#[test]
fn the_rights_are_a_samples() {
    // no `use restricted`: an error naming the stems set
    let src = garden().replace("use restricted\n", "");
    let errs = errors(&src);
    assert!(errs.iter().any(|e| e.contains("restricted") && e.contains("eden")), "{errs:?}");
    // a CC0 value is open
    let open = format!("#! beatscript 2\ntempo 120\nlet t = audio \"sha256:{H}\" bpm 120 license cc0\nsection one 4 bars {{\n  deck A: t\n}}\narrange one\n");
    assert!(errors(&open).is_empty(), "{:?}", errors(&open));
    assert!(canonical(&open).unwrap().contains("license cc0"));
}

#[test]
fn errors_say_what_to_write() {
    let e = errors(&format!("#! beatscript 2\nuse restricted\nlet t = stems \"~/music/eden\"\n"));
    assert!(e.iter().any(|m| m.contains("content address")), "{e:?}");
    let e = errors(&format!("{}section one 4 bars {{\n  deck A: edn vocals\n}}\narrange one\n", head()));
    assert!(e.iter().any(|m| m.contains("no audio value")), "{e:?}");
    let e = errors(&format!("{}section one 4 bars {{\n  deck A: eden vocals @chorus\n}}\narrange one\n", head()));
    assert!(e.iter().any(|m| m.contains("no cue point")), "{e:?}");
    let e = errors(&format!("{}section one 4 bars {{\n  deck A: eden voice\n}}\narrange one\n", head()));
    assert!(e.iter().any(|m| m.contains("no stem")), "{e:?}");
    let e = errors(&format!("#! beatscript 2\nuse restricted\nlet t = audio \"sha256:{H}\"\nsection one 4 bars {{\n  deck A: t vocals\n}}\narrange one\n"));
    assert!(e.iter().any(|m| m.contains("one file")), "{e:?}");
    let e = errors(&format!("#! beatscript 2\nuse restricted\nlet t = audio \"sha256:{H}\"\ncue t.drop at bar 4\nsection one 4 bars {{\n  deck A: t @drop\n}}\narrange one\n"));
    assert!(e.iter().any(|m| m.contains("no tempo")), "{e:?}");
    let e = errors(&format!("{}section one 4 bars {{\n  every 2 bars: deck A: eden\n}}\narrange one\n", head()));
    assert!(e.iter().any(|m| m.contains("takes `at bar N`")), "{e:?}");
    let e = errors(&format!("{}section one 4 bars {{\n  deck A: eden\n}}\nsection two 4 bars {{\n  deck A: kick x\n}}\narrange one two\n", head()));
    assert!(e.iter().any(|m| m.contains("plays no parts")), "{e:?}");
}

#[test]
fn a_misspelt_part_is_still_a_misspelt_part() {
    // `kcik` is no audio value of the program and `x ~ x ~` is no play's: the line is a part line with a typo, and says so
    let e = errors("#! beatscript 2\ntempo 120\ndeck A: kcik x ~ x ~\n");
    assert!(e.iter().any(|m| m.contains("`kcik` is not something to do")), "{e:?}");
    assert!(!e.iter().any(|m| m.contains("audio value")), "{e:?}");
    // a declared audio value with a word that is no stem after it is still the audio line's error
    let e = errors(&format!("{}section one 4 bars {{\n  deck A: eden x\n}}\narrange one\n", head()));
    assert!(e.iter().any(|m| m.contains("no stem")), "{e:?}");
}

#[test]
fn the_timeline_draws_audio_blocks_not_calls() {
    let c = compiled(&garden());
    let t = &c.timeline;
    let lane = t.lanes.iter().find(|l| l.id == "A.eden").expect("an A.eden lane");
    assert_eq!(lane.kind, "audio");
    let blocks: Vec<_> = t.blocks.iter().filter(|b| b.lane == "A.eden").collect();
    assert_eq!(blocks.len(), 2, "{blocks:#?}");
    assert_eq!((blocks[0].start, blocks[0].bars), (8, 8));
    assert_eq!((blocks[1].start, blocks[1].bars), (16, 8));
    assert!(blocks[0].params.contains(&("cue".to_string(), "verse".to_string())));
    // no chip for the lowered deck calls
    assert!(!t.chips.iter().any(|ch| ch.lane == "ctl.A"), "{:#?}", t.chips);
}

#[test]
fn keylock_stretches_with_the_key_lock() {
    let src = format!("#! beatscript 2\nuse restricted\ntempo 133.47\nlet crank = stems \"sha256:{H2}\" bpm 93.32 key am keylock\nsection one 4 bars {{\n  deck A: crank vocals\n}}\narrange one\n");
    let c = compiled(&src);
    let all: Vec<String> = c.controls.iter().flat_map(|k| match &k.effect {
        Effect::Calls(cs) => cs.iter().map(|x| x.text()).collect::<Vec<_>>(),
        _ => Vec::new(),
    }).collect();
    assert!(all.iter().any(|t| t.starts_with("key ") && t.contains("\"action\":\"lock\"")), "{all:#?}");
    assert!(all.iter().any(|t| t.starts_with("key ") && t.contains("\"action\":\"tempo\"") && t.contains("133.47")), "{all:#?}");
    assert!(!all.iter().any(|t| t.starts_with("deck ") && t.contains("\"action\":\"tempo\"")), "{all:#?}");
    assert!(canonical(&src).unwrap().contains("bpm 93.32 key am keylock"));
}

#[test]
fn a_mid_song_change_of_recording_on_a_deck_is_warned() {
    let src = format!("{}let other = stems \"sha256:{H2}\"\nsection one 4 bars {{\n  deck A: eden\n}}\nsection two 4 bars {{\n  deck A: other drums\n}}\narrange one two\n", head());
    let w: Vec<String> = check(&src).diagnostics.iter().filter(|d| !d.is_error()).map(|d| d.message.clone()).collect();
    assert!(w.iter().any(|m| m.contains("changes from `eden` to `other`")), "{w:?}");
}

#[test]
fn a_voice_that_starts_with_digits_is_one_name_after_a_params_equals() {
    let toks = djlive::lex::lex("deck A: bass c2 ~ inst=808-bass\nlet x = 808 - 8\n").tokens;
    assert!(toks.iter().any(|t| matches!(&t.tok, djlive::lex::Tok::Word(w) if w == "808-bass")), "{toks:?}");
    // elsewhere, arithmetic is arithmetic
    assert!(!toks.iter().any(|t| matches!(&t.tok, djlive::lex::Tok::Word(w) if w.starts_with("808"))) || toks.iter().filter(|t| matches!(&t.tok, djlive::lex::Tok::Num { .. })).count() >= 2);
}
