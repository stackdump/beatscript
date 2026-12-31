//! A program's own knobs, and what comes after its last bar (docs/beatscript/ext-box.md).
//!
//! ```text
//! knob cutoff = 460 in 90..3400 exp
//! knob lap = 0 in 0..9999
//! next lap=+1
//! ```
//!
//! A `knob` is a `let` of one number that says how far it may go, and that the canonical text keeps by name: every use of the
//! name is a [`Tok::Knob`] to the parser, which arithmetic reads as the number and the printer writes as the name. Turning a
//! knob is changing the number in the text ([`turn`]) and nothing else, so what a box plays is always a program with a CID.
//! `next` steps one knob when the program has played its last bar ([`next_lap`]): the program after it is a function of the text.

use crate::ast::{SeedStep, StmtKind};
use crate::diag::{Diagnostic, Span};
use crate::lex::{Tok, Token};
use crate::parse::{Parsed, Parser};
use crate::print::num;

/// The most knobs a program declares.
pub const MAX_KNOBS: usize = 32;

/// `knob NAME = N in LO..HI [exp]`.
#[derive(Clone, Debug, PartialEq)]
pub struct KnobDecl {
    pub name: String,
    pub name_span: Span,
    pub value: f64,
    /// Where the number stands in the text (with its `-`): what a turn writes over.
    pub value_span: Span,
    pub range_span: Span,
    pub lo: f64,
    pub hi: f64,
    /// The dial goes by ratios (equal turns, equal ratios), not by differences. It changes no value.
    pub exp: bool,
}

/// `next NAME=+N`, `next NAME=~`.
#[derive(Clone, Debug, PartialEq)]
pub struct NextLap {
    pub name: String,
    pub name_span: Span,
    pub step: SeedStep,
}

impl KnobDecl {
    /// What is wrong with its range, if anything.
    pub fn check(&self) -> Option<Diagnostic> {
        let (lo, hi) = (num(self.lo), num(self.hi));
        if self.lo >= self.hi {
            return Some(Diagnostic::error(self.range_span, "a knob goes from a lower value to a higher one"));
        }
        if self.exp && self.lo <= 0.0 {
            return Some(Diagnostic::error(self.range_span, "an `exp` knob goes by ratios, so its lowest value is over 0"));
        }
        if !(self.lo..=self.hi).contains(&self.value) {
            return Some(Diagnostic::error(self.value_span, format!("{} is outside the knob's range, {lo}..{hi}", num(self.value))));
        }
        None
    }

    pub fn text(&self) -> String {
        format!("knob {} = {} in {}..{}{}", self.name, num(self.value), num(self.lo), num(self.hi), if self.exp { " exp" } else { "" })
    }

    /// `v` held to the knob's range, to the six decimals a number of the language has; a knob whose ends and value are whole
    /// stays whole.
    pub fn held(&self, v: f64) -> f64 {
        let v = if v.is_finite() { v } else { self.value };
        let whole = [self.value, self.lo, self.hi].iter().all(|x| x.fract() == 0.0);
        let v = if whole { v.round() } else { (v * 1e6).round() / 1e6 };
        // (no `-0`)
        v.clamp(self.lo, self.hi) + 0.0
    }

    /// Where the dial stands, 0..1.
    pub fn position(&self) -> f64 {
        self.position_of(self.value)
    }

    fn position_of(&self, v: f64) -> f64 {
        if self.exp {
            (v / self.lo).ln() / (self.hi / self.lo).ln()
        } else {
            (v - self.lo) / (self.hi - self.lo)
        }
    }

    /// The value with the dial at `p`, 0..1.
    pub fn at(&self, p: f64) -> f64 {
        let p = p.clamp(0.0, 1.0);
        self.held(if self.exp { self.lo * (self.hi / self.lo).powf(p) } else { self.lo + (self.hi - self.lo) * p })
    }

    /// The knob a step on: whole steps from its low end, round to it past the high one.
    fn stepped(&self, step: SeedStep) -> f64 {
        let steps = (self.hi - self.lo).floor() as u64 + 1;
        let at = (self.value - self.lo).round() as u64;
        let to = match step {
            SeedStep::By(n) => (at + u64::from(n)) % steps,
            SeedStep::Hash => {
                let mut of: Vec<i64> = self.name.bytes().map(i64::from).collect();
                of.push(at as i64);
                u64::from(crate::pattern::hash32(&of)) % steps
            }
        };
        self.held(self.lo + to as f64)
    }
}

impl NextLap {
    pub fn text(&self) -> String {
        match self.step {
            SeedStep::By(n) => format!("next {}=+{n}", self.name),
            SeedStep::Hash => format!("next {}=~", self.name),
        }
    }
}

/// The knobs a program declares, in order.
pub fn knobs(p: &Parsed) -> Vec<KnobDecl> {
    p.program.stmts.iter().filter_map(|s| if let StmtKind::Knob(k) = &s.kind { Some(k.clone()) } else { None }).collect()
}

/// What the program says comes after it.
pub fn next(p: &Parsed) -> Option<NextLap> {
    p.program.stmts.iter().find_map(|s| if let StmtKind::Next(n) = &s.kind { Some(n.clone()) } else { None })
}

