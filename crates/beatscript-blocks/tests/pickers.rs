//! The pickers (docs/blocks.md, "Pickers"): every fixed set of words a field takes comes from the grammar or the host
//! catalogue, never from a list written here, and a word added to `grammar.ebnf` shows up as an option by itself.

mod common;

use beatscript_blocks::catalogue;
use beatscript_blocks::generated::ALTERNATIONS;
use beatscript_blocks::*;
use djlive::grammar::ebnf::{self, Node};
use std::collections::BTreeSet;
use std::sync::Mutex;

/// The tests that set the host's catalogue (a process-wide store) take turns.
static HOST: Mutex<()> = Mutex::new(());

/// Every alternation of the grammar, read here from the grammar's own text, independently of src/codegen.rs: the words of
/// each `a | b | c` that has at least two literal words (an alternative that is a word, or starts with one).
fn grammar_alternations() -> Vec<(String, BTreeSet<String>)> {
    fn words(n: &Node, out: &mut BTreeSet<String>) {
        match n {
            Node::Term(w) => {
                out.insert(w.clone());
            }
            Node::Choice(v) => v.iter().for_each(|a| words(a, out)),
            Node::Seq(items) => {
                if let Some(Node::Term(w)) = items.first() {
                    out.insert(w.clone());
                }
            }
            _ => {}
        }
    }
    fn walk(n: &Node, rule: &str, out: &mut Vec<(String, BTreeSet<String>)>) {
        match n {
            Node::Choice(v) => {
                let mut w = BTreeSet::new();
                words(n, &mut w);
                if w.len() >= 2 {
                    out.push((rule.to_string(), w));
                }
                v.iter().for_each(|a| walk(a, rule, out));
            }
            Node::Seq(v) => v.iter().for_each(|a| walk(a, rule, out)),
            Node::Opt(a) | Node::Rep(a) => walk(a, rule, out),
            _ => {}
        }
    }
    let g = ebnf::read(djlive::grammar::SOURCE).expect("the grammar reads");
    let mut out = Vec::new();
    for r in &g.rules {
        walk(&r.node, &r.name, &mut out);
    }
    out
}

#[test]
fn every_alternation_with_literal_words_produces_a_picker() {
    let alts = grammar_alternations();
    assert!(alts.len() >= 40, "the grammar has many alternations of words: {}", alts.len());
    let pickers = catalogue::pickers();
    for (rule, words) in &alts {
        let hit = pickers.iter().find(|p| p.rule == *rule && words.iter().all(|w| p_has(p, w)));
        assert!(hit.is_some(), "the alternation {words:?} of `{rule}` has no picker: run `cargo run -p beatscript-blocks --bin blocks-codegen`");
    }
    // and the catalogue document a host reads lists every one of them, once
    let doc: serde_json::Value = serde_json::from_str(&catalogue::catalogue_json()).unwrap();
    let listed: Vec<&str> = doc["grammar"].as_array().unwrap().iter().map(|p| p["id"].as_str().unwrap()).collect();
    assert_eq!(listed.len(), ALTERNATIONS.len());
    let unique: BTreeSet<&&str> = listed.iter().collect();
    assert_eq!(unique.len(), listed.len(), "an id names one picker");
    for a in ALTERNATIONS {
        assert!(!a.bare.is_empty() || !a.lead.is_empty(), "{} is empty", a.id);
        assert!(listed.contains(&a.id));
    }
}

fn p_has(p: &catalogue::Picker, w: &str) -> bool {
    p.words.iter().chain(p.lead.iter()).any(|x| x == w)
}

#[test]
fn the_words_pieces_use_are_the_grammars() {
    // each fixed set the pieces use is read from the grammar's rule of that name
    let g = ebnf::read(djlive::grammar::SOURCE).unwrap();
    let all_terms = |rule: &str| {
        let mut t = BTreeSet::new();
        g.rule(rule).unwrap().node.terms(&mut t);
        t
    };
    let set = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<BTreeSet<_>>();
    assert_eq!(set(vocab::roles()), all_terms("role"));
    assert_eq!(set(vocab::pnames()), all_terms("pname"));
    assert_eq!(set(vocab::shapes()).union(&["step".to_string()].into()).cloned().collect::<BTreeSet<_>>(), all_terms("shape"));
    assert_eq!(set(catalogue::bare("wave")), all_terms("wave"));
    assert_eq!(set(catalogue::bare("deck")), ["A", "B"].map(String::from).into());
    // a drum is a role
    for d in vocab::DRUMS {
        assert!(vocab::roles().contains(d), "{d}");
    }
}

