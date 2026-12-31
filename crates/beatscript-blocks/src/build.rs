//! Reading the formatter's text into pieces (model.rs says why nothing is lost). The reader here is textual and works on
//! the canonical layout: it never decides what a program *means*, only how its text splits into pieces, and every piece
//! it makes is held to printing exactly the text it was made from.

use crate::api::FieldKind;
use crate::generated::PieceKind;
use crate::model::{piece_text, Dir, Piece, Seg, SegKind, TopStack, Tree};
use crate::vocab;

/// One line of the text: its indentation, its code and its comment.
#[derive(Clone, Debug)]
struct SrcLine {
    text: String,
    indent: usize,
    code: String,
    comment: Option<String>,
}

/// How hard to try: `Full` models what v1 models; `FlatContainers` keeps sections and defs raw; `Chunks` keeps every
/// top-level chunk raw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Full,
    FlatContainers,
    Chunks,
}

/// The tree of `text` (formatted), in the first mode whose tree prints `text` exactly.
pub fn build(text: &str, comments: &[(usize, usize)]) -> Tree {
    for mode in [Mode::Full, Mode::FlatContainers, Mode::Chunks] {
        let t = build_mode(text, comments, mode);
        if crate::model::print(&t).0 == text {
            return t;
        }
    }
    // the last resort: the whole text one raw piece (it prints itself)
    let mut t = Tree::default();
    let id = t.alloc(PieceKind::Raw, "statement");
    let body = text.strip_suffix('\n').unwrap_or(text);
    t.get_mut(id).text = body.to_string();
    t.get_mut(id).field = Some(FieldKind::Text);
    t.stacks.push(TopStack { x: 0.0, y: 0.0, items: vec![id] });
    t
}

fn split_lines(text: &str, comments: &[(usize, usize)]) -> Vec<SrcLine> {
    let mut out = Vec::new();
    let mut at = 0;
    for raw in text.split_inclusive('\n') {
        let line = raw.strip_suffix('\n').unwrap_or(raw);
        let start = at;
        at += raw.len();
        let indent = line.len() - line.trim_start_matches(' ').len();
        // a comment that starts on this line, after its indentation
        let c = comments.iter().find(|(s, _)| *s >= start + indent && *s < start + line.len().max(indent) + 1 && *s <= start + line.len());
        let (code, comment) = match c {
            Some((s, _)) => {
                let off = s - start;
                (line[indent..off].trim_end().to_string(), Some(line[off..].to_string()))
            }
            None => (line[indent..].to_string(), None),
        };
        out.push(SrcLine { text: line.to_string(), indent, code, comment });
    }
    out
}

pub fn build_mode(text: &str, comments: &[(usize, usize)], mode: Mode) -> Tree {
    let lines = split_lines(text, comments);
    let mut t = Tree::default();
    let mut i = 0;
    while i < lines.len() && lines[i].indent == 0 && lines[i].code.is_empty() && lines[i].comment.as_deref().is_some_and(|c| c.starts_with("#!")) {
        let id = t.alloc(PieceKind::Header, "");
        t.get_mut(id).text = lines[i].text.clone();
        t.get_mut(id).field = Some(FieldKind::Text);
        t.headers.push(id);
        i += 1;
    }
    let end = lines.len();
    let items = block(&mut t, &lines, &mut i, end, 0, mode);
    t.stacks.push(TopStack { x: 0.0, y: 0.0, items });
    t
}

