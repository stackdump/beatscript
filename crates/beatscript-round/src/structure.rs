//! Structure discovery: which bars repeat, and which sections the repeats make (docs/ROUNDTRIP.md, section 10).
//!
//! No priors about the music (no "8-bar phrases", no "intro"): the bars are compared with each other.
//!
//! 1. A bar's feature is its 16 steps of log band powers (each band scaled by its mean over the track, so every
//!    band counts alike). Two bars' distance is the squared difference over the sum of squares, 0 for equal bars.
//! 2. Bars are clustered (average linkage) below a threshold read from the track itself: the typical distance
//!    from a bar to its nearest other bar, which for music made of repeats is the spread of a repeat.
//! 3. A boundary is where the self-similarity matrix's checkerboard (Foote) novelty peaks.
//! 4. The sections are the segmentation that describes the per-bar patterns in the fewest words, the way a
//!    program would: a section costs its definition (a header and, per part, the terms of its alternation)
//!    shared among its occurrences, plus one word in the arrange. Bars that do not fit a section's alternation
//!    cost `mismatch` each (infinite for a `beatscript` render, where repeats are exact). Novelty breaks ties.

use crate::spec::{Spec, HOP, NFFT};

#[derive(Clone, Debug)]
pub struct BarFeats {
    pub v: Vec<Vec<f32>>,
    /// Raw band power summed over the bar.
    pub energy: Vec<f64>,
}

/// Bar features from a spectrogram: bar `b` starts at sample `starts[b]` and is `bar` samples long.
pub fn bar_features(spec: &Spec, starts: &[f64], bar: f64) -> BarFeats {
    let bands = spec.bands;
    let mut mean = vec![0f64; bands];
    for f in 0..spec.frames {
        for b in 0..bands {
            mean[b] += spec.data[f * bands + b] as f64;
        }
    }
    mean.iter_mut().for_each(|m| *m = *m / spec.frames.max(1) as f64 + 1e-12);
    let frame_of = |s: f64| ((s - NFFT as f64 / 2.0) / HOP as f64).ceil().max(0.0) as usize;
    let step = bar / 16.0;
    let mut v = Vec::with_capacity(starts.len());
    let mut energy = Vec::with_capacity(starts.len());
    for &st in starts {
        let mut feat = Vec::with_capacity(16 * bands);
        let mut e = 0f64;
        for s in 0..16 {
            let (a, mut b) = (frame_of(st + s as f64 * step).min(spec.frames.saturating_sub(1)), frame_of(st + (s + 1) as f64 * step).min(spec.frames));
            if b <= a {
                b = (a + 1).min(spec.frames);
            }
            for band in 0..bands {
                let p: f64 = (a..b).map(|f| spec.data[f * bands + band] as f64).sum::<f64>() / (b - a).max(1) as f64;
                e += p * (b - a) as f64;
                feat.push((1.0 + p / mean[band]).ln() as f32);
            }
        }
        v.push(feat);
        energy.push(e);
    }
    BarFeats { v, energy }
}

pub fn dist(a: &[f32], b: &[f32]) -> f64 {
    let (mut d, mut s) = (0f64, 1e-9);
    for (x, y) in a.iter().zip(b) {
        d += ((x - y) as f64).powi(2);
        s += (x * x + y * y) as f64;
    }
    d / s
}

/// Bars far quieter than the loudest are rests (no part plays).
pub fn silent(f: &BarFeats) -> Vec<bool> {
    let max = f.energy.iter().cloned().fold(0f64, f64::max);
    f.energy.iter().map(|e| *e < 1e-4 * max || max == 0.0).collect()
}

#[derive(Clone, Debug)]
pub struct Clustering {
    /// A bar type for every bar, numbered in order of first appearance; `None` for a rest.
    pub labels: Vec<Option<usize>>,
    pub types: usize,
    pub threshold: f64,
    /// Median distance from a bar to its nearest other bar.
    pub nn_median: f64,
}

