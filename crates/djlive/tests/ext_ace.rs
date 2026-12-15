//! Generated samples: `sample NAME from ace [MODE SOURCE] ["PROMPT"] {param} [else NAME]`, placed by `row: clip NAME [pattern]
//! [crop=..] [gain=] [fade=] [route=vocoder[:N]]` (docs/beatscript/ext-ace.md). The language's half: parse, canonical form,
//! checks, desktop-only, rights, lowering. No model is called anywhere here.

use djlive::compile::{check, check_with, Compiled, Effect};
use djlive::env::{Env, NounSpec, Registry};
use djlive::print::canonical;

/// The desktop booth's registry, as far as the language asks it.
struct Booth;
impl Registry for Booth {
    fn noun(&self, _name: &str) -> Option<NounSpec> {
        None
    }
    fn noun_names(&self) -> Vec<String> {
        Vec::new()
    }
    fn desktop_booth(&self) -> bool {
        true
    }
}

fn prog(samples: &str, body: &str) -> String {
    format!("#! beatscript 2\nuse restricted\ntempo 140\nkey em\n{samples}\ndeck A: kick x ~ ~ ~\nsection one 8 bars {{\n{body}\n}}\nsection two 8 bars {{\n  deck A: kick x x x x\n}}\narrange one two\n")
}

fn booth(src: &str) -> djlive::compile::Check {
    check_with(src, &Env { registry: Some(&Booth), ..Env::none() })
}

fn compiled(src: &str) -> Compiled {
    let c = booth(src);
    let errs: Vec<String> = c.diagnostics.iter().filter(|d| d.is_error()).map(|d| d.message.clone()).collect();
    assert!(errs.is_empty(), "{errs:?}\n{src}");
    c.compiled.expect("compiled")
}

fn errors(src: &str) -> Vec<String> {
    booth(src).diagnostics.iter().filter(|d| d.is_error()).map(|d| d.message.clone()).collect()
}

fn ace_call(c: &Compiled) -> (String, Vec<String>) {
    let k = c.controls.iter().find(|k| matches!(&k.effect, Effect::Calls(cs) if cs.iter().any(|x| x.noun == "ace"))).expect("an ace control");
    let Effect::Calls(cs) = &k.effect else { unreachable!() };
    (cs.iter().find(|x| x.noun == "ace").unwrap().text(), k.undo.iter().map(|u| u.text()).collect())
}

const HOOK: &str = "sample hook from ace \"happy rave, male singalong\" lyrics=\"hands up / all night\" bars=8 seed=11";

#[test]
fn the_canonical_form_sorts_params_writes_seed_and_drops_defaults() {
    let c = compiled(&prog(HOOK, "  row: clip hook"));
    assert!(c.text.contains("sample hook from ace \"happy rave, male singalong\" bars=8 lyrics=\"hands up / all night\" seed=11\n"), "{}", c.text);
    let c2 = compiled(&prog("sample hook from ace \"happy rave, male singalong\" seed=11 takes=1 take=0 swap=bar bars=8 lyrics=\"  hands up/all night \"", "  row: clip hook"));
    assert_eq!(c.cid, c2.cid, "the defaults written or not, the lyrics spaced or not: one program");
    let c3 = compiled(&prog("sample hook from ace \"happy rave\"", "  row: clip hook"));
    assert!(c3.text.contains("sample hook from ace \"happy rave\" seed=1\n"), "{}", c3.text);
    // the canonical text reads back as itself
    assert_eq!(canonical(&djlive::parse::parse(&c.text).program), c.text);
    assert_eq!(c.ace.len(), 1);
    let a = &c.ace[0];
    assert_eq!((a.mode, a.key.as_str(), a.bpm, a.bars, a.seed, a.lyrics.as_deref()), ("make", "E minor", 140.0, Some(8), 11, Some("hands up\nall night")));
    assert!((a.seconds.unwrap() - 8.0 * 4.0 * 60.0 / 140.0).abs() < 1e-9);
}