/// The statements of lines `[*i, end)` at `depth`.
fn block(t: &mut Tree, lines: &[SrcLine], i: &mut usize, end: usize, depth: usize, mode: Mode) -> Vec<u32> {
    let mut out = Vec::new();
    let mut blank = false;
    while *i < end {
        let l = &lines[*i];
        if l.text.trim().is_empty() {
            blank = true;
            *i += 1;
            continue;
        }
        let start = *i;
        let id = if l.code.is_empty() {
            // a comment on a line of its own
            *i += 1;
            let id = t.alloc(PieceKind::Comment, "statement");
            let p = t.get_mut(id);
            p.text = l.comment.clone().unwrap_or_default();
            p.field = Some(FieldKind::Text);
            id
        } else if l.code.ends_with('{') {
            // a block: to its `}` at the same indentation
            let close = (start + 1..end).find(|j| lines[*j].indent == l.indent && lines[*j].code.starts_with('}'));
            match close {
                Some(c) => {
                    *i = c + 1;
                    let tail_ok = lines[c].code == "}" || (lines[c].code.starts_with("} ") && l.code.starts_with("arrange"));
                    let modelled = if mode == Mode::Full && tail_ok { container(t, lines, start, c, depth, mode) } else { None };
                    modelled.unwrap_or_else(|| raw(t, lines, start, c + 1, depth))
                }
                None => {
                    *i = end;
                    raw(t, lines, start, end, depth)
                }
            }
        } else {
            // a statement, and the lines indented under it that go on with it
            let mut j = start + 1;
            while j < end && !lines[j].text.trim().is_empty() && lines[j].indent > l.indent {
                j += 1;
            }
            *i = j;
            if j > start + 1 || mode == Mode::Chunks {
                raw(t, lines, start, j, depth)
            } else {
                let made = statement(t, &l.code).filter(|id| {
                    t.get_mut(*id).comment = l.comment.clone();
                    let want = &l.text[l.indent..];
                    piece_text(t, *id) == want
                });
                made.unwrap_or_else(|| raw(t, lines, start, j, depth))
            }
        };
        if lines[start].indent != depth * 2 {
            // not where the canonical layout puts it: keep the lines as they are
            t.forget(id);
            let r = raw(t, lines, start, *i, 0);
            t.get_mut(r).text = lines[start..*i].iter().map(|l| l.text.clone()).collect::<Vec<_>>().join("\n");
            t.get_mut(r).blank_before = blank;
            out.push(r);
            blank = false;
            continue;
        }
        t.get_mut(id).blank_before = blank;
        blank = false;
        out.push(id);
    }
    out
}

/// A raw piece of lines `[from, to)`, indented relative to `depth`.
fn raw(t: &mut Tree, lines: &[SrcLine], from: usize, to: usize, depth: usize) -> u32 {
    let id = t.alloc(PieceKind::Raw, "statement");
    let pre = depth * 2;
    let text: Vec<String> = lines[from..to].iter().map(|l| if l.text.len() >= pre && l.text[..pre].trim().is_empty() { l.text[pre..].to_string() } else { l.text.trim_start().to_string() }).collect();
    let first = lines[from].code.split_whitespace().next().unwrap_or("");
    let p = t.get_mut(id);
    p.nt = vocab::statement_nt(first);
    p.text = text.join("\n");
    p.field = Some(FieldKind::Text);
    id
}

/// A section or a def, its body read as statements.
fn container(t: &mut Tree, lines: &[SrcLine], open: usize, close: usize, depth: usize, mode: Mode) -> Option<u32> {
    let head = lines[open].code.strip_suffix('{')?.trim_end();
    if let Some((kind, nt, mut segs, accepts, line_fn)) = crate::forms::block_head(t, head) {
        let mut j = open + 1;
        let body = match line_fn {
            None => block(t, lines, &mut j, close, depth + 1, mode),
            Some(f) => item_block(t, lines, open + 1, close, depth + 1, f)?,
        };
        segs.push(kw("{"));
        segs.push(Seg { sp: true, kind: SegKind::Stack { items: body, accepts } });
        let tail = lines[close].code.strip_prefix('}').unwrap_or("").trim();
        if !tail.is_empty() {
            if kind != PieceKind::ArrangeBlock {
                return None;
            }
            let named = matches!(segs.get(1).map(|s| &s.kind), Some(SegKind::Child(_)));
            segs.extend(crate::forms::arrange_foot(t, tail, named)?);
        }
        let id = t.alloc(kind, nt);
        let p = t.get_mut(id);
        p.segs = segs;
        p.comment = lines[open].comment.clone();
        p.close_comment = lines[close].comment.clone();
        return Some(id);
    }
    let w: Vec<&str> = head.split(' ').collect();
    let (kind, mut segs, accepts) = if w.len() == 4 && w[0] == "section" && w[3] == "bars" && vocab::is_name(w[1]) && w[2].parse::<u32>().is_ok() {
        let name = t.field("NAME", w[1], FieldKind::Name);
        let bars = t.field("INT", w[2], FieldKind::Number);
        (PieceKind::Section, vec![kw("section"), child(name), child(bars), kw("bars")], "line")
    } else if w[0] == "def" && head.ends_with(')') && !head.contains(" in:") && !head.contains(" out:") {
        let rest = head.strip_prefix("def ")?;
        let (name, params) = rest.split_once('(')?;
        if !vocab::is_name(name) {
            return None;
        }
        let params = params.strip_suffix(')')?;
        let nid = t.field("NAME", name, FieldKind::Name);
        let mut ps = Vec::new();
        if !params.is_empty() {
            for p in params.split(", ") {
                if !vocab::is_name(p) {
                    return None;
                }
                ps.push(t.field("NAME", p, FieldKind::Name));
            }
        }
        (
            PieceKind::Def,
            vec![kw("def"), child(nid), glued(SegKind::Kw("(".into())), glued(SegKind::List { items: ps, sep: ", ".into(), accepts: "NAME", dir: Dir::Row }), glued(SegKind::Kw(")".into()))],
            "def_line",
        )
    } else {
        return None;
    };
    let mut j = open + 1;
    let body = block(t, lines, &mut j, close, depth + 1, mode);
    segs.push(kw("{"));
    segs.push(Seg { sp: true, kind: SegKind::Stack { items: body, accepts } });
    let id = t.alloc(kind, kind.nonterminal());
    let p = t.get_mut(id);
    p.segs = segs;
    p.comment = lines[open].comment.clone();
    p.close_comment = lines[close].comment.clone();
    Some(id)
}

