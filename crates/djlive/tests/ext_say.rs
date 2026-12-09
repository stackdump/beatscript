//! Spoken samples: `sample NAME from say "TEXT" [seed=N] [voice=V]`, placed by `row: clip NAME [pattern] [crop=..] [gain=]
//! [fade=] [route=vocoder[:N]]` (docs/beatscript/ext-say.md). The language's half: parse, canonical form, checks, lowering.

use djlive::compile::{check, Compiled, Effect};
use djlive::print::canonical;

fn prog(samples: &str, body: &str) -> String {
    format!("#! beatscript 2\ntempo 140\nkey am\n{samples}\ndeck A: kick x ~ ~ ~\nsection one 2 bars {{\n{body}\n}}\narrange one\n")
}

fn compiled(src: &str) -> Compiled {
    let c = check(src);
    let errs: Vec<String> = c.diagnostics.iter().filter(|d| d.is_error()).map(|d| d.message.clone()).collect();
    assert!(errs.is_empty(), "{errs:?}\n{src}");
    c.compiled.expect("compiled")
}

fn errors(src: &str) -> Vec<String> {
    check(src).diagnostics.iter().filter(|d| d.is_error()).map(|d| d.message.clone()).collect()
}

fn speech_calls(c: &Compiled) -> (Vec<String>, Vec<String>) {
    let k = c.controls.iter().find(|k| matches!(&k.effect, Effect::Calls(cs) if cs.iter().any(|x| x.noun == "speech"))).expect("a speech control");
    let Effect::Calls(cs) = &k.effect else { unreachable!() };
    (cs.iter().map(|c| c.text()).collect(), k.undo.iter().map(|u| u.text()).collect())
}

#[test]
fn the_canonical_form_writes_every_param_sorted() {
    let c = compiled(&prog("sample hey from say \"hands up!\" voice=lottie", "  row: clip hey"));
    assert!(c.text.contains("sample hey from say \"hands up!\" seed=1 voice=lottie\n"), "{}", c.text);
    let c2 = compiled(&prog("sample hey from say \"hands up!\" seed=1 voice=lottie", "  row: clip hey"));
    assert_eq!(c.cid, c2.cid, "the defaults written or not: one program");
    let c3 = compiled(&prog("sample hey from say \"hands up!\" voice=lottie seed=2", "  row: clip hey"));
    assert_ne!(c.cid, c3.cid);
    assert_eq!(c.speech.len(), 1);
    assert_eq!((c.speech[0].voice.name, c.speech[0].seed, c.speech[0].text.as_str()), ("lottie", 1, "hands up!"));
    // the canonical text reads back as itself
    assert_eq!(canonical(&djlive::parse::parse(&c.text).program), c.text);
}

#[test]
fn say_is_no_reserved_word() {
    // a sample, a let and a deck part may still be called `say`
    let c = compiled(&prog("sample say from say \"hey\"", "  row: clip say"));
    assert_eq!(c.speech[0].name, "say");
}

#[test]
fn a_spoken_sample_is_no_asset() {
    let c = compiled(&prog("sample hey from say \"hey\"", "  row: clip hey"));
    assert!(!c.rights.uses_assets(), "a render or the page does not refuse it as a file");
    assert!(!c.rights.restricted());
}

#[test]
fn a_dry_clip_lowers_to_speech_play_and_stops_with_its_section() {
    let c = compiled(&prog("sample hey from say \"hands up\" voice=easton", "  row: clip hey gain=0.8 fade=10ms"));
    let (calls, undo) = speech_calls(&c);
    assert_eq!(calls, vec!["speech {\"action\":\"play\",\"fade\":\"10ms\",\"gain\":0.8,\"sample\":\"hey\",\"seed\":1,\"text\":\"hands up\",\"voice\":\"easton\"}".to_string()]);
    assert_eq!(undo, vec!["speech {\"action\":\"stop\",\"sample\":\"hey\"}".to_string()]);
}

