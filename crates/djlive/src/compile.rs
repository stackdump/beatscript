//! From the syntax tree to what plays: pattern lines become one raw-nets envelope per deck (the
//! piano-roll form, `djengine::roll`, so they take the engine's own path onto a deck and get a
//! share CID), control lines become calls on the control-language registry. Pure and
//! deterministic: the same text compiles to the same envelopes, the same CIDs.

use std::collections::BTreeMap;

use djengine::cid;
use djengine::fx::master_auto::AutoProfile;
use djengine::fx::master_targets::GENRES;
use djengine::json::{JsonObject, JsonValue};

use crate::ast::*;
use crate::diag::{Diagnostic, Span};
use crate::docall;
use crate::dur::Dur;
use crate::env::Env;
use crate::expand::{self, FlatLine};
use crate::music::{self, Key};
use crate::parse::{self, PARAMS, ROLES};
use crate::pattern::{self, Ctx, Sound};
use crate::print;
use crate::rat::Rat;

pub const MOVES: [&str; 6] = ["filter_exit", "echo_out", "loop_roll", "bass_swap", "phrase_sync", "vocoder_handoff"];
/// Bars in a phrase.
pub const PHRASE_BARS: u32 = 8;
/// The longest one net may be, in bars: the roll's 1024 sixteenth steps (`djrust::roll::MAX_STEPS`, from the
/// Swift piano roll). A deck whose parts take longer to come round is chained from nets of this length.
pub const MAX_BARS: u64 = 64;
/// The longest a program may be, in bars: the most any alternation may take to come round, the most a
/// timeline may add up to.
pub const MAX_SONG_BARS: u64 = 16384;
/// What an `against` ring's offset counts a step in (djrust `pflow::OFFSET_DIVS`): 960ths.
pub const CROSS_DIVS: u16 = 960;

/// One note of a part in one cycle.
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub step: u8,
    pub note: u8,
    pub dur: u8,
    pub vel: u8,
    /// `e2!`: an accent (a 303's, and a hard hit anywhere).
    pub accent: bool,
    /// `e3^`: a slide into the next step.
    pub slide: bool,
    /// `x.` `x&` `x:3`: a ghost (already in `vel`), a flam, a ratchet.
    pub marks: Marks,
    /// Where in the text it came from: an index into its part's `spans` (u32::MAX: unknown). Not part of
    /// what a hit is: two hits are equal whatever text wrote them.
    pub sid: u32,
    /// The syllable a formant voice sings on it (`djrust::fx::formant::Syllable::code`; 0: none): a sung
    /// line's part (sing.rs, "In the nets").
    pub syl: u32,
}

impl PartialEq for Hit {
    fn eq(&self, o: &Hit) -> bool {
        (self.step, self.note, self.dur, self.vel, self.accent, self.slide, self.marks, self.syl) == (o.step, o.note, o.dur, o.vel, o.accent, o.slide, o.marks, o.syl)
    }
}

/// What a part with chance could play: the part's cycles read with every `?` hit kept and every option of a `choose` stacked
/// (`ChanceCtx::all`), a bound the constraints (`assert never ...`, constraint.rs) are judged on. Empty for a part with no
/// chance. It is not part of what a part is: two parts are equal whatever it says, as two hits are whatever text wrote them.
#[derive(Clone, Debug, Default)]
pub struct MayGrid(pub Vec<Vec<Hit>>);

impl PartialEq for MayGrid {
    fn eq(&self, _: &MayGrid) -> bool {
        true
    }
}

/// A tonal part's envelope beyond its notes: `glide=` (a slide `^` bends into the next note over that many ms),
/// `decay=` (each note's tail, ms) and `pitch-drop=` (each note starts that many semitones high and falls onto
/// its pitch), and the acid voice's knobs (`cutoff=` `res=` `env=` `accent=` `drive=`, [`ACID_PARAMS`]). None of
/// them set is a part as it always was.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PartExpr {
    pub glide_ms: Option<u16>,
    pub decay_ms: Option<u16>,
    pub pitch_drop: Option<u8>,
    pub acid: djengine::pflow::AcidKnobs,
    /// The resonator voice's knobs ([`RES_PARAMS`]): `bright=`, `structure=`, `mix=` 0..100 and `exciter=noise|impulse`.
    pub res: djengine::pflow::ResKnobs,
    /// `gain=+6db`: the part's level in dB on top of its velocities ([`GAIN_DB`]), carried on every note's binding
    /// (`"gain"`), only when set and not 0.
    pub gain_db: Option<i8>,
    /// `swing=0.2`: how late the part's off sixteenths play, in hundredths of a sixteenth (the swing / 2, as the program's
    /// `swing` reads), carried on those notes' bindings (`"late"`), only when set and not 0.
    pub late: Option<u8>,
    /// `late=-5..12`, `strum=3..9`, `tilt=16`: how a hand plays the part ([`Hand`]).
    pub hand: Hand,
}

/// How a hand plays a part (docs/BEATSCRIPT.md, "Playing like a hand"): where each step really falls (`late=`), how a chord's
/// notes are spread (`strum=`) and how the last of them compares with the first (`tilt=`). Milliseconds, whatever the tempo, and
/// drawn from the part's seed, the bar and the step, so a program plays the same way every time. Nothing set is a part exactly on
/// the grid, as it always was.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hand {
    /// `late=LO..HI`: how many ms after its place each step sounds, below 0 before it. The notes of a step move together.
    pub late: Option<(i16, i16)>,
    /// `strum=LO..HI`: the ms from each note of a chord to the next, from the lowest up; below 0 from the highest down.
    pub strum: Option<(i16, i16)>,
    /// `tilt=N`: how much louder (or, below 0, softer) the last note of a chord is than the first, percent.
    pub tilt: Option<i8>,
    /// What the draws are made from: the part's `seed=`, else its deck and role (so no other change to the part moves them).
    pub seed: u32,
}

/// The hand's params of a part. Like the acid knobs and `gain=` they are no reserved words (`let late = ...` still names a value).
pub const HAND_PARAMS: [&str; 3] = ["late", "strum", "tilt"];
/// The range of `late=`, ms from the note's place: a step may come early by no more than this.
pub const LATE_MS: (f64, f64) = (-50.0, 100.0);
/// The range of `strum=`, ms from string to string.
pub const STRUM_MS: (f64, f64) = (-60.0, 60.0);
/// The range of `tilt=`, percent.
pub const TILT: (f64, f64) = (-90.0, 100.0);

impl Hand {
    /// A draw from `lo` to `hi`, near the middle more often than at the ends, as hands are (the mean of two even draws).
    fn draw(&self, what: &str, role: &str, bar: usize, step: u8, (lo, hi): (i16, i16)) -> i32 {
        if lo == hi {
            return i32::from(lo);
        }
        let h = fnv(&format!("{}:{role}:{bar}:{step}:{what}", self.seed));
        let at = f64::from((h & 0xffff) + (h >> 16)) / 131_070.0;
        i32::from(lo) + (at * f64::from(hi - lo)).round() as i32
    }

    /// The ms the note `h` of `bar` (whose hits are `hits`) sounds from its place, and its velocity.
    fn play(&self, role: &str, bar: usize, hits: &[Hit], h: &Hit) -> (i32, u8) {
        let mut ms = self.late.map_or(0, |r| self.draw("late", role, bar, h.step, r));
        let mut vel = h.vel;
        if self.strum.is_some() || self.tilt.is_some() {
            // the note's place in its chord, from the lowest up
            let chord = hits.iter().filter(|o| o.step == h.step && o.marks.offset == h.marks.offset);
            let (mut n, mut k) = (0, 0);
            for o in chord {
                n += 1;
                k += i32::from(o.note < h.note);
            }
            let gap = self.strum.map_or(0, |r| self.draw("strum", role, bar, h.step, r));
            if gap < 0 {
                k = n - 1 - k;
            }
            ms += gap.abs() * k;
            if let (Some(t), true) = (self.tilt, n > 1) {
                let by = 1.0 + f64::from(t) / 100.0 * f64::from(k) / f64::from(n - 1);
                vel = (f64::from(vel) * by).round().clamp(1.0, 127.0) as u8;
            }
        }
        (ms, vel)
    }

    /// How early the part's earliest step may sound, ms.
    pub fn early(&self) -> u8 {
        self.late.map_or(0, |(lo, _)| (-lo).max(0) as u8)
    }
}

/// `gain=` on a part: its level, whole dB, on top of `vel=` (a pad louder than velocity 127 makes it, or a part turned
/// down inside its deck; `level` and `trim` move the whole deck). Not a reserved word (`let gain = ...` still names a
/// value), like the acid knobs. `gain=+6db`, `gain=-3db` and `gain=6` are the same; the canonical form is `gain=+6db`.
pub const GAIN_PARAM: &str = "gain";
/// The range of `gain=`, dB.
pub const GAIN_DB: (f64, f64) = (-24.0, 24.0);

/// The resonator voice's knobs a tonal part may turn (`deck B: melody ... inst=resonator-bell bright=70 structure=40
/// exciter=impulse mix=10`): `bright=` how bright the strike is and how long the high partials ring, `structure=` the
/// string's pluck position or a body's partials (0 harmonic, 50 its own, 100 stretched), `mix=` how much of the dry
/// excitation is heard, each 0 to 100, and `exciter=` `noise` or `impulse`. `decay=` (ms) is the body's ring. Carried on
/// every note's binding only when set; a voice that is not a resonator ignores them (`check` says so).
pub const RES_PARAMS: [&str; 4] = ["bright", "structure", "exciter", "mix"];
/// What `exciter=` takes.
pub const RES_EXCITERS: [&str; 2] = ["noise", "impulse"];

/// Is the voice `inst` the resonator voice (an entry of the engine's instrument table that plays its `"resonator"` engine)?
pub fn is_resonator(inst: &str) -> bool {
    djengine::wave::instruments::InstrumentTable::shared().entries.get(inst).and_then(|e| e.get("engine")).and_then(JsonValue::as_str) == Some("resonator")
}

/// `swing=` on a part: its own swing, on the program's `swing` scale (0 to 1: every odd sixteenth of the part sounds
/// `s / 2` of a sixteenth after its place), on top of the program's (a hat that swings over a straight clap; a section's
/// parts may each swing their own amount). `swing` is already a word of the language, so this reserves nothing new.
pub const SWING_PARAM: &str = "swing";

/// The acid voice's knobs a tonal part may turn (`deck B: bass ... inst=acid-bass cutoff=400 res=80`): `cutoff=` the
/// filter's floor in Hz ([`ACID_CUTOFF`]), and `res=` (resonance), `env=` (the envelope's depth), `accent=` (how much
/// an accent does), `drive=` (the filter's saturation) and `tone=` (the oscillator, from a sine at 0 to the 303's saw at 100:
/// a round, dark bass that still takes `!` and `^`), each 0 to 100, a knob's turn. Each is carried on every note's
/// binding (`cutoff`, `res`, `env`, `accent`, `drive`), only when set, so no part without them moves. They are not
/// reserved words (`section drive` is still a section), and a voice that is not the acid voice ignores them (`check` says so).
pub const ACID_PARAMS: [&str; 6] = ["cutoff", "res", "env", "accent", "drive", "tone"];
/// The range of `cutoff=`, Hz; the knobs' range, a turn of 0 to 100.
pub const ACID_CUTOFF: (f64, f64) = (20.0, 12000.0);
pub const ACID_KNOB: (f64, f64) = (0.0, 100.0);

/// What a slide `^` glides in on a voice that slides by itself when its part gives no `glide=`, ms: a 303's slide.
pub const SELF_SLIDE_MS: u16 = 60;

/// Does the voice `inst` slide by itself on a `^`, as a 303 does? The acid voices (`acid`, `acid-square`): the entries of
/// the engine's instrument table that play its `"acid"` engine. Every other voice's `^` holds its note, and bends only with
/// `glide=`. On such a voice the note a `^` is on also says `"slide": true`, so it holds its gate until the glide comes.
pub fn slides_by_itself(inst: &str) -> bool {
    djengine::wave::instruments::InstrumentTable::shared().entries.get(inst).and_then(|e| e.get("engine")).and_then(JsonValue::as_str) == Some("acid")
}

/// The range of each: `glide=` and `decay=` in milliseconds, `pitch-drop=` in semitones.
pub const GLIDE_MS: (f64, f64) = (1.0, 2000.0);
pub const DECAY_MS: (f64, f64) = (10.0, 10000.0);
pub const PITCH_DROP: (f64, f64) = (1.0, 24.0);

/// A part: a role's notes, cycle by cycle.
#[derive(Clone, Debug, PartialEq)]
pub struct PartIr {
    pub role: String,
    pub instrument: Option<String>,
    /// `sound=synth:reese`: the role's sound option, set on the deck once the net lands.
    pub sound: Option<String>,
    /// `kit=drums-808`: a drum part's kit.
    pub kit: Option<String>,
    /// `route=td3`: the part is also sent to the TD-3 (accents and slides riding along).
    pub route: Option<String>,
    /// `vel=70..100`: each hit's velocity is picked by a hash of its bar, step and note.
    pub vel_range: Option<(i32, i32)>,
    /// The places in the text each hit came from (its `sid` is an index here): the token, the terms round it,
    /// the part, the line, and the calls that expanded it. The tokens and their `let` and `def` sources are all
    /// there, so a hit lights both the call site and the def body.
    pub spans: Vec<Vec<Span>>,
    /// The calls and repeats that expanded the part's line (innermost first): the call sites to light with it.
    pub via: Vec<Span>,
    /// The part as the canonical text says it.
    pub text: String,
    /// `hihat/12`: the part's own cycle in sixteenth steps (16 for a part with none): F6, meter.rs.
    pub cycle_steps: u32,
    /// `cycles[c]`: the hits of pattern cycle `c` (the part's own alternations make them differ).
    pub cycles: Vec<Vec<Hit>>,
    /// The part has chance in it (`?`, `choose`, `maybe`): it differs every bar, so it has no period (L-10).
    pub chance: bool,
    /// The bars the part's alternations and its own cycle take to come round, before any chance is unrolled (what its
    /// period is without the dice): the same wherever the part is placed (L-10, L-21).
    pub structural_bars: u64,
    /// `glide=` `decay=` `pitch-drop=`.
    pub expr: PartExpr,
    /// What the part could play, a bar at a time as `cycles` is, when it has chance (empty otherwise): see [`MayGrid`].
    pub may: MayGrid,
    /// After a `jux`: the part's right copy, a part of the same role that plays on the right (the part itself on the left).
    /// It rides inside its owner, so everything that keys a deck's parts by role sees one part; the envelope writes it as
    /// a net of its own ([`DeckIr::envelope`]).
    pub twin: Option<Box<PartIr>>,
    /// The seed a part with chance draws its dice from: its own `seed=`, else the one its deck and its text make (L-05). None for a
    /// part with no chance. A part written with it (`seed=N`) on another deck plays the same hits (stored.rs).
    pub seed: Option<u32>,
}

/// How many parts of a deck may have a twin before `check` says each one plays a second set of voices.
pub const MAX_TWINNED: usize = 4;

/// Where a `jux`'d part and its twin sit: the part hard left, the twin hard right (the engine's `track.pan`, -1 to 1).
pub const JUX_PAN: f64 = 1.0;

/// The net id of a part's twin: the role and this (a name the share format takes, and no other part has).
pub const TWIN_SUFFIX: &str = "_r";

impl PartIr {
    /// The grids of hits a change to the part's notes must reach alike: `cycles`, and the chance grid `may` where it has one
    /// (a rotation, a transposition or a thinning of the part is one of the notes it may play too).
    pub fn grids_mut(&mut self) -> Vec<&mut Vec<Vec<Hit>>> {
        let mut grids = vec![&mut self.cycles];
        if !self.may.0.is_empty() {
            grids.push(&mut self.may.0);
        }
        grids
    }

    /// A fingerprint of what the part plays (not how it was written).
    pub fn fingerprint(&self) -> String {
        let mut j = self.json(0, self.cycles.len().max(1));
        if let JsonValue::Object(o) = &mut j {
            for (k, v) in [("sound", &self.sound), ("kit", &self.kit), ("route", &self.route)] {
                if let Some(v) = v {
                    o.set(k, JsonValue::str(v.clone()));
                }
            }
            // the twin is part of what the part plays: a hot reload that only moves it must reload
            if let Some(t) = &self.twin {
                o.set("twin", t.json(0, t.cycles.len().max(1)));
            }
        }
        cid::share_cid(&j)
    }

    fn json(&self, phase: usize, period: usize) -> JsonValue {
        let n = self.cycles.len().max(1);
        let mut notes = Vec::new();
        let bars: Vec<&[Hit]> = (0..period).map(|bar| self.cycles.get((bar + phase) % n).map_or(&[][..], |c| c.as_slice())).collect();
        // `glide=`: a note glides when the step before it (the net comes round, so the last step is before the
        // first) has a slide on it. On a voice that slides by itself (the acid voice) a slide glides without it, in a 303's time.
        let self_sliding = self.instrument.as_deref().is_some_and(slides_by_itself);
        let glide = self.expr.glide_ms.or(self_sliding.then_some(SELF_SLIDE_MS)).filter(|_| bars.iter().any(|b| b.iter().any(|h| h.slide)));
        let mut slid = glide.is_some() && bars.iter().rev().find(|b| !b.is_empty()).is_some_and(|b| {
            let last = b.iter().map(|h| h.step).max().unwrap_or(0);
            b.iter().any(|h| h.step == last && h.slide)
        });
        let (mut at, mut sliding) = (usize::MAX, false);
        for (bar, hits) in bars.iter().enumerate() {
            for h in hits.iter() {
                let step = bar * 16 + usize::from(h.step);
                if step != at {
                    if at != usize::MAX {
                        slid = sliding;
                    }
                    (at, sliding) = (step, false);
                }
                sliding |= h.slide;
                let (nudge, vel) = self.expr.hand.play(&self.role, (bar + phase) % n, hits, h);
                let mut note = vec![JsonValue::int(step as i64), JsonValue::int(i64::from(h.note)), JsonValue::int(i64::from(h.dur)), JsonValue::int(i64::from(vel))];
                // how the note is played, only what is set: a part with none of it keeps its envelope and its CID
                let mut x = JsonObject::new();
                if let (Some(ms), true) = (glide, slid) {
                    x.set("glide", JsonValue::int(i64::from(ms)));
                }
                if let Some(ms) = self.expr.decay_ms {
                    x.set("decay", JsonValue::int(i64::from(ms)));
                }
                if let Some(st) = self.expr.pitch_drop {
                    x.set("pitchDrop", JsonValue::int(i64::from(st)));
                }
                set_acid(&mut x, &self.expr.acid);
                // the resonator voice's knobs (djrust `ResKnobs`), only those set
                for (k, v) in [("bright", self.expr.res.bright), ("structure", self.expr.res.structure), ("mix", self.expr.res.mix)] {
                    if let Some(v) = v {
                        x.set(k, JsonValue::int(i64::from(v)));
                    }
                }
                if let Some(e) = self.expr.res.exciter {
                    x.set("exciter", JsonValue::str(e.id()));
                }
                if let Some(g) = self.expr.gain_db.filter(|g| *g != 0) {
                    x.set("gain", JsonValue::int(i64::from(g)));
                }
                if let Some(late) = self.expr.late.filter(|l| *l > 0 && h.step % 2 == 1) {
                    x.set("late", JsonValue::int(i64::from(late)));
                }
                // a hand's own timing, ms (djrust `NoteExpr::nudge`)
                if nudge != 0 {
                    x.set("nudge", JsonValue::int(i64::from(nudge)));
                }
                if let Some(r) = h.marks.ratchet {
                    x.set("ratchet", JsonValue::int(i64::from(r)));
                }
                // on a voice that slides by itself the note a slide leaves says so: its gate stays open for the glide,
                // as a 303's does on a slide step (the last step's length is cut at the ring's end, the gate must not be)
                if self_sliding && glide.is_some() && h.slide {
                    x.set("slide", JsonValue::Bool(true));
                }
                if h.marks.flam {
                    x.set("flam", JsonValue::Bool(true));
                }
                // an `against` ring's note between the sixteenths: how far into its step, in 960ths (djrust `NoteExpr::offset`)
                if h.marks.offset > 0 {
                    x.set("offset", JsonValue::int(i64::from(h.marks.offset)));
                }
                // a sung note says its syllable (only then: a part without one keeps its envelope): the plain
                // string when that is all, inside the object when the note is also played some way
                let syl = djengine::fx::formant::Syllable::from_code(h.syl);
                if x.is_empty() {
                    if let Some(syl) = syl {
                        note.push(JsonValue::str(syl.text()));
                    }
                } else {
                    if let Some(syl) = syl {
                        x.set("syl", JsonValue::str(syl.text()));
                    }
                    note.push(JsonValue::Object(x));
                }
                notes.push(JsonValue::Array(note));
            }
        }
        let mut o = JsonObject::new();
        if let Some(i) = &self.instrument {
            o.set("instrument", JsonValue::str(i.clone()));
        }
        o.set("notes", JsonValue::Array(notes));
        JsonValue::Object(o)
    }
}

/// A deck's net: its parts, and how many bars it takes to come round.
#[derive(Clone, Debug, PartialEq)]
pub struct DeckIr {
    pub deck: Deck,
    pub period: usize,
    pub parts: Vec<PartIr>,
    pub tempo: Option<f64>,
    pub swing: Option<f64>,
    pub key: Option<Key>,
    /// How long every note of the program is held back, ms, so that its earliest hand (`late=-8..5`) can come before the beat:
    /// the same on every deck and in every section, 0 in a program where nothing is early.
    pub ahead: u8,
}

impl DeckIr {
    /// The raw-nets envelope (`djengine::roll::envelope`) of the net starting `phase` bars into
    /// its pattern: bar 0 of the net plays pattern cycle `phase`, so a net swapped in on a bar
    /// line goes on from where the old one was.
    pub fn envelope(&self, phase: usize) -> JsonValue {
        let mut parts = JsonObject::new();
        for p in &self.parts {
            let mut part = p.json(phase, self.period);
            // a part with a twin (`jux`) plays hard left, and its twin is a net of the same role hard right
            if let Some(t) = &p.twin {
                if let JsonValue::Object(o) = &mut part {
                    o.set("pan", JsonValue::Number(-JUX_PAN));
                }
                let mut twin = t.json(phase, self.period);
                if let JsonValue::Object(o) = &mut twin {
                    o.set("role", JsonValue::str(p.role.clone()));
                    o.set("pan", JsonValue::Number(JUX_PAN));
                }
                parts.set(p.role.as_str(), part);
                parts.set(format!("{}{TWIN_SUFFIX}", p.role), twin);
            } else {
                parts.set(p.role.as_str(), part);
            }
        }
        let mut o = JsonObject::new();
        o.set("name", JsonValue::str(format!("live deck {}", self.deck.name())));
        o.set("parts", JsonValue::Object(parts));
        o.set("steps", JsonValue::int(self.period as i64 * 16));
        if let Some(t) = self.tempo {
            o.set("tempo", JsonValue::Number(t));
        }
        if let Some(s) = self.swing {
            // the setting is 0..1 and djrust's project swing 0..100, the share of half a sixteenth each off-step is late
            // (wave/runner.rs: swing / 100 * sixteenth * 0.5): `swing 0.6` is beats' 60, 0.3 of a sixteenth (BEATSCRIPT.md, Settings)
            // (rounded to 1e-9 so that 0.15 is 15, not 15.000000000000002, in the envelope and its CID)
            o.set("swing", JsonValue::Number((s * 100.0 * 1e9).round() / 1e9));
        }
        if self.ahead > 0 {
            o.set("ahead", JsonValue::int(i64::from(self.ahead)));
        }
        if let Some(k) = self.key {
            o.set("key", JsonValue::str(k.text()));
        }
        match djengine::roll::envelope(&JsonValue::Object(o)) {
            Ok(e) => e,
            Err(e) => JsonValue::str(format!("roll: {e}")),
        }
    }

    /// The share CID of the net at phase 0: the same text gives the same one.
    pub fn net_cid(&self) -> String {
        cid::share_cid(&self.envelope(0))
    }

    /// What was loaded: the net, and the sounds set on it after it lands.
    pub fn load_key(&self) -> String {
        let mut k = self.net_cid();
        for (role, opt) in self.sounds() {
            k.push_str(&format!("|{role}={opt}"));
        }
        k
    }

    /// (role, option) for every part with its own `sound=` or `kit=`.
    pub fn sounds(&self) -> Vec<(String, String)> {
        let mut v = Vec::new();
        for p in &self.parts {
            if let Some(s) = &p.sound {
                v.push((p.role.clone(), s.clone()));
            }
            if let Some(k) = &p.kit {
                v.push((p.role.clone(), format!("kit:{k}")));
            }
        }
        v
    }

    /// The part to send to the TD-3 (`route=td3`), if any.
    pub fn td3_part(&self) -> Option<&PartIr> {
        self.parts.iter().find(|p| p.route.as_deref() == Some("td3"))
    }

    /// Roles and their fingerprints, in role order.
    pub fn fingerprints(&self) -> BTreeMap<String, String> {
        self.parts.iter().map(|p| (p.role.clone(), p.fingerprint())).collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Timing {
    /// Once, on the first bar line after the statement was added.
    Now,
    /// On bars n, 2n, 3n ...
    Every(u32),
    /// `every n bars from f`: on bars f, f+n, f+2n ...
    EveryFrom(u32, u32),
    At(u32),
    /// `on next phrase 16`: once, on the first bar that is a multiple of n.
    NextMult(u32),
    /// `at bar 2 beat 3`, `before drop 2 beats`: once, when the program's position (in bars, exact) reaches this
    /// and it is not on a bar line (an exact bar is [`Timing::At`]).
    AtPos(Rat),
    /// `every 2 beats`, `every 1/2 bar from 3`: at `from`, `from + step`, `from + 2 step` ... (in bars, exact).
    EveryPos { step: Rat, from: Rat },
}

/// One call on the control-language registry: a noun and its params (the `action` among them).
#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub noun: String,
    pub params: JsonValue,
}

/// The acid voice's knobs a part sets, as a net's note and the `acid` live op both spell them.
fn set_acid(o: &mut JsonObject, a: &djengine::pflow::AcidKnobs) {
    if a.cutoff_hz > 0 {
        o.set("cutoff", JsonValue::int(i64::from(a.cutoff_hz)));
    }
    for (k, v) in [("res", a.res), ("env", a.env), ("accent", a.accent), ("drive", a.drive), ("tone", a.tone)] {
        if let Some(v) = v {
            o.set(k, JsonValue::int(i64::from(v)));
        }
    }
}

impl PartIr {
    /// The acid voice's knobs as this part has them, for the net `part` of `deck` while it plays (djrust's `acid` live op).
    pub(crate) fn acid_call(&self, deck: Deck, part: &str) -> Call {
        let mut o = JsonObject::new();
        o.set("deck", JsonValue::str(deck.name()));
        o.set("part", JsonValue::str(part));
        set_acid(&mut o, &self.expr.acid);
        Call { noun: "acid".to_string(), params: JsonValue::Object(o) }
    }
}

impl Call {
    pub(crate) fn new<const N: usize>(noun: &str, pairs: [(&str, JsonValue); N]) -> Call {
        Call { noun: noun.to_string(), params: JsonValue::Object(JsonObject::from_pairs(pairs)) }
    }