/// The lines of a block whose body is not statements (an evolve's rules, a mix's items, a station's lines), each read by
/// `f`; `None` when one does not read (the whole block is then raw).
fn item_block(t: &mut Tree, lines: &[SrcLine], from: usize, to: usize, depth: usize, f: crate::forms::LineFn) -> Option<Vec<u32>> {
    let mut out = Vec::new();
    let mut blank = false;
    for l in &lines[from..to] {
        if l.text.trim().is_empty() {
            blank = true;
            continue;
        }
        if l.indent != depth * 2 || l.code.ends_with('{') {
            return None;
        }
        let id = if l.code.is_empty() {
            let id = t.alloc(PieceKind::Comment, "statement");
            let p = t.get_mut(id);
            p.text = l.comment.clone().unwrap_or_default();
            p.field = Some(FieldKind::Text);
            id
        } else {
            let id = f(t, &l.code)?;
            t.get_mut(id).comment = l.comment.clone();
            if piece_text(t, id) != l.text[l.indent..] {
                return None;
            }
            id
        };
        t.get_mut(id).blank_before = blank;
        blank = false;
        out.push(id);
    }
    Some(out)
}

pub fn kw(s: &str) -> Seg {
    Seg { sp: true, kind: SegKind::Kw(s.to_string()) }
}
pub fn child(id: u32) -> Seg {
    Seg { sp: true, kind: SegKind::Child(id) }
}
pub fn glued(kind: SegKind) -> Seg {
    Seg { sp: false, kind }
}

/// One statement's code (one line, no comment), as a piece; `None` when v1 does not model it.
pub fn statement(t: &mut Tree, code: &str) -> Option<u32> {
    let first = code.split(' ').next().unwrap_or("");
    match first {
        "tempo" | "swing" | "key" => setting(t, code),
        "let" => let_(t, code),
        "knob" => knob(t, code),
        "next" => next(t, code),
        "arrange" => arrange(t, code).or_else(|| crate::forms::arrange(t, code)),
        "assert" => crate::forms::assert(t, code),
        "wire" => crate::forms::wire(t, code),
        "use" => crate::forms::use_(t, code),
        "cue" => crate::forms::cue(t, code),
        "start" => crate::forms::start(t, code),
        "launch" => crate::forms::launch(t, code),
        "emit" => crate::forms::emit(t, code),
        "section" => crate::forms::section_from(t, code),
        "end" if code != "end" => crate::forms::end(t, code),
        "end" | "loop" if code == first => {
            let k = if first == "end" { PieceKind::End } else { PieceKind::Loop };
            let id = t.alloc(k, k.nonterminal());
            t.get_mut(id).segs = vec![kw(first)];
            Some(id)
        }
        "deck" => deck_line(t, code).or_else(|| control(t, code)),
        _ => control(t, code).or_else(|| invoke(t, code)),
    }
}

fn setting(t: &mut Tree, code: &str) -> Option<u32> {
    let (word, rest) = code.split_once(' ')?;
    let segs = match word {
        "key" if !rest.contains(' ') => {
            let k = t.field("KEY", rest, FieldKind::Choice { options: vocab::keys() });
            vec![kw("key"), child(k)]
        }
        "swing" => {
            let v = t.field("arith", rest, FieldKind::Number);
            vec![kw("swing"), child(v)]
        }
        "tempo" => match rest.split_once(" -> ") {
            None => {
                let v = t.field("tempo", rest, FieldKind::Number);
                vec![kw("tempo"), child(v)]
            }
            Some((from, more)) => {
                let mut segs = vec![kw("tempo"), child(t.field("arith", from, FieldKind::Number)), kw("->")];
                segs.extend(ramp_tail(t, more)?);
                segs
            }
        },
        _ => return None,
    };
    let id = t.alloc(PieceKind::Setting, "setting");
    t.get_mut(id).segs = segs;
    Some(id)
}

