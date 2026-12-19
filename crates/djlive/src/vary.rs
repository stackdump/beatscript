//! `vary(p, depth)` / `vary(p, depth, seed)` / `vary(p, depth, seed, bars)`: a line that writes a new bar every bar over a
//! fixed skeleton, the way a played bassline follows a rhythm template and the chord roots and varies the rest.
//!
//! * **The skeleton stays as written:** every accented step (`!`), every slide (`^`) and every step on the beat (the 1st,
//!   5th, 9th and 13th sixteenth of the bar). Nothing new lands on a beat.
//! * **The passing notes** (every other note) are each re-picked with the chance `depth` (0 to 1), in every bar: a note
//!   within a fifth of the note it replaces (never that note), steps and chord tones first. **The chord** is the section's
//!   own when it has one ([`SectionChords`]: the chord a Roman numeral of the section names at that point, `harmony i VI
//!   III VII`), and the candidates are then the key's notes and that chord's (a `V` in a minor key brings its leading
//!   tone). With no numeral in the section it is the triad of the key on the skeleton note before the note (the first
//!   skeleton note when none is before it, the key's tonic when the bar has none), among the key's notes.
//! * **Only the pitch changes:** every note stays on its step (timing is `deck A: shift N`'s, and the pattern's own).
//! * **The cycle** is `bars` bars (default 8, 1 to 64) and then comes round: bar `b` of the cycle is the same in every
//!   pass. With `p`'s own alternations the part comes round when both have (`vary(<a b c>, 0.4, 7)` is 24 bars).
//!
//! Every choice is an integer hash of (seed, bar of the cycle, step, note), so the same canonical text is the same notes
//! and the same CID; the seed is the part's (its deck and text) when it is not written. `vary` is for tonal parts: a drum
//! part has no notes of the key to pick, and is told to vary its hits with `degrade` or `maybe`.

use crate::ast::{Arg, Atom, Call, Seq, Term};
use crate::diag::Diagnostic;
use crate::music::Key;
use crate::pattern::{self, Ctx, Ev, Sound};

/// The chords a section's Roman numerals name, which `vary` re-picks its passing notes toward: the first tonal part of the
/// section with a numeral in it (a `harmony` part first, then `arp`, `bass`, `melody`; the song's own parts with the
/// section's), read bar by bar as a harmony part reads it, so a numeral is its whole chord.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SectionChords {
    /// For each bar of that part's cycle, its chords in time order: where in the bar, and the pitch classes (0..12).
    pub bars: Vec<Vec<(f64, Vec<i32>)>>,
}

impl SectionChords {
    /// The chord in force at `at` in bar `cycle`: the last one struck at or before it in that bar, else the last one of the
    /// bars before (round the cycle). None when the part strikes none.
    pub fn at(&self, cycle: i64, at: f64) -> Option<&[i32]> {
        let n = self.bars.len();
        if n == 0 {
            return None;
        }
        let b = cycle.rem_euclid(n as i64) as usize;
        if let Some((_, pcs)) = self.bars[b].iter().rev().find(|(t, _)| *t <= at + 1e-9) {
            return Some(pcs);
        }
        (1..=n).find_map(|k| self.bars[(b + n - k) % n].last()).map(|(_, pcs)| pcs.as_slice())
    }
}

/// Whether the pattern has a Roman numeral in it (as a step, or as the chord of `chord( )` / `arp( )`).
pub fn has_numeral(seq: &Seq) -> bool {
    seq.terms.iter().any(term_has_numeral)
}

fn is_numeral(w: &str) -> bool {
    crate::music::parse_note(w).is_none() && crate::scale::parse_roman(w).is_ok()
}

fn term_has_numeral(t: &Term) -> bool {
    match &t.atom {
        Atom::Note(w) => is_numeral(&w.text),
        Atom::Group(seqs) | Atom::Deg(seqs) => seqs.iter().any(has_numeral),
        Atom::Alt(ts) => ts.iter().any(term_has_numeral),
        Atom::Call(c) => call_has_numeral(c),
        Atom::Chance(c) => term_has_numeral(&c.term),
        Atom::Choose(c) => c.options.iter().any(term_has_numeral),
        Atom::Sized(s) => term_has_numeral(&s.term),
        _ => false,
    }
}