    pub fn text(&self) -> String {
        format!("{} {}", self.noun, self.params.canonical_js())
    }
}

/// A value that moves: `from` to `to` over `bars`, sent as `field` of `base` (a registry call).
#[derive(Clone, Debug, PartialEq)]
pub struct Ramp {
    pub prelude: Vec<Call>,
    pub noun: String,
    pub base: JsonValue,
    pub field: String,
    pub from: f64,
    pub to: f64,
    /// How long it takes, exactly (`over 8 bars`, `over 2 beats`).
    pub bars: Dur,
    /// How its time becomes its progress (F4, shape.rs): linear unless the line says.
    pub shape: crate::shape::Shape,
}

impl Ramp {
    /// The value a fraction `t` (0..1) of the way through: `from + (to - from) * shape(t)`.
    pub fn value(&self, t: f64) -> f64 {
        self.from + (self.to - self.from) * self.shape.apply(t)
    }

    pub fn at(&self, t: f64) -> Call {
        let v = self.value(t);
        let mut o = self.base.as_object().cloned().unwrap_or_default();
        o.set(self.field.as_str(), JsonValue::Number((v * 1e6).round() / 1e6));
        Call { noun: self.noun.clone(), params: JsonValue::Object(o) }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Calls(Vec<Call>),
    Ramp(Ramp),
    /// `duck B under A.kick 6db`: the engine's sidechain pump on a deck (mixmoves.rs).
    Duck(crate::mixmoves::DuckPlan),
    /// `mix { A level 0.7 }`: the mixer set, read first and put back when it restores (mixmoves.rs).
    Mix(crate::mixmoves::MixPlan),
    /// A value that keeps moving: `lfo sine 2 bars ...` (F4, shape.rs).
    Lfo(crate::shape::Lfo),
    /// A line that names an input (`master: filter lp 200 + knob(3) * 7800`, `... when held(key)`): decided and filled in with
    /// the values read when it is due (F13, perform.rs).
    Performed(Box<crate::perform::Performed>),
}

impl Effect {
    /// The effect as compiled: a performed line's own (read with every input at 1/2), anything else itself.
    pub fn base(&self) -> &Effect {
        match self {
            Effect::Performed(p) => p.base.base(),
            other => other,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Control {
    /// The canonical text of the line (with `#2` for a second identical one): what identifies it
    /// across evaluations.
    pub key: String,
    pub timing: Timing,
    pub effect: Effect,
    pub span: Span,
    /// `for N bars`, `for 2 beats`: put back after that long.
    pub hold: Option<Dur>,
    /// The calls that put it back.
    pub undo: Vec<Call>,
    /// A `move` ends by muting its deck's channel: after it (this many bars), at the next phrase line,
    /// the strip is put back whatever else happens. None for everything that is not a move.
    pub restore: Option<u32>,
    /// The calls and repeats that expanded the line (innermost first).
    pub via: Vec<Span>,
    /// Said in the runtime's log when the line fires: what the check found that is still true then (a neural voice that is
    /// not installed, and the formant voice the line plays on instead).
    pub notice: Option<String>,
    /// A track's line in a set runs only on these program bars (from, to: to is the first bar it does not).
    pub window: Option<(u32, u32)>,
    /// How far ahead of its line's time the call is made, in bars (a `macro`'s beat: macros.rs `lead`); None for a call made
    /// on its line's time. What is judged against the line's place (a section's end, a set track's window) is `timing` + this.
    pub lead: Option<Rat>,
}

/// One stretch of an arranged song: the decks' nets for it.
#[derive(Clone, Debug, PartialEq)]
pub struct Segment {
    pub name: String,
    pub start: u32,
    pub bars: u32,
    pub decks: BTreeMap<Deck, DeckIr>,
    /// An `evolve`'s generation (0 is the section as written).
    pub gen: Option<u32>,
    /// The `section` statement's span (its first line is the header the playhead sits on).
    pub header: Option<Span>,
    /// The statements in this stretch of the song, and the calls that expanded them: the lines that are
    /// playing while it does.
    pub lines: Vec<Span>,
    /// A continuation of the segment before it (the same section: its next generation, or the next
    /// stretch of a net too long for one), not a section of its own.
    pub chain: bool,
}

/// One generation of an `evolve`: its CID (of its nets), the CID of the generation it came from, and where
/// on the timeline it plays.
#[derive(Clone, Debug, PartialEq)]
pub struct Generation {
    pub scope: String,
    pub gen: u32,
    pub cid: String,
    pub forked_from: Option<String>,
    pub start: u32,
    pub bars: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Compiled {
    /// The program's rights from the assets it names (assets.rs): its tier, why, and what it must credit.
    pub rights: crate::assets::RightsReport,
    /// The spoken samples it declares (`sample NAME from say "..."`, say.rs), in the order written: what a host makes, ahead of
    /// playback, before the program plays. Empty for a program with none (every program before them).
    pub speech: Vec<crate::say::Spoken>,
    /// The generated samples it declares (`sample NAME from ace ...`, ace.rs), in the order written: what the desktop booth makes
    /// (or finds pinned), ahead of playback and never in its audio callback. Empty for a program with none.
    pub ace: Vec<crate::ace::AceClip>,
    /// The canonical text.
    pub text: String,
    /// The program's CID: of the canonical text.
    pub cid: String,
    pub tempo: Option<f64>,
    pub swing: Option<f64>,
    pub key: Option<Key>,
    /// The nets (an arranged song: those of its first section).
    pub decks: BTreeMap<Deck, DeckIr>,
    pub controls: Vec<Control>,
    pub warnings: Vec<Diagnostic>,
    /// There is an `arrange`: `segments` is the timeline.
    pub arranged: bool,
    pub segments: Vec<Segment>,
    /// The comments, in order, `#` off: not part of the program's CID (a link carries them unsealed).
    pub notes: Vec<String>,
    /// The program as lanes, blocks and chips, for a view that draws it (timeline.rs): derived, never part of the CID.
    pub timeline: crate::timeline::Timeline,
    /// The bar the program ends on: the song's (an arranged song ends after its last section unless it
    /// is told to `loop`), or `end at bar N` of the program's own count. None: it plays on.
    pub end: Option<u32>,
    /// `loop`: a song starts again from its first section when it gets to its end.
    pub looped: bool,
    /// The bar a looping song goes back to at its end: 0, its first, unless named arrangements loop on a later one.
    pub loop_from: u32,
    /// The flow of the named arrangements, if there are any (flow.rs).
    pub flow: Option<crate::expand::FlowReport>,
    /// A program too long for one net (no sections: its parts take more than 64 bars to come round) is
    /// chained from nets of 64 bars and loops; its `at bar` and `every` lines still count program bars from
    /// the bar it was evaluated on, as a flat program's do.
    pub flat_clock: bool,
    /// The text as it was evaluated: every span in the program (a hit's, a line's) is an offset into it.
    /// Not part of the canonical form or any CID.
    pub source: String,
    /// Every statement of a program with no timeline (what is playing, when nothing is a section).
    pub flat_lines: Vec<Span>,
    /// The generations of every `evolve`, in order, each with the one it came from.
    pub lineage: Vec<Generation>,
    /// Every `evolve` as a rule over generation 0, with what it comes to: its tail and period. Any
    /// generation's CID is [`Compiled::generation_cid`] of these.
    pub evolves: Vec<EvolveRun>,
    /// The key in force in each section of the timeline: its own `key` (the head of its body), else the
    /// program's. F5, scale.rs; read through [`Compiled::section_key`].
    pub section_keys: BTreeMap<String, Key>,
    /// What the program says of its own structure for the JSON-LD export (F14, linked.rs): the sections the song places
    /// and the Euclidean rhythms its expanded lines use.
    pub linked: crate::linked::Structure,
    /// The program's tempo through its bars, exactly (F3, tempo.rs): through [`Compiled::tempo_map`].
    pub tempo_map: crate::tempo::TempoMap,
    /// The program's `assert` statements, in order, each with what `check` found out about it (F12, assertion.rs): a static
    /// one passed (a false one refuses the program, except in [`check_report`]), a `level` one is pending until `btw test`.
    pub assertions: Vec<crate::assertion::Checked>,
    /// A set (set.rs): its tracks, mixes and length.
    pub set: Option<crate::set::SetReport>,
    /// The knobs it declares, in order, and which one steps when it has played its last bar (knobs.rs). Empty and None for a
    /// program with neither (every program before them).
    pub knobs: Vec<crate::knobs::KnobDecl>,
    pub next: Option<crate::knobs::NextLap>,
    /// A station (station.rs): its knobs, the walk and the first tracks. A station compiles to its track 0.
    pub station: Option<crate::station::StationReport>,
    /// Does it use the DJ tier (Selecta: a cue point, a deck's stem, loop or jump, docs/dj-language.md)? check says
    /// `needs: booth`, and so does its linked data.
    pub booth: bool,
    /// The programs this one draws on, for a link to carry: the tracks a set plays and the snippets an `import` brings, each with
    /// what it draws on in turn, the ones a program needs before the one that needs them: (CID, canonical text), each once.
    pub plays: Vec<(String, String)>,
    /// Every `sing` line: when and where it sings, host or no host, for `assert never X during sing` (constraint.rs).
    pub sing: Vec<crate::sing::SingLine>,
    /// The `launch` lines (a pad brings a scene in) and each scene as a program of its own (launch.rs). Empty for a program with none.
    pub launches: crate::launch::Launches,
}

/// One `evolve`: the section (or program) it varies as written, the rule, and where its orbit comes round.
#[derive(Clone, Debug, PartialEq)]
pub struct EvolveRun {
    pub scope: String,
    pub block: EvolveBlock,
    pub gen0: BTreeMap<Deck, DeckIr>,
    pub analysis: crate::evolve::Analysis,
    /// The last generation the timeline plays.
    pub last: u32,
    /// The bars the generations play in: the section's (a program's own evolve: its timeline's).
    pub bars: u32,
}

impl EvolveRun {
    /// The last generation that plays: `last`, or the last to start before the section is over.
    pub fn played_last(&self) -> u32 {
        let fit = self.bars.saturating_sub(1) / self.block.every.max(1);
        self.last.min(fit)
    }

    /// Whether the generations that play come back to one they have had: the orbit's tail and one period are played.
    pub fn cycles(&self) -> bool {
        self.analysis.period.is_some_and(|p| u64::from(self.played_last()) >= u64::from(self.analysis.tail) + p)
    }
}

/// How early the earliest hand of a program may sound, ms: over every section, so that no two of them are held back differently.
fn early(lw: &expand::Lowered) -> u8 {
    let lines = lw.globals.iter().chain(lw.segments.iter().flat_map(|s| s.lines.iter()));
    let parts = lines.filter_map(|fl| if let Body::Parts(ps) = &fl.line.body { Some(ps) } else { None }).flatten();
    let least = parts.flat_map(|p| p.params.iter()).filter(|p| p.name.text == "late").map(|p| match &p.value {
        ParamValue::Num(n) | ParamValue::Range(n, _) => n.value,
        ParamValue::Word(_) => 0.0,
    });
    // (a number out of range is said where the part is compiled)
    (-least.fold(0.0, f64::min)).min(-LATE_MS.0) as u8
}

/// Hold every deck of a timeline back `ms`, so that programs played as one (the tracks of a set, a song and its scenes) are on one beat.
pub(crate) fn hold_back(segments: &mut [Segment], ms: u8) {
    for ir in segments.iter_mut().flat_map(|s| s.decks.values_mut()) {
        ir.ahead = ms;
    }
}

impl Compiled {
    /// How long its notes are held back, ms.
    pub(crate) fn held_back(&self) -> u8 {
        self.decks.values().chain(self.segments.iter().flat_map(|s| s.decks.values())).map(|ir| ir.ahead).max().unwrap_or(0)
    }

    fn hold_back(&mut self, ms: u8) {
        self.decks.values_mut().for_each(|ir| ir.ahead = ms);
        hold_back(&mut self.segments, ms);
    }
}

impl Compiled {
    /// The key in force in the section `name` (the program's key where the section sets none; C major where the program
    /// has none). None: no such section on the timeline. `name` is a section's or a segment's (`intro+verse`, F10): a section
    /// has the key of the first stretch it plays in (its own where it sets one, so everywhere; a section that sets none
    /// follows the stretch, see `algebra::Lower::stretch_keys`). The names [`Compiled::sections_at`] answers all have a key.
    pub fn section_key(&self, name: &str) -> Option<Key> {
        if !name.contains('+') {
            if let Some(k) = self.segments.iter().find(|s| s.name.split('+').any(|n| n == name)).and_then(|s| self.section_keys.get(&s.name)) {
                return Some(*k);
            }
        }
        self.section_keys.get(name).copied()
    }

    /// The key in force in a segment of the timeline (a segment's name says its layers, and the layers say its key).
    pub fn key_in(&self, seg: &Segment) -> Key {
        self.section_keys.get(&seg.name).copied().or(self.key).unwrap_or(Key::C_MAJOR)
    }

    /// The CID of generation `n` of the evolve in `scope` (a section's name; "evolve" for a program's own),
    /// made from generation 0 and the rule alone: nothing stored, and a generation far past the end costs the
    /// length of the orbit, not `n`.
    pub fn generation_cid(&self, scope: &str, n: u32) -> Option<String> {
        let run = self.evolves.iter().find(|r| r.scope == scope)?;
        let decks = if n == 0 { run.gen0.clone() } else { crate::evolve::nth(&run.block, &run.gen0, &run.analysis, n)? };
        Some(crate::evolve::generation_cid(&decks))
    }

    /// What each `evolve` comes to, one line each: its tail and period, in bars and in time at the tempo.
    pub fn evolve_report(&self) -> Vec<String> {
        let bpm = self.tempo.unwrap_or(120.0);
        self.evolves
            .iter()
            .map(|r| {
                let scope = if r.scope == "evolve" { "" } else { &r.scope };
                // the orbit is the rule's; what plays is generations 0 to `last` in the section's bars. Its cycle is said only
                // when the timeline plays a generation the orbit comes back to (6685: a `stop when gen == 5` in 24 bars
                // was reported as a 26-generation tail and a cycle it never reaches)
                if !r.cycles() {
                    return r.analysis.text_played(scope, r.played_last(), r.bars, r.block.last.map(|(n, _)| n));
                }
                // with a tempo curve the seconds are the integral from where the section starts (F3)
                match (self.tempo_map.drives(), r.analysis.period_bars()) {
                    (true, Some(pb)) => {
                        let start = self.segments.iter().find(|s| s.name == r.scope && s.gen.is_none_or(|g| g == 0)).map_or(0, |s| s.start);
                        let end = Rat::int((u64::from(start) + pb).min(i64::MAX as u64) as i64);
                        let secs = self.tempo_map.seconds_between(start, end);
                        r.analysis.text_secs(scope, secs, "with the tempo curve")
                    }
                    _ => r.analysis.text(scope, bpm),
                }
            })
            .collect()
    }

    /// Deck → net CID (an arranged song: `section:deck`).
    pub fn net_cids(&self) -> BTreeMap<String, String> {
        if self.arranged {
            let mut m = BTreeMap::new();
            for seg in &self.segments {
                for (d, ir) in &seg.decks {
                    m.insert(format!("{}@{}:{}", seg.name, seg.start, d.name()), ir.net_cid());
                }
            }
            return m;
        }
        self.decks.iter().map(|(d, ir)| (d.name().to_string(), ir.net_cid())).collect()
    }

    /// The nets that play on bar `rel` of the song (a song with no timeline: its nets); the song's
    /// last section goes on past its end. None before the song.
    pub fn nets_at(&self, rel: i64) -> Option<(Option<&Segment>, &BTreeMap<Deck, DeckIr>)> {
        if !self.arranged {
            return Some((None, &self.decks));
        }
        if rel < 0 {
            return None;
        }
        let seg = self.segments.iter().rev().find(|s| i64::from(s.start) <= rel).or_else(|| self.segments.first())?;
        Some((Some(seg), &seg.decks))
    }

    /// The section a bar is in, how far into it, and how long it is (an evolving section's generations
    /// are one section).
    pub fn section_at(&self, rel: i64) -> Option<(&str, i64, u32)> {
        if !self.arranged || rel < 0 {
            return None;
        }
        let i = self.segments.iter().rposition(|s| i64::from(s.start) <= rel)?;
        let name = self.segments[i].name.as_str();
        let (mut lo, mut hi) = (i, i);
        while lo > 0 && self.segments[lo].chain {
            lo -= 1;
        }
        while hi + 1 < self.segments.len() && self.segments[hi + 1].chain {
            hi += 1;
        }
        let start = self.segments[lo].start;
        let len = self.segments[hi].start + self.segments[hi].bars - start;
        Some((name, rel - i64::from(start), len))
    }

    /// The evolve generation playing on a bar, if the section evolves.
    pub fn generation_at(&self, rel: i64) -> Option<u32> {
        if !self.arranged || rel < 0 {
            return None;
        }
        self.segments.iter().rev().find(|s| i64::from(s.start) <= rel).and_then(|s| s.gen)
    }

    /// The song written out longhand: one net per deck for the whole timeline, every part one long
    /// bar-by-bar alternation with a rest bar wherever its section does not have it. This is the
    /// normal form a section-less program says the same song in, so a song and its longhand have the
    /// same net CIDs. (What plays live is the sections' own nets, swapped on the bar lines; the notes
    /// are the same, the CIDs of the nets are not, because a net is a whole loop.) A part whose
    /// instrument, kit or sound differs between sections has no single longhand and is an error.
    pub fn song_nets(&self) -> Result<BTreeMap<Deck, DeckIr>, String> {
        if !self.arranged {
            return Ok(self.decks.clone());
        }
        let total = self.song_bars().unwrap_or(0) as usize;
        let mut decks: Vec<Deck> = self.segments.iter().flat_map(|s| s.decks.keys().copied()).collect();
        decks.sort();
        decks.dedup();
        let mut out = BTreeMap::new();
        for d in decks {
            let mut roles: Vec<&str> = Vec::new();
            for seg in &self.segments {
                if let Some(ir) = seg.decks.get(&d) {
                    for p in &ir.parts {
                        if !roles.contains(&p.role.as_str()) {
                            roles.push(&p.role);
                        }
                    }
                }
            }
            let mut parts = Vec::new();
            for role in roles {
                let mut first: Option<&PartIr> = None;
                let mut cycles: Vec<Vec<Hit>> = vec![Vec::new(); total];
                // the twin of a `jux`'d part, bar by bar: silent in the sections where the part has none
                let mut twin_first: Option<&PartIr> = None;
                let mut twin_cycles: Vec<Vec<Hit>> = vec![Vec::new(); total];
                for seg in &self.segments {
                    let Some(p) = seg.decks.get(&d).and_then(|ir| ir.parts.iter().find(|p| p.role == role)) else { continue };
                    match first {
                        None => first = Some(p),
                        Some(f) => {
                            let differs = |what: &str, a: &Option<String>, b: &Option<String>| (a != b).then(|| format!("deck {} {role}: `{what}` is {} in one section and {} in another: a part has one {what} in the longhand", d.name(), a.as_deref().unwrap_or("not set"), b.as_deref().unwrap_or("not set")));
                            if let Some(e) = differs("inst", &f.instrument, &p.instrument).or_else(|| differs("kit", &f.kit, &p.kit)).or_else(|| differs("sound", &f.sound, &p.sound)).or_else(|| differs("route", &f.route, &p.route)) {
                                return Err(e);
                            }
                            if f.vel_range != p.vel_range {
                                return Err(format!("deck {} {role}: `vel` differs between sections", d.name()));
                            }
                            if f.expr.hand != p.expr.hand {
                                return Err(format!("deck {} {role}: how it is played by hand (`late`, `strum`, `tilt`) differs between sections", d.name()));
                            }
                        }
                    }
                    for (copy, into, is_twin) in [(Some(p), &mut cycles, false), (p.twin.as_deref(), &mut twin_cycles, true)] {
                        let Some(p) = copy else { continue };
                        if is_twin {
                            twin_first.get_or_insert(p);
                        }
                        let n = p.cycles.len().max(1);
                        for local in 0..seg.bars as usize {
                            let bar = seg.start as usize + local;
                            if bar >= total {
                                break;
                            }
                            let mut hits = p.cycles.get(local % n).cloned().unwrap_or_default();
                            if let Some((lo, hi)) = p.vel_range {
                                // the velocity is picked by the bar of the whole net: here, the song's
                                for h in &mut hits {
                                    let v = lo + (fnv(&format!("{}:{}:{}:{}:{}", d.name(), role, bar, h.step, h.note)) % (hi - lo + 1) as u32) as i32;
                                    h.vel = (if h.accent { v + 27 } else { v }).clamp(1, 127) as u8;
                                }
                            }
                            into[bar] = hits;
                        }
                    }
                }
                let f = first.expect("a role comes from a part");
                let twin = twin_first.map(|t| Box::new(PartIr { cycles: twin_cycles, may: MayGrid::default(), ..t.clone() }));
                parts.push(PartIr { cycles, may: MayGrid::default(), twin, ..f.clone() });
            }
            let any = self.segments.iter().find_map(|s| s.decks.get(&d)).expect("a deck comes from a section");
            out.insert(d, DeckIr { deck: d, period: total, parts, tempo: any.tempo, swing: any.swing, key: self.key, ahead: any.ahead });
        }
        Ok(out)
    }

    /// Deck to net CID of [`song_nets`](Self::song_nets).
    pub fn song_net_cids(&self) -> Result<BTreeMap<String, String>, String> {
        Ok(self.song_nets()?.into_iter().map(|(d, ir)| (d.name().to_string(), ir.net_cid())).collect())
    }

    /// F10: the sections playing on bar `rel` of the song, by name (a stack plays several: its segment is named `a+b`,
    /// and a section's name has no `+`). Empty when there is no timeline or the bar is outside it.
    pub fn sections_at(&self, rel: i64) -> Vec<&str> {
        if !self.arranged || rel < 0 {
            return Vec::new();
        }
        self.segments.iter().rev().find(|s| i64::from(s.start) <= rel).map_or(Vec::new(), |s| s.name.split('+').collect())
    }

    /// The whole song's length in bars (None: no timeline).
    pub fn song_bars(&self) -> Option<u32> {
        self.arranged.then(|| self.segments.last().map_or(0, |s| s.start + s.bars))
    }
}

/// Everything a check finds.
pub struct Check {
    pub compiled: Option<Compiled>,
    /// Errors and warnings, by place.
    pub diagnostics: Vec<Diagnostic>,
}

impl Check {
    pub fn ok(&self) -> bool {
        self.compiled.is_some()
    }
}

/// Each diagnostic once, and a diagnostic found in a line that a call or a repeat expanded says which call: every call of a
/// def and every copy of a repeat shares the body's text, so the same thing is found at the same place as many times as the
/// body is run (SYN-24), and without the call that made the line the place alone does not say where the fault is.
fn settle(diags: &mut Vec<Diagnostic>, lowered: &expand::Lowered, src: &str) {
    let mut seen: std::collections::BTreeSet<(usize, usize, String, u8)> = std::collections::BTreeSet::new();
    diags.retain(|d| seen.insert((d.span.start, d.span.end, d.message.clone(), d.severity as u8)));
    let lines: Vec<&expand::FlatLine> = lowered.globals.iter().chain(lowered.segments.iter().flat_map(|s| s.lines.iter())).filter(|f| !f.via.is_empty()).collect();
    if lines.is_empty() {
        return;
    }
    for d in diags.iter_mut() {
        let said = d.help.as_deref().is_some_and(|h| h.contains("(in ") || h.starts_with("in "));
        if said || d.span.is_empty() {
            continue;
        }
        let mut calls: Vec<Span> = Vec::new();
        for f in lines.iter().filter(|f| f.span.start <= d.span.start && d.span.end <= f.span.end) {
            if !calls.contains(&f.via[0]) {
                calls.push(f.via[0]);
            }
        }
        let Some(first) = calls.first() else { continue };
        let text = first.text(src).lines().next().unwrap_or("").trim().trim_end_matches('{').trim();
        let at = crate::diag::line_col(src, first.start).0;
        let more = calls.len() - 1;
        let place = if text.starts_with("repeat") { format!("in the repeat on line {at}") } else { format!("in `{text}`, line {at}") };
        let place = if more > 0 { format!("{place}, and {more} other call{}", if more == 1 { "" } else { "s" }) } else { place };
        d.help = Some(match d.help.take() {
            Some(h) => format!("{h} ({place})"),
            None => place,
        });
    }
}

/// A program's notes: its comments, `#` off. BeatScript 2's version line is not one (it is part of the program: version.rs);
/// BeatScript 1's `#! btw 1`, a comment then as now, still is, so nothing a BeatScript 1 program says moves.
fn notes_of(comments: &[Span], src: &str) -> Vec<String> {
    comments
        .iter()
        .map(|sp| sp.text(src))
        .filter(|t| t.trim() != crate::version::LINE)
        .map(|t| t.trim_start_matches('#').trim().to_string())
        .filter(|n| !n.is_empty())
        .collect()
}

/// The CID of a program's canonical text. The text says its version (version.rs): a BeatScript 2 canonical text (it starts
/// `#! beatscript 2`) is hashed as `{"format":2,"text":...,"type":"beatscript"}`, and any other as BeatScript 1 always was,
/// `{"format":1,"text":...,"type":"djrust.live"}`, so every CID made before the rename is the same CID.
pub fn program_cid(canonical: &str) -> String {
    cid::share_cid(&program_doc(canonical))
}

/// The document a program's CID is of (see [`program_cid`]).
pub fn program_doc(canonical: &str) -> JsonValue {
    let v = crate::version::of_canonical(canonical);
    JsonValue::Object(JsonObject::from_pairs([
        ("format", JsonValue::int(v.format())),
        ("text", JsonValue::str(canonical)),
        ("type", JsonValue::str(v.doc_type())),
    ]))
}

/// The CID a program's sound is seeded from where a CID seeds it (the dice of `arrange { }`'s mutations, the control net's
/// name): its BeatScript 1 CID, of its canonical text without the version line. For a BeatScript 1 program that is its CID;
/// a program and its upgrade play the same.
pub fn sound_cid(canonical: &str) -> String {
    program_cid(crate::version::legacy_canonical(canonical))
}

/// The CID a program has in the other version: for a BeatScript 2 canonical text its legacy CID (BeatScript 1, the old
/// spelling), and for a BeatScript 1 canonical text the CID it is renamed to. The store's `renamed` lineage is this pair.
pub fn renamed_cid(canonical: &str) -> String {
    match crate::version::of_canonical(canonical) {
        crate::version::Version::V2 => program_cid(crate::version::legacy_canonical(canonical)),
        crate::version::Version::V1 => program_cid(&crate::version::upgrade_canonical(canonical)),
    }
}

/// Parse, lower and compile `src` with nothing to check names against (no registry, no instrument
/// catalog, no snippets): see [`check_with`].
pub fn check(src: &str) -> Check {
    check_with(src, &Env::none())
}

/// Parse, lower and compile `src`. With any error nothing compiles: the diagnostics say why. A false static `assert` is an
/// error (the program is refused).
pub fn check_with(src: &str, env: &Env) -> Check {
    check_mode(src, env, true)
}

/// [`check_with`], except that a *false* static `assert` does not refuse the program: it is a `Fail` in
/// [`Compiled::assertions`], so `btw test` can report it together with the render-based ones. (An assertion that names
/// nothing, `in dorp`, is still an error.) Not for `eval`.
pub fn check_report(src: &str, env: &Env) -> Check {
    check_mode(src, env, false)
}

/// A name the engine's tables hold for "no instrument": once listed among the voices, it never had a sound of its own.
/// Accepted, with a warning, so a stored program that wrote it still checks.
const NOT_A_VOICE: &str = "unbound";

/// Where the host's engine cannot play a line's calls (Registry::plays), a warning at the line: capability-aware, so a
/// program that checks is not silently different where it plays.
fn capability_warnings(c: &Compiler, diags: &mut Vec<Diagnostic>) {
    let Some(reg) = c.env.registry else { return };
    let mut seen: std::collections::BTreeSet<(usize, String)> = std::collections::BTreeSet::new();
    // the decks that play a recording this host has a player for: their `deck tempo` is the speed of that player
    let action = |p: &JsonValue| p.get("action").and_then(JsonValue::as_str).map(str::to_string);
    let deck = |p: &JsonValue| p.get("deck").and_then(JsonValue::as_str).map(str::to_string);
    let recordings: std::collections::BTreeSet<String> = c
        .controls
        .iter()
        .filter_map(|ctl| match ctl.effect.base() {
            Effect::Calls(cs) => Some(cs),
            _ => None,
        })
        .flatten()
        .filter(|x| x.noun == "deck" && action(&x.params).as_deref() == Some("file") && reg.plays(&x.noun, &x.params).is_ok())
        .filter_map(|x| deck(&x.params))
        .collect();
    for ctl in &c.controls {
        let effect = ctl.effect.base();
        // what a duck and an lfo send (an lfo's call with its first value in it: a constant there is judged the same way)
        let sent: Vec<Call> = match effect {
            Effect::Duck(d) => vec![d.on_call(d.bpm.unwrap_or(120.0))],
            Effect::Lfo(l) => l.prelude.iter().cloned().chain(std::iter::once(l.call_at(0.0))).collect(),
            _ => Vec::new(),
        };
        let calls: Vec<(&str, &JsonValue)> = match effect {
            Effect::Duck(_) | Effect::Lfo(_) => sent.iter().map(|x| (x.noun.as_str(), &x.params)).collect(),
            Effect::Calls(cs) => cs.iter().map(|x| (x.noun.as_str(), &x.params)).collect(),
            Effect::Ramp(r) => r.prelude.iter().map(|x| (x.noun.as_str(), &x.params)).chain(std::iter::once((r.noun.as_str(), &r.base))).collect(),
            _ => Vec::new(),
        };
        for (noun, params) in calls {
            if noun == "deck" && action(params).as_deref() == Some("tempo") && deck(params).is_some_and(|d| recordings.contains(&d)) {
                continue;
            }
            if let Err(why) = reg.plays(noun, params) {
                if seen.insert((ctl.span.start, why.clone())) {
                    // (a macro line plays in the offline render and listen: the booth has not got `effects fire` yet)
                    let help = if noun == "effects" && matches!(params.get("action").and_then(JsonValue::as_str), Some("fire" | "release")) {
                        "it checks, and `render` and `listen` play it; here the line does nothing"
                    } else if matches!(effect, Effect::Duck(_) | Effect::Lfo(_)) {
                        "it checks, and `render`, `listen` and the BeatScript app (the booth) play it; here the line does nothing"
                    } else {
                        "it checks, and plays in the BeatScript app (the booth); here the line does nothing"
                    };
                    diags.push(Diagnostic::warning(ctl.span, format!("{} does not play this: {why}", reg.engine_name())).help(help));
                }
            }
        }
    }
}

/// The findings an expansion puts in one place with the same words (a template's line in two sections is the template, twice), each
/// with the section of `expanded` it was found in (`at`, the places there), so a host can show them as one and say where it is.
fn name_sections(ds: &mut [Diagnostic], at: &[Span], expanded: &str) {
    let same: Vec<usize> = (0..ds.len()).filter(|i| ds.iter().enumerate().any(|(j, d)| j != *i && *d == ds[*i])).collect();
    if same.is_empty() {
        return;
    }
    let program = crate::parse::parse(expanded).program;
    for i in same {
        let within = |s: &&crate::ast::Stmt| s.span.start <= at[i].start && at[i].end <= s.span.end;
        if let Some(StmtKind::Section(b)) = program.stmts.iter().find(within).map(|s| &s.kind) {
            ds[i].section = Some(b.name.text.clone());
        }
    }
}

/// What `one_kit`'s warning says, whichever kits they are.
const ONE_KIT: &str = "a deck has one drum kit";

fn check_mode(src: &str, env: &Env, enforce: bool) -> Check {
    let mut chk = check_mode_in(src, env, enforce, None);
    // the lineage header lines (tree.rs): comments to the language and never in the CID, but a malformed one is an error at its
    // line and column, and an origin the host does not have a warning. Checked once, here, on the text as written (a program
    // with references is checked again on its expansion, which must not say them twice).
    let (lineage, mut ds) = crate::tree::check(src);
    ds.extend(crate::tree::not_here(src, &lineage, env.snippets));
    // the licence notes (Matt's Dec 9 policy): an unknown ancestor is an info note, nfd material without `#! distribution: none` a
    // warning; never an error, since whether it may be shared is the server's to decide at share time
    ds.extend(crate::tree::license_notes(src, &lineage));
    if !ds.is_empty() {
        if ds.iter().any(Diagnostic::is_error) {
            chk.compiled = None;
        } else if let Some(c) = chk.compiled.as_mut() {
            c.warnings.extend(ds.iter().cloned());
        }
        chk.diagnostics.extend(ds);
        chk.diagnostics.sort_by_key(|d| (d.span.start, d.severity != crate::diag::Severity::Error));
    }
    chk
}

/// [`check_mode`], or a scene of its program: the same program with every `launch` left out and the song replaced by the scene
/// `launch` names (launch.rs), compiled to be the timeline the runtime swaps in when a pad brings the scene.
fn check_mode_in(src: &str, env: &Env, enforce: bool, scene: Option<&crate::launch::Launch>) -> Check {
    let mut parsed = parse::parse_with(src, env);
    let mut diags = parsed.diagnostics.clone();
    if diags.iter().any(Diagnostic::is_error) {
        return Check { compiled: None, diagnostics: diags };
    }
    // `seed(...)`, `template(...)` and `<cid>.drop`: written out as the BeatScript they stand for, and that is what is checked; the
    // canonical text (and so the CID) is still the program as written, with its references (seed.rs, template.rs, stored.rs; a
    // template's expansion may hold seeds and a seed's a stored reference, which the check of it writes out in turn). What a
    // stored program's text is comes from the host's snippets; the programs it drew on are carried by the link (`plays`).
    // a `gen` call (gen.rs) is resolved to the program the generator makes for it; its part lines and sections are then that
    // program's, borrowed as a stored program's are, with it known for as long as this check runs (`with_generated`)
    let mut generated: Vec<(String, String)> = Vec::new();
    // `use SOURCE as NAME` lines first (uses.rs): written out as the definitions their sources make, the programs they borrow
    // from (a canned section's, a genre template's) known to the stages after them as a gen call's program is
    let used: Option<Result<(crate::seed::Expansion, Vec<(String, String)>), Vec<Diagnostic>>> = match crate::uses::expand(src, env) {
        Some(Ok((e, progs))) => {
            generated = progs;
            Some(Ok((e, Vec::new())))
        }
        Some(Err(e)) => Some(Err(e)),
        None => None,
    };
    let expanded = if used.is_some() { used } else { crate::template::expand_drawing(src, env)
        .or_else(|| crate::seed::expand(src).map(|r| r.map(|e| (e, Vec::new()))))
        .or_else(|| {
            crate::gen::expand(src).map(|r| {
                r.map(|(e, progs)| {
                    generated = progs;
                    (e, Vec::new())
                })
            })
        })
        .or_else(|| crate::stored::expand(src, env)) };
    if let Some(exp) = expanded {
        let (exp, uses) = match exp {
            Ok(e) => e,
            Err(errs) => {
                diags.extend(errs);
                diags.sort_by_key(|d| d.span.start);
                return Check { compiled: None, diagnostics: diags };
            }
        };
        // (a scene of a program that holds references is the scene of what they stand for)
        let mut chk = crate::gen::with_generated(&generated, || check_mode_in(&exp.text, env, enforce, scene));
        // (two kits on a deck is the reference's own affair: its `kit=` is not in this text, to change)
        chk.diagnostics.retain(|d| !(d.message.contains(ONE_KIT) && exp.edits.iter().any(|(_, new)| new.start <= d.span.start && d.span.end <= new.end)));
        let at: Vec<Span> = chk.diagnostics.iter().map(|d| d.span).collect();
        for d in &mut chk.diagnostics {
            d.span = exp.back(d.span);
        }
        name_sections(&mut chk.diagnostics, &at, &exp.text);
        chk.diagnostics.extend(exp.warnings.iter().cloned());
        chk.diagnostics.sort_by_key(|d| (d.span.start, d.severity != crate::diag::Severity::Error));
        if let Some(c) = chk.compiled.as_mut() {
            c.text = print::canonical(&parsed.program);
            c.cid = program_cid(&c.text);
            c.warnings = chk.diagnostics.clone();
            // the comments are the program's own, not the `# from seed(...)` lines of its expansion
            c.notes = notes_of(&parsed.comments, src);
            // the programs a reference drew on go with the program
            for (cid, text) in uses {
                // (a generated program is no program a link need carry: the call makes it again)
                if crate::gen::generated(&cid).is_some() {
                    continue;
                }
                if !c.plays.iter().any(|(x, _)| *x == cid) {
                    c.plays.push((cid, text));
                }
            }
        }
        return chk;
    }
    // the files the program names are found (or missing) before anything is built from it
    let rights = crate::assets::resolve(&mut parsed, src, env, &mut diags);
    if diags.iter().any(Diagnostic::is_error) {
        return Check { compiled: None, diagnostics: diags };
    }
    // `#! genre:` and `#! tags:` header lines, when the host has the ontology: warnings, a comment never stops a program
    if let Some(o) = env.ontology {
        diags.extend(crate::linked::check_headers(src, o, crate::diag::Severity::Warning).1);
    }
    // a station is radio: it compiles to its track 0, with the station's report (station.rs)
    if parsed.program.stmts.iter().any(|s| matches!(s.kind, StmtKind::Station(_))) {
        let compiled = crate::station::check(&parsed, src, env, &mut diags);
        diags.sort_by_key(|d| (d.span.start, d.severity == crate::diag::Severity::Warning));
        return match compiled {
            Some(c) if !diags.iter().any(Diagnostic::is_error) => Check { compiled: Some(c), diagnostics: diags },
            _ => Check { compiled: None, diagnostics: diags },
        };
    }
    // a set is a program of programs: composed from its tracks, not lowered from sections
    if parsed.program.stmts.iter().any(|s| matches!(s.kind, StmtKind::Set(_))) {
        let compiled = crate::set::check(&parsed, src, env, rights, &mut diags);
        diags.sort_by_key(|d| (d.span.start, d.severity == crate::diag::Severity::Warning));
        return match compiled {
            Some(c) if !diags.iter().any(Diagnostic::is_error) => Check { compiled: Some(c), diagnostics: diags },
            _ => Check { compiled: None, diagnostics: diags },
        };
    }
    // `arrange { }` with mutations: lowered to plain sections and lets (mutate.rs), the canonical text kept as written
    let as_written = parsed.program.clone();
    if as_written.stmts.iter().any(|s| matches!(s.kind, StmtKind::ArrangeBlock(_))) {
        // the dice are seeded from the program's sound, which the version line is not: its BeatScript 1 CID (version.rs), the
        // CID it always had, so an upgraded program plays as it did
        let cid = sound_cid(&print::canonical(&as_written));
        crate::mutate::apply(&mut parsed, src, &cid, &mut diags);
        if diags.iter().any(Diagnostic::is_error) {
            return Check { compiled: None, diagnostics: diags };
        }
    }
    let _scene = scene.map(|l| {
        crate::launch::scene_program(&mut parsed.program, l);
        crate::launch::enter_scene(&l.scene)
    });
    let lowered = expand::lower(&parsed, src, &mut diags);
    let mut c = Compiler { src, env: *env, diags: Vec::new(), tempo: None, ahead: early(&lowered), swing: None, key: None, decks: BTreeMap::new(), controls: Vec::new(), samples: crate::assets::voices(&rights), chance_bars: crate::chance::DEFAULT_BARS, tempos: Vec::new(), tempo_map: Default::default(), seg_end: None, sing_into: None, sung: Vec::new(), sing_lines: Vec::new(), cues: BTreeMap::new(), booth: false, clip_assets: rights.assets.iter().filter(|a| a.param.is_none()).map(|a| (a.name.clone(), a.src.clone())).collect(), clip_spans: BTreeMap::new(), speech: BTreeMap::new(), ace: BTreeMap::new(), section_chords: None };
    c.settings(&parsed.program);
    let speech = c.spoken_samples(&parsed.program);
    let ace = c.ace_samples(&parsed.program);
    let mut rights = rights;
    crate::ace::rights(&ace, &mut rights, &mut c.diags);
    c.cue_points(&parsed.program);
    let key = c.key.unwrap_or(Key::C_MAJOR);
    let section_keys = crate::scale::section_keys(&lowered, key, &mut diags);
    let mut segments = c.build(&lowered, key);
    // the control-deck lines an `arrange { }` switch holds back in a play are checked as the lines they are, and fire nowhere
    c.check_quiet(&lowered);
    crate::meter::report_period(&mut c, &lowered);
    crate::perform::report(&mut c);
    let (lineage, evolves, top_total) = c.evolve(&lowered, &mut segments);
    let flat_chain = c.chain(&lowered, &mut segments, key);
    let tempo_map = std::mem::take(&mut c.tempo_map);
    capability_warnings(&c, &mut diags);
    diags.extend(std::mem::take(&mut c.diags));
    settle(&mut diags, &lowered, src);
    if let Some(first) = lowered.launches.first().filter(|_| !diags.iter().any(Diagnostic::is_error)) {
        let table = crate::launch::Launches { table: lowered.launches.clone(), scenes: Default::default() };
        diags.push(Diagnostic::info(first.span, table.info()));
    }
    diags.sort_by_key(|d| (d.span.start, d.severity != crate::diag::Severity::Error));
    parse::name_lets(&mut diags, &parsed.scalar_lets, src);
    if diags.iter().any(Diagnostic::is_error) {
        return Check { compiled: None, diagnostics: diags };
    }
    let text = print::canonical(&as_written);
    let decls = crate::knobs::knobs(&parsed);
    if let Some(d) = (!decls.is_empty()).then(|| crate::knobs::lost(src, &text, &decls)).flatten() {
        diags.push(d);
        return Check { compiled: None, diagnostics: diags };
    }
    // (a section played in several generations is lowered once a generation: its warnings are said once)
    let mut seen: Vec<(usize, usize, String)> = Vec::new();
    diags.retain(|d| {
        let k = (d.span.start, d.span.end, d.message.clone());
        if seen.contains(&k) {
            false
        } else {
            seen.push(k);
            true
        }
    });
    let warnings: Vec<Diagnostic> = diags.clone();
    let arranged = lowered.arranged || flat_chain;
    let decks = if arranged { segments.first().map(|s| s.decks.clone()).unwrap_or_default() } else { c.decks };
    let mut compiled = Compiled {
        cid: program_cid(&text),
        text,
        tempo: c.tempo,
        swing: c.swing,
        key: c.key,
        decks,
        controls: number_duplicates(c.controls),
        warnings,
        arranged,
        segments,
        end: if lowered.end_default && top_total.is_some() { top_total } else { lowered.end },
        looped: lowered.looped || flat_chain,
        loop_from: if flat_chain { 0 } else { lowered.loop_from },
        flow: lowered.flow.clone(),
        flat_clock: flat_chain,
        lineage,
        evolves,
        section_keys,
        linked: crate::linked::structure(&lowered),
        tempo_map,
        assertions: Vec::new(),
        source: src.to_string(),
        rights,
        set: None,
        knobs: decls,
        next: crate::knobs::next(&parsed),
        station: None,
        booth: c.booth,
        plays: parse::closure_of(&parsed.imports),
        sing: c.sing_lines,
        launches: crate::launch::Launches { table: lowered.launches.clone(), scenes: Default::default() },
        flat_lines: lowered.globals.iter().flat_map(|f| std::iter::once(f.span).chain(f.via.iter().copied())).collect(),
        notes: notes_of(&parsed.comments, src),
        timeline: crate::timeline::build(&lowered, src),
        speech,
        ace,
    };
    // F12: the assertions. A name that is nowhere is an error; a false static one is one too when enforcing; a level one is a note
    // (a scene is not judged: its assertions are the program's, about the song as written)
    let (checked, mut adiags) = if scene.is_some() { (Vec::new(), Vec::new()) } else { crate::assertion::check(&parsed.program, &compiled) };
    if enforce {
        for c in checked.iter().filter(|c| c.status == crate::assertion::Status::Fail) {
            let d = Diagnostic::error(c.span, c.line());
            adiags.push(match &c.help {
                Some(h) => d.help(h.clone()),
                None => d,
            });
        }
    }
    if !adiags.is_empty() {
        diags.extend(adiags.iter().cloned());
        diags.sort_by_key(|d| (d.span.start, d.severity != crate::diag::Severity::Error));
        if adiags.iter().any(Diagnostic::is_error) {
            return Check { compiled: None, diagnostics: diags };
        }
        compiled.warnings.extend(adiags);
        compiled.warnings.sort_by_key(|d| (d.span.start, d.severity != crate::diag::Severity::Error));
    }
    compiled.assertions = checked;
    // each scene a `launch` names, compiled as a program of its own: the song replaced by it (launch.rs). A line that counts from a section
    // the scene has not got does not fire there, and is said where it is; an error in the scene is said where it is, and says which scene.
    if scene.is_none() && !compiled.launches.is_empty() {
        let mut failed = false;
        for l in lowered.launches.iter() {
            if compiled.launches.scenes.contains_key(&l.scene) {
                continue;
            }
            let sub = check_mode_in(src, env, false, Some(l));
            let line = crate::diag::line_col(src, l.span.start).0;
            match sub.compiled {
                Some(v) => {
                    compiled.launches.scenes.insert(l.scene.clone(), Box::new(v));
                    // what the scene leaves out: a line that counts from a section it has not got is said where it is
                    for d in sub.diagnostics.iter().filter(|d| d.message.contains("is not in the scene")) {
                        let said = Diagnostic { help: Some(format!("the `launch` on line {line} plays the scene on its own, so what it counts from must be in it")), ..d.clone() };
                        if !diags.contains(&said) {
                            diags.push(said.clone());
                            compiled.warnings.push(said);
                        }
                    }
                }
                None => {
                    failed = true;
                    for d in sub.diagnostics.iter().filter(|d| d.is_error()).take(3) {
                        let said = format!("in the scene `{}` (the `launch` on line {line}), which plays on its own", l.scene);
                        diags.push(Diagnostic { help: Some(d.help.as_ref().map_or(said.clone(), |h| format!("{h} ({said})"))), ..d.clone() });
                    }
                }
            }
        }
        diags.sort_by_key(|d| (d.span.start, d.severity != crate::diag::Severity::Error));
        compiled.warnings.sort_by_key(|d| (d.span.start, d.severity != crate::diag::Severity::Error));
        // (the song and its scenes are one performance: a hand that is early in any of them holds all of them back alike)
        let ahead = compiled.launches.scenes.values().map(|v| v.held_back()).fold(compiled.held_back(), u8::max);
        if ahead > 0 {
            compiled.hold_back(ahead);
            compiled.launches.scenes.values_mut().for_each(|v| v.hold_back(ahead));
        }
        if failed {
            return Check { compiled: None, diagnostics: diags };
        }
    }
    Check { compiled: Some(compiled), diagnostics: diags }
}

fn number_duplicates(mut cs: Vec<Control>) -> Vec<Control> {
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for c in &mut cs {
        let n = seen.entry(c.key.clone()).or_insert(0);
        *n += 1;
        if *n > 1 {
            c.key = format!("{}#{}", c.key, n);
        }
    }
    cs
}

/// The roles of a net deck that make one of the four DJ stems (docs/dj-language.md "Stems"): `vocals` is the lead, the melody,
/// where a `sing` goes and what the engine's STEMS "mic" button mutes; `other` is the rest of the tonal parts.
pub fn stem_roles(stem: &str) -> &'static [&'static str] {
    match stem {
        "drums" => &["kick", "snare", "hihat", "clap"],
        "bass" => &["bass"],
        "vocals" => &["melody"],
        "other" => &["harmony", "arp"],
        _ => &[],
    }
}

/// What puts an audio placement back (X2): its clip stopped, and the vocoder it was routed to let go, last first.
fn clip_undo(effect: &Effect) -> Vec<Call> {
    let Effect::Calls(calls) = effect else { return Vec::new() };
    let mut out = Vec::new();
    for c in calls.iter().rev() {
        let Some(o) = c.params.as_object() else { continue };
        match (c.noun.as_str(), o.get("action").and_then(JsonValue::as_str)) {
            ("clips", Some("play")) => out.push(Call { noun: "clips".into(), params: JsonValue::Object(JsonObject::from_pairs([("action", JsonValue::str("stop")), ("asset", o.get("asset").cloned().unwrap_or(JsonValue::Null))])) }),
            ("ace", Some("play")) => out.push(Call { noun: "ace".into(), params: JsonValue::Object(JsonObject::from_pairs([("action", JsonValue::str("stop")), ("sample", o.get("sample").cloned().unwrap_or(JsonValue::Null))])) }),
            ("speech", Some("play")) => out.push(Call { noun: "speech".into(), params: JsonValue::Object(JsonObject::from_pairs([("action", JsonValue::str("stop")), ("sample", o.get("sample").cloned().unwrap_or(JsonValue::Null))])) }),
            ("vocoder", Some("set")) if o.get("modulator").and_then(JsonValue::as_str).is_some_and(|m| m.starts_with("clip:") || m == crate::say::MODULATOR) => {
                out.push(Call { noun: "vocoder".into(), params: JsonValue::Object(JsonObject::from_pairs([("action", JsonValue::str("set")), ("instance", o.get("instance").cloned().unwrap_or(JsonValue::int(0))), ("modulator", JsonValue::str("none")), ("on", JsonValue::Bool(false))])) })
            }
            _ => {}
        }
    }
    out
}

pub(crate) struct Compiler<'a> {
    pub(crate) src: &'a str,
    pub(crate) env: Env<'a>,
    pub(crate) diags: Vec<Diagnostic>,
    pub(crate) tempo: Option<f64>,
    /// What every deck's [`DeckIr::ahead`] is.
    pub(crate) ahead: u8,
    pub(crate) swing: Option<f64>,
    pub(crate) key: Option<Key>,
    pub(crate) decks: BTreeMap<Deck, DeckIr>,
    pub(crate) controls: Vec<Control>,
    /// The program's samples and loops, `name -> else voice`: `inst=NAME` is one of these.
    pub(crate) samples: BTreeMap<String, Option<String>>,
    /// How many bars a pattern with chance is unrolled over in the scope being built: a section's length (up to a net),
    /// [`crate::chance::DEFAULT_BARS`] with no sections (F7).
    pub(crate) chance_bars: u32,
    /// The chords the Roman numerals of the scope being built name (the section's, or the song's when it has no sections):
    /// what a `vary` in it re-picks toward. None when no tonal part of it has a numeral.
    pub(crate) section_chords: Option<std::sync::Arc<crate::vary::SectionChords>>,
    /// Every tempo the program says, in the order it said them: the top-level settings, then the lines (F3, tempo.rs).
    pub(crate) tempos: Vec<crate::tempo::TempoEvent>,
    /// The map of `tempos`, once every line is read ([`Compiler::settle_tempo`]).
    pub(crate) tempo_map: crate::tempo::TempoMap,
    /// The bar (of the song) the section whose control lines are being compiled ends on: an lfo with no `over` stops
    /// there (F4, shape.rs). None outside a section.
    pub(crate) seg_end: Option<u32>,
    /// The section a `sing` line being compiled belongs to (its index among the segments, and its first bar), for a sung
    /// part that goes into that section's nets (sing.rs, "In the nets").
    pub(crate) sing_into: Option<(usize, u32)>,
    /// The sung parts to add to the decks' nets once every line is compiled.
    pub(crate) sung: Vec<crate::sing::SungPart>,
    /// Every `sing` line's windows, for the constraints (constraint.rs): the same whatever the host.
    pub(crate) sing_lines: Vec<crate::sing::SingLine>,
    /// The cue points the program declares, `(sample, name) -> where` (`cue tune.drop at bar 32`, the DJ tier).
    pub(crate) cues: BTreeMap<(String, String), crate::ast::CueAt>,
    /// Does the program use a construct of the DJ tier (a cue point, a stem, a deck's loop or jump)? check says `needs: booth`.
    pub(crate) booth: bool,
    /// The program's samples and loops by name, `name -> src` (`sha256:HEX` once the file is found): what `row: clip NAME` names (X2).
    pub(crate) clip_assets: BTreeMap<String, String>,
    /// Where each `row: clip NAME` plays, `name -> (first bar, bar it ends on or None: no end, line)`: two lines that overlap on one
    /// name are one clip slot twice, an error (X2).
    pub(crate) clip_spans: BTreeMap<String, Vec<(f64, Option<f64>, Span)>>,
    /// The program's spoken samples by name (`sample NAME from say "..."`, say.rs): `row: clip NAME` plays one of these too.
    pub(crate) speech: BTreeMap<String, crate::say::Spoken>,
    /// The program's generated samples by name (`sample NAME from ace ...`, ace.rs): `row: clip NAME` plays these too.
    pub(crate) ace: BTreeMap<String, crate::ace::AceClip>,
}

/// A part gathered from the program, before its notes are read.
#[derive(Clone, Copy)]
pub(crate) struct RawPart<'a> {
    pub(crate) part: &'a Part,
    /// The line it is on, and the calls and repeats that expanded it (innermost first).
    pub(crate) line: Span,
    pub(crate) via: &'a [Span],
    /// F10: the bar of its section this part's stretch begins at (a stacked section's later stretches): the
    /// part's cycles are rotated to start there. 0 for everything else.
    pub(crate) phase: u32,
}

/// The MIDI note an event of a part plays: its own, or (a hit) its drum's, or the key's tonic in the part's octave.
fn hit_note(role: &str, key: Key, octave: i32, sound: Sound) -> i32 {
    match sound {
        Sound::Note(n) => n,
        Sound::Hit => match role {
            "kick" => 36,
            "snare" => 38,
            "hihat" => 42,
            "clap" => 39,
            _ => music::midi(key.tonic, octave),
        },
    }
}

pub(crate) fn fnv(s: &str) -> u32 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    ((h >> 32) ^ h) as u32
}

impl<'a> Compiler<'a> {
    pub(crate) fn err(&mut self, d: Diagnostic) {
        self.diags.push(d);
    }