/// `B over 8 bars [shape]`: the end of a ramp, after its `->`.
fn ramp_tail(t: &mut Tree, s: &str) -> Option<Vec<Seg>> {
    let (to, rest) = s.split_once(" over ")?;
    let w: Vec<&str> = rest.split(' ').collect();
    let (dur, shape): (String, Option<String>) = match w.as_slice() {
        [n, u] => (format!("{n} {u}"), None),
        [n, u, sh] if vocab::shapes().contains(sh) => (format!("{n} {u}"), Some(sh.to_string())),
        [n, u, "step", k] if k.parse::<u32>().is_ok() => (format!("{n} {u}"), Some(format!("step {k}"))),
        _ => return None,
    };
    let mut segs = vec![child(t.field("value", to, FieldKind::Number)), kw("over"), child(t.field("dur", &dur, FieldKind::Text))];
    if let Some(sh) = shape {
        segs.push(child(t.field("shape", &sh, FieldKind::Choice { options: crate::catalogue::words("shape") })));
    }
    Some(segs)
}

fn let_(t: &mut Tree, code: &str) -> Option<u32> {
    let rest = code.strip_prefix("let ")?;
    let (name, value) = rest.split_once(" = ")?;
    if !vocab::is_name(name) {
        return None;
    }
    let nid = t.field("NAME", name, FieldKind::Name);
    let v = if value.parse::<f64>().is_ok() || value.starts_with("stack(") || value.starts_with("then(") || value.starts_with("seed") || value.starts_with("gen") || value.contains('"') {
        t.field("TOKEN", value, FieldKind::Text)
    } else {
        pattern(t, value, "")?
    };
    let id = t.alloc(PieceKind::Let, "let");
    t.get_mut(id).segs = vec![kw("let"), child(nid), kw("="), child(v)];
    Some(id)
}

/// `knob NAME = N in LO..HI [exp]`.
fn knob(t: &mut Tree, code: &str) -> Option<u32> {
    let (name, rest) = code.strip_prefix("knob ")?.split_once(" = ")?;
    let (value, range) = rest.split_once(" in ")?;
    if !vocab::is_name(name) || !range.contains("..") {
        return None;
    }
    let fields = [t.field("NAME", name, FieldKind::Name), t.field("signed", value, FieldKind::Number), t.field("TOKEN", range, FieldKind::Text)];
    let id = t.alloc(PieceKind::Knob, "knob");
    t.get_mut(id).segs = vec![kw("knob"), child(fields[0]), kw("="), child(fields[1]), kw("in"), child(fields[2])];
    Some(id)
}

/// `next NAME=+N` or `next NAME=~`.
fn next(t: &mut Tree, code: &str) -> Option<u32> {
    let (name, step) = code.strip_prefix("next ")?.split_once('=')?;
    if !vocab::is_name(name) || step.contains(' ') {
        return None;
    }
    let fields = [t.field("NAME", name, FieldKind::Name), t.field("TOKEN", step, FieldKind::Text)];
    let id = t.alloc(PieceKind::Next, "next");
    t.get_mut(id).segs = vec![kw("next"), child(fields[0]), glued(SegKind::Kw("=".into())), glued(SegKind::Child(fields[1]))];
    Some(id)
}

fn arrange(t: &mut Tree, code: &str) -> Option<u32> {
    let rest = code.strip_prefix("arrange ")?;
    let names: Vec<&str> = rest.split(' ').collect();
    if names.is_empty() || !names.iter().all(|n| vocab::is_name(n) && !matches!(*n, "from" | "then" | "loop" | "end")) {
        return None;
    }
    let items = names.iter().map(|n| t.field("sexpr", n, FieldKind::Name)).collect();
    let id = t.alloc(PieceKind::Arrange, "arrange");
    t.get_mut(id).segs = vec![kw("arrange"), Seg { sp: true, kind: SegKind::List { items, sep: " ".into(), accepts: "sexpr", dir: Dir::Row } }];
    Some(id)
}

/// `deck A: part | part [when expr]`.
fn deck_line(t: &mut Tree, code: &str) -> Option<u32> {
    let rest = code.strip_prefix("deck ")?;
    let (deck, body) = rest.split_once(": ")?;
    if !vocab::is_deck(deck) {
        return None;
    }
    let first = body.split([' ', '/']).next().unwrap_or("");
    if !vocab::roles().contains(&first) && !body.starts_with("stack(") && !body.starts_with("then(") {
        return None;
    }
    let (parts_text, guard) = match split_top_word(body, " when ") {
        Some((a, b)) => (a, Some(b)),
        None => (body, None),
    };
    let mut parts = Vec::new();
    for p in split_top(parts_text, " | ") {
        parts.push(part(t, p)?);
    }
    let did = t.field("deck", deck, FieldKind::Choice { options: crate::catalogue::words("deck") });
    let mut segs = vec![kw("deck"), child(did), glued(SegKind::Kw(":".into())), Seg { sp: true, kind: SegKind::List { items: parts, sep: " | ".into(), accepts: "pitem", dir: Dir::Column } }];
    if let Some(g) = guard {
        segs.push(kw("when"));
        segs.push(child(t.field("guard", g, FieldKind::Text)));
    }
    let id = t.alloc(PieceKind::DeckLine, "headed");
    t.get_mut(id).segs = segs;
    Some(id)
}

