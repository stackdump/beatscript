//! `write_eq(text, low, mid, high)`: the listener's EQ written into the program as `master: low`, `mid` and `high` (the editor's
//! "Write to code" button, site/web/js/listener-eq.js). An edit of the text, never a reprint: comments, headers, spacing and every
//! other line stay as they are.
//!
//! The rule is one sentence: each slider's dB is added to its band wherever the program sets it, and a band the program does not set
//! gets one new line. A plain value is moved, a ramp at both of its ends, an lfo at its center, so what the band did it still does,
//! that much higher or lower. A sum past -9 or +9 dB is held there and reported (`limited`). What the edit cannot reach (a value
//! made inside a `def` or a `repeat`, or in an imported snippet) is counted (`left`).
//!
//! What was written is not trusted: the new text is checked, and the bands it compiles to are compared with the ones wanted.

use djengine::json::JsonValue;
use djlive::ast::{Action, Body, Num, Stmt, StmtKind, Target};
use djlive::compile::{check_with, Compiled, Effect, MASTER_EQ_DB};
use djlive::diag::Span;
use djlive::shape::Motion;

use crate::report::obj;
use crate::snapshot::web_env;
use crate::utf16::Utf16Index;

const BANDS: [&str; 3] = ["low", "mid", "high"];
const KEYS: [&str; 3] = ["master_low", "master_mid", "master_high"];

/// A sum held at the end of the range.
#[derive(Clone, Debug, PartialEq)]
pub struct Limited {
    pub band: &'static str,
    pub wanted: f64,
    pub written: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Written {
    pub text: String,
    pub cid: String,
    pub limited: Vec<Limited>,
    /// How many values of a band moved by a slider are out of the edit's reach.
    pub left: usize,
    /// Bands that a held line (`for 2 bars: master: low 6db`) sets: when the hold ends the band goes to 0, not to its standing value.
    pub held: Vec<&'static str>,
}

/// Two decimals: a slider's half dB and whatever a person typed, with no float dust.
fn round(v: f64) -> f64 {
    let r = (v * 100.0).round() / 100.0;
    if r == 0.0 {
        0.0
    } else {
        r
    }
}

fn band_of(name: &str) -> Option<usize> {
    BANDS.iter().position(|b| *b == name)
}

struct Edits<'a> {
    src: &'a str,
    db: [f64; 3],
    /// (from, to, text), byte offsets, none overlapping.
    edits: Vec<(usize, usize, String)>,
    limited: Vec<Limited>,
    held: Vec<&'static str>,
    /// The band has a line that stands from the start of the program.
    stands: [bool; 3],
    /// The end of the last top-level master line.
    after: Option<usize>,
}