#[test]
fn the_request_is_what_makes_the_audio_and_nothing_else() {
    let a = compiled(&prog(HOOK, "  row: clip hook")).ace[0].clone();
    // another name, another place, another take or fallback: the same request
    let b = compiled(&prog(&HOOK.replace("sample hook", "sample h2") .replace("seed=11", "seed=11 takes=2 take=1"), "  row: clip h2 gain=0.5")).ace[0].clone();
    assert_ne!(a.request, b.request, "takes is part of what is made");
    let b = compiled(&prog(&HOOK.replace("sample hook", "sample h2"), "  at bar 4: row: clip h2 gain=0.5")).ace[0].clone();
    assert_eq!(a.request, b.request, "the name and the placement are not");
    for (from, to) in [("seed=11", "seed=12"), ("bars=8", "bars=4"), ("all night", "all day"), ("happy", "sad")] {
        let c = compiled(&prog(&HOOK.replace(from, to), "  row: clip hook")).ace[0].clone();
        assert_ne!(a.request, c.request, "{from} -> {to}");
    }
    // the program's key and tempo are part of it (the clip follows the program)
    let c = compiled(&prog(HOOK, "  row: clip hook").replace("tempo 140", "tempo 128")).ace[0].clone();
    assert_ne!(a.request, c.request);
    let c = compiled(&prog(&HOOK.replace("seed=11", "seed=11 key=em"), "  row: clip hook")).ace[0].clone();
    assert_eq!(a.key, c.key);
}

#[test]
fn ace_and_its_modes_are_no_reserved_words() {
    let c = compiled(&prog("sample ace from ace \"x\"\nsample remix from ace remix ace \"y\"", "  row: clip remix"));
    assert_eq!(c.ace.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["ace", "remix"]);
    // a file sample called `ace` still reads as a file
    let src = "#! beatscript 2\nuse restricted\nsample ace from \"sha256:0000000000000000000000000000000000000000000000000000000000000000\" license restricted-private else bright-pluck\ndeck A: kick x ~ ~ ~\n";
    assert!(check(src).compiled.is_some(), "{:?}", check(src).diagnostics);
}

#[test]
fn every_mode_parses_checks_and_prints_back() {
    let cases = [
        "sample v2 from ace remix hook \"darker, half-time\" strength=0.6",
        "sample fix from ace repaint hook \"a bigger drop\" range=4..8",
        "sample alt from ace retake hook seed=2",
        "sample new from ace rewrite hook lyrics=\"new words / same tune\"",
        "sample bass2 from ace lego hook \"rolling acid bass\" stem=bass",
        "sample full from ace complete hook \"festival trance\" stem=vocals",
        "sample voc from ace extract hook stem=vocals",
        "sample sec from ace remix section two \"as a breakdown\"",
        "sample live from ace remix deck A \"the same, but trance\"",
    ];
    for case in cases {
        let src = prog(&format!("{HOOK}\n{case}"), "  row: clip hook");
        let c = compiled(&src);
        let line = c.text.lines().find(|l| l.starts_with(&case[..case.find(" from").unwrap()])).unwrap().to_string();
        assert_eq!(canonical(&djlive::parse::parse(&c.text).program), c.text, "{case}");
        let again = compiled(&prog(&format!("{HOOK}\n{line}"), "  row: clip hook"));
        assert_eq!(again.cid, c.cid, "{case}: its canonical line is the same program");
    }
    let c = compiled(&prog(&format!("{HOOK}\n{}", cases[0]), "  row: clip v2"));
    assert_eq!((c.ace[1].mode, c.ace[1].strength, c.ace[1].bars), ("remix", Some(0.6), None));
    let c = compiled(&prog(&format!("{HOOK}\nsample v2 from ace remix hook \"x\""), "  row: clip v2"));
    assert_eq!(c.ace[1].strength, Some(0.5), "a remix keeps half by default");
}

