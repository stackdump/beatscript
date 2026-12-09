//! Lineage header lines (docs/BEATSCRIPT.md, "Lineage: where a program came from"): `#! root:`, `#! from:`, `#! variety:` and
//! `#! verdict:` say where a program grew from, in the tree vocabulary of the lineage terms (the bitwrap ontology's `ns/lineage.ttl`, which the BeatScript ontology re-homes):
//!
//! ```text
//! #! root: ace prompt="dusty breakbeat, warm rhodes" model=ace-step-1.5 mode=make seed=7
//! #! root: z4EBG9j9np3XWihrjc8J6Pm3UaJtbMRqxCyT5QtXK87KVFexdQh
//! #! from: sha256:<64 hex> kind=split contributes=stems stem=drums of=sha256:<the take>
//! #! from: z4EBG9j9np3XWihrjc8J6Pm3UaJtbMRqxCyT5QtXK87KVFexdQh kind=cut contributes=parts,tempo,key verdict=keep
//! #! variety: night
//! #! verdict: star
//! ```
//!
//! - **root**: the tree it grows in (`ns:inTree`): an ACE prompt (`ace prompt="…" [model=] [mode=] [seed=]`) or a BeatScript program
//!   (its CID). A program in two trees (a cross) names both.
//! - **from**: one parent edge (`ns:grewFrom`, a `prov:wasDerivedFrom`): a program by CID or audio by `sha256:`, `kind=` how it grew
//!   (fork, take, split, cut, graft), and what the parent `contributes=` (stems, parts, tempo, key, prompt). Two or more `from:`
//!   lines make the program a **cross**. `stem=` names the stems of audio, `of=` the take a split stem was split from, `verdict=`
//!   the curator's verdict on that material.
//! - **variety**: the line of leaves from one fork this program belongs to (`ns:inVariety`).
//! - **verdict**: the curator's verdict on this program: keep, drop or star (`ns:verdict`).
//!
//! They are header lines: comments to the language, kept in stored and sent text, **never in the CID** (only the canonical text
//! makes the CID, and it has none of them). [`check`] validates them with errors at the line and column; an origin the host does
//! not have ([`not_here`]) is a warning. A station's `#! from: next(<cid>) <step>` line is a station's own (station.rs) and is
//! not a lineage line. This module is pure: it reads text, nothing else.

use crate::diag::{Diagnostic, Span};
use djengine::json::{JsonObject, JsonValue};

/// The lineage header keys.
pub const KEYS: [&str; 4] = ["root", "from", "variety", "verdict"];
/// How a program grew from a parent (`kind=`): the edge classes `ns:ForkEdge`, `ns:TakeEdge`, `ns:SplitEdge`, `ns:CutEdge`,
/// `ns:GraftEdge`.
pub const KINDS: [&str; 5] = ["fork", "take", "split", "cut", "graft"];
/// What a parent gives (`contributes=`): `concept:contribution-<it>`.
pub const CONTRIBUTES: [&str; 5] = ["stems", "parts", "tempo", "key", "prompt"];
/// The curator's verdicts: `concept:verdict-<it>`.
pub const VERDICTS: [&str; 3] = ["keep", "drop", "star"];
/// The params of a `#! from:` line.
pub const FROM_PARAMS: [&str; 5] = ["kind", "contributes", "stem", "of", "verdict"];
/// The params of a `#! root: ace` line.
pub const ROOT_PARAMS: [&str; 4] = ["prompt", "model", "mode", "seed"];
/// The longest variety name.
pub const MAX_VARIETY: usize = 64;
/// The most `#! root:` and `#! from:` lines a program reads (more is an error: a tree, not a list of everything ever heard).
pub const MAX_EDGES: usize = 32;

/// An ACE-prompt root: what a music model (ACE-Step) was asked for. Its id is the SHA-256 of [`AcePrompt::canonical`], so every
/// program grown from the same prompt names the same root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AcePrompt {
    pub prompt: String,
    pub model: Option<String>,
    /// `make` (the default: from the prompt alone; `text2music` is ACE-Step's own name for it, kept as written) or one of
    /// [`crate::ace::MODES`].
    pub mode: String,
    pub seed: Option<u64>,
}

impl AcePrompt {
    /// The root line's value in one spelling: `ace prompt="…" [model=…] mode=… [seed=…]`, the prompt's `"` and `\` escaped.
    pub fn canonical(&self) -> String {
        let mut s = format!("ace prompt=\"{}\"", self.prompt.replace('\\', "\\\\").replace('"', "\\\""));
        if let Some(m) = &self.model {
            s.push_str(&format!(" model={m}"));
        }
        s.push_str(&format!(" mode={}", self.mode));
        if let Some(n) = self.seed {
            s.push_str(&format!(" seed={n}"));
        }
        s
    }