impl Edits<'_> {
    fn sum(&mut self, band: usize, was: f64) -> f64 {
        let wanted = round(was + self.db[band]);
        let written = wanted.clamp(-MASTER_EQ_DB, MASTER_EQ_DB);
        if written != wanted && !self.limited.iter().any(|l| l.band == BANDS[band] && l.wanted == wanted) {
            self.limited.push(Limited { band: BANDS[band], wanted, written });
        }
        written
    }

    /// Put the band's new value where `n` is written: its sign (outside the number's span) and its `db` with it.
    fn value(&mut self, band: usize, n: &Num, unit: &str) {
        let (mut from, mut to) = (n.span.start, n.span.end);
        let head = self.src[..from].trim_end_matches([' ', '\t']);
        if head.ends_with(['-', '+']) {
            from = head.len() - 1;
        }
        let rest = &self.src[to..];
        let word = rest.trim_start_matches([' ', '\t']);
        let gap = rest.len() - word.len();
        if word.get(..2).is_some_and(|w| w.eq_ignore_ascii_case("db")) && !word[2..].starts_with(|c: char| c.is_alphanumeric() || c == '_') {
            to += gap + 2;
        }
        let v = self.sum(band, n.value);
        self.edits.push((from, to, format!("{}{unit}", djlive::print::num(v))));
    }

    fn walk(&mut self, stmts: &[Stmt], top: bool) {
        for s in stmts {
            match &s.kind {
                StmtKind::Section(b) => self.walk(&b.body, false),
                StmtKind::Line(l) if matches!(l.target, Some((Target::Master, _))) => {
                    if top {
                        self.after = Some(s.span.end);
                    }
                    let Body::Action(a) = &l.body else { continue };
                    let (Action::Change { name, .. } | Action::Shaped { name, .. }) = a else { continue };
                    let Some(band) = band_of(&name.text) else { continue };
                    if top && l.when.is_none() && l.hold.is_none() && l.guard.is_none() {
                        self.stands[band] = true;
                    }
                    if self.db[band] == 0.0 {
                        continue;
                    }
                    if l.hold.is_some() && !self.held.contains(&BANDS[band]) {
                        self.held.push(BANDS[band]);
                    }
                    match a {
                        Action::Change { from, to, .. } => {
                            for n in [from, to].into_iter().flatten() {
                                self.value(band, n, "db");
                            }
                        }
                        Action::Shaped { motion: Motion::Ramp { from, to, .. }, .. } => {
                            self.value(band, from, "db");
                            self.value(band, to, "db");
                        }
                        Action::Shaped { motion: Motion::Lfo(lfo), .. } => match &lfo.center {
                            Some(c) => self.value(band, c, ""),
                            None => {
                                let v = self.sum(band, lfo.center_value());
                                self.edits.push((lfo.rate_span.end, lfo.rate_span.end, format!(" center={}", djlive::print::num(v))));
                            }
                        },
                        _ => {}
                    }
                }
                _ => {}
            }
        }
    }

    /// Where a new line goes: under the last master line, else under the settings the program opens with, else above its first
    /// statement (which is under its `#!` header and the comments that open it).
    fn new_lines(&mut self, stmts: &[Stmt]) {
        let lines: Vec<String> = (0..3).filter(|b| self.db[*b] != 0.0 && !self.stands[*b]).map(|b| format!("master: {} {}db", BANDS[b], djlive::print::num(self.db[b]))).collect();
        if lines.is_empty() {
            return;
        }
        let nl = if self.src.contains("\r\n") { "\r\n" } else { "\n" };
        let settings = stmts.iter().take_while(|s| matches!(s.kind, StmtKind::Setting(_))).last().map(|s| s.span.end);
        match self.after.or(settings) {
            Some(end) => {
                // the end of that line, past a comment on it
                let at = self.src[end..].find('\n').map_or(self.src.len(), |i| end + i);
                let at = if self.src[..at].ends_with('\r') { at - 1 } else { at };
                self.edits.push((at, at, lines.iter().map(|l| format!("{nl}{l}")).collect()));
            }
            None => {
                let at = stmts.first().map_or(self.src.len(), |s| self.src[..s.span.start].rfind('\n').map_or(0, |i| i + 1));
                self.edits.push((at, at, lines.iter().map(|l| format!("{l}{nl}")).collect()));
            }
        }
    }

    fn applied(&mut self) -> Option<String> {
        self.edits.sort_by_key(|e| (e.0, e.1));
        let mut out = String::with_capacity(self.src.len() + 64);
        let mut at = 0;
        for (from, to, text) in &self.edits {
            if *from < at {
                return None;
            }
            out.push_str(&self.src[at..*from]);
            out.push_str(text);
            at = *to;
        }
        out.push_str(&self.src[at..]);
        Some(out)
    }
}

/// What each band is set to, control by control: (band, the numbers).
fn bands_of(c: &Compiled) -> Vec<(usize, Vec<f64>)> {
    let key = |k: &str| KEYS.iter().position(|x| *x == k);
    let mut out = Vec::new();
    for ctl in &c.controls {
        match ctl.effect.base() {
            Effect::Calls(cs) => {
                for call in cs.iter().filter(|c| c.noun == "mixer") {
                    for (b, k) in KEYS.iter().enumerate() {
                        if let Some(v) = call.params.get(k).and_then(JsonValue::as_f64) {
                            out.push((b, vec![v]));
                        }
                    }
                }
            }
            Effect::Ramp(r) => out.extend(key(&r.field).map(|b| (b, vec![r.from, r.to]))),
            Effect::Lfo(l) => out.extend(key(&l.field).map(|b| (b, vec![l.center]))),
            _ => {}
        }
    }
    out
}

/// How many of a band's values stayed where they were instead of moving by `db`; None when one went anywhere else.
fn unmoved(was: &[&Vec<f64>], is: &[&Vec<f64>], db: f64) -> Option<usize> {
    let close = |a: &[f64], b: &[f64]| a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.006);
    if was.len() != is.len() {
        return None;
    }
    let mut left = 0;
    for (w, i) in was.iter().zip(is) {
        let want: Vec<f64> = w.iter().map(|v| round(v + db).clamp(-MASTER_EQ_DB, MASTER_EQ_DB)).collect();
        if close(i, &want) {
            continue;
        }
        if !close(i, w) {
            return None;
        }
        left += 1;
    }
    Some(left)
}

