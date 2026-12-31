//! A row of chords and what is played over it.
//!
//! * `comp(changes, rhythm)`: one rhythm over a row of chords. `changes` is a pattern whose steps are chords (`<am9 ~ d13 ~>`, symbols
//!   or numerals): a rest goes on with the chord before it. `rhythm` is a pattern of its own length: `x` plays the chord that
//!   sounds there the way the part's role plays a chord (`harmony` its notes together, `bass` and `melody` its bass note, `arp` the
//!   next note of it), and a number plays that tone of it, 1 the root, 3 its third, 5 its fifth, 9 its ninth (`deg(5,)` an octave down).
//!   * `push=N`: a hit up to N sixteenths before a change plays the new chord already, an anticipation.
//!   * `voices=N`: `x` plays N notes of the chord: its root goes first (a bass has it), then its fifth, then the middle ones; and with
//!     `voice-lead` they stay round the C at the top of the part's octave with no two a semitone apart, as a hand on a neck does.
//!   * `low=e1`: the lowest note. Every root, and every tone a number asks for, is the first one from there up (without it a root is the
//!     first from the C of the part's octave, and the tones go up from it).
//!   * `land=root`: a hit that a chord comes in on plays its root, whatever number it is.
//! * `fit(tune, changes)`: the tune, each note that lasts moved to the nearest one its chord can hold ([`holds`]) and the short ones
//!   left as written, so one tune goes over many changes. A short one moves only where it is no note of the chord's scale ([`passes`]).
//! * `rich(changes, n)`: the row with every chord as plain or as rich as `n` says, 0 to 1 ([`LADDERS`]): `cmaj7` is `cmaj9` from 0.4.
//! * `pick(n, a, b, ...)`: the pattern numbered `n`, from 0; under 0 the first, past the end the last. With a `knob` for `n` it is how a
//!   knob turns one pattern, or one chord of a row, into another.
//!
//! The names are words of the language only before a `(`, as `jam` is.

use crate::ast::{Arg, Call, Marks, Seq, Word};
use crate::diag::{Diagnostic, Span};
use crate::music::{self, Chord};
use crate::pattern::{self, Ctx, Ev, Sound, NO_SPAN};
use crate::scale::{self, RoleKind};

/// The furthest a `push=` reaches, sixteenths.
pub const MAX_PUSH: i64 = 8;
/// The most notes `voices=` asks for.
pub const MAX_VOICES: i64 = 6;
/// A note of a tune at least this long (sixteenths) must fit its chord; a shorter one passes.
pub const LASTS: f64 = 3.0;

const COMP: &str = "comp(<am9 ~ d13 ~>, [x ~ ~ x ~ x ~ ~]) or comp(changes, rhythm, push=1, voices=3): a row of chords, a rhythm";
const FIT: &str = "fit(tune, <am9 ~ d13 ~>): a tune, the chords it goes over";
const RICH: &str = "rich(<cmaj7 am7 dm7 g7>, 0.5): a row of chords, how rich from 0 to 1";
const PICK: &str = "pick(breeze * 3, [x ~ ~ ~], [x ~ x ~], [x x x x]): a number from 0, and the patterns it chooses from";

/// What a pattern's words are while it is read.
#[derive(Clone, Default)]
pub enum Reading {
    /// Steps, as everywhere.
    #[default]
    Steps,
    /// The chords of a row: each event is an index into these ([`code`]).
    Chords(Vec<Sounding>),
    /// Hits and tones of a chord: each number is that tone ([`code`]).
    Tones,
}

/// A chord of a row, as `octave` has it.
#[derive(Clone, Debug, PartialEq)]
pub struct Sounding {
    chord: Chord,
    /// The tone a written inversion puts in the bass, an index into the chord's notes.
    bass: Option<usize>,
}