#[test]
fn what_each_mode_needs_and_refuses() {
    let e = |s: &str| errors(&prog(&format!("{HOOK}\n{s}"), "  row: clip hook"));
    assert!(e("sample cut from ace repaint hook \"y\"").iter().any(|m| m.contains("needs `range=`")));
    assert!(e("sample cut from ace lego hook \"y\"").iter().any(|m| m.contains("needs `stem=`")));
    assert!(e("sample cut from ace extract hook \"y\" stem=bass").iter().any(|m| m.contains("takes no prompt")));
    assert!(e("sample cut from ace rewrite hook").iter().any(|m| m.contains("needs `lyrics=`")));
    assert!(e("sample cut from ace remix hook").iter().any(|m| m.contains("needs a prompt")));
    assert!(e("sample cut from ace remix hook \"y\" bars=4").iter().any(|m| m.contains("takes no `bars=`")));
    assert!(e("sample cut from ace \"y\" range=1..2").iter().any(|m| m.contains("takes no `range=`")));
    assert!(e("sample cut from ace \"y\" stem=voxx").iter().any(|m| m.contains("not a stem")));
    assert!(e("sample cut from ace remix nope \"y\"").iter().any(|m| m.contains("no sample declared above")));
    assert!(e("sample cut from ace remix section nope \"y\"").iter().any(|m| m.contains("no section")));
    assert!(e("sample cut from ace remix deck C \"y\"").iter().any(|m| m.contains("deck A or B")));
    assert!(e("sample cut from ace \"y\" takes=9").iter().any(|m| m.contains("`takes=` is 1 to 4")));
    assert!(e("sample cut from ace \"y\" takes=2 take=2").iter().any(|m| m.contains("takes count from 0")));
    assert!(e("sample cut from ace \"y\" cap=2").iter().any(|m| m.contains("caps `every=`")));
    assert!(e("sample cut from ace \"y\" bars=33").iter().any(|m| m.contains("1 to 32")));
    assert!(e("sample cut from ace \"y\" key=h").iter().any(|m| m.contains("not a key")));
    assert!(e("sample cut from ace \"y\" swap=beat").iter().any(|m| m.contains("`bar` or `phrase`")));
    assert!(e("sample cut from ace \"y\" pin=\"sha256:abc\"").iter().any(|m| m.contains("64 lower-case hex")));
    assert!(e("sample cut from ace \"y\" every=8 pin=\"sha256:0000000000000000000000000000000000000000000000000000000000000000\"").iter().any(|m| m.contains("not made again")));
    assert!(e("sample cut from ace \"y\" voice=easton").iter().any(|m| m.contains("none (instrumental), male, female or duet")));
    assert!(e("sample cut from ace \"y\" singer=easton").iter().any(|m| m.contains("not a param of a generated sample")));
    assert!(e("sample cut from ace \"y\" else nobody").iter().any(|m| m.contains("no sample of this program")));
    assert!(e("sample hook from ace \"again\"").iter().any(|m| m.contains("already")));
    assert!(e("sample cut from ace \"\"").iter().any(|m| m.contains("needs words")));
    assert!(e(&format!("sample cut from ace \"{}\"", "a".repeat(401))).iter().any(|m| m.contains("at most 400")));
    // a source is declared above: no cycles
    assert!(errors(&prog("sample one2 from ace remix two2 \"x\"\nsample two2 from ace \"y\"", "  row: clip one2")).iter().any(|m| m.contains("declared above")));
    // 32 bars at 50 BPM is 154 s: fine; at 30 BPM it is 256 s: too long
    assert!(errors(&prog("sample cut from ace \"y\" bars=32", "  row: clip cut").replace("tempo 140", "tempo 30")).iter().any(|m| m.contains("at most 240 s")));
}