    /// `ns:promptSha256`: the lower-case hex SHA-256 of the prompt's four fields as JSON, the keys `mode`, `model`, `prompt` and
    /// `seed` in that order, no spaces, UTF-8 (a field not given is `null`), as the bitwrap ontology defines it.
    pub fn sha256(&self) -> String {
        let doc = JsonValue::Object(JsonObject::from_pairs([
            ("mode", JsonValue::str(self.mode.clone())),
            ("model", self.model.clone().map_or(JsonValue::Null, JsonValue::str)),
            ("prompt", JsonValue::str(self.prompt.clone())),
            ("seed", self.seed.map_or(JsonValue::Null, |n| if n < 1 << 53 { JsonValue::int(n as i64) } else { JsonValue::str(n.to_string()) })),
        ]));
        djengine::cid::hex(&djengine::cid::sha256(doc.js_stringified().as_bytes()))
    }

    /// `sha256:` and [`AcePrompt::sha256`] (`ns:originId`): the root's id in a tree, the same for every program grown from the
    /// same prompt, model, mode and seed.
    pub fn id(&self) -> String {
        format!("sha256:{}", self.sha256())
    }
}

/// Where a tree starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Root {
    /// A BeatScript program, by CID (`concept:origin-beatscript`).
    Program(String),
    /// An ACE prompt (`concept:origin-aceprompt`).
    Ace(AcePrompt),
}

impl Root {
    /// The root's id: the program's CID, or the prompt's `sha256:`.
    pub fn id(&self) -> String {
        match self {
            Root::Program(c) => c.clone(),
            Root::Ace(a) => a.id(),
        }
    }
}

/// One parent edge (`#! from:`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parent {
    /// A program's CID or audio's `sha256:<hex>`.
    pub id: String,
    /// One of [`KINDS`].
    pub kind: String,
    /// What it gives, of [`CONTRIBUTES`], in the order written, each once.
    pub contributes: Vec<String>,
    /// The audio's stems (`stem=drums,bass`: [`crate::ace::STEMS`]).
    pub stems: Vec<String>,
    /// The take a split stem was split from (`of=sha256:…`).
    pub of: Option<String>,
    /// The curator's verdict on this material (of [`VERDICTS`]).
    pub verdict: Option<String>,
    /// The line, in the text.
    pub span: Span,
}

impl Parent {
    /// The parent is audio (a take, a split stem, a recording), not a program.
    pub fn is_audio(&self) -> bool {
        self.id.starts_with("sha256:")
    }
}

/// What a program's lineage header lines say. Empty for a program with none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lineage {
    pub roots: Vec<Root>,
    pub parents: Vec<Parent>,
    pub variety: Option<String>,
    pub verdict: Option<String>,
}

impl Lineage {
    pub fn is_empty(&self) -> bool {
        self.roots.is_empty() && self.parents.is_empty() && self.variety.is_none() && self.verdict.is_none()
    }

    /// Two or more parents: a cross (`ns:Cross`).
    pub fn is_cross(&self) -> bool {
        self.parents.len() >= 2
    }

    /// The lineage as JSON (what `check` reports as `tree` and a stored program keeps as `meta.lineage`):
    /// `{roots: [{origin, id, prompt?, model?, mode?, seed?}], from: [{id, kind, contributes, stems?, of?, verdict?}], variety?,
    /// verdict?, cross}`.
    pub fn to_json(&self) -> JsonValue {
        let strs = |v: &[String]| JsonValue::Array(v.iter().map(|s| JsonValue::str(s.clone())).collect());
        let roots = self
            .roots
            .iter()
            .map(|r| {
                let mut o = JsonObject::new();
                match r {
                    Root::Program(c) => {
                        o.set("origin", JsonValue::str("beatscript"));
                        o.set("id", JsonValue::str(c.clone()));
                    }
                    Root::Ace(a) => {
                        o.set("origin", JsonValue::str("aceprompt"));
                        o.set("id", JsonValue::str(a.id()));
                        o.set("prompt", JsonValue::str(a.prompt.clone()));
                        if let Some(m) = &a.model {
                            o.set("model", JsonValue::str(m.clone()));
                        }
                        o.set("mode", JsonValue::str(a.mode.clone()));
                        if let Some(n) = a.seed {
                            // (a seed past 2^53 is kept as its digits: a JSON number would round it)
                            o.set("seed", if n < 1 << 53 { JsonValue::int(n as i64) } else { JsonValue::str(n.to_string()) });
                        }
                    }
                }
                JsonValue::Object(o)
            })
            .collect();
        let from = self
            .parents
            .iter()
            .map(|p| {
                let mut o = JsonObject::new();
                o.set("id", JsonValue::str(p.id.clone()));
                o.set("kind", JsonValue::str(p.kind.clone()));
                o.set("contributes", strs(&p.contributes));
                if !p.stems.is_empty() {
                    o.set("stems", strs(&p.stems));
                }
                if let Some(t) = &p.of {
                    o.set("of", JsonValue::str(t.clone()));
                }
                if let Some(v) = &p.verdict {
                    o.set("verdict", JsonValue::str(v.clone()));
                }
                JsonValue::Object(o)
            })
            .collect();
        let mut o = JsonObject::new();
        o.set("roots", JsonValue::Array(roots));
        o.set("from", JsonValue::Array(from));
        if let Some(v) = &self.variety {
            o.set("variety", JsonValue::str(v.clone()));
        }
        if let Some(v) = &self.verdict {
            o.set("verdict", JsonValue::str(v.clone()));
        }
        o.set("cross", JsonValue::Bool(self.is_cross()));
        JsonValue::Object(o)
    }
}

