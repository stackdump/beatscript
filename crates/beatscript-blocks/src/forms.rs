//! The statement forms past v1's first cut, read into real pieces rather than raw text: `repeat`, `evolve` and its rules,
//! `mix` (a line or a block) and `duck`, the control deck (`control:` and its engine moves, `do` lines), `sing`, `assert`,
//! `wire`, `use`, `launch`, `start`, `emit`, `end at`/`end after`, `section ... from`, and the arrange forms (named, with
//! a `then`/`loop`/`end` tail, `arrange from`, `stack(...)` and `then(...)`). Like build.rs, the reading here is textual and
//! every piece is held to printing exactly the text it was made from (build.rs drops a piece that does not, and the line
//! stays raw), so nothing here can change a program.

use crate::api::FieldKind;
use crate::build::{child, glued, kw, split_top, split_top_word};
use crate::generated::PieceKind;
use crate::model::{piece_text, Dir, Seg, SegKind, Tree};
use crate::vocab;

/// A field that is a number when it reads as one (a numeric input), else text (an expression such as `0.4 + $i * 0.1`).
pub fn num(t: &mut Tree, nt: &'static str, s: &str) -> u32 {
    let kind = if s.parse::<f64>().is_ok() { FieldKind::Number } else { FieldKind::Text };
    t.field(nt, s, kind)
}

fn text(t: &mut Tree, nt: &'static str, s: &str) -> u32 {
    t.field(nt, s, FieldKind::Text)
}

fn name(t: &mut Tree, nt: &'static str, s: &str) -> Option<u32> {
    vocab::is_name(s).then(|| t.field(nt, s, FieldKind::Name))
}

fn deck(t: &mut Tree, s: &str) -> Option<u32> {
    vocab::is_deck(s).then(|| t.field("deck", s, FieldKind::Choice { options: crate::catalogue::words("deck") }))
}

fn role(t: &mut Tree, s: &str) -> Option<u32> {
    vocab::roles().contains(&s).then(|| t.field("role", s, FieldKind::Choice { options: crate::catalogue::words("role") }))
}

fn piece(t: &mut Tree, kind: PieceKind, nt: &'static str, segs: Vec<Seg>) -> u32 {
    let id = t.alloc(kind, nt);
    t.get_mut(id).segs = segs;
    id
}

/// `kw=` then its value, glued (`bars=2`, `attack=5ms`).
fn keyed(t: &mut Tree, nt: &'static str, tok: &str) -> Option<Vec<Seg>> {
    let (k, v) = tok.split_once('=')?;
    if !vocab::is_name(k) || v.is_empty() {
        return None;
    }
    let f = num(t, nt, v);
    Some(vec![kw(&format!("{k}=")), glued(SegKind::Child(f))])
}

/// `N bars`, `2 beats`, `1/2 bar`: a duration field.
fn dur(t: &mut Tree, s: &str) -> u32 {
    t.field("dur", s, FieldKind::Text)
}

// == one-line statements ==

/// `assert ...`: the claim as one field (it is an expression over the program).
pub fn assert(t: &mut Tree, code: &str) -> Option<u32> {
    let rest = code.strip_prefix("assert ")?;
    let f = text(t, "assert", rest);
    Some(piece(t, PieceKind::Assert, "assert", vec![kw("assert"), child(f)]))
}

/// `wire a.out -> b.chords`.
pub fn wire(t: &mut Tree, code: &str) -> Option<u32> {
    let (a, b) = code.strip_prefix("wire ")?.split_once(" -> ")?;
    if a.contains(' ') || b.contains(' ') {
        return None;
    }
    let (fa, fb) = (text(t, "port", a), text(t, "port", b));
    Some(piece(t, PieceKind::Wire, "wire", vec![kw("wire"), child(fa), kw("->"), child(fb)]))
}

/// `use restricted`, `use <source> as NAME`.
pub fn use_(t: &mut Tree, code: &str) -> Option<u32> {
    let rest = code.strip_prefix("use ")?;
    if rest == "restricted" {
        return Some(piece(t, PieceKind::Use, "use", vec![kw("use"), kw("restricted")]));
    }
    let (src, as_name) = rest.rsplit_once(" as ")?;
    let n = name(t, "NAME", as_name)?;
    let s = text(t, "use_source", src);
    Some(piece(t, PieceKind::Use, "use", vec![kw("use"), child(s), kw("as"), child(n)]))
}