    /// `cue SAMPLE.NAME at bar N [beat B]`: a cue point of a sample the program declares, once (the DJ tier).
    pub(crate) fn cue_points(&mut self, p: &Program) {
        for s in &p.stmts {
            let StmtKind::Cue(c) = &s.kind else { continue };
            self.booth = true;
            if !self.samples.contains_key(&c.source.text) {
                let mut d = Diagnostic::error(c.source.span, format!("`{}` is no sample of this program: a cue point is a place in a sample it declares", c.source.text));
                d = match parse::nearest(&c.source.text, self.samples.keys().map(String::as_str)) {
                    Some(n) => d.help(format!("did you mean `cue {n}.{} ...`?", c.name.text)),
                    None => d.help(format!("sample {} from \"sha256:...\"   then   cue {}.{} at {}   (a program's own cue points are its sections)", c.source.text, c.source.text, c.name.text, c.at.canonical())),
                };
                self.err(d);
                continue;
            }
            let k = (c.source.text.clone(), c.name.text.clone());
            if let Some(was) = self.cues.get(&k) {
                self.err(Diagnostic::error(c.name.span, format!("`{}.{}` is a cue point already, at {}", c.source.text, c.name.text, was.canonical())).help("give this one another name, or keep one of the two"));
                continue;
            }
            self.cues.insert(k, c.at.clone());
        }
    }

