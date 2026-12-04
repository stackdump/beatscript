//! X1: a part line takes `at POS [for DUR]:` inside a section (docs/BEATSCRIPT.md, "Placed parts").
//!
//! ```text
//! section drop 16 bars {
//!   at bar 0 for 8 bars: deck B: bass acid_b inst=acid
//!   at bar 8 for 8 bars: deck B: bass acid_a inst=acid
//! }
//! ```
//!
//! The parts of that line play from `pos` for `dur` (to the section's end with no `for`), as a control line's time word
//! places the control. The lowering is a cut: the section's play is split, at every edge of a placement, into stretches of
//! the same section (`chain`, as the stretches of a stack are, so `check`'s sections, `song_bars` and plays see one section),
//! each carrying the lines live in its span. A stretch begins `phase` bars into its section, so an alternation `<a b>` of a
//! part keeps the phase it would have had from the section's first bar, placed or not: **a placed part plays as if it had been
//! there from the section's first bar, and is heard only over its span**.
//!
//! Total: the cuts are the literal edges the text wrote, a finite split, no recursion. A program with no placed part has no
//! cut: [`Lower::split_placed_parts`] leaves every segment of it as it was, so no existing program's lowering, nets or CID move.
//!
//! The rules (an error names the line that breaks one):
//! - a placement lives inside a `section`, on whole bars, and `at + for` fits the section's bars;
//! - the section plays alone (not stacked with another, no `evolve`): a stack cuts the song itself;
//! - two placed parts of one role on one deck that overlap are two parts of one role at once, which a deck cannot play:
//!   the later line plays over the overlap, and `check` warns.

use std::collections::{BTreeMap, BTreeSet};

use crate::ast::*;
use crate::compile::Timing;
use crate::diag::{Diagnostic, Span};
use crate::expand::{FlatLine, Lower, Lowered, SegmentLines};

/// The span a placed part line says: its first bar (a song bar) and how many bars (None: to the section's end), or None for a
/// line that is not a placed part.
pub(crate) fn placement(fl: &FlatLine) -> Option<(u32, Option<u32>)> {
    if !matches!(fl.line.body, Body::Parts(_)) || fl.line.when.is_none() {
        return None;
    }
    let start = match fl.timing {
        Timing::At(b) => b,
        _ => return None,
    };
    Some((start, fl.hold.and_then(|d| d.whole_bars())))
}