/// One part: `role[/N] pattern params`, or a `stack(...)`/`then(...)` kept raw.
pub fn part(t: &mut Tree, s: &str) -> Option<u32> {
    if s.starts_with("stack(") || s.starts_with("then(") || s.contains("choose ") || s.contains('"') {
        let id = t.alloc(PieceKind::RawValue, "pitem");
        t.get_mut(id).text = s.to_string();
        t.get_mut(id).field = Some(FieldKind::Text);
        return Some(id);
    }
    let toks = split_top(s, " ");
    let (head, rest) = toks.split_first()?;
    let (role, cycle) = match head.split_once('/') {
        Some((r, n)) => (r, Some(n)),
        None => (*head, None),
    };
    if !vocab::roles().contains(&role) {
        return None;
    }
    // the params: from the end, while they look like one
    let mut n_params = 0;
    for tok in rest.iter().rev() {
        if vocab::is_param(tok) {
            n_params += 1;
        } else {
            break;
        }
    }
    let (pat, params) = rest.split_at(rest.len() - n_params);
    if pat.is_empty() {
        return None;
    }
    let rid = t.field("role", role, FieldKind::Choice { options: crate::catalogue::words("role") });
    let mut segs = vec![child(rid)];
    if let Some(n) = cycle {
        segs.push(glued(SegKind::Kw("/".into())));
        segs.push(glued(SegKind::Child(t.field("INT", n, FieldKind::Number))));
    }
    let pid = pattern(t, &pat.join(" "), role)?;
    segs.push(child(pid));
    let mut ps = Vec::new();
    for p in params {
        ps.push(param(t, p, role)?);
    }
    segs.push(Seg { sp: true, kind: SegKind::List { items: ps, sep: " ".into(), accepts: "param", dir: Dir::Row } });
    let id = t.alloc(PieceKind::Part, "part");
    t.get_mut(id).segs = segs;
    t.get_mut(id).role = role.to_string();
    Some(id)
}

pub fn param(t: &mut Tree, s: &str, role: &str) -> Option<u32> {
    let id = t.alloc(PieceKind::Param, "param");
    let segs = match s.split_once('=') {
        Some((name, value)) => {
            let kind = vocab::param_field(name, role);
            let v = t.field("pvalue", value, kind);
            vec![Seg { sp: false, kind: SegKind::Kw(format!("{name}=")) }, glued(SegKind::Child(v))]
        }
        None => vec![kw(s)],
    };
    t.get_mut(id).segs = segs;
    Some(id)
}

/// A pattern: its terms.
pub fn pattern(t: &mut Tree, s: &str, role: &str) -> Option<u32> {
    let mut items = Vec::new();
    for tok in split_top(s, " ") {
        items.push(term(t, tok, role)?);
    }
    if items.is_empty() {
        return None;
    }
    let id = t.alloc(PieceKind::Pattern, "pattern");
    t.get_mut(id).segs = vec![Seg { sp: false, kind: SegKind::List { items, sep: " ".into(), accepts: "term", dir: Dir::Row } }];
    t.get_mut(id).role = role.to_string();
    Some(id)
}

