//! A program as a pflow net, with a map back to the program's own words (pflow roadmap item 3.2, the lowering half).
//!
//! [`lower`] is a pure function from a compiled program to
//! 1. a net in the pflow editor's JSON-LD, whose CID ([`PflowNet::cid`]) is the one pflow's own tools compute for it, and
//! 2. a **vocabulary map** ([`PflowNet::members`]): what each element of the net is in the program's terms (section, part, deck,
//!    line, bar), in the shape `pflow_bundle_net` answers with, `{places: {id: [group/term]}, transitions: {id: [group/term]},
//!    constraints: [{id, expr}], subnets: [group]}`, so a reader that words a verdict from one words it from the other;
//! 3. what the program has that is **not** in the net ([`PflowNet::left_out`]): named, never dropped silently.
//!
//! # The encoding
//!
//! nets.rs compiles the control lines to a net the *engine* plays: a silent chain with a transition per sixteenth, and a chain
//! per ramp with a transition per step. That is right for playing and far too big to check (a 64-bar song is 1024 clock
//! places before it says anything). This net is for *asking*, so time is cut only where something changes:
//!
//! ```text
//! song    ready -to_bar0-> bar0 -to_bar8-> bar8 -to_bar16-> ... -to_end-> ended        one token: where the song is
//!                                            (a looping song: -again-> back to the bar its loop goes to)
//! part    to_bar8 -> A_bass -> to_bar16       full while the part plays: filled on the bar it comes in on, emptied where it drops out
//! line    to_bar8 -> line3 -> to_bar12        a line with a length (a ramp, `for N bars`, a move): full from its start to its end
//! ```
//!
//! A **moment** is a sixteenth on which a section starts, a part comes in or drops out, or a control line starts, ends or
//! happens. There is one transition a moment, so everything on one bar line happens together, as it does in the player, and
//! the number of states is the number of moments (no interleaving to search). A repeated line is one place however often it
//! fires, and a section placed twice shares its lines and parts. "Silent" has no place of its own: it is the part's place empty,
//! and a second place would only say it again (each part plus the song's stretches without it is always one, which pflow finds).
//!
//! The size to keep down is the **arcs** (two a moment, one a change). Not the search, which is a walk: the sealing. A net's CID
//! names every cell of its list of arcs by walking the list from each cell, in every implementation, so the time to seal a net
//! grows with at least the square of its arcs, and pflow seals each net it is given on every call.
//!
//! What that gives up: how long a stretch lasts is in the names and the map, not in the net's own steps; where a ramp has got to
//! is not there (a line is running or it is not); and the notes stay in the player. [`PflowNet::left_out`] says so for each program.
//!
//! What never plays is in the net too: a section no arrangement places, or an arrangement nothing leads to, is a transition whose
//! input nothing fills, so "is every section reached" is a question the engine answers and not one this file has answered.
//!
//! The net's bytes depend on the canonical program only: comments, spacing and the header lines do not move its CID. The map's
//! line numbers are those of the text that was compiled.

use std::collections::{BTreeMap, BTreeSet};

use djengine::json::{JsonObject, JsonValue};

use crate::ast::{ArrEnd, StmtKind};
use crate::compile::{Compiled, Control, Effect, Timing};
use crate::diag::line_col;
use crate::nets::{self, PHRASE_BARS, TICKS_PER_BAR};

/// The most moments a program may come to. Past this it is refused by name: a net this long is not checked by anything.
pub const MAX_MOMENTS: usize = 2000;
/// What pflow's hosted tools take, at pflow-xyz 216e8ab: places and transitions of the simulating ones (`wbMaxPlaces`,
/// `wbMaxTransitions`). The checking ones (verify, reachability, Lean) take more; a net inside this is inside theirs.
pub const PFLOW_MAX_NODES: usize = 300;
/// The longest label the net schema allows, in characters.
const MAX_LABEL: usize = 100;

/// Something the program has that the net does not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeftOut {
    pub what: String,
    pub why: String,
    /// The lines of the text it is on (none: the whole program).
    pub lines: Vec<usize>,
}

/// An element of the net: its id, and what it is in the program's terms (`group/term`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Named {
    pub id: String,
    pub terms: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct PflowNet {
    /// The program's CID.
    pub program: String,
    /// The net, in the pflow editor's JSON-LD.
    pub net: JsonValue,
    pub places: Vec<Named>,
    pub transitions: Vec<Named>,
    /// What holds by construction, for a checker to confirm: `(what it is about, a linear relation over places)`.
    pub constraints: Vec<(String, String)>,
    pub arcs: usize,
    pub left_out: Vec<LeftOut>,
}

/// The groups of the map: what a bundle's subnets are to `pflow_bundle_net`.
pub const GROUPS: [&str; 4] = ["song", "deck A", "deck B", "control"];

impl PflowNet {
    /// The net's CID, as pflow's tools compute it (sealing contract version 2).
    pub fn cid(&self) -> Result<String, String> {
        crate::pflow_seal::seal(&self.net)
    }