/// The canonical form drops the defaults (`take=0 takes=1 cap=4 swap=bar`), but never where dropping one hides an error: fmt
/// of a program that does not check gives one that still does not.
#[test]
fn fmt_never_makes_an_ace_error_go_away() {
    for bad in ["sample cut from ace \"y\" cap=4", "sample cut from ace \"y\" takes=1 takes=2", "sample cut from ace \"y\" swap=bar swap=phrase", "sample cut from ace \"y\" take=0 take=0"] {
        let src = prog(&format!("{HOOK}\n{bad}"), "  row: clip hook");
        assert!(!errors(&src).is_empty(), "{bad} does not check");
        let text = djlive::format::format(&src, &Env::none()).expect("it reads");
        assert!(!errors(&text).is_empty(), "fmt made `{bad}` check:\n{text}");
    }
    // where the default cannot hide one, it is still dropped
    let c = compiled(&prog(&format!("{HOOK} every=16 cap=4"), "  row: clip hook"));
    assert!(c.text.contains("every=16 lyrics="), "{}", c.text);
}

#[test]
fn generated_audio_is_private() {
    let src = prog(HOOK, "  row: clip hook").replace("use restricted\n", "");
    let errs = errors(&src);
    assert!(errs.iter().any(|m| m.contains("generated audio: the program must declare `use restricted`")), "{errs:?}");
    let c = compiled(&prog(HOOK, "  row: clip hook"));
    assert!(c.rights.restricted(), "never shared or made public");
    assert!(c.rights.why.iter().any(|w| w.contains("generated audio")), "{:?}", c.rights.why);
    assert!(c.booth, "needs: booth");
}

#[test]
fn every_host_but_the_desktop_booth_says_it_needs_the_booth_at_the_line() {
    let src = prog(HOOK, "  row: clip hook");
    let c = check(&src);
    assert!(c.compiled.is_some(), "it checks everywhere: {:?}", c.diagnostics);
    let warns: Vec<_> = c.diagnostics.iter().filter(|d| d.message.contains("`ace` needs the desktop booth")).collect();
    assert_eq!(warns.len(), 2, "the declaration and the placement: {:?}", c.diagnostics);
    let (line, col) = djlive::diag::line_col(&src, warns[0].span.start);
    assert_eq!((line, col), (5, 1), "the sample line");
    let (line, _) = djlive::diag::line_col(&src, warns[1].span.start);
    assert_eq!(line, 8, "the row: clip line");
    // the booth: no such warning
    assert!(!booth(&src).diagnostics.iter().any(|d| d.message.contains("needs the desktop booth")));
}

#[test]
fn a_clip_lowers_to_ace_play_and_stops_with_its_section() {
    let c = compiled(&prog(&format!("{HOOK} takes=3 take=2 every=16 cap=2 swap=phrase ask=4"), "  row: clip hook gain=0.8 fade=10ms crop=0..16"));
    let (call, undo) = ace_call(&c);
    let a = &c.ace[0];
    assert_eq!(call, format!("ace {{\"action\":\"play\",\"crop\":[0,16],\"fade\":\"10ms\",\"gain\":0.8,\"request\":\"{}\",\"sample\":\"hook\",\"swap\":\"phrase\",\"take\":2}}", a.request));
    assert_eq!(undo, vec!["ace {\"action\":\"stop\",\"sample\":\"hook\"}".to_string()]);
    assert_eq!((a.every, a.cap, a.ask, a.takes), (Some(16), 2, Some(4), 3));
    // every with no cap: the default cap
    let c = compiled(&prog(&format!("{HOOK} every=16"), "  row: clip hook"));
    assert_eq!(c.ace[0].cap, 4);
}