    pub(crate) fn settings(&mut self, p: &Program) {
        for s in &p.stmts {
            let StmtKind::Setting(set) = &s.kind else { continue };
            match set {
                Setting::Tempo(n) => {
                    if !(40.0..=300.0).contains(&n.value) {
                        self.err(Diagnostic::error(n.span, "a tempo is 40 to 300 BPM").found(n.span.text(self.src).to_string()));
                    } else {
                        self.tempos.push(crate::tempo::TempoEvent::set(crate::rat::Rat::ZERO, n.value, s.span));
                    }
                    if self.tempo.is_some() {
                        self.diags.push(Diagnostic::warning(s.span, "tempo is set twice; the last one wins"));
                    }
                    self.tempo = Some(n.value);
                }
                Setting::TempoRamp(r) => {
                    if self.tempo.is_some() {
                        self.diags.push(Diagnostic::warning(s.span, "tempo is set twice; the last one wins"));
                    }
                    if let Some(first) = self.tempo_setting(s.span, &crate::tempo::TempoSpec::Ramp(r.clone())) {
                        self.tempo = Some(first);
                    }
                }
                Setting::Swing(n) => {
                    if !(0.0..=1.0).contains(&n.value) {
                        self.err(Diagnostic::error(n.span, "swing is 0 to 1").found(n.span.text(self.src).to_string()));
                    }
                    if self.swing.is_some() {
                        self.diags.push(Diagnostic::warning(s.span, "swing is set twice; the last one wins"));
                    }
                    self.swing = Some(n.value);
                }
                Setting::Key(k) => match Key::parse(&k.text) {
                    Some(key) => {
                        if self.key.is_some() {
                            self.diags.push(Diagnostic::warning(s.span, "key is set twice; the last one wins"));
                        }
                        self.key = Some(key);
                    }
                    None => self.err(
                        Diagnostic::error(k.span, format!("`{}` is not a key", k.text))
                            .expected(&["a key like am, c, f#m or d:dorian"])
                            .found(format!("`{}`", k.text))
                            .help(format!("modes: {}", music::MODES.join(", "))),
                    ),
                },
            }
        }
    }

    /// Gather a scope's part lines by deck (a role twice on one deck is an error).
    pub(crate) fn gather<'l>(&mut self, lines: &'l [FlatLine]) -> BTreeMap<Deck, Vec<RawPart<'l>>> {
        let mut raw: BTreeMap<Deck, Vec<RawPart>> = BTreeMap::new();
        for fl in lines {
            let Body::Parts(ps) = &fl.line.body else { continue };
            let Some((Target::Deck(d), _)) = fl.line.target else { continue };
            let slot = raw.entry(d).or_default();
            for part in ps {
                // (a right copy follows the part it copies: a part of the same role, on purpose)
                if let Some(first) = slot.iter().find(|r| r.part.role.text == part.role.text).filter(|_| !part.right) {
                    let at = crate::diag::line_col(self.src, first.part.role.span.start);
                    self.diags.push(
                        Diagnostic::error(part.role.span, format!("deck {} already has a `{}` part (line {})", d.name(), part.role.text, at.0))
                            .help("one part per role: put two sounds in one pattern with [a, b], or use another role"),
                    );
                    continue;
                }
                slot.push(RawPart { part, line: fl.span, via: &fl.via, phase: fl.phase.unwrap_or(0) });
            }
        }
        raw
    }

    /// The control-deck lines a switch of an `arrange { }` holds back ([`expand::Lowered::quiet`], docs/beatscript/ext-control.md): each
    /// is compiled as a control line is (a `duck` or a `mix` by the mix pass, in the section it was held back in), for what the
    /// compiler says of it, and kept nowhere (no control, no tempo event), so a line that no play fires is checked all the same.
    /// What a line said where another play fires it is not said twice.
    pub(crate) fn check_quiet(&mut self, lw: &expand::Lowered) {
        if lw.quiet.is_empty() {
            return;
        }
        let (controls, tempos, said) = (self.controls.len(), self.tempos.len(), self.diags.len());
        let seg_end = self.seg_end.take();
        for (seg, fl) in &lw.quiet {
            // an lfo with no `over` runs to the end of the section it was held back in, as where it plays (F4)
            self.seg_end = seg.and_then(|i| lw.segments.get(i)).map(|s| crate::mixmoves::section_span(fl, s, lw).1);
            self.controls_of(std::slice::from_ref(fl));
        }
        self.seg_end = None;
        // a `duck` and a `mix` are the mix pass's (mixmoves.rs), read in the section they were held back in
        self.check_quiet_mixes(lw);
        self.controls.truncate(controls);
        self.tempos.truncate(tempos);
        self.seg_end = seg_end;
        for d in self.diags.split_off(said) {
            if !self.diags.iter().any(|x| x.span == d.span && x.message == d.message) {
                self.diags.push(d);
            }
        }
    }

    pub(crate) fn controls_of(&mut self, lines: &[FlatLine]) {
        for fl in lines {
            // (F10: a line carried into a later stretch of a stacked section already fired in the first)
            if fl.phase.is_some() {
                continue;
            }
            match &fl.line.body {
                Body::Action(_) | Body::Do(_) => self.control(fl),
                _ => {}
            }
        }
    }

    /// Every `evolve`: each section (or the whole program) it is in becomes one segment per generation,
    /// the parts of generation n+1 made from those of generation n by its rules. The generations and where
    /// they came from are the lineage.
    pub(crate) fn evolve(&mut self, lw: &expand::Lowered, segments: &mut Vec<Segment>) -> (Vec<Generation>, Vec<EvolveRun>, Option<u32>) {
        let mut lineage = Vec::new();
        let mut runs: Vec<EvolveRun> = Vec::new();
        let mut top_total = None;
        let mut order: Vec<&(usize, EvolveBlock)> = lw.evolves.iter().collect();
        order.sort_by_key(|(k, _)| std::cmp::Reverse(*k));
        let mut made: Vec<(usize, Vec<Generation>)> = Vec::new();
        for (k, block) in order {
            let Some(mut seg) = segments.get(*k).cloned() else { continue };
            let before = self.diags.len();
            crate::evolve::check(block, &seg.decks, &mut self.diags);
            if self.diags[before..].iter().any(Diagnostic::is_error) {
                continue;
            }
            let analysis = crate::evolve::analyse(block, &seg.decks);
            // the last generation: said, or (a section) as many as fit, or (a program of its own) its orbit
            let last = match block.last {
                Some((n, _)) => n,
                None if lw.top_unbounded && *k == 0 => match analysis.period {
                    Some(p) if u64::from(analysis.tail) + p <= u64::from(crate::evolve::MAX_GENS) => {
                        let g = analysis.tail + p as u32;
                        seg.bars = (g + 1) * block.every;
                        segments[*k].bars = seg.bars;
                        top_total = Some(seg.bars);
                        g
                    }
                    _ => {
                        self.err(Diagnostic::error(block.span, format!("this evolve has no `stop`, and its orbit is {} (tail {}): too long to play through", analysis.period.map_or("not found".to_string(), |p| format!("{} generations", crate::evolve::group(p))), analysis.tail)).help(format!("say where it stops: `stop when gen == N` (up to {})", crate::evolve::MAX_GENS)));
                        continue;
                    }
                },
                None => {
                    let fit = seg.bars.div_ceil(block.every).saturating_sub(1);
                    if fit > crate::evolve::MAX_GENS {
                        self.diags.push(Diagnostic::warning(block.span, format!("{} generations fit this section: it evolves {} times and plays the last generation to its end", fit + 1, crate::evolve::MAX_GENS)).help("a longer `every`, or `stop when gen == N`"));
                    }
                    fit.min(crate::evolve::MAX_GENS)
                }
            };
            runs.push(EvolveRun { scope: seg.name.clone(), block: block.clone(), gen0: seg.decks.clone(), analysis, last, bars: seg.bars });
            let mut gens: Vec<Segment> = Vec::new();
            let mut cur = seg.decks.clone();
            let mut forked: Option<String> = None;
            let mut g = 0u32;
            let mut gl = Vec::new();
            let mut net_cids = crate::evolve::NetCids::default();
            loop {
                let start = g * block.every;
                if start >= seg.bars {
                    self.diags.push(Diagnostic::warning(block.span, format!("generations {g} to {last} never play: the section is {} bars and a generation is {}", seg.bars, block.every)));
                    break;
                }
                // the last generation plays on to the end of the section
                let bars = if g >= last { seg.bars - start } else { block.every.min(seg.bars - start) };
                let cid = crate::evolve::generation_cid_with(&cur, &mut net_cids);
                gl.push(Generation { scope: seg.name.clone(), gen: g, cid: cid.clone(), forked_from: forked.clone(), start: seg.start + start, bars });
                forked = Some(cid);
                gens.push(Segment { name: seg.name.clone(), start: seg.start + start, bars, decks: cur.clone(), gen: Some(g), header: seg.header, lines: seg.lines.clone(), chain: seg.chain || g > 0 });
                if g >= last {
                    break;
                }
                g += 1;
                cur = crate::evolve::step(block, &cur, g);
            }
            segments.splice(*k..=*k, gens);
            made.push((*k, gl));
        }
        made.sort_by_key(|(k, _)| *k);
        for (_, gl) in made {
            lineage.extend(gl);
        }
        runs.reverse();
        (lineage, runs, top_total)
    }

    /// Nets are at most [`MAX_BARS`] long. A deck whose parts take longer to come round is cut into stretches
    /// of that many bars, each its own net, loaded on the bar line the one before ends on: the same notes, so the
    /// song can be as long as its timeline. Decks that fit are left as they are (the same net across the
    /// stretches, so it is not reloaded). A program with no sections is given a timeline of the bars its
    /// decks take to come round together, and loops. Answers whether it made one.
    pub(crate) fn chain(&mut self, lw: &expand::Lowered, segments: &mut Vec<Segment>, key: Key) -> bool {
        let long = |ir: &DeckIr| ir.period as u64 > MAX_BARS;
        let _ = key;
        if !lw.arranged {
            if !self.decks.values().any(long) {
                return false;
            }
            let mut total = 1u64;
            for ir in self.decks.values() {
                total = lcm(total, ir.period as u64);
            }
            if total > MAX_SONG_BARS {
                self.err(Diagnostic::error(Span::default(), format!("the decks take {total} bars to come round together; the most is {MAX_SONG_BARS}")).help("give the parts alternations whose lengths share factors"));
                return false;
            }
            let decks = std::mem::take(&mut self.decks);
            segments.clear();
            segments.push(Segment { name: "main".into(), start: 0, bars: total as u32, decks: decks.clone(), gen: None, header: None, lines: lw.globals.iter().flat_map(|f| std::iter::once(f.span).chain(f.via.iter().copied())).collect(), chain: false });
            self.decks = decks;
            self.diags.push(Diagnostic::warning(Span::default(), format!("this program takes {total} bars to come round: it plays as nets of {MAX_BARS} bars chained, and loops")).help("`end at bar N` stops it; `section` and `arrange` say its structure"));
        }
        let mut out: Vec<Segment> = Vec::new();
        for seg in segments.drain(..) {
            if !seg.decks.values().any(long) {
                out.push(seg);
                continue;
            }
            let mut k = 0u32;
            while k * MAX_BARS as u32 <= seg.bars.saturating_sub(1) {
                let from = k * MAX_BARS as u32;
                let len = (seg.bars - from).min(MAX_BARS as u32);
                let mut decks = BTreeMap::new();
                for (d, ir) in &seg.decks {
                    if long(ir) {
                        let stretch = |grid: &[Vec<Hit>]| -> Vec<Vec<Hit>> { if grid.is_empty() { Vec::new() } else { (0..len as usize).map(|i| grid[(from as usize + i) % grid.len()].clone()).collect() } };
                        let long_part = |p: &PartIr| PartIr { cycles: stretch(&p.cycles), may: MayGrid(stretch(&p.may.0)), ..p.clone() };
                        // (a `jux`'d part's twin is stretched with it)
                        let parts = ir.parts.iter().map(|p| PartIr { twin: p.twin.as_ref().map(|t| Box::new(long_part(t))), ..long_part(p) }).collect();
                        let tempo = self.tempo_for_net(seg.start + from).or(ir.tempo);
                        decks.insert(*d, DeckIr { period: len as usize, parts, tempo, ..ir.clone() });
                    } else {
                        decks.insert(*d, ir.clone());
                    }
                }
                out.push(Segment { name: seg.name.clone(), start: seg.start + from, bars: len, decks, gen: seg.gen, header: seg.header, lines: seg.lines.clone(), chain: seg.chain || k > 0 });
                k += 1;
            }
        }
        *segments = out;
        !lw.arranged
    }

    /// `route=td3`: the part's first bar as the TD-3 editor's sixteen steps (note, octave shift,
    /// accent, slide, rest), one `td3 step` call each, once when its net lands. Sending it to the
    /// hardware is `do td3 write confirm=true`: a dry run unless asked.
    pub(crate) fn td3_control(&mut self, deck: Deck, section: Option<&str>, ir: &DeckIr, timing: Timing) {
        let Some(part) = ir.td3_part() else { return };
        const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
        let hits = part.cycles.first().cloned().unwrap_or_default();
        let mut calls = Vec::new();
        for step in 0..16u8 {
            let h = hits.iter().find(|h| h.step == step);
            let mut o = vec![("action", JsonValue::str("step")), ("step", JsonValue::int(i64::from(step)))];
            match h {
                Some(h) => {
                    let n = i32::from(h.note);
                    o.push(("note", JsonValue::str(NAMES[(n.rem_euclid(12)) as usize])));
                    o.push(("transpose", JsonValue::str(if n < 36 { "down" } else if n >= 48 { "up" } else { "none" })));
                    o.push(("accent", h.accent.into()));
                    o.push(("slide", h.slide.into()));
                    o.push(("rest", false.into()));
                }
                None => {
                    o.push(("rest", true.into()));
                    o.push(("accent", false.into()));
                    o.push(("slide", false.into()));
                }
            }
            calls.push(Call { noun: "td3".into(), params: JsonValue::Object(JsonObject::from_pairs(o)) });
        }
        calls.push(Call::new("td3", [("action", "step".into()), ("active", JsonValue::int(16))]));
        let label = section.map_or(String::new(), |s| format!("[{s}] "));
        self.controls.push(Control { key: format!("{label}route td3 deck {} {}", deck.name(), part.role), timing, effect: Effect::Calls(calls), span: Span::default(), hold: None, undo: Vec::new(), restore: None, via: Vec::new(), notice: None, window: None, lead: None });
    }

    /// L-15: a line in a section whose time comes after the section ends (`at bar 9` in a 4-bar section, an `every 8 bars` that
    /// first fires on bar 8) does not fire in it: a section counts its own bars from 0. Said once for the line, with the bar and
    /// the section's length. A ramp that starts inside and takes longer than the section is said too (it goes on after it).
    /// `controls[from..]` are the controls the line made. Words that name a section (`after drop`) or a phrase are not numbers
    /// of bars and are left alone.
    fn beyond_its_section(&mut self, fl: &FlatLine, seg: &expand::SegmentLines, lw: &expand::Lowered, from: usize) {
        use crate::dur::Pos;
        if fl.phase.is_some() {
            return;
        }
        let counted = matches!(&fl.line.when, Some((When::At(_) | When::AtPos(_) | When::Every(_) | When::EveryFrom(..) | When::EveryPos(..), _)));
        let (start, end) = crate::mixmoves::section_span(fl, seg, lw);
        let name = crate::mixmoves::section_of_path(&fl.path).map_or_else(|| seg.name.clone(), |(n, _)| n.to_string());
        let bars = end.saturating_sub(start);
        let long = format!("{bars} bar{}", if bars == 1 { "" } else { "s" });
        let (s, e) = (Rat::int(i64::from(start)), Rat::int(i64::from(end)));
        let at = fl.line.when.as_ref().map_or(fl.span, |(_, sp)| *sp);
        let rel = |r: Rat| Pos::from_bars(r.sub(s).unwrap_or(r)).map_or_else(|| format!("bar {}", r.sub(s).unwrap_or(r)), Pos::canonical);
        // (once for a word in the text: the copies of a `repeat` and a section placed twice share it)
        let said = format!("of section {name}, which is only");
        if self.diags.iter().any(|d| d.span == at && d.message.contains(&said)) {
            return;
        }
        for c in &self.controls[from..] {
            let (first, repeats) = match c.timing {
                Timing::At(b) => (Rat::int(i64::from(b)), false),
                Timing::AtPos(p) => (p, false),
                Timing::EveryFrom(_, f) => (Rat::int(i64::from(f)), true),
                Timing::EveryPos { from, .. } => (from, true),
                _ => continue,
            };
            // (a macro's call goes a beat ahead: its line's own time is what the section has or has not)
            let first = c.lead.and_then(|l| first.add(l).ok()).unwrap_or(first);
            if first >= e {
                if !counted {
                    continue;
                }
                let what = if repeats { "first fires" } else { "is due" };
                let msg = format!("this line {what} at {} of section {name}, which is only {long} long (bars 0 to {}): it does not fire in the section", rel(first), bars.saturating_sub(1));
                let help = format!("a section counts its own bars from 0, so `at bar 3` is the last bar of a 4-bar section; this is due at bar {} of the song, after the section ends", first.floor());
                self.diags.push(Diagnostic::warning(at, msg).help(help));
                return;
            }
            if !repeats {
                if let Effect::Ramp(r) = c.effect.base() {
                    if let Ok(done) = first.add(r.bars.as_bars()) {
                        if done > e {
                            let msg = format!("this ramp takes {} and starts at {} of section {name}, which is only {long} long: it is still moving when the section ends, and goes on after it", r.bars.canonical(), rel(first));
                            self.diags.push(Diagnostic::warning(at, msg).help("a ramp is not cut at the end of its section; `over` the bars that are left, or give the section more bars"));
                            return;
                        }
                    }
                }
            }
        }
    }

    /// Everything: the controls of every scope, and the nets (for a song with a timeline, one set
    /// per section: the song's own part lines under each section's).
    pub(crate) fn build(&mut self, lw: &expand::Lowered, key: Key) -> Vec<Segment> {
        self.controls_of(&lw.globals);
        for seg in &lw.segments {
            for fl in &seg.lines {
                // an lfo with no `over` runs to the end of its section (F4): in a stack of unequal lengths that is not the end of
                // the stretch the line is in, but the bar where the section itself ends (F10, as a mix is held)
                self.seg_end = Some(crate::mixmoves::section_span(fl, seg, lw).1);
                let before = self.controls.len();
                self.controls_of(std::slice::from_ref(fl));
                self.beyond_its_section(fl, seg, lw, before);
            }
        }
        self.seg_end = None;
        self.tempo_clashes(lw);
        // every tempo is said: the map, and the tempo the program starts at (F3); a duck's pump is chosen at that tempo (F8), so
        // this comes before the mix lines are read
        self.settle_tempo();
        self.mix_controls(lw);
        let global = self.gather(&lw.globals);
        let global_shift = self.shifts(&lw.globals);
        if !lw.arranged {
            self.section_chords = self.numeral_chords(global.values().flatten(), key);
            for (deck, parts) in &global {
                if let Some(mut ir) = self.deck(*deck, parts, key) {
                    shift_deck(&mut ir, global_shift.get(deck).copied().unwrap_or(0));
                    self.td3_control(*deck, None, &ir, Timing::Now);
                    self.decks.insert(*deck, ir);
                }
            }
            self.section_chords = None;
            let decks = std::mem::take(&mut self.decks);
            self.sing_controls(&lw.globals, &decks);
            self.decks = decks;
            for sp in std::mem::take(&mut self.sung) {
                crate::sing::add_sung_part(&mut self.decks, sp);
            }
            return Vec::new();
        }
        let mut out = Vec::new();
        let program_key = key;
        for seg in &lw.segments {
            // (F10: a later stretch of a stack begins `phase` bars into its section, so its chance is unrolled over those bars
            // and the stretch's own: the net the part is rotated from says every bar the section has said by then)
            self.chance_bars = seg.phase.saturating_add(seg.bars).clamp(1, crate::chance::MAX_UNROLL);
            // a section's own `key` re-keys its degrees, numerals and markov default (F5)
            let key = crate::scale::key_of(seg, program_key);
            // the nets of a section are made at the tempo a curve has where it begins (F3)
            let program_tempo = self.tempo;
            if let Some(t) = self.tempo_for_net(seg.start) {
                self.tempo = Some(t);
            }
            let own = self.gather(&seg.lines);
            // the section's numeral chords (a `vary` re-picks toward them): its own parts' first, then the song's
            self.section_chords = self.numeral_chords(own.values().flatten().chain(global.values().flatten()), key);
            // `deck A: shift N`: the section's own, else the song's (outside every section)
            let mut shift = global_shift.clone();
            shift.extend(self.shifts(&seg.lines));
            let mut decks: BTreeMap<Deck, DeckIr> = BTreeMap::new();
            let mut all: Vec<Deck> = global.keys().chain(own.keys()).copied().collect();
            all.sort();
            all.dedup();
            for d in all {
                let mut parts: Vec<RawPart> = own.get(&d).cloned().unwrap_or_default();
                for g in global.get(&d).into_iter().flatten() {
                    if !parts.iter().any(|p| p.part.role.text == g.part.role.text) {
                        // (F10: in a later stretch of a stack the song's own parts go on from where they were)
                        parts.push(RawPart { phase: seg.phase, ..*g });
                    }
                }
                // the song's parts first, as written: stable whatever the section adds
                parts.sort_by_key(|p| p.part.span.start);
                if let Some(mut ir) = self.deck(d, &parts, key) {
                    // the net says the key it is in where the section re-keyed it and the deck plays pitches (a drum
                    // deck's net does not change with the key)
                    if seg.key.is_some() && ir.parts.iter().any(|p| !matches!(p.role.as_str(), "kick" | "snare" | "hihat" | "clap")) {
                        ir.key = Some(key);
                    }
                    shift_deck(&mut ir, shift.get(&d).copied().unwrap_or(0));
                    self.td3_control(d, Some(&format!("{}@{}", seg.name, seg.start)), &ir, Timing::At(seg.start));
                    decks.insert(d, ir);
                }
            }
            // the lines that play in it: the song's own, and the section's, with the calls that made them
            let lines: Vec<Span> = lw.globals.iter().chain(seg.lines.iter()).flat_map(|f| std::iter::once(f.span).chain(f.via.iter().copied())).collect();
            let mut lines = lines;
            lines.extend(seg.header_more.iter().copied());
            self.tempo = program_tempo;
            out.push(Segment { name: seg.name.clone(), start: seg.start, bars: seg.bars, decks, gen: None, header: seg.header, lines, chain: seg.chain });
            self.section_chords = None;
        }
        self.sing_sections(&lw.segments, &out);
        self.sing_globals(&lw.globals, &out);
        for sp in std::mem::take(&mut self.sung) {
            if let Some(seg) = sp.segment.and_then(|i| out.get_mut(i)) {
                crate::sing::add_sung_part(&mut seg.decks, sp);
            }
        }
        out
    }

    /// `deck A: shift N` (docs/BEATSCRIPT.md "Deck shift"): the shift of each deck in a scope's lines, checked. A shift is a deck's
    /// place in its section, so it has a deck, no time word and no `for`, and it is a whole number of sixteenth steps,
    /// -[`MAX_SHIFT`] to [`MAX_SHIFT`]; a deck is shifted once a scope. A deck with no shift line is not in the map.
    pub(crate) fn shifts(&mut self, lines: &[FlatLine]) -> BTreeMap<Deck, i32> {
        let mut out: BTreeMap<Deck, (i32, Span)> = BTreeMap::new();
        for fl in lines {
            let Body::Action(Action::Shift { head, by }) = &fl.line.body else { continue };
            let l = &fl.line;
            let Some((Target::Deck(d), _)) = l.target else {
                let at = l.target.map_or(head.span, |(_, sp)| sp);
                self.err(Diagnostic::error(at, "`shift` moves a deck's parts: it needs a deck").help(format!("deck A: shift {}", by.span.text(self.src))));
                continue;
            };
            if let Some(at) = l.when.as_ref().map(|(_, sp)| *sp).or(l.hold.map(|(_, sp)| sp)).or((!fl.untimed).then_some(fl.span)) {
                self.err(
                    Diagnostic::error(at, "a shift is where a deck's parts sit in their section, all the time it plays: it takes no time word")
                        .help(format!("deck {}: shift {}   (in the section it moves; a section of its own for a stretch that is shifted)", d.name(), by.span.text(self.src))),
                );
                continue;
            }
            if !by.int || by.value.abs() > f64::from(MAX_SHIFT) {
                self.err(
                    Diagnostic::error(by.span, format!("a shift is a whole number of sixteenth steps, -{MAX_SHIFT} to {MAX_SHIFT}"))
                        .found(by.span.text(self.src).to_string())
                        .help(format!("deck {}: shift 2   (half a beat later)   deck {}: shift -1   (a sixteenth earlier)", d.name(), d.name())),
                );
                continue;
            }
            if let Some((_, was)) = out.get(&d) {
                let line = crate::diag::line_col(self.src, was.start).0;
                self.err(Diagnostic::error(fl.span, format!("deck {} is shifted twice here (line {line})", d.name())).help("one `shift` a deck a section: keep one"));
                continue;
            }
            out.insert(d, (by.value as i32, fl.span));
        }
        out.into_iter().map(|(d, (n, _))| (d, n)).collect()
    }

    // ---- patterns

