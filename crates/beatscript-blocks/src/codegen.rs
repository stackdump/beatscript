//! The generator of `src/generated.rs` from `crates/djlive/grammar.ebnf` (run `cargo run -p beatscript-blocks --bin
//! blocks-codegen`; `tests/drift.rs` holds the checked-in file to it).
//!
//! What comes from the grammar: the list of nonterminals; the **unit derivations** (a slot typed `X` takes a piece typed
//! `Y` iff `X` derives `Y` through alternatives that are, but for optional parts and NEWLINEs, the one nonterminal `Y`),
//! which are what snapping obeys; and each modelled production's terminals (the fixed words on its piece). What is
//! written here by hand is [`COVERAGE`], v1's decision for each nonterminal (a piece, a field, folded into its parent, or a
//! raw piece), and [`KINDS`], the piece kinds. The drift test fails when the grammar grows a nonterminal reachable from
//! `statement` that [`COVERAGE`] says nothing about, or when [`COVERAGE`] names one the grammar no longer has.

use djlive::grammar::ebnf::{Grammar, Node};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

/// v1's decision for a nonterminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    /// It has a piece kind of its own.
    Piece(&'static str),
    /// It is one field of its parent's piece (a number, a name, a word): the text it covers is edited as one value.
    Field,
    /// It is folded into its parent's piece (its words are the parent's labels, its parts the parent's slots).
    Inline,
    /// v2: kept as a grey raw piece, its text exactly as written.
    Raw,
}

/// The piece kinds: (kind, the nonterminal its pieces stand for, category, is a statement).
pub const KINDS: &[(&str, &str, &str, bool)] = &[
    ("Field", "", "Value", false),
    ("Raw", "statement", "Raw", true),
    ("Comment", "statement", "Comment", true),
    ("Header", "", "Comment", false),
    ("Setting", "setting", "Settings", true),
    ("Let", "let", "Structure", true),
    ("Def", "def", "Structure", true),
    ("Section", "section", "Structure", true),
    ("Arrange", "arrange", "Structure", true),
    ("End", "end", "Structure", true),
    ("Loop", "loop", "Structure", true),
    ("Knob", "knob", "Settings", true),
    ("Next", "next", "Structure", true),
    ("DeckLine", "headed", "Deck", true),
    ("Control", "headed", "Control", true),
    ("Invoke", "headed", "Structure", true),
    ("Part", "part", "Part", false),
    ("Pattern", "pattern", "Pattern", false),
    ("Call", "call", "Pattern", false),
    ("Cycle", "atom", "Pattern", false),
    ("Group", "atom", "Pattern", false),
    ("Param", "param", "Value", false),
    ("RawValue", "", "Raw", false),
    ("Repeat", "repeat", "Structure", true),
    ("Evolve", "evolve", "Structure", true),
    ("Rule", "rule", "Part", true),
    ("Op", "op", "Part", false),
    ("Assert", "assert", "Structure", true),
    ("Wire", "wire", "Structure", true),
    ("Use", "use", "Structure", true),
    ("Launch", "launch", "Structure", true),
    ("Start", "start", "Structure", true),
    ("Emit", "emit", "Structure", true),
    ("Combine", "sexpr", "Structure", false),
    ("MixItem", "mixitem", "Control", false),
    ("MixLine", "mixitem", "Control", true),
    ("Station", "station", "Structure", true),
    ("Item", "station_line", "Structure", true),
    ("ArrangeBlock", "arrange_block", "Structure", true),
    ("ArrLine", "arr_gap", "Structure", true),
    ("Mutation", "mutation", "Part", true),
];