#[test]
fn a_pattern_gives_the_hits_of_each_bar_of_its_cycle() {
    let c = compiled(&prog("sample hey from say \"hey\"", "  row: clip hey <[x ~ ~ ~ x ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~] [~ ~ ~ ~ ~ ~ ~ ~ x ~ x x ~ ~ ~ ~]> crop=0..1"));
    let (calls, _) = speech_calls(&c);
    assert!(calls[0].contains("\"crop\":[0,1]"), "{calls:?}");
    assert!(calls[0].contains("\"bars\":[[0,0.25],[0.5,0.625,0.6875]]"), "{calls:?}");
}

#[test]
fn route_vocoder_makes_the_speech_strip_the_modulator_and_lets_it_go() {
    let c = compiled(&prog("sample hey from say \"hey\"", "  do vocoder set carrier=A insert=true on=true\n  row: clip hey route=vocoder"));
    let (calls, undo) = speech_calls(&c);
    assert_eq!(calls[0], "vocoder {\"action\":\"set\",\"instance\":0,\"modulator\":\"input:speech-vox\",\"on\":true}");
    assert!(calls[1].starts_with("speech {\"action\":\"play\"") && calls[1].contains("\"route\":0"), "{calls:?}");
    assert!(undo.iter().any(|u| u.starts_with("speech {\"action\":\"stop\"")), "{undo:?}");
    assert!(undo.iter().any(|u| u.starts_with("vocoder")), "the vocoder is let go: {undo:?}");
}

#[test]
fn the_checks() {
    let bad_voice = errors(&prog("sample hey from say \"hey\" voice=eastn", "  row: clip hey"));
    assert!(bad_voice.iter().any(|e| e.contains("`eastn` is not a voice")), "{bad_voice:?}");
    let bad_seed = errors(&prog("sample hey from say \"hey\" seed=1.5", "  row: clip hey"));
    assert!(bad_seed.iter().any(|e| e.contains("a seed is a whole number")), "{bad_seed:?}");
    let bad_param = errors(&prog("sample hey from say \"hey\" speed=2", "  row: clip hey"));
    assert!(bad_param.iter().any(|e| e.contains("`speed` is not a param")), "{bad_param:?}");
    let empty = errors(&prog("sample hey from say \"  !! \"", "  row: clip hey"));
    assert!(empty.iter().any(|e| e.contains("needs words")), "{empty:?}");
    let long = errors(&prog(&format!("sample hey from say \"{}\"", "la ".repeat(80)), "  row: clip hey"));
    assert!(long.iter().any(|e| e.contains("at most 200 characters")), "{long:?}");
    let twice = errors(&prog("sample hey from say \"hey\"\nsample hey from say \"ho\"", "  row: clip hey"));
    assert!(twice.iter().any(|e| e.contains("a sample of this program already")), "{twice:?}");
    let no_hits = errors(&prog("sample hey from say \"hey\"", "  row: clip hey ~ ~ ~ ~"));
    assert!(no_hits.iter().any(|e| e.contains("no hits")), "{no_hits:?}");
    let undeclared = errors(&prog("sample hey from say \"hey\"", "  row: clip ho"));
    assert!(undeclared.iter().any(|e| e.contains("`ho` is no `sample`")), "{undeclared:?}");
}

#[test]
fn a_file_sample_takes_no_pattern() {
    let src = "#! beatscript 2\nuse restricted\ntempo 124\nsample vox from \"sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\" license restricted-private\ndeck A: kick x ~ ~ ~\nsection one 2 bars {\n  row: clip vox x ~ ~ ~\n}\narrange one\n";
    let e = errors(src);
    assert!(e.iter().any(|m| m.contains("a step pattern places a spoken sample")), "{e:?}");
}

#[test]
fn a_program_without_say_has_no_speech() {
    let c = compiled("#! beatscript 2\ntempo 140\ndeck A: kick x ~ ~ ~\n");
    assert!(c.speech.is_empty());
}