    /// The vocabulary map, in the shape of `pflow_bundle_net`'s `members`.
    pub fn members(&self) -> JsonValue {
        let named = |v: &[Named]| JsonValue::Object(JsonObject::from_pairs(v.iter().map(|n| (n.id.clone(), strings(&n.terms)))));
        let constraints = self.constraints.iter().map(|(id, e)| pairs([("id", JsonValue::str(id.clone())), ("expr", JsonValue::str(e.clone()))])).collect();
        pairs([("places", named(&self.places)), ("transitions", named(&self.transitions)), ("constraints", JsonValue::Array(constraints)), ("subnets", strings(&GROUPS))])
    }

    /// The whole answer: `pflow_bundle_net`'s fields, and the program's CID, the net's, and what was left out.
    pub fn to_json(&self) -> Result<JsonValue, String> {
        let left = self.left_out.iter().map(|l| {
            pairs([("what", JsonValue::str(l.what.clone())), ("why", JsonValue::str(l.why.clone())), ("lines", JsonValue::Array(l.lines.iter().map(|n| JsonValue::int(*n as i64)).collect()))])
        });
        let mut notes = Vec::new();
        if self.places.len() > PFLOW_MAX_NODES || self.transitions.len() > PFLOW_MAX_NODES {
            notes.push(format!("a song this long is past what pflow's simulating tools take ({PFLOW_MAX_NODES}); its checking tools still read it"));
        }
        Ok(pairs([
            ("ok", JsonValue::Bool(true)),
            ("program", JsonValue::str(self.program.clone())),
            ("cid", JsonValue::str(self.cid()?)),
            ("sealing", JsonValue::int(i64::from(crate::pflow_seal::SEAL_VERSION))),
            ("net", self.net.clone()),
            ("members", self.members()),
            ("places", JsonValue::int(self.places.len() as i64)),
            ("transitions", JsonValue::int(self.transitions.len() as i64)),
            ("arcs", JsonValue::int(self.arcs as i64)),
            ("left_out", JsonValue::Array(left.collect())),
            ("notes", strings(&notes)),
        ]))
    }
}

fn pairs<const N: usize>(p: [(&str, JsonValue); N]) -> JsonValue {
    JsonValue::Object(JsonObject::from_pairs(p))
}

fn strings<S: AsRef<str>>(v: &[S]) -> JsonValue {
    JsonValue::Array(v.iter().map(|s| JsonValue::str(s.as_ref())).collect())
}

/// `bar 16`, `bar 7 beat 3`, `bar 7 beat 5/2`: a sixteenth as the language writes a position.
fn bar_text(tick: i64) -> String {
    match crate::rat::Rat::new(tick, TICKS_PER_BAR).ok().and_then(crate::dur::Pos::from_bars) {
        Some(p) => p.canonical(),
        None => format!("bar {}", tick / TICKS_PER_BAR),
    }
}

fn bar_id(tick: i64) -> String {
    match tick % TICKS_PER_BAR {
        0 => format!("bar{}", tick / TICKS_PER_BAR),
        s => format!("bar{}s{s}", tick / TICKS_PER_BAR),
    }
}

/// Each name as part of an id: letters, digits and `_`, and a number where two names come to one (`a-b`, `a_b`).
fn slugs<'a>(names: impl IntoIterator<Item = &'a str>) -> BTreeMap<String, String> {
    let (mut out, mut used) = (BTreeMap::new(), BTreeSet::new());
    for n in names {
        if out.contains_key(n) {
            continue;
        }
        let base: String = n.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
        let mut id = base.clone();
        let mut k = 2;
        while !used.insert(id.clone()) {
            id = format!("{base}_{k}");
            k += 1;
        }
        out.insert(n.to_string(), id);
    }
    out
}

/// One line, at most [`MAX_LABEL`] characters.
fn label(s: &str) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() <= MAX_LABEL {
        return s;
    }
    let mut t: String = s.chars().take(MAX_LABEL - 1).collect();
    t.push('…');
    t
}

/// A section's name as written: a play of it that reads another generation of a pattern is `drop@2` (mutate.rs).
fn written(name: &str) -> &str {
    name.split('@').next().unwrap_or(name)
}