/// v1's decision for every nonterminal reachable from `statement` (and a few beside it).
pub const COVERAGE: &[(&str, Class)] = &[
    ("program", Class::Inline),
    ("line", Class::Inline),
    ("statement", Class::Inline),
    // settings
    ("setting", Class::Piece("Setting")),
    ("tempo", Class::Inline),
    // lines
    ("headed", Class::Piece("DeckLine")),
    ("timing", Class::Field),
    ("when", Class::Field),
    ("dur", Class::Field),
    ("pos", Class::Field),
    ("guard", Class::Field),
    ("cguard", Class::Field),
    ("target", Class::Inline),
    ("deck", Class::Field),
    ("control", Class::Piece("Control")),
    ("parts", Class::Inline),
    ("pitem", Class::Inline),
    ("pargs", Class::Raw),
    ("pexpr", Class::Raw),
    ("part", Class::Piece("Part")),
    ("role", Class::Field),
    ("param", Class::Piece("Param")),
    ("pname", Class::Inline),
    ("pvalue", Class::Field),
    // patterns
    ("pattern", Class::Piece("Pattern")),
    ("term", Class::Inline),
    ("mark", Class::Field),
    ("atom", Class::Inline),
    ("call", Class::Piece("Call")),
    ("arg", Class::Inline),
    ("degrees", Class::Field),
    ("dstack", Class::Field),
    ("dseq", Class::Field),
    ("dterm", Class::Field),
    ("dleaf", Class::Field),
    ("prob", Class::Field),
    ("choose", Class::Field),
    ("weight", Class::Field),
    // control
    ("action", Class::Inline),
    ("engine", Class::Inline),
    ("change", Class::Inline),
    ("span", Class::Inline),
    ("value", Class::Field),
    ("do", Class::Field),
    ("doval", Class::Field),
    ("shape", Class::Field),
    ("lfo", Class::Field),
    ("wave", Class::Field),
    // arithmetic and guards: inside one field
    ("arith", Class::Field),
    ("sum", Class::Field),
    ("product", Class::Field),
    ("unary", Class::Field),
    ("primary", Class::Field),
    ("carith", Class::Field),
    ("csum", Class::Field),
    ("cproduct", Class::Field),
    ("cunary", Class::Field),
    ("cprimary", Class::Field),
    ("expr", Class::Field),
    ("or", Class::Field),
    ("and", Class::Field),
    ("not", Class::Field),
    ("compare", Class::Field),
    ("operand", Class::Field),
    ("cexpr", Class::Field),
    ("cor", Class::Field),
    ("cand", Class::Field),
    ("cnot", Class::Field),
    ("ccompare", Class::Field),
    ("coperand", Class::Field),
    ("cmp", Class::Field),
    ("input", Class::Field),
    // structure
    ("let", Class::Piece("Let")),
    ("def", Class::Piece("Def")),
    ("def_line", Class::Inline),
    ("invoke", Class::Piece("Invoke")),
    ("tokens", Class::Field),
    ("repeat", Class::Piece("Repeat")),
    ("body_line", Class::Inline),
    ("section", Class::Piece("Section")),
    ("arrange", Class::Piece("Arrange")),
    ("arr_end", Class::Inline),
    ("start", Class::Piece("Start")),
    ("launch", Class::Piece("Launch")),
    ("sexpr", Class::Field),
    ("end", Class::Piece("End")),
    ("loop", Class::Piece("Loop")),
    // a program's own knobs, and what comes after its last bar
    ("knob", Class::Piece("Knob")),
    ("next", Class::Piece("Next")),
    ("signed", Class::Field),
    // arrange mutations: a C-block whose body is lines of section names and `~`/`@` mutation lines, its tail a foot
    ("arrange_block", Class::Piece("ArrangeBlock")),
    ("arr_gap", Class::Piece("ArrLine")),
    ("mutation", Class::Piece("Mutation")),
    ("switch", Class::Inline),
    ("mut_target", Class::Field),
    ("mut_op", Class::Inline),
    ("block_end", Class::Inline),
    // music from elsewhere (seeds, generator calls, stored programs, phrase templates): one field's text (`section x
    // from ...`, `arrange from ...`, `use ... as x`, a station's `from`)
    ("ref", Class::Field),
    ("seed", Class::Field),
    ("gen", Class::Field),
    ("gen_param", Class::Field),
    ("stored", Class::Field),
    ("structure", Class::Field),
    ("template", Class::Field),
    ("binding", Class::Field),
    ("source", Class::Field),
    ("notes", Class::Field),
    ("form", Class::Field),
    ("track", Class::Field),
    // modules: ports and what an out port carries
    ("type", Class::Field),
    ("emit", Class::Piece("Emit")),
    ("wire", Class::Piece("Wire")),
    ("port", Class::Field),
    // evolve: a block of rules, each a role and its ops
    ("evolve", Class::Piece("Evolve")),
    ("rule", Class::Piece("Rule")),
    ("op", Class::Piece("Op")),
    ("bound", Class::Piece("Rule")),
    // mix moves and sung lines
    ("duck", Class::Inline),
    ("db", Class::Field),
    ("time", Class::Field),
    ("mix", Class::Inline),
    ("mixitem", Class::Piece("MixItem")),
    ("band", Class::Field),
    ("sing", Class::Inline),
    ("lyric", Class::Field),
    // audio as notation: a let's `stems "..."`/`audio "..."`, the deck line that plays it, a clip on the loop row
    ("audio", Class::Field),
    ("play", Class::Field),
    ("hits", Class::Field),
    ("cparam", Class::Field),
    // a cue names a place in an audio value, as `use ... as` names a source
    ("cue", Class::Piece("Use")),
    ("secs", Class::Field),
    // checks, sources, stations
    ("assert", Class::Piece("Assert")),
    // an assert's claim is one field
    ("subject", Class::Field),
    ("clock", Class::Field),
    ("leveldeck", Class::Field),
    ("lfactor", Class::Field),
    ("lop", Class::Field),
    ("ldeck", Class::Field),
    ("levelexpr", Class::Field),
    ("lterm", Class::Field),
    ("use", Class::Piece("Use")),
    ("use_source", Class::Field),
    ("station", Class::Piece("Station")),
    ("station_line", Class::Piece("Item")),
    ("step", Class::Field),
    // the rest: raw
    ("sample", Class::Raw),
    ("set", Class::Raw),
    ("album", Class::Raw),
    ("import", Class::Raw),
];