    /// The chords the Roman numerals of a scope name (vary.rs [`crate::vary::SectionChords`]): its first tonal part with a
    /// numeral in it, `harmony` before `arp`, `bass` and `melody` (in the order given), read bar by bar as a harmony part
    /// in `key`, so each numeral is its whole chord. Nothing it says is reported: the part is compiled, and says it, as itself.
    fn numeral_chords<'p>(&self, parts: impl Iterator<Item = &'p RawPart<'p>>, key: Key) -> Option<std::sync::Arc<crate::vary::SectionChords>> {
        let parts: Vec<&RawPart> = parts.filter(|r| !r.part.right && crate::vary::has_numeral(&r.part.pattern)).collect();
        let part = ["harmony", "arp", "bass", "melody"].iter().find_map(|role| parts.iter().find(|r| r.part.role.text == *role))?.part;
        let (long, _) = crate::sugar::part(part);
        let bars = crate::meter::part_bars(&long)?.clamp(1, MAX_SONG_BARS) as i64;
        let mut table = crate::pattern::SpanTable::default();
        let mut diags = Vec::new();
        let seed = fnv(&format!("chords:{}", print::part(&long)));
        let mut ctx = Ctx { key, octave: 4, vel: 100, seed, hit_root: Some(music::midi(key.tonic, 4)), src: self.src, diags: &mut diags, spans: &mut table, chance: crate::chance::ChanceCtx::default(), scale: crate::scale::ScaleCtx::new("harmony", false), reads: 0, over: false, chords: None, reading: Default::default() };
        let mut out = crate::vary::SectionChords::default();
        for c in 0..bars {
            ctx.chance.bar = c;
            ctx.chance.slot = Some((crate::rat::Rat::ZERO, crate::rat::Rat::ONE));
            out.bars.push(crate::vary::chords_of_bar(&pattern::eval_part(&long.pattern, c, &mut ctx)));
        }
        out.bars.iter().any(|b| !b.is_empty()).then(|| std::sync::Arc::new(out))
    }

    pub(crate) fn deck(&mut self, deck: Deck, written: &[RawPart], key: Key) -> Option<DeckIr> {
        // pattern sugar (`c2~3`, `x?`, `ply(..)`, `poly(..)` ...) is its longhand from here on (sugar.rs): the parts
        // are evaluated written out, so sugar and longhand are the same nets by construction
        let mut longs = Vec::with_capacity(written.len());
        let mut sugar_failed = false;
        for r in written {
            let (long, diags) = crate::sugar::part(r.part);
            for d in diags {
                sugar_failed |= d.is_error();
                if !self.diags.iter().any(|x| x.span == d.span && x.message == d.message) {
                    self.err(d);
                }
            }
            longs.push(long);
        }
        if sugar_failed {
            return None;
        }
        let parts: Vec<RawPart> = written.iter().zip(&longs).map(|(r, part)| RawPart { part, ..*r }).collect();
        let parts = &parts[..];
        let mut period = 1u64;
        for r in parts {
            match crate::meter::part_bars(r.part) {
                Some(p) => period = lcm(period, p),
                None => {
                    self.err(Diagnostic::error(r.part.pattern.span, "this pattern takes too many bars to come round").help(format!("the most is {MAX_SONG_BARS} bars")));
                    return None;
                }
            }
        }
        // parts with a cycle of their own (`hihat/12`) must come round inside one net (F6)
        let all: Vec<&Part> = parts.iter().map(|r| r.part).collect();
        if !self.polymeter_fits(deck, &all, period) {
            return None;
        }
        // a pattern with chance differs every bar: its net is as long as the section (F7)
        if parts.iter().any(|r| crate::chance::has_chance(&r.part.pattern)) {
            period = crate::chance::unrolled_period(period, self.chance_bars);
        }
        if period > MAX_SONG_BARS {
            let at = parts.first().map_or(Span::default(), |r| r.part.span);
            self.err(Diagnostic::error(at, format!("deck {}'s parts take {period} bars to come round together; the most is {MAX_SONG_BARS}", deck.name())).help("shorten an alternation <...> or give two parts alternations of the same length"));
            return None;
        }
        let mut out: Vec<PartIr> = Vec::new();
        let mut ok = true;
        for (i, r) in parts.iter().enumerate() {
            match self.part(deck, r.part, written[i].part, r.line, r.via, key, period as usize) {
                Some(mut p) => {
                    // F10: a stacked section's later stretch begins `phase` bars into it
                    if r.phase > 0 && !p.cycles.is_empty() {
                        for grid in p.grids_mut() {
                            let n = grid.len();
                            grid.rotate_left(r.phase as usize % n);
                        }
                    }
                    // a right copy (`jux`) is its part's twin, not a part of its own
                    match out.last_mut().filter(|_| r.part.right) {
                        Some(owner) => {
                            // a sampled voice plays on the sampler, which sits in the middle: both copies are heard there
                            let sampled = owner.kit.as_deref().is_some_and(|k| !k.starts_with("synth:") && !crate::seed::KITS.contains(&k) && k != pattern::CRASH_KIT && k != pattern::BRUSH_KIT) || owner.sound.as_deref().is_some_and(|s| s.starts_with("inst:") || s.starts_with("cat:") || s.starts_with("sf:") || s.starts_with("kit:"));
                            if sampled {
                                let what = owner.kit.as_deref().map(|k| format!("kit={k}")).or_else(|| owner.sound.as_deref().map(|s| format!("sound={s}"))).unwrap_or_default();
                                self.diags.push(
                                    Diagnostic::warning(r.part.role.span, format!("`jux` on `{}` with `{what}`: a sampled voice plays in the middle, so both copies are heard there", owner.role))
                                        .help("a `synth:` voice (`sound=synth:NAME`, `kit=synth:NAME`) can be placed to one side"),
                                );
                            }
                            owner.twin = Some(Box::new(p))
                        }
                        None => out.push(p),
                    }
                }
                None => ok = false,
            }
        }
        // every part with a twin plays a second set of voices
        let twinned: Vec<&PartIr> = out.iter().filter(|p| p.twin.is_some()).collect();
        if twinned.len() > MAX_TWINNED {
            if let Some(r) = parts.iter().filter(|r| r.part.right).nth(MAX_TWINNED) {
                self.diags.push(
                    Diagnostic::warning(r.part.role.span, format!("deck {} has {} parts with a right copy (`jux`): each plays a second set of voices, and a phone may drop notes", deck.name(), twinned.len()))
                        .help(format!("{MAX_TWINNED} is plenty: jux the parts that matter")),
                );
            }
        }
        if ok {
            self.one_kit(deck, parts);
        }
        ok.then_some(DeckIr { deck, period: period as usize, parts: out, tempo: self.tempo, swing: self.swing, key: self.key, ahead: self.ahead })
    }

    /// A deck has one drum kit (`setKit`, set once per part that names one, in [`DeckIr::sounds`]' order): where its parts name
    /// different ones the last is heard on all of them, so each other one is said.
    fn one_kit(&mut self, deck: Deck, parts: &[RawPart]) {
        let mut named: Vec<(&Word, &Word, &str)> = Vec::new();
        // (a right copy, `jux`, has its part's params and sends nothing of its own)
        for r in parts.iter().filter(|r| !r.part.right) {
            // `sound=kit:NAME` is the same op as `kit=NAME`, sent before it
            for param in ["sound", "kit"] {
                for pr in r.part.params.iter().filter(|p| p.name.text == param) {
                    let ParamValue::Word(w) = &pr.value else { continue };
                    // (a `sound=kit:` on a tonal part, or of a kit the engine does not have, sets none: `check_sound` said so)
                    let sets = |k: &&str| matches!(r.part.role.text.as_str(), "kick" | "snare" | "hihat" | "clap") && self.env.catalog.map_or(true, |c| c.kits().iter().any(|x| x == k));
                    let kit = if param == "kit" { Some(w.text.as_str()) } else { w.text.strip_prefix("kit:").filter(sets) };
                    if let Some(k) = kit {
                        named.push((&r.part.role, w, k.strip_prefix("synth:").unwrap_or(k)));
                    }
                }
            }
        }
        // `crash` is a crash only on the kit that has one, and so are `rim` and `shaker`
        let kit = named.last().map(|(_, _, k)| *k);
        for (word, own, else_plays) in pattern::KIT_WORDS.into_iter().filter(|(_, own, _)| kit != Some(*own)) {
            let drum = |r: &&RawPart| matches!(r.part.role.text.as_str(), "kick" | "snare" | "hihat" | "clap");
            if let Some(at) = parts.iter().filter(drum).find_map(|r| pattern::finds_word(&r.part.pattern, word)) {
                self.diags.push(
                    Diagnostic::warning(at, format!("{} has no {word} of its own: `{word}` plays its {else_plays}", kit.map_or_else(|| "the deck's own kit".to_string(), |k| format!("`{k}`"))))
                        .help(format!("`kit={own}` has one")),
                );
            }
        }
        let Some(&(_, _, heard)) = named.last() else { return };
        for (role, w, kit) in named.iter().filter(|(_, _, k)| *k != heard) {
            self.diags.push(
                Diagnostic::warning(w.span, format!("`{kit}` on `{}` is not heard: {ONE_KIT}, and deck {} plays the last one named, `{heard}`", role.text, deck.name()))
                    .help("name one kit on the deck, or put this part on the other deck"),
            );
        }
    }

    /// `inst=name` against the engine's voices: an exact one, a family word (it plays the family's
    /// generic voice: said), or an error with the nearest.
    pub(crate) fn check_voice(&mut self, w: &Word, drum: bool) -> bool {
        let name = w.text.as_str();
        if let Some(stand_in) = self.samples.get(name).cloned() {
            // the engine has no sampler for a user's file on a net yet: the part plays the stand-in
            let plays = stand_in.map_or_else(|| "the role's default voice".to_string(), |v| format!("`{v}`"));
            self.diags.push(Diagnostic::warning(w.span, format!("`{name}` is a sample the engine cannot play yet: this part plays {plays}")).help("`else VOICE` on the sample line names the stand-in"));
            return true;
        }
        let Some(cat) = self.env.catalog else { return true };
        let voices = cat.voices();
        let fam = cat.families();
        if drum {
            // a drum part's sound is its kit: `inst=` names one too, and any other voice changes nothing
            if cat.kits().iter().any(|k| k == name) {
                return true;
            }
            if voices.iter().any(|v| v == name) || name == NOT_A_VOICE || fam.iter().any(|f| name.contains(f.as_str())) {
                self.diags.push(
                    Diagnostic::warning(w.span, format!("`{name}` is not a drum kit: on a drum part `inst=` does nothing with it, and the part plays its kit"))
                        .help(format!("name a kit, `kit={}` (`btw instruments` lists them), or play the voice on a tonal part", pick(name, &cat.kits()))),
                );
                return true;
            }
        }
        if voices.iter().any(|v| v == name) {
            return true;
        }
        if name == NOT_A_VOICE {
            self.diags.push(Diagnostic::warning(w.span, format!("`{name}` is not a voice: it plays the engine's plain saw")).help("name a voice (`btw instruments` lists them), or leave `inst=` out for the part's own"));
            return true;
        }
        if let Some(f) = fam.iter().find(|f| name.contains(f.as_str())) {
            self.diags.push(
                Diagnostic::warning(w.span, format!("`{name}` has no voice of its own: it plays the generic `{f}` family voice (a plain one)"))
                    .help(format!("a voice with a sound of its own: {} (`btw instruments` lists them all)", pick(name, &voices))),
            );
            return true;
        }
        let mut all = voices.clone();
        all.extend(fam);
        let mut d = Diagnostic::error(w.span, format!("`{name}` is not an instrument the engine has")).found(format!("`{name}`"));
        let near = crate::env::suggest(name, &all, 3);
        d = d.help(if near.is_empty() { "`btw instruments` lists every voice, palette and kit".to_string() } else { format!("did you mean {}? (`btw instruments` lists them all)", near.iter().map(|n| format!("`{n}`")).collect::<Vec<_>>().join(", ")) });
        self.err(d);
        false
    }

    pub(crate) fn check_kit(&mut self, w: &Word) -> bool {
        let Some(cat) = self.env.catalog else { return true };
        let kits = cat.kits();
        let name = w.text.strip_prefix("synth:").unwrap_or(&w.text);
        if kits.iter().any(|k| k == name) {
            return true;
        }
        let mut d = Diagnostic::error(w.span, format!("`{}` is not a drum kit", w.text)).expected(&kits.iter().map(String::as_str).collect::<Vec<_>>()).found(format!("`{}`", w.text));
        if let Some(n) = crate::env::suggest(name, &kits, 1).first() {
            d = d.help(format!("did you mean `{n}`?"));
        }
        self.err(d);
        false
    }

    /// `sound=own|synth|synth:NAME|inst:NAME|kit:NAME|cat:...`: a role's sound option. One that is well formed and changes
    /// nothing on this part (a voice on a drum part, a kit or a sampled sound on a tonal one) is a warning.
    pub(crate) fn check_sound(&mut self, w: &Word, drum: bool) -> bool {
        let Some(cat) = self.env.catalog else { return true };
        let t = w.text.as_str();
        if matches!(t, "own" | "synth") {
            return true;
        }
        if let Some(name) = t.strip_prefix("synth:").or_else(|| t.strip_prefix("inst:")) {
            let said = self.diags.len();
            let ok = self.check_voice(&Word { text: name.to_string(), span: w.span }, false);
            if ok && drum {
                self.diags.truncate(said);
                self.diags.push(Diagnostic::warning(w.span, format!("`sound={t}` does nothing on a drum part: it plays its kit")).help("a drum part's sound is `kit=NAME` (`btw instruments` lists the kits)"));
            }
            return ok;
        }
        if let Some(kit) = t.strip_prefix("kit:") {
            let kits = cat.kits();
            if !drum {
                self.diags.push(Diagnostic::warning(w.span, format!("`sound={t}` does nothing on a tonal part: a kit is for kick, snare, hihat and clap")).help("a tonal part takes `inst=NAME`"));
            } else if !kits.iter().any(|k| k == kit) {
                self.diags.push(Diagnostic::warning(w.span, format!("`{kit}` is not a drum kit: the part keeps the kit it has")).help(format!("a kit the engine has: {} (`btw instruments` lists them all)", pick(kit, &kits))));
            }
            return true;
        }
        if t.starts_with("cat:") || t.starts_with("sf:") {
            let instead = if drum { "`kit=NAME`" } else { "`inst=NAME`" };
            self.diags.push(Diagnostic::warning(w.span, format!("`sound={t}` does nothing: it asks for a sampled sound, and BeatScript plays the engine's own voices")).help(format!("{instead} names one (`btw instruments` lists them all)")));
            return true;
        }
        self.err(Diagnostic::error(w.span, format!("`{t}` is not a sound option")).expected(&["own", "synth", "synth:NAME", "inst:NAME", "kit:NAME"]).found(format!("`{t}`")));
        false
    }

    /// `part` is the part written out (sugar.rs), `written` as the text has it (its canonical text, its notes).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn part(&mut self, deck: Deck, part: &Part, written: &Part, line: Span, via: &[Span], key: Key, period: usize) -> Option<PartIr> {
        let role = part.role.text.as_str();
        let drum = matches!(role, "kick" | "snare" | "hihat" | "clap");
        let mut octave = music::role_octave(role);
        let mut len = if drum { 1 } else { 2 };
        let mut vel: Option<(i32, i32)> = None;
        let mut inst = None;
        let mut sound = None;
        let mut kit = None;
        let mut route = None;
        let mut seed: Option<u32> = None;
        let mut lead = false;
        let mut expr = PartExpr::default();
        let mut seen: Vec<&str> = Vec::new();
        let mut bad = false;
        for pr in &part.params {
            let name = pr.name.text.as_str();
            if seen.contains(&name) {
                self.err(Diagnostic::error(pr.name.span, format!("`{name}` is given twice")));
                bad = true;
                continue;
            }
            seen.push(name);
            let ranged = |lo: f64, hi: f64, c: &mut Self| -> Option<(i32, i32)> {
                let (a, b) = match &pr.value {
                    ParamValue::Num(n) => (n, n),
                    ParamValue::Range(a, b) => (a, b),
                    ParamValue::Word(w) => {
                        c.err(Diagnostic::error(w.span, format!("`{name}` is a number")).found(format!("`{}`", w.text)));
                        return None;
                    }
                };
                for n in [a, b] {
                    if n.value.fract() != 0.0 || n.value < lo || n.value > hi {
                        c.err(Diagnostic::error(n.span, format!("`{name}` is a whole number {lo} to {hi}")).found(n.span.text(c.src).to_string()));
                        return None;
                    }
                }
                if a.value > b.value {
                    c.err(Diagnostic::error(a.span.to(b.span), "a range goes up: low..high"));
                    return None;
                }
                Some((a.value as i32, b.value as i32))
            };
            match name {
                "vel" => match ranged(1.0, 127.0, self) {
                    Some(r) => vel = Some(r),
                    None => bad = true,
                },
                "oct" => match ranged(-1.0, 8.0, self) {
                    Some((a, b)) if a == b => octave = a,
                    Some(_) => {
                        self.err(Diagnostic::error(pr.span, "`oct` is one octave, not a range"));
                        bad = true;
                    }
                    None => bad = true,
                },
                "len" => match ranged(1.0, 16.0, self) {
                    Some((a, b)) if a == b => len = a,
                    Some(_) => {
                        self.err(Diagnostic::error(pr.span, "`len` is one length, not a range"));
                        bad = true;
                    }
                    None => bad = true,
                },
                "seed" => match ranged(0.0, 4_294_967_295.0, self) {
                    Some((a, b)) if a == b => seed = Some(a as u32),
                    Some(_) => {
                        self.err(Diagnostic::error(pr.span, "`seed` is one number, not a range"));
                        bad = true;
                    }
                    None => bad = true,
                },
                "inst" => match &pr.value {
                    ParamValue::Word(w) => {
                        if self.check_voice(w, drum) {
                            // a sample plays its stand-in voice (or the default)
                            inst = match self.samples.get(w.text.as_str()) {
                                Some(stand_in) => stand_in.clone(),
                                None => Some(w.text.clone()),
                            };
                        } else {
                            bad = true;
                        }
                    }
                    other => {
                        let sp = match other {
                            ParamValue::Num(n) => n.span,
                            ParamValue::Range(a, b) => a.span.to(b.span),
                            ParamValue::Word(w) => w.span,
                        };
                        self.err(Diagnostic::error(sp, "`inst` is an instrument's name").help("inst=sub-bass"));
                        bad = true;
                    }
                },
                "kit" | "sound" | "route" => match &pr.value {
                    ParamValue::Word(w) => {
                        let ok = match name {
                            "kit" if !drum => {
                                self.err(Diagnostic::error(pr.name.span, "`kit` is for a drum part (kick, snare, hihat, clap)").help("a tonal part takes `inst=` or `sound=`"));
                                false
                            }
                            "kit" => self.check_kit(w),
                            "sound" => self.check_sound(w, drum),
                            _ => {
                                if w.text != "td3" {
                                    self.err(Diagnostic::error(w.span, format!("`{}` is not somewhere a part can be routed", w.text)).expected(&["td3"]).found(format!("`{}`", w.text)));
                                    false
                                } else if drum {
                                    self.err(Diagnostic::error(w.span, "the TD-3 plays notes: route a bass, melody, harmony or arp part"));
                                    false
                                } else {
                                    true
                                }
                            }
                        };
                        if ok {
                            match name {
                                "kit" => kit = Some(w.text.clone()),
                                "sound" => sound = Some(w.text.clone()),
                                _ => route = Some(w.text.clone()),
                            }
                        } else {
                            bad = true;
                        }
                    }
                    _ => {
                        self.err(Diagnostic::error(pr.span, format!("`{name}` is a name, not a number")));
                        bad = true;
                    }
                },
                "glide" | "decay" | "pitch-drop" if drum => {
                    self.err(Diagnostic::error(pr.name.span, format!("`{name}` is for a tonal part (bass, melody, harmony, arp)")).help("a drum part takes accents `x!`, ghosts `x.`, flams `x&` and ratchets `x:3`"));
                    bad = true;
                }
                "glide" | "decay" | "pitch-drop" => {
                    let (lo, hi) = match name {
                        "glide" => GLIDE_MS,
                        "decay" => DECAY_MS,
                        _ => PITCH_DROP,
                    };
                    match ranged(lo, hi, self) {
                        Some((a, b)) if a == b => match name {
                            "glide" => expr.glide_ms = Some(a as u16),
                            "decay" => expr.decay_ms = Some(a as u16),
                            _ => expr.pitch_drop = Some(a as u8),
                        },
                        Some(_) => {
                            self.err(Diagnostic::error(pr.span, format!("`{name}` is one number, not a range")));
                            bad = true;
                        }
                        None => bad = true,
                    }
                }
                "cutoff" | "res" | "env" | "accent" | "drive" | "tone" if drum => {
                    self.err(Diagnostic::error(pr.name.span, format!("`{name}` is a knob of the acid voice, for a tonal part (bass, melody, harmony, arp)")).help("a drum part takes accents `x!`, ghosts `x.`, flams `x&` and ratchets `x:3`"));
                    bad = true;
                }
                "cutoff" | "res" | "env" | "accent" | "drive" | "tone" => {
                    let (lo, hi) = if name == "cutoff" { ACID_CUTOFF } else { ACID_KNOB };
                    match ranged(lo, hi, self) {
                        Some((a, b)) if a == b => match name {
                            "cutoff" => expr.acid.cutoff_hz = a as u16,
                            "res" => expr.acid.res = Some(a as u8),
                            "env" => expr.acid.env = Some(a as u8),
                            "accent" => expr.acid.accent = Some(a as u8),
                            "tone" => expr.acid.tone = Some(a as u8),
                            _ => expr.acid.drive = Some(a as u8),
                        },
                        Some(_) => {
                            self.err(Diagnostic::error(pr.span, format!("`{name}` is one number, not a range")));
                            bad = true;
                        }
                        None => bad = true,
                    }
                }
                "bright" | "structure" | "exciter" | "mix" if drum => {
                    self.err(Diagnostic::error(pr.name.span, format!("`{name}` is a knob of the resonator voice, for a tonal part (bass, melody, harmony, arp)")).help("a drum line rings through a tuned body with the insert: deck A: resonator bell c3 0.4"));
                    bad = true;
                }
                "exciter" => match &pr.value {
                    ParamValue::Word(w) if RES_EXCITERS.contains(&w.text.as_str()) => {
                        expr.res.exciter = djengine::pflow::ResExciter::from_id(&w.text);
                    }
                    other => {
                        let sp = match other {
                            ParamValue::Num(n) => n.span,
                            ParamValue::Range(a, b) => a.span.to(b.span),
                            ParamValue::Word(w) => w.span,
                        };
                        self.err(Diagnostic::error(sp, "`exciter` is what strikes the body: `noise` or `impulse`").expected(&RES_EXCITERS).found(sp.text(self.src).to_string()));
                        bad = true;
                    }
                },
                "bright" | "structure" | "mix" => match ranged(ACID_KNOB.0, ACID_KNOB.1, self) {
                    Some((a, b)) if a == b => match name {
                        "bright" => expr.res.bright = Some(a as u8),
                        "structure" => expr.res.structure = Some(a as u8),
                        _ => expr.res.mix = Some(a as u8),
                    },
                    Some(_) => {
                        self.err(Diagnostic::error(pr.span, format!("`{name}` is one number, not a range")));
                        bad = true;
                    }
                    None => bad = true,
                },
                "gain" => match ranged(GAIN_DB.0, GAIN_DB.1, self) {
                    Some((a, b)) if a == b => expr.gain_db = Some(a as i8),
                    Some(_) => {
                        self.err(Diagnostic::error(pr.span, "`gain` is one level, not a range").help("gain=+6db"));
                        bad = true;
                    }
                    None => bad = true,
                },
                "strum" | "tilt" if drum => {
                    self.err(Diagnostic::error(pr.name.span, format!("`{name}` is for the notes of a chord, on a tonal part (bass, melody, harmony, arp)")).help("a drum part takes `late=`, and `vel=60..90` for hits that are not all alike"));
                    bad = true;
                }
                "late" => match ranged(LATE_MS.0, LATE_MS.1, self) {
                    Some((a, b)) => expr.hand.late = Some((a as i16, b as i16)),
                    None => bad = true,
                },
                "strum" => match ranged(STRUM_MS.0, STRUM_MS.1, self) {
                    Some((a, b)) => expr.hand.strum = Some((a as i16, b as i16)),
                    None => bad = true,
                },
                "tilt" => match ranged(TILT.0, TILT.1, self) {
                    Some((a, b)) if a == b => expr.hand.tilt = Some(a as i8),
                    Some(_) => {
                        self.err(Diagnostic::error(pr.span, "`tilt` is one number, not a range").help("tilt=20"));
                        bad = true;
                    }
                    None => bad = true,
                },
                "swing" => match &pr.value {
                    ParamValue::Num(n) if (0.0..=1.0).contains(&n.value) => expr.late = Some((n.value * 50.0).round() as u8),
                    ParamValue::Num(n) => {
                        self.err(Diagnostic::error(n.span, "`swing` is 0 to 1, as the program's `swing` is").found(n.span.text(self.src).to_string()).help("swing=0.2"));
                        bad = true;
                    }
                    _ => {
                        self.err(Diagnostic::error(pr.span, "`swing` is one amount, 0 to 1").help("swing=0.2"));
                        bad = true;
                    }
                },
                "voice-lead" => match crate::scale::voice_lead_param(self, pr, role) {
                    Some(on) => lead = on,
                    None => bad = true,
                },
                _ => {
                    let mut d = Diagnostic::error(pr.name.span, format!("`{name}` is not a parameter of a part")).expected(&PARAMS.map(|p| p)).found(format!("`{name}`"));
                    if let Some(n) = parse::nearest(name, PARAMS.iter().copied().chain(ACID_PARAMS).chain(RES_PARAMS).chain(HAND_PARAMS).chain(["voice-lead", GAIN_PARAM, SWING_PARAM])) {
                        d = d.help(format!("did you mean `{n}`?"));
                    }
                    self.err(d);
                    bad = true;
                }
            }
        }
        // the acid voice's knobs on a voice that is not the acid voice: it has no such filter, and plays as it would without
        if !expr.acid.is_plain() && !inst.as_deref().is_some_and(slides_by_itself) {
            if let Some(pr) = part.params.iter().find(|p| ACID_PARAMS.contains(&p.name.text.as_str())) {
                let plays = inst.as_deref().map_or_else(|| "the part's default voice".to_string(), |v| format!("`{v}`"));
                self.diags.push(
                    Diagnostic::warning(pr.name.span, format!("`{}=` is a knob of the acid voice: {plays} has none, and plays as it would without it", pr.name.text))
                        .help("`inst=acid-bass` (or `acid-square`) is the voice these knobs turn"),
                );
            }
        }
        // the resonator's knobs on a voice that is not a resonator: it has no body to turn, and plays as it would without
        if !expr.res.is_plain() && !inst.as_deref().is_some_and(is_resonator) {
            if let Some(pr) = part.params.iter().find(|p| RES_PARAMS.contains(&p.name.text.as_str())) {
                let plays = inst.as_deref().map_or_else(|| "the part's default voice".to_string(), |v| format!("`{v}`"));
                self.diags.push(
                    Diagnostic::warning(pr.name.span, format!("`{}=` is a knob of the resonator voice: {plays} has none, and plays as it would without it", pr.name.text))
                        .help("`inst=resonator-string` (or `-bell`, `-bar`, `-membrane`) is the voice these knobs turn"),
                );
            }
        }
        let canonical = print::part(written);
        // The implicit seed of a chance part is of the deck, the role and the pattern (L-05): nudging a `vel=` or swapping
        // an `inst=` does not re-roll which hits drop. A part with no chance keeps the text it always hashed (the params
        // too), so a `markov` part's notes, and the CIDs of every old program, do not move.
        // (of the part written out: sugar is the notes of its longhand, seeds and all; with no sugar it is the canonical text)
        // A generator's `shift=` (what `~ lead up 2` writes) is not in the text a part with no chance hashes: a `markov(...)`
        // with no seed of its own plays the same tune moved by degrees of the key, not another tune.
        let seed_text = if crate::chance::has_chance(&part.pattern) { print::part_pattern(part) } else { print::part(&pattern::unshifted(part)) };
        if expr.hand != Hand::default() {
            expr.hand.seed = seed.unwrap_or_else(|| fnv(&format!("{}:{role}", deck.name())));
        }
        let seed = seed.unwrap_or_else(|| fnv(&format!("{}:{}", deck.name(), seed_text)));
        let base_vel = vel.map_or(100, |(a, b)| (a + b) / 2);
        let before = self.diags.len();
        let cycle_steps = crate::meter::cycle_steps(part);
        let mut table = crate::pattern::SpanTable::default();
        let mut diags = Vec::new();
        // the part's cycles, read once as it plays (a chance as the text and the bar roll it) and, for a part with chance, once
        // more with every chance kept (`all`: what it may play, constraint.rs): same reading, so the second says nothing new
        let read = |all: bool, table: &mut crate::pattern::SpanTable, diags: &mut Vec<Diagnostic>| -> (Vec<Vec<Hit>>, bool) {
            let mut cycles: Vec<Vec<Hit>> = vec![Vec::new(); period];
            let mut snapped = false;
            let hit_root = (!drum).then(|| music::midi(key.tonic, octave));
            let mut ctx = Ctx { key, octave, vel: base_vel, seed, hit_root, src: self.src, diags, spans: table, chance: crate::chance::ChanceCtx { all, ..Default::default() }, scale: crate::scale::ScaleCtx::new(role, lead), reads: 0, over: false, chords: self.section_chords.clone(), reading: Default::default() };
            // a part with a cycle of its own (`hihat/12`) says `period * 16 / N` cycles in the net, each `N` steps long
            for c in 0..crate::meter::cycles_in_net(period, cycle_steps) {
                ctx.chance.bar = c as i64;
                ctx.chance.slot = Some((crate::rat::Rat::ZERO, crate::rat::Rat::ONE));
                let evs = pattern::eval_part(&part.pattern, c as i64, &mut ctx);
                for e in evs {
                    let pos = e.at * f64::from(cycle_steps);
                    // an `against(...)` ring's hit is played where it falls: its step, and how far into it (960ths)
                    let (rounded, offset) = if e.marks.exact {
                        let mut st = (pos + 1e-9).floor() as i64;
                        let mut off = ((pos - st as f64) * f64::from(CROSS_DIVS)).round() as i64;
                        if off >= i64::from(CROSS_DIVS) {
                            st += 1;
                            off = 0;
                        }
                        (st, off.max(0) as u16)
                    } else {
                        ((pos + 0.5 + 1e-9).floor() as i64, 0)
                    };
                    if !e.marks.exact && (pos - rounded as f64).abs() > 1e-6 {
                        snapped = true;
                    }
                    let (cyc, step) = crate::meter::place(c, rounded, cycle_steps, period);
                    let step = i64::from(step);
                    let note = hit_note(role, key, octave, e.sound);
                    if !(0..=127).contains(&note) {
                        ctx.diags.push(Diagnostic::error(part.pattern.span, format!("a note is out of the MIDI range (it came to {note})")).help("check `oct=`"));
                        continue;
                    }
                    let v = match vel {
                        Some((lo, hi)) if lo != hi => {
                            let h = fnv(&format!("{}:{}:{}:{}:{}", deck.name(), role, cyc, step, note));
                            lo + (h % (hi - lo + 1) as u32) as i32
                        }
                        Some((lo, _)) => lo,
                        None => e.vel.unwrap_or(100),
                    };
                    let v = if e.accent { v + 27 } else { v };
                    // a ghost: a fraction of the velocity it would have had
                    let v = if e.marks.ghost { (v * GHOST_PERCENT + 50) / 100 } else { v };
                    let hit = Hit { step: step as u8, note: note as u8, dur: len as u8, vel: v.clamp(1, 127) as u8, accent: e.accent, slide: e.slide, marks: Marks { offset, ..e.marks }, sid: e.sid, syl: 0 };
                    if !cycles[cyc].iter().any(|h| h.step == hit.step && h.note == hit.note && h.marks.offset == hit.marks.offset) {
                        cycles[cyc].push(hit);
                    }
                }
            }
            (cycles, snapped)
        };
        let (mut cycles, snapped) = read(false, &mut table, &mut diags);
        let mut may = MayGrid(if crate::chance::has_chance(&part.pattern) { read(true, &mut table, &mut Vec::new()).0 } else { Vec::new() });
        self.diags.extend(diags);
        let new_errors = self.diags[before..].iter().any(Diagnostic::is_error);
        if bad || new_errors {
            return None;
        }
        if snapped && cycle_steps != crate::meter::BAR_STEPS {
            self.diags.push(
                Diagnostic::warning(part.pattern.span, format!("`{}` does not divide its {cycle_steps}-step cycle into whole steps; its hits snap to the nearest one", print::seq(&written.pattern)))
                    .help(format!("a cycle of {cycle_steps} steps is cut evenly by a term count that divides {cycle_steps}")),
            );
        } else if snapped {
            self.diags.push(
                Diagnostic::warning(part.pattern.span, format!("`{}` does not divide the bar into sixteenths; its hits snap to the nearest one", print::seq(&written.pattern)))
                    .help("steps count 4, 8, 16 fit exactly; 3 or 5 or 6 per bar snap. For a roll faster than sixteenths (a trap hat), ratchet one step: `x:2`, `x:3` or `x:4` plays that many hits inside it"),
            );
        }
        // what `check` says of the Euclidean terms the ontology names (F6) and of every chance term (F7)
        self.euclid_notes(written);
        if crate::chance::has_chance(&part.pattern) {
            self.chance_notes(written, seed, period);
        }
        for c in cycles.iter_mut().chain(may.0.iter_mut()) {
            c.sort_by_key(|h| (h.step, h.note));
        }
        // `glide=` bends a slide into the next note: with no slide in the part it does nothing, which is worth a word
        if expr.glide_ms.is_some() && !cycles.iter().flatten().any(|h| h.slide) {
            if let Some(pr) = part.params.iter().find(|p| p.name.text == "glide") {
                self.diags.push(Diagnostic::warning(pr.span, "`glide=` bends a slide into the next note, and this part has no slide").help("mark the note to glide from with `^`: f1^ f2"));
            }
        }
        // `strum=` and `tilt=` are of a chord's notes: a part that never plays two at once has nothing to spread
        if (expr.hand.strum.is_some() || expr.hand.tilt.is_some()) && !cycles.iter().any(|c| c.windows(2).any(|w| w[0].step == w[1].step)) {
            if let Some(pr) = part.params.iter().find(|p| matches!(p.name.text.as_str(), "strum" | "tilt")) {
                self.diags.push(Diagnostic::warning(pr.span, format!("`{}=` is of the notes of a chord, and this part never plays two at once", pr.name.text)).help("harmony chord(am9) plays one: harmony chord(am9) strum=3..9"));
            }
        }
        // a slide runs on into the next step: the note is held through it
        for c in cycles.iter_mut().chain(may.0.iter_mut()) {
            let steps: Vec<u8> = c.iter().map(|h| h.step).collect();
            for h in c.iter_mut().filter(|h| h.slide) {
                let next = steps.iter().copied().filter(|s| *s > h.step).min().unwrap_or(16);
                h.dur = (next - h.step + 1).clamp(1, 16);
            }
        }
        // every place a hit is in the text: its token and the terms round it, then the part, the line, the calls
        let spans: Vec<Vec<Span>> = table
            .chains
            .into_iter()
            .map(|mut ch| {
                ch.push(part.span);
                ch.push(line);
                ch.extend(via.iter().copied());
                ch
            })
            .collect();
        Some(PartIr { role: role.to_string(), instrument: inst, sound, kit, route, vel_range: vel.filter(|(a, b)| a != b), spans, via: via.to_vec(), text: canonical, cycle_steps, cycles, chance: crate::chance::has_chance(&part.pattern), structural_bars: crate::meter::part_bars(part).unwrap_or(1), expr, may, twin: None, seed: crate::chance::has_chance(&part.pattern).then_some(seed) })
    }

    // ---- control

    pub(crate) fn control(&mut self, fl: &FlatLine) {
        let l = &fl.line;
        // a tempo is an event of the tempo map, not a call on the registry (F3, tempo.rs)
        if let Body::Action(Action::Tempo(spec)) = &l.body {
            self.tempo_line(fl, spec);
            return;
        }
        let target = l.target.map(|(t, _)| t);
        // a macro's length is its `over` (macros.rs): `for N bars` has nothing more to say
        if let (Body::Action(Action::Macro { head, .. }), Some((_, hsp))) = (&l.body, l.hold) {
            self.err(Diagnostic::error(hsp, "a macro's length is its `over`, so it takes no `for`").help(format!("{} ID on A over 4 bars", head.text(self.src))));
            return;
        }
        let effect = match &l.body {
            Body::Action(a) => self.action(fl.span, target, l.target.map(|(_, sp)| sp), a),
            Body::Do(d) => docall::compile_do(d, &self.env, self.src, &mut self.diags, self.seg_end),
            _ => return,
        };
        let Some(mut effect) = effect else { return };
        // X2: `vocoder ... modulator=clip:NAME` takes a declared sample's name where it takes a clip id
        self.resolve_clip_names(&mut effect);
        // `vocal create ... preset=alto` asks for a voice: a neural one that is not installed falls back (sing.rs)
        let notice = match &l.body {
            Body::Do(d) => self.vocal_voice_hook(d, &mut effect),
            _ => None,
        };
        // a value or a guard that names an input is read while the program plays (perform.rs)
        let Some(effect) = self.performed(fl, effect) else { return };
        let mut undo = Vec::new();
        let mut restore = None;
        // a move (filter_exit, echo_out ...) mutes its deck at the end: the program puts the strip back
        let moved = match &l.body {
            Body::Action(Action::Move { deck: Some(d), over, .. }) => Some((d.name(), over.and_then(|(o, _)| o.whole_bars()).unwrap_or(8))),
            Body::Do(d) if d.noun.text == "moves" && d.verb.as_ref().is_some_and(|v| v.text == "arm") => {
                let deck = d.params.iter().find(|p| p.name.text == "deck").and_then(|p| if let DoValue::Word(w) = &p.value { Some(w.text.clone()) } else { None });
                let bars = d.params.iter().find(|p| p.name.text == "bars").and_then(|p| if let DoValue::Num(n) = &p.value { Some(n.value as u32) } else { None });
                deck.map(|dk| (if dk.eq_ignore_ascii_case("b") { "B" } else { "A" }, bars.unwrap_or(8)))
            }
            _ => None,
        };
        if let Some((deck, len)) = moved {
            restore = Some(len);
            undo.push(Call::new("mixer", [("deck", deck.into()), ("mute", false.into())]));
        }
        // a macro (macros.rs): its call a beat ahead of a bar-line time (the engine starts it on the next bar line), a held one-shot
        // let go after its bars, and `every N bars from 0` two controls (its first fire has no beat before it; the rest are led)
        if let Body::Action(Action::Macro { version, id, over, .. }) = &l.body {
            let key = format!("{}{}", fl.path, print::line(l));
            let held = crate::macros::find(*version, &id.text).ok().and_then(|e| match e.length {
                crate::macros::Length::Held(n) => Some(over.and_then(|(o, _)| o.whole_bars()).unwrap_or(n)),
                _ => None,
            });
            // (the calls under a performed guard too: the release is the fire's, whatever decided it)
            let release: Vec<Call> = match (held, effect.base()) {
                (Some(_), Effect::Calls(cs)) => cs
                    .iter()
                    .map(|c| {
                        let mut p = c.params.clone();
                        if let JsonValue::Object(o) = &mut p {
                            o.set("action", JsonValue::str("release"));
                        }
                        Call { noun: c.noun.clone(), params: p }
                    })
                    .collect(),
                _ => Vec::new(),
            };
            for (k, (timing, lead)) in crate::macros::calls(fl.timing).into_iter().enumerate() {
                let hold = held.and_then(|n| Rat::int(i64::from(n)).add(crate::macros::wait_to_bar(timing, lead)).ok()).and_then(Dur::from_bars);
                let key = if k == 0 { key.clone() } else { format!("{key} (from bar {})", crate::macros::later_from(fl.timing)) };
                self.controls.push(Control { key, timing, effect: effect.clone(), span: fl.span, hold, undo: release.clone(), restore: None, via: fl.via.clone(), notice: notice.clone(), window: None, lead });
            }
            return;
        }
        // X2: an audio placement plays to the end of its `for`, or of its section; it is stopped there, and a vocoder it routed to is
        // let go; two of one name that overlap are one clip slot twice
        let mut hold = fl.hold;
        if let Body::Action(Action::Clip(c)) = &l.body {
            if hold.is_none() {
                if let (Some(end), Timing::At(b)) = (self.seg_end, fl.timing) {
                    if end > b {
                        hold = Dur::from_bars(Rat::int(i64::from(end - b)));
                    }
                }
            }
            if !self.clip_slot_free(c, fl, hold) {
                return;
            }
            if hold.is_some() {
                undo = clip_undo(&effect);
            }
            self.controls.push(Control { key: format!("{}{}", fl.path, print::line(l)), timing: fl.timing, effect, span: fl.span, hold, undo, restore, via: fl.via.clone(), notice, window: None, lead: None });
            return;
        }
        if let Some(n) = fl.hold {
            undo.extend(docall::derive_undo(&effect));
            if undo.is_empty() {
                let at = l.hold.map_or(fl.span, |(_, s)| s);
                self.err(
                    Diagnostic::error(at, format!("`for {n}` needs something that can be put back, and this has no off"))
                        .help("filter, delay, reverb, crush, mute, freeze on, trick on, move: yes. A level or an EQ has no off: ramp it back with a second line"),
                );
                return;
            }
        }
        self.controls.push(Control { key: format!("{}{}", fl.path, print::line(l)), timing: fl.timing, effect, span: fl.span, hold: fl.hold, undo, restore, via: fl.via.clone(), notice, window: None, lead: None });
    }

    /// X2: `row: clip NAME [crop=A..B] [gain=G] [fade=F] [route=vocoder[:N]]` as registry calls, in the order they fire on the
    /// line's bar: the sample's loop onto the row (`loops library_load`), its crop in source beats, its start quantised to the
    /// bar, gain and fade, the vocoder it is routed to, and `clips play`. They name the clip by its asset (`sha256:HEX`): the
    /// program never names a path or a clip id (docs/BEATSCRIPT.md, "Audio placements"; BTW-ASSETS.md).
    pub(crate) fn clip_effect(&mut self, c: &ClipCall, target: Option<Target>, on_target: Span) -> Option<Effect> {
        if target.is_some() {
            self.need_target("`row: clip`", target, on_target, "takes no deck: write it with no `deck` or `master` before it");
            return None;
        }
        let name = c.name.text.as_str();
        if let Some(a) = self.ace.get(name).cloned() {
            return self.ace_effect(c, &a);
        }
        if let Some(sp) = self.speech.get(name).cloned() {
            return self.speech_effect(c, &sp);
        }
        if let Some(p) = &c.pattern {
            if self.clip_assets.contains_key(name) {
                self.err(Diagnostic::error(p.span, format!("a step pattern places a spoken sample, and `{name}` is a file")).help(format!("row: clip {name}   (a file plays from its section's first bar; a pattern is for `sample NAME from say \"...\"`)")));
                return None;
            }
        }
        let Some(src) = self.clip_assets.get(name).cloned() else {
            let all: Vec<&str> = self.clip_assets.keys().map(String::as_str).collect();
            let mut d = Diagnostic::error(c.name.span, format!("`{name}` is no `sample` or `loop` of this program: `row: clip` plays audio the program names by its content address")).found(format!("`{name}`"));
            d = match parse::nearest(name, all.iter().copied()) {
                Some(n) => d.help(format!("did you mean `row: clip {n}`?")),
                None => d.help(format!("declare it first: sample {name} from \"sha256:...\" license restricted-private else bright-pluck")),
            };
            self.err(d);
            return None;
        };
        if !src.starts_with("sha256:") {
            self.err(Diagnostic::error(c.name.span, format!("`{name}` is not named by its content address yet: `{src}`")).help("`sample NAME from \"sha256:<hex>\"`: the hash of the file's bytes (the booth writes it when it finds the file)"));
            return None;
        }
        let (crop, gain, fade, route) = self.clip_params(c)?;
        let asset = || -> JsonValue { src.as_str().into() };
        let mut calls = vec![Call::new("loops", [("action", "library_load".into()), ("asset", asset())])];
        if let Some((a, b)) = crop {
            calls.push(Call::new("clips", [("action", "crop".into()), ("asset", asset()), ("from", JsonValue::int(a)), ("to", JsonValue::int(b))]));
        }
        calls.push(Call::new("clips", [("action", "quantize".into()), ("asset", asset()), ("beats", JsonValue::int(4))]));
        if let Some(g) = gain {
            calls.push(Call::new("clips", [("action", "gain".into()), ("asset", asset()), ("value", JsonValue::Number(g))]));
        }
        if let Some(f) = fade {
            calls.push(Call::new("clips", [("action", "fade".into()), ("asset", asset()), ("fade", f.as_str().into())]));
        }
        if let Some(n) = route {
            calls.push(Call::new("vocoder", [("action", "set".into()), ("instance", JsonValue::int(n - 1)), ("modulator", format!("clip:{src}").into()), ("on", true.into())]));
        }
        calls.push(Call::new("clips", [("action", "play".into()), ("asset", asset())]));
        Some(Effect::Calls(calls))
    }

    /// A clip's params checked (X2): `crop=A..B` whole source beats, `gain=` 0 to 4, `fade=` a fade the loop row has,
    /// `route=vocoder[:N]`; each once. None (said) when one is wrong.
    #[allow(clippy::type_complexity)]
    fn clip_params(&mut self, c: &ClipCall) -> Option<(Option<(i64, i64)>, Option<f64>, Option<String>, Option<i64>)> {
        let (mut crop, mut gain, mut fade, mut route): (Option<(i64, i64)>, Option<f64>, Option<String>, Option<i64>) = (None, None, None, None);
        let mut seen: Vec<&str> = Vec::new();
        for p in &c.params {
            let key = p.name.text.as_str();
            if seen.contains(&key) {
                self.err(Diagnostic::error(p.name.span, format!("`{key}` is said twice on this clip")));
                return None;
            }
            seen.push(key);
            match (key, &p.value) {
                ("crop", ParamValue::Range(a, b)) => {
                    let whole = |n: &Num| n.value.is_finite() && n.value >= 0.0 && n.value.fract() == 0.0 && n.value < 1e9;
                    if !whole(a) || !whole(b) || b.value <= a.value {
                        self.err(Diagnostic::error(p.span, "a crop is a range of whole source beats, the end after the start").help("crop=32..64   (source beats 32 to 64: 8 bars of a 4/4 loop)"));
                        return None;
                    }
                    crop = Some((a.value as i64, b.value as i64));
                }
                ("gain", ParamValue::Num(n)) => {
                    if !(n.value.is_finite() && (0.0..=4.0).contains(&n.value)) {
                        self.err(Diagnostic::error(p.span, "a clip's gain is 0 to 4").help("gain=0.8"));
                        return None;
                    }
                    gain = Some(n.value);
                }
                ("fade", ParamValue::Word(w)) => {
                    let ok = matches!(w.text.as_str(), "off" | "beat" | "bar") || w.text.strip_suffix("ms").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
                    if !ok {
                        self.err(Diagnostic::error(w.span, format!("`fade={}` is not a fade the loop row has", w.text)).expected(&["off", "beat", "bar", "10ms"]).found(format!("`{}`", w.text)).help("fade=bar"));
                        return None;
                    }
                    fade = Some(w.text.clone());
                }
                ("route", ParamValue::Word(w)) => {
                    let n = match w.text.as_str() {
                        "vocoder" => Some(1),
                        t => t.strip_prefix("vocoder:").and_then(|n| n.parse::<i64>().ok()).filter(|n| (1..=4).contains(n)),
                    };
                    let Some(n) = n else {
                        self.err(Diagnostic::error(w.span, format!("`route={}` is not a route a clip has", w.text)).expected(&["vocoder", "vocoder:2"]).found(format!("`{}`", w.text)).help("route=vocoder   (or vocoder:2 to 4, the other vocoders; no route is dry)"));
                        return None;
                    };
                    route = Some(n);
                }
                ("crop" | "gain" | "fade" | "route", _) => {
                    let ex = match key {
                        "crop" => "crop=32..64",
                        "gain" => "gain=0.8",
                        "fade" => "fade=bar",
                        _ => "route=vocoder",
                    };
                    self.err(Diagnostic::error(p.span, format!("`{key}` is not written like this")).help(ex));
                    return None;
                }
                _ => {
                    let mut d = Diagnostic::error(p.name.span, format!("`{key}` is not a param of a clip")).expected(&["crop", "gain", "fade", "route"]).found(format!("`{key}`"));
                    if let Some(n) = parse::nearest(key, ["crop", "gain", "fade", "route"]) {
                        d = d.help(format!("did you mean `{n}=`?"));
                    }
                    self.err(d);
                    return None;
                }
            }
        }
        Some((crop, gain, fade, route))
    }

    /// `row: clip NAME [pattern] [crop=A..B] [gain=G] [fade=F] [route=vocoder[:N]]` of a spoken sample (say.rs) as calls: the
    /// vocoder it is routed to (its modulator the speech strip, [`crate::say::MODULATOR`]) and `speech play`, which carries
    /// everything that makes the clip (text, voice, seed) and where it plays: a crop in beats of the clip at the program's
    /// tempo, gain, fade, and with a pattern the hits of each bar of its cycle (`bars`: one list a bar, each hit where it falls
    /// in the bar, 0 to 1). A host makes the clip ahead of playback and plays it on its speech strip; the clip stops (and the
    /// vocoder is let go) where the line ends, as a file's does.
    fn speech_effect(&mut self, c: &ClipCall, sp: &crate::say::Spoken) -> Option<Effect> {
        let (crop, gain, fade, route) = self.clip_params(c)?;
        let mut fields = sp.json();
        fields.insert(0, ("action", "play".into()));
        if let Some((a, b)) = crop {
            fields.push(("crop", JsonValue::Array(vec![JsonValue::int(a), JsonValue::int(b)])));
        }
        if let Some(g) = gain {
            fields.push(("gain", JsonValue::Number(g)));
        }
        if let Some(f) = fade {
            fields.push(("fade", f.as_str().into()));
        }
        if let Some(n) = route {
            fields.push(("route", JsonValue::int(n - 1)));
        }
        if let Some(p) = &c.pattern {
            let bars = self.speech_hits(p)?;
            fields.push(("bars", JsonValue::Array(bars.into_iter().map(|b| JsonValue::Array(b.into_iter().map(JsonValue::Number).collect())).collect())));
        }
        let mut calls = Vec::new();
        if let Some(n) = route {
            calls.push(Call::new("vocoder", [("action", "set".into()), ("instance", JsonValue::int(n - 1)), ("modulator", crate::say::MODULATOR.into()), ("on", true.into())]));
        }
        calls.push(Call { noun: "speech".to_string(), params: JsonValue::Object(JsonObject::from_pairs(fields)) });
        Some(Effect::Calls(calls))
    }

    /// The hits of a spoken clip's step pattern, one list a bar for each bar of its cycle (at most [`crate::say::MAX_CYCLE`]):
    /// where each `x` (or any other hit) falls in the bar, 0 to 1, read as a drum part's pattern is. A pattern with no hits
    /// is an error.
    fn speech_hits(&mut self, p: &Seq) -> Option<Vec<Vec<f64>>> {
        let period = (pattern::period(p).unwrap_or(1) as usize).clamp(1, crate::say::MAX_CYCLE);
        let key = self.key.unwrap_or(Key::C_MAJOR);
        let mut table = crate::pattern::SpanTable::default();
        let mut diags = Vec::new();
        let mut bars = Vec::new();
        {
            let mut ctx = Ctx { key, octave: 3, vel: 100, seed: fnv(&print::seq(p)), hit_root: None, src: self.src, diags: &mut diags, spans: &mut table, chance: crate::chance::ChanceCtx::default(), scale: crate::scale::ScaleCtx::new("kick", false), reads: 0, over: false, chords: None, reading: Default::default() };
            for bar in 0..period {
                ctx.chance.bar = bar as i64;
                ctx.chance.slot = Some((crate::rat::Rat::ZERO, crate::rat::Rat::ONE));
                let mut at: Vec<f64> = pattern::eval_part(p, bar as i64, &mut ctx).into_iter().map(|e| e.at).filter(|a| a.is_finite() && (0.0..1.0).contains(a)).collect();
                at.sort_by(f64::total_cmp);
                at.dedup();
                bars.push(at);
            }
        }
        let bad = diags.iter().any(Diagnostic::is_error);
        self.diags.extend(diags);
        if bad {
            return None;
        }
        if bars.iter().all(Vec::is_empty) {
            self.err(Diagnostic::error(p.span, "this pattern has no hits: the clip would never play").help("row: clip hey x ~ ~ ~ x ~ x ~"));
            return None;
        }
        Some(bars)
    }

    /// `row: clip NAME [pattern] [crop=A..B] [gain=G] [fade=F] [route=vocoder[:N]]` of a generated sample (ace.rs) as one call,
    /// `ace play`: the sample, its request (the SHA-256 the host's cache key starts from), the take, its pin, its `else`, where a
    /// new take may swap in, and where it plays (crop in beats of the clip at the program's tempo, gain, fade, the vocoder it is
    /// routed to, and with a pattern the hits of each bar). The host resolves the clip when the call fires (never waiting: a
    /// clip that is not ready plays its `else`, or nothing) and stops it where the line ends. Desktop only: anywhere else the
    /// line says so (`ace_samples`).
    fn ace_effect(&mut self, c: &ClipCall, a: &crate::ace::AceClip) -> Option<Effect> {
        let (crop, gain, fade, route) = self.clip_params(c)?;
        if !self.env.registry.is_some_and(|r| r.desktop_booth()) {
            self.err(Diagnostic::warning(c.name.span, format!("{}: `{}` plays nothing here", crate::ace::NOT_HERE, a.name)).help("generated samples are made and played by djapp on the desktop; here the line is checked and silent"));
        }
        let mut fields: Vec<(&str, JsonValue)> = vec![("action", "play".into()), ("sample", JsonValue::str(a.name.clone())), ("request", JsonValue::str(a.request.clone())), ("take", JsonValue::int(i64::from(a.take))), ("swap", JsonValue::str(a.swap))];
        if let Some(p) = &a.pin {
            fields.push(("pin", JsonValue::str(p.clone())));
        }
        if let Some(e) = &a.otherwise {
            fields.push(("else", JsonValue::str(e.clone())));
            // a file sample's content address, so the booth plays it with no lookup
            if let Some(src) = self.clip_assets.get(e).filter(|s| s.starts_with("sha256:")) {
                fields.push(("else_asset", JsonValue::str(src.clone())));
            }
        }
        if let Some((x, y)) = crop {
            fields.push(("crop", JsonValue::Array(vec![JsonValue::int(x), JsonValue::int(y)])));
        }
        if let Some(g) = gain {
            fields.push(("gain", JsonValue::Number(g)));
        }
        if let Some(f) = fade {
            fields.push(("fade", f.as_str().into()));
        }
        if let Some(n) = route {
            fields.push(("route", JsonValue::int(n - 1)));
        }
        if let Some(p) = &c.pattern {
            let bars = self.speech_hits(p)?;
            fields.push(("bars", JsonValue::Array(bars.into_iter().map(|b| JsonValue::Array(b.into_iter().map(JsonValue::Number).collect())).collect())));
        }
        Some(Effect::Calls(vec![Call { noun: "ace".to_string(), params: JsonValue::Object(JsonObject::from_pairs(fields)) }]))
    }

    /// The program's generated samples, checked (ace.rs): each name once and no other sample's, a source declared above, an
    /// `else` that is a sample of the program. A generated sample is the DJ tier's (`needs: booth`), and on any host but the
    /// desktop booth its line says it needs the booth.
    pub(crate) fn ace_samples(&mut self, p: &Program) -> Vec<crate::ace::AceClip> {
        let sections: Vec<String> = p.stmts.iter().filter_map(|s| if let StmtKind::Section(b) = &s.kind { Some(b.name.text.clone()) } else { None }).collect();
        let all: Vec<String> = p
            .stmts
            .iter()
            .filter_map(|s| match &s.kind {
                StmtKind::Sample(d) => Some(d.name.text.clone()),
                StmtKind::Say(d) => Some(d.name.text.clone()),
                StmtKind::Ace(d) => Some(d.name.text.clone()),
                _ => None,
            })
            .collect();
        let bpm = self.tempo.unwrap_or(120.0);
        let key = self.key.unwrap_or(Key::C_MAJOR);
        let booth = self.env.registry.is_some_and(|r| r.desktop_booth());
        let mut above: Vec<String> = Vec::new();
        let mut out = Vec::new();
        for st in &p.stmts {
            let d = match &st.kind {
                StmtKind::Sample(d) => {
                    above.push(d.name.text.clone());
                    continue;
                }
                StmtKind::Say(d) => {
                    above.push(d.name.text.clone());
                    continue;
                }
                StmtKind::Ace(d) => d,
                _ => continue,
            };
            self.booth = true;
            if self.ace.contains_key(&d.name.text) || self.speech.contains_key(&d.name.text) || self.clip_assets.contains_key(&d.name.text) {
                self.err(Diagnostic::error(d.name.span, format!("`{}` is a sample of this program already", d.name.text)).help("give each sample its own name"));
                continue;
            }
            if let Some(o) = &d.otherwise {
                if o.text != d.name.text && !all.iter().any(|n| *n == o.text) {
                    let mut e = Diagnostic::error(o.span, format!("`else {}`: no sample of this program is called that", o.text)).found(format!("`{}`", o.text));
                    e = match parse::nearest(&o.text, all.iter().map(String::as_str)) {
                        Some(n) => e.help(format!("did you mean `else {n}`?")),
                        None => e.help("`else` names another sample that plays while this one is not ready; with none it is silence"),
                    };
                    self.err(e);
                }
            }
            let mut diags = Vec::new();
            let cx = crate::ace::Context { bpm, key, samples_above: &above, sections: &sections };
            if let Some(a) = crate::ace::clip(d, st.span, &cx, &mut diags) {
                if !booth {
                    diags.push(Diagnostic::warning(st.span, format!("{}: here `{}` is checked, and nothing is made or played", crate::ace::NOT_HERE, a.name)).help("evaluate the program in djapp on the desktop to make its clips; web, Android and the server never call a model"));
                }
                self.ace.insert(a.name.clone(), a.clone());
                out.push(a);
            }
            above.push(d.name.text.clone());
            self.diags.extend(diags);
        }
        out
    }

    /// The program's spoken samples, checked (say.rs): each name once, and not the name of a file sample too.
    pub(crate) fn spoken_samples(&mut self, p: &Program) -> Vec<crate::say::Spoken> {
        let mut out = Vec::new();
        for st in &p.stmts {
            let StmtKind::Say(d) = &st.kind else { continue };
            if self.speech.contains_key(&d.name.text) || self.clip_assets.contains_key(&d.name.text) {
                self.err(Diagnostic::error(d.name.span, format!("`{}` is a sample of this program already", d.name.text)).help("give each sample its own name"));
                continue;
            }
            let mut diags = Vec::new();
            if let Some(sp) = crate::say::spoken(d, &mut diags) {
                self.speech.insert(sp.name.clone(), sp.clone());
                out.push(sp);
            }
            self.diags.extend(diags);
        }
        out
    }

    /// Two `row: clip` lines of one name that overlap are one clip slot twice (X2): an error at the later line. Answers whether the
    /// line goes on. The span of a line is from its first bar to the end of its `for` or its section (no end: it plays on).
    pub(crate) fn clip_slot_free(&mut self, c: &ClipCall, fl: &FlatLine, hold: Option<Dur>) -> bool {
        let start = match fl.timing {
            Timing::At(b) => f64::from(b),
            Timing::AtPos(r) => r.to_f64(),
            _ => return true,
        };
        let end = hold.map(|h| start + h.to_f64());
        let spans = self.clip_spans.entry(c.name.text.clone()).or_default();
        if let Some(&(s0, e0, first)) = spans.iter().find(|(s0, e0, _)| start < e0.unwrap_or(f64::INFINITY) && *s0 < end.unwrap_or(f64::INFINITY)) {
            let at = crate::diag::line_col(self.src, first.start).0;
            let (a, b) = (s0.max(start), match (e0, end) { (Some(x), Some(y)) => Some(x.min(y)), (Some(x), None) | (None, Some(x)) => Some(x), _ => None });
            let over = b.map_or(format!("from bar {a}"), |b| format!("bars {a} to {b}"));
            self.err(
                Diagnostic::error(fl.line.when.as_ref().map_or(c.head, |(_, s)| *s), format!("clip `{}` already plays {over} (line {at}): a sample has one slot on the row", c.name.text))
                    .help("end the first one before the second begins, or declare the sample again under another name"),
            );
            return false;
        }
        spans.push((start, end, fl.span));
        true
    }

    /// X2: a `modulator=` or `carrier=` of the form `clip:NAME`, where NAME is a `sample` or `loop` of the program, is that clip
    /// by its asset (`clip:sha256:HEX`): the registry's `clip:ID` takes a clip id the program cannot know, a name it can.
    pub(crate) fn resolve_clip_names(&self, effect: &mut Effect) {
        let Effect::Calls(calls) = effect else { return };
        for c in calls.iter_mut().filter(|c| c.noun == "vocoder") {
            let JsonValue::Object(o) = &mut c.params else { continue };
            for key in ["modulator", "carrier"] {
                let Some(name) = o.get(key).and_then(JsonValue::as_str).and_then(|v| v.strip_prefix("clip:")).map(str::to_string) else { continue };
                if let Some(src) = self.clip_assets.get(&name).filter(|s| s.starts_with("sha256:")) {
                    o.set(key, JsonValue::str(format!("clip:{src}")));
                }
            }
        }
    }

    pub(crate) fn need_target(&mut self, what: &str, target: Option<Target>, span: Span, want: &str) -> bool {
        let _ = target;
        self.err(Diagnostic::error(span, format!("{what} {want}")));
        false
    }

    pub(crate) fn action(&mut self, span: Span, target: Option<Target>, tspan: Option<Span>, a: &Action) -> Option<Effect> {
        let on_target = tspan.unwrap_or(span);
        match a {
            Action::SwapPairs { with } => {
                if target.is_some() {
                    self.need_target("`swap pairs`", target, on_target, "takes no target: write it with no `deck` or `master` before it");
                    return None;
                }
                let style = match with.as_ref().map(|w| w.text.as_str()) {
                    None => "auto",
                    Some("filter_exit") => "filter",
                    Some("echo_out") => "echo",
                    Some("loop_roll") => "roll",
                    Some(_) => {
                        let w = with.as_ref().unwrap();
                        self.err(
                            Diagnostic::error(w.span, format!("`{}` is not a move a pair swap can use", w.text))
                                .expected(&["filter_exit", "echo_out", "loop_roll"])
                                .found(format!("`{}`", w.text))
                                .help("for the other moves: `move bass_swap on B`"),
                        );
                        return None;
                    }
                };
                Some(Effect::Calls(vec![
                    Call::new("autodj", [("action", "set".into()), ("style", style.into())]),
                    Call::new("autodj", [("action", "next".into())]),
                ]))
            }
            Action::Move { kind, deck, over } => {
                if target.is_some() {
                    self.need_target("`move`", target, on_target, "takes no target: `move bass_swap on B`");
                    return None;
                }
                if !MOVES.contains(&kind.text.as_str()) {
                    let mut d = Diagnostic::error(kind.span, format!("`{}` is not a move", kind.text)).expected(&MOVES.map(|m| m)).found(format!("`{}`", kind.text));
                    if let Some(n) = parse::nearest(&kind.text, MOVES) {
                        d = d.help(format!("did you mean `{n}`?"));
                    }
                    self.err(d);
                    return None;
                }
                let Some(deck) = deck else {
                    self.err(Diagnostic::error(kind.span, format!("`move {}` needs the deck it acts on", kind.text)).help(format!("move {} on B", kind.text)));
                    return None;
                };
                let mut pairs = vec![("action", JsonValue::str("arm")), ("kind", JsonValue::str(kind.text.clone())), ("deck", JsonValue::str(deck.name()))];
                if let Some((o, osp)) = over {
                    match o.whole_bars() {
                        Some(n) => pairs.push(("bars", JsonValue::int(i64::from(n)))),
                        None => {
                            self.err(Diagnostic::error(*osp, "a move takes whole bars").found(o.canonical()).help("move bass_swap on B over 4 bars"));
                            return None;
                        }
                    }
                }
                Some(Effect::Calls(vec![Call { noun: "moves".into(), params: JsonValue::Object(JsonObject::from_pairs(pairs)) }]))
            }
            Action::LoadPair { spec, group } => {
                if target.is_some() {
                    self.need_target("`load pair`", target, on_target, "takes no target (it loads both decks)");
                    return None;
                }
                let mut pairs = vec![("action", JsonValue::str("load_pair")), ("spec", JsonValue::str(spec.text.clone()))];
                if let Some(g) = group {
                    pairs.push(("group", JsonValue::int(g.value as i64)));
                }
                Some(Effect::Calls(vec![Call { noun: "loopsets".into(), params: JsonValue::Object(JsonObject::from_pairs(pairs)) }]))
            }
            Action::Load { spec } => {
                let Some(Target::Deck(d)) = target else {
                    self.need_target("`load`", target, span, "needs a deck: `deck B: load techno:42`");
                    return None;
                };
                Some(Effect::Calls(vec![Call::new("deck", [("action", "load".into()), ("deck", d.name().into()), ("spec", spec.text.clone().into())])]))
            }
            Action::Queue { verb, arg, n } => {
                if target.is_some() {
                    self.need_target("`queue`", target, on_target, "takes no target");
                    return None;
                }
                const VERBS: [&str; 7] = ["play", "pause", "stop", "next", "loop", "jump", "add"];
                if !VERBS.contains(&verb.text.as_str()) {
                    self.err(Diagnostic::error(verb.span, format!("`{}` is not a queue verb", verb.text)).expected(&VERBS.map(|v| v)).found(format!("`{}`", verb.text)));
                    return None;
                }
                let mut pairs = vec![("action", JsonValue::str(verb.text.clone()))];
                if let Some(n) = n {
                    pairs.push(("n", JsonValue::int(n.value as i64)));
                }
                if let Some(a) = arg {
                    if verb.text == "loop" {
                        match a.text.as_str() {
                            "on" => pairs.push(("on", true.into())),
                            "off" => pairs.push(("on", false.into())),
                            _ => {
                                self.err(Diagnostic::error(a.span, "loop takes `on` or `off`").expected(&["on", "off"]).found(format!("`{}`", a.text)));
                                return None;
                            }
                        }
                    } else {
                        pairs.push(("id", JsonValue::str(a.text.clone())));
                    }
                }
                Some(Effect::Calls(vec![Call { noun: "queue".into(), params: JsonValue::Object(JsonObject::from_pairs(pairs)) }]))
            }
            Action::Transport(w) => {
                let Some(Target::Deck(d)) = target else {
                    self.need_target(&format!("`{}`", w.text), target, w.span, &format!("needs a deck: `deck A: {}`", w.text));
                    return None;
                };
                let call = match w.text.as_str() {
                    "mute" | "unmute" => Call::new("mixer", [("deck", d.name().into()), ("mute", (w.text == "mute").into())]),
                    other => Call::new("deck", [("action", other.into()), ("deck", d.name().into())]),
                };
                Some(Effect::Calls(vec![call]))
            }
            // X3: a part of the deck's net by role (not a stem's name): the registry's `deck mute_part`, which the booth's lane
            // mute and solo send (docs/BEATSCRIPT.md, "Part mute")
            Action::Clip(c) => self.clip_effect(c, target, on_target),
            Action::Stem { verb, stem } if !crate::ast::STEMS.contains(&stem.text.as_str()) => {
                let Some(Target::Deck(d)) = target else {
                    self.need_target(&format!("`{} {}`", verb.text, stem.text), target, on_target, &format!("needs a deck: `deck A: {} {}`", verb.text, stem.text));
                    return None;
                };
                let mut pairs: Vec<(&str, JsonValue)> = vec![("action", "mute_part".into()), ("deck", d.name().into()), ("role", stem.text.as_str().into())];
                match verb.text.as_str() {
                    "mute" => pairs.push(("on", true.into())),
                    "unmute" => pairs.push(("on", false.into())),
                    _ => {
                        pairs.push(("on", false.into()));
                        pairs.push(("solo", true.into()));
                    }
                }
                Some(Effect::Calls(vec![Call { noun: "deck".into(), params: JsonValue::Object(JsonObject::from_pairs(pairs)) }]))
            }
            Action::Stem { verb, stem } => {
                self.booth = true;
                let Some(Target::Deck(d)) = target else {
                    self.need_target(&format!("`{} {}`", verb.text, stem.text), target, on_target, &format!("needs a deck: `deck A: {} {}`", verb.text, stem.text));
                    return None;
                };
                // a net deck's stems are its roles (docs/dj-language.md "Stems"); `solo` mutes the other three and leaves its own
                let (stems, on): (Vec<&str>, bool) = match verb.text.as_str() {
                    "solo" => (crate::ast::STEMS.iter().copied().filter(|s| *s != stem.text).collect(), false),
                    v => (vec![stem.text.as_str()], v == "unmute"),
                };
                let calls = stems
                    .iter()
                    .flat_map(|s| stem_roles(s))
                    .map(|r| Call::new("deck", [("action", "role".into()), ("deck", d.name().into()), ("role", (*r).into()), ("on", on.into())]))
                    .collect();
                Some(Effect::Calls(calls))
            }
            Action::Loop { head, beats } => {
                self.booth = true;
                let Some(Target::Deck(d)) = target else {
                    self.need_target("`loop`", target, on_target, "needs a deck: `deck A: loop 4 beats`");
                    return None;
                };
                let call = match beats {
                    None => Call::new("deck", [("action", "loop".into()), ("deck", d.name().into()), ("op", "exit".into())]),
                    Some(n) => {
                        if !(n.value > 0.0 && n.value <= 64.0) {
                            self.err(Diagnostic::error(n.span, "a loop holds more than 0 beats and at most 64").found(n.span.text(self.src).to_string()).help("deck A: loop 4 beats   (1/2, 1, 2, 4, 8, 16 ...)"));
                            return None;
                        }
                        let _ = head;
                        Call::new("deck", [("action", "loop".into()), ("deck", d.name().into()), ("op", "beats".into()), ("beats", JsonValue::Number(n.value))])
                    }
                };
                Some(Effect::Calls(vec![call]))
            }
            Action::Jump { head, by } => {
                self.booth = true;
                let Some(Target::Deck(d)) = target else {
                    self.need_target("`jump`", target, on_target, "needs a deck: `deck A: jump -8 beats`");
                    return None;
                };
                let beats = match by {
                    crate::ast::JumpBy::Beats(n) => (n.value, n.span),
                    crate::ast::JumpBy::Bars(n) => (n.value * crate::dur::BEATS_PER_BAR as f64, n.span),
                    crate::ast::JumpBy::Cue { source, name } => {
                        let k = (source.text.clone(), name.text.clone());
                        let sp = source.span.to(name.span);
                        if !self.cues.contains_key(&k) {
                            let have: Vec<String> = self.cues.keys().map(|(s, n)| format!("{s}.{n}")).collect();
                            let mut dg = Diagnostic::error(sp, format!("`{}.{}` is no cue point of this program", source.text, name.text)).found(format!("`{}.{}`", source.text, name.text));
                            dg = match parse::nearest(&format!("{}.{}", source.text, name.text), have.iter().map(String::as_str)) {
                                Some(n) => dg.help(format!("did you mean `jump {n}`?")),
                                None => dg.help(format!("declare it first: cue {}.{} at bar 32", source.text, name.text)),
                            };
                            self.err(dg);
                            return None;
                        }
                        // where a cue is in the deck's music needs the sample's beat grid, which waits for its determinism proof
                        // (taste call 5: `grid=beatgrid@N`); the jump is said, and refused, until then
                        self.err(
                            Diagnostic::error(sp, format!("a jump to a cue point needs `{}`'s beat grid, and the beat grid is not in the language yet", source.text))
                                .help(format!("jump by beats or bars meanwhile: `deck {}: jump 16 bars`   (the grid, `grid=beatgrid@N` on the sample line, is the next step: docs/dj-language.md)", d.name())),
                        );
                        let _ = head;
                        return None;
                    }
                };
                if beats.0 == 0.0 || beats.0.abs() > 4096.0 {
                    self.err(Diagnostic::error(beats.1, "a jump goes somewhere: back (negative) or on, at most 1024 bars").found(beats.1.text(self.src).to_string()).help("deck A: jump -8 beats   deck A: jump 16 bars"));
                    return None;
                }
                Some(Effect::Calls(vec![Call::new("deck", [("action", "jump".into()), ("deck", d.name().into()), ("beats", JsonValue::Number(beats.0))])]))
            }
            Action::Change { name, mode, from, to, over } => self.change(span, target, tspan, name, mode.as_ref(), from.as_ref(), to.as_ref(), over.as_ref()),
            Action::Shaped { name, mode, motion } => self.shaped(span, target, tspan, name, mode.as_ref(), motion),
            // (a tempo line is read in `control`, before it gets here)
            Action::Tempo(_) => None,
            // (a shift is no call: it turns the deck's nets, and is checked where they are made, `shifts`)
            Action::Shift { .. } => None,
            Action::Macro { version, head, id, deck, over } => {
                if target.is_some() {
                    self.need_target("`macro`", target, on_target, &format!("takes no target: it names its deck itself, `{} {} on A`", head.text(self.src), id.text));
                    return None;
                }
                self.macro_call(*version, *head, id, *deck, over.as_ref())
            }
        }
    }

    /// `macro ID on DECK over N bars` (macros.rs): checked against its version's table, lowered to the registry's `effects fire`.
    fn macro_call(&mut self, version: u32, head: Span, id: &Word, deck: Option<Deck>, over: Option<&(Dur, Span)>) -> Option<Effect> {
        use crate::macros::{self, Length, Miss};
        let written = head.text(self.src).to_string();
        let e = match macros::find(version, &id.text) {
            Ok(e) => e,
            Err(Miss::NoVersion) => {
                let have = macros::version_names();
                self.err(
                    Diagnostic::error(head, format!("this BeatScript has {}, not `{written}`", have.join(", ")))
                        .help(format!("macro {} ...   (a bare `macro` is macro@1, and a version always means the same catalogue)", id.text)),
                );
                return None;
            }
            Err(Miss::NotIn { near, later }) => {
                let mut d = Diagnostic::error(id.span, format!("`{}` is not in the macro catalogue of {}", id.text, if version == macros::BARE { "macro@1 (a bare `macro`)".to_string() } else { format!("macro@{version}") }))
                    .found(format!("`{}`", id.text));
                d = match (later, near) {
                    (Some(v), _) => d.help(format!("`{}` is in macro@{v}: `{} {} ...`", id.text, macros::head_text(v), id.text)),
                    (None, Some(n)) => d.help(format!("did you mean `{n}`?")),
                    (None, None) => d.help("the `macros` list has every id: riser, tape_stop, breakdown, cathedral, ping-pong, feel-build ..."),
                };
                self.err(d);
                return None;
            }
        };
        let Some(deck) = deck else {
            self.err(Diagnostic::error(id.span, format!("`{written} {}` needs the deck it fires on", id.text)).help(format!("{written} {} on A", id.text)));
            return None;
        };
        let bars = match over {
            Some((_, osp)) if e.length == Length::Own => {
                self.err(Diagnostic::error(*osp, format!("`{}` is a one-shot: it runs its own length, so it takes no `over`", e.id)).help(format!("{written} {} on {}", e.id, deck.name())));
                return None;
            }
            Some((o, osp)) => {
                let n = o.whole_bars();
                match n {
                    Some(n) if (1..=macros::MAX_BARS).contains(&n) => Some(n),
                    // (a whole number of bars, out of range: none, or more than a count holds, is not a fraction)
                    _ if n.is_some() || o.as_bars().is_int() => {
                        let near = if n == Some(0) { "1 bar".to_string() } else { format!("{} bars", macros::MAX_BARS) };
                        self.err(
                            Diagnostic::error(*osp, format!("a macro runs 1 to {} bars, not {}", macros::MAX_BARS, o.canonical()))
                                .found(o.canonical())
                                .help(format!("{written} {} on {} over {near}", e.id, deck.name())),
                        );
                        return None;
                    }
                    _ => {
                        self.err(Diagnostic::error(*osp, "a macro takes whole bars").found(o.canonical()).help(format!("{written} {} on {} over 4 bars", e.id, deck.name())));
                        return None;
                    }
                }
            }
            None => e.length.default_bars(),
        };
        let mut pairs = vec![("action", JsonValue::str("fire")), ("target", JsonValue::str(deck.name())), ("id", JsonValue::str(e.id))];
        // a held one-shot is fired with no length and let go after it (`control`); an own-length one has none
        if let (Length::Bars(_) | Length::Sweep(_), Some(n)) = (e.length, bars) {
            pairs.push(("bars", JsonValue::int(i64::from(n))));
        }
        Some(Effect::Calls(vec![Call { noun: "effects".into(), params: JsonValue::Object(JsonObject::from_pairs(pairs)) }]))
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn change(&mut self, span: Span, target: Option<Target>, tspan: Option<Span>, name: &Word, mode: Option<&Word>, from: Option<&Num>, to: Option<&Num>, over: Option<&(Dur, Span)>) -> Option<Effect> {
        let n = name.text.as_str();
        let on_target = tspan.unwrap_or(name.span);
        let ins_target = |t: Target| match t {
            Target::Deck(d) => d.name().to_string(),
            Target::Master => "Master".to_string(),
        };
        // ramps: `a -> b over N bars`
        match (to, over) {
            (Some(t), None) => {
                self.err(Diagnostic::error(t.span, "a ramp needs a length: `... -> b over 8 bars`"));
                return None;
            }
            (None, Some((_, osp))) => {
                self.err(Diagnostic::error(*osp, "`over` has nothing to move: write `a -> b over N bars`"));
                return None;
            }
            _ => {}
        }
        let unit = |c: &mut Self, v: &Num, what: &str| -> Option<f64> {
            // (a performed value is held to its range when it is read: perform.rs checks what it can be)
            if (0.0..=1.0).contains(&v.value) || crate::perform::is_live(v) {
                Some(v.value)
            } else {
                c.err(Diagnostic::error(v.span, format!("{what} is 0 to 1 (or 0% to 100%)")).found(v.span.text(c.src).to_string()));
                None
            }
        };
        let bars = over.map(|(d, _)| *d);
        // the master bus's colour: only the master has it; `off`, `dark`, `bright` and `flat` are values of their own
        if matches!(n, "tape" | "tilt" | "noise") {
            if !matches!(target, Some(Target::Master)) {
                self.err(
                    Diagnostic::error(if tspan.is_some() { on_target } else { name.span }, format!("`{n}` is the master bus's colour: `{}`", master_example(n)))
                        .help("the bus's colour is `master: tape`, `master: tilt` and `master: noise`; a deck's own saturation is `deck A: drive`"),
                );
                return None;
            }
            if let Some(m) = mode {
                let value = match (n, m.text.as_str()) {
                    ("tilt", "dark") => MASTER_TILT_DARK,
                    ("tilt", "bright") => -MASTER_TILT_DARK,
                    ("tilt", "flat") | (_, "off") => 0.0,
                    (_, other) => {
                        let ok = if n == "tilt" { "a number from -1 to 1, `dark`, `bright` or `flat`" } else { "a number from 0 to 1 or `off`" };
                        self.err(Diagnostic::error(m.span, format!("`{n} {other}`: {ok}")).help(master_example(n)));
                        return None;
                    }
                };
                return Some(Effect::Calls(vec![Call::new("mixer", [(master_key(n), JsonValue::Number(value))])]));
            }
        }
        // the auto master: a switch, or the genre it works to
        if n == "auto" {
            if !matches!(target, Some(Target::Master)) {
                self.err(
                    Diagnostic::error(if tspan.is_some() { on_target } else { name.span }, format!("`auto` is the auto master: `{}`", master_example(n)))
                        .help("it is on when a program sets no master of its own; `master: auto off` turns it off"),
                );
                return None;
            }
            let m = mode?;
            if m.text != "off" && AutoProfile::named(&m.text).is_none() {
                let genres: Vec<&str> = GENRES.iter().map(|g| g.name).collect();
                let near = crate::parse::nearest(&m.text, genres.iter().copied().chain(["on", "off"]));
                self.err(Diagnostic::error(m.span, format!("`auto {}`: `on`, `off` or a genre", m.text)).help(match near {
                    Some(g) => format!("did you mean `master: auto {g}`?"),
                    None => format!("the genres: {}", genres.join(", ")),
                }));
                return None;
            }
            return Some(Effect::Calls(vec![Call::new("mixer", [(master_key(n), JsonValue::str(m.text.as_str()))])]));
        }
        // the master bus's stages: only the master has them; `on` / `off` are a value of their own
        if matches!(n, "comp" | "loudness" | "limit") {
            if !matches!(target, Some(Target::Master)) {
                self.err(
                    Diagnostic::error(if tspan.is_some() { on_target } else { name.span }, format!("`{n}` is the master bus's: `{}`", master_example(n)))
                        .help("the master bus is `master: trim`, `master: comp`, `master: loudness` and `master: limit`"),
                );
                return None;
            }
            if let Some(m) = mode {
                let value = match (n, m.text.as_str()) {
                    ("comp", "on") => JsonValue::Number(MASTER_COMP_ON),
                    ("comp", "off") => JsonValue::Number(0.0),
                    (_, "off") => JsonValue::str("off"),
                    (_, "on") => {
                        let d = if n == "loudness" { "-14lufs" } else { "-1dbtp" };
                        self.err(Diagnostic::error(m.span, format!("`{n} on`: say the {} it goes to", if n == "loudness" { "target" } else { "ceiling" })).help(format!("master: {n} {d}")));
                        return None;
                    }
                    (_, other) => {
                        self.err(Diagnostic::error(m.span, format!("`{n} {other}`: a number, `on` or `off`")));
                        return None;
                    }
                };
                return Some(Effect::Calls(vec![Call::new("mixer", [(master_key(n), value)])]));
            }
            if n != "comp" && (to.is_some() || over.is_some()) {
                self.err(
                    Diagnostic::error(to.map_or(span, |t| t.span), format!("the master's `{n}` is set, not moved: write one value"))
                        .help(format!("{}   (a section's own line sets it for that section)", master_example(n))),
                );
                return None;
            }
        }
        // (call params base, value field, the values in the call's own unit, calls before)
        let plan: Option<(String, JsonValue, &str, f64, Option<f64>, Vec<Call>)> = match n {
            "filter" => {
                let Some(t) = target else {
                    self.err(Diagnostic::error(name.span, "`filter` needs a target").help("master: filter lp 2k   or   deck A: filter hp 400"));
                    return None;
                };
                let tg = ins_target(t);
                let on = |on: bool| Call::new("inserts", [("action", "on".into()), ("target", tg.clone().into()), ("effect", "filter".into()), ("on", on.into())]);
                let m = mode?;
                match m.text.as_str() {
                    "off" => return Some(Effect::Calls(vec![on(false)])),
                    "open" => {
                        return Some(Effect::Calls(vec![
                            on(true),
                            Call::new("inserts", [("action", "set".into()), ("target", tg.clone().into()), ("param", "filter.sweep".into()), ("value", JsonValue::Number(0.5))]),
                        ]))
                    }
                    "lp" | "hp" => {
                        let hp = m.text == "hp";
                        let hz = |c: &mut Self, v: &Num| -> Option<f64> {
                            let (lo, hi) = if hp { (20.0, 8000.0) } else { (60.0, 20000.0) };
                            if (v.value < lo || v.value > hi) && !crate::perform::is_live(v) {
                                c.err(
                                    Diagnostic::error(v.span, format!("a {} cutoff is {lo} Hz to {hi} Hz", if hp { "high-pass" } else { "low-pass" }))
                                        .found(v.span.text(c.src).to_string())
                                        .help("hertz: 400, 2k, 12k"),
                                );
                                return None;
                            }
                            Some(sweep_knob(v.value, hp))
                        };
                        let a = hz(self, from?)?;
                        let b = match to {
                            Some(t) => Some(hz(self, t)?),
                            None => None,
                        };
                        let base = JsonValue::Object(JsonObject::from_pairs([("action", "set".into()), ("target", tg.clone().into()), ("param", "filter.sweep".into())]));
                        Some(("inserts".to_string(), base, "value", a, b, vec![on(true)]))
                    }
                    other => {
                        self.err(Diagnostic::error(m.span, format!("`filter {other}`: not a filter mode")).expected(&["lp", "hp", "off", "open"]).found(format!("`{other}`")));
                        return None;
                    }
                }
            }
            "delay" | "reverb" | "crush" => {
                let Some(t) = target else {
                    self.err(Diagnostic::error(name.span, format!("`{n}` needs a target")).help(format!("master: {n} 0.3")));
                    return None;
                };
                let tg = ins_target(t);
                let a = unit(self, from?, &format!("{n}"))?;
                let b = match to {
                    Some(t) => Some(unit(self, t, n)?),
                    None => None,
                };
                let on = Call::new("inserts", [("action", "on".into()), ("target", tg.clone().into()), ("effect", n.into()), ("on", true.into())]);
                let base = JsonValue::Object(JsonObject::from_pairs([("action", "set".into()), ("target", tg.into()), ("param", format!("{n}.mix").into())]));
                Some(("inserts".to_string(), base, "value", a, b, vec![on]))
            }
            "resonance" => {
                // the filter's resonance: it needs the filter on, and sits at the knob's own 0..1
                let Some(t) = target else {
                    self.err(Diagnostic::error(name.span, "`resonance` needs a target").help("master: resonance 0.7   or   deck A: resonance 0.4"));
                    return None;
                };
                let tg = ins_target(t);
                let a = unit(self, from?, "resonance")?;
                let b = match to {
                    Some(t) => Some(unit(self, t, "resonance")?),
                    None => None,
                };
                let on = Call::new("inserts", [("action", "on".into()), ("target", tg.clone().into()), ("effect", "filter".into()), ("on", true.into())]);
                let base = JsonValue::Object(JsonObject::from_pairs([("action", "set".into()), ("target", tg.into()), ("param", "filter.res".into())]));
                Some(("inserts".to_string(), base, "value", a, b, vec![on]))
            }
            "resonator" => {
                // the resonator insert (djrust `fx::insert`'s resonator, through the `inserts` live op): a tuned body the strip's
                // audio rings. `resonator bell` picks the body, `resonator c3 0.4` tunes it and sets how much (a value, a ramp or an
                // lfo), `resonator decay 0.6` and `resonator bright 0.7` its ring, `resonator off` lets it ring out
                let Some(t) = target else {
                    self.err(Diagnostic::error(name.span, "`resonator` needs a target").help("deck A: resonator bell   then   deck A: resonator c3 0.4"));
                    return None;
                };
                let tg = ins_target(t);
                let on = |on: bool| Call::new("inserts", [("action", "on".into()), ("target", tg.clone().into()), ("effect", "resonator".into()), ("on", on.into())]);
                let set = |param: &str, v: f64| Call::new("inserts", [("action", "set".into()), ("target", tg.clone().into()), ("param", param.into()), ("value", JsonValue::Number(v))]);
                let m = mode?;
                let mt = m.text.as_str();
                if mt == "off" {
                    return Some(Effect::Calls(vec![on(false)]));
                }
                if let Some(i) = crate::parse::RESONATOR_MODELS.iter().position(|b| *b == mt) {
                    // the knob's place for body `i` of the four (djrust `resonator_model_knob`)
                    return Some(Effect::Calls(vec![set("resonator.model", i as f64 / (crate::parse::RESONATOR_MODELS.len() - 1) as f64)]));
                }
                let (param, before) = if crate::parse::RESONATOR_KNOBS.contains(&mt) {
                    (format!("resonator.{mt}"), vec![])
                } else {
                    match crate::music::parse_note(mt) {
                        Some((pc, Some(oct))) => {
                            let midi = crate::music::midi(pc, oct);
                            if !(24..=96).contains(&midi) {
                                self.err(Diagnostic::error(m.span, format!("the resonator is tuned from c1 to c7, and `{mt}` is outside them")).help("deck A: resonator c3 0.4"));
                                return None;
                            }
                            // the pitch knob: MIDI 24 to 96 (djrust `resonator_pitch_knob`)
                            ("resonator.mix".to_string(), vec![on(true), set("resonator.pitch", f64::from(midi - 24) / 72.0)])
                        }
                        Some((_, None)) => {
                            self.err(Diagnostic::error(m.span, format!("`{mt}` needs its octave: the resonator rings one pitch")).help(format!("deck A: resonator {mt}3 0.4")));
                            return None;
                        }
                        None => {
                            self.err(
                                Diagnostic::error(m.span, format!("`resonator {mt}`: not a body, a note, a knob or `off`"))
                                    .expected(&["string", "bell", "bar", "membrane", "a note like c3", "decay", "bright", "off"])
                                    .found(format!("`{mt}`")),
                            );
                            return None;
                        }
                    }
                };
                let a = unit(self, from?, "the resonator")?;
                let b = match to {
                    Some(t) => Some(unit(self, t, "the resonator")?),
                    None => None,
                };
                let base = JsonValue::Object(JsonObject::from_pairs([("action", "set".into()), ("target", tg.into()), ("param", param.into())]));
                Some(("inserts".to_string(), base, "value", a, b, before))
            }
            "drive" => {
                // the FX unit's drive (djrust `fx::unit`, the master chain's distortion) on a deck's chain; `master:` is both decks',
                // as the `fx` noun says when it is given no deck. 0 is off: the unit at neutral changes no sample.
                let Some(t) = target else {
                    self.err(Diagnostic::error(name.span, "`drive` needs a target").help("master: drive 0.6   or   deck A: drive 0.4"));
                    return None;
                };
                let held = |c: &mut Self, v: &Num| -> Option<f64> {
                    if (0.0..=1.0).contains(&v.value) || crate::perform::is_live(v) {
                        return Some(v.value);
                    }
                    let near = if v.value < 0.0 { "0, which is off" } else { "1, the most" };
                    c.err(Diagnostic::error(v.span, "drive is 0 to 1 (or 0% to 100%)").found(v.span.text(c.src).to_string()).help(format!("the nearest is {near}")));
                    None
                };
                let a = held(self, from?)?;
                let b = match to {
                    Some(t) => Some(held(self, t)?),
                    None => None,
                };
                let mut base = JsonObject::from_pairs([("action", "set".into())]);
                if let Target::Deck(d) = t {
                    base.set("deck", d.name().into());
                }
                base.set("param", "drive".into());
                Some(("fx".to_string(), JsonValue::Object(base), "value", a, b, vec![]))
            }
            "level" => {
                let a = unit(self, from?, "level")?;
                let b = match to {
                    Some(t) => Some(unit(self, t, "level")?),
                    None => None,
                };
                match target {
                    Some(Target::Master) => Some(("mixer".to_string(), JsonValue::Object(JsonObject::new()), "master", a, b, vec![])),
                    Some(Target::Deck(d)) => Some(("mixer".to_string(), JsonValue::Object(JsonObject::from_pairs([("deck", d.name().into())])), "volume", a, b, vec![])),
                    None => {
                        self.err(Diagnostic::error(name.span, "`level` needs a target").help("master: level 0.8   or   deck A: level 0.7"));
                        return None;
                    }
                }
            }
            // `deck A: trim -3db`: the strip's trim, a clean gain before its fader, in dB. The engine's trim knob is 0 to 1 with
            // 0.5 at unity and gives `2^((knob - 0.5) * 2)`, so it reaches an octave of gain either way (about 6 dB); the knob is
            // linear in dB, so a ramp of it is a ramp in dB
            // `master: trim +2db`: the master bus's trim (djrust `fx::master_bus`), -12 dB to +12 dB, sent in dB: the bus glides
            // to each value it is sent, so a ramp (a value each pass) moves in dB without a step
            "trim" if matches!(target, Some(Target::Master)) => {
                let db = |c: &mut Self, v: &Num| -> Option<f64> {
                    if crate::perform::is_live(v) {
                        c.err(Diagnostic::error(v.span, "a trim is a number of dB, written in the program").found(v.span.text(c.src).to_string()).help("master: trim +2db"));
                        return None;
                    }
                    if !(-MASTER_TRIM_DB..=MASTER_TRIM_DB).contains(&v.value) {
                        let near = if v.value < 0.0 { -12 } else { 12 };
                        c.err(Diagnostic::error(v.span, "the master's trim is -12 dB to +12 dB").found(v.span.text(c.src).to_string()).help(format!("the nearest is {near}db")));
                        return None;
                    }
                    Some(v.value)
                };
                let a = db(self, from?)?;
                let b = match to {
                    Some(t) => Some(db(self, t)?),
                    None => None,
                };
                Some(("mixer".to_string(), JsonValue::Object(JsonObject::new()), "master_trim", a, b, vec![]))
            }
            "comp" => {
                let a = unit(self, from?, "comp")?;
                let b = match to {
                    Some(t) => Some(unit(self, t, "comp")?),
                    None => None,
                };
                Some(("mixer".to_string(), JsonValue::Object(JsonObject::new()), "master_comp", a, b, vec![]))
            }
            "tape" | "noise" => {
                let a = unit(self, from?, n)?;
                let b = match to {
                    Some(t) => Some(unit(self, t, n)?),
                    None => None,
                };
                Some(("mixer".to_string(), JsonValue::Object(JsonObject::new()), master_key(n), a, b, vec![]))
            }
            "tilt" => {
                let tilt = |c: &mut Self, v: &Num| -> Option<f64> {
                    if (-1.0..=1.0).contains(&v.value) || crate::perform::is_live(v) {
                        Some(v.value)
                    } else {
                        c.err(Diagnostic::error(v.span, "a tilt is -1 (dark) to 1 (bright), 0 flat").found(v.span.text(c.src).to_string()).help("master: tilt -0.4   master: tilt dark"));
                        None
                    }
                };
                let a = tilt(self, from?)?;
                let b = match to {
                    Some(t) => Some(tilt(self, t)?),
                    None => None,
                };
                Some(("mixer".to_string(), JsonValue::Object(JsonObject::new()), "master_tone", a, b, vec![]))
            }
            "loudness" | "limit" => {
                let v = from?;
                let (lo, hi, what, u) = if n == "loudness" { (-30.0, -6.0, "a loudness target", "lufs") } else { (-12.0, 0.0, "a ceiling", "dbtp") };
                if crate::perform::is_live(v) {
                    self.err(Diagnostic::error(v.span, format!("{what} is a number written in the program")).help(master_example(n)));
                    return None;
                }
                if !(lo..=hi).contains(&v.value) {
                    self.err(Diagnostic::error(v.span, format!("{what} is {lo}{u} to {hi}{u}")).found(v.span.text(self.src).to_string()).help(master_example(n)));
                    return None;
                }
                Some(("mixer".to_string(), JsonValue::Object(JsonObject::new()), master_key(n), v.value, None, vec![]))
            }
            "trim" => {
                let Some(Target::Deck(d)) = target else {
                    self.err(
                        Diagnostic::error(if tspan.is_some() { on_target } else { name.span }, "`trim` is a deck strip's or the master's: `deck A: trim -3db`, `master: trim +2db`")
                            .help("the master's fader is `master: level`; a deck's own gain is `deck A: trim -3db`"),
                    );
                    return None;
                };
                let db = |c: &mut Self, v: &Num| -> Option<f64> {
                    if crate::perform::is_live(v) {
                        c.err(Diagnostic::error(v.span, "a trim is a number of dB, written in the program").found(v.span.text(c.src).to_string()).help("deck A: trim -3db"));
                        return None;
                    }
                    if !(-TRIM_DB..=TRIM_DB).contains(&v.value) {
                        let near = if v.value < 0.0 { -6 } else { 6 };
                        c.err(Diagnostic::error(v.span, "a trim is -6 dB to +6 dB").found(v.span.text(c.src).to_string()).help(format!("the nearest is {near}db")));
                        return None;
                    }
                    Some(trim_knob(v.value))
                };
                let a = db(self, from?)?;
                let b = match to {
                    Some(t) => Some(db(self, t)?),
                    None => None,
                };
                Some(("mixer".to_string(), JsonValue::Object(JsonObject::from_pairs([("deck", d.name().into())])), "gain", a, b, vec![]))
            }
            // `master: low +3db`: the master bus's EQ (djrust `fx::master_eq`), the listener's EQ's bands, in dB. The bus glides to
            // each value it is sent, so a ramp or an lfo moves without a step
            "low" | "mid" | "high" if matches!(target, Some(Target::Master)) => {
                let db = |c: &mut Self, v: &Num| -> Option<f64> {
                    if crate::perform::is_live(v) {
                        c.err(Diagnostic::error(v.span, format!("the master's `{n}` is a number of dB, written in the program")).found(v.span.text(c.src).to_string()).help(master_example(n)));
                        return None;
                    }
                    if !(-MASTER_EQ_DB..=MASTER_EQ_DB).contains(&v.value) {
                        let near = if v.value < 0.0 { -MASTER_EQ_DB } else { MASTER_EQ_DB };
                        c.err(Diagnostic::error(v.span, format!("the master's `{n}` is -{MASTER_EQ_DB} dB to +{MASTER_EQ_DB} dB")).found(v.span.text(c.src).to_string()).help(format!("the nearest is {near}db")));
                        return None;
                    }
                    Some(v.value)
                };
                let a = db(self, from?)?;
                let b = match to {
                    Some(t) => Some(db(self, t)?),
                    None => None,
                };
                Some(("mixer".to_string(), JsonValue::Object(JsonObject::new()), master_key(n), a, b, vec![]))
            }
            "low" | "mid" | "high" => {
                let Some(Target::Deck(d)) = target else {
                    self.err(Diagnostic::error(if tspan.is_some() { on_target } else { name.span }, format!("`{n}` is a deck's or the master's EQ: `deck A: {n} 0.5`, `{}`", master_example(n))));
                    return None;
                };
                let a = unit(self, from?, n)?;
                let b = match to {
                    Some(t) => Some(unit(self, t, n)?),
                    None => None,
                };
                Some(("mixer".to_string(), JsonValue::Object(JsonObject::from_pairs([("deck", d.name().into())])), n, a, b, vec![]))
            }
            "crossfader" => {
                if target.is_some() {
                    self.err(Diagnostic::error(on_target, "`crossfader` takes no target"));
                    return None;
                }
                let a = unit(self, from?, "crossfader")?;
                let b = match to {
                    Some(t) => Some(unit(self, t, "crossfader")?),
                    None => None,
                };
                Some(("mixer".to_string(), JsonValue::Object(JsonObject::new()), "crossfader", a, b, vec![]))
            }
            _ => {
                self.err(Diagnostic::error(span, format!("`{n}` is not a parameter")));
                return None;
            }
        };
        let (noun, base, field, a, b, prelude) = plan?;
        match (b, bars) {
            (Some(b), Some(bars)) if !bars.is_zero() => Some(Effect::Ramp(Ramp { prelude, noun, base, field: field.to_string(), from: a, to: b, bars, shape: crate::shape::Shape::Linear })),
            (Some(_), Some(_)) => {
                self.err(Diagnostic::error(over.map_or(span, |o| o.1), "a ramp takes some time").help("over 1 bars, over 2 beats"));
                None
            }
            _ => {
                let mut calls = prelude;
                let mut o = base.as_object().cloned().unwrap_or_default();
                o.set(field, JsonValue::Number(a));
                calls.push(Call { noun, params: JsonValue::Object(o) });
                Some(Effect::Calls(calls))
            }
        }
    }
}