fn call_has_numeral(c: &Call) -> bool {
    c.args.iter().any(|a| arg_has_numeral(a))
}

fn arg_has_numeral(a: &Arg) -> bool {
    match a {
        Arg::Word(w) => is_numeral(&w.text),
        Arg::Pat(s) => has_numeral(s),
        Arg::Call(c) => call_has_numeral(c),
        Arg::Named(_, v) => arg_has_numeral(v),
        Arg::Num(_) => false,
    }
}

/// The section's chords from one bar's events of its numeral part: the notes struck together are a chord.
pub fn chords_of_bar(evs: &[Ev]) -> Vec<(f64, Vec<i32>)> {
    let mut out: Vec<(f64, Vec<i32>)> = Vec::new();
    let mut notes: Vec<(f64, i32)> = evs
        .iter()
        .filter_map(|e| match e.sound {
            Sound::Note(n) if e.at.is_finite() => Some(((e.at * 960.0).round() / 960.0, n.rem_euclid(12))),
            _ => None,
        })
        .collect();
    notes.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    for (at, pc) in notes {
        match out.last_mut() {
            Some((t, pcs)) if (*t - at).abs() < 1e-9 => {
                if !pcs.contains(&pc) {
                    pcs.push(pc);
                }
            }
            _ => out.push((at, vec![pc])),
        }
    }
    out
}

/// The bars a `vary` comes round in when its 4th argument is not written.
pub const DEFAULT_BARS: i64 = 8;
/// The most bars a `vary` may be written to take.
pub const MAX_BARS: i64 = 64;
/// The widest a re-picked note moves from the note it replaces, in semitones: a fifth.
pub const REACH: i32 = 7;

const USAGE: &str = "vary(line, 0.4, 7) or vary(line, 0.4, 7, 8): a pattern, the share of its passing notes re-picked each bar (0 to 1), a seed, the bars before it comes round (default 8)";

/// The bars `vary(...)` comes round in on its own (its 4th argument, else [`DEFAULT_BARS`]), as the text writes it: a value that
/// is not a whole number in range is said when the call is read.
pub(crate) fn cycle_bars(c: &Call) -> u64 {
    let pos: Vec<&Arg> = c.args.iter().filter(|a| !matches!(a, Arg::Named(..))).collect();
    match pos.get(3) {
        Some(Arg::Num(n)) if n.value.fract() == 0.0 && (1.0..=MAX_BARS as f64).contains(&n.value) => n.value as u64,
        _ => DEFAULT_BARS as u64,
    }
}

pub(crate) fn eval_vary(c: &Call, cycle: i64, ctx: &mut Ctx) -> Vec<Ev> {
    let pos: Vec<&Arg> = c.args.iter().filter(|a| !matches!(a, Arg::Named(..))).collect();
    if !pattern::arity(c, ctx, USAGE, 2, 4, pos.len()) {
        return Vec::new();
    }
    let Some(root) = ctx.hit_root else {
        ctx.err(
            Diagnostic::error(c.span, "vary() re-picks notes of the key, and a drum part has none")
                .help("vary a drum part's hits with degrade(p, 0.2, 7) (drops a share of them) or maybe(p, 0.8, 7) (keeps each with a chance), or put vary() on a tonal part (bass, lead, arp ...)"),
        );
        return Vec::new();
    };
    let Some(depth) = pattern::num_arg(ctx, pos[1], "the share of passing notes vary() re-picks each bar, 0 to 1") else { return Vec::new() };
    if !(0.0..=1.0).contains(&depth) {
        ctx.err(Diagnostic::error(pos[1].span(), "the share of passing notes vary() re-picks is 0 to 1").found(pos[1].span().text(ctx.src).to_string()).help("vary(line, 0.4, 7)"));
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
        None => DEFAULT_BARS,
    };
    let evs = pattern::eval_seq(&pattern::pattern_arg(pos[0]), cycle, ctx);
    if depth == 0.0 {
        return evs;
    }
    let chords = ctx.chords.clone();
    vary_bar(evs, depth, seed, cycle.rem_euclid(bars), ctx.key, root, chords.as_deref().map(|c| (c, cycle)))
}