/// `sha256:` and 64 lower-case hex digits.
pub fn is_sha256(s: &str) -> bool {
    s.strip_prefix("sha256:").is_some_and(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
}

/// A station's own `#! from: next(<cid>) <step>` line (station.rs): not a lineage line.
fn is_station_line(value: &str) -> bool {
    value.starts_with("next(")
}

/// One whitespace-separated token of a header value, a `"…"` string kept whole (with `\"` and `\\` inside it).
#[derive(Clone, Debug)]
struct Tok {
    text: String,
    span: Span,
}

fn tokens(value: &str, base: usize) -> Result<Vec<Tok>, Diagnostic> {
    let mut out = Vec::new();
    let b = value.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_whitespace() {
            i += 1;
            continue;
        }
        let start = i;
        let mut quoted = false;
        while i < b.len() && (quoted || !b[i].is_ascii_whitespace()) {
            match b[i] {
                b'\\' if quoted => i += 1,
                b'"' => quoted = !quoted,
                _ => {}
            }
            i += 1;
        }
        let end = i.min(b.len());
        if quoted {
            return Err(Diagnostic::error(Span::new(base + start, base + end), "this string has no closing `\"`").help("close it: prompt=\"…\""));
        }
        out.push(Tok { text: value[start..end].to_string(), span: Span::new(base + start, base + end) });
    }
    Ok(out)
}