#[test]
fn a_pinned_clip_carries_its_pin_and_else() {
    let pin = "sha256:".to_string() + &"ab".repeat(32);
    let c = compiled(&prog(&format!("sample old from ace \"old\"\n{HOOK} pin=\"{pin}\" else old"), "  row: clip hook x ~ ~ ~ route=vocoder"));
    let (call, _) = ace_call(&c);
    assert!(call.contains(&format!("\"pin\":\"{pin}\"")), "{call}");
    assert!(call.contains("\"else\":\"old\""), "{call}");
    assert!(call.contains("\"route\":0"), "{call}");
    assert!(call.contains("\"bars\":[[0]]"), "{call}");
    assert!(c.text.contains(&format!("pin=\"{pin}\" seed=11 else old\n")), "{}", c.text);
}

#[test]
fn an_else_that_is_a_file_carries_its_content_address() {
    let file = "sha256:".to_string() + &"cd".repeat(32);
    let c = compiled(&prog(&format!("sample old from \"{file}\" license restricted-private else bright-pluck\n{HOOK} else old"), "  row: clip hook"));
    let (call, _) = ace_call(&c);
    assert!(call.contains(&format!("\"else_asset\":\"{file}\"")), "{call}");
}

#[test]
fn programs_without_ace_keep_their_text_and_cid() {
    // the examples in the repo: none has an ace, and their CIDs are pinned elsewhere; here: a program's text is unchanged
    let src = "#! beatscript 2\ntempo 140\ndeck A: kick x ~ ~ ~\n";
    let c = check(src).compiled.unwrap();
    assert!(c.ace.is_empty());
    assert_eq!(c.text, canonical(&djlive::parse::parse(src).program));
}

/// A seeded fuzz: random declarations from the words the feature uses never panic the checker, and every one that checks prints
/// a canonical text that reads back as itself (with the same CID and the same requests).
#[test]
fn random_declarations_never_panic_and_their_canonical_text_is_a_fixed_point() {
    let words = [
        "ace", "remix", "repaint", "retake", "rewrite", "lego", "complete", "extract", "section", "two", "deck", "A", "C", "hook", "\"a prompt\"", "\"\"",
        "lyrics=\"la / la\"", "pin=\"sha256:00\"", "key=em", "key=zz", "bars=4", "bars=0", "seed=3", "takes=2", "take=1", "strength=0.3", "strength=2",
        "range=1..3", "range=3..1", "stem=bass", "stem=vocals", "every=8", "cap=2", "ask=4", "swap=phrase", "else", "hook", "=", "..", "\"",
        "program", "z4EBG9j37QBGtpgBbGG2nLFDQ3nvwq1FdePDEjcZDiSLtHVbRVy", "gen@7", "acid", "seed=42", "key=am", "crop=0..64", "crop=9..2",
        "steps=8", "steps=0", "shift=1.0", "shift=12", "voice=none", "voice=male", "voice=x", "gate=key", "gate=key+tempo", "gate=tempo+key",
        "gate=bpm", "+", "tempo",
    ];
    let mut state: u64 = 0x5eed_ace;
    let mut next = |n: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % n as u64) as usize
    };
    let mut ok = 0;
    for _ in 0..6000 {
        let len = 1 + next(7);
        let tail: Vec<&str> = (0..len).map(|_| words[next(words.len())]).collect();
        let decl = format!("sample fz from ace {}", tail.join(" "));
        let src = prog(&format!("{HOOK}\n{decl}"), "  row: clip hook");
        let c = booth(&src);
        if let Some(c) = c.compiled {
            ok += 1;
            let again = compiled(&c.text);
            assert_eq!(again.text, c.text, "{decl}");
            assert_eq!(again.cid, c.cid, "{decl}");
            assert_eq!(again.ace.iter().map(|a| &a.request).collect::<Vec<_>>(), c.ace.iter().map(|a| &a.request).collect::<Vec<_>>(), "{decl}");
        }
    }
    assert!(ok > 10, "the fuzz reaches programs that check: {ok}");
}