#[test]
fn the_choices_of_a_program_come_from_the_catalogue() {
    let _g = HOST.lock().unwrap();
    catalogue::reset_host();
    let src = "#! beatscript 2\ntempo 120\nkey am\n\nsection a 4 bars {\n  deck A: kick x ~ x ~ kit=909 | bass x ~ x ~ inst=sub-bass\n  deck A: filter lp 2k -> 8k over 4 bars exp\n  deck B: delay 0.3\n  every 4 bars: deck A: play\n}\narrange a\n";
    let w = Workspace::from_text(src).unwrap();
    let t = w.tree();
    let mut seen = BTreeSet::new();
    for id in t.live() {
        let p = t.get(id);
        let Some(FieldKind::Choice { options }) = &p.field else { continue };
        let ok = match p.nt {
            "role" => options == &catalogue::words("role"),
            "deck" => options == &catalogue::words("deck"),
            "shape" => options == &catalogue::words("shape"),
            "KEY" => options == &vocab::keys(),
            "action" => options.iter().all(|o| vocab::change_actions().contains(&o.as_str()) || vocab::bare_actions().contains(&o.as_str()) || catalogue::words("action#lp").contains(o) || catalogue::words("action#off").contains(o)) && options.contains(&p.text),
            "pvalue" => options.contains(&p.text) || options == &catalogue::voices() || options == &catalogue::kits(),
            _ => true,
        };
        assert!(ok, "{} {:?} {options:?}", p.nt, p.text);
        seen.insert(p.nt);
    }
    for want in ["role", "deck", "shape", "KEY", "action", "pvalue"] {
        assert!(seen.contains(want), "{want} is a picker in the program: {seen:?}");
    }
}

#[test]
fn an_actions_word_is_a_picker_and_a_pick_writes_the_text_back() {
    let src = "#! beatscript 2\ntempo 120\nkey am\n\nsection a 4 bars {\n  deck A: kick x ~ x ~\n  deck A: filter lp 2k\n  deck B: delay 0.3\n  deck A: play\n}\narrange a\n";
    let mut w = Workspace::from_text(src).unwrap();
    let before = w.to_text();
    let fields: Vec<(u32, String)> = w.tree().live().into_iter().filter(|id| w.tree().get(*id).nt == "action").map(|id| (id, w.tree().get(id).text.clone())).collect();
    let texts: Vec<&str> = fields.iter().map(|(_, t)| t.as_str()).collect();
    assert_eq!(texts, ["lp", "delay", "play"], "the filter's lp/hp, a change action's word and a bare action's word");
    for (id, new) in [(fields[0].0, "hp"), (fields[1].0, "reverb"), (fields[2].0, "stop")] {
        let fx = w.edit_field(id, new);
        assert!(fx.error.is_none() && fx.text_changed, "{new}: {fx:?}");
        assert!(w.to_text().contains(new));
    }
    assert!(w.to_text().contains("filter hp 2000") && w.to_text().contains("reverb 0.3") && w.to_text().contains("deck A: stop"), "{}", w.to_text());
    while w.can_undo() {
        w.undo();
    }
    assert_eq!(w.to_text(), before);
    // a pick that does not read is refused, the text as it was
    let fx = w.edit_field(fields[1].0, "stop");
    assert!(fx.error.is_some(), "stop takes no value: {fx:?}");
    assert_eq!(w.to_text(), before);
}