/// A param token `key=value`: (key, its span, the value unquoted, the value's span).
fn param(t: &Tok) -> Option<(&str, Span, String, Span, bool)> {
    let (k, v) = t.text.split_once('=')?;
    let ks = Span::new(t.span.start, t.span.start + k.len());
    let vs = Span::new(ks.end + 1, t.span.end);
    let quoted = v.len() >= 2 && v.starts_with('"') && v.ends_with('"');
    let val = if quoted {
        let inner = &v[1..v.len() - 1];
        let mut s = String::new();
        let mut esc = false;
        for c in inner.chars() {
            if esc {
                s.push(c);
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else {
                s.push(c);
            }
        }
        s
    } else {
        v.to_string()
    };
    Some((k, ks, val, vs, quoted))
}

fn unknown_param(key: &str, span: Span, what: &str, known: &[&str]) -> Diagnostic {
    let mut d = Diagnostic::error(span, format!("`{key}` is not a param of {what}")).expected(known).found(format!("`{key}`"));
    if let Some(n) = crate::parse::nearest(key, known.iter().copied()) {
        d = d.help(format!("did you mean `{n}=`?"));
    }
    d
}

fn not_one_of(span: Span, what: &str, given: &str, list: &[&str]) -> Diagnostic {
    let mut d = Diagnostic::error(span, format!("`{given}` is not {what}")).expected(list).found(format!("`{given}`"));
    if let Some(n) = crate::parse::nearest(given, list.iter().copied()) {
        d = d.help(format!("did you mean `{n}`?"));
    } else {
        d = d.help(format!("one of {}", list.join(", ")));
    }
    d
}

/// A comma list `a,b,c` of a param's value, each item with its span: an empty item is skipped.
fn items(val: &str, vs: Span) -> Vec<(String, Span)> {
    let mut out = Vec::new();
    let mut off = 0;
    for piece in val.split(',') {
        let lead = piece.len() - piece.trim_start().len();
        let item = piece.trim();
        let from = vs.start + off + lead;
        off += piece.len() + 1;
        if !item.is_empty() {
            out.push((item.to_string(), Span::new(from, from + item.len())));
        }
    }
    out
}

fn bad_ref(span: Span, given: &str, what: &str) -> Diagnostic {
    let help = if given.starts_with("sha256:") {
        "a sha256 is `sha256:` and 64 lower-case hex digits (the audio file's content address)".to_string()
    } else if given.starts_with('z') {
        "a CID is `z` and 20 to 80 base58 characters (no 0, O, I or l): copy it from the program's page or `check`".to_string()
    } else {
        format!("{what}: a program's CID (z…) or audio's sha256:<64 hex>")
    };
    Diagnostic::error(span, format!("`{given}` is not {what}")).found(format!("`{given}`")).help(help)
}

fn read_root(value: &str, vspan: Span, diags: &mut Vec<Diagnostic>) -> Option<Root> {
    if value.is_empty() {
        diags.push(Diagnostic::error(vspan, "a root names where the tree starts").help("`#! root: <CID>` (a BeatScript program) or `#! root: ace prompt=\"…\"` (an ACE prompt)"));
        return None;
    }
    let toks = match tokens(value, vspan.start) {
        Ok(t) => t,
        Err(d) => {
            diags.push(d);
            return None;
        }
    };
    let head = &toks[0];
    if head.text != "ace" {
        if let Some(extra) = toks.get(1) {
            diags.push(Diagnostic::error(Span::new(extra.span.start, toks.last().unwrap().span.end), "a program root is its CID alone").help("`#! root: <CID>`; an ACE-prompt root is `#! root: ace prompt=\"…\"`"));
            return None;
        }
        if crate::stored::is_cid(&head.text) {
            return Some(Root::Program(head.text.clone()));
        }
        if head.text.starts_with("sha256:") {
            diags.push(Diagnostic::error(head.span, "a root is a BeatScript program or an ACE prompt, not audio").found(format!("`{}`", head.text)).help("name audio as a parent: `#! from: sha256:… kind=take`, under `#! root: ace prompt=\"…\"`"));
            return None;
        }
        diags.push(bad_ref(head.span, &head.text, "a root").help("`#! root: <CID>` (a BeatScript program) or `#! root: ace prompt=\"…\" model=… mode=make seed=…` (an ACE prompt)"));
        return None;
    }
    let mut a = AcePrompt { prompt: String::new(), model: None, mode: "make".into(), seed: None };
    let mut seen: Vec<&str> = Vec::new();
    let mut ok = true;
    for t in &toks[1..] {
        let Some((k, ks, val, vs, quoted)) = param(t) else {
            if t.text.starts_with('"') {
                diags.push(Diagnostic::error(t.span, "the prompt is a param here").found(t.text.clone()).help(format!("write prompt={}", t.text)));
            } else {
                diags.push(Diagnostic::error(t.span, format!("`{}` is not a param", t.text)).expected(&ROOT_PARAMS).help("an ACE root's params are key=value: prompt=\"…\" model=… mode=… seed=…"));
            }
            ok = false;
            continue;
        };
        let Some(&key) = ROOT_PARAMS.iter().find(|p| **p == k) else {
            diags.push(unknown_param(k, ks, "an ACE-prompt root", &ROOT_PARAMS));
            ok = false;
            continue;
        };
        if seen.contains(&key) {
            diags.push(Diagnostic::error(ks, format!("`{key}=` is given twice")).help("keep one"));
            ok = false;
            continue;
        }
        seen.push(key);
        match key {
            "prompt" => {
                if !quoted {
                    diags.push(Diagnostic::error(vs, "the prompt is a quoted string").found(val.clone()).help(format!("prompt=\"{val}\"")));
                    ok = false;
                } else if val.trim().is_empty() {
                    diags.push(Diagnostic::error(vs, "the prompt is empty").help("say what the model was asked for"));
                    ok = false;
                } else if val.chars().count() > crate::ace::MAX_PROMPT {
                    diags.push(Diagnostic::error(vs, format!("a prompt is at most {} characters", crate::ace::MAX_PROMPT)).help("as long as an `ace` sample's prompt can be"));
                    ok = false;
                } else {
                    a.prompt = val;
                }
            }
            "model" => {
                if val.is_empty() || !val.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b'/' | b'@')) {
                    diags.push(Diagnostic::error(vs, "a model is one word: letters, digits and . - _ / @").found(format!("`{val}`")).help("model=ace-step-1.5"));
                    ok = false;
                } else {
                    a.model = Some(val);
                }
            }
            "mode" => {
                let modes: Vec<&str> = ["make", "text2music"].into_iter().chain(crate::ace::MODES).collect();
                match modes.iter().find(|m| **m == val) {
                    Some(m) => a.mode = (*m).to_string(),
                    None => {
                        diags.push(not_one_of(vs, "an ACE mode", &val, &modes));
                        ok = false;
                    }
                }
            }
            "seed" => match val.parse::<u64>() {
                Ok(n) => a.seed = Some(n),
                Err(_) => {
                    diags.push(Diagnostic::error(vs, "a seed is a whole number, 0 or more").found(format!("`{val}`")).help("seed=7"));
                    ok = false;
                }
            },
            _ => unreachable!(),
        }
    }
    if !seen.contains(&"prompt") {
        if ok {
            diags.push(Diagnostic::error(head.span, "an ACE-prompt root says its prompt").help("`#! root: ace prompt=\"…\"`"));
        }
        return None;
    }
    ok.then_some(Root::Ace(a))
}