/// What a v1 piece's text may hold that the grammar spells as a token class (NOTE, INT ...): nothing to model.
fn is_class(name: &str) -> bool {
    djlive::grammar::ebnf::is_class_name(name)
}

pub fn class_of(nt: &str) -> Option<Class> {
    COVERAGE.iter().find(|(n, _)| *n == nt).map(|(_, c)| *c)
}

/// The unit edges `X -> Y`: an alternative of X that is, but for optional or repeated parts and NEWLINEs, the one
/// nonterminal Y; an alternative with nothing required (`[ statement ] NEWLINE`) gives an edge to each nonterminal its
/// optional part is the unit of.
pub fn unit_edges(g: &Grammar) -> BTreeMap<String, BTreeSet<String>> {
    let mut out: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for r in &g.rules {
        let mut ys = BTreeSet::new();
        alts(&r.node, &mut ys, g);
        out.insert(r.name.clone(), ys);
    }
    out
}

fn alts(n: &Node, ys: &mut BTreeSet<String>, g: &Grammar) {
    match n {
        Node::Choice(v) => v.iter().for_each(|a| alts(a, ys, g)),
        Node::Ref(y) if g.rule(y).is_some() => {
            ys.insert(y.clone());
        }
        Node::Seq(items) => {
            let required: Vec<&Node> = items.iter().filter(|i| !matches!(i, Node::Opt(_) | Node::Rep(_)) && !matches!(i, Node::Ref(r) if r == "NEWLINE")).collect();
            match required.as_slice() {
                [one] => alts(one, ys, g),
                [] => {
                    for i in items {
                        if let Node::Opt(inner) = i {
                            alts(inner, ys, g);
                        }
                    }
                }
                _ => {}
            }
        }
        Node::Opt(inner) => alts(inner, ys, g),
        _ => {}
    }
}