/// `cue NAME.PLACE at bar 32 beat 2`, `cue NAME.PLACE at 86.077s`: a named place in an audio value or a sample.
pub fn cue(t: &mut Tree, code: &str) -> Option<u32> {
    let (what, at) = code.strip_prefix("cue ")?.split_once(" at ")?;
    let (of, place) = what.split_once('.')?;
    if !vocab::is_name(of) || !vocab::is_name(place) {
        return None;
    }
    let w = text(t, "cue", what);
    let p = text(t, "pos", at);
    Some(piece(t, PieceKind::Use, "cue", vec![kw("cue"), child(w), kw("at"), child(p)]))
}

/// `start NAME`.
pub fn start(t: &mut Tree, code: &str) -> Option<u32> {
    let n = name(t, "NAME", code.strip_prefix("start ")?)?;
    Some(piece(t, PieceKind::Start, "start", vec![kw("start"), child(n)]))
}

/// `launch NAME on pad(N) [next bar | next phrase [N]]`.
pub fn launch(t: &mut Tree, code: &str) -> Option<u32> {
    let rest = code.strip_prefix("launch ")?;
    let (n, rest) = rest.split_once(" on pad(")?;
    let (pad, tail) = rest.split_once(')')?;
    if pad.parse::<u32>().is_err() {
        return None;
    }
    let nid = name(t, "NAME", n)?;
    let pid = t.field("INT", pad, FieldKind::Number);
    let mut segs = vec![kw("launch"), child(nid), kw("on"), kw("pad("), glued(SegKind::Child(pid)), glued(SegKind::Kw(")".into()))];
    if !tail.is_empty() {
        let when = tail.strip_prefix(" next ")?;
        segs.push(kw("next"));
        segs.push(child(t.field("launch_when", when, FieldKind::Choice { options: ["bar", "phrase", "phrase 8", "phrase 16", "phrase 32"].iter().map(|s| s.to_string()).collect() })));
    }
    Some(piece(t, PieceKind::Launch, "launch", segs))
}

/// `end at bar N`, `end after NAME`.
pub fn end(t: &mut Tree, code: &str) -> Option<u32> {
    let rest = code.strip_prefix("end ")?;
    let segs = if let Some(n) = rest.strip_prefix("at bar ") {
        n.parse::<u32>().ok()?;
        vec![kw("end"), kw("at"), kw("bar"), child(t.field("INT", n, FieldKind::Number))]
    } else {
        let n = name(t, "sexpr", rest.strip_prefix("after ")?)?;
        vec![kw("end"), kw("after"), child(n)]
    };
    Some(piece(t, PieceKind::End, "end", segs))
}

/// `section NAME from <ref>`: a section whose music comes from elsewhere.
pub fn section_from(t: &mut Tree, code: &str) -> Option<u32> {
    let (n, r) = code.strip_prefix("section ")?.split_once(" from ")?;
    let nid = name(t, "NAME", n)?;
    let rid = text(t, "ref", r);
    Some(piece(t, PieceKind::Section, "section", vec![kw("section"), child(nid), kw("from"), child(rid)]))
}

/// `emit [type | out] tokens`: what a def's out port carries.
pub fn emit(t: &mut Tree, code: &str) -> Option<u32> {
    const TYPES: &[&str] = &["chords", "key", "bass", "melody", "drums", "rhythm", "bars", "tempo", "pattern", "out"];
    let rest = code.strip_prefix("emit ")?;
    let mut segs = vec![kw("emit")];
    let body = match rest.split_once(' ') {
        Some((w, more)) if TYPES.contains(&w) => {
            segs.push(child(t.field("type", w, FieldKind::Choice { options: TYPES.iter().map(|s| s.to_string()).collect() })));
            more
        }
        _ => rest,
    };
    segs.push(child(text(t, "tokens", body)));
    Some(piece(t, PieceKind::Emit, "emit", segs))
}