/// What is on or off through the song: a part, a line with a length, a strip a move has muted.
struct Switch {
    id: String,
    group: &'static str,
    /// The term, and the same with no line number (for the net: the number depends on the comments).
    name: String,
    plain: String,
    /// How the three things about it are said: it is on, it goes on, it goes off.
    say: [&'static str; 3],
    /// When it is on: from a tick, to a tick.
    runs: Vec<(i64, i64)>,
}

impl Switch {
    /// How many of its runs are going just after the moment at `t`.
    fn at(&self, t: i64) -> i64 {
        self.runs.iter().filter(|(a, b)| *a <= t && t < *b).count() as i64
    }
    fn most(&self) -> i64 {
        self.runs.iter().map(|(a, _)| self.at(*a)).max().unwrap_or(0).max(1)
    }
    fn term(&self, i: usize) -> String {
        format!("{}/{} {}", self.group, self.name, self.say[i])
    }
    fn plain(&self, i: usize) -> String {
        format!("{} {}", self.plain, self.say[i])
    }
}

const PART: [&str; 3] = ["plays", "comes in", "drops out"];
const LINE: [&str; 3] = ["is running", "starts", "ends"];
const MUTED: [&str; 3] = ["holds the deck muted", "mutes the deck", "opens the deck again"];

/// A control line of the text, with every time the song says it.
struct Line {
    text: String,
    no: usize,
    /// How long it runs, in ticks (0: it happens at once).
    len: i64,
    /// A move that ends by muting this deck, until the next phrase line.
    mutes: bool,
    timings: Vec<(Timing, Option<(u32, u32)>)>,
    ramp: bool,
}

/// How the program goes on from its last moment.
#[derive(Clone, Copy, PartialEq)]
enum After {
    /// It ends at this tick.
    End(i64),
    /// At `.0` it goes back to `.1`.
    Back(i64, i64),
    /// Nothing more changes, and it plays on.
    On,
}

/// Why a control line is not in the net, in the program's terms.
fn why_not(c: &Control) -> String {
    let off_grid = |t: crate::rat::Rat| nets::ticks_of(t).is_err();
    let late = match c.timing {
        Timing::AtPos(p) => off_grid(p),
        Timing::EveryPos { step, from } => off_grid(step) || off_grid(from),
        _ => false,
    };
    if late || c.hold.is_some_and(|h| off_grid(h.as_bars())) {
        return "it starts or ends between two sixteenths, and a sixteenth is the finest step here".into();
    }
    match &c.effect {
        Effect::Ramp(r) if off_grid(r.bars.as_bars()) => "it starts or ends between two sixteenths, and a sixteenth is the finest step here".into(),
        Effect::Ramp(_) => "it moves something not covered yet".into(),
        Effect::Duck(_) => "a `duck` is not covered yet".into(),
        Effect::Mix(_) => "a `mix` is not covered yet".into(),
        Effect::Lfo(_) => "an `lfo` is not covered yet".into(),
        Effect::Performed(_) => "it waits on a hand at the controls, so the text does not say what it does".into(),
        Effect::Calls(cs) => match cs.first() {
            Some(call) => format!("a `{}` call is not covered yet", call.noun),
            None => "it calls nothing".into(),
        },
    }
}

/// A line's own text, without the placement its key starts with (`[drop@16] master: ...`): a section's line is one line however
/// often the song plays the section.
fn unplaced<'a>(c: &Compiled, text: &'a str) -> &'a str {
    let Some((at, rest)) = text.strip_prefix('[').and_then(|t| t.split_once("] ")) else { return text };
    let name = at.rsplit_once('@').filter(|(_, n)| n.parse::<u32>().is_ok()).map_or(at, |(n, _)| n);
    let ours = c.segments.iter().any(|s| s.name == at || s.name.split('+').any(|x| x == name)) || c.linked.placements.iter().any(|p| p.name == name);
    if ours {
        rest
    } else {
        text
    }
}

/// ... and without which time round a `repeat` it is (`[repeat 3/16] `): what a repeat writes alike is one line too.
fn unrepeated(text: &str) -> String {
    let (mut out, mut rest) = (String::new(), text);
    while let Some(i) = rest.find("[repeat ") {
        let (before, at) = rest.split_at(i);
        out.push_str(before);
        match at.split_once("] ") {
            Some((n, after)) if n["[repeat ".len()..].split('/').all(|x| x.parse::<u32>().is_ok()) => rest = after,
            _ => {
                out.push_str("[repeat ");
                rest = &at["[repeat ".len()..];
            }
        }
    }
    out + rest
}

/// The control lines the net has, one a line of the text (a section placed twice says it twice), and the ones it has not.
fn control_lines(c: &Compiled, left: &mut Vec<LeftOut>) -> Vec<Line> {
    let keys: BTreeSet<&str> = c.controls.iter().map(|c| c.key.as_str()).collect();
    let mut lines: Vec<Line> = Vec::new();
    let mut index: BTreeMap<(usize, String, i64, bool), usize> = BTreeMap::new();
    for ctl in &c.controls {
        // `TEXT#2` is the second line that reads TEXT
        let text = match ctl.key.rsplit_once('#') {
            Some((t, n)) if keys.contains(t) && n.parse::<usize>().is_ok() => t,
            _ => ctl.key.as_str(),
        };
        let text = unrepeated(unplaced(c, text));
        let no = line_col(&c.source, ctl.span.start).0;
        let low = nets::lower(ctl).and_then(|l| nets::triggers(ctl.timing, 0).map(|_| l));
        let Ok(low) = low else {
            let (what, why) = (format!("line {no}: {text}"), why_not(ctl));
            if !left.iter().any(|l| l.what == what) {
                left.push(LeftOut { what, why, lines: vec![no] });
            }
            continue;
        };
        let len = low.steps.keys().max().copied().unwrap_or(0);
        let mutes = low.restore.is_some();
        let at = *index.entry((ctl.span.start, text.clone(), len, mutes)).or_insert_with(|| {
            lines.push(Line { text: text.clone(), no, len, mutes, timings: Vec::new(), ramp: matches!(ctl.effect, Effect::Ramp(_)) });
            lines.len() - 1
        });
        lines[at].timings.push((ctl.timing, ctl.window));
    }
    lines
}