#[test]
fn ace_declarations_are_sentences_of_the_grammar() {
    let g = djlive::grammar::grammar();
    for line in [HOOK, "sample v2 from ace remix hook \"darker\" strength=0.6 else hook", "sample fix from ace repaint hook \"y\" range=4..8", "sample voc from ace extract hook stem=vocals", "sample sec from ace remix section two \"z\"", "sample live from ace remix deck A \"z\" pin=\"sha256:00\""] {
        let src = prog(&format!("{HOOK}\n{line}").replace(&format!("{HOOK}\n{HOOK}"), HOOK), "  row: clip hook");
        assert!(djlive::parse::parse(&src).ok(), "{line}");
        if let Err(m) = djlive::grammar::recognize::recognize(&g, &src) {
            panic!("{line}: {m}");
        }
    }
}

// ---------------------------------------------------------------- the full call: program and generator sources, crop, steps,
// shift, voice and the gate (ext-ace.md "The full call")

const ROOT: &str = "z4EBG9j37QBGtpgBbGG2nLFDQ3nvwq1FdePDEjcZDiSLtHVbRVy";

fn dark() -> String {
    format!("#! beatscript 2\nuse restricted\ntempo 140\nkey am\nsample dark from ace remix program {ROOT} \"dark acid techno, minor key, 303 acid lines, four-to-the-floor, driving, hypnotic, 140 bpm, A minor\" crop=0..420 strength=0.5 seed=2088584737 steps=8 shift=1.0 voice=none takes=1 gate=key+tempo\nsection cover 105 bars {{\n  row: clip dark\n}}\narrange cover\n")
}

#[test]
fn the_dark_cover_is_one_line_of_beatscript() {
    let c = compiled(&dark());
    assert!(c.text.contains(&format!("sample dark from ace remix program {ROOT} \"dark acid techno, minor key, 303 acid lines, four-to-the-floor, driving, hypnotic, 140 bpm, A minor\" crop=0..420 gate=key+tempo seed=2088584737 shift=1 steps=8 strength=0.5 voice=none\n")), "{}", c.text);
    assert_eq!(canonical(&djlive::parse::parse(&c.text).program), c.text, "a fixed point");
    let a = &c.ace[0];
    assert_eq!((a.mode, a.key.as_str(), a.crop, a.steps, a.shift, a.voice, a.gate, a.takes), ("remix", "A minor", Some((0, 420)), Some(8), Some(1.0), Some("none"), Some("key+tempo"), 1));
    assert_eq!(a.source, Some(djlive::ace::Source::Program(ROOT.to_string())));
    assert!((a.seconds.unwrap() - 180.0).abs() < 1e-9, "420 beats at 140 BPM is 180 s");
    let doc = a.request_doc().canonical_js();
    assert_eq!(doc, format!("{{\"bpm\":140,\"crop\":[0,420],\"format\":\"beatscript-ace/1\",\"key\":\"A minor\",\"mode\":\"remix\",\"prompt\":\"dark acid techno, minor key, 303 acid lines, four-to-the-floor, driving, hypnotic, 140 bpm, A minor\",\"seed\":2088584737,\"shift\":1,\"source\":{{\"program\":\"{ROOT}\"}},\"steps\":8,\"strength\":0.5,\"takes\":1,\"voice\":\"none\"}}"));
    assert!(!doc.contains("gate"), "the gate chooses among takes; it makes no audio");
}

#[test]
fn a_clip_without_the_new_params_asks_for_what_it_always_asked() {
    // nothing new in the request of a clip that says none of crop, steps, shift, voice: its request (and its cache) holds
    let a = compiled(&prog(HOOK, "  row: clip hook")).ace[0].clone();
    assert_eq!(a.request_doc().canonical_js(), "{\"bars\":8,\"bpm\":140,\"format\":\"beatscript-ace/1\",\"key\":\"E minor\",\"lyrics\":\"hands up\\nall night\",\"mode\":\"make\",\"prompt\":\"happy rave, male singalong\",\"seed\":11,\"takes\":1}");
    assert_eq!((a.crop, a.steps, a.shift, a.voice, a.gate), (None, None, None, None, None));
}