/// Cluster bars into types. `floor` is the smallest threshold; `scale` multiplies the median nearest-neighbour
/// distance; `max_types` caps the number of types (the closest are merged until it holds).
pub fn cluster(f: &BarFeats, floor: f64, scale: f64, max_types: usize) -> Clustering {
    let n = f.v.len();
    let quiet = silent(f);
    let idx: Vec<usize> = (0..n).filter(|i| !quiet[*i]).collect();
    let m = idx.len();
    let mut d = vec![vec![0f64; m]; m];
    for i in 0..m {
        for j in i + 1..m {
            let x = dist(&f.v[idx[i]], &f.v[idx[j]]);
            d[i][j] = x;
            d[j][i] = x;
        }
    }
    let mut nn: Vec<f64> = (0..m).map(|i| (0..m).filter(|j| *j != i).map(|j| d[i][j]).fold(f64::MAX, f64::min)).filter(|x| *x < f64::MAX).collect();
    nn.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let nn_median = nn.get(nn.len() / 2).copied().unwrap_or(0.0);
    let threshold = (scale * nn_median).max(floor);
    // average linkage, Lance-Williams update
    let mut members: Vec<Vec<usize>> = (0..m).map(|i| vec![i]).collect();
    let mut alive: Vec<bool> = vec![true; m];
    let mut c = d.clone();
    let mut count = m;
    loop {
        let mut best = (f64::MAX, 0, 0);
        for i in 0..m {
            if !alive[i] {
                continue;
            }
            for j in i + 1..m {
                if alive[j] && c[i][j] < best.0 {
                    best = (c[i][j], i, j);
                }
            }
        }
        let (dmin, i, j) = best;
        if count <= 1 || (dmin >= threshold && count <= max_types) {
            break;
        }
        let (ni, nj) = (members[i].len() as f64, members[j].len() as f64);
        for x in 0..m {
            if alive[x] && x != i && x != j {
                let v = (ni * c[i][x] + nj * c[j][x]) / (ni + nj);
                c[i][x] = v;
                c[x][i] = v;
            }
        }
        let mj = std::mem::take(&mut members[j]);
        members[i].extend(mj);
        alive[j] = false;
        count -= 1;
    }
    let mut raw = vec![None; n];
    for (ci, mem) in members.iter().enumerate() {
        if alive[ci] {
            for k in mem {
                raw[idx[*k]] = Some(ci);
            }
        }
    }
    let (labels, types) = renumber(&raw);
    Clustering { labels, types, threshold, nn_median }
}

/// Number labels in order of first appearance.
pub fn renumber(raw: &[Option<usize>]) -> (Vec<Option<usize>>, usize) {
    let mut map: Vec<(usize, usize)> = Vec::new();
    let labels = raw
        .iter()
        .map(|l| {
            l.map(|x| match map.iter().find(|m| m.0 == x) {
                Some(m) => m.1,
                None => {
                    map.push((x, map.len()));
                    map.len() - 1
                }
            })
        })
        .collect();
    (labels, map.len())
}

/// Checkerboard novelty of the bar self-similarity: for a boundary before bar `b`, the mean distance across it
/// minus the mean distance within each side, at half-widths 2, 4 and 8 bars, averaged and scaled to a maximum of 1.
/// `feats` may hold several channels' features per bar (their distances are summed).
pub fn novelty(feats: &[&BarFeats]) -> Vec<f64> {
    let n = feats.first().map_or(0, |f| f.v.len());
    let mut d = vec![vec![0f64; n]; n];
    for f in feats {
        for i in 0..n {
            for j in i + 1..n {
                let x = dist(&f.v[i], &f.v[j]);
                d[i][j] += x;
                d[j][i] += x;
            }
        }
    }
    let mut nov = vec![0f64; n + 1];
    for b in 1..n {
        let mut acc = 0f64;
        for w in [2usize, 4, 8] {
            let (lo, hi) = (b.saturating_sub(w), (b + w).min(n));
            let (mut cross, mut nc, mut within, mut nw) = (0f64, 0f64, 0f64, 0f64);
            for i in lo..hi {
                for j in i + 1..hi {
                    if (i < b) != (j < b) {
                        cross += d[i][j];
                        nc += 1.0;
                    } else {
                        within += d[i][j];
                        nw += 1.0;
                    }
                }
            }
            if nc > 0.0 {
                acc += cross / nc - if nw > 0.0 { within / nw } else { 0.0 };
            }
        }
        nov[b] = (acc / 3.0).max(0.0);
    }
    let max = nov.iter().cloned().fold(0f64, f64::max);
    if max > 0.0 {
        nov.iter_mut().for_each(|x| *x /= max);
    }
    nov
}

/// A section's definition: its length and, per part, the period of its alternation and the pattern id of each
/// term (`u32::MAX` for a rest).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SectionDef {
    pub bars: usize,
    pub parts: Vec<(usize, Vec<u32>)>,
}