/// One term: a call, a `<...>` cycle, a `[...]` group (each with what is glued after it), or an atom as one field.
pub fn term(t: &mut Tree, s: &str, role: &str) -> Option<u32> {
    if let Some((inner, suffix)) = bracketed(s, '<', '>') {
        let pid = pattern(t, inner, role)?;
        let inner_list = std::mem::take(&mut t.get_mut(pid).segs);
        t.forget(pid);
        let id = t.alloc(PieceKind::Cycle, "atom");
        let mut segs = vec![Seg { sp: false, kind: SegKind::Kw("<".into()) }];
        segs.extend(inner_list.into_iter().map(|mut s| {
            s.sp = false;
            s
        }));
        segs.push(glued(SegKind::Kw(">".into())));
        let p = t.get_mut(id);
        p.segs = segs;
        p.suffix = suffix.to_string();
        p.role = role.to_string();
        return Some(id);
    }
    if let Some((inner, suffix)) = bracketed(s, '[', ']') {
        let mut pats = Vec::new();
        for p in split_top(inner, ", ") {
            pats.push(pattern(t, p, role)?);
        }
        let id = t.alloc(PieceKind::Group, "atom");
        let p = t.get_mut(id);
        p.segs = vec![glued(SegKind::Kw("[".into())), glued(SegKind::List { items: pats, sep: ", ".into(), accepts: "pattern", dir: Dir::Row }), glued(SegKind::Kw("]".into()))];
        p.suffix = suffix.to_string();
        p.role = role.to_string();
        return Some(id);
    }
    if let Some(open) = s.find('(') {
        let name = &s[..open];
        if vocab::is_name(name) && name != "deg" {
            let (inner, suffix) = bracketed(&s[open..], '(', ')')?;
            let mut args = Vec::new();
            if !inner.is_empty() {
                for a in split_top(inner, ", ") {
                    args.push(arg(t, a, role)?);
                }
            }
            let id = t.alloc(PieceKind::Call, "call");
            let p = t.get_mut(id);
            p.segs = vec![glued(SegKind::Kw(format!("{name}("))), glued(SegKind::List { items: args, sep: ", ".into(), accepts: "arg", dir: Dir::Row }), glued(SegKind::Kw(")".into()))];
            p.suffix = suffix.to_string();
            p.role = role.to_string();
            return Some(id);
        }
    }
    let kind = vocab::atom_field(role);
    let id = t.field("atom", s, kind);
    t.get_mut(id).role = role.to_string();
    Some(id)
}

fn arg(t: &mut Tree, s: &str, role: &str) -> Option<u32> {
    if s.starts_with('[') || (s.contains('(') && !s.starts_with('(') && !s.starts_with("deg(") && !s.contains('=')) || s.starts_with('<') {
        if let Some(id) = term(t, s, role) {
            if !matches!(t.get(id).kind, PieceKind::Field) {
                return Some(id);
            }
            t.forget(id);
        }
    }
    let kind = if s.parse::<f64>().is_ok() { FieldKind::Number } else { FieldKind::Text };
    Some(t.field("arg", s, kind))
}