/// `arrange ...`: the names in order (`stack(...)`, `then(...)` as pieces), a named arrangement with its tail, or
/// `arrange from <seed | template | gen>`.
pub fn arrange(t: &mut Tree, code: &str) -> Option<u32> {
    let rest = code.strip_prefix("arrange ")?;
    if let Some(src) = rest.strip_prefix("from ") {
        let f = text(t, "ref", src);
        return Some(piece(t, PieceKind::Arrange, "arrange", vec![kw("arrange"), kw("from"), child(f)]));
    }
    let mut segs = vec![kw("arrange")];
    let mut toks = split_top(rest, " ");
    let named = toks.first().is_some_and(|w| w.ends_with(':') && vocab::is_name(w.trim_end_matches(':')));
    if named {
        let n = name(t, "NAME", toks[0].trim_end_matches(':'))?;
        segs.push(child(n));
        segs.push(glued(SegKind::Kw(":".into())));
        toks.remove(0);
    }
    // the tail (only after a name): then NAME | loop [N] | end
    let cut = toks.iter().position(|w| matches!(*w, "then" | "loop" | "end")).unwrap_or(toks.len());
    let (items, tail) = toks.split_at(cut);
    if items.is_empty() || (!tail.is_empty() && !named) {
        return None;
    }
    let mut ids = Vec::new();
    for s in items {
        ids.push(sexpr(t, s)?);
    }
    segs.push(Seg { sp: true, kind: SegKind::List { items: ids, sep: " ".into(), accepts: "sexpr", dir: Dir::Row } });
    match tail {
        [] => {}
        ["end"] => segs.push(kw("end")),
        ["loop"] => segs.push(kw("loop")),
        ["loop", n] if n.parse::<u32>().is_ok() => {
            segs.push(kw("loop"));
            segs.push(child(t.field("INT", n, FieldKind::Number)));
        }
        ["then", n] => {
            segs.push(kw("then"));
            segs.push(child(name(t, "NAME", n)?));
        }
        _ => return None,
    }
    Some(piece(t, PieceKind::Arrange, "arrange", segs))
}

/// One sexpr: a section's name, or `stack(...)` / `then(...)` of sexprs.
pub fn sexpr(t: &mut Tree, s: &str) -> Option<u32> {
    for f in ["stack", "then"] {
        if let Some(inner) = s.strip_prefix(f).and_then(|r| r.strip_prefix('(')).and_then(|r| r.strip_suffix(')')) {
            let mut items = Vec::new();
            for a in split_top(inner, ", ") {
                items.push(sexpr(t, a)?);
            }
            let id = piece(t, PieceKind::Combine, "sexpr", vec![glued(SegKind::Kw(format!("{f}("))), glued(SegKind::List { items, sep: ", ".into(), accepts: "sexpr", dir: Dir::Row }), glued(SegKind::Kw(")".into()))]);
            return (piece_text(t, id) == s).then_some(id);
        }
    }
    if matches!(s, "from" | "then" | "loop" | "end") {
        return None;
    }
    name(t, "sexpr", s)
}

// == the control deck, mix, duck, do, sing ==

/// A change: a value, a ramp (`a -> b over 4 bars [shape]`) or an lfo.
pub fn change(t: &mut Tree, nt: &'static str, c: &str) -> Option<Vec<Seg>> {
    if c.starts_with("lfo ") {
        return Some(vec![child(t.field("lfo", c, FieldKind::Text))]);
    }
    Some(match c.split_once(" -> ") {
        None => vec![child(num(t, nt, c))],
        Some((from, more)) => {
            let mut segs = vec![child(num(t, nt, from)), kw("->")];
            segs.extend(ramp_tail(t, more)?);
            segs
        }
    })
}

/// `B over 8 bars [shape]`.
fn ramp_tail(t: &mut Tree, s: &str) -> Option<Vec<Seg>> {
    let (to, rest) = s.split_once(" over ")?;
    let w: Vec<&str> = rest.split(' ').collect();
    let (d, shape): (String, Option<String>) = match w.as_slice() {
        [n, u] => (format!("{n} {u}"), None),
        [n, u, sh] if vocab::shapes().contains(sh) => (format!("{n} {u}"), Some(sh.to_string())),
        [n, u, "step", k] if k.parse::<u32>().is_ok() => (format!("{n} {u}"), Some(format!("step {k}"))),
        _ => return None,
    };
    let mut segs = vec![child(num(t, "value", to)), kw("over"), child(dur(t, &d))];
    if let Some(sh) = shape {
        segs.push(child(t.field("shape", &sh, FieldKind::Choice { options: crate::catalogue::words("shape") })));
    }
    Some(segs)
}