#[derive(Clone, Debug)]
pub struct Segmentation {
    /// (first bar, end bar, definition index), in song order.
    pub sections: Vec<(usize, usize, usize)>,
    pub defs: Vec<SectionDef>,
    /// Bars whose pattern the definition replaces (the approximation), per section.
    pub mismatches: Vec<usize>,
    pub cost: f64,
}

pub const REST: u32 = u32::MAX;

#[derive(Clone, Copy, Debug)]
pub struct SegCosts {
    /// One word of the arrange.
    pub arrange: f64,
    /// A section's header and deck lines (a little less than three alternation terms, so that between two
    /// descriptions of the same length the one with more sections, the more readable, wins).
    pub section: f64,
    /// A part-bar a section's alternation does not reproduce, charged to the occurrence it is in (about a section
    /// header and an arrange word: a stray bar is absorbed, a different passage is not). `f64::INFINITY` for exact
    /// repeats only.
    pub mismatch: f64,
    /// Bonus for a boundary at novelty 1.
    pub novelty: f64,
    pub max_len: usize,
}

const PERIODS: [usize; 12] = [1, 2, 3, 4, 6, 8, 12, 16, 24, 32, 48, 64];

/// The cheapest alternation for one part over a run of pattern ids: (cost, period, terms, mismatches). A `fixed` part
/// has period 1: it holds one value through the section, and a bar that differs is a mismatch (a stem's activity: a
/// section is one passage only while the same stems play).
fn part_rep(seq: &[u32], mismatch: f64, fixed: bool) -> (f64, usize, Vec<u32>, usize) {
    if seq.iter().all(|x| *x == REST) {
        return (0.0, 1, vec![REST], 0);
    }
    let l = seq.len();
    let mut best: Option<(f64, usize, Vec<u32>, usize)> = None;
    let ps: Vec<usize> = if fixed {
        vec![1]
    } else {
        let mut ps: Vec<usize> = PERIODS.iter().copied().filter(|p| *p < l).collect();
        ps.push(l);
        ps
    };
    for p in ps {
        let mut terms = Vec::with_capacity(p);
        let mut miss = 0usize;
        for k in 0..p {
            // the majority id among positions k, k + p, ...; ties to the earliest
            let col: Vec<u32> = (k..l).step_by(p).map(|i| seq[i]).collect();
            let mut top = (0usize, col[0]);
            for c in &col {
                let n = col.iter().filter(|x| *x == c).count();
                if n > top.0 {
                    top = (n, *c);
                }
            }
            miss += col.len() - top.0;
            terms.push(top.1);
        }
        // (an exact fit costs its terms alone: infinity times no mismatch is not a number)
        let cost = if miss == 0 { p as f64 } else { p as f64 + mismatch * miss as f64 };
        if best.as_ref().map_or(true, |b| cost < b.0) {
            best = Some((cost, p, terms, miss));
        }
    }
    best.unwrap()
}

/// Re-derive a segmentation's definitions from other ids (`ids[bar][part]`) over the same sections: each definition's
/// parts are the majority, position by position, over all its occurrences, written with their best alternation.
/// This is how sections found on one view of the track (the mix's bar types) get their content from another (each
/// part's recovered patterns, from the stems).
pub fn refit(seg: &Segmentation, ids: &[Vec<u32>], mismatch: f64) -> Segmentation {
    let parts = ids.first().map_or(0, |r| r.len());
    let mut defs = Vec::with_capacity(seg.defs.len());
    for (d, old) in seg.defs.iter().enumerate() {
        let occ: Vec<usize> = seg.sections.iter().filter(|s| s.2 == d).map(|s| s.0).collect();
        let l = old.bars;
        let mut def = SectionDef { bars: l, parts: Vec::with_capacity(parts) };
        for p in 0..parts {
            let seq: Vec<u32> = (0..l)
                .map(|k| {
                    let col: Vec<u32> = occ.iter().map(|i| ids[i + k][p]).collect();
                    let mut top = (0usize, col[0]);
                    for c in &col {
                        let n = col.iter().filter(|x| *x == c).count();
                        if n > top.0 {
                            top = (n, *c);
                        }
                    }
                    top.1
                })
                .collect();
            let (_, per, terms, _) = part_rep(&seq, mismatch, false);
            def.parts.push((per, terms));
        }
        defs.push(def);
    }
    // Definitions that come out the same are one section: the view the sections were found on could tell them apart (a
    // song's first bar has no tails before it, a level differs), but the program cannot.
    let mut keep: Vec<SectionDef> = Vec::new();
    let mut map = vec![0usize; defs.len()];
    for (d, def) in defs.into_iter().enumerate() {
        map[d] = match keep.iter().position(|k| *k == def) {
            Some(k) => k,
            None => {
                keep.push(def);
                keep.len() - 1
            }
        };
    }
    let defs = keep;
    let sections: Vec<(usize, usize, usize)> = seg.sections.iter().map(|(i, j, d)| (*i, *j, map[*d])).collect();
    let seg = &Segmentation { sections, defs: Vec::new(), mismatches: Vec::new(), cost: seg.cost };
    let mismatches = seg
        .sections
        .iter()
        .map(|(i, j, d)| {
            let def = &defs[*d];
            (*i..*j).map(|b| def.parts.iter().enumerate().filter(|(p, (per, terms))| ids[b][*p] != terms[(b - i) % per]).count()).sum()
        })
        .collect();
    Segmentation { sections: seg.sections.clone(), defs, mismatches, cost: seg.cost }
}