/// Every nonterminal reachable from `statement` through productions v1 models (pieces and folded ones); fields and raw
/// pieces stop the walk, since what is under them is held as text.
pub fn reachable(g: &Grammar) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    let mut todo = vec!["statement".to_string()];
    while let Some(n) = todo.pop() {
        if !seen.insert(n.clone()) {
            continue;
        }
        let Some(r) = g.rule(&n) else { continue };
        match class_of(&n) {
            Some(Class::Field) | Some(Class::Raw) => continue,
            _ => {}
        }
        let mut refs = Vec::new();
        r.node.refs(&mut refs);
        for x in refs {
            if g.rule(&x).is_some() && !is_class(&x) {
                todo.push(x);
            }
        }
    }
    seen
}

/// What the drift test reports: nonterminals reachable in v1 that have no decision, and decisions about nonterminals the
/// grammar does not have.
pub fn coverage_problems(g: &Grammar) -> Vec<String> {
    let mut out = Vec::new();
    for n in reachable(g) {
        if class_of(&n).is_none() {
            out.push(format!("`{n}` is reachable from `statement` in v1 and has no piece kind and no raw fallback: add it to COVERAGE in src/codegen.rs"));
        }
    }
    for (n, c) in COVERAGE {
        if g.rule(n).is_none() {
            out.push(format!("COVERAGE names `{n}`, which grammar.ebnf no longer has"));
        }
        if let Class::Piece(k) = c {
            if !KINDS.iter().any(|(kk, ..)| kk == k) {
                out.push(format!("COVERAGE gives `{n}` the kind `{k}`, which KINDS does not have"));
            }
        }
    }
    out
}

/// One alternation of the grammar that has literal words: a picker. `bare` are the alternatives that are one word
/// (`"linear" | "exp"`), `lead` the words an alternative starts with and goes on (`"step" INT`), `open` is true when some
/// alternative is not a word at all (`PARAM`, a number: the field also takes free text).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Alt {
    pub id: String,
    pub rule: String,
    pub bare: Vec<String>,
    pub lead: Vec<String>,
    pub open: bool,
}

/// Every alternation in the grammar with two or more literal words, in the order the grammar writes them. Its id is the
/// rule's name when the alternation is the whole rule (`role`), else `rule#word` for its first word (`action#delay`);
/// a repeat gets `#2`, `#3`.
pub fn alternations(g: &Grammar) -> Vec<Alt> {
    fn words(n: &Node, bare: &mut Vec<String>, lead: &mut Vec<String>, open: &mut bool) {
        match n {
            Node::Term(w) => {
                if !bare.contains(w) {
                    bare.push(w.clone());
                }
            }
            Node::Choice(v) => v.iter().for_each(|a| words(a, bare, lead, open)),
            Node::Seq(items) => match items.first() {
                Some(Node::Term(w)) if items.len() > 1 => {
                    if !lead.contains(w) {
                        lead.push(w.clone());
                    }
                }
                Some(Node::Term(w)) => {
                    if !bare.contains(w) {
                        bare.push(w.clone());
                    }
                }
                Some(Node::Choice(_)) if items.len() == 1 => words(&items[0], bare, lead, open),
                _ => *open = true,
            },
            _ => *open = true,
        }
    }
    fn walk(n: &Node, rule: &str, top: bool, out: &mut Vec<Alt>) {
        match n {
            Node::Choice(v) => {
                let (mut bare, mut lead, mut open) = (Vec::new(), Vec::new(), false);
                words(n, &mut bare, &mut lead, &mut open);
                // a word that is bare somewhere is not also "leading"
                lead.retain(|w| !bare.contains(w));
                if bare.len() + lead.len() >= 2 {
                    let first = bare.iter().chain(lead.iter()).next().cloned().unwrap_or_default();
                    let id = if top { rule.to_string() } else { format!("{rule}#{first}") };
                    out.push(Alt { id, rule: rule.to_string(), bare, lead, open });
                }
                // alternatives that are themselves bigger (a Seq holding another alternation) are walked; a nested Choice
                // directly in this one was flattened above
                for a in v {
                    if !matches!(a, Node::Choice(_)) {
                        walk(a, rule, false, out);
                    }
                }
            }
            Node::Seq(v) => v.iter().for_each(|a| walk(a, rule, false, out)),
            Node::Opt(a) | Node::Rep(a) => walk(a, rule, false, out),
            _ => {}
        }
    }
    let mut out: Vec<Alt> = Vec::new();
    for r in &g.rules {
        let before = out.len();
        walk(&r.node, &r.name, true, &mut out);
        // ids unique within the grammar
        for i in before..out.len() {
            let mut n = 1;
            let base = out[i].id.clone();
            while out[..i].iter().any(|o| o.id == out[i].id) {
                n += 1;
                out[i].id = format!("{base}#{n}");
            }
        }
    }
    out
}