/// The actions v1's control() does not read, after the target (or with none): engine moves, `do`, `duck`, `mix`, `sing`.
/// `control_deck`: after `control:`, where any registry word is a `do` line.
pub fn more_action(t: &mut Tree, action: &str, control_deck: bool) -> Option<Vec<Seg>> {
    const MOVES: &[&str] = &["filter_exit", "echo_out", "loop_roll", "bass_swap", "phrase_sync", "vocoder_handoff"];
    let w: Vec<&str> = action.split(' ').collect();
    let first = *w.first()?;
    let mut segs = Vec::new();
    match first {
        "crossfader" => {
            segs.push(kw("crossfader"));
            segs.extend(change(t, "value", action.strip_prefix("crossfader ")?)?);
        }
        "tempo" => {
            segs.push(kw("tempo"));
            segs.extend(change(t, "tempo", action.strip_prefix("tempo ")?)?);
        }
        "move" if w.len() >= 4 && w[2] == "on" => {
            segs.push(kw("move"));
            segs.push(child(t.field("MOVE", w[1], FieldKind::Choice { options: MOVES.iter().map(|s| s.to_string()).collect() })));
            segs.push(kw("on"));
            segs.push(child(deck(t, w[3])?));
            match &w[4..] {
                [] => {}
                ["over", n, u] => {
                    segs.push(kw("over"));
                    segs.push(child(dur(t, &format!("{n} {u}"))));
                }
                _ => return None,
            }
        }
        "macro" | "macro@1" if w.len() >= 4 => {
            segs.push(kw(first));
            segs.push(child(name(t, "NAME", w[1])?));
            let mut i = 2;
            while i < w.len() {
                match w[i] {
                    "on" if i + 1 < w.len() => {
                        segs.push(kw("on"));
                        segs.push(child(deck(t, w[i + 1])?));
                        i += 2;
                    }
                    "over" if i + 2 < w.len() => {
                        segs.push(kw("over"));
                        segs.push(child(dur(t, &format!("{} {}", w[i + 1], w[i + 2]))));
                        i += 3;
                    }
                    _ => return None,
                }
            }
        }
        "swap" if w.get(1) == Some(&"pairs") => {
            segs.push(kw("swap"));
            segs.push(kw("pairs"));
            match &w[2..] {
                [] => {}
                ["with", m] => {
                    segs.push(kw("with"));
                    segs.push(child(t.field("MOVE", m, FieldKind::Choice { options: MOVES.iter().map(|s| s.to_string()).collect() })));
                }
                _ => return None,
            }
        }
        "duck" => segs = duck(t, action)?,
        "mix" => segs = mix_inline(t, action)?,
        "sing" => segs = sing(t, action)?,
        "do" => {
            segs.push(kw("do"));
            segs.push(child(text(t, "do", action.strip_prefix("do ")?)));
        }
        _ if control_deck => segs.push(child(text(t, "do", action))),
        // a registry noun said without `do` (`wheel play`, `freeze on deck=A`): the noun, then what it is told
        // (`key` is the program's key statement, read elsewhere)
        _ if first != "key" && djlive::parse::sugar_noun(first).is_some() => {
            segs.push(kw(first));
            if let Some(rest) = action.strip_prefix(first).and_then(|r| r.strip_prefix(' ')) {
                segs.push(child(text(t, "do", rest)));
            }
        }
        _ => return None,
    }
    Some(segs)
}

/// What an action past the common ones is told (vocab::is_told_action): a word of the grammar's own set (`comp on`,
/// `tilt dark`, `resonator bell`), a change (`trim 2.5db`, `tape 0 -> 0.3 over 8 bars`), or a resonator's knob and its change.
pub fn told_action(t: &mut Tree, word: &str, rest: &str) -> Option<Vec<Seg>> {
    let set = match word {
        "comp" => "action#on",
        "tilt" => "action#dark",
        "resonator" => "action#string",
        _ => "",
    };
    let mut segs = vec![kw(word)];
    if word == "auto" {
        // the auto master: on, off, or the genre whose targets it aims at
        let names: Vec<String> = ["on", "off"].into_iter().chain(djengine::fx::master_targets::GENRES.iter().map(|g| g.name)).map(str::to_string).collect();
        if !names.iter().any(|n| n == rest) {
            return None;
        }
        segs.push(child(t.field("told", rest, FieldKind::Choice { options: names })));
        return Some(segs);
    }
    if crate::catalogue::bare(set).contains(&rest) {
        segs.push(child(t.field("told", rest, FieldKind::Choice { options: crate::catalogue::words(set) })));
        return Some(segs);
    }
    let mut rest = rest;
    if word == "resonator" {
        let (knob, more) = rest.split_once(' ')?;
        segs.push(child(text(t, "PITCH", knob)));
        rest = more;
    }
    segs.extend(change(t, "value", rest)?);
    Some(segs)
}