/// `[timing:] (master | deck X): action change [when guard]`, the v1 actions; or `None`.
fn control(t: &mut Tree, code: &str) -> Option<u32> {
    let mut segs = Vec::new();
    let mut rest = code;
    // a timing, then a target, each optional: `[timing:] [master: | deck X: | control:] action`
    let starts_target = |r: &str| r.starts_with("row: ") || r.starts_with("master: ") || r.starts_with("control: ") || (r.starts_with("deck ") && r.split_once(": ").is_some_and(|(d, _)| vocab::is_deck(&d[5..])));
    let mut timed = false;
    if !starts_target(rest) {
        if let Some((timing, after)) = split_top_word(rest, ": ") {
            if vocab::is_timing(timing) {
                segs.push(Seg { sp: true, kind: SegKind::Child(t.field("timing", timing, FieldKind::Text)) });
                segs.push(glued(SegKind::Kw(":".into())));
                rest = after;
                timed = true;
            }
        }
    }
    if let Some(r) = rest.strip_prefix("row: ") {
        segs.extend(crate::forms::row_clip(t, r)?);
        let id = t.alloc(PieceKind::Control, "headed");
        t.get_mut(id).segs = segs;
        return Some(id);
    }
    let mut target = true;
    let mut on_deck = false;
    let mut control_deck = false;
    if let Some(r) = rest.strip_prefix("master: ") {
        segs.push(kw("master:"));
        rest = r;
    } else if let Some(r) = rest.strip_prefix("control: ") {
        segs.push(kw("control:"));
        rest = r;
        control_deck = true;
    } else if let Some((d, r)) = rest.strip_prefix("deck ").and_then(|x| x.split_once(": ")).filter(|(d, _)| vocab::is_deck(d)) {
        segs.push(kw("deck"));
        segs.push(child(t.field("deck", d, FieldKind::Choice { options: crate::catalogue::words("deck") })));
        segs.push(glued(SegKind::Kw(":".into())));
        rest = r;
        on_deck = true;
    } else {
        target = false;
    }
    let (action, guard) = match split_top_word(rest, " when ") {
        Some((a, g)) => (a, Some(g)),
        None => (rest, None),
    };
    // the engine moves, `do`, `duck`, `mix` and `sing` (forms.rs); with no timing and no target only these read here
    let more = if !target || control_deck || matches!(action.split(' ').next(), Some("sing" | "do" | "duck" | "mix" | "crossfader" | "move" | "swap")) {
        crate::forms::more_action(t, action, control_deck)
    } else {
        None
    };
    if let Some(m) = more {
        segs.extend(m);
        if let Some(g) = guard {
            segs.push(kw("when"));
            segs.push(child(t.field("cguard", g, FieldKind::Text)));
        }
        let id = t.alloc(PieceKind::Control, "headed");
        t.get_mut(id).segs = segs;
        return Some(id);
    }
    if !target && !timed || control_deck {
        return None;
    }
    let w: Vec<&str> = action.splitn(3, ' ').collect();
    let (words, change) = match w.as_slice() {
        ["filter", "off" | "open"] => (action.to_string(), None),
        ["filter", "lp" | "hp", c] => (format!("filter {}", w[1]), Some(*c)),
        [a, ..] if vocab::change_actions().contains(a) && w.len() >= 2 => (a.to_string(), Some(&action[a.len() + 1..])),
        [a] if vocab::bare_actions().contains(a) => (a.to_string(), None),
        // an action told something else (`trim 2.5db`, `comp on`, `resonator a2 0.45`), or a deck playing an audio value
        // (`eden vocals @verse`)
        [a, ..] if target && (vocab::is_told_action(a) && w.len() >= 2 || on_deck && vocab::is_name(a) && !vocab::is_reserved(a) && !vocab::is_told_action(a) && djlive::parse::sugar_noun(a).is_none()) => {
            if vocab::is_told_action(a) {
                segs.extend(crate::forms::told_action(t, a, &action[a.len() + 1..])?);
            } else {
                segs.push(child(t.field("play", action, FieldKind::Text)));
            }
            if let Some(g) = guard {
                segs.push(kw("when"));
                segs.push(child(t.field("cguard", g, FieldKind::Text)));
            }
            let id = t.alloc(PieceKind::Control, "headed");
            t.get_mut(id).segs = segs;
            return Some(id);
        }
        // a timed registry line with no target (`at bar 128: wheel level db=-8`): a `do` noun said without `do`
        [a, ..] if timed && !target && vocab::is_name(a) && !vocab::is_reserved(a) => {
            segs.push(child(t.field("do", action, FieldKind::Text)));
            if let Some(g) = guard {
                segs.push(kw("when"));
                segs.push(child(t.field("cguard", g, FieldKind::Text)));
            }
            let id = t.alloc(PieceKind::Control, "headed");
            t.get_mut(id).segs = segs;
            return Some(id);
        }
        _ => return None,
    };
    // the action's word is a picker over the grammar's own alternation (lp or hp, delay or reverb ...); the rest are labels
    let pick = |t: &mut Tree, w: &str, options: Vec<String>| child(t.field("action", w, FieldKind::Choice { options }));
    match words.split(' ').collect::<Vec<_>>().as_slice() {
        ["filter", w] if matches!(*w, "lp" | "hp") => {
            segs.push(kw("filter"));
            segs.push(pick(t, w, crate::catalogue::words("action#lp")));
        }
        ["filter", w] => {
            segs.push(kw("filter"));
            segs.push(pick(t, w, crate::catalogue::words("action#off")));
        }
        [w] if vocab::change_actions().contains(w) => segs.push(pick(t, w, vocab::change_actions().iter().map(|s| s.to_string()).collect())),
        [w] => segs.push(pick(t, w, vocab::bare_actions().iter().map(|s| s.to_string()).collect())),
        other => other.iter().for_each(|word| segs.push(kw(word))),
    }
    if let Some(c) = change {
        if c.starts_with("lfo ") {
            segs.push(child(t.field("lfo", c, FieldKind::Text)));
        } else {
            match c.split_once(" -> ") {
                None => segs.push(child(t.field("value", c, FieldKind::Number))),
                Some((from, more)) => {
                    segs.push(child(t.field("value", from, FieldKind::Number)));
                    segs.push(kw("->"));
                    segs.extend(ramp_tail(t, more)?);
                }
            }
        }
    }
    if let Some(g) = guard {
        segs.push(kw("when"));
        segs.push(child(t.field("cguard", g, FieldKind::Text)));
    }
    let id = t.alloc(PieceKind::Control, "headed");
    t.get_mut(id).segs = segs;
    Some(id)
}