/// While a row or a rhythm is read its events carry a number `n` and the semitones a `transpose` or an `octave` moved them, in one
/// note; [`decode`] takes them apart.
const WIDE: i32 = 4096;
pub(crate) fn code(n: usize) -> i32 {
    n as i32 * WIDE + WIDE / 2
}
fn decode(v: i32) -> (usize, i32) {
    (v.div_euclid(WIDE).max(0) as usize, v.rem_euclid(WIDE) - WIDE / 2)
}

fn ev(at: f64, note: i32) -> Ev {
    Ev { at, sound: Sound::Note(note), vel: None, accent: false, slide: false, marks: Marks::default(), sid: NO_SPAN }
}

/// A word of a row of chords, or an error (None: the row is not being read).
pub(crate) fn chord_word(w: &Word, ctx: &mut Ctx) -> Option<Vec<Ev>> {
    match ctx.reading {
        Reading::Steps => return None,
        Reading::Tones => {
            ctx.err(Diagnostic::error(w.span, format!("`{}` is not a step of a comp()'s rhythm", w.text)).expected(&["`x`", "`~`", "a tone of the chord: 1, 3, 5, 7, 9 ..."]).found(format!("`{}`", w.text)).help(COMP));
            return Some(Vec::new());
        }
        Reading::Chords(_) => {}
    }
    let s = match Chord::parse(&w.text) {
        Some(chord) => Sounding { chord, bass: None },
        None => {
            let (notes, bass) = pattern::chord_word_notes(ctx, w)?;
            Sounding { chord: Chord { root: notes[0].rem_euclid(12) as u8, intervals: notes.iter().map(|n| n - notes[0]).collect() }, bass }
        }
    };
    let Reading::Chords(row) = &mut ctx.reading else { return None };
    let i = row.iter().position(|x| *x == s).unwrap_or_else(|| {
        row.push(s);
        row.len() - 1
    });
    Some(vec![ev(0.0, code(i))])
}

/// A number or an `x` where they mean something else than a step of the key: the tones of a rhythm. None: read it as ever.
pub(crate) fn tone(n: u32, semis: i32, span: Span, ctx: &mut Ctx) -> Option<Vec<Ev>> {
    match ctx.reading {
        Reading::Steps => None,
        Reading::Tones => Some(vec![ev(0.0, code(n as usize) + semis)]),
        Reading::Chords(_) => {
            not_a_chord(span, ctx);
            Some(Vec::new())
        }
    }
}

/// An `x` in a row of chords.
pub(crate) fn hit(span: Span, ctx: &mut Ctx) -> bool {
    let bad = matches!(ctx.reading, Reading::Chords(_));
    if bad {
        not_a_chord(span, ctx);
    }
    bad
}

fn not_a_chord(span: Span, ctx: &mut Ctx) {
    let found = span.text(ctx.src).to_string();
    ctx.err(Diagnostic::error(span, "a row of chords is chords and rests").expected(&["a chord like am9, d13 or cmaj9", "a Roman numeral like V7", "`~` (the chord before goes on)"]).found(found));
}

/// The calls that make notes of their own, which neither a row of chords nor a rhythm has.
pub(crate) fn makes_notes(c: &Call, ctx: &mut Ctx) -> bool {
    let bad = !matches!(ctx.reading, Reading::Steps) && matches!(c.name.text.as_str(), "markov" | "arp" | "chord" | "jam" | "comp" | "fit" | "vary");
    if bad {
        let what = if matches!(ctx.reading, Reading::Tones) { "a comp()'s rhythm is hits and tones of the chord" } else { "a row of chords is chords and rests" };
        ctx.err(Diagnostic::error(c.name.span, format!("`{}()` makes notes: {what}", c.name.text)).help(COMP));
    }
    bad
}