fn read_from(value: &str, vspan: Span, line: Span, diags: &mut Vec<Diagnostic>) -> Option<Parent> {
    if value.is_empty() {
        diags.push(Diagnostic::error(vspan, "a `from:` line names a parent").help("`#! from: <CID or sha256:…> kind=fork|take|split|cut|graft`"));
        return None;
    }
    let toks = match tokens(value, vspan.start) {
        Ok(t) => t,
        Err(d) => {
            diags.push(d);
            return None;
        }
    };
    let head = &toks[0];
    let mut ok = true;
    if !(crate::stored::is_cid(&head.text) || is_sha256(&head.text)) {
        diags.push(bad_ref(head.span, &head.text, "a parent"));
        ok = false;
    }
    let mut p = Parent { id: head.text.clone(), kind: String::new(), contributes: Vec::new(), stems: Vec::new(), of: None, verdict: None, span: line };
    let mut seen: Vec<&str> = Vec::new();
    let (mut kind_span, mut stem_span, mut of_span) = (None, None, None);
    for t in &toks[1..] {
        let Some((k, ks, val, vs, _)) = param(t) else {
            let d = if KINDS.contains(&t.text.as_str()) {
                Diagnostic::error(t.span, format!("the kind is a param: kind={}", t.text)).help(format!("write kind={}", t.text))
            } else {
                Diagnostic::error(t.span, format!("`{}` is not a param", t.text)).expected(&FROM_PARAMS).help("a `from:` line's params are key=value: kind=… contributes=…")
            };
            diags.push(d);
            ok = false;
            continue;
        };
        let Some(&key) = FROM_PARAMS.iter().find(|x| **x == k) else {
            diags.push(unknown_param(k, ks, "a `from:` line", &FROM_PARAMS));
            ok = false;
            continue;
        };
        if seen.contains(&key) {
            diags.push(Diagnostic::error(ks, format!("`{key}=` is given twice")).help(if key == "contributes" || key == "stem" { "list them in one, comma apart: contributes=stems,tempo" } else { "keep one" }));
            ok = false;
            continue;
        }
        seen.push(key);
        match key {
            "kind" => {
                kind_span = Some(vs);
                if val == "cross" {
                    diags.push(Diagnostic::error(vs, "a cross is not a kind of edge: it is a program with two or more parents").help("write one `#! from:` line for each parent, each with its own kind"));
                    ok = false;
                } else if let Some(k) = KINDS.iter().find(|k| **k == val) {
                    p.kind = (*k).to_string();
                } else {
                    diags.push(not_one_of(vs, "a kind of edge", &val, &KINDS));
                    ok = false;
                }
            }
            "contributes" => {
                for (it, sp) in items(&val, vs) {
                    match CONTRIBUTES.iter().find(|c| **c == it) {
                        Some(c) if p.contributes.iter().any(|x| x.as_str() == *c) => diags.push(Diagnostic::error(sp, format!("`{c}` is listed twice")).help("list it once")),
                        Some(c) => p.contributes.push((*c).to_string()),
                        None => {
                            diags.push(not_one_of(sp, "what a parent contributes", &it, &CONTRIBUTES));
                            ok = false;
                        }
                    }
                }
                if p.contributes.is_empty() && ok {
                    diags.push(Diagnostic::error(vs, "contributes= lists what the parent gives").expected(&CONTRIBUTES).help("contributes=stems,tempo"));
                    ok = false;
                }
            }
            "stem" => {
                stem_span = Some(vs);
                for (it, sp) in items(&val, vs) {
                    if !crate::ace::STEMS.contains(&it.as_str()) {
                        diags.push(not_one_of(sp, "a stem", &it, &crate::ace::STEMS));
                        ok = false;
                    } else if !p.stems.contains(&it) {
                        p.stems.push(it);
                    }
                }
            }
            "of" => {
                of_span = Some(vs);
                if is_sha256(&val) {
                    p.of = Some(val);
                } else {
                    diags.push(bad_ref(vs, &val, "a take").help("of= names the take a stem was split from: of=sha256:<64 hex>"));
                    ok = false;
                }
            }
            "verdict" => match VERDICTS.iter().find(|v| **v == val) {
                Some(v) => p.verdict = Some((*v).to_string()),
                None => {
                    diags.push(not_one_of(vs, "a verdict", &val, &VERDICTS));
                    ok = false;
                }
            },
            _ => unreachable!(),
        }
    }
    if !seen.contains(&"kind") {
        if ok {
            diags.push(Diagnostic::error(head.span, "say how the program grew from this parent").expected(&KINDS).help(format!("{} kind=fork (or take, split, cut, graft)", head.text)));
        }
        return None;
    }
    if !ok || p.kind.is_empty() {
        return None;
    }
    let audio = p.is_audio();
    // a take and a split stem are audio; a fork is of a program
    if matches!(p.kind.as_str(), "take" | "split") && !audio {
        diags.push(Diagnostic::error(kind_span.unwrap_or(head.span), format!("a {} is audio: its parent is a sha256", p.kind)).found(format!("`{}`", short(&p.id))).help("name the take or stem file: `#! from: sha256:… kind=take`; a program is a fork, cut or graft"));
        return None;
    }
    if p.kind == "fork" && audio {
        diags.push(Diagnostic::error(kind_span.unwrap_or(head.span), "a fork is of a program: its parent is a CID").help("audio is a take, a split or a cut: kind=take"));
        return None;
    }
    if let Some(sp) = stem_span.filter(|_| !audio) {
        diags.push(Diagnostic::error(sp, "stem= names the stems of audio, and this parent is a program").help("say what a program gives with contributes=parts"));
        return None;
    }
    if let Some(sp) = of_span.filter(|_| p.kind != "split") {
        diags.push(Diagnostic::error(sp, "of= names the take a split stem came from: it goes with kind=split").help("drop it, or write kind=split"));
        return None;
    }
    Some(p)
}

fn short(id: &str) -> String {
    djengine::rights::short_cid(id)
}

