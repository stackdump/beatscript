//! `jam(pool, density)`, and after them a seed, `bars` and `from`: a line of sixteenths drawn from a few notes, that keeps
//! changing the way a hand on a step sequencer changes it.
//!
//! * **The pool** is one bar of a pattern, read as a bag of notes: a note written twice is drawn twice as often
//!   (`[1 1 1 3 4 5 7]`). Its first note is the line's home: the first step of every bar plays it, always.
//! * **A step** other than the first plays with the chance `density` (0 to 1). It draws a note of the pool, an octave up one time in five
//!   and an octave down about one time in ten; three in ten are accented (`!`) and about one in four slides into the
//!   next (`^`).
//! * **It mutates:** every [`MUTATE`] bars one to three of its steps are drawn again and the rest stay, and every
//!   [`BLOCK`] bars it is a whole new line.
//! * **The cycle** is `bars` bars (default [`BLOCK`], 1 to 64) and then comes round.
//! * **The line has no end:** `from` is the bar of it the cycle starts at (default 0), so 64 bars from 64 go on where the first 64
//!   stopped, and 4 bars from 20 are one phrase of it, kept.
//!
//! Every choice is an integer hash of (seed, line, step, redraw), so the same canonical text is the same notes and the same
//! CID; the seed is the part's (its deck and text) when it is not written. `jam` is for tonal parts.
//!
//! The name is a word of the language only before a `(`: a `let jam = ...` is still a let.

use crate::ast::{Arg, Call, Marks};
use crate::diag::Diagnostic;
use crate::pattern::{self, hash32, Ctx, Ev, Sound, NO_SPAN};

/// The bars one line lasts before it is a new one.
pub const BLOCK: i64 = 32;
/// The bars between one mutation and the next.
pub const MUTATE: i64 = 4;
/// The most bars a `jam` may be written to take.
pub const MAX_BARS: i64 = 64;
/// The furthest bar a `jam` may start from.
pub const MAX_FROM: i64 = 100_000_000;
const STEPS: i64 = 16;

const USAGE: &str = "jam([1 1 3 5 7], 0.7, 7) or jam([1 1 3 5 7], 0.7, 7, 64, 128): the notes to draw from, the share of steps that play (0 to 1), a seed, the bars before it comes round (default 32), the bar of the line it starts from (default 0)";

/// The bars `jam(...)` comes round in on its own (its 4th argument, else [`BLOCK`]); a value out of range is said when the
/// call is read.
pub(crate) fn cycle_bars(c: &Call) -> u64 {
    let pos: Vec<&Arg> = c.args.iter().filter(|a| !matches!(a, Arg::Named(..))).collect();
    match pos.get(3) {
        Some(Arg::Num(n)) if n.value.fract() == 0.0 && (1.0..=MAX_BARS as f64).contains(&n.value) => n.value as u64,
        _ => BLOCK as u64,
    }
}

/// One step of the line, before it is a note.
#[derive(Clone, Copy)]
struct Step {
    on: bool,
    pick: usize,
    octave: i32,
    accent: bool,
    slide: bool,
}

/// A share, 0 <= u < 1.
fn unit(key: &[i64]) -> f64 {
    f64::from(hash32(key)) / (f64::from(u32::MAX) + 1.0)
}

/// The line in its bar `bar`, drawn from `n` notes.
fn line(seed: i64, density: f64, n: usize, bar: i64) -> Vec<Step> {
    let block = bar.div_euclid(BLOCK);
    let draw = |step: i64, redraw: i64| {
        let u = |what: i64| unit(&[seed, block, step, redraw, what]);
        let oct = u(2);
        Step { on: u(0) < density, pick: ((u(1) * n as f64) as usize).min(n - 1), octave: if oct < 0.2 { 1 } else if oct < 0.3 { -1 } else { 0 }, accent: u(3) < 0.3, slide: u(4) < 0.24 }
    };
    let mut steps: Vec<Step> = (0..STEPS).map(|s| draw(s, 0)).collect();
    steps[0] = Step { on: true, pick: 0, octave: 0, ..steps[0] };
    for g in 1..=bar.rem_euclid(BLOCK) / MUTATE {
        let m = 1 + i64::from(hash32(&[seed, block, g, -1]) % 3);
        for i in 0..m {
            let s = 1 + i64::from(hash32(&[seed, block, g, -2, i]) % (STEPS as u32 - 1));
            steps[s as usize] = draw(s, g * 4 + i);
        }
    }
    steps
}

pub(crate) fn eval_jam(c: &Call, cycle: i64, ctx: &mut Ctx) -> Vec<Ev> {
    let pos: Vec<&Arg> = c.args.iter().filter(|a| !matches!(a, Arg::Named(..))).collect();
    if !pattern::arity(c, ctx, USAGE, 2, 5, pos.len()) {
        return Vec::new();
    }
    let Some(root) = ctx.hit_root else {
        ctx.err(
            Diagnostic::error(c.span, "jam() draws notes, and a drum part has none")
                .help("vary a drum part's hits with degrade(p, 0.2, 7) or maybe(p, 0.8, 7), or put jam() on a tonal part (bass, melody, arp ...)"),
        );
        return Vec::new();
    };
    let Some(density) = pattern::num_arg(ctx, pos[1], "the share of steps that play, 0 to 1") else { return Vec::new() };
    if !(0.0..=1.0).contains(&density) {
        ctx.err(Diagnostic::error(pos[1].span(), "the share of steps jam() plays is 0 to 1").found(pos[1].span().text(ctx.src).to_string()).help("jam([1 1 3 5 7], 0.7, 7)"));
        return Vec::new();
    }
    let seed = match pos.get(2) {
        Some(a) => match pattern::int_arg(ctx, a, "the seed", 0, 4_294_967_295) {
            Some(s) => s,
            None => return Vec::new(),
        },
        None => i64::from(ctx.seed),
    };
    let bars = match pos.get(3) {
        Some(a) => match pattern::int_arg(ctx, a, "the bar count", 1, MAX_BARS) {
            Some(b) => b,
            None => return Vec::new(),
        },
        None => BLOCK,
    };
    let from = match pos.get(4) {
        Some(a) => match pattern::int_arg(ctx, a, "the bar it starts from", 0, MAX_FROM) {
            Some(b) => b,
            None => return Vec::new(),
        },
        None => 0,
    };
    let mut pool = pattern::eval_seq(&pattern::pattern_arg(pos[0]), cycle, ctx);
    pool.sort_by(|a, b| a.at.total_cmp(&b.at));
    let notes: Vec<i32> = pool
        .iter()
        .map(|e| match e.sound {
            Sound::Note(n) => n,
            Sound::Hit => root,
        })
        .collect();
    if notes.is_empty() {
        if !ctx.over {
            ctx.err(Diagnostic::error(pos[0].span(), "jam() has no notes to draw from").help("write a few notes or degrees: jam([1 1 3 5 7], 0.7, 7)"));
        }
        return Vec::new();
    }
    let steps = line(seed, density, notes.len(), from + cycle.rem_euclid(bars));
    let mut out = Vec::new();
    for (i, s) in steps.iter().enumerate().filter(|(_, s)| s.on) {
        out.push(Ev {
            at: i as f64 / STEPS as f64,
            sound: Sound::Note(notes[s.pick] + 12 * s.octave),
            vel: None,
            accent: s.accent,
            // a slide goes somewhere: into the step after it, when that plays
            slide: s.slide && steps[(i + 1) % steps.len()].on,
            marks: Marks::default(),
            sid: NO_SPAN,
        });
    }
    out
}
