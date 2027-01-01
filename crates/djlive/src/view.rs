//! The timeline **view**: what a view that draws a program against bars needs, and nothing it would have to work out itself
//! (beatscript.app's Timeline, the booth's, the phone's). It is the `timeline` report of `check` (timeline.rs) settled into the
//! picture: sections in the order the arrange plays them, lanes with their labels, blocks with their length and whether their
//! sound is private, each control chip with every bar it fires on, how far to draw, and how long the song is in bars and seconds.
//!
//! It is **derived and CID-pure**: built by checking the program's canonical text, so the same CID always gives the same view,
//! byte for byte, however the text was spaced or commented, and nothing in it (no span, no line or column, no diagnostic) moves
//! when the source does. No program's CID, nets or audio move for it. JSON (`View::to_json`, keys in this order, `null` for an
//! absent value, never NaN):
//!
//! ```text
//! {"schema":"beatscript.timeline-view/1","cid","version","tempo","tempo_changes","song_bars","seconds","extent","plays_on","loops",
//!  "sections":[{"name","play","start","bars"}],
//!  "lanes":[{"id","kind","label","target","role","inst","route"}],      kind: part | audio | control
//!  "blocks":[{"lane","section","play","start","bars","label","private"}],
//!  "chips":[{"lane","call","label","at":[bar...],"bars"}]}
//! ```
//!
//! Bars are the song's, counted from 0. `play` is the index of the play of the arrangement (a section played twice is two
//! entries, two plays), the same index a block carries. Two lengths, which are different things:
//!
//! - `song_bars` is **the song's length** as `check` says it (an arrangement's, or where a program with no sections ends), and
//!   `seconds` how long it plays as `check` says it (through the tempo map, to the millisecond; `null` when the program says no
//!   tempo). Both are `null` for a program that plays on with no end (`plays_on`). This is what a host takes for the song.
//! - `extent` is **how far to draw**: the song (else a window of [`PLAYS_ON_BARS`]), and further where a block or a chip is
//!   placed past it (a chip at bar 10 of a 4-bar song: its bar is drawn). A shell draws `extent` bars, never `song_bars`.
//!
//! `tempo` is the one tempo the song plays at, from its first bar to its last; `null` when the program says none (the host's
//! clock) or when it changes, and then `tempo_changes` says it moves (a section's own `tempo`, a curve, a timed `at bar N:
//! tempo`). A block of 0 bars (a line outside every section of a program that plays on) fills to the drawing's end. A chip's `at`
//! is its start and, for an `every`, each repeat by its exact step (`every 2 beats` is every half bar) to the end of its
//! section's play (else of the song, else of the drawing), at most [`MAX_REPEATS`]; its `bars` is its `for`, else its ramp's
//! `over`. A block is `private` when its sample's rights are `restricted-private` (assets.rs), or when the program is restricted
//! and the sample is none it declares (a spoken sample is no asset, and never private).
//!
//! Beside the view, the program's [`Clock`]: its bars and its seconds both ways through its tempo map, as the runtime counts them
//! (a song that loops goes round), and the status words at a second. A shell that plays the program by the second (a render, a
//! stream) reads where the song is off it, never off a tempo of its own. It is not in the view's JSON (a host that only draws
//! never needs it).

use djengine::json::{JsonObject, JsonValue};

use crate::assets::AssetRights;
use crate::compile::{check_with, Compiled};
use crate::diag::Span;
use crate::env::Env;
use crate::rat::Rat;
use crate::runtime::BEATS_PER_BAR;
use crate::shape::Shape;
use crate::tempo::{TempoEvent, TempoMap, DEFAULT_BPM};

/// The view's schema: a change to its shape is a new number.
pub const SCHEMA: &str = "beatscript.timeline-view/1";
/// The schema of a [`Clock`]'s own data ([`Clock::data`]): a change to its shape is a new number.
pub const CLOCK_SCHEMA: &str = "beatscript.clock/1";
/// The window, in bars, a program that plays on with no end is drawn in when nothing it places says how far to draw.
pub const PLAYS_ON_BARS: u32 = 16;
/// Most bars one `every N` chip is drawn at (a long song with `every 1` would be hundreds of marks).
pub const MAX_REPEATS: usize = 64;
/// The least room, in css px, between two labels of the bar ruler.
pub const RULER_MIN_PX: f64 = 32.0;
/// The ruler's widest step, in bars: the largest power of two a `u32` holds, so a ruler of any song a `u32` counts is labelled
/// at least [`RULER_MIN_PX`] apart on a strip 64 px wide or more.
pub const RULER_MAX_STEP: u32 = 1 << 31;