/// The lineage the text's header block says, and every problem with it (errors at the value they are about; a lineage line
/// below the header block is a warning: it is not read).
pub fn check(src: &str) -> (Lineage, Vec<Diagnostic>) {
    let mut out = Lineage::default();
    let mut diags = Vec::new();
    let mut ids: Vec<String> = Vec::new();
    let mut seen_variety = false;
    let mut seen_verdict = false;
    let mut edges = 0usize;
    for h in crate::linked::header_lines(src) {
        match h.key.as_str() {
            "root" | "from" => {
                if h.key == "from" && is_station_line(&h.value) {
                    continue;
                }
                edges += 1;
                if edges == MAX_EDGES + 1 {
                    diags.push(Diagnostic::error(h.line, format!("a program has at most {MAX_EDGES} `root:` and `from:` lines")).help("keep the parents it grew from most directly"));
                }
                if edges > MAX_EDGES {
                    continue;
                }
                if h.key == "root" {
                    if let Some(r) = read_root(&h.value, h.value_span, &mut diags) {
                        let id = r.id();
                        if out.roots.iter().any(|x| x.id() == id) {
                            diags.push(Diagnostic::error(h.line, "this root is named twice").help("keep one `#! root:` line for it"));
                        } else {
                            out.roots.push(r);
                        }
                    }
                } else if let Some(p) = read_from(&h.value, h.value_span, h.line, &mut diags) {
                    if ids.contains(&p.id) {
                        diags.push(Diagnostic::error(h.value_span, format!("`{}` is a parent already", short(&p.id))).help("one `#! from:` line a parent; list what it gives in contributes="));
                    } else {
                        ids.push(p.id.clone());
                        out.parents.push(p);
                    }
                }
            }
            "variety" => {
                if seen_variety {
                    diags.push(Diagnostic::error(h.line, "a program is in one variety").help("keep one `#! variety:` line"));
                    continue;
                }
                seen_variety = true;
                let v = h.value.trim();
                if v.is_empty() {
                    diags.push(Diagnostic::error(h.line, "a variety has a name").help("`#! variety: night`"));
                } else if v.chars().count() > MAX_VARIETY || v.chars().any(char::is_control) {
                    diags.push(Diagnostic::error(h.value_span, format!("a variety's name is at most {MAX_VARIETY} characters, on one line")).help("a short name: the line of leaves from one fork"));
                } else {
                    out.variety = Some(v.to_string());
                }
            }
            "verdict" => {
                if seen_verdict {
                    diags.push(Diagnostic::error(h.line, "a program has one verdict").help("keep one `#! verdict:` line"));
                    continue;
                }
                seen_verdict = true;
                match VERDICTS.iter().find(|v| **v == h.value) {
                    Some(v) => out.verdict = Some((*v).to_string()),
                    None => diags.push(not_one_of(if h.value.is_empty() { h.line } else { h.value_span }, "a verdict", &h.value, &VERDICTS)),
                }
            }
            other => {
                // a lineage key misspelt reads as some other header line and says nothing: say so
                if let Some(n) = misspelt(other) {
                    diags.push(Diagnostic::warning(h.line, format!("`#! {other}:` is not a header line this BeatScript reads")).help(format!("did you mean `#! {n}:`?")));
                }
            }
        }
    }
    // a lineage line after the program has begun is a comment, and says nothing: say so
    let end = crate::linked::header_end(src);
    let mut at = end;
    for raw in src[end..].split_inclusive('\n') {
        let start = at;
        at += raw.len();
        let t = raw.trim_end();
        let lead = t.len() - t.trim_start().len();
        if let Some((key, v)) = t.trim_start().strip_prefix("#!").and_then(|r| r.split_once(':')) {
            let key = key.trim();
            if KEYS.contains(&key) && !(key == "from" && is_station_line(v.trim())) {
                diags.push(
                    Diagnostic::warning(Span::new(start + lead, start + t.len()), format!("this `#! {key}:` line is not read: header lines are the first lines of the text")).help("move it to the top, above the program's first line"),
                );
            }
        }
    }
    (out, diags)
}

/// The lineage the header block says, read leniently: the well-formed lines only (what a store keeps).
pub fn read(src: &str) -> Lineage {
    check(src).0
}

/// The header keys other than lineage's that BeatScript or its hosts read: never taken for a misspelt lineage key.
const OTHER_KEYS: [&str; 22] = [
    "beatscript", "btw", "name", "genre", "tags", "license", "visibility", "author", "forked-from", "credit", "generator", "skip-test",
    "templates", "station", "stations", "seed", "seeds", "length", "witness", "edit", "edit-by", "album",
];

fn misspelt(key: &str) -> Option<&'static str> {
    let k = key.trim().to_ascii_lowercase();
    if k.is_empty() || OTHER_KEYS.contains(&k.as_str()) {
        return None;
    }
    match k.as_str() {
        "roots" | "tree" => return Some("root"),
        "parent" | "parents" | "forked_from" | "derived-from" | "grew-from" => return Some("from"),
        "varieties" | "variant" => return Some("variety"),
        "verdicts" | "rating" => return Some("verdict"),
        _ => {}
    }
    KEYS.iter().copied().find(|w| crate::parse::edit_distance(&k, w) == 1)
}