/// A repeating time as (first, step) in ticks.
fn repeats(t: Timing) -> Option<(i64, i64)> {
    let bars = |n: u32| i64::from(n) * TICKS_PER_BAR;
    match t {
        Timing::Every(n) if n > 0 => Some((bars(n), bars(n))),
        Timing::EveryFrom(n, f) if n > 0 => Some((bars(f), bars(n))),
        Timing::EveryPos { step, from } => Some((nets::ticks_of(from).ok()?, nets::ticks_of(step).ok()?)).filter(|(_, s)| *s > 0),
        _ => None,
    }
}

/// The one time a timing that does not repeat names.
fn once_at(t: Timing) -> i64 {
    if repeats(t).is_some() {
        return 0;
    }
    nets::triggers(t, i64::MAX).ok().and_then(|v| v.first().copied()).unwrap_or(0)
}

impl Line {
    fn ticks(&self, h: i64) -> Vec<i64> {
        let mut v: Vec<i64> = Vec::new();
        for (t, w) in &self.timings {
            let inside = |x: &i64| w.is_none_or(|(a, b)| *x >= i64::from(a) * TICKS_PER_BAR && *x < i64::from(b) * TICKS_PER_BAR);
            v.extend(nets::triggers(*t, h).unwrap_or_default().into_iter().filter(inside));
        }
        v.sort_unstable();
        v
    }
}

/// The phrase line strictly after `t`: where a move opens its deck again.
fn next_phrase(t: i64) -> i64 {
    let p = PHRASE_BARS * TICKS_PER_BAR;
    (t.div_euclid(p) + 1) * p
}

fn gcd(a: i64, b: i64) -> i64 {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}

/// Where a program with no timeline and no end comes round: (the tick its lines have settled by, the length of a round).
/// None: no line repeats, so after the last one nothing changes.
fn round(lines: &[Line]) -> Result<Option<(i64, i64)>, String> {
    let (mut settled, mut period, mut any) = (0i64, 1i64, false);
    for l in lines {
        // (a phrase more than its own length: the move's mute)
        let tail = l.len + if l.mutes { PHRASE_BARS * TICKS_PER_BAR } else { 0 };
        for (t, _) in &l.timings {
            let first = match repeats(*t) {
                Some((first, step)) => {
                    any = true;
                    let step = if l.mutes { step / gcd(step, PHRASE_BARS * TICKS_PER_BAR) * (PHRASE_BARS * TICKS_PER_BAR) } else { step };
                    period = period / gcd(period, step) * step;
                    if period > MAX_MOMENTS as i64 * TICKS_PER_BAR {
                        return Err(format!("its repeating lines only come round together after more than {MAX_MOMENTS} bars"));
                    }
                    first
                }
                None => once_at(*t),
            };
            settled = settled.max(first + tail + 1);
        }
    }
    Ok(any.then(|| ((settled + period - 1) / period * period, period)))
}

/// The sections of the song: (name, from, to), in ticks.
fn sections(c: &Compiled) -> Vec<(String, i64, i64)> {
    let t = |b: u32| i64::from(b) * TICKS_PER_BAR;
    if !c.linked.placements.is_empty() {
        return c.linked.placements.iter().map(|p| (written(&p.name).to_string(), t(p.start), t(p.start + p.bars))).collect();
    }
    let mut v: Vec<(String, i64, i64)> = Vec::new();
    for s in &c.segments {
        match v.last_mut() {
            Some(l) if s.chain => l.2 = t(s.start + s.bars),
            _ => v.push((s.name.clone(), t(s.start), t(s.start + s.bars))),
        }
    }
    v
}

/// The parts of a program and when each is in.
fn parts(c: &Compiled, timeline: bool, h: i64) -> Vec<Switch> {
    let mut on: BTreeMap<(crate::ast::Deck, String), Vec<(i64, i64)>> = BTreeMap::new();
    if timeline {
        for s in &c.segments {
            let (a, b) = (i64::from(s.start) * TICKS_PER_BAR, (i64::from(s.start + s.bars) * TICKS_PER_BAR).min(h));
            for (d, ir) in &s.decks {
                for p in ir.parts.iter().filter(|_| a < b) {
                    let runs = on.entry((*d, p.role.clone())).or_default();
                    match runs.last_mut() {
                        Some(l) if l.1 >= a => l.1 = l.1.max(b),
                        _ => runs.push((a, b)),
                    }
                }
            }
        }
    } else {
        // (a program chained from nets of 64 bars has its parts in its stretches)
        for (d, ir) in c.decks.iter().chain(c.segments.iter().flat_map(|s| &s.decks)) {
            for p in &ir.parts {
                on.insert((*d, p.role.clone()), vec![(0, h)]);
            }
        }
    }
    let ids = slugs(on.keys().map(|(_, r)| r.as_str()));
    on.into_iter()
        .map(|((d, role), runs)| Switch { id: format!("{}_{}", d.name(), ids[&role]), group: if d.name() == "A" { "deck A" } else { "deck B" }, plain: format!("deck {} {role}", d.name()), name: role, say: PART, runs })
        .collect()
}