/// The chords from bar `from` up to bar `to` (counted from the pattern's first), each with the bar it starts at, the one that is
/// sounding at `from` first.
fn row(changes: &Arg, from: i64, to: i64, ctx: &mut Ctx) -> Vec<(f64, Sounding, i32)> {
    let seq = pattern::pattern_arg(changes);
    let outer = std::mem::replace(&mut ctx.reading, Reading::Chords(Vec::new()));
    let bar = |b: i64, ctx: &mut Ctx| {
        let mut evs = pattern::eval_seq(&seq, b, ctx);
        evs.sort_by(|a, b| a.at.total_cmp(&b.at));
        evs
    };
    let mut out: Vec<(f64, i32)> = Vec::new();
    for b in from..to {
        for e in bar(b, ctx) {
            if let Sound::Note(v) = e.sound {
                out.push((b as f64 + e.at, v));
            }
        }
    }
    if out.first().is_none_or(|f| f.0 > from as f64 + 1e-9) && !ctx.over {
        let back = pattern::period(&seq).unwrap_or(1).min(64) as i64;
        if let Some(v) = (1..=back).find_map(|k| bar(from - k, ctx).last().map(|e| e.sound)) {
            if let Sound::Note(v) = v {
                out.insert(0, (from as f64, v));
            }
        }
    }
    let Reading::Chords(chords) = std::mem::replace(&mut ctx.reading, outer) else { return Vec::new() };
    if out.is_empty() && !ctx.over && !ctx.diags.iter().any(Diagnostic::is_error) {
        ctx.err(Diagnostic::error(changes.span(), "there is no chord here").help(COMP));
    }
    out.into_iter()
        .filter_map(|(at, v)| {
            let (i, semis) = decode(v);
            chords.get(i).map(|s| (at, s.clone(), semis))
        })
        .collect()
}

/// The one of the row that sounds at `t`.
fn at_time(row: &[(f64, Sounding, i32)], t: f64) -> Option<&(f64, Sounding, i32)> {
    row.iter().rev().find(|c| c.0 <= t + 1e-9).or(row.first())
}

/// The `n` tones of a chord that say most what it is: its root goes first (a bass has it), then a plain fifth, then the ones under the
/// top one, so that a third, a seventh and the colour are left.
pub fn voicing(intervals: &[i32], n: usize) -> Vec<i32> {
    let mut v = intervals.to_vec();
    for drop in [0, 7] {
        if v.len() > n.max(1) {
            v.retain(|i| *i != drop);
        }
    }
    while v.len() > n.max(1) {
        let k = if v.len() > 3 { v.len() - 2 } else { v.len() - 1 };
        v.remove(k);
    }
    v
}

/// `base` (rising) where a hand would take it next: any inversion, in the octave that moves the fingers least from `prev`, not far from
/// `middle` (its notes from ten semitones under it to twelve over, the part of a neck a hand comps on), and with no two notes a semitone
/// apart when it can be helped. Without those ends a long row that always falls takes the hand down with it.
fn place(prev: Option<&[i32]>, base: &[i32], middle: i32) -> Vec<i32> {
    let mut best: Option<(i64, Vec<i32>)> = None;
    for inv in 0..base.len() {
        let shape = scale::invert(base, inv);
        let rub = shape.windows(2).filter(|w| w[1] - w[0] == 1).count() as i64;
        for oct in -3..=3 {
            let cand: Vec<i32> = shape.iter().map(|n| n + 12 * oct).collect();
            if cand.iter().any(|n| !(0..=127).contains(n)) {
                continue;
            }
            let mean = cand.iter().sum::<i32>() as i64 * 100 / cand.len() as i64;
            let off: i64 = cand.iter().map(|n| i64::from((middle - 10 - n).max(n - middle - 12).max(0))).sum();
            let cost = 1_000_000 * rub + 10_000 * off + prev.map_or(0, |p| 100 * scale::motion(p, &cand)) + (mean - i64::from(middle) * 100).abs() * 4 / 10;
            if best.as_ref().is_none_or(|(c, _)| cost < *c) {
                best = Some((cost, cand));
            }
        }
    }
    best.map_or_else(|| base.to_vec(), |(_, v)| v)
}