/// `clip NAME [hits] [crop=A..B] [gain=G] [fade=F] [route=R] [when guard]`, after `row:`: an audio placement on the loop row.
pub fn row_clip(t: &mut Tree, s: &str) -> Option<Vec<Seg>> {
    let (body, guard) = match split_top_word(s, " when ") {
        Some((a, g)) => (a, Some(g)),
        None => (s, None),
    };
    let toks = split_top(body, " ");
    if toks.len() < 2 || toks[0] != "clip" {
        return None;
    }
    let mut segs = vec![kw("row:"), kw("clip"), child(name(t, "NAME", toks[1])?)];
    let cut = toks[2..].iter().position(|w| w.contains('=')).map_or(toks.len(), |i| i + 2);
    if cut > 2 {
        segs.push(child(text(t, "hits", &toks[2..cut].join(" "))));
    }
    for tok in &toks[cut..] {
        segs.extend(keyed(t, "cparam", tok)?);
    }
    if let Some(g) = guard {
        segs.push(kw("when"));
        segs.push(child(text(t, "cguard", g)));
    }
    Some(segs)
}

/// `duck D under D.role Ndb [attack=T] [release=T]`.
fn duck(t: &mut Tree, s: &str) -> Option<Vec<Seg>> {
    let w: Vec<&str> = s.split(' ').collect();
    if w.len() < 5 || w[0] != "duck" || w[2] != "under" || !w[4].ends_with("db") {
        return None;
    }
    let mut segs = vec![kw("duck"), child(deck(t, w[1])?), kw("under"), child(text(t, "subject", w[3])), child(text(t, "db", w[4]))];
    for tok in &w[5..] {
        if !(tok.starts_with("attack=") || tok.starts_with("release=")) {
            return None;
        }
        segs.extend(keyed(t, "time", tok)?);
    }
    Some(segs)
}

/// `mix { item, item }` on one line.
fn mix_inline(t: &mut Tree, s: &str) -> Option<Vec<Seg>> {
    let inner = s.strip_prefix("mix { ")?.strip_suffix(" }")?;
    let mut items = Vec::new();
    for it in split_top(inner, ", ") {
        let segs = mix_item(t, it)?;
        items.push(piece(t, PieceKind::MixItem, "mixitem", segs));
    }
    Some(vec![kw("mix"), kw("{"), Seg { sp: true, kind: SegKind::List { items, sep: ", ".into(), accepts: "mixitem", dir: Dir::Row } }, kw("}")])
}

/// One mix item: `A level 0.8`, `B eq low -6 [db]`, `master level 0.9`, `A pan -0.3`.
pub fn mix_item(t: &mut Tree, s: &str) -> Option<Vec<Seg>> {
    if split_top(s, ", ").len() != 1 {
        return None;
    }
    let w: Vec<&str> = s.splitn(3, ' ').collect();
    if w.len() < 3 {
        return None;
    }
    let mut segs = vec![if w[0] == "master" { kw("master") } else { child(deck(t, w[0])?) }];
    let rest = match w[1] {
        "level" => w[2],
        "pan" if w[0] != "master" => w[2],
        "eq" if w[0] != "master" => {
            let (band, v) = w[2].split_once(' ')?;
            if !matches!(band, "low" | "mid" | "high") {
                return None;
            }
            segs.push(kw("eq"));
            segs.push(child(t.field("band", band, FieldKind::Choice { options: vec!["low".into(), "mid".into(), "high".into()] })));
            match v.strip_suffix(" db") {
                Some(n) => {
                    segs.push(child(num(t, "arith", n)));
                    segs.push(kw("db"));
                }
                None => segs.push(child(num(t, "arith", v))),
            }
            return Some(segs);
        }
        _ => return None,
    };
    segs.push(kw(w[1]));
    segs.push(child(num(t, "arith", rest)));
    Some(segs)
}

/// `sing <lyric | @phrase | name> on ROLE [bars=N] [key=K] [voice=V]`.
fn sing(t: &mut Tree, s: &str) -> Option<Vec<Seg>> {
    let toks = split_top(s, " ");
    if toks.len() < 4 || toks[0] != "sing" || toks[2] != "on" {
        return None;
    }
    let mut segs = vec![kw("sing"), child(text(t, "lyric", toks[1])), kw("on"), child(role(t, toks[3])?)];
    for tok in &toks[4..] {
        if !(tok.starts_with("bars=") || tok.starts_with("key=") || tok.starts_with("voice=")) {
            return None;
        }
        segs.extend(keyed(t, "pvalue", tok)?);
    }
    Some(segs)
}

// == blocks ==

/// The head of a block that build.rs's container() does not read, with what its body holds: `repeat`, `evolve`, a `mix`
/// block, `station`, and a def with ports. (kind, nt, segs before `{`, the body's slot type, how a body line reads: None
/// for statements).
pub type LineFn = fn(&mut Tree, &str) -> Option<u32>;

/// A repeat's count or bar span: written out, or a def's `$name` (filled in when the def is called).
fn is_count(s: &str) -> bool {
    s.parse::<u32>().is_ok() || s.strip_prefix('$').is_some_and(vocab::is_name)
}