/// The program as a view draws it (see the module's docs).
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    /// The program's CID ([`crate::program_cid`] of its canonical text, `Compiled::cid`).
    pub cid: String,
    /// The language version, 1 or 2, as `check` says.
    pub version: u8,
    /// The one tempo the song plays at, from its first bar to its last (`TempoMap::constant_bpm`). None: the program says no
    /// tempo (the host's clock), or its tempo changes (`tempo_changes`).
    pub tempo: Option<f64>,
    /// The tempo moves in the course of the song: a section's own `tempo`, a curve, a timed `at bar N: tempo`, or a first
    /// tempo after bar 0 (`TempoMap::drives`).
    pub tempo_changes: bool,
    /// The song's length in bars, as `check` says it (`song_bars`): an arrangement's, or where a program with no sections ends.
    /// None: it plays on.
    pub song_bars: Option<u32>,
    /// How long the song plays in seconds, as `check` says it (`seconds`, `Compiled::report_seconds`): through the tempo map, to
    /// the millisecond. None: it plays on, or it says no tempo.
    pub seconds: Option<f64>,
    /// How many bars to draw: `song_bars` (a program that plays on: [`PLAYS_ON_BARS`]), and further where a block or a chip is
    /// placed past it. At least 1.
    pub extent: u32,
    /// The program plays on with no end: `song_bars` and `seconds` are None.
    pub plays_on: bool,
    pub loops: bool,
    /// Each play of a section, in arrange order (a section's stretches and generations are one play).
    pub sections: Vec<VSection>,
    pub lanes: Vec<VLane>,
    /// Lane by lane (in `lanes` order), by start within a lane.
    pub blocks: Vec<VBlock>,
    /// Lane by lane (in `lanes` order), as the program writes them within a lane.
    pub chips: Vec<VChip>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VSection {
    pub name: String,
    /// The play of the arrangement (0-based, in order): a block of this play says the same number.
    pub play: u32,
    pub start: u32,
    pub bars: u32,
}

impl VSection {
    /// The bar after its last.
    fn end(&self) -> f64 {
        f64::from(self.start) + f64::from(self.bars)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct VLane {
    /// `B.bass`, `row.vox_a`, `A.eden`, `ctl.master` ...
    pub id: String,
    /// `part`, `audio` or `control`.
    pub kind: &'static str,
    /// What the lane is called: target · role · inst, and → route (`B · bass · sub-bass`, `row · vox_a · → vocoder`, `master`).
    pub label: String,
    pub target: String,
    pub role: Option<String>,
    pub inst: Option<String>,
    pub route: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VBlock {
    pub lane: String,
    /// The section it plays in ("" for a line outside every section).
    pub section: String,
    pub play: u32,
    pub start: u32,
    /// A block that plays the whole of a song that plays on (0 bars in `check`'s report) fills the window.
    pub bars: u32,
    /// The part as the canonical text writes it, the `let` / `def` call that made it, or its sample's name; a private
    /// sample's block is `NAME · private`, never more.
    pub label: String,
    pub private: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VChip {
    pub lane: String,
    /// The line's call: `filter`, `vocoder`, `deck`, `mute` ...
    pub call: String,
    /// The control line as the canonical text writes it.
    pub label: String,
    /// Every bar it fires on, from 0 (fractional for a time finer than a bar).
    pub at: Vec<f64>,
    /// How long it holds, for a line with a `for`; else how long its ramp moves (`over 8 bars`).
    pub bars: Option<f64>,
}

/// Why a text has no view: it does not check. The first error, and where it is (1-based, the column in characters).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ViewError {
    pub message: String,
    pub line: usize,
    pub col: usize,
}

impl core::fmt::Display for ViewError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}:{}: {}", self.line, self.col, self.message)
    }
}

impl std::error::Error for ViewError {}

fn compiled(src: &str, env: &Env) -> Result<Compiled, ViewError> {
    let chk = check_with(src, env);
    match chk.compiled {
        Some(c) => Ok(c),
        None => Err(match chk.diagnostics.iter().find(|d| d.is_error()) {
            Some(d) => {
                let (line, col, _) = d.position(src);
                ViewError { message: d.message.clone(), line, col }
            }
            None => ViewError { message: "the program does not check".into(), line: 0, col: 0 },
        }),
    }
}

/// The view of a program (see the module's docs). Checked with nothing to look names up in ([`Env::none`]: no registry, so a
/// booth's own calls check), then again from its canonical text, so the view depends on the CID alone.
pub fn view(src: &str) -> Result<View, ViewError> {
    view_with(src, &Env::none())
}

/// [`view`], checked against `env` (a host's: the programs an `import` or a `use` of a stored program names come from its
/// snippets). Where `env` resolves nothing the program names, the view is [`view`]'s.
pub fn view_with(src: &str, env: &Env) -> Result<View, ViewError> {
    checked(src, env).map(|c| of(&c))
}