fn named<'a>(c: &'a Call, known: &[&str], usage: &str, ctx: &mut Ctx) -> Option<Vec<(&'a str, &'a Arg)>> {
    let mut out = Vec::new();
    for a in &c.args {
        if let Arg::Named(w, v) = a {
            if !known.contains(&w.text.as_str()) {
                ctx.err(Diagnostic::error(w.span, format!("`{}=` is not a setting of {}()", w.text, c.name.text)).help(usage.to_string()));
                return None;
            }
            out.push((w.text.as_str(), &**v));
        }
    }
    Some(out)
}

fn positional(c: &Call) -> Vec<&Arg> {
    c.args.iter().filter(|a| !matches!(a, Arg::Named(..))).collect()
}

fn no_pitch(c: &Call, ctx: &mut Ctx) -> bool {
    let drum = ctx.hit_root.is_none();
    if drum {
        ctx.err(Diagnostic::error(c.span, format!("{}() plays the notes of chords, and a drum part has none", c.name.text)).help("put it on a tonal part: deck B: harmony comp(<am9 ~ d13 ~>, [x ~ ~ x ~ x ~ ~])"));
    }
    drum
}

pub(crate) fn eval_comp(c: &Call, cycle: i64, ctx: &mut Ctx) -> Vec<Ev> {
    let pos = positional(c);
    if !pattern::arity(c, ctx, COMP, 2, 2, pos.len()) || no_pitch(c, ctx) {
        return Vec::new();
    }
    let Some(set) = named(c, &["push", "voices", "low", "land"], COMP, ctx) else { return Vec::new() };
    let (mut push, mut voices, mut low, mut floor, mut land) = (0, None, music::midi(0, ctx.octave), false, false);
    for (name, v) in set {
        let ok = match name {
            "push" => pattern::int_arg(ctx, v, "push= (sixteenths)", 0, MAX_PUSH).map(|n| push = n),
            "voices" => pattern::int_arg(ctx, v, "voices= (notes of the chord)", 1, MAX_VOICES).map(|n| voices = Some(n as usize)),
            "land" => match v {
                Arg::Word(w) if w.text == "root" => {
                    land = true;
                    Some(())
                }
                _ => {
                    ctx.err(Diagnostic::error(v.span(), "land= is `root`").expected(&["root"]).found(v.span().text(ctx.src).to_string()).help("comp(changes, [1 ~ 5 ~], land=root): the root wherever a chord comes in"));
                    None
                }
            },
            _ => match v {
                Arg::Word(w) => music::parse_note(&w.text).and_then(|(pc, oct)| {
                    oct.map(|o| {
                        low = music::midi(pc, o);
                        floor = true;
                    })
                }),
                _ => None,
            }
            .or_else(|| {
                ctx.err(Diagnostic::error(v.span(), "low= is a note with its octave").found(v.span().text(ctx.src).to_string()).help("comp(changes, [1 ~ 5 ~], low=e1): every root from e1 up"));
                None
            }),
        };
        if ok.is_none() {
            return Vec::new();
        }
    }
    // the rhythm: a hit that a transform moved is the root moved
    let outer = std::mem::replace(&mut ctx.reading, Reading::Tones);
    let root = ctx.hit_root.replace(code(1));
    let mut hits = pattern::eval_seq(&pattern::pattern_arg(pos[1]), cycle, ctx);
    ctx.hit_root = root;
    ctx.reading = outer;
    hits.sort_by(|a, b| a.at.total_cmp(&b.at));
    let ahead = push as f64 / 16.0;
    let row = row(pos[0], cycle, cycle + 2, ctx);
    let mut out = Vec::new();
    let mut held: Option<(f64, Vec<i32>)> = None;
    let mut nth = 0;
    for h in hits {
        let Some((since, s, semis)) = at_time(&row, cycle as f64 + h.at + ahead) else { continue };
        // the root the first one from `low` up, whatever a transpose did to it; an octave moved is an octave
        let root = low + (i32::from(s.chord.root) + semis - low).rem_euclid(12) + 12 * (semis.div_euclid(12));
        if let Sound::Note(v) = h.sound {
            let (n, by) = decode(v);
            if n == 0 {
                continue;
            }
            // (a chord comes in on a hit when it starts there, or when the hit is an anticipation of it)
            let n = if land && *since >= cycle as f64 + h.at - 1e-9 { 1 } else { n };
            let tone = root + s.chord.tone(n as u32);
            let tone = if floor { low + (tone - low).rem_euclid(12) + 12 * semis.div_euclid(12) } else { tone };
            out.push(Ev { sound: Sound::Note(tone + by), ..h });
            continue;
        }
        if ctx.scale.role == RoleKind::Single {
            out.push(Ev { sound: Sound::Note(root + s.bass.map_or(0, |b| s.chord.intervals[b])), ..h });
            continue;
        }
        if held.as_ref().is_none_or(|(t, _)| t != since) {
            let tones: Vec<i32> = voices.map_or_else(|| s.chord.intervals.clone(), |n| voicing(&s.chord.intervals, n));
            let base: Vec<i32> = tones.iter().map(|i| root + i).collect();
            let prev = ctx.scale.prev.take();
            let v = match (ctx.scale.lead, voices) {
                (true, Some(_)) => place(prev.as_deref(), &base, music::midi(0, ctx.octave) + 12),
                (true, None) => scale::voice_lead(prev.as_deref(), &base, s.bass),
                (false, Some(_)) => base,
                (false, None) => scale::invert(&base, s.bass.unwrap_or(0)),
            };
            if ctx.scale.lead {
                ctx.scale.prev = Some(v.clone());
            }
            held = Some((*since, v));
        }
        let Some((_, notes)) = &held else { continue };
        if ctx.scale.role == RoleKind::Arp {
            out.push(Ev { sound: Sound::Note(notes[nth % notes.len()]), ..h });
            nth += 1;
        } else {
            out.extend(notes.iter().map(|n| Ev { sound: Sound::Note(*n), ..h }));
        }
    }
    out
}