/// Write `db` (low, mid, high) into `text`. An error is a sentence for the person.
pub fn write_eq(text: &str, db: [f64; 3]) -> Result<Written, String> {
    if db.iter().any(|v| !v.is_finite()) {
        return Err("the EQ is not three numbers of dB".into());
    }
    let db = db.map(|v| round(v.clamp(-MASTER_EQ_DB, MASTER_EQ_DB)));
    if db == [0.0; 3] {
        return Err("The EQ is flat: there is nothing to write.".into());
    }
    let env = web_env().env();
    let Some(old) = check_with(text, &env).compiled else {
        return Err("The program has errors. Fix them first, then write the EQ.".into());
    };
    let parsed = djlive::parse::parse_with(text, &env);
    let stmts = &parsed.program.stmts;
    let mut e = Edits { src: text, db, edits: vec![], limited: vec![], held: vec![], stands: [false; 3], after: None };
    e.walk(stmts, true);
    e.new_lines(stmts);
    let no = || "The EQ cannot be written into this program.".to_string();
    let new_text = e.applied().ok_or_else(no)?;
    let new = check_with(&new_text, &env).compiled.ok_or_else(no)?;
    // what came out against what was wanted: every value of a moved band is its old one plus the slider, but for the new lines
    let (was, is) = (bands_of(&old), bands_of(&new));
    let mut left = 0;
    for b in 0..3 {
        let was: Vec<&Vec<f64>> = was.iter().filter(|x| x.0 == b).map(|x| &x.1).collect();
        let is: Vec<&Vec<f64>> = is.iter().filter(|x| x.0 == b).map(|x| &x.1).collect();
        left += if db[b] != 0.0 && !e.stands[b] {
            // the new line is one of them, wherever the program's order puts it
            (0..is.len()).filter(|i| *is[*i] == [db[b]]).filter_map(|i| unmoved(&was, &[&is[..i], &is[i + 1..]].concat(), db[b])).min()
        } else {
            unmoved(&was, &is, db[b])
        }
        .ok_or_else(no)?;
    }
    Ok(Written { text: new_text, cid: new.cid, limited: e.limited, left, held: e.held })
}

/// The one stretch that differs between two texts, as (from, to in `a`, what goes there), so that the editor applies it as one edit
/// and one undo takes it back.
fn one_edit(a: &str, b: &str) -> (Span, String) {
    let head: usize = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).map(|(x, _)| x.len_utf8()).sum();
    let tail: usize = a[head..].chars().rev().zip(b[head..].chars().rev()).take_while(|(x, y)| x == y).map(|(x, _)| x.len_utf8()).sum();
    (Span::new(head, a.len() - tail), b[head..b.len() - tail].to_string())
}

/// [`write_eq`] for the page: `{"ok": true, "text", "cid", "from16", "to16", "insert", "limited": [{"band","wanted","written"}],
/// "left", "held": [band]}` (`from16`, `to16`: UTF-16 offsets into `text` as given), or `{"ok": false, "error"}`.
pub fn write_eq_json(text: &str, low: f64, mid: f64, high: f64) -> String {
    let v = match write_eq(text, [low, mid, high]) {
        Err(e) => obj([("ok", JsonValue::Bool(false)), ("error", JsonValue::str(e))]),
        Ok(w) => {
            let ix = Utf16Index::new(text);
            let (at, insert) = one_edit(text, &w.text);
            obj([
                ("ok", JsonValue::Bool(true)),
                ("cid", JsonValue::str(w.cid)),
                ("from16", JsonValue::int(ix.at(at.start) as i64)),
                ("to16", JsonValue::int(ix.at(at.end) as i64)),
                ("insert", JsonValue::str(insert)),
                ("limited", JsonValue::Array(w.limited.iter().map(|l| obj([("band", JsonValue::str(l.band)), ("wanted", JsonValue::Number(l.wanted)), ("written", JsonValue::Number(l.written))])).collect())),
                ("left", JsonValue::int(w.left as i64)),
                ("held", crate::report::strs(w.held.iter().copied())),
                ("text", JsonValue::str(w.text)),
            ])
        }
    };
    v.js_stringified()
}