/// The master bus's trim range, dB either way (djrust `fx::master_bus::TRIM_MAX_DB`).
pub const MASTER_TRIM_DB: f64 = 12.0;
/// `master: comp on`: the amount a bare switch gives (djrust `fx::master_bus::COMP_ON`).
pub const MASTER_COMP_ON: f64 = 0.5;
/// `master: tilt dark` (`bright` is its opposite; djrust `fx::bus_color::TONE_DARK`). The language's word is `tilt`
/// (the acid voice's `tone=` is another knob); the `mixer` key stays `master_tone`, djrust's bus op `tone`.
pub const MASTER_TILT_DARK: f64 = -0.5;

/// The `mixer` params of the master's tone, which leave the auto master on ([`Compiled::auto_master`]).
pub const MASTER_TONE_KEYS: [&str; 4] = ["master_tone", "master_low", "master_mid", "master_high"];
/// The range of `master: low`, `mid` and `high`, dB either way: the listener's EQ's (djrust `fx::listener_eq::MAX_DB`).
pub const MASTER_EQ_DB: f64 = djengine::fx::listener_eq::MAX_DB;

/// Who masters a program ([`Compiled::auto_master`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AutoMaster {
    /// The auto master, working to this word: `on` (the broad targets) or a genre. `written`: the program has the line;
    /// else it sets no master of its own, and this is the default.
    On { word: String, written: bool },
    /// `master: auto off`.
    Off,
    /// The program sets the master bus itself (`trim`, `comp`, `loudness`, `limit`, `tape` or `noise`), so its master is left as
    /// written. Tone alone (`tilt`, `low`, `mid`, `high`) is not one.
    Own,
}