/// May a chord hold the pitch `k` semitones over its root for long? Its own tones, and the ninth, eleventh, fifth and thirteenth its kind
/// takes, but nothing a semitone over one of its tones.
pub fn holds(chord: &Chord, k: i32) -> bool {
    let k = k.rem_euclid(12);
    let tones: Vec<i32> = chord.intervals.iter().map(|i| i.rem_euclid(12)).collect();
    let has = |t: i32| tones.contains(&t);
    // (over the root itself a flat ninth is the chord's own colour)
    if tones.iter().any(|t| (*t != 0 || !has(k)) && (k - t).rem_euclid(12) == 1) {
        return false;
    }
    let dark = has(6) && has(3);
    let altered = dark || has(1) || has(8);
    has(k)
        || match k {
            2 => !altered,
            5 => !has(4) && !(dark && !has(10)) && !has(1) && !has(8),
            7 => !dark && !has(8),
            9 => has(4) && !altered,
            _ => false,
        }
}

/// May a short note on the chord be the pitch `k` semitones over its root? What it holds, and the rest of the scale its kind is played with.
pub fn passes(chord: &Chord, k: i32) -> bool {
    let k = k.rem_euclid(12);
    let has = |t: i32| chord.intervals.iter().any(|i| i.rem_euclid(12) == t);
    let scale: &[i32] = if has(1) || has(8) {
        &[0, 1, 4, 7, 8, 10]
    } else if has(3) && has(6) && !has(10) {
        &[0, 2, 3, 5, 6, 8, 9, 11]
    } else if has(3) && has(6) {
        &[0, 3, 5, 6, 8, 10]
    } else if has(3) && (has(11) || has(9)) {
        &[0, 2, 3, 5, 7, 9, 11]
    } else if has(3) {
        &[0, 2, 3, 5, 7, 9, 10]
    } else if has(5) && !has(4) {
        &[0, 2, 5, 7, 9, 10]
    } else if has(10) {
        &[0, 2, 4, 7, 9, 10]
    } else {
        &[0, 2, 4, 7, 9, 11]
    };
    scale.contains(&k) || has(k)
}

