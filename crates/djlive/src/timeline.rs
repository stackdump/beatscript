//! The `timeline` report of `check`: a program as lanes and blocks, for a view that draws it (the booth's Timeline, a read-only
//! phone view). It is **derived**: a pure function of the lowered program and its text, never read back, so no program's CID, nets
//! or audio move for it. Everything a view needs to *edit* is here too: each block and chip carries the span of the text that
//! makes it, so an edit is a text patch at that span (docs/BEATSCRIPT.md, "The timeline report").
//!
//! ```text
//! lanes   [{id, target, role, inst, route, kind}]   kind: part | audio | control
//! blocks  [{lane, section, play, start, bars, line, col, end_line, end_col, span, text | let, params, sample, crop}]
//! chips   [{lane, section, play, start, bars?, every?, line, col, end_line, end_col, span, text, call}]
//! ```
//!
//! Bars are the song's, from 0, as `check`'s `sections` count them. A part is one block however many stretches the lowering cut
//! its section into (a placed part, F10 stacks): the stretches of one line that touch are joined again here.

use djengine::json::{JsonObject, JsonValue};

use crate::ast::*;
use crate::compile::Timing;
use crate::diag::{line_col, Span};
use crate::expand::{FlatLine, Lowered};
use crate::print;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Timeline {
    pub lanes: Vec<Lane>,
    pub blocks: Vec<Block>,
    pub chips: Vec<Chip>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lane {
    pub id: String,
    /// `A`, `B`, `row` (the loop row) or `control` / `master`.
    pub target: String,
    pub role: Option<String>,
    pub inst: Option<String>,
    /// `vocoder` / `vocoder:N` for an audio lane that is routed.
    pub route: Option<String>,
    pub kind: &'static str,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub lane: String,
    pub section: String,
    /// Which play of the arrangement it is in (0-based, in order).
    pub play: usize,
    pub start: u32,
    pub bars: u32,
    pub span: Span,
    /// The part as written (a direct part), or the call of a `let` / `def` that made it.
    pub text: String,
    pub is_let: bool,
    pub params: Vec<(String, String)>,
    pub sample: Option<String>,
    pub crop: Option<(i64, i64)>,
    /// A placed part (`at POS for DUR:`): its span was written, not the section's.
    pub placed: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Chip {
    pub lane: String,
    pub section: Option<String>,
    pub play: Option<usize>,
    pub start: f64,
    pub bars: Option<f64>,
    /// The report's `every`: the step in whole bars (a step finer than a bar is rounded up to 1).
    pub every: Option<u32>,
    /// The step of an `every`, exactly, in bars (`every 2 beats` is 0.5): what a view repeats the chip by. Not in the report.
    pub step: Option<f64>,
    /// How long a ramp on the line moves (`filter lp 300 -> 2k over 8 bars`), in bars: a view draws a chip with no `for` that
    /// long. Not in the report.
    pub over: Option<f64>,
    pub span: Span,
    pub text: String,
    /// The line's first word: `filter`, `vocoder`, `move`, `mute` ...
    pub call: String,
}

fn bar_of(t: Timing, seg_start: u32) -> (f64, Option<u32>) {
    match t {
        Timing::At(b) => (f64::from(b), None),
        Timing::AtPos(r) => (r.to_f64(), None),
        Timing::Now => (f64::from(seg_start), None),
        Timing::Every(n) => (f64::from(seg_start), Some(n)),
        Timing::EveryFrom(n, f) => (f64::from(f), Some(n)),
        Timing::NextMult(n) => (f64::from(n), None),
        Timing::EveryPos { step, from } => (from.to_f64(), Some(step.to_f64().ceil().max(1.0) as u32)),
    }
}

/// The step of an `every` exactly, in bars: `every 2 beats` is half a bar where [`bar_of`] (the report's `every`) says 1.
fn step_of(t: Timing) -> Option<f64> {
    match t {
        Timing::Every(n) | Timing::EveryFrom(n, _) => Some(f64::from(n)),
        Timing::EveryPos { step, .. } => Some(step.to_f64()),
        _ => None,
    }
}

/// How long the ramp a control line makes moves, in bars: `over 8 bars` of a change, a shaped ramp, a move, a macro, a `do` call
/// or a timed `tempo` curve. None for a line that does not ramp (or ramps over no time).
fn over_of(body: &Body) -> Option<f64> {
    let d = match body {
        Body::Action(Action::Move { over, .. } | Action::Change { over, .. } | Action::Macro { over, .. }) => over.as_ref().map(|(d, _)| *d),
        Body::Action(Action::Shaped { motion: crate::shape::Motion::Ramp { over, .. }, .. }) => Some(over.0),
        Body::Action(Action::Tempo(crate::tempo::TempoSpec::Ramp(r))) => Some(r.over),
        Body::Do(d) => d.over.as_ref().map(|(d, _)| *d),
        _ => None,
    }?;
    (!d.is_zero()).then(|| d.to_f64())
}

/// The span the view lights and patches for a flat line: the call that expanded it, outermost first (the text of the section), else
/// its own.
fn home(fl: &FlatLine, own: Span) -> (Span, bool) {
    match fl.via.last() {
        Some(s) => (*s, true),
        None => (own, false),
    }
}

pub fn build(lowered: &Lowered, src: &str) -> Timeline {
    let mut t = Timeline::default();
    // the plays: stretches that chain are one play
    let mut play: Option<usize> = None;
    let mut next_play = 0usize;
    for seg in &lowered.segments {
        let p = match (seg.chain, play) {
            (true, Some(p)) => p,
            _ => {
                let p = next_play;
                next_play += 1;
                p
            }
        };
        play = Some(p);
        for fl in &seg.lines {
            line_into(&mut t, fl, Some((&seg.name, p, seg.start, seg.bars)), 0, src);
        }
    }
    // the lines outside every section play the whole song: its bars, or where it ends (0 when it plays on with no end)
    let whole = lowered.segments.last().map(|s| s.start + s.bars).or(lowered.end).unwrap_or(0);
    for fl in &lowered.globals {
        line_into(&mut t, fl, None, whole, src);
    }
    // a deck plays one recording at a time: an audio block ends where the deck's next one starts (audio.rs)
    let audio: Vec<usize> = (0..t.blocks.len()).filter(|&i| t.lanes.iter().any(|l| l.id == t.blocks[i].lane && l.kind == "audio" && l.target != "row")).collect();
    for &i in &audio {
        let target = t.lanes.iter().find(|l| l.id == t.blocks[i].lane).map(|l| l.target.clone());
        let (start, end) = (t.blocks[i].start, t.blocks[i].start + t.blocks[i].bars);
        let next = audio
            .iter()
            .filter(|&&j| j != i && t.lanes.iter().find(|l| l.id == t.blocks[j].lane).map(|l| l.target.clone()) == target)
            .map(|&j| t.blocks[j].start)
            .filter(|&s| s > start && s < end)
            .min();
        if let Some(n) = next {
            t.blocks[i].bars = n - start;
        }
    }
    t
}

fn lane_of(t: &mut Timeline, id: String, target: &str, role: Option<&str>, inst: Option<String>, route: Option<String>, kind: &'static str) {
    match t.lanes.iter_mut().find(|l| l.id == id) {
        Some(l) => {
            if l.inst.is_none() {
                l.inst = inst;
            }
            if l.route.is_none() {
                l.route = route;
            }
        }
        None => t.lanes.push(Lane { id, target: target.to_string(), role: role.map(str::to_string), inst, route, kind }),
    }
}

fn line_into(t: &mut Timeline, fl: &FlatLine, at: Option<(&String, usize, u32, u32)>, whole: u32, src: &str) {
    let l = &fl.line;
    // the registry calls an audio line lowers to are drawn as that line (audio.rs)
    if fl.from_audio {
        return;
    }
    let (section, play, seg_start, seg_bars) = match at {
        Some((n, p, s, b)) => (Some(n.clone()), Some(p), s, Some(b)),
        None => (None, None, 0, Some(whole)),
    };
    match &l.body {
        Body::Audio(a) => {
            let Some((Target::Deck(d), _)) = &l.target else { return };
            if fl.phase.is_some() {
                return;
            }
            let id = format!("{}.{}", d.name(), a.name.text);
            lane_of(t, id.clone(), d.name(), None, None, None, "audio");
            let (start, _) = bar_of(fl.timing, seg_start);
            let start = start.max(0.0) as u32;
            let bars = fl.hold.and_then(|h| h.whole_bars()).or_else(|| seg_bars.map(|b| (seg_start + b).saturating_sub(start))).unwrap_or(0);
            let (span, _) = home(fl, fl.span);
            let mut params: Vec<(String, String)> = Vec::new();
            if !a.stems.is_empty() {
                params.push(("stems".into(), a.stems.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join("+")));
            }
            if let Some(c) = &a.cue {
                params.push(("cue".into(), c.text.clone()));
            }
            t.blocks.push(Block { lane: id, section: section.unwrap_or_default(), play: play.unwrap_or(0), start, bars, span, text: span.text(src).to_string(), is_let: false, params, sample: Some(a.name.text.clone()), crop: None, placed: l.when.is_some() });
        }
        Body::Parts(parts) => {
            let Some((Target::Deck(d), _)) = &l.target else { return };
            let placed = crate::placed::placement(fl).is_some();
            // a stretch is whole: a placed line's own `at`/`for` already cut the stretch to its span (placed.rs)
            let bars = seg_bars.unwrap_or(0);
            for p in parts.iter().filter(|p| !p.right) {
                let id = format!("{}.{}", d.name(), p.role.text);
                let inst = p.params.iter().find(|q| q.name.text == "inst").and_then(|q| if let ParamValue::Word(w) = &q.value { Some(w.text.clone()) } else { None });
                lane_of(t, id.clone(), d.name(), Some(&p.role.text), inst, None, "part");
                let (span, is_let) = {
                    let (s, via) = home(fl, p.span);
                    (s, via)
                };
                let text = span.text(src).to_string();
                let params: Vec<(String, String)> = p.params.iter().map(|q| (q.name.text.clone(), print::part_param(q).split_once('=').map_or(String::new(), |(_, v)| v.to_string()))).collect();
                // the stretches of one line that touch are one block
                if let Some(b) = t.blocks.iter_mut().rev().find(|b| b.lane == id && b.play == play.unwrap_or(usize::MAX) && b.span == span && b.start + b.bars == seg_start) {
                    b.bars += bars;
                    continue;
                }
                t.blocks.push(Block { lane: id, section: section.clone().unwrap_or_default(), play: play.unwrap_or(0), start: seg_start, bars, span, text, is_let, params, sample: None, crop: None, placed });
            }
        }
        Body::Action(Action::Clip(c)) if fl.phase.is_none() => {
            let id = format!("row.{}", c.name.text);
            let get = |k: &str| c.params.iter().find(|q| q.name.text == k);
            let route = get("route").and_then(|q| if let ParamValue::Word(w) = &q.value { Some(w.text.clone()) } else { None });
            let crop = get("crop").and_then(|q| if let ParamValue::Range(a, b) = &q.value { Some((a.value as i64, b.value as i64)) } else { None });
            lane_of(t, id.clone(), "row", Some(&c.name.text), None, route, "audio");
            let (start, _) = bar_of(fl.timing, seg_start);
            let start = start.max(0.0) as u32;
            let bars = fl.hold.and_then(|h| h.whole_bars()).or_else(|| seg_bars.map(|b| (seg_start + b).saturating_sub(start))).unwrap_or(0);
            let (span, _) = home(fl, fl.span);
            let params = c.params.iter().map(|q| (q.name.text.clone(), print::param(q).split_once('=').map_or(String::new(), |(_, v)| v.to_string()))).collect();
            t.blocks.push(Block { lane: id, section: section.unwrap_or_default(), play: play.unwrap_or(0), start, bars, span, text: span.text(src).to_string(), is_let: false, params, sample: Some(c.name.text.clone()), crop, placed: l.when.is_some() });
        }
        Body::Invoke(_) | Body::Sing(_) => {}
        _ => {
            // a control line: a chip, once (a carried copy of a stacked section was fired in the section's first stretch)
            if fl.phase.is_some() {
                return;
            }
            let lane = match &l.target {
                Some((Target::Deck(d), _)) => d.name().to_string(),
                Some((Target::Master, _)) => "master".to_string(),
                None => "control".to_string(),
            };
            lane_of(t, format!("ctl.{lane}"), &lane, None, None, None, "control");
            let (start, every) = bar_of(fl.timing, seg_start);
            let bars = fl.hold.map(|h| h.to_f64());
            let (span, _) = home(fl, fl.span);
            let text = print::line(l);
            let call = l.body.call_name().map(str::to_string).unwrap_or_else(|| text.split_whitespace().next().unwrap_or("").to_string());
            t.chips.push(Chip { lane: format!("ctl.{lane}"), section, play, start, bars, every, step: step_of(fl.timing), over: over_of(&l.body), span, text, call });
        }
    }
}

fn pos(src: &str, s: Span) -> (usize, usize, usize, usize) {
    let (l, c) = line_col(src, s.start);
    let (el, ec) = line_col(src, s.end);
    (l, c, el, ec)
}

fn span_json(o: &mut JsonObject, src: &str, s: Span) {
    let (l, c, el, ec) = pos(src, s);
    o.set("line", JsonValue::int(l as i64));
    o.set("col", JsonValue::int(c as i64));
    o.set("end_line", JsonValue::int(el as i64));
    o.set("end_col", JsonValue::int(ec as i64));
    o.set("span", JsonValue::Object(JsonObject::from_pairs([("start", JsonValue::int(s.start as i64)), ("end", JsonValue::int(s.end as i64))])));
}

fn opt(s: &Option<String>) -> JsonValue {
    s.clone().map_or(JsonValue::Null, JsonValue::str)
}

fn num(x: f64) -> JsonValue {
    if x.fract() == 0.0 {
        JsonValue::int(x as i64)
    } else {
        JsonValue::Number(x)
    }
}

impl Timeline {
    pub fn is_empty(&self) -> bool {
        self.lanes.is_empty() && self.blocks.is_empty() && self.chips.is_empty()
    }

    /// The report as JSON; `src` is the text the spans index.
    pub fn to_json(&self, src: &str) -> JsonValue {
        let lanes = self
            .lanes
            .iter()
            .map(|l| {
                JsonValue::Object(JsonObject::from_pairs([
                    ("id", JsonValue::str(l.id.clone())),
                    ("target", JsonValue::str(l.target.clone())),
                    ("role", opt(&l.role)),
                    ("inst", opt(&l.inst)),
                    ("route", opt(&l.route)),
                    ("kind", JsonValue::str(l.kind)),
                ]))
            })
            .collect();
        let blocks = self
            .blocks
            .iter()
            .map(|b| {
                let mut o = JsonObject::from_pairs([
                    ("lane", JsonValue::str(b.lane.clone())),
                    ("section", JsonValue::str(b.section.clone())),
                    ("play", JsonValue::int(b.play as i64)),
                    ("start", JsonValue::int(i64::from(b.start))),
                    ("bars", JsonValue::int(i64::from(b.bars))),
                ]);
                span_json(&mut o, src, b.span);
                o.set(if b.is_let { "let" } else { "text" }, JsonValue::str(b.text.clone()));
                o.set("params", JsonValue::Object(JsonObject::from_pairs(b.params.iter().map(|(k, v)| (k.as_str(), JsonValue::str(v.clone()))))));
                o.set("placed", JsonValue::Bool(b.placed));
                if let Some(s) = &b.sample {
                    o.set("sample", JsonValue::str(s.clone()));
                }
                if let Some((a, z)) = b.crop {
                    o.set("crop", JsonValue::Array(vec![JsonValue::int(a), JsonValue::int(z)]));
                }
                JsonValue::Object(o)
            })
            .collect();
        let chips = self
            .chips
            .iter()
            .map(|c| {
                let mut o = JsonObject::from_pairs([
                    ("lane", JsonValue::str(c.lane.clone())),
                    ("section", c.section.clone().map_or(JsonValue::Null, JsonValue::str)),
                    ("play", c.play.map_or(JsonValue::Null, |p| JsonValue::int(p as i64))),
                    ("start", num(c.start)),
                ]);
                if let Some(b) = c.bars {
                    o.set("bars", num(b));
                }
                if let Some(e) = c.every {
                    o.set("every", JsonValue::int(i64::from(e)));
                }
                span_json(&mut o, src, c.span);
                o.set("text", JsonValue::str(c.text.clone()));
                o.set("call", JsonValue::str(c.call.clone()));
                JsonValue::Object(o)
            })
            .collect();
        JsonValue::Object(JsonObject::from_pairs([("lanes", JsonValue::Array(lanes)), ("blocks", JsonValue::Array(blocks)), ("chips", JsonValue::Array(chips))]))
    }
}
