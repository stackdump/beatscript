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
    assert!(e("sample cut from ace \"y\" voice=easton").iter().any(|m| m.contains("not a param of a generated sample")));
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
    ];
    let mut state: u64 = 0x5eed_ace;
    let mut next = |n: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % n as u64) as usize
    };
    let mut ok = 0;
    for _ in 0..3000 {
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