/// The text with each named knob at a value (held to its range), canonical. An error: no such knob, or a text that does not read.
pub fn turn(text: &str, to: &[(&str, f64)]) -> Result<String, String> {
    let parsed = crate::parse::parse(text);
    if let Some(d) = parsed.diagnostics.iter().find(|d| d.is_error()) {
        return Err(d.message.clone());
    }
    let mut program = parsed.program;
    for (name, v) in to {
        let Some(k) = program.stmts.iter_mut().find_map(|s| match &mut s.kind {
            StmtKind::Knob(k) if k.name == *name => Some(k),
            _ => None,
        }) else {
            return Err(format!("this program has no knob `{name}`"));
        };
        k.value = k.held(*v);
    }
    Ok(crate::print::canonical(&program))
}

/// The program that comes after this one: its `next` knob a step on. None: it has no `next`.
pub fn next_lap(text: &str) -> Option<String> {
    let parsed = crate::parse::parse(text);
    let n = next(&parsed)?;
    let k = knobs(&parsed).into_iter().find(|k| k.name == n.name)?;
    turn(text, &[(&n.name, k.stepped(n.step))]).ok()
}

/// How often each knob is used in a text, for [`lost`].
fn uses(text: &str, names: &[String]) -> Vec<usize> {
    let toks = crate::parse::grammar_tokens(text);
    names.iter().map(|n| toks.iter().filter(|t| matches!(&t.tok, Tok::Knob { name, .. } if name == n)).count()).collect()
}

/// A knob whose name does not reach the canonical text everywhere it is written: turning it in the canonical text would not be
/// turning it in the program, so the place may not be driven by a knob. (The readers refuse the places they know; this is the net
/// under them.)
pub fn lost(src: &str, canonical: &str, decls: &[KnobDecl]) -> Option<Diagnostic> {
    let names: Vec<String> = decls.iter().map(|k| k.name.clone()).collect();
    let (was, is) = (uses(src, &names), uses(canonical, &names));
    let k = was.iter().zip(&is).position(|(a, b)| a != b)?;
    Some(Diagnostic::error(decls[k].name_span, format!("`{}` is used where a knob cannot be: the place takes a written number", names[k])).help("a knob goes where arithmetic does: `cutoff=NAME`, `tempo NAME`, `when NAME % 4 == 0`"))
}

/// The knob line at `toks[0]`, for the prepass: its name, its value and how many tokens it is.
pub(crate) fn declared(toks: &[Token]) -> Option<(String, Span, f64, usize)> {
    let (Tok::Word(w), Tok::Word(name), Tok::Eq) = (&toks.first()?.tok, &toks.get(1)?.tok, &toks.get(2)?.tok) else { return None };
    if w != "knob" {
        return None;
    }
    let (neg, at) = if toks.get(3)?.tok == Tok::Minus { (true, 4) } else { (false, 3) };
    let Tok::Num { value, .. } = toks.get(at)?.tok else { return None };
    let len = toks.iter().position(|t| matches!(t.tok, Tok::Newline | Tok::Eof)).unwrap_or(toks.len());
    Some((name.clone(), toks[1].span, if neg { -value } else { value }, len))
}

type R<T> = Result<T, Diagnostic>;

impl Parser<'_> {
    /// `knob NAME = N in LO..HI [exp]` (at the `knob`).
    pub(crate) fn knob_stmt(&mut self) -> R<KnobDecl> {
        self.bump();
        let name = self.word("a knob's name")?;
        self.expect(Tok::Eq, "`=`")?;
        let value = self.num_lit("the knob's value")?;
        self.expect_word("in")?;
        let lo = self.num_lit("the knob's lowest value")?;
        self.expect(Tok::DotDot, "`..`")?;
        let hi = self.num_lit("the knob's highest value")?;
        let exp = self.word_is("exp");
        if exp {
            self.bump();
        }
        Ok(KnobDecl { name: name.text, name_span: name.span, value: value.value, value_span: value.span, range_span: lo.span.to(hi.span), lo: lo.value, hi: hi.value, exp })
    }

    /// `next NAME=+N`, `next NAME=~` (at the `next`).
    pub(crate) fn next_stmt(&mut self) -> R<NextLap> {
        self.bump();
        let name = self.word("a knob's name")?;
        self.expect(Tok::Eq, "`=`")?;
        let step = match self.peek() {
            Tok::Tilde => {
                self.bump();
                SeedStep::Hash
            }
            Tok::Plus => {
                self.bump();
                let (n, sp) = self.int_lit("how far the knob goes")?;
                if n == 0 {
                    return Err(Diagnostic::error(sp, "`+0` steps nowhere").help(format!("next {}=+1; `loop` plays the same again", name.text)));
                }
                SeedStep::By(n)
            }
            _ => return Err(self.expected(&["`+`", "`~`"], &format!("a step is `{0}=+N` (count on) or `{0}=~` (a draw), found {1}", name.text, self.found()))),
        };
        Ok(NextLap { name: name.text, name_span: name.span, step })
    }

    /// The knob among the tokens read since `from`: a place that keeps only a number cannot take one.
    pub(crate) fn no_knob(&self, from: usize, what: &str) -> R<()> {
        match self.toks[from..self.at].iter().find_map(|t| if let Tok::Knob { name, .. } = &t.tok { Some((name, t.span)) } else { None }) {
            Some((name, span)) => Err(refused(name, span, what)),
            None => Ok(()),
        }
    }
}

pub(crate) fn refused(name: &str, span: Span, what: &str) -> Diagnostic {
    Diagnostic::error(span, format!("{what} is written out: the knob `{name}` cannot drive it")).help("a knob goes where arithmetic does: `cutoff=NAME`, `tempo NAME`, `when NAME % 4 == 0`")
}