/// Segment a song: `ids[bar][part]` is the pattern id of each part in each bar (`REST` when it is silent),
/// `nov[b]` the novelty of a boundary before bar `b`.
pub fn segment(ids: &[Vec<u32>], nov: &[f64], c: SegCosts) -> Segmentation {
    segment_with(ids, nov, c, &[])
}

/// `segment`, with some parts `fixed`: `fixed[p] > 0` (a part past the end of `fixed` is not) holds one value through a
/// section, and a bar that differs costs `fixed[p]` mismatches. So a change in it that lasts longer than a few bars is a
/// section boundary (a change of a bar or two is cheaper as mismatches, and absorbed). Columns of stem activity are
/// fixed: their value costs nothing to write (it is not a part of the program; the parts' rests write it), so they are
/// not counted in a definition's cost.
pub fn segment_with(ids: &[Vec<u32>], nov: &[f64], c: SegCosts, fixed: &[f64]) -> Segmentation {
    let weight = |p: usize| fixed.get(p).copied().unwrap_or(0.0);
    let is_fixed = |p: usize| weight(p) > 0.0;
    let n = ids.len();
    let parts = ids.first().map_or(0, |r| r.len());
    let maxl = c.max_len.min(n).max(1);
    // rep[i][l-1]: the definition of a section over bars [i, i + l), its content cost, its mismatches (counted, and
    // weighted: a fixed part's by its weight)
    let mut rep: Vec<Vec<Option<(SectionDef, f64, usize, f64)>>> = vec![vec![None; maxl]; n];
    for i in 0..n {
        for l in 1..=maxl.min(n - i) {
            let mut def = SectionDef { bars: l, parts: Vec::with_capacity(parts) };
            // the definition's own cost (shared by every occurrence); the mismatches are each occurrence's own
            let mut cost = c.section;
            let mut miss = 0;
            let mut wmiss = 0f64;
            for p in 0..parts {
                let seq: Vec<u32> = (i..i + l).map(|b| ids[b][p]).collect();
                let (_, per, terms, m) = part_rep(&seq, c.mismatch, is_fixed(p));
                if !is_fixed(p) && (!terms.iter().all(|t| *t == REST) || m > 0) {
                    cost += per as f64;
                }
                miss += m;
                wmiss += m as f64 * if is_fixed(p) { weight(p) } else { 1.0 };
                def.parts.push((per, terms));
            }
            rep[i][l - 1] = Some((def, cost, miss, wmiss));
        }
    }
    // occurrences: non-overlapping runs with the same definition
    let mut occ = vec![vec![1usize; maxl]; n];
    for l in 1..=maxl {
        for i in 0..=n.saturating_sub(l) {
            let Some((def, _, _, _)) = &rep[i][l - 1] else { continue };
            let mut count = 0;
            let mut p = 0;
            while p + l <= n {
                if rep[p][l - 1].as_ref().map_or(false, |r| &r.0 == def) {
                    count += 1;
                    p += l;
                } else {
                    p += 1;
                }
            }
            occ[i][l - 1] = count.max(1);
        }
    }
    let mut best = vec![f64::INFINITY; n + 1];
    let mut from = vec![0usize; n + 1];
    best[0] = 0.0;
    for j in 1..=n {
        for i in j.saturating_sub(maxl)..j {
            if best[i].is_infinite() {
                continue;
            }
            let (_, cost, _, wmiss) = rep[i][j - i - 1].as_ref().unwrap();
            let distortion = if *wmiss > 0.0 { c.mismatch * *wmiss } else { 0.0 };
            if cost.is_infinite() || distortion.is_infinite() {
                continue;
            }
            let bonus = if i > 0 { c.novelty * nov.get(i).copied().unwrap_or(0.0) } else { 0.0 };
            let v = best[i] + c.arrange + cost / occ[i][j - i - 1] as f64 + distortion - bonus;
            if v < best[j] - 1e-12 {
                best[j] = v;
                from[j] = i;
            }
        }
    }
    let mut cuts = vec![n];
    let mut j = n;
    while j > 0 {
        j = from[j];
        cuts.push(j);
    }
    cuts.reverse();
    // The amortised cost above guesses how a definition is shared; the true description length counts each distinct
    // definition once. Improve the cuts against it: split a section, merge two, or move a boundary.
    let true_cost = |cuts: &[usize]| -> f64 {
        let mut seen: Vec<&SectionDef> = Vec::new();
        let mut total = 0f64;
        for w in cuts.windows(2) {
            let (i, j) = (w[0], w[1]);
            if j - i > maxl {
                return f64::INFINITY;
            }
            let (def, cost, _, wmiss) = rep[i][j - i - 1].as_ref().unwrap();
            if !seen.contains(&def) {
                seen.push(def);
                total += cost;
            }
            total += c.arrange;
            if *wmiss > 0.0 {
                total += c.mismatch * *wmiss;
            }
            if i > 0 {
                total -= c.novelty * nov.get(i).copied().unwrap_or(0.0);
            }
        }
        total
    };
    let mut cur = true_cost(&cuts);
    loop {
        let mut best_move: Option<(f64, Vec<usize>)> = None;
        let mut consider = |cand: Vec<usize>| {
            let v = true_cost(&cand);
            if v < cur - 1e-9 && best_move.as_ref().map_or(true, |b| v < b.0) {
                best_move = Some((v, cand));
            }
        };
        for s in 0..cuts.len() - 1 {
            let (i, j) = (cuts[s], cuts[s + 1]);
            for k in i + 1..j {
                let mut c2 = cuts.clone();
                c2.insert(s + 1, k);
                consider(c2);
            }
            if s + 2 < cuts.len() {
                let mut c2 = cuts.clone();
                c2.remove(s + 1);
                consider(c2);
                let e = cuts[s + 2];
                for k in i + 1..e {
                    if k != j {
                        let mut c2 = cuts.clone();
                        c2[s + 1] = k;
                        consider(c2);
                    }
                }
            }
        }
        match best_move {
            Some((v, c2)) => {
                cur = v;
                cuts = c2;
            }
            None => break,
        }
    }
    let mut defs: Vec<SectionDef> = Vec::new();
    let mut sections = Vec::new();
    let mut mismatches = Vec::new();
    for w in cuts.windows(2) {
        let (i, j) = (w[0], w[1]);
        let (def, _, miss, _) = rep[i][j - i - 1].clone().unwrap();
        let k = match defs.iter().position(|d| *d == def) {
            Some(k) => k,
            None => {
                defs.push(def);
                defs.len() - 1
            }
        };
        sections.push((i, j, k));
        mismatches.push(miss);
    }
    Segmentation { sections, defs, mismatches, cost: cur }
}