fn count(t: &mut Tree, s: &str) -> u32 {
    t.field("INT", s, if s.starts_with('$') { FieldKind::Text } else { FieldKind::Number })
}

pub fn block_head(t: &mut Tree, head: &str) -> Option<(PieceKind, &'static str, Vec<Seg>, &'static str, Option<LineFn>)> {
    let w: Vec<&str> = head.split(' ').collect();
    match w.as_slice() {
        ["repeat", n] if is_count(n) => Some((PieceKind::Repeat, "repeat", vec![kw("repeat"), child(count(t, n))], "body_line", None)),
        ["repeat", n, "every", m, "bars"] if is_count(n) && is_count(m) => {
            let (a, b) = (count(t, n), count(t, m));
            Some((PieceKind::Repeat, "repeat", vec![kw("repeat"), child(a), kw("every"), child(b), kw("bars")], "body_line", None))
        }
        ["evolve", "every", n, "bars"] if n.parse::<u32>().is_ok() => {
            let a = t.field("INT", n, FieldKind::Number);
            Some((PieceKind::Evolve, "evolve", vec![kw("evolve"), kw("every"), child(a), kw("bars")], "rule", Some(rule)))
        }
        ["station"] => Some((PieceKind::Station, "station", vec![kw("station")], "station_line", Some(station_line))),
        ["arrange"] => Some((PieceKind::ArrangeBlock, "arrange_block", vec![kw("arrange")], "arr_gap", Some(arr_line))),
        ["arrange", n] if n.ends_with(':') && vocab::is_name(n.trim_end_matches(':')) => {
            let id = name(t, "NAME", n.trim_end_matches(':'))?;
            Some((PieceKind::ArrangeBlock, "arrange_block", vec![kw("arrange"), child(id), glued(SegKind::Kw(":".into()))], "arr_gap", Some(arr_line)))
        }
        _ if head == "mix" || head.ends_with(": mix") => {
            // `[timing:] [control:] mix {`
            let mut segs = Vec::new();
            let mut rest = head;
            if let Some((timing, after)) = split_top_word(rest, ": ") {
                if vocab::is_timing(timing) {
                    segs.push(child(t.field("timing", timing, FieldKind::Text)));
                    segs.push(glued(SegKind::Kw(":".into())));
                    rest = after;
                }
            }
            if let Some(r) = rest.strip_prefix("control: ") {
                segs.push(kw("control:"));
                rest = r;
            }
            if rest != "mix" {
                return None;
            }
            segs.push(kw("mix"));
            Some((PieceKind::Control, "headed", segs, "mixitem", Some(mix_line)))
        }
        _ if w[0] == "def" && (head.contains(" in: ") || head.contains(" out: ")) => def_ports(t, head).map(|segs| (PieceKind::Def, "def", segs, "def_line", None)),
        _ => None,
    }
}

/// `def name(params) [in: types] [out: types]`.
fn def_ports(t: &mut Tree, head: &str) -> Option<Vec<Seg>> {
    const TYPES: &[&str] = &["chords", "key", "bass", "melody", "drums", "rhythm", "bars", "tempo", "pattern"];
    let rest = head.strip_prefix("def ")?;
    let (n, more) = rest.split_once('(')?;
    let (params, ports) = more.split_once(')')?;
    let nid = name(t, "NAME", n)?;
    let mut ps = Vec::new();
    if !params.is_empty() {
        for p in params.split(", ") {
            ps.push(name(t, "NAME", p)?);
        }
    }
    let mut segs = vec![kw("def"), child(nid), glued(SegKind::Kw("(".into())), glued(SegKind::List { items: ps, sep: ", ".into(), accepts: "NAME", dir: Dir::Row }), glued(SegKind::Kw(")".into()))];
    let mut ports = ports;
    for dir in ["in", "out"] {
        let Some(r) = ports.strip_prefix(&format!(" {dir}: ")) else { continue };
        let (list, after) = match r.find(" out: ") {
            Some(i) if dir == "in" => (&r[..i], &r[i..]),
            _ => (r, ""),
        };
        let mut items = Vec::new();
        for ty in list.split(", ") {
            if !TYPES.contains(&ty) {
                return None;
            }
            items.push(t.field("type", ty, FieldKind::Choice { options: TYPES.iter().map(|s| s.to_string()).collect() }));
        }
        segs.push(kw(&format!("{dir}:")));
        segs.push(Seg { sp: true, kind: SegKind::List { items, sep: ", ".into(), accepts: "type", dir: Dir::Row } });
        ports = after;
    }
    ports.is_empty().then_some(segs)
}