/// `at` on a multiple of `1/n` of the bar.
fn on(at: f64, n: f64) -> bool {
    let q = at * n;
    (q - q.round()).abs() < 1e-6
}

/// A hash as a share, 0 <= u < 1.
fn unit(h: u32) -> f64 {
    f64::from(h) / (f64::from(u32::MAX) + 1.0)
}

fn in_key(key: Key, n: i32) -> bool {
    let pc = i64::from((n - i32::from(key.tonic)).rem_euclid(12));
    key.intervals().contains(&pc)
}

/// One bar of the line with its passing notes re-picked: bar `bar` of the cycle; `section` is the section's chords and the
/// part's bar (its cycle) they are read at, when the section has any.
fn vary_bar(mut evs: Vec<Ev>, depth: f64, seed: i64, bar: i64, key: Key, root: i32, section: Option<(&SectionChords, i64)>) -> Vec<Ev> {
    let pitch = |e: &Ev| match e.sound {
        Sound::Note(n) => n,
        Sound::Hit => root,
    };
    let skeleton = |e: &Ev| e.accent || e.slide || on(e.at, 4.0);
    // the events in time order (a chord's notes by pitch): what comes before what
    let mut order: Vec<usize> = (0..evs.len()).collect();
    order.sort_by(|&a, &b| evs[a].at.total_cmp(&evs[b].at).then(pitch(&evs[a]).cmp(&pitch(&evs[b]))));
    let anchors: Vec<(f64, i32)> = order.iter().map(|&i| &evs[i]).filter(|e| skeleton(e)).map(|e| (e.at, pitch(e))).collect();
    for &i in &order {
        let e = evs[i];
        if skeleton(&e) {
            continue;
        }
        let orig = pitch(&e);
        let at = (e.at * 960.0).round() as i64;
        if unit(pattern::hash32(&[seed, bar, at, i64::from(orig), 1])) >= depth {
            continue;
        }
        // the chord: the section's numeral chord sounding here, else the key's triad on the skeleton note before this one
        let own = section.and_then(|(c, cycle)| c.at(cycle, e.at));
        let chord: Vec<i32> = match own {
            Some(pcs) => pcs.to_vec(),
            None => {
                let anchor = anchors.iter().rev().find(|(a, _)| *a <= e.at + 1e-9).or(anchors.first()).map_or(root, |(_, n)| *n);
                [0, 2, 4].iter().map(|k| key.shift_degrees(anchor, *k).rem_euclid(12)).collect()
            }
        };
        // the notes already sounding on this step (a chord's others): not picked twice
        let here: Vec<i32> = evs.iter().enumerate().filter(|(j, x)| *j != i && (x.at - e.at).abs() < 1e-9).map(|(_, x)| pitch(x)).collect();
        let cands: Vec<(i32, u32)> = (orig - REACH..=orig + REACH)
            .filter(|n| *n != orig && (0..=127).contains(n) && (in_key(key, *n) || (own.is_some() && chord.contains(&n.rem_euclid(12)))) && !here.contains(n))
            .map(|n| {
                let w = match (n - orig).abs() {
                    1..=2 => 4,
                    3..=5 => 2,
                    _ => 1,
                };
                (n, if chord.contains(&n.rem_euclid(12)) { w * 3 } else { w })
            })
            .collect();
        let total: u32 = cands.iter().map(|(_, w)| w).sum();
        if total > 0 {
            let mut r = pattern::hash32(&[seed, bar, at, i64::from(orig), 2]) % total;
            for (n, w) in &cands {
                if r < *w {
                    evs[i].sound = Sound::Note(*n);
                    break;
                }
                r -= w;
            }
        }
    }
    evs
}