#[cfg(test)]
mod tests {
    use super::*;

    const R: u32 = REST;

    fn costs(mismatch: f64) -> SegCosts {
        SegCosts { arrange: 1.0, section: 2.5, mismatch, novelty: 0.5, max_len: 64 }
    }

    #[test]
    fn sections_of_a_song_with_repeats() {
        // multi-arrange's shape: kick 2, kick+hat 2, kick+hat+bass 8, kick 2 (parts: kick, hihat, bass)
        let mut ids = Vec::new();
        for _ in 0..2 {
            ids.push(vec![0, R, R]);
        }
        for _ in 0..2 {
            ids.push(vec![0, 0, R]);
        }
        for _ in 0..8 {
            ids.push(vec![0, 0, 0]);
        }
        for _ in 0..2 {
            ids.push(vec![0, R, R]);
        }
        let s = segment(&ids, &vec![0.0; ids.len() + 1], costs(f64::INFINITY));
        let b: Vec<(usize, usize)> = s.sections.iter().map(|x| (x.0, x.1)).collect();
        assert_eq!(b, vec![(0, 2), (2, 4), (4, 12), (12, 14)]);
        assert_eq!(s.sections[0].2, s.sections[3].2, "intro and outro are one definition");
        assert_eq!(s.defs.len(), 3);
    }