/// The text of `src/generated.rs`.
pub fn generate(grammar_src: &str) -> Result<String, String> {
    let g = djlive::grammar::ebnf::read(grammar_src).map_err(|e| format!("grammar.ebnf does not read: {e:?}"))?;
    let problems = coverage_problems(&g);
    if !problems.is_empty() {
        return Err(problems.join("\n"));
    }
    let mut s = String::new();
    let w = &mut s;
    writeln!(w, "// @generated by `cargo run -p beatscript-blocks --bin blocks-codegen` from crates/djlive/grammar.ebnf and").unwrap();
    writeln!(w, "// src/codegen.rs (COVERAGE, KINDS). Do not edit: tests/drift.rs fails when this file and the grammar disagree.").unwrap();
    writeln!(w).unwrap();
    writeln!(w, "use crate::api::Category;").unwrap();
    writeln!(w).unwrap();
    writeln!(w, "/// The kinds of piece. Each stands for a grammar nonterminal ([`PieceKind::nonterminal`]).").unwrap();
    writeln!(w, "#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]").unwrap();
    writeln!(w, "pub enum PieceKind {{").unwrap();
    for (k, nt, ..) in KINDS {
        let nts: Vec<&str> = COVERAGE.iter().filter(|(_, c)| *c == Class::Piece(k)).map(|(n, _)| *n).collect();
        if nts.is_empty() {
            writeln!(w, "    /// `{}`", if nt.is_empty() { "(no nonterminal of its own)" } else { nt }).unwrap();
        } else {
            writeln!(w, "    /// `{}`", nts.join("`, `")).unwrap();
        }
        writeln!(w, "    {k},").unwrap();
    }
    writeln!(w, "}}").unwrap();
    writeln!(w).unwrap();
    writeln!(w, "impl PieceKind {{").unwrap();
    writeln!(w, "    pub const ALL: &'static [PieceKind] = &[{}];", KINDS.iter().map(|(k, ..)| format!("PieceKind::{k}")).collect::<Vec<_>>().join(", ")).unwrap();
    writeln!(w, "    /// The nonterminal its pieces stand for (what a slot must derive to take one).").unwrap();
    writeln!(w, "    pub fn nonterminal(self) -> &'static str {{").unwrap();
    writeln!(w, "        match self {{").unwrap();
    for (k, nt, ..) in KINDS {
        writeln!(w, "            PieceKind::{k} => {nt:?},").unwrap();
    }
    writeln!(w, "        }}\n    }}").unwrap();
    writeln!(w, "    pub fn category(self) -> Category {{").unwrap();
    writeln!(w, "        match self {{").unwrap();
    for (k, _, c, _) in KINDS {
        writeln!(w, "            PieceKind::{k} => Category::{c},").unwrap();
    }
    writeln!(w, "        }}\n    }}").unwrap();
    writeln!(w, "    /// A statement stacks vertically (top notch, bottom tab); any other piece plugs into a slot.").unwrap();
    writeln!(w, "    pub fn is_statement(self) -> bool {{").unwrap();
    let stmts: Vec<String> = KINDS.iter().filter(|(.., s)| *s).map(|(k, ..)| format!("PieceKind::{k}")).collect();
    writeln!(w, "        matches!(self, {})", stmts.join(" | ")).unwrap();
    writeln!(w, "    }}\n}}").unwrap();
    writeln!(w).unwrap();
    writeln!(w, "/// Every nonterminal of the grammar, in the order it defines them.").unwrap();
    writeln!(w, "pub const NONTERMINALS: &[&str] = &[").unwrap();
    for r in &g.rules {
        writeln!(w, "    {:?},", r.name).unwrap();
    }
    writeln!(w, "];").unwrap();
    writeln!(w).unwrap();
    writeln!(w, "/// The unit derivations `X -> [Y...]` (src/codegen.rs, `unit_edges`): what snapping obeys.").unwrap();
    writeln!(w, "pub const UNIT_EDGES: &[(&str, &[&str])] = &[").unwrap();
    for (x, ys) in unit_edges(&g) {
        if ys.is_empty() {
            continue;
        }
        writeln!(w, "    ({x:?}, &[{}]),", ys.iter().map(|y| format!("{y:?}")).collect::<Vec<_>>().join(", ")).unwrap();
    }
    writeln!(w, "];").unwrap();
    writeln!(w).unwrap();
    writeln!(w, "/// v1's decision for each nonterminal it reaches: piece, field, inline (folded into its parent) or raw.").unwrap();
    writeln!(w, "pub const COVERAGE: &[(&str, &str)] = &[").unwrap();
    for (n, c) in COVERAGE {
        let cs = match c {
            Class::Piece(k) => format!("piece:{k}"),
            Class::Field => "field".into(),
            Class::Inline => "inline".into(),
            Class::Raw => "raw".into(),
        };
        writeln!(w, "    ({n:?}, {cs:?}),").unwrap();
    }
    writeln!(w, "];").unwrap();
    writeln!(w).unwrap();
    writeln!(w, "/// The terminals of each production a piece kind stands for: the fixed words on its pieces.").unwrap();
    writeln!(w, "pub const TERMINALS: &[(&str, &[&str])] = &[").unwrap();
    for (n, c) in COVERAGE {
        if let Class::Piece(_) = c {
            if let Some(r) = g.rule(n) {
                let mut t = BTreeSet::new();
                r.node.terms(&mut t);
                writeln!(w, "    ({n:?}, &[{}]),", t.iter().map(|x| format!("{x:?}")).collect::<Vec<_>>().join(", ")).unwrap();
            }
        }
    }
    writeln!(w, "];").unwrap();
    writeln!(w).unwrap();
    writeln!(w, "/// An alternation of the grammar with literal words: a picker (src/codegen.rs, `alternations`; src/catalogue.rs serves them).").unwrap();
    writeln!(w, "pub struct Alternation {{").unwrap();
    writeln!(w, "    /// The rule's name when the alternation is the whole rule, else `rule#first-word`.").unwrap();
    writeln!(w, "    pub id: &'static str,").unwrap();
    writeln!(w, "    pub rule: &'static str,").unwrap();
    writeln!(w, "    /// The alternatives that are one word.").unwrap();
    writeln!(w, "    pub bare: &'static [&'static str],").unwrap();
    writeln!(w, "    /// The words alternatives start with and go on from (`step` in `\"step\" INT`).").unwrap();
    writeln!(w, "    pub lead: &'static [&'static str],").unwrap();
    writeln!(w, "    /// Some alternative is not a word (a number, a name, a `$param`): the field also takes free text.").unwrap();
    writeln!(w, "    pub open: bool,").unwrap();
    writeln!(w, "}}").unwrap();
    writeln!(w).unwrap();
    writeln!(w, "pub const ALTERNATIONS: &[Alternation] = &[").unwrap();
    let list = |v: &[String]| v.iter().map(|x| format!("{x:?}")).collect::<Vec<_>>().join(", ");
    for a in alternations(&g) {
        writeln!(w, "    Alternation {{ id: {:?}, rule: {:?}, bare: &[{}], lead: &[{}], open: {} }},", a.id, a.rule, list(&a.bare), list(&a.lead), a.open).unwrap();
    }
    writeln!(w, "];").unwrap();
    Ok(s)
}