#[test]
fn the_gate_is_in_the_text_and_not_in_the_request() {
    let base = compiled(&dark());
    let swapped = compiled(&dark().replace("gate=key+tempo", "gate=tempo+key"));
    assert_eq!(base.cid, swapped.cid, "one gate, two spellings");
    assert!(swapped.text.contains("gate=key+tempo"), "{}", swapped.text);
    let none = compiled(&dark().replace(" gate=key+tempo", ""));
    assert_ne!(base.cid, none.cid, "the gate is in the CID");
    assert_eq!(base.ace[0].request, none.ace[0].request, "and not in the request");
    let tempo = compiled(&dark().replace("gate=key+tempo", "gate=tempo"));
    assert_eq!(tempo.ace[0].gate, Some("tempo"));
    for (from, to) in [("crop=0..420", "crop=0..400"), ("steps=8", "steps=20"), ("shift=1.0", "shift=3"), ("voice=none", "voice=male"), (ROOT, "z4EBG9jBs5HHJ3yncaUfFjg275gBkWkK8nAAwAARKhEJ5Webses")] {
        let c = compiled(&dark().replace(from, to));
        assert_ne!(c.ace[0].request, base.ace[0].request, "{from} -> {to} makes other audio");
    }
}

#[test]
fn a_generated_track_is_a_source() {
    let src = prog(&format!("{HOOK}\nsample bed from ace remix gen@7 acid seed=42 \"darker, minor key\" crop=0..256 steps=8 voice=none takes=1 gate=key+tempo"), "  row: clip bed");
    let c = compiled(&src);
    assert!(c.text.contains("sample bed from ace remix gen@7 acid seed=42 \"darker, minor key\" crop=0..256 gate=key+tempo seed=1 steps=8 voice=none\n"), "{}", c.text);
    assert_eq!(canonical(&djlive::parse::parse(&c.text).program), c.text);
    let a = &c.ace[1];
    assert_eq!(a.source, Some(djlive::ace::Source::Gen("gen@7 acid seed=42".into())));
    assert!(a.request_doc().canonical_js().contains("\"source\":{\"gen\":\"gen@7 acid seed=42\"}"));
    // its seed and its generator version are what it is: another seed or version is another request
    for (from, to) in [("seed=42", "seed=43"), ("gen@7", "gen@6"), ("acid", "techno")] {
        let o = compiled(&src.replace(from, to)).ace[1].clone();
        assert_ne!(o.request, a.request, "{from} -> {to}");
    }
    // the call's own key is the clip's key; the clip's `key=` is refused (the track is in the call's key)
    let k = compiled(&src.replace("seed=42 \"darker", "seed=42 key=am \"darker"));
    assert_eq!(k.ace[1].key, "A minor");
    assert!(k.text.contains("gen@7 acid seed=42 key=am \"darker"), "{}", k.text);
    assert!(errors(&src.replace("takes=1 gate", "key=am takes=1 gate")).iter().any(|m| m.contains("in the call's key")));
    // a prompt-less mode: its own `seed=` ends the call
    let r = compiled(&prog(&format!("{HOOK}\nsample alt from ace retake gen@7 acid seed=42 seed=3"), "  row: clip alt"));
    assert_eq!((r.ace[1].seed, r.ace[1].source.clone()), (3, Some(djlive::ace::Source::Gen("gen@7 acid seed=42".into()))));
    assert_eq!(canonical(&djlive::parse::parse(&r.text).program), r.text);
    // the whole track: no section or part of it
    assert!(errors(&src.replace("seed=42 \"darker", "seed=42 section=drop \"darker")).iter().any(|m| m.contains("whole generated track")));
}