impl AutoMaster {
    /// The word the engine's `auto` key takes.
    pub fn word(&self) -> &str {
        match self {
            AutoMaster::On { word, .. } => word,
            _ => "off",
        }
    }
}

impl Compiled {
    /// Who masters the program: **the one place it is decided**, for every player and renderer. Its own `master: auto` line
    /// (outside any section), else its own master bus lines, else the auto master. `master: level`, `filter`, `reverb`, `drive`
    /// and the like are the performance, not a master; a line of tone ([`MASTER_TONE_KEYS`]) is a taste, not one either: the auto
    /// master stays, and the tone is heard on top of it (the bus has it after everything the auto master measures).
    pub fn auto_master(&self) -> AutoMaster {
        fn mixer<'a>(e: &'a Effect, f: &mut dyn FnMut(&'a str)) {
            let mut call = |c: &'a Call| {
                if c.noun == "mixer" {
                    c.params.as_object().into_iter().flat_map(|o| o.keys()).for_each(|k| f(k));
                }
            };
            match e {
                Effect::Calls(cs) => cs.iter().for_each(call),
                Effect::Ramp(r) => {
                    r.prelude.iter().for_each(&mut call);
                    if r.noun == "mixer" {
                        f(&r.field);
                    }
                }
                Effect::Lfo(l) => {
                    l.prelude.iter().for_each(&mut call);
                    if l.noun == "mixer" {
                        f(&l.field);
                    }
                }
                Effect::Duck(_) | Effect::Mix(_) | Effect::Performed(_) => {}
            }
        }
        let mut own = false;
        for ctl in &self.controls {
            if let (Effect::Calls(cs), Timing::Now, None) = (&ctl.effect, &ctl.timing, ctl.hold) {
                if let Some(w) = cs.iter().find_map(|c| c.params.get("master_auto")).and_then(JsonValue::as_str) {
                    return if w == "off" { AutoMaster::Off } else { AutoMaster::On { word: w.into(), written: true } };
                }
            }
            let effect = match &ctl.effect {
                Effect::Performed(p) => p.at_half(),
                _ => None,
            };
            mixer(effect.as_ref().unwrap_or(&ctl.effect), &mut |k| own |= k.starts_with("master_") && k != "master_auto" && !MASTER_TONE_KEYS.contains(&k));
        }
        if own {
            AutoMaster::Own
        } else {
            AutoMaster::On { word: "on".into(), written: false }
        }
    }

    /// The call every player makes as the program starts, before its own lines: the bus's auto master as [`Compiled::auto_master`]
    /// says, its level rider starting over (a new track).
    pub fn auto_master_call(&self) -> Call {
        Call::new("mixer", [("master_auto", JsonValue::str(self.auto_master().word())), ("master_auto_restart", JsonValue::Bool(true))])
    }
}