/// The program a view is built from: `src` checked, then its canonical text checked again (unless `src` is that text), so what
/// comes back depends on the CID alone. A text that does not check gives its first error, where `src` has it.
///
/// Why twice: a block's label is the text at its span (timeline.rs), so a check of `src` labels blocks as `src` spells them
/// (`kick e(4,16)`, `x?`) where the canonical text says `kick e(4, 16)`, `x?0.5`. About a quarter of the CC0 programs in
/// `examples/` and `site/examples/` would draw other labels from their own text (tests/view.rs pins it). The first check is
/// the one that says whether `src` checks, and where it does not; a text that is its canonical text is checked once.
pub fn checked(src: &str, env: &Env) -> Result<Compiled, ViewError> {
    let first = compiled(src, env)?;
    if first.text == src {
        return Ok(first);
    }
    let c = compiled(&first.text, env)?;
    if c.cid != first.cid {
        return Err(ViewError { message: "the canonical text checks to another program".into(), line: 0, col: 0 });
    }
    Ok(c)
}

/// The sections `check` reports (the stretches of one section merged, a repeated one listed each time), each with its play.
fn sections(c: &Compiled) -> Vec<VSection> {
    let mut out: Vec<VSection> = Vec::new();
    if !c.arranged || c.flat_clock {
        return out;
    }
    // the plays as timeline.rs counts them: a segment that chains is the play before it
    let mut play: Option<u32> = None;
    let mut next = 0u32;
    for s in &c.segments {
        let p = match (s.chain, play) {
            (true, Some(p)) => p,
            _ => {
                next += 1;
                next - 1
            }
        };
        play = Some(p);
        // a segment with no `section` header is the program's own timeline (an evolve with no sections)
        if s.header.is_none() {
            continue;
        }
        match out.last_mut() {
            Some(last) if s.chain => last.bars = last.bars.saturating_add(s.bars),
            _ => out.push(VSection { name: s.name.clone(), play: p, start: s.start, bars: s.bars }),
        }
    }
    out
}

/// target · role · inst, then → route; the id when there is none of them.
fn lane_label(target: &str, role: Option<&str>, inst: Option<&str>, route: Option<&str>, id: &str) -> String {
    let mut parts: Vec<String> = [Some(target), role, inst].into_iter().flatten().filter(|s| !s.is_empty()).map(str::to_string).collect();
    if let Some(r) = route.filter(|r| !r.is_empty()) {
        parts.push(format!("→ {r}"));
    }
    if parts.is_empty() {
        id.to_string()
    } else {
        parts.join(" · ")
    }
}

/// Is the sound of a sample private? Its declaration says `restricted-private` (a local file with no `license` is); a name the
/// program declares no asset for (it came from an import, a generated clip) is private when the program has private sounds. A
/// spoken sample is no asset: never private.
fn private_sample(name: &str, c: &Compiled) -> bool {
    match c.rights.assets.iter().find(|a| a.param.is_none() && a.name == name) {
        Some(a) => a.rights == AssetRights::RestrictedPrivate,
        None => !c.speech.iter().any(|s| s.name == name) && c.rights.private_sounds(),
    }
}