#[test]
fn the_new_params_say_what_they_take() {
    let e = |s: &str| errors(&prog(&format!("{HOOK}\n{s}"), "  row: clip hook"));
    assert!(e("sample cut from ace \"y\" crop=0..8").iter().any(|m| m.contains("`ace make` takes no `crop=`")));
    assert!(e("sample cut from ace remix hook \"y\" crop=8..4").iter().any(|m| m.contains("the end after the start")));
    assert!(e("sample cut from ace remix hook \"y\" crop=0..1000").iter().any(|m| m.contains("at most 240 s")), "1000 beats at 140 is 428 s");
    assert!(e("sample cut from ace \"y\" steps=0").iter().any(|m| m.contains("1 to 100")));
    assert!(e("sample cut from ace \"y\" steps=101").iter().any(|m| m.contains("1 to 100")));
    assert!(e("sample cut from ace \"y\" shift=11").iter().any(|m| m.contains("0 to 10")));
    assert!(e("sample cut from ace \"y\" voice=choir").iter().any(|m| m.contains("none (instrumental), male, female or duet")));
    assert!(e("sample cut from ace \"y\" voice=none lyrics=\"la\"").iter().any(|m| m.contains("sings no lyrics")));
    assert!(e("sample voc from ace extract hook stem=vocals voice=male").iter().any(|m| m.contains("takes no `voice=`")));
    assert!(e("sample cut from ace \"y\" gate=bpm").iter().any(|m| m.contains("key, its tempo or both")));
    assert!(e("sample cut from ace \"y\" gate=key+bpm").iter().any(|m| m.contains("key, its tempo or both")));
    assert!(e("sample cut from ace remix program zzz \"y\"").iter().any(|m| m.contains("named by its CID")));
    // what checks
    for ok in ["sample cut from ace \"y\" steps=50 shift=3.5 voice=female gate=tempo", "sample cut from ace remix hook \"y\" crop=16..80 voice=duet", "sample cut from ace repaint hook \"y\" range=1..2 crop=0..64 steps=12"] {
        assert!(e(ok).is_empty(), "{ok}: {:?}", e(ok));
    }
}

#[test]
fn the_new_sources_need_the_desktop_booth_everywhere_else() {
    let src = dark();
    let c = check(&src);
    assert!(c.compiled.is_some(), "it checks everywhere: {:?}", c.diagnostics);
    let warns: Vec<_> = c.diagnostics.iter().filter(|d| d.message.contains("`ace` needs the desktop booth")).collect();
    assert_eq!(warns.len(), 2, "the declaration and the placement: {:?}", c.diagnostics);
    assert!(!c.diagnostics.iter().any(|d| d.is_error()));
    let gen = prog("sample bed from ace remix gen@7 acid seed=42 \"x\" crop=0..64 voice=none", "  row: clip bed");
    let c = check(&gen);
    assert!(c.compiled.is_some(), "{:?}", c.diagnostics);
    assert_eq!(c.diagnostics.iter().filter(|d| d.message.contains("`ace` needs the desktop booth")).count(), 2, "{:?}", c.diagnostics);
    // fmt keeps the new forms as they are
    let text = djlive::format::format(&src, &Env::none()).expect("it reads");
    assert!(text.contains(&format!("remix program {ROOT} ")), "{text}");
    let text = djlive::format::format(&gen, &Env::none()).expect("it reads");
    assert!(text.contains("remix gen@7 acid seed=42 \"x\""), "{text}");
}

#[test]
fn the_full_call_is_a_sentence_of_the_grammar() {
    let g = djlive::grammar::grammar();
    for src in [dark(), prog(&format!("{HOOK}\nsample bed from ace remix gen@7 acid seed=42 \"darker\" crop=0..256 gate=key+tempo voice=none"), "  row: clip hook"), prog(&format!("{HOOK}\nsample alt from ace retake gen@7 acid seed=42 seed=3 steps=8 shift=1.5"), "  row: clip hook")] {
        assert!(djlive::parse::parse(&src).ok(), "{src}");
        if let Err(m) = djlive::grammar::recognize::recognize(&g, &src) {
            panic!("{m}\n{src}");
        }
    }
}