impl Lower<'_> {
    /// A part line's `at POS [for DUR]` is a literal span of whole bars inside a section (the parser let the time word
    /// through; this is where it is held to its rules). Answers whether the line goes on.
    pub(crate) fn check_placement(&mut self, l: &Line, sc: &crate::expand::Scope) -> bool {
        let Some((w, ws)) = &l.when else { return true };
        if sc.segment.is_none() {
            self.err(
                Diagnostic::error(*ws, "a part takes no time word outside a `section`: a placed part belongs in a `section`, and a part outside every section plays the whole song")
                    .help("section drop 8 bars { at bar 4 for 4 bars: deck A: kick x ~ x ~ }"),
            );
            return false;
        }
        if let When::AtPos(p) = w {
            if p.whole_bar().is_none() {
                self.err(Diagnostic::error(*ws, "a part starts on a bar line: its `at` is whole bars").help("at bar 4 for 4 bars: deck A: kick x ~ x ~"));
                return false;
            }
        }
        if let Some((d, hs)) = &l.hold {
            if d.whole_bars().is_none() {
                self.err(Diagnostic::error(*hs, "a part lasts whole bars: its `for` is a number of bars").help("at bar 4 for 4 bars: deck A: kick x ~ x ~"));
                return false;
            }
        }
        true
    }

    /// Cut the stretches that hold placed part lines (X1). Segment indices after a cut move: `evolves` and `quiet` are
    /// renumbered to the first piece of the segment they named.
    pub(crate) fn split_placed_parts(&mut self, out: &mut Lowered) {
        if !out.segments.iter().any(|s| s.lines.iter().any(|l| placement(l).is_some())) {
            return;
        }
        let old = std::mem::take(&mut out.segments);
        let mut remap: Vec<usize> = Vec::with_capacity(old.len());
        let mut segs: Vec<SegmentLines> = Vec::with_capacity(old.len() + 4);
        // (a pair of overlapping lines is said once, however many cuts it spans)
        let mut said: BTreeSet<(usize, usize)> = BTreeSet::new();
        for (k, seg) in old.into_iter().enumerate() {
            remap.push(segs.len());
            let placed: Vec<usize> = seg.lines.iter().enumerate().filter(|(_, l)| placement(l).is_some()).map(|(i, _)| i).collect();
            if placed.is_empty() || !self.placed_fit(k, &seg, &placed, out) {
                segs.push(seg);
                continue;
            }
            // the cuts: the section's own ends and every edge a placement says
            let mut cuts: BTreeSet<u32> = BTreeSet::from([0, seg.bars]);
            for &i in &placed {
                let (rs, len) = rel(&seg, &seg.lines[i]);
                cuts.insert(rs);
                cuts.insert(len.map_or(seg.bars, |n| rs + n));
            }
            let cuts: Vec<u32> = cuts.into_iter().collect();
            for w in cuts.windows(2) {
                let (a, b) = (w[0], w[1]);
                let mut lines: Vec<FlatLine> = Vec::new();
                for fl in &seg.lines {
                    match placement(fl) {
                        Some(_) => {
                            let (rs, len) = rel(&seg, fl);
                            let re = len.map_or(seg.bars, |n| rs + n);
                            if rs <= a && b <= re {
                                let mut c = fl.clone();
                                c.phase = (a > 0).then_some(seg.phase + a);
                                lines.push(c);
                            }
                        }
                        None => {
                            let mut c = fl.clone();
                            if a > 0 {
                                c.phase = Some(fl.phase.unwrap_or(0) + a);
                            }
                            lines.push(c);
                        }
                    }
                }
                let lines = self.overlaps(lines, &seg, a, b, &mut said);
                segs.push(SegmentLines {
                    name: seg.name.clone(),
                    start: seg.start + a,
                    bars: b - a,
                    lines,
                    header: seg.header,
                    key: seg.key.clone(),
                    chain: if a == 0 { seg.chain } else { true },
                    header_more: seg.header_more.clone(),
                    phase: if a == 0 { seg.phase } else { seg.phase + a },
                });
            }
        }
        out.segments = segs;
        for e in &mut out.evolves {
            e.0 = remap.get(e.0).copied().unwrap_or(e.0);
        }
        for q in &mut out.quiet {
            q.0 = q.0.map(|i| remap.get(i).copied().unwrap_or(i));
        }
    }

    /// Whether the placed lines of a segment fit it (said at the line that does not): the section plays alone, and each span
    /// is inside its bars.
    fn placed_fit(&mut self, k: usize, seg: &SegmentLines, placed: &[usize], out: &Lowered) -> bool {
        let mut ok = true;
        let alone = !seg.chain && seg.phase == 0 && seg.header_more.is_empty() && seg.header.is_some() && !seg.name.contains('+') && !seg.lines.iter().any(|l| l.phase.is_some());
        let evolves = out.evolves.iter().any(|(i, _)| *i == k);
        for &i in placed {
            let fl = &seg.lines[i];
            let at = fl.line.when.as_ref().map_or(fl.span, |(_, s)| *s);
            if !alone || evolves {
                let (with, why) = if evolves {
                    ("an `evolve`", "an evolve rewrites its section's nets generation by generation")
                } else {
                    ("another section stacked with it", "a stack cuts the song itself")
                };
                self.err(Diagnostic::error(at, format!("section `{}` has a placed part and plays with {with}", seg.name)).help(format!("{why}: a section with a placed part plays alone (a `then`, not a `stack`)")));
                ok = false;
                continue;
            }
            let (rs, len) = rel(seg, fl);
            let bars = seg.bars;
            if rs >= bars {
                self.err(Diagnostic::error(at, format!("`at bar {rs}` is past the end of `{}`, which is {bars} bars (bar 0 to {})", seg.name, bars.saturating_sub(1))).help("a placement is inside its section: it counts from the section's first bar, 0"));
                ok = false;
            } else if let (Some(n), Some((_, hs))) = (len, &fl.line.hold) {
                if rs + n > bars {
                    self.err(
                        Diagnostic::error(*hs, format!("`for {n} bars` does not fit: the part starts on bar {rs} of `{}`, which is {bars} bars; the most that fits is {}", seg.name, bars - rs))
                            .help(format!("for {} bars", bars - rs)),
                    );
                    ok = false;
                }
            }
        }
        ok
    }

    /// Two parts of one role on one deck, one of them placed, that are live in the same stretch: a deck plays one part of a
    /// role, so the later line's plays and the earlier one's part is left out of the stretch (a warning says so, once).
    fn overlaps(&mut self, lines: Vec<FlatLine>, seg: &SegmentLines, a: u32, b: u32, said: &mut BTreeSet<(usize, usize)>) -> Vec<FlatLine> {
        let mut owner: BTreeMap<(Deck, String), (usize, usize, bool, Span)> = BTreeMap::new();
        let mut cut: BTreeSet<(usize, usize)> = BTreeSet::new();
        for (i, fl) in lines.iter().enumerate() {
            let (Body::Parts(ps), Some((Target::Deck(d), _))) = (&fl.line.body, &fl.line.target) else { continue };
            let is_placed = placement(fl).is_some();
            for (j, p) in ps.iter().enumerate() {
                if p.right {
                    continue;
                }
                let key = (*d, p.role.text.clone());
                let prev = owner.get(&key).copied();
                match prev {
                    Some((oi, oj, was_placed, first)) if oi != i && (was_placed || is_placed) => {
                        cut.insert((oi, oj));
                        if said.insert((first.start, p.role.span.start)) {
                            self.diags.push(
                                Diagnostic::warning(p.role.span, format!("two `{}` parts overlap on deck {} from bar {a} for {} bars of `{}`: the later line plays there", p.role.text, d.name(), b - a, seg.name))
                                    .help("give them spans that do not overlap, or drop one"),
                            );
                        }
                        owner.insert(key, (i, j, is_placed, p.role.span));
                    }
                    Some(_) => {}
                    None => {
                        owner.insert(key, (i, j, is_placed, p.role.span));
                    }
                }
            }
        }
        if cut.is_empty() {
            return lines;
        }
        lines
            .into_iter()
            .enumerate()
            .filter_map(|(i, mut fl)| {
                if let Body::Parts(ps) = &fl.line.body {
                    if (0..ps.len()).any(|j| cut.contains(&(i, j))) {
                        let kept: Vec<Part> = ps.iter().enumerate().filter(|(j, _)| !cut.contains(&(i, *j))).map(|(_, p)| p.clone()).collect();
                        if kept.is_empty() {
                            return None;
                        }
                        fl.line.body = Body::Parts(kept);
                    }
                }
                Some(fl)
            })
            .collect()
    }
}

/// A placed line's span relative to its segment (the section's play): first bar and bars.
fn rel(seg: &SegmentLines, fl: &FlatLine) -> (u32, Option<u32>) {
    let (s, len) = placement(fl).unwrap_or((seg.start, None));
    (s.saturating_sub(seg.start), len)
}