/// An evolve rule (`bass: rotate <2 -4> | octave <1 0>`, `hihat: thin 0.07 seed=6 when gen % 7 == 6`, `deck A: ...`) or
/// its bound (`stop when gen >= 8`, `for 32 gens`).
pub fn rule(t: &mut Tree, code: &str) -> Option<u32> {
    if let Some(n) = code.strip_prefix("for ").and_then(|r| r.strip_suffix(" gens")) {
        n.parse::<u32>().ok()?;
        let f = t.field("INT", n, FieldKind::Number);
        return Some(piece(t, PieceKind::Rule, "bound", vec![kw("for"), child(f), kw("gens")]));
    }
    if let Some(c) = code.strip_prefix("stop when gen ") {
        let f = text(t, "cmp", c);
        return Some(piece(t, PieceKind::Rule, "bound", vec![kw("stop"), kw("when"), kw("gen"), child(f)]));
    }
    let (who, ops) = code.split_once(": ")?;
    let mut segs = if let Some(d) = who.strip_prefix("deck ") {
        vec![kw("deck"), child(deck(t, d)?), glued(SegKind::Kw(":".into()))]
    } else {
        vec![child(role(t, who)?), glued(SegKind::Kw(":".into()))]
    };
    let (ops, cond) = match ops.split_once(" when gen") {
        Some((a, b)) => (a, Some(b)),
        None => (ops, None),
    };
    let mut items = Vec::new();
    for o in split_top(ops, " | ") {
        items.push(op(t, o)?);
    }
    segs.push(Seg { sp: true, kind: SegKind::List { items, sep: " | ".into(), accepts: "op", dir: Dir::Row } });
    if let Some(c) = cond {
        segs.push(kw("when"));
        segs.push(kw("gen"));
        segs.push(child(text(t, "cmp", c.trim_start())));
    }
    Some(piece(t, PieceKind::Rule, "rule", segs))
}

/// One evolve op: its word, then what it takes (`rotate <2 -4>`, `thin 0.07 seed=6`, `reverse`).
fn op(t: &mut Tree, s: &str) -> Option<u32> {
    const OPS: &[&str] = &["rotate", "transpose", "octave", "invert", "reverse", "thin", "fill", "slow", "fast"];
    let (word, rest) = match s.split_once(' ') {
        Some((a, b)) => (a, Some(b)),
        None => (s, None),
    };
    if !OPS.contains(&word) {
        return None;
    }
    let mut segs = vec![kw(word)];
    if let Some(r) = rest {
        let (args, seed) = match r.rsplit_once(" seed=") {
            Some((a, sd)) => (Some(a), Some(sd)),
            None if r.starts_with("seed=") => (None, r.strip_prefix("seed=")),
            None => (Some(r), None),
        };
        if let Some(a) = args {
            segs.push(child(num(t, "NUMBER", a)));
        }
        if let Some(sd) = seed {
            segs.push(kw("seed="));
            segs.push(glued(SegKind::Child(t.field("INT", sd, FieldKind::Number))));
        }
    }
    let id = piece(t, PieceKind::Op, "op", segs);
    (piece_text(t, id) == s).then_some(id)
}

/// A mix block's line: its items, one or more (`A level 0.5, master level 0.9`).
fn mix_line(t: &mut Tree, code: &str) -> Option<u32> {
    let mut items = Vec::new();
    for it in split_top(code, ", ") {
        let segs = mix_item(t, it)?;
        items.push(piece(t, PieceKind::MixItem, "mixitem", segs));
    }
    Some(piece(t, PieceKind::MixLine, "mixitem", vec![Seg { sp: false, kind: SegKind::List { items, sep: ", ".into(), accepts: "mixitem", dir: Dir::Row } }]))
}

/// A station's line: `from gen ...`, `next seed=+1`, `forms a b c`.
fn station_line(t: &mut Tree, code: &str) -> Option<u32> {
    let (w, rest) = code.split_once(' ')?;
    if !matches!(w, "from" | "next" | "forms") {
        return None;
    }
    let f = text(t, if w == "from" { "gen" } else if w == "next" { "step" } else { "NAME" }, rest);
    Some(piece(t, PieceKind::Item, "station_line", vec![kw(w), child(f)]))
}

// == arrange mutations ==