/// `[timing:] name(args)`: a def's call.
fn invoke(t: &mut Tree, code: &str) -> Option<u32> {
    let mut segs = Vec::new();
    let mut rest = code;
    if let Some((timing, after)) = split_top_word(code, ": ") {
        if !vocab::is_timing(timing) {
            return None;
        }
        segs.push(child(t.field("timing", timing, FieldKind::Text)));
        segs.push(glued(SegKind::Kw(":".into())));
        rest = after;
    }
    let open = rest.find('(')?;
    let name = &rest[..open];
    if !vocab::is_name(name) || vocab::is_reserved(name) {
        return None;
    }
    let (inner, suffix) = bracketed(&rest[open..], '(', ')')?;
    if !suffix.is_empty() {
        return None;
    }
    let mut args = Vec::new();
    if !inner.is_empty() {
        for a in split_top(inner, ", ") {
            args.push(t.field("tokens", a, FieldKind::Text));
        }
    }
    segs.push(child(t.field("NAME", name, FieldKind::Name)));
    segs.push(glued(SegKind::Kw("(".into())));
    segs.push(glued(SegKind::List { items: args, sep: ", ".into(), accepts: "tokens", dir: Dir::Row }));
    segs.push(glued(SegKind::Kw(")".into())));
    let id = t.alloc(PieceKind::Invoke, "headed");
    t.get_mut(id).segs = segs;
    Some(id)
}

// == Splitting text at the top level of its brackets ==

/// Depth changes of a character: `( [ < {` open, `) ] > }` close (a `->` is no bracket).
fn depth_step(s: &[u8], i: usize) -> i32 {
    match s[i] {
        b'(' | b'[' | b'{' => 1,
        b')' | b']' | b'}' => -1,
        b'<' => 1,
        b'>' if i > 0 && s[i - 1] == b'-' => 0,
        b'>' => -1,
        _ => 0,
    }
}

/// `s` split at each `sep` outside brackets and strings.
pub fn split_top<'a>(s: &'a str, sep: &str) -> Vec<&'a str> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let (mut depth, mut start, mut i, mut quote) = (0i32, 0usize, 0usize, false);
    while i < b.len() {
        if b[i] == b'"' {
            quote = !quote;
        } else if !quote {
            if depth == 0 && b[i..].starts_with(sep.as_bytes()) {
                out.push(&s[start..i]);
                i += sep.len();
                start = i;
                continue;
            }
            depth += depth_step(b, i);
        }
        i += 1;
    }
    out.push(&s[start..]);
    out.retain(|x| !x.is_empty());
    out
}

/// `s` split at the first `sep` outside brackets.
pub fn split_top_word<'a>(s: &'a str, sep: &str) -> Option<(&'a str, &'a str)> {
    let parts = split_top(s, sep);
    if parts.len() < 2 {
        return None;
    }
    let first = parts[0];
    Some((first, &s[first.len() + sep.len()..]))
}

/// `(open inner close) suffix`: `s` starts with `open`, and its matching `close` is followed by `suffix` (no spaces).
fn bracketed(s: &str, open: char, close: char) -> Option<(&str, &str)> {
    if !s.starts_with(open) {
        return None;
    }
    let b = s.as_bytes();
    let mut depth = 0i32;
    for i in 0..b.len() {
        depth += depth_step(b, i);
        if depth == 0 {
            if b[i] as char != close {
                return None;
            }
            let suffix = &s[i + 1..];
            if suffix.contains(' ') || suffix.starts_with(['(', '[', '<']) {
                return None;
            }
            return Some((&s[1..i], suffix));
        }
    }
    None
}

impl Piece {
    /// Is it a leaf term the grid shows as one cell: a hit, a rest, a note, a degree or a Roman numeral, with its marks
    /// (`x!`, `c2^`, `x:3`), and not a let's name?
    pub fn is_cell(&self) -> bool {
        self.kind == PieceKind::Field && self.nt == "atom" && is_step(&self.text)
    }

    /// Is it a hit with nothing to say but that it is one (`x`, `x!`, `x.`)?
    pub fn is_plain_hit(&self) -> bool {
        let core = self.text.trim_end_matches(|c: char| "!^&.".contains(c));
        core == "x"
    }
}

/// One step of a pattern as the grid holds it.
pub fn is_step(s: &str) -> bool {
    if s.is_empty() || s.contains([' ', '(', '[', '<', '$', '*', '?']) {
        return false;
    }
    let core = s.split(':').next().unwrap_or("").trim_end_matches(|c: char| "!^&.".contains(c));
    core == "x" || core == "~" || (!core.is_empty() && core.chars().all(|c| c.is_ascii_digit())) || djlive::music::parse_note(core).is_some_and(|(_, o)| o.is_some()) || is_roman(core)
}

pub(crate) fn is_roman(s: &str) -> bool {
    let s = s.strip_prefix(['b', '#']).unwrap_or(s);
    let s = s.split('/').next().unwrap_or("");
    let n = s.chars().take_while(|c| "iIvV".contains(*c)).count();
    n > 0 && s[n..].chars().all(|c| c.is_ascii_digit() || c == '°' || c == '+')
}