#[derive(Default)]
struct Builder {
    places: Vec<(Named, String, i64)>,
    transitions: Vec<(Named, String)>,
    arcs: Vec<(String, String, i64)>,
}

impl Builder {
    fn place(&mut self, id: &str, text: &str, tokens: i64, terms: Vec<String>) {
        self.places.push((Named { id: id.into(), terms }, label(text), tokens));
    }
    fn transition(&mut self, id: &str, text: &str, terms: Vec<String>) {
        self.transitions.push((Named { id: id.into(), terms }, label(text)));
    }
    fn arc(&mut self, a: &str, b: &str, n: i64) {
        self.arcs.push((a.into(), b.into(), n));
    }

    /// The document as the editor writes it once it has read it (its `normalizeModel`), so opening and saving it there does not
    /// move the CID: every key it fills in is here, and no capacity is `[null]`.
    fn document(&self, song: usize) -> JsonValue {
        let at = |i: usize| (80 + (i % 8) as i64 * 170, (i / 8) as i64);
        let rows = song.div_ceil(8) as i64;
        let mut places = JsonObject::new();
        for (i, (p, text, tokens)) in self.places.iter().enumerate() {
            // the song on top, eight stretches a row, and what it switches below
            let (x, y) = if i < song { (at(i).0, 80 + at(i).1 * 150) } else { (at(i - song).0, 80 + (rows + at(i - song).1) * 150) };
            places.set(
                p.id.as_str(),
                pairs([
                    ("@type", JsonValue::str("Place")),
                    ("label", JsonValue::str(text.clone())),
                    ("offset", JsonValue::int(0)),
                    ("x", JsonValue::int(x)),
                    ("y", JsonValue::int(y)),
                    ("initial", JsonValue::Array(vec![JsonValue::int(*tokens)])),
                    ("capacity", JsonValue::Array(vec![JsonValue::Null])),
                ]),
            );
        }
        let mut transitions = JsonObject::new();
        for (i, (t, text)) in self.transitions.iter().enumerate() {
            let (x, y) = (at(i).0 + 85, 80 + at(i).1 * 150);
            transitions.set(t.id.as_str(), pairs([("@type", JsonValue::str("Transition")), ("label", JsonValue::str(text.clone())), ("x", JsonValue::int(x)), ("y", JsonValue::int(y))]));
        }
        let arcs = self.arcs.iter().map(|(a, b, n)| {
            pairs([
                ("@type", JsonValue::str("Arrow")),
                ("source", JsonValue::str(a.clone())),
                ("target", JsonValue::str(b.clone())),
                ("weight", JsonValue::Array(vec![JsonValue::int(*n)])),
                ("inhibitTransition", JsonValue::Bool(false)),
            ])
        });
        pairs([
            ("@context", JsonValue::str(crate::pflow_seal::CONTEXT)),
            ("@type", JsonValue::str("PetriNet")),
            ("@version", JsonValue::str("1.1")),
            ("name", JsonValue::str("BeatScript song")),
            ("token", strings(&["https://pflow.xyz/tokens/black"])),
            ("places", JsonValue::Object(places)),
            ("transitions", JsonValue::Object(transitions)),
            ("arcs", JsonValue::Array(arcs.collect())),
        ])
    }
}