    #[test]
    fn alternations_and_repeated_sections() {
        // A: bass alternates 1 2 for 4 bars; B: 3 for 4 bars; then A again
        let mut ids = Vec::new();
        for sec in [0, 1, 0] {
            for b in 0..4 {
                ids.push(vec![if sec == 0 { 1 + (b % 2) as u32 } else { 3 }]);
            }
        }
        let s = segment(&ids, &vec![0.0; 13], costs(f64::INFINITY));
        assert_eq!(s.sections.len(), 3, "{:?}", s.sections);
        assert_eq!(s.sections[0].2, s.sections[2].2);
        assert_eq!(s.defs[0].parts[0], (2, vec![1, 2]));
    }

    #[test]
    fn a_stray_bar_is_absorbed_when_approximating() {
        let mut ids: Vec<Vec<u32>> = (0..16).map(|_| vec![0]).collect();
        ids[6] = vec![5];
        let exact = segment(&ids, &vec![0.0; 17], costs(f64::INFINITY));
        assert!(exact.sections.len() > 1);
        let approx = segment(&ids, &vec![0.0; 17], costs(3.0));
        assert_eq!(approx.sections.len(), 1);
        assert_eq!(approx.mismatches, vec![1]);
    }

    #[test]
    fn stem_activity_splits_what_bar_types_join() {
        // 24 bars of one bar type; the bass (a fixed activity column) plays in bars 9-16 only, and the drums drop out
        // for one bar (bar 5), a fill
        let ids: Vec<Vec<u32>> = (0..24).map(|b| vec![0, if (8..16).contains(&b) { 2 } else { 0 }, if b == 4 { 0 } else { 2 }]).collect();
        let nov = vec![0.0; 25];
        let joined = segment(&ids.iter().map(|r| vec![r[0]]).collect::<Vec<_>>(), &nov, costs(3.0));
        assert_eq!(joined.sections.len(), 1, "bar types alone: one section {:?}", joined.sections);
        let s = segment_with(&ids, &nov, costs(3.0), &[0.0, 1.0, 1.0]);
        let b: Vec<(usize, usize)> = s.sections.iter().map(|x| (x.0, x.1)).collect();
        assert_eq!(b, vec![(0, 8), (8, 16), (16, 24)], "{:?}", s.sections);
        assert_eq!(s.sections[0].2, s.sections[2].2, "the passages without bass are one section");
        assert_ne!(s.sections[0].2, s.sections[1].2);
        assert_eq!(s.defs[s.sections[1].2].parts[1], (1, vec![2]), "a fixed part has period 1");
        assert_eq!(s.mismatches[0], 1, "the one-bar drum drop is absorbed");
    }

    #[test]
    fn refit_merges_definitions_that_come_out_the_same() {
        // three sections found on one view; on the parts' ids the first and the third are the same
        let seg = Segmentation {
            sections: vec![(0, 2, 0), (2, 4, 1), (4, 6, 2)],
            defs: vec![SectionDef { bars: 2, parts: vec![] }, SectionDef { bars: 2, parts: vec![] }, SectionDef { bars: 2, parts: vec![] }],
            mismatches: vec![0, 0, 0],
            cost: 0.0,
        };
        let ids: Vec<Vec<u32>> = vec![vec![0, R], vec![0, R], vec![0, 1], vec![0, 1], vec![0, R], vec![0, R]];
        let r = refit(&seg, &ids, 3.0);
        assert_eq!(r.sections, vec![(0, 2, 0), (2, 4, 1), (4, 6, 0)]);
        assert_eq!(r.defs.len(), 2);
        assert_eq!(r.mismatches, vec![0, 0, 0]);
    }

    #[test]
    fn clusters_equal_bars() {
        let mk = |a: f32| (0..64).map(|i| a * (i % 7) as f32).collect::<Vec<f32>>();
        let v = vec![mk(1.0), mk(1.0), mk(2.0), mk(1.01), mk(2.0), vec![0.0; 64]];
        let f = BarFeats { v, energy: vec![1.0, 1.0, 1.0, 1.0, 1.0, 0.0] };
        let c = cluster(&f, 0.01, 3.0, 16);
        assert_eq!(c.labels, vec![Some(0), Some(0), Some(1), Some(0), Some(1), None]);
        let nov = novelty(&[&f]);
        assert_eq!(nov.len(), 7);
    }
}