/// The `mixer` param a master bus line sets.
fn master_key(n: &str) -> &'static str {
    match n {
        "trim" => "master_trim",
        "comp" => "master_comp",
        "loudness" => "master_loudness",
        "tape" => "master_tape",
        "tilt" => "master_tone",
        "noise" => "master_noise",
        "low" => "master_low",
        "mid" => "master_mid",
        "high" => "master_high",
        "auto" => "master_auto",
        _ => "master_limit",
    }
}

fn master_example(n: &str) -> &'static str {
    match n {
        "trim" => "master: trim +2db",
        "comp" => "master: comp 0.5",
        "tape" => "master: tape 0.3",
        "tilt" => "master: tilt dark",
        "noise" => "master: noise 0.2",
        "low" => "master: low +3db",
        "mid" => "master: mid -2db",
        "high" => "master: high +1.5db",
        "auto" => "master: auto techno",
        "loudness" => "master: loudness -14lufs",
        _ => "master: limit -1dbtp",
    }
}

/// The most a `deck A: shift N` moves a deck, in sixteenth steps, either way: less than a bar.
pub const MAX_SHIFT: i32 = 15;

/// A deck's nets turned `n` sixteenth steps later (`n` < 0: earlier), carried across the bar lines: each part's cycles are one ring of
/// `bars * 16` steps, and every hit moves `n` steps round it (docs/BEATSCRIPT.md "Deck shift"). A hit pushed past the cycle's last
/// step comes round to its first, which is what a loop of it played just before; so the section's first bar opens with the tail
/// of its cycle, as a loop that had been running would. Every part of the deck moves (its twin and what it may play too), its notes
/// as they are. `n` = 0 is the deck as it was.
pub fn shift_deck(ir: &mut DeckIr, n: i32) {
    if n == 0 {
        return;
    }
    fn part(p: &mut PartIr, n: i32) {
        for grid in p.grids_mut() {
            *grid = shift_grid(grid, n);
        }
        if let Some(t) = p.twin.as_mut() {
            part(t, n);
        }
    }
    for p in &mut ir.parts {
        part(p, n);
    }
}

/// One part's bars of hits as a ring, turned `n` steps: a hit's bar and step are where its step, `n` on, falls. Hits on one step keep
/// their order.
pub fn shift_grid(grid: &[Vec<Hit>], n: i32) -> Vec<Vec<Hit>> {
    let ring = grid.len() as i64 * 16;
    if ring == 0 || n == 0 {
        return grid.to_vec();
    }
    let mut out: Vec<Vec<Hit>> = vec![Vec::new(); grid.len()];
    for (bar, hits) in grid.iter().enumerate() {
        for h in hits {
            let at = (bar as i64 * 16 + i64::from(h.step) + i64::from(n)).rem_euclid(ring);
            out[(at / 16) as usize].push(Hit { step: (at % 16) as u8, ..*h });
        }
    }
    for bar in &mut out {
        bar.sort_by_key(|h| h.step);
    }
    out
}

fn lcm(a: u64, b: u64) -> u64 {
    fn gcd(a: u64, b: u64) -> u64 {
        if b == 0 {
            a
        } else {
            gcd(b, a % b)
        }
    }
    a / gcd(a, b) * b
}

/// The Master / deck filter's knob (0..1) for a cutoff: the inverse of `fx::insert::sweep_corners`
/// (below 0.5 low-pass 20 kHz .. 60 Hz, above 0.5 high-pass 20 Hz .. 8 kHz, a dead zone at 0.5).
pub fn sweep_knob(hz: f64, hp: bool) -> f64 {
    const DEAD: f64 = 0.02;
    let v = if hp {
        let t = (hz / 20.0).ln() / (8000.0_f64 / 20.0).ln();
        0.5 + DEAD + t.clamp(0.0, 1.0) * (0.5 - DEAD)
    } else {
        let t = (hz / 20_000.0).ln() / (60.0_f64 / 20_000.0).ln();
        0.5 - DEAD - t.clamp(0.0, 1.0) * (0.5 - DEAD)
    };
    (v * 1e6).round() / 1e6
}

/// The filter's knob (0..1) for a place `v` (0..1) along the cutoff's own range, on its log curve: 0 is the lowest cutoff the line may
/// say (60 Hz low-pass, 20 Hz high-pass), 1 the highest (20 kHz, 8 kHz), so up is always a higher cutoff. What `filter lp knob(1)` is:
/// an input written alone covers the range.
pub fn sweep_span(v: f64, hp: bool) -> f64 {
    let (lo, hi): (f64, f64) = if hp { (20.0, 8000.0) } else { (60.0, 20_000.0) };
    sweep_knob(lo * (hi / lo).powf(v.clamp(0.0, 1.0)), hp)
}

#[allow(dead_code)]
const _ROLES: [&str; 8] = ROLES;

/// Voices worth trying in place of a family word's generic voice, by what the name is after.
const FAMILY_HINTS: [(&str, &[&str]); 8] = [
    ("reese", &["wobble-lead", "detuned-saw", "big-saw", "hoover"]),
    ("acid", &["acid-bass", "acid-square", "pwm-lead", "sync-lead"]),
    ("bass", &["bass", "808-bass", "wobble-lead", "detuned-saw"]),
    ("sub", &["808-bass", "bass", "wobble-lead"]),
    ("pad", &["warm-pad", "dark-pad", "am-pad", "glass-pad"]),
    ("pluck", &["pluck", "bright-pluck", "edm-pluck", "muted-pluck"]),
    ("piano", &["piano", "electric-piano", "clavinet"]),
    ("organ", &["organ", "rave-organ"]),
];

fn pick(name: &str, voices: &[String]) -> String {
    let mut list = crate::env::suggest(name, voices, 3);
    if list.is_empty() {
        for (fam, hints) in FAMILY_HINTS {
            if name.contains(fam) {
                list = hints.iter().filter(|h| voices.iter().any(|v| v == *h)).map(|h| h.to_string()).collect();
                break;
            }
        }
    }
    if list.is_empty() {
        list = voices.iter().take(4).cloned().collect();
    }
    list.iter().map(|n| format!("`{n}`")).collect::<Vec<_>>().join(", ")
}

/// The most a trim moves a deck, in dB either way: the engine's trim knob is `2^((knob - 0.5) * 2)`, an octave of gain at
/// either end, which is 6.02 dB.
pub const TRIM_DB: f64 = 6.0;

/// The engine's trim knob (0 to 1, 0.5 = unity) for a gain in dB: `2^((knob - 0.5) * 2) = 10^(db / 20)`.
pub fn trim_knob(db: f64) -> f64 {
    let k = 0.5 + db / 40.0 * std::f64::consts::LOG2_10;
    // (rounded so the call's text is short and the same on every machine)
    (k * 1e6).round() / 1e6
}