/// The program as a pflow net, its vocabulary map and what was left out; or why it is too long to be one.
pub fn lower(c: &Compiled) -> Result<PflowNet, String> {
    let mut left = Vec::new();
    let mut lines = control_lines(c, &mut left);
    let timeline = c.arranged && !c.flat_clock;
    let bars = |b: u32| i64::from(b) * TICKS_PER_BAR;
    let total = c.song_bars().unwrap_or(0);

    // where the song's moments stop, and what it does then
    let after = match (timeline, c.end) {
        (true, end) if c.looped && end.is_none_or(|e| e >= total) => After::Back(bars(total), bars(c.loop_from.min(total))),
        (_, Some(e)) => After::End(bars(e)),
        (true, None) => After::On,
        (false, None) => match round(&lines)? {
            None => After::On,
            Some((settled, period)) => {
                // the first thing a repeating line does once all have settled: the round starts and ends there
                let first = lines.iter().flat_map(|l| l.ticks(settled + period)).filter(|t| *t >= settled).min().unwrap_or(settled);
                After::Back(first + period, first)
            }
        },
    };
    // (a program that plays on has said everything by its last line)
    let h = match after {
        After::End(h) | After::Back(h, _) => h,
        After::On if timeline => bars(total),
        After::On => lines.iter().flat_map(|l| l.timings.iter().map(move |(t, _)| once_at(*t) + l.len)).max().unwrap_or(0) + PHRASE_BARS * TICKS_PER_BAR + 1,
    };
    // a lap of a timeline starts its lines afresh, so one still running where the lap begins runs in the first lap only
    if let (true, After::Back(_, back)) = (timeline, after) {
        lines.retain(|l| {
            let runs = |t: &i64| (*t < back && t + l.len > back) || (l.mutes && t + l.len < back && next_phrase(t + l.len) > back);
            let again = back > 0 && l.len > 0 && l.timings.iter().any(|(t, _)| matches!(t, Timing::Now));
            let keep = !again && !l.ticks(h).iter().any(runs);
            if !keep {
                left.push(LeftOut { what: format!("line {}: {}", l.no, l.text), why: format!("it is running at {}, where the song loops back to, in one lap and not in the next", bar_text(back)), lines: vec![l.no] });
            }
            keep
        });
    }

    // what is on and off, and what happens at once
    let mut switches = parts(c, timeline, h);
    let mut once: BTreeMap<i64, Vec<(String, String)>> = BTreeMap::new();
    // a round of a program with no timeline runs on over its start; a song's last bar stops everything
    let clip = |b: i64| if timeline || matches!(after, After::End(_)) { b.min(h) } else { b };
    for (n, l) in lines.iter().enumerate() {
        let ticks = l.ticks(h);
        let name = format!("line {} ({})", l.no, l.text);
        if l.len == 0 {
            for t in &ticks {
                once.entry(*t).or_default().push((format!("control/line {}: {}", l.no, l.text), l.text.clone()));
            }
            continue;
        }
        let runs = ticks.iter().map(|t| (*t, clip(t + l.len))).filter(|(a, b)| a < b).collect();
        switches.push(Switch { id: format!("line{n}"), group: "control", name: name.clone(), plain: l.text.clone(), say: LINE, runs });
        if l.mutes {
            let mut runs: Vec<(i64, i64)> = Vec::new();
            for a in ticks.iter().map(|t| t + l.len).filter(|a| *a < h) {
                match runs.last_mut() {
                    // a second cut before the deck is open again changes nothing
                    Some(r) if a < r.1 => {}
                    _ => runs.push((a, clip(next_phrase(a)))),
                }
            }
            switches.push(Switch { id: format!("line{n}_mute"), group: "control", name, plain: l.text.clone(), say: MUTED, runs });
        }
    }
    // (a line that never comes up before the song ends has no run and is in no moment: say so rather than drop it)
    for l in lines.iter().filter(|l| l.ticks(h).is_empty()) {
        left.push(LeftOut { what: format!("line {}: {}", l.no, l.text), why: "its time never comes before the song is over".into(), lines: vec![l.no] });
    }
    switches.retain(|s| !s.runs.is_empty());

    // (a section placed after an `end at bar N` is never played)
    let sections: Vec<(String, i64, i64)> = sections(c).into_iter().filter(|s| s.1 < h).collect();
    let mut moments: BTreeSet<i64> = once.keys().copied().collect();
    moments.insert(0);
    moments.extend(sections.iter().filter(|_| timeline).map(|s| s.1));
    moments.extend(switches.iter().flat_map(|s| s.runs.iter().flat_map(|(a, b)| [*a, *b])));
    if let After::Back(_, back) = after {
        moments.insert(back);
    }
    moments.retain(|t| *t < h);
    if moments.len() > MAX_MOMENTS {
        return Err(format!("too long to lower: something changes at {} different times, and {MAX_MOMENTS} is the most", moments.len()));
    }

    let playing = |t: i64| -> Vec<&str> { sections.iter().filter(|s| timeline && s.1 <= t && t < s.2).map(|s| s.0.as_str()).collect() };
    let mut b = Builder::default();
    b.place("ready", "before the first bar", 1, vec!["song/before the first bar".into()]);
    for t in &moments {
        let now = playing(*t);
        let mut terms = vec![format!("song/from {}", bar_text(*t))];
        terms.extend(now.iter().map(|s| format!("song/section {s}")));
        let text = if now.is_empty() { format!("from {}", bar_text(*t)) } else { format!("{}, from {}", now.join(" + "), bar_text(*t)) };
        b.place(&bar_id(*t), &text, 0, terms);
    }
    if let After::End(h) = after {
        b.place("ended", "the song has ended", 0, vec![format!("song/ended at {}", bar_text(h))]);
    }
    let song = b.places.len();

    // a moment: the song moves from `from` to `to`, and every switch from what it was before `t` to what it is after `now`
    let step = |b: &mut Builder, id: &str, t: i64, from: &str, to: &str, now: Option<i64>| {
        let at = |s: &Switch| now.map_or(0, |n| s.at(n));
        // (an end is said at the tick it is on, which in a lap is the last one's)
        let ended = |s: &Switch| s.runs.iter().any(|(_, e)| *e == t || (now.is_none() && *e > t));
        let started = |s: &Switch| s.runs.iter().any(|(a, _)| Some(*a) == now);
        let mut terms = vec![format!("song/{}", bar_text(t))];
        let mut said: Vec<String> = Vec::new();
        if let Some(n) = now {
            for (s, _, _) in sections.iter().filter(|s| timeline && s.1 == n) {
                terms.push(format!("song/section {s} starts"));
                said.push(format!("{s} starts"));
            }
        } else {
            terms.push("song/the song ends".into());
            said.push("the song ends".into());
        }
        b.arc(from, id, 1);
        b.arc(id, to, 1);
        for s in &switches {
            let before = if t == 0 { 0 } else { s.at(t - 1) };
            let change = at(s) - before;
            // a run that ends as the next begins moves nothing, and is still said
            if change < 0 || (change == 0 && s.group == "control" && ended(s) && started(s)) {
                terms.push(s.term(2));
                said.push(s.plain(2));
            }
            if change > 0 || (change == 0 && s.group == "control" && started(s)) {
                terms.push(s.term(1));
                said.push(s.plain(1));
            }
            match change {
                0 => {}
                n if n > 0 => b.arc(id, &s.id, n),
                n => b.arc(&s.id, id, -n),
            }
        }
        for (term, plain) in now.and_then(|n| once.get(&n)).into_iter().flatten() {
            terms.push(term.clone());
            said.push(plain.clone());
        }
        let more = if said.len() > 1 { format!(" (and {} more)", said.len() - 1) } else { String::new() };
        // the first thing said, cut so that how many more there are is still read
        let head: String = said.first().cloned().unwrap_or_else(|| "nothing changes".into());
        let head = head.split_whitespace().collect::<Vec<_>>().join(" ");
        let room = MAX_LABEL - more.chars().count() - bar_text(t).chars().count() - 2;
        let head = if head.chars().count() > room { head.chars().take(room - 1).chain(['…']).collect() } else { head };
        b.transition(id, &format!("{}: {head}{more}", bar_text(t)), terms);
    };
    let mut from = "ready".to_string();
    for t in &moments {
        let to = bar_id(*t);
        step(&mut b, &format!("to_{to}"), *t, &from, &to, Some(*t));
        from = to;
    }
    match after {
        After::End(h) => step(&mut b, "to_end", h, &from, "ended", None),
        After::Back(h, back) => {
            step(&mut b, "again", h, &from, &bar_id(back), Some(back));
            if let Some((t, text)) = b.transitions.last_mut() {
                let what = format!("back to {}", bar_text(back));
                t.terms.insert(1, format!("song/{what}"));
                // a line with no time of its own is said again on the first bar of a lap
                if timeline && back > 0 {
                    t.terms.extend(lines.iter().filter(|l| l.timings.iter().any(|(t, _)| matches!(t, Timing::Now))).map(|l| format!("control/line {}: {}", l.no, l.text)));
                }
                *text = label(&format!("{}: {what}", bar_text(h)));
            }
        }
        After::On => {
            b.arc(&from, "again", 1);
            b.arc("again", &from, 1);
            b.transition("again", "it plays on, round and round", vec!["song/it plays on, round and round".into()]);
        }
    }
    let mut constraints = vec![("song/it is at one bar at a time".to_string(), format!("{} == 1", b.places.iter().map(|p| p.0.id.as_str()).collect::<Vec<_>>().join(" + ")))];
    for s in &switches {
        b.place(&s.id, &s.plain(0), 0, vec![s.term(0)]);
        let times = if s.most() == 1 { "never twice at once".to_string() } else { format!("at most {} times at once", s.most()) };
        constraints.push((format!("{} {times}", s.term(0)), format!("{} <= {}", s.id, s.most())));
    }
    never(c, timeline, &sections, &mut b, &mut left);
    rest(c, &lines, &mut left);

    let net = b.document(song);
    Ok(PflowNet {
        program: c.cid.clone(),
        net,
        arcs: b.arcs.len(),
        places: b.places.into_iter().map(|p| p.0).collect(),
        transitions: b.transitions.into_iter().map(|t| t.0).collect(),
        constraints,
        left_out: left,
    })
}