/// The view of a compiled program. [`view`] is what a host calls: this one is CID-pure only for a `Compiled` of a canonical text.
pub fn of(c: &Compiled) -> View {
    let tl = &c.timeline;
    let song_bars = c.report_bars().filter(|&b| b > 0);
    let plays_on = song_bars.is_none();
    // how far the drawing goes: the song (a program that plays on: the window), and every block and chip placed past it; a
    // chip's own bar is drawn (a chip at bar 10 needs bars 0 to 10), and so is a block's first bar
    let mut reach = 0.0f64;
    for b in &tl.blocks {
        reach = reach.max(f64::from(b.start) + f64::from(b.bars.max(1)));
    }
    for ch in &tl.chips {
        reach = reach.max(ch.start + ch.bars.or(ch.over).unwrap_or(0.0)).max(ch.start.floor() + 1.0);
    }
    let extent = song_bars.unwrap_or(PLAYS_ON_BARS).max(ceil_bars(reach)).max(1);
    let sections = sections(c);

    let lanes: Vec<VLane> = tl
        .lanes
        .iter()
        .map(|l| VLane {
            id: l.id.clone(),
            kind: l.kind,
            label: lane_label(&l.target, l.role.as_deref(), l.inst.as_deref(), l.route.as_deref(), &l.id),
            target: l.target.clone(),
            role: l.role.clone(),
            inst: l.inst.clone(),
            route: l.route.clone(),
        })
        .collect();
    let lane_at = |id: &str| lanes.iter().position(|l| l.id == id).unwrap_or(usize::MAX);

    let mut blocks: Vec<(usize, VBlock)> = tl
        .blocks
        .iter()
        .map(|b| {
            let private = b.sample.as_deref().is_some_and(|s| !s.is_empty() && private_sample(s, c));
            // a block of 0 bars plays the whole song where the song plays on: it fills the drawing
            let bars = if b.bars > 0 { b.bars } else { extent.saturating_sub(b.start) };
            let label = match (&b.sample, private) {
                (Some(s), true) => format!("{s} · private"),
                _ if !b.text.is_empty() => b.text.clone(),
                (Some(s), false) => s.clone(),
                (None, _) => String::new(),
            };
            (lane_at(&b.lane), VBlock { lane: b.lane.clone(), section: b.section.clone(), play: u32::try_from(b.play).unwrap_or(u32::MAX), start: b.start, bars, label, private })
        })
        .collect();
    blocks.sort_by_key(|(l, b)| (*l, b.start));

    let mut chips: Vec<(usize, VChip)> = tl
        .chips
        .iter()
        .map(|ch| {
            let mut at = vec![ch.start];
            if let Some(step) = ch.step.filter(|&e| e > 0.0 && e.is_finite()) {
                // repeats by its exact step (`every 2 beats`: half a bar) to the end of its section's play, else of the song,
                // else of the drawing; each repeat is the start plus a whole number of steps, so no error adds up
                let end = ch
                    .section
                    .as_deref()
                    .and_then(|name| sections.iter().find(|s| s.name == name && ch.start >= f64::from(s.start) && ch.start < s.end()))
                    .map_or(f64::from(song_bars.unwrap_or(extent)), VSection::end);
                for k in 1..MAX_REPEATS {
                    let x = ch.start + k as f64 * step;
                    if x >= end {
                        break;
                    }
                    at.push(x);
                }
            }
            // how long it holds: its `for`, else its ramp's `over`
            (lane_at(&ch.lane), VChip { lane: ch.lane.clone(), call: ch.call.clone(), label: ch.text.clone(), at, bars: ch.bars.or(ch.over) })
        })
        .collect();
    chips.sort_by_key(|(l, _)| *l);

    let map = c.tempo_map();
    View {
        cid: c.cid.clone(),
        version: crate::version::of_canonical(&c.text).number() as u8,
        tempo: map.constant_bpm(),
        tempo_changes: map.drives(),
        song_bars,
        seconds: if plays_on { None } else { c.report_seconds() },
        extent,
        plays_on,
        loops: c.looped,
        sections,
        lanes,
        blocks: blocks.into_iter().map(|(_, b)| b).collect(),
        chips: chips.into_iter().map(|(_, c)| c).collect(),
    }
}

/// `ceil` of a positive, finite number of bars, as a bar count (no float maths past the comparison).
fn ceil_bars(x: f64) -> u32 {
    if x.is_nan() || x <= 0.0 {
        return 0;
    }
    if x >= f64::from(u32::MAX) {
        return u32::MAX;
    }
    let whole = x as u32;
    if f64::from(whole) < x {
        whole + 1
    } else {
        whole
    }
}

fn opt_str(s: &Option<String>) -> JsonValue {
    s.clone().map_or(JsonValue::Null, JsonValue::str)
}

fn opt_num(n: Option<f64>) -> JsonValue {
    n.filter(|x| x.is_finite()).map_or(JsonValue::Null, JsonValue::Number)
}

fn uint(n: u32) -> JsonValue {
    JsonValue::int(i64::from(n))
}

impl View {
    /// The view as JSON (`beatscript.timeline-view/1`, keys in a fixed order: see the module's docs).
    pub fn to_json(&self) -> String {
        self.to_value().js_stringified()
    }