/// A warning for each program the lineage names (a root or a parent, by CID) that the host does not have: the tree cannot show
/// it until it is stored. Audio (`sha256:`) is never looked up: it is not kept where programs are. Nothing when the host has no
/// programs to look in.
pub fn not_here(src: &str, lineage: &Lineage, snippets: Option<&dyn crate::env::Snippets>) -> Vec<Diagnostic> {
    let Some(s) = snippets else { return Vec::new() };
    let mut out = Vec::new();
    let heads = crate::linked::header_lines(src);
    let line_of = |id: &str, key: &str| heads.iter().find(|h| h.key == key && h.value.split_whitespace().next() == Some(id)).map(|h| h.value_span);
    let mut seen = Vec::new();
    let ids = lineage
        .roots
        .iter()
        .filter_map(|r| match r {
            Root::Program(c) => Some((c.clone(), "root")),
            Root::Ace(_) => None,
        })
        .chain(lineage.parents.iter().filter(|p| !p.is_audio()).map(|p| (p.id.clone(), "from")));
    for (id, key) in ids {
        if seen.contains(&id) {
            continue;
        }
        seen.push(id.clone());
        if s.resolve(&id).map(|(c, _)| c == id).unwrap_or(false) {
            continue;
        }
        let at = line_of(&id, key).map(|sp| Span::new(sp.start, sp.start + id.len())).unwrap_or(Span::new(0, 0));
        out.push(
            Diagnostic::warning(at, format!("`{}` is an unknown origin: no program with that CID is here", short(&id)))
                .help("the lineage is kept as written; the tree shows the program once it is stored (share it first)"),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "z4EBG9j9np3XWihrjc8J6Pm3UaJtbMRqxCyT5QtXK87KVFexdQh";
    const B: &str = "z4EBG9jBATRr9XWGL7beKXF7dm5Je1rPzaSymt6pvg12kd1nqHf";

    fn sha(c: char) -> String {
        format!("sha256:{}", c.to_string().repeat(64))
    }

    fn errs(src: &str) -> Vec<String> {
        check(src).1.into_iter().filter(Diagnostic::is_error).map(|d| format!("{}..{} {}", d.span.start, d.span.end, d.message)).collect()
    }

    #[test]
    fn the_worked_example_reads() {
        let src = format!(
            "#! beatscript 2\n#! name: night market\n#! root: ace prompt=\"dusty breakbeat, warm \\\"rhodes\\\"\" model=ace-step-1.5 mode=make seed=7\n#! root: {A}\n\
             #! from: {} kind=split contributes=stems stem=drums of={}\n#! from: {A} kind=cut contributes=parts,tempo,key verdict=keep\n#! variety: night\n#! verdict: star\ntempo 120\n",
            sha('a'),
            sha('b')
        );
        let (l, d) = check(&src);
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(l.roots.len(), 2);
        let Root::Ace(a) = &l.roots[0] else { panic!() };
        assert_eq!(a.prompt, "dusty breakbeat, warm \"rhodes\"");
        assert_eq!((a.model.as_deref(), a.mode.as_str(), a.seed), (Some("ace-step-1.5"), "make", Some(7)));
        assert_eq!(a.canonical(), "ace prompt=\"dusty breakbeat, warm \\\"rhodes\\\"\" model=ace-step-1.5 mode=make seed=7");
        assert!(is_sha256(&a.id()));
        assert_eq!(l.roots[1], Root::Program(A.into()));
        assert_eq!(l.parents[0].kind, "split");
        assert_eq!(l.parents[0].stems, ["drums"]);
        assert_eq!(l.parents[0].of.as_deref(), Some(sha('b').as_str()));
        assert_eq!(l.parents[1].contributes, ["parts", "tempo", "key"]);
        assert_eq!(l.parents[1].verdict.as_deref(), Some("keep"));
        assert!(l.is_cross());
        assert_eq!((l.variety.as_deref(), l.verdict.as_deref()), (Some("night"), Some("star")));
        let j = l.to_json().js_stringified();
        assert!(j.contains("\"origin\":\"aceprompt\"") && j.contains("\"cross\":true"), "{j}");
    }

    #[test]
    fn the_prompt_sha256_is_the_ontologys() {
        // concept:example-prompt of the bitwrap ontology (ns/lineage.ttl): its ns:promptSha256
        let l = read("#! root: ace prompt=\"airy vocal chops, half-time, 140 bpm, F minor\" model=ace-step-v1-3.5b mode=text2music seed=7\n");
        assert_eq!(l.roots[0].id(), "sha256:a8cba2047adca42ab064dbc3a9d0740abdb69339b7380aaff7a15b51b3e0da6c");
    }

    #[test]
    fn the_same_prompt_is_the_same_root_whatever_the_spelling() {
        let one = read("#! root: ace prompt=\"x\" seed=3 mode=make\n");
        let two = read("#!   root:   ace   mode=make   seed=3   prompt=\"x\"\n");
        assert_eq!(one.roots[0].id(), two.roots[0].id());
        assert_ne!(one.roots[0].id(), read("#! root: ace prompt=\"x\" seed=4\n").roots[0].id());
    }

    #[test]
    fn errors_are_at_what_they_are_about() {
        // the value of `kind=` (bytes 2.. of the line: `#! from: A kind=` is 9 + 52 + 6)
        let src = format!("#! from: {A} kind=spork\n");
        let at = src.find("spork").unwrap();
        assert_eq!(errs(&src), [format!("{at}..{} `spork` is not a kind of edge", at + 5)]);
        let src = format!("#! from: {A} kind=fork contributes=stems,vibes\n");
        let at = src.find("vibes").unwrap();
        assert_eq!(errs(&src), [format!("{at}..{} `vibes` is not what a parent contributes", at + 5)]);
        let src = format!("#! from: {A} kind=fork colour=red\n");
        let at = src.find("colour").unwrap();
        assert_eq!(errs(&src), [format!("{at}..{} `colour` is not a param of a `from:` line", at + 6)]);
        assert_eq!(errs("#! from: zNOTaCID kind=fork\n"), ["9..17 `zNOTaCID` is not a parent"]);
        assert_eq!(errs("#! from: sha256:abc kind=take\n"), ["9..19 `sha256:abc` is not a parent"]);
        assert_eq!(errs("#! root: ace model=x\n"), ["9..12 an ACE-prompt root says its prompt"]);
        assert_eq!(errs("#! root: ace prompt=dusty\n"), ["20..25 the prompt is a quoted string"]);
        assert_eq!(errs("#! root: ace prompt=\"x\" mode=jam\n"), ["29..32 `jam` is not an ACE mode"]);
        assert_eq!(errs("#! root: ace prompt=\"x\" seed=-1\n"), ["29..31 a seed is a whole number, 0 or more"]);
        assert_eq!(errs("#! root: ace prompt=\"unclosed\n"), ["13..29 this string has no closing `\"`"]);
        assert_eq!(errs("#! verdict: drp\n"), ["12..15 `drp` is not a verdict"]);
        assert_eq!(errs(&format!("#! from: {A}\n")), [format!("9..{} say how the program grew from this parent", 9 + A.len())]);
    }

    #[test]
    fn kinds_fit_their_parents() {
        assert_eq!(errs(&format!("#! from: {A} kind=take\n")).len(), 1, "a take is audio");
        assert_eq!(errs(&format!("#! from: {} kind=fork\n", sha('c'))).len(), 1, "a fork is of a program");
        assert_eq!(errs(&format!("#! from: {A} kind=cut stem=drums\n")).len(), 1, "a program has no stems");
        assert_eq!(errs(&format!("#! from: {} kind=take of={}\n", sha('c'), sha('d'))).len(), 1, "of= goes with a split");
        assert_eq!(errs(&format!("#! from: {} kind=take stem=kazoo\n", sha('c'))).len(), 1);
        assert!(errs(&format!("#! from: {A} kind=cross\n"))[0].contains("a cross is not a kind of edge"));
        assert!(errs(&format!("#! from: {A} fork\n"))[0].contains("the kind is a param"));
        for k in ["fork", "cut", "graft"] {
            assert!(errs(&format!("#! from: {A} kind={k}\n")).is_empty(), "{k}");
        }
        for k in ["take", "split", "cut", "graft"] {
            assert!(errs(&format!("#! from: {} kind={k}\n", sha('e'))).is_empty(), "{k}");
        }
    }

    #[test]
    fn once_each() {
        assert_eq!(errs(&format!("#! from: {A} kind=fork\n#! from: {A} kind=cut\n")).len(), 1);
        assert_eq!(errs(&format!("#! root: {A}\n#! root: {A}\n")).len(), 1);
        assert_eq!(errs("#! variety: a\n#! variety: b\n").len(), 1);
        assert_eq!(errs("#! verdict: keep\n#! verdict: star\n").len(), 1);
        assert!(errs(&format!("#! from: {A} kind=fork\n#! from: {B} kind=graft\n")).is_empty(), "two parents: a cross");
    }

    #[test]
    fn station_lines_and_other_headers_are_left_alone() {
        let src = format!("#! station: {A} track 4\n#! from: next({B}) seed=+1\n#! name: x\n#! forked-from: {A}\n#! verdit: y\n");
        let (l, d) = check(&src);
        assert!(l.is_empty());
        // `verdit` is one letter from `verdict`: a warning, never an error
        assert_eq!(d.len(), 1);
        assert!(!d[0].is_error() && d[0].message.contains("`#! verdit:`"), "{d:?}");
    }

    #[test]
    fn below_the_header_block_a_lineage_line_is_not_read() {
        let src = format!("#! name: x\ntempo 120\n#! from: {A} kind=fork\n");
        let (l, d) = check(&src);
        assert!(l.is_empty());
        assert_eq!(d.len(), 1);
        assert!(!d[0].is_error() && d[0].message.contains("not read"));
    }

    #[test]
    fn an_unknown_origin_is_a_warning() {
        let s = crate::env::StaticSnippets { items: vec![("a".into(), A.into(), "tempo 120\n".into())], licenses: Vec::new() };
        let src = format!("#! root: {A}\n#! from: {B} kind=fork\n#! from: {} kind=take\n", sha('f'));
        let (l, _) = check(&src);
        let w = not_here(&src, &l, Some(&s));
        assert_eq!(w.len(), 1, "{w:?}");
        assert!(!w[0].is_error() && w[0].message.contains("unknown origin"));
        let at = src.find(&format!("from: {B}")).unwrap() + 6;
        assert_eq!((w[0].span.start, w[0].span.end), (at, at + B.len()));
        assert!(not_here(&src, &l, None).is_empty(), "a host with no programs says nothing");
    }
}