/// The sections and arrangements the text has and the song never gets to: each with its own start, waiting on what would lead to it.
fn never(c: &Compiled, timeline: bool, played: &[(String, i64, i64)], b: &mut Builder, left: &mut Vec<LeftOut>) {
    if !timeline {
        return;
    }
    let program = crate::parse::parse(&c.source).program;
    let pads: BTreeSet<&str> = c.launches.table.iter().map(|l| l.scene.as_str()).collect();
    let lets: BTreeMap<&str, Vec<&str>> = program.stmts.iter().filter_map(|s| if let StmtKind::LetSection(l) = &s.kind { Some((l.name.text.as_str(), l.expr.names().iter().map(|w| w.text.as_str()).collect())) } else { None }).collect();
    let arrangements: Vec<&crate::ast::ArrDecl> = program.stmts.iter().filter_map(|s| if let StmtKind::ArrangeNamed(a) = &s.kind { Some(a) } else { None }).collect();
    let lost: Vec<&crate::ast::ArrDecl> = arrangements.iter().filter(|a| c.flow.as_ref().is_some_and(|f| f.unreachable.contains(&a.name.text)) && !pads.contains(a.name.text.as_str())).copied().collect();
    // (the sections an arrangement names, through the lets that name a composition)
    let names = |a: &crate::ast::ArrDecl| -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        let mut todo: Vec<&str> = a.items.iter().flat_map(|e| e.names()).map(|w| w.text.as_str()).collect();
        while let Some(n) = todo.pop() {
            if out.insert(n.to_string()) {
                todo.extend(lets.get(n).into_iter().flatten().copied());
            }
        }
        out
    };
    let written: Vec<&crate::ast::SectionBlock> = program.stmts.iter().filter_map(|s| if let StmtKind::Section(s) = &s.kind { Some(s) } else { None }).collect();
    let (arr_id, sec_id) = (slugs(arrangements.iter().map(|a| a.name.text.as_str())), slugs(written.iter().map(|s| s.name.text.as_str())));
    for a in &lost {
        let (n, id) = (&a.name.text, &arr_id[&a.name.text]);
        b.place(&format!("before_arrangement_{id}"), &format!("arrangement {n} is next"), 0, vec![format!("song/arrangement {n} is next")]);
        b.transition(&format!("to_arrangement_{id}"), &format!("arrangement {n} starts"), vec![format!("song/arrangement {n} starts")]);
        b.arc(&format!("before_arrangement_{id}"), &format!("to_arrangement_{id}"), 1);
    }
    for s in &written {
        let (n, id) = (&s.name.text, &sec_id[&s.name.text]);
        if played.iter().any(|p| p.0.split('+').any(|x| x == n)) {
            continue;
        }
        if pads.contains(n.as_str()) {
            continue; // a pad brings it in: said with the pads
        }
        b.place(&format!("before_section_{id}"), &format!("section {n} is next"), 0, vec![format!("song/section {n} is next")]);
        b.place(&format!("in_section_{id}"), &format!("section {n}"), 0, vec![format!("song/section {n}")]);
        b.transition(&format!("to_section_{id}"), &format!("section {n} starts"), vec![format!("song/section {n} starts")]);
        b.arc(&format!("before_section_{id}"), &format!("to_section_{id}"), 1);
        b.arc(&format!("to_section_{id}"), &format!("in_section_{id}"), 1);
        for a in lost.iter().filter(|a| names(a).contains(n)) {
            b.arc(&format!("to_arrangement_{}", arr_id[&a.name.text]), &format!("before_section_{id}"), 1);
        }
    }
    // an arrangement that is lost leads to the next one, if that is lost too
    for a in &lost {
        let next = match &a.ends {
            ArrEnd::Then(w) => Some(w.text.as_str()),
            ArrEnd::Fall | ArrEnd::Times(..) => arrangements.iter().skip_while(|x| x.name.text != a.name.text).nth(1).map(|x| x.name.text.as_str()),
            _ => None,
        };
        if let Some(n) = next.filter(|n| *n != a.name.text && lost.iter().any(|x| x.name.text == *n)) {
            b.arc(&format!("to_arrangement_{}", arr_id[&a.name.text]), &format!("before_arrangement_{}", arr_id[n]), 1);
        }
    }
    for l in &c.launches.table {
        left.push(LeftOut { what: format!("launch {} on {}", l.scene, l.pad_text()), why: "a pad is a hand at the controls: here the song plays as written".into(), lines: vec![line_col(&c.source, l.span.start).0] });
    }
}