    /// [`View::to_json`] as a value.
    pub fn to_value(&self) -> JsonValue {
        let sections = self
            .sections
            .iter()
            .map(|s| JsonValue::Object(JsonObject::from_pairs([("name", JsonValue::str(s.name.clone())), ("play", uint(s.play)), ("start", uint(s.start)), ("bars", uint(s.bars))])))
            .collect();
        let lanes = self
            .lanes
            .iter()
            .map(|l| {
                JsonValue::Object(JsonObject::from_pairs([
                    ("id", JsonValue::str(l.id.clone())),
                    ("kind", JsonValue::str(l.kind)),
                    ("label", JsonValue::str(l.label.clone())),
                    ("target", JsonValue::str(l.target.clone())),
                    ("role", opt_str(&l.role)),
                    ("inst", opt_str(&l.inst)),
                    ("route", opt_str(&l.route)),
                ]))
            })
            .collect();
        let blocks = self
            .blocks
            .iter()
            .map(|b| {
                JsonValue::Object(JsonObject::from_pairs([
                    ("lane", JsonValue::str(b.lane.clone())),
                    ("section", JsonValue::str(b.section.clone())),
                    ("play", uint(b.play)),
                    ("start", uint(b.start)),
                    ("bars", uint(b.bars)),
                    ("label", JsonValue::str(b.label.clone())),
                    ("private", JsonValue::Bool(b.private)),
                ]))
            })
            .collect();
        let chips = self
            .chips
            .iter()
            .map(|c| {
                JsonValue::Object(JsonObject::from_pairs([
                    ("lane", JsonValue::str(c.lane.clone())),
                    ("call", JsonValue::str(c.call.clone())),
                    ("label", JsonValue::str(c.label.clone())),
                    ("at", JsonValue::Array(c.at.iter().map(|&x| opt_num(Some(x))).collect())),
                    ("bars", opt_num(c.bars)),
                ]))
            })
            .collect();
        JsonValue::Object(JsonObject::from_pairs([
            ("schema", JsonValue::str(SCHEMA)),
            ("cid", JsonValue::str(self.cid.clone())),
            ("version", JsonValue::int(i64::from(self.version))),
            ("tempo", opt_num(self.tempo)),
            ("tempo_changes", JsonValue::Bool(self.tempo_changes)),
            ("song_bars", self.song_bars.map_or(JsonValue::Null, uint)),
            ("seconds", opt_num(self.seconds)),
            ("extent", uint(self.extent)),
            ("plays_on", JsonValue::Bool(self.plays_on)),
            ("loops", JsonValue::Bool(self.loops)),
            ("sections", JsonValue::Array(sections)),
            ("lanes", JsonValue::Array(lanes)),
            ("blocks", JsonValue::Array(blocks)),
            ("chips", JsonValue::Array(chips)),
        ]))
    }

    /// The first section whose bars hold `bar` (from 0, fractional), or None (before or after every section, NaN, no sections).
    pub fn section_at(&self, bar: f64) -> Option<&VSection> {
        self.section_index(bar).map(|i| &self.sections[i])
    }

    /// [`View::section_at`] as its index in `sections` (a shell that keeps the sections' rows marks that one).
    pub fn section_index(&self, bar: f64) -> Option<usize> {
        if bar.is_nan() {
            return None;
        }
        self.sections.iter().position(|s| bar >= f64::from(s.start) && bar < s.end())
    }

    /// Where the playhead is drawn for the song at `bar` (from 0, fractional, as the runtime counts the song): a song is held
    /// to its length (0 to `song_bars`); a program that plays on goes round its drawing (`bar` modulo `extent`). 0 for NaN, a
    /// bar before 0, or a program that plays on at an infinite bar.
    pub fn playhead(&self, bar: f64) -> f64 {
        if bar.is_nan() || bar <= 0.0 {
            return 0.0;
        }
        match self.song_bars {
            Some(n) => bar.min(f64::from(n)),
            None if bar.is_finite() => bar % f64::from(self.extent.max(1)),
            None => 0.0,
        }
    }

    /// The bar a tap at `bar` (from 0, fractional) seeks to: the start of the bar it is in, within the song ([`snap_bar`] over
    /// `song_bars`; a program that plays on, over its drawing).
    pub fn snap(&self, bar: f64) -> u32 {
        snap_bar(bar, self.song_bars.unwrap_or(self.extent))
    }
}

/// Within this many seconds before a beat, a time is on that beat: what a media clock rounds a seek to (an audio element's time
/// just after a seek to a bar's first sample can read a hair before it, and floating point puts a bar line a hair early).
pub const ON_BEAT_S: f64 = 1e-4;

/// A program's **clock**: the second each bar starts at and the bar at each second, both ways through its tempo map (a section's
/// own `tempo`, a curve; 120 before its first tempo, as the runtime and the render play it), four beats a bar
/// ([`BEATS_PER_BAR`]). A player that keeps time in seconds (the audio of a render, a stream) tells the runtime where the song is
/// by it, and a page reads its position line and its time line off it, so none of them works a tempo out. Two counts of bars:
///
/// - **the song's** ([`Clock::seconds_at`], [`Clock::bar_at`], [`Clock::bars_in`], [`Clock::status_at`]): one pass, from its
///   first bar; past its end the last tempo holds.
/// - **the runtime's** ([`Clock::run_seconds`], [`Clock::run_bar`], [`Clock::run_beat`], [`Clock::bpm_at`],
///   [`Clock::bars_for`]): counted on from the first bar however many times a song that loops goes round, each pass on its
///   tempo map from its bar 0, as the runtime plays it (its `bar`, where `song_bar` starts again). For a program that does not
///   loop, the song's.
#[derive(Clone, Debug, PartialEq)]
pub struct Clock {
    tempo: TempoMap,
    song_bars: Option<u32>,
    loops: bool,
    sections: Vec<VSection>,
}