#[test]
fn text_fields_offer_what_the_grammar_and_the_program_say() {
    let src = "#! beatscript 2\ntempo 120\nkey am\n\ndef lead(n) {\n  deck A: melody $n\n}\nlet riff = 1 3 5 3\n\nsection intro 4 bars {\n  deck A: bass riff\n}\nsection drop 8 bars {\n  deck A: bass riff sound=own\n  every 2 bars: lead(1 3)\n}\narrange intro drop\n";
    let w = Workspace::from_text(src).unwrap();
    let mut checked = BTreeSet::new();
    let mut w = w;
    w.layout(Viewport::everything());
    for id in w.tree().live() {
        let (nt, text, has_field) = {
            let p = w.tree().get(id);
            (p.nt, p.text.clone(), p.field.is_some())
        };
        let Some(r) = w.geometry().rects.get(&id).copied() else { continue };
        if !has_field {
            continue;
        }
        let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        // the press and release of a tap ask for the field's input
        let owner = w.tree().parent_of(id).map(|o| w.tree().get(o).kind);
        w.pointer(PointerEvent { kind: PointerKind::Down, x, y, pointer_id: 7 });
        let fx = w.pointer(PointerEvent { kind: PointerKind::Up, x, y, pointer_id: 7 });
        let Some(e) = fx.edit else { continue };
        match nt {
            "sexpr" => {
                let FieldKind::Choice { options } = &e.kind else { panic!("a section name is a choice") };
                assert!(options.contains(&"intro".to_string()) && options.contains(&"drop".to_string()), "{options:?}");
                checked.insert("sexpr");
            }
            "timing" => {
                assert!(e.suggestions.iter().any(|s| s == "every") && e.suggestions.iter().any(|s| s == "after drop"), "{:?}", e.suggestions);
                checked.insert("timing");
            }
            "NAME" if owner == Some(generated::PieceKind::Invoke) => {
                assert_eq!(e.suggestions, ["lead"]);
                checked.insert("invoke");
            }
            "pvalue" if text == "own" => {
                assert!(e.suggestions.contains(&"own".to_string()) && e.suggestions.contains(&"synth".to_string()));
                checked.insert("sound");
            }
            "atom" if text == "riff" => {
                let FieldKind::Choice { options } = &e.kind else { panic!() };
                assert!(options.contains(&"riff".to_string()) && options.contains(&"x".to_string()), "{options:?}");
                checked.insert("let");
            }
            _ => {}
        }
    }
    for want in ["sexpr", "timing", "invoke", "sound", "let"] {
        assert!(checked.contains(want), "{want} offered something: {checked:?}");
    }
}

#[test]
fn the_host_fills_the_sets_only_it_knows() {
    let _g = HOST.lock().unwrap();
    catalogue::reset_host();
    assert!(catalogue::macros().contains(&"riser".to_string()), "the engine's own macros");
    catalogue::set_host(r#"{"voices":["zz-voice","sub-bass"],"kits":["zz-kit"],"macros":["m1"],"snippets":[{"name":"drop","cid":"zQm"}]}"#).unwrap();
    assert_eq!(catalogue::voices(), ["zz-voice", "sub-bass"]);
    assert_eq!(catalogue::macros(), ["m1"]);
    assert_eq!(catalogue::snippets()[0].name, "drop");
    // a program's inst= and kit= pickers offer them
    let src = "#! beatscript 2\ntempo 120\nkey am\n\nsection a 4 bars {\n  deck A: kick x ~ x ~ kit=zz-kit | bass x ~ x ~ inst=sub-bass\n}\narrange a\n";
    let w = Workspace::from_text(src);
    // (the engine's checker may not know zz-kit; the pickers do not need it to)
    if let Ok(w) = w {
        let t = w.tree();
        let opts: Vec<Vec<String>> = t.live().into_iter().filter_map(|id| match &t.get(id).field { Some(FieldKind::Choice { options }) if t.get(id).nt == "pvalue" => Some(options.clone()), _ => None }).collect();
        assert!(opts.iter().any(|o| o == &["zz-kit"]) && opts.iter().any(|o| o.contains(&"zz-voice".to_string())), "{opts:?}");
    }
    let doc: serde_json::Value = serde_json::from_str(&catalogue::catalogue_json()).unwrap();
    assert_eq!(doc["host"]["voices"][0], "zz-voice");
    assert_eq!(doc["host"]["macros"][0], "m1");
    // null puts the engine's own back; garbage is refused and changes nothing
    catalogue::set_host(r#"{"voices":null}"#).unwrap();
    assert!(!catalogue::voices().contains(&"zz-voice".to_string()));
    assert!(catalogue::set_host("[1]").is_err() && catalogue::set_host(r#"{"kits":5}"#).is_err());
    assert_eq!(catalogue::kits(), ["zz-kit"]);
    catalogue::reset_host();
}