/// What every program has that this never says.
fn rest(c: &Compiled, lines: &[Line], left: &mut Vec<LeftOut>) {
    let mut add = |what: String, why: &str, at: Vec<usize>| left.push(LeftOut { what, why: why.into(), lines: at });
    if !c.decks.is_empty() || c.segments.iter().any(|s| !s.decks.is_empty()) {
        add("the notes, patterns and sounds of every part".into(), "the player makes them: here a part only plays or is silent", vec![]);
    }
    let moving: Vec<usize> = lines.iter().filter(|l| l.ramp).map(|l| l.no).collect::<BTreeSet<_>>().into_iter().collect();
    if !moving.is_empty() {
        add("how far a moving line has got, and a later line taking over its knob".into(), "here a line runs from its start to the end it says", moving);
    }
    if c.tempo.is_some() || c.key.is_some() || c.swing.is_some() || !c.section_keys.is_empty() {
        add("the tempo, the key and the swing".into(), "the song is counted in bars and beats, so how fast a bar goes by is not here", vec![]);
    }
    if !c.lineage.is_empty() {
        add("the generations of an `evolve`".into(), "a new generation changes notes, and the notes are not here", vec![]);
    }
    let recordings: BTreeSet<&str> = c.timeline.lanes.iter().filter(|l| l.kind == "audio").map(|l| l.id.as_str()).collect();
    if !recordings.is_empty() {
        add(format!("the recordings it plays ({})", recordings.into_iter().collect::<Vec<_>>().join(", ")), "a recording is not one of the deck's parts yet", vec![]);
    }
    if !c.assertions.is_empty() {
        add("its `assert` lines".into(), "`beatscript check` answers them", vec![]);
    }
    if c.station.is_some() {
        add("every track of the station after the first".into(), "a station has no last track: this is its first", vec![]);
    }
}