/// The runtime's status words at a time in the song ([`Clock::status_at`]): what a position line says (embed-model.js reads
/// them as it reads the runtime's own).
#[derive(Clone, Debug, PartialEq)]
pub struct Status {
    /// The song's bar, from 1.
    pub song_bar: u32,
    /// The bars the song has here (a render's, which may be fewer than the song's); None for a program that plays on.
    pub song_bars: Option<u32>,
    /// The section that plays then: its name, the bar in it (from 1) and its length.
    pub section: Option<(String, u32, u32)>,
}

impl Status {
    /// `{"song_bar","section","section_bar","section_bars"}` in a section, else `{"song_bar","song_bars"}` (no `song_bars` for a
    /// program that plays on).
    pub fn to_json(&self) -> String {
        let mut o: Vec<(&str, JsonValue)> = vec![("song_bar", uint(self.song_bar))];
        match &self.section {
            Some((name, bar, bars)) => {
                o.push(("section", JsonValue::str(name.clone())));
                o.push(("section_bar", uint(*bar)));
                o.push(("section_bars", uint(*bars)));
            }
            None => {
                if let Some(n) = self.song_bars {
                    o.push(("song_bars", uint(n)));
                }
            }
        }
        JsonValue::Object(JsonObject::from_pairs(o)).js_stringified()
    }
}

/// The floor of a bar count that is not negative, as a whole number of bars (0 for NaN, at most `u32::MAX`).
fn floor_bars(x: f64) -> u32 {
    if x.is_nan() || x <= 0.0 {
        return 0;
    }
    if x >= f64::from(u32::MAX) {
        return u32::MAX;
    }
    x as u32
}

/// A rational number of bars as the clock's data says it: `n/d`, in lowest terms.
fn rat_text(r: Rat) -> String {
    format!("{}/{}", r.numer(), r.denom())
}

fn rat_of(v: Option<&JsonValue>, what: &str) -> Result<Rat, String> {
    let s = v.and_then(JsonValue::as_str).ok_or_else(|| format!("the clock's data has no {what}"))?;
    let (n, d) = s.split_once('/').ok_or_else(|| format!("the clock's {what} is not n/d: {s}"))?;
    let (n, d) = (n.parse::<i64>().map_err(|_| format!("the clock's {what} is not n/d: {s}"))?, d.parse::<i64>().map_err(|_| format!("the clock's {what} is not n/d: {s}"))?);
    Rat::new(n, d).map_err(|_| format!("the clock's {what} is not a number of bars: {s}"))
}

fn u32_of(v: Option<&JsonValue>, what: &str) -> Result<u32, String> {
    let x = v.and_then(JsonValue::as_f64).ok_or_else(|| format!("the clock's data has no {what}"))?;
    if x.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(&x) {
        Ok(x as u32)
    } else {
        Err(format!("the clock's {what} is not a whole number: {x}"))
    }
}

fn f64_of(v: Option<&JsonValue>, what: &str) -> Result<f64, String> {
    v.and_then(JsonValue::as_f64).filter(|x| x.is_finite()).ok_or_else(|| format!("the clock's data has no {what}"))
}

impl Clock {
    /// The clock of a compiled program: its tempo map, the song's length (`song_bars`), whether it loops and its sections.
    pub fn of(c: &Compiled) -> Clock {
        Clock { tempo: c.tempo_map().clone(), song_bars: c.report_bars().filter(|&b| b > 0), loops: c.looped, sections: sections(c) }
    }

    /// The one tempo the song plays at, from its first bar to its last: the view's `tempo` (`TempoMap::constant_bpm`). None when
    /// the program says no tempo, or its tempo moves (the view's `tempo_changes`).
    pub fn tempo(&self) -> Option<f64> {
        self.tempo.constant_bpm()
    }