/// A line of an arrange block's body: section names in order, or a mutation (`~ acid_a rot 2 | accent 0.2, hoov up 2`,
/// `@ hoov rev`, `~3 control off`).
pub fn arr_line(t: &mut Tree, code: &str) -> Option<u32> {
    if code.starts_with('~') || code.starts_with('@') {
        return mutation(t, code);
    }
    let mut items = Vec::new();
    for s in split_top(code, " ") {
        items.push(sexpr(t, s)?);
    }
    if items.is_empty() {
        return None;
    }
    let id = piece(t, PieceKind::ArrLine, "arr_gap", vec![Seg { sp: false, kind: SegKind::List { items, sep: " ".into(), accepts: "sexpr", dir: Dir::Row } }]);
    (piece_text(t, id) == code).then_some(id)
}

/// `~`/`@` [N], then a switch (`control [NAME] on|off`) or targets each with their ops (`target op | op, target op`).
fn mutation(t: &mut Tree, code: &str) -> Option<u32> {
    let (pre, rest) = code.split_once(' ')?;
    let (sym, n) = pre.split_at(1);
    let mut segs = vec![Seg { sp: false, kind: SegKind::Kw(sym.to_string()) }];
    if !n.is_empty() {
        n.parse::<u32>().ok()?;
        segs.push(glued(SegKind::Child(t.field("INT", n, FieldKind::Number))));
    }
    let w: Vec<&str> = rest.split(' ').collect();
    if w[0] == "control" {
        segs.push(kw("control"));
        let (who, onoff) = match w.as_slice() {
            ["control", v] => (None, *v),
            ["control", who, v] => (Some(*who), *v),
            _ => return None,
        };
        if let Some(who) = who {
            segs.push(child(name(t, "NAME", who)?));
        }
        if !matches!(onoff, "on" | "off") {
            return None;
        }
        segs.push(child(t.field("switch", onoff, FieldKind::Choice { options: vec!["on".into(), "off".into()] })));
    } else {
        for (i, clause) in split_top(rest, ", ").into_iter().enumerate() {
            let (target, ops) = clause.split_once(' ')?;
            if i > 0 {
                segs.push(glued(SegKind::Kw(",".into())));
            }
            segs.push(child(t.field("mut_target", target, FieldKind::Text)));
            let mut items = Vec::new();
            for o in split_top(ops, " | ") {
                items.push(mut_op(t, o)?);
            }
            segs.push(Seg { sp: true, kind: SegKind::List { items, sep: " | ".into(), accepts: "mut_op", dir: Dir::Row } });
        }
    }
    let id = piece(t, PieceKind::Mutation, "mutation", segs);
    (piece_text(t, id) == code).then_some(id)
}

/// One mutation operator: its word, then its arguments (numbers, or names such as `morph b 0.5`, `jux rev`).
fn mut_op(t: &mut Tree, s: &str) -> Option<u32> {
    let mut words = s.split(' ');
    let word = words.next()?;
    if !vocab::is_name(word) {
        return None;
    }
    let mut segs = vec![kw(word)];
    for a in words {
        let f = if a.parse::<f64>().is_ok() { num(t, "NUMBER", a) } else { name(t, "NAME", a)? };
        segs.push(child(f));
    }
    let id = piece(t, PieceKind::Op, "mut_op", segs);
    (piece_text(t, id) == s).then_some(id)
}

/// What follows an arrange block's `}`: `end`, `loop`, `loop N [then NAME... end]` (unnamed), or `then NAME`, `loop [N]`,
/// `end` (named). The pass count is a number field, the coda's sections a row of names.
pub fn arrange_foot(t: &mut Tree, tail: &str, named: bool) -> Option<Vec<Seg>> {
    let w: Vec<&str> = tail.split(' ').collect();
    let mut segs = Vec::new();
    match w.as_slice() {
        ["end"] => segs.push(kw("end")),
        ["loop"] => segs.push(kw("loop")),
        ["loop", n] if n.parse::<u32>().is_ok() => {
            segs.push(kw("loop"));
            segs.push(child(t.field("INT", n, FieldKind::Number)));
        }
        ["then", n] if named => {
            segs.push(kw("then"));
            segs.push(child(name(t, "NAME", n)?));
        }
        ["loop", n, "then", rest @ .., "end"] if !named && n.parse::<u32>().is_ok() => {
            segs.push(kw("loop"));
            segs.push(child(t.field("INT", n, FieldKind::Number)));
            segs.push(kw("then"));
            let mut items = Vec::new();
            for s in rest {
                items.push(sexpr(t, s)?);
            }
            segs.push(Seg { sp: true, kind: SegKind::List { items, sep: " ".into(), accepts: "sexpr", dir: Dir::Row } });
            segs.push(kw("end"));
        }
        _ => return None,
    }
    Some(segs)
}