/// Where a chord goes as `rich` turns it up: the quality it is written with, and what it is from each amount on. A quality that is not
/// here stays what it is.
pub const LADDERS: [(&str, &[(f64, &str)]); 9] = [
    ("", &[(0.0, "6"), (0.22, "maj7"), (0.5, "maj9"), (0.84, "maj9#11")]),
    ("6", &[(0.0, "6"), (0.5, "69")]),
    ("maj7", &[(0.0, "maj7"), (0.4, "maj9"), (0.84, "maj9#11")]),
    ("m", &[(0.0, "m6"), (0.22, "m7"), (0.5, "m9"), (0.84, "mmaj9")]),
    ("m6", &[(0.0, "m6"), (0.5, "m69")]),
    ("m7", &[(0.0, "m7"), (0.3, "m9"), (0.74, "m11")]),
    ("7", &[(0.0, "7"), (0.24, "9"), (0.46, "13")]),
    ("7b9", &[(0.0, "7"), (0.3, "7b9"), (0.64, "7b13")]),
    ("7sus4", &[(0.0, "7sus4"), (0.3, "9sus4")]),
];

/// `rich(changes, n)`, read where a row of chords is.
pub(crate) fn eval_rich(c: &Call, cycle: i64, ctx: &mut Ctx) -> Vec<Ev> {
    let pos = positional(c);
    if !pattern::arity(c, ctx, RICH, 2, 2, pos.len()) || named(c, &[], RICH, ctx).is_none() {
        return Vec::new();
    }
    if !matches!(ctx.reading, Reading::Chords(_)) {
        ctx.err(Diagnostic::error(c.name.span, "rich() is a row of chords, and here a step or a note goes").help("comp(rich(<cmaj7 g7>, 0.5), [x ~ ~ x]) or fit(tune, rich(<cmaj7 g7>, 0.5))"));
        return Vec::new();
    }
    let Some(amount) = pattern::num_arg(ctx, pos[1], "how rich, 0 to 1") else { return Vec::new() };
    if !(0.0..=1.0).contains(&amount) {
        ctx.err(Diagnostic::error(pos[1].span(), "how rich is 0 to 1").found(pos[1].span().text(ctx.src).to_string()).help(RICH));
        return Vec::new();
    }
    let mut evs = pattern::eval_seq(&pattern::pattern_arg(pos[0]), cycle, ctx);
    let of = |q: &str| Chord::parse(&format!("c{q}")).map(|c| c.intervals).unwrap_or_default();
    let Reading::Chords(row) = &mut ctx.reading else { return evs };
    for e in &mut evs {
        let Sound::Note(v) = e.sound else { continue };
        let (i, semis) = decode(v);
        let Some(s) = row.get(i) else { continue };
        let Some((_, steps)) = LADDERS.iter().find(|(q, _)| of(q) == s.chord.intervals) else { continue };
        let Some((_, to)) = steps.iter().rev().find(|(from, _)| amount >= *from) else { continue };
        let richer = Sounding { chord: Chord { root: s.chord.root, intervals: of(to) }, bass: s.bass };
        let j = row.iter().position(|x| *x == richer).unwrap_or_else(|| {
            row.push(richer);
            row.len() - 1
        });
        e.sound = Sound::Note(code(j) + semis);
    }
    evs
}