    /// The clock's own data as JSON ([`CLOCK_SCHEMA`]): the tempos of its tempo map, each where it begins (`at`, bars as `n/d`),
    /// its first and last BPM (`from`, `to`), its ramp's length (`over`, bars as `n/d`, `0/1` for a plain tempo) and its shape;
    /// the song's length (`song_bars`, `null` for a program that plays on), whether it loops, and its sections. What a host that
    /// built the clock away from where it is read (a Worker) hands on; [`Clock::from_data`] rebuilds the same clock from it, every
    /// answer the same to the bit, without the program or a check.
    ///
    /// ```text
    /// {"schema":"beatscript.clock/1","tempos":[{"at","from","to","over","shape"}],"song_bars","loops","sections":[{"name","play","start","bars"}]}
    /// ```
    pub fn data(&self) -> String {
        let tempos = self
            .tempo
            .events()
            .iter()
            .map(|e| {
                JsonValue::Object(JsonObject::from_pairs([
                    ("at", JsonValue::str(rat_text(e.at))),
                    ("from", JsonValue::Number(e.from)),
                    ("to", JsonValue::Number(e.to)),
                    ("over", JsonValue::str(rat_text(e.over))),
                    ("shape", JsonValue::str(e.shape.name())),
                ]))
            })
            .collect();
        let sections = self
            .sections
            .iter()
            .map(|s| JsonValue::Object(JsonObject::from_pairs([("name", JsonValue::str(s.name.clone())), ("play", uint(s.play)), ("start", uint(s.start)), ("bars", uint(s.bars))])))
            .collect();
        JsonValue::Object(JsonObject::from_pairs([
            ("schema", JsonValue::str(CLOCK_SCHEMA)),
            ("tempos", JsonValue::Array(tempos)),
            ("song_bars", self.song_bars.map_or(JsonValue::Null, uint)),
            ("loops", JsonValue::Bool(self.loops)),
            ("sections", JsonValue::Array(sections)),
        ]))
        .js_stringified()
    }

    /// The clock [`Clock::data`] gave: its tempo map built again from its tempos (so its seconds are the same, to the bit), the
    /// song's length, whether it loops and its sections. An error, in words, for data that is not a clock's.
    pub fn from_data(data: &str) -> Result<Clock, String> {
        let v = JsonValue::parse(data).map_err(|e| format!("the clock's data is not JSON: {e}"))?;
        if v.get("schema").and_then(JsonValue::as_str) != Some(CLOCK_SCHEMA) {
            return Err(format!("the data is not a clock's ({CLOCK_SCHEMA})"));
        }
        let mut events = Vec::new();
        for t in v.get("tempos").and_then(JsonValue::as_array).ok_or("the clock's data has no tempos")? {
            let shape = t.get("shape").and_then(JsonValue::as_str).ok_or("a tempo of the clock's data has no shape")?;
            let shape = Shape::from_name(shape).ok_or_else(|| format!("the clock's shape is none: {shape}"))?;
            let (from, to) = (f64_of(t.get("from"), "tempo's from")?, f64_of(t.get("to"), "tempo's to")?);
            events.push(TempoEvent::ramp(rat_of(t.get("at"), "tempo's at")?, from, to, rat_of(t.get("over"), "tempo's over")?, shape, Span::default()));
        }
        let song_bars = match v.get("song_bars") {
            None | Some(JsonValue::Null) => None,
            n => Some(u32_of(n, "song_bars")?),
        };
        let loops = v.get("loops").and_then(JsonValue::as_bool).ok_or("the clock's data has no loops")?;
        let mut sections = Vec::new();
        for s in v.get("sections").and_then(JsonValue::as_array).ok_or("the clock's data has no sections")? {
            let name = s.get("name").and_then(JsonValue::as_str).ok_or("a section of the clock's data has no name")?.to_string();
            sections.push(VSection { name, play: u32_of(s.get("play"), "section's play")?, start: u32_of(s.get("start"), "section's start")?, bars: u32_of(s.get("bars"), "section's bars")? });
        }
        Ok(Clock { tempo: TempoMap::new(events), song_bars, loops, sections })
    }

    /// One pass of a song that loops, in bars and in seconds; None for a program that does not go round.
    fn pass(&self) -> Option<(f64, f64)> {
        let n = self.song_bars.filter(|_| self.loops)?;
        let secs = self.tempo.seconds_at(n);
        (secs > 0.0 && secs.is_finite()).then_some((f64::from(n), secs))
    }

    /// Seconds from the song's first bar to `bar` (from 0, fractional); 0 at or before 0, and for a bar that is not finite.
    pub fn seconds_at(&self, bar: f64) -> f64 {
        if bar.is_finite() {
            self.tempo.seconds_at_f(bar)
        } else {
            0.0
        }
    }

    /// The song's bar (from 0, fractional) `seconds` after its first: the inverse of [`Clock::seconds_at`]. A time within
    /// [`ON_BEAT_S`] before a beat is on that beat (a seek to a bar's start is in that bar). 0 at or before 0, and for a time
    /// that is not finite.
    pub fn bar_at(&self, seconds: f64) -> f64 {
        if !seconds.is_finite() || seconds <= 0.0 {
            return 0.0;
        }
        let bar = self.tempo.bar_at(seconds);
        let beat = bar * BEATS_PER_BAR;
        let next = beat.ceil();
        if next > beat && self.tempo.seconds_at_f(next / BEATS_PER_BAR) - seconds <= ON_BEAT_S {
            next / BEATS_PER_BAR
        } else {
            bar
        }
    }

    /// The most whole bars of the song that fit in `seconds` (0 for none): what a render capped at so many seconds holds.
    pub fn bars_in(&self, seconds: f64) -> u32 {
        floor_bars(self.bar_at(seconds))
    }

    /// Seconds from the first bar to the runtime's bar `bar` (from 0, fractional): a song that loops goes round its tempo map
    /// each pass. 0 at or before 0, and for a bar that is not finite.
    pub fn run_seconds(&self, bar: f64) -> f64 {
        if !bar.is_finite() || bar <= 0.0 {
            return 0.0;
        }
        match self.pass() {
            Some((n, secs)) => {
                let k = (bar / n).floor();
                k * secs + self.seconds_at(bar - k * n)
            }
            None => self.seconds_at(bar),
        }
    }

    /// The runtime's bar (from 0, fractional) `seconds` after the first: the inverse of [`Clock::run_seconds`] (a song that
    /// loops goes round), on a beat within [`ON_BEAT_S`] before it. 0 at or before 0, and for a time that is not finite.
    pub fn run_bar(&self, seconds: f64) -> f64 {
        if !seconds.is_finite() || seconds <= 0.0 {
            return 0.0;
        }
        match self.pass() {
            Some((n, secs)) => {
                let k = (seconds / secs).floor();
                k * n + self.bar_at(seconds - k * secs)
            }
            None => self.bar_at(seconds),
        }
    }

    /// [`Clock::run_bar`] in beats ([`BEATS_PER_BAR`] a bar): the `beat` of the grid a player that keeps time in seconds gives
    /// the runtime.
    pub fn run_beat(&self, seconds: f64) -> f64 {
        self.run_bar(seconds) * BEATS_PER_BAR
    }

    /// The tempo `seconds` after the first bar, at the runtime's bar there (a song that loops: at its bar in this pass); 120
    /// before the program's first tempo.
    pub fn bpm_at(&self, seconds: f64) -> f64 {
        let bar = self.run_bar(seconds);
        let bar = match self.pass() {
            Some((n, _)) => bar - (bar / n).floor() * n,
            None => bar,
        };
        self.tempo.declared_at_f(bar).unwrap_or(DEFAULT_BPM)
    }

    /// The whole bars, as the runtime counts them, a play of `seconds` takes: the first bar line at or past it (a play of so
    /// many minutes ends on a bar line; a song that loops goes round); at least 1.
    pub fn bars_for(&self, seconds: f64) -> u32 {
        if !seconds.is_finite() || seconds <= 0.0 {
            return 1;
        }
        let bar = self.run_bar(seconds);
        // the bar line at `seconds` itself, or the next one (a bar a hair past a whole one is that one)
        let whole = floor_bars(bar);
        let up = if bar - f64::from(whole) > 1e-9 { whole.saturating_add(1) } else { whole };
        up.max(1)
    }

    /// The runtime's status words at `seconds` into one pass of the song: the song's bar (from 1), held to `bars` (the bars a
    /// render holds; 0: the song's), and the section that plays there, with the bar in it and its length; else the bars.
    pub fn status_at(&self, seconds: f64, bars: u32) -> Status {
        let cap = if bars > 0 { Some(bars) } else { self.song_bars };
        let mut song_bar = floor_bars(self.bar_at(seconds)).saturating_add(1);
        if let Some(c) = cap {
            song_bar = song_bar.min(c.max(1));
        }
        let at = f64::from(song_bar - 1);
        let section = self.sections.iter().find(|s| at >= f64::from(s.start) && at < s.end()).map(|s| (s.name.clone(), song_bar - s.start, s.bars));
        Status { song_bar, song_bars: cap, section }
    }
}

/// The bar ruler's label step at `px_per_bar` css px a bar: the least of 1, 2, 4 ... bars (a power of two, at most
/// [`RULER_MAX_STEP`]) that puts two labels at least [`RULER_MIN_PX`] apart, so a long song on a narrow strip has few labels,
/// never a crowd; the widest step for a width that is not a positive number.
pub fn ruler_step(px_per_bar: f64) -> u32 {
    if px_per_bar.is_nan() || px_per_bar <= 0.0 {
        return RULER_MAX_STEP;
    }
    let mut step = 1u32;
    while step < RULER_MAX_STEP && f64::from(step) * px_per_bar < RULER_MIN_PX {
        step *= 2;
    }
    step
}

/// The bar a tap at `bar` (from 0, fractional) seeks to: the start of the bar it is in, within the song (0 to
/// `song_bars - 1`; 0 for NaN, a negative bar or a song of no bars).
pub fn snap_bar(bar: f64, song_bars: u32) -> u32 {
    let last = song_bars.saturating_sub(1);
    if bar.is_nan() || bar <= 0.0 {
        return 0;
    }
    if bar >= f64::from(last) {
        return last;
    }
    // 0 < bar < last: the cast floors
    bar as u32
}