pub(crate) fn eval_fit(c: &Call, cycle: i64, ctx: &mut Ctx) -> Vec<Ev> {
    let pos = positional(c);
    if !pattern::arity(c, ctx, FIT, 2, 2, pos.len()) || no_pitch(c, ctx) || named(c, &[], FIT, ctx).is_none() {
        return Vec::new();
    }
    let root = ctx.hit_root.unwrap_or(60);
    let note = |e: &Ev| match e.sound {
        Sound::Note(n) => n,
        Sound::Hit => root,
    };
    let tune = pattern::pattern_arg(pos[0]);
    let mut evs = pattern::eval_seq(&tune, cycle, ctx);
    evs.sort_by(|a, b| a.at.total_cmp(&b.at));
    if evs.is_empty() {
        return evs;
    }
    let after = pattern::eval_seq(&tune, cycle + 1, ctx).iter().map(|e| e.at).fold(1.0, f64::min);
    let row = row(pos[1], cycle, cycle + 3, ctx);
    let mut was: Option<(i32, i32)> = None;
    let ends: Vec<f64> = (0..evs.len()).map(|i| evs[i + 1..].iter().find(|x| x.at > evs[i].at + 1e-9).map_or(1.0 + after, |x| x.at)).collect();
    for (e, end) in evs.iter_mut().zip(ends) {
        let want = note(e);
        let mut got = want;
        let cost = |p: i32| {
            let turn = was.map_or(0, |(w, g)| {
                let (a, b) = ((want - w).signum(), (p - g).signum());
                if a == b { 0 } else if a == 0 || b == 0 { 16 } else { 50 }
            });
            12 * (p - want).abs() + turn + i32::from(p > want)
        };
        let near = |ok: &dyn Fn(i32) -> bool| (want - 4..=want + 4).filter(|p| ok(*p)).min_by_key(|p| cost(*p));
        if (end - e.at) * 16.0 < LASTS - 1e-6 {
            if let Some((_, s, by)) = at_time(&row, cycle as f64 + e.at) {
                let in_scale = |p: i32| passes(&s.chord, p - i32::from(s.chord.root) - by);
                if !in_scale(want) {
                    got = near(&in_scale).unwrap_or(want);
                }
            }
        } else {
            // (a note is a bar long at most: what sounds after that is another matter)
            let (a, b) = (cycle as f64 + e.at, cycle as f64 + end.min(e.at + 1.0));
            // the chords it sounds over, each with how long
            let over: Vec<(&Sounding, i32, f64)> = row
                .iter()
                .enumerate()
                .map(|(i, (t, s, by))| (s, *by, row.get(i + 1).map_or(f64::MAX, |n| n.0).min(b) - t.max(a)))
                .filter(|x| x.2 > 1e-6)
                .collect();
            let fits = |p: i32, x: &(&Sounding, i32, f64)| holds(&x.0.chord, p - i32::from(x.0.chord.root) - x.1);
            let longest = over.iter().max_by(|a, b| a.2.total_cmp(&b.2));
            got = near(&|p| over.iter().all(|x| fits(p, x))).or_else(|| longest.and_then(|l| near(&|p| fits(p, l)))).unwrap_or(want);
        }
        was = Some((want, got));
        e.sound = Sound::Note(got);
    }
    evs
}

/// Which pattern `pick(n, ...)` plays. None: there is none, or `n` is no number.
pub(crate) fn picked(c: &Call) -> Option<&Arg> {
    let pos = positional(c);
    let Some(Arg::Num(n)) = pos.first() else { return None };
    let last = pos.len().checked_sub(2)?;
    pos.get(1 + (n.value.floor().max(0.0) as usize).min(last)).copied()
}

pub(crate) fn eval_pick(c: &Call, cycle: i64, ctx: &mut Ctx) -> Vec<Ev> {
    let pos = positional(c);
    if named(c, &[], PICK, ctx).is_none() {
        return Vec::new();
    }
    if pos.len() < 2 {
        ctx.err(Diagnostic::error(c.span, "pick() takes a number and at least one pattern").help(PICK));
        return Vec::new();
    }
    if pattern::num_arg(ctx, pos[0], "the number of the pattern, from 0").is_none() {
        return Vec::new();
    }
    let Some(a) = picked(c) else { return Vec::new() };
    let seq: Seq = pattern::pattern_arg(a);
    pattern::eval_seq(&seq, cycle, ctx)
}
