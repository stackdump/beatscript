//! The tempo map: per-beat times, a piecewise tempo curve fitted to them, and the bars on that curve
//! (docs/ROUNDTRIP.md, section 15).
//!
//! External audio may drift: a tempo that is one number for the whole track puts the bar lines of a drifting source
//! further off the music the longer it plays. Here:
//!
//! 1. **Beats.** Per-beat times, from a file (`--beats`: one time per line in seconds, a second column 1 on a
//!    downbeat, or a sibling `.downbeats` file of downbeat times; Beat This! (MIT) writes these, run outside the crate
//!    as the stems are) or from the crate's own tracker ([`track`]: a dynamic program over the onset strength, the
//!    tempo of `onset::tempo` as its prior).
//! 2. **Continuity.** Each beat gets an index from a lattice locked to the beats before it ([`index`]): a beat that falls
//!    between two lattice beats (a tracker that flips half a beat in a passage without a kick, or an extra beat) is
//!    an outlier, not a new beat, so the count of beats never slips.
//! 3. **Bar phase.** Which index modulo 4 is beat one: a vote of the file's downbeats over the whole track (a tracker
//!    that marks a downbeat every two beats in a passage adds as much to the phase two beats on as to the true one
//!    there, and nothing elsewhere), or of the audio (`onset::downbeat_vote`).
//! 4. **The curve** ([`fit`]): a tempo that is constant, or linear in beats, between bar lines: the shapes extension F3
//!    writes (`tempo A -> B over K bars`, `at bar N: tempo X`). One constant tempo unless it moves the beats by more
//!    than [`TOL`] (20 ms) somewhere, measured on the median of the residuals of 8 beats in a row, so that a tracker's
//!    jitter never becomes a curve; else segments, split where they must be and merged where they may, then fitted
//!    together on the exact integral of the F3 shapes.
//! 5. **Bars** ([`Map::at`]) on the curve, and a **warp** ([`warp`]) of the audio to a steady grid, a sixteenth at a
//!    time (each step's audio copied from where the step starts in the source, crossfaded: the pitch is kept and every
//!    onset on a step lands on it), so that the rest of the crate stays bar-based.

use std::path::Path;

use crate::onset::{self, Onsets, Tempo};
use crate::wav::Pcm;

/// A segment change is made only where it moves the beat times by more than this, in seconds.
pub const TOL: f64 = 0.020;
/// Beats in the median window that measures a model's systematic deviation (4 bars: a change shorter than that is not
/// worth a tempo line, and a few weak beats at a fade are not a change).
const SMOOTH: usize = 16;
/// A beat further than this share of a beat from the lattice is an outlier (a flip, an extra beat).
const PHASE_TOL: f64 = 0.25;

/// Per-beat times of a track.
#[derive(Clone, Debug)]
pub struct Beats {
    /// Seconds, in order.
    pub times: Vec<f64>,
    /// Which beats are downbeats, when the source says.
    pub down: Option<Vec<bool>>,
    /// How much each beat is to be trusted (1 for a file; the onset strength for the tracker's).
    pub weight: Vec<f64>,
    /// Where the beats came from: `file NAME` or `tracker`.
    pub source: String,
}

fn parse_times(text: &str) -> Vec<(f64, Option<f64>)> {
    let mut out = Vec::new();
    for l in text.lines() {
        let l = l.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = l.split(|c: char| c.is_whitespace() || c == ',').filter(|x| !x.is_empty()).collect();
        let Some(t) = f.first().and_then(|x| x.parse::<f64>().ok()) else { continue };
        out.push((t, f.get(1).and_then(|x| x.parse::<f64>().ok())));
    }
    out
}

/// Read a beats file: one time a line (seconds); a second column marks a downbeat with 1 (a 1/0 flag, or a beat number
/// in the bar as Beat This! writes it). Without a second column, a sibling file of downbeat times is read when there is
/// one (`X.beats.txt` -> `X.downbeats.txt`, or `FILE.downbeats`); each downbeat marks the beat within 70 ms of it.
pub fn read_beats(path: &Path) -> Result<Beats, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut rows = parse_times(&text);
    rows.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    if rows.len() < 8 {
        return Err(format!("{}: fewer than 8 beats", path.display()));
    }
    let times: Vec<f64> = rows.iter().map(|r| r.0).collect();
    let mut down: Option<Vec<bool>> = None;
    if rows.iter().all(|r| r.1.is_some()) {
        down = Some(rows.iter().map(|r| (r.1.unwrap() - 1.0).abs() < 1e-6).collect());
    } else {
        let s = path.to_string_lossy().to_string();
        let mut cands = Vec::new();
        if let Some(i) = s.rfind(".beats") {
            cands.push(format!("{}.downbeats{}", &s[..i], &s[i + 6..]));
        }
        cands.push(format!("{s}.downbeats"));
        if let Some(p) = cands.iter().find(|p| Path::new(p).exists()) {
            let dt = parse_times(&std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}"))?);
            let mut d = vec![false; times.len()];
            for (t, _) in dt {
                let i = times.partition_point(|x| *x < t);
                let near = [i.checked_sub(1), Some(i)].into_iter().flatten().filter(|j| *j < times.len()).min_by(|a, b| (times[*a] - t).abs().partial_cmp(&(times[*b] - t).abs()).unwrap());
                if let Some(j) = near {
                    if (times[j] - t).abs() < 0.07 {
                        d[j] = true;
                    }
                }
            }
            down = Some(d);
        }
    }
    let n = times.len();
    Ok(Beats { times, down, weight: vec![1.0; n], source: format!("file {}", path.file_name().map_or(String::new(), |f| f.to_string_lossy().to_string())) })
}

/// The crate's own per-beat times: a dynamic program over the onset strength (each beat's onset, less a cost for an
/// interval that is not the tempo's period, as in Ellis's beat tracker), the global tempo as its prior. A tempo that
/// moves by a few percent is followed; a passage with no onsets keeps the period.
pub fn track(o: &Onsets, t: &Tempo) -> Beats {
    let e = onset::beat_signal(o);
    let n = e.len();
    let p = t.period;
    if n < 8 || p <= 1.0 {
        return Beats { times: Vec::new(), down: None, weight: Vec::new(), source: "tracker".into() };
    }
    let mean = e.iter().map(|x| *x as f64).sum::<f64>() / n as f64;
    let sd = (e.iter().map(|x| (*x as f64 - mean).powi(2)).sum::<f64>() / n as f64).sqrt().max(1e-9);
    let z: Vec<f64> = e.iter().map(|x| *x as f64 / sd).collect();
    const TIGHT: f64 = 100.0;
    let (lo, hi) = (((0.6 * p).round() as usize).max(1), (1.6 * p).round() as usize);
    let mut score = vec![0f64; n];
    let mut back = vec![usize::MAX; n];
    for i in 0..n {
        let mut best = f64::MIN;
        let mut arg = usize::MAX;
        if i >= lo {
            for j in i.saturating_sub(hi)..=i - lo {
                let c = score[j] - TIGHT * (((i - j) as f64 / p).ln()).powi(2);
                if c > best {
                    best = c;
                    arg = j;
                }
            }
        }
        if arg != usize::MAX && best > 0.0 {
            score[i] = z[i] + best;
            back[i] = arg;
        } else {
            score[i] = z[i];
        }
    }
    // the last beat: the best score within the last period
    let from = n.saturating_sub(p.ceil() as usize + 1);
    let mut i = (from..n).max_by(|a, b| score[*a].partial_cmp(&score[*b]).unwrap()).unwrap();
    let mut frames = vec![i];
    while back[i] != usize::MAX {
        i = back[i];
        frames.push(i);
    }
    frames.reverse();
    let mut ws: Vec<f64> = frames.iter().map(|f| e[*f] as f64).collect();
    let mut sorted = ws.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let med = sorted[sorted.len() / 2].max(1e-9);
    ws.iter_mut().for_each(|w| *w = (*w / med).min(1.0));
    let times: Vec<f64> = frames
        .iter()
        .map(|f| {
            let i = *f;
            let mut bt = i as f64;
            if i > 0 && i + 1 < n {
                let (a, b, c) = (e[i - 1] as f64, e[i] as f64, e[i + 1] as f64);
                let d = a - 2.0 * b + c;
                if d < 0.0 {
                    bt += (0.5 * (a - c) / d).clamp(-0.5, 0.5);
                }
            }
            o.frame_sample(bt) / o.sr
        })
        .collect();
    Beats { times, down: None, weight: ws, source: "tracker".into() }
}

/// Beats with an index each (beat continuity) and whether each is on the lattice.
#[derive(Clone, Debug)]
pub struct Indexed {
    pub k: Vec<i64>,
    pub t: Vec<f64>,
    /// 0 for an outlier (off the lattice by more than a quarter beat), else the beat's weight.
    pub w: Vec<f64>,
    pub down: Option<Vec<bool>>,
    /// The median beat period, seconds.
    pub period: f64,
    pub outliers: usize,
}

fn median(v: &mut [f64]) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[v.len() / 2]
}

/// A weighted line `t = a + b k` through points.
fn line(pts: &[(f64, f64, f64)]) -> Option<(f64, f64)> {
    let sw: f64 = pts.iter().map(|p| p.2).sum();
    if sw <= 0.0 {
        return None;
    }
    let mk = pts.iter().map(|p| p.2 * p.0).sum::<f64>() / sw;
    let mt = pts.iter().map(|p| p.2 * p.1).sum::<f64>() / sw;
    let skk: f64 = pts.iter().map(|p| p.2 * (p.0 - mk).powi(2)).sum();
    let skt: f64 = pts.iter().map(|p| p.2 * (p.0 - mk) * (p.1 - mt)).sum();
    if skk <= 0.0 {
        return None;
    }
    let b = skt / skk;
    Some((mt - b * mk, b))
}

/// Give every beat an index, following a lattice fitted to the last beats that were on it: a beat within a quarter
/// beat of the lattice takes its index and moves the lattice; one further off (a half-beat flip, an extra beat) takes
/// the nearest index and is an outlier; a gap of several beats counts them. Two beats on one index keep the one nearer
/// the lattice.
pub fn index(b: &Beats) -> Option<Indexed> {
    let n = b.times.len();
    if n < 8 {
        return None;
    }
    let mut d: Vec<f64> = b.times.windows(2).map(|w| w[1] - w[0]).filter(|x| *x > 0.2 && *x < 2.0).collect();
    let p0 = median(&mut d);
    if p0 <= 0.0 {
        return None;
    }
    // the anchor: the first beat whose next three intervals are each within 10% of the median period
    let start = (0..n.saturating_sub(3)).find(|i| (0..3).all(|j| ((b.times[i + j + 1] - b.times[i + j]) / p0 - 1.0).abs() < 0.1)).unwrap_or(0);
    let mut k = vec![0i64; n];
    let mut w = vec![0f64; n];
    let mut on = vec![false; n];
    // forward from the anchor, then backward from it
    for dir in [1i64, -1] {
        let mut hist: Vec<(f64, f64, f64)> = vec![(0.0, b.times[start], 1.0)];
        k[start] = 0;
        on[start] = true;
        w[start] = b.weight[start];
        let mut i = start as i64 + dir;
        while i >= 0 && (i as usize) < n {
            let iu = i as usize;
            // the lattice: a line through the last 8 beats on it (the period alone while there are fewer than 3)
            let recent: Vec<(f64, f64, f64)> = hist.iter().rev().take(8).copied().collect();
            let (a, per) = if recent.len() >= 3 {
                line(&recent).unwrap_or((recent[0].1 - recent[0].0 * p0, p0))
            } else {
                (recent[0].1 - recent[0].0 * p0, p0)
            };
            let per = if per.abs() < 0.2 * p0 || per.abs() > 2.0 * p0 { p0 } else { per };
            let x = (b.times[iu] - a) / per;
            let kk = x.round();
            let frac = (x - kk).abs();
            k[iu] = kk as i64;
            if frac <= PHASE_TOL {
                on[iu] = true;
                w[iu] = b.weight[iu];
                hist.push((kk, b.times[iu], 1.0));
            }
            i += dir;
        }
    }
    // two beats on one index: keep the one on the lattice / nearer the neighbours' line
    let mut keep = vec![true; n];
    for i in 1..n {
        if k[i] == k[i - 1] {
            let drop = if on[i] && !on[i - 1] {
                i - 1
            } else if on[i - 1] && !on[i] {
                i
            } else if b.weight[i] > b.weight[i - 1] {
                i - 1
            } else {
                i
            };
            keep[drop] = false;
        }
    }
    let mut out = Indexed { k: Vec::new(), t: Vec::new(), w: Vec::new(), down: b.down.as_ref().map(|_| Vec::new()), period: p0, outliers: 0 };
    for i in 0..n {
        if !keep[i] {
            continue;
        }
        out.k.push(k[i]);
        out.t.push(b.times[i]);
        out.w.push(if on[i] { w[i].max(1e-3) } else { 0.0 });
        if let (Some(dd), Some(src)) = (out.down.as_mut(), b.down.as_ref()) {
            dd.push(src[i]);
        }
        if !on[i] {
            out.outliers += 1;
        }
    }
    Some(out)
}

/// The bar phase the file's downbeats vote for: counts of downbeats on the lattice per index modulo 4, and the
/// winner (None when the file has none, or when two phases two beats apart are within 20% of each other: a tracker
/// marking every other beat in places; the audio decides then, among `Some(allowed)`).
pub fn vote_downbeats(ix: &Indexed) -> (Option<usize>, [f64; 4], Vec<usize>) {
    let mut c = [0f64; 4];
    let Some(d) = &ix.down else { return (None, c, vec![0, 1, 2, 3]) };
    for i in 0..ix.k.len() {
        if d[i] && ix.w[i] > 0.0 {
            c[ix.k[i].rem_euclid(4) as usize] += 1.0;
        }
    }
    let r = (0..4).max_by(|a, b| c[*a].partial_cmp(&c[*b]).unwrap()).unwrap();
    if c[r] <= 0.0 {
        return (None, c, vec![0, 1, 2, 3]);
    }
    let r2 = (r + 2) % 4;
    if c[r2] >= 0.8 * c[r] {
        return (None, c, vec![r.min(r2), r.max(r2)]);
    }
    (Some(r), c, vec![r])
}

/// One piece of the curve: from bar `bar` for `bars` bars, the tempo linear in beats from `from` to `to` (equal for a
/// constant). The last piece holds its `to` after its end.
#[derive(Clone, Debug, PartialEq)]
pub struct Seg {
    pub bar: u32,
    pub bars: u32,
    pub from: f64,
    pub to: f64,
}

impl Seg {
    pub fn is_ramp(&self) -> bool {
        (self.to - self.from).abs() > 1e-9
    }
    /// Seconds over the first `u` beats of the piece (exact: `60 L / (b - a) ln(1 + (b - a) u / (a L))`).
    fn secs(&self, u: f64) -> f64 {
        let l = self.bars as f64 * 4.0;
        let (a, b) = (self.from, self.to);
        if (b - a).abs() < 1e-9 * a {
            return 60.0 * u / a;
        }
        let u = u.min(l);
        60.0 * l / (b - a) * (1.0 + (b - a) * u / (a * l)).ln()
    }
    fn bpm(&self, u: f64) -> f64 {
        let l = self.bars as f64 * 4.0;
        self.from + (self.to - self.from) * (u / l).clamp(0.0, 1.0)
    }
}

/// A tempo map: bar 0 (the first downbeat) at `origin` seconds of the input, the curve in bars from there.
#[derive(Clone, Debug)]
pub struct Map {
    pub origin: f64,
    pub segs: Vec<Seg>,
    /// Whole bars from bar 0 to the end of the input.
    pub nbars: usize,
    /// Which beat index modulo 4 is beat one (for the record).
    pub phase4: usize,
    pub source: String,
    /// Beats used, outliers among them, the rms of the residuals and the largest smoothed residual (ms).
    pub beats: usize,
    pub outliers: usize,
    pub rms_ms: f64,
    pub dev_ms: f64,
}

impl Map {
    pub fn constant(bpm: f64, origin: f64, nbars: usize, source: &str) -> Map {
        Map { origin, segs: vec![Seg { bar: 0, bars: nbars.max(1) as u32, from: bpm, to: bpm }], nbars, phase4: 0, source: source.into(), beats: 0, outliers: 0, rms_ms: 0.0, dev_ms: 0.0 }
    }
    pub fn is_constant(&self) -> bool {
        self.segs.iter().all(|s| !s.is_ramp() && (s.from - self.segs[0].from).abs() < 1e-9)
    }
    pub fn constant_bpm(&self) -> Option<f64> {
        self.is_constant().then(|| self.segs[0].from)
    }
    /// Seconds from bar 0 to bar `x` (fractional; before bar 0 at the first tempo, after the last piece at its end).
    pub fn secs(&self, x: f64) -> f64 {
        let first = &self.segs[0];
        if x <= 0.0 {
            return x * 240.0 / first.from;
        }
        let mut s = 0.0;
        for (i, g) in self.segs.iter().enumerate() {
            let last = i + 1 == self.segs.len();
            let end = (g.bar + g.bars) as f64;
            if x <= end || last {
                let u = (x - g.bar as f64) * 4.0;
                if last && u > g.bars as f64 * 4.0 {
                    return s + g.secs(g.bars as f64 * 4.0) + (u - g.bars as f64 * 4.0) * 60.0 / g.to;
                }
                return s + g.secs(u);
            }
            s += g.secs(g.bars as f64 * 4.0);
        }
        s
    }
    /// Seconds of the input at bar `x`.
    pub fn at(&self, x: f64) -> f64 {
        self.origin + self.secs(x)
    }
    pub fn bpm_at(&self, x: f64) -> f64 {
        for (i, g) in self.segs.iter().enumerate() {
            if x < (g.bar + g.bars) as f64 || i + 1 == self.segs.len() {
                return g.bpm((x - g.bar as f64) * 4.0);
            }
        }
        self.segs[0].from
    }
    /// The bar (fractional) at `secs` seconds after bar 0.
    pub fn bar_at(&self, secs: f64) -> f64 {
        let (mut lo, mut hi) = (-4.0, self.nbars as f64 + 64.0);
        while self.secs(hi) < secs {
            hi *= 2.0;
        }
        for _ in 0..100 {
            let m = 0.5 * (lo + hi);
            if self.secs(m) < secs {
                lo = m;
            } else {
                hi = m;
            }
        }
        0.5 * (lo + hi)
    }
    /// The tempo a steady grid of the same bars over the same seconds has.
    pub fn mean_bpm(&self) -> f64 {
        let n = self.nbars.max(1) as f64;
        240.0 * n / self.secs(n)
    }
    /// The F3 lines that say the curve: the first (`tempo A` or `tempo A -> B over K bars`), then one timed line
    /// (`at bar N: tempo ...`) per piece that changes the tempo.
    pub fn lines(&self) -> Vec<String> {
        let t = crate::model::tempo_text;
        let mut out = Vec::new();
        let mut held: Option<f64> = None;
        for g in &self.segs {
            let body = if g.is_ramp() { format!("tempo {} -> {} over {} bars", t(g.from), t(g.to), g.bars) } else { format!("tempo {}", t(g.from)) };
            if g.bar == 0 {
                out.push(body);
            } else if g.is_ramp() || held.map_or(true, |h| (h - g.from).abs() > 0.005) {
                out.push(format!("at bar {}: {body}", g.bar));
            }
            held = Some(g.to);
        }
        out
    }
    pub fn text(&self) -> String {
        if let Some(b) = self.constant_bpm() {
            return format!("constant {} bpm from {:.3} s ({} beats from {}, {} off the lattice, residual rms {:.1} ms, largest smoothed {:.1} ms)", crate::model::tempo_text(b), self.origin, self.beats, self.source, self.outliers, self.rms_ms, self.dev_ms);
        }
        format!(
            "{} pieces from {:.3} s: {} ({} beats from {}, {} off the lattice, residual rms {:.1} ms, largest smoothed {:.1} ms)",
            self.segs.len(),
            self.origin,
            self.segs.iter().map(|g| if g.is_ramp() { format!("bars {}-{} {:.2}->{:.2}", g.bar, g.bar + g.bars, g.from, g.to) } else { format!("bars {}-{} {:.2}", g.bar, g.bar + g.bars, g.from) }).collect::<Vec<_>>().join(", "),
            self.beats,
            self.source,
            self.outliers,
            self.rms_ms,
            self.dev_ms
        )
    }
    pub fn json(&self) -> String {
        let segs: Vec<String> = self.segs.iter().map(|g| format!("{{\"bar\":{},\"bars\":{},\"from\":{:.4},\"to\":{:.4}}}", g.bar, g.bars, g.from, g.to)).collect();
        format!(
            "{{\"constant\":{},\"origin_s\":{:.4},\"bars\":{},\"segments\":[{}],\"lines\":[{}],\"source\":\"{}\",\"beats\":{},\"outliers\":{},\"residual_rms_ms\":{:.2},\"largest_smoothed_ms\":{:.2}}}",
            self.is_constant(),
            self.origin,
            self.nbars,
            segs.join(","),
            self.lines().iter().map(|l| format!("\"{l}\"")).collect::<Vec<_>>().join(","),
            self.source.replace('"', "'"),
            self.beats,
            self.outliers,
            self.rms_ms,
            self.dev_ms
        )
    }
}

/// The points a curve is fitted to: (bar, seconds, weight), inliers only.
type Pts = Vec<(f64, f64, f64)>;

/// The largest |median of `SMOOTH` consecutive residuals| and the rms (weighted) of the residuals of `pred` on `pts`.
/// A window of weak beats (their mean weight under a half: a fade, a passage without onsets, where a tracker's beats
/// wander) does not count.
fn deviation(pts: &[(f64, f64, f64)], pred: impl Fn(f64) -> f64) -> (f64, f64) {
    let r: Vec<f64> = pts.iter().map(|p| p.1 - pred(p.0)).collect();
    let sw: f64 = pts.iter().map(|p| p.2).sum::<f64>().max(1e-12);
    let rms = (pts.iter().zip(&r).map(|(p, x)| p.2 * x * x).sum::<f64>() / sw).sqrt();
    if r.len() < SMOOTH {
        let mut v = r.clone();
        return (median(&mut v).abs(), rms);
    }
    let mut dev = 0f64;
    for i in 0..=r.len() - SMOOTH {
        if pts[i..i + SMOOTH].iter().map(|p| p.2).sum::<f64>() < 0.5 * SMOOTH as f64 {
            continue;
        }
        let mut v = r[i..i + SMOOTH].to_vec();
        dev = dev.max(median(&mut v).abs());
    }
    (dev, rms)
}

/// Weighted least squares of `t` on a polynomial in `u` (beats from `x0`): degree 1 is a constant tempo, 2 a tempo that
/// moves (a linear tempo in beats is nearly a linear period over a few percent). Returns the predictor.
fn poly_fit(pts: &[(f64, f64, f64)], x0: f64, deg: usize) -> Option<Vec<f64>> {
    let m = deg + 1;
    let mut g = vec![vec![0f64; m]; m];
    let mut r = vec![0f64; m];
    for p in pts {
        let u = (p.0 - x0) * 4.0;
        let basis: Vec<f64> = (0..m).map(|j| u.powi(j as i32)).collect();
        for a in 0..m {
            r[a] += p.2 * basis[a] * p.1;
            for b in 0..m {
                g[a][b] += p.2 * basis[a] * basis[b];
            }
        }
    }
    if g[m - 1][m - 1] <= 0.0 || pts.len() < m + 1 {
        return None;
    }
    Some(solve(&g, &r))
}

fn solve(g: &[Vec<f64>], r: &[f64]) -> Vec<f64> {
    let n = r.len();
    let mut m: Vec<Vec<f64>> = (0..n).map(|i| { let mut row = g[i].clone(); row[i] += 1e-12 * g[i][i].abs().max(1e-30); row.push(r[i]); row }).collect();
    for i in 0..n {
        let p = (i..n).max_by(|a, b| m[*a][i].abs().partial_cmp(&m[*b][i].abs()).unwrap()).unwrap();
        m.swap(i, p);
        let d = m[i][i];
        if d.abs() < 1e-300 {
            continue;
        }
        for row in 0..n {
            if row != i {
                let f = m[row][i] / d;
                if f != 0.0 {
                    for c in i..=n {
                        let x = m[i][c];
                        m[row][c] -= f * x;
                    }
                }
            }
        }
    }
    (0..n).map(|i| if m[i][i].abs() < 1e-300 { 0.0 } else { m[i][n] / m[i][i] }).collect()
}

fn eval_poly(c: &[f64], u: f64) -> f64 {
    c.iter().enumerate().map(|(j, x)| x * u.powi(j as i32)).sum()
}

fn pts_in(pts: &[(f64, f64, f64)], a: f64, b: f64) -> Pts {
    pts.iter().filter(|p| p.0 >= a - 1e-9 && p.0 < b - 1e-9).copied().collect()
}

/// The simplest model of the points in bars [a, b) that stays within `TOL`: Some(false) a constant, Some(true) a ramp,
/// None neither; with its weighted sum of squared residuals.
fn simplest(pts: &[(f64, f64, f64)], a: u32, b: u32) -> (Option<bool>, f64) {
    let p = pts_in(pts, a as f64, b as f64);
    if p.len() < 4 {
        return (Some(false), 0.0);
    }
    let mut last = f64::MAX;
    for (deg, ramp) in [(1usize, false), (2, true)] {
        if let Some(c) = poly_fit(&p, a as f64, deg) {
            let (dev, rms) = deviation(&p, |x| eval_poly(&c, (x - a as f64) * 4.0));
            let sse = rms * rms * p.len() as f64;
            last = sse;
            if dev <= TOL {
                return (Some(ramp), sse);
            }
        }
    }
    (None, last)
}

/// Pieces of bars [a, b): the simplest model if one fits, else the best split (at least 2 bars a side), recursively.
fn split(pts: &[(f64, f64, f64)], a: u32, b: u32, out: &mut Vec<(u32, u32, bool)>) {
    let (m, _) = simplest(pts, a, b);
    if let Some(r) = m {
        out.push((a, b, r));
        return;
    }
    if b - a < 4 {
        out.push((a, b, true));
        return;
    }
    let mut best = (f64::MAX, a + 2);
    for c in a + 2..=b - 2 {
        let cost = simplest(pts, a, c).1 + simplest(pts, c, b).1;
        if cost < best.0 {
            best = (cost, c);
        }
    }
    split(pts, a, best.1, out);
    split(pts, best.1, b, out);
}

/// The beats' seconds predicted by a map's parameters: origin, then per piece `from` (and `to` for a ramp).
fn map_of(params: &[f64], shape: &[(u32, u32, bool)]) -> Map {
    let mut segs = Vec::new();
    let mut i = 1;
    for (a, b, ramp) in shape {
        let from = params[i];
        i += 1;
        let to = if *ramp {
            i += 1;
            params[i - 1]
        } else {
            from
        };
        segs.push(Seg { bar: *a, bars: b - a, from, to });
    }
    Map { origin: params[0], segs, nbars: 0, phase4: 0, source: String::new(), beats: 0, outliers: 0, rms_ms: 0.0, dev_ms: 0.0 }
}

/// Fit the pieces' tempos and the origin together, on the exact integral (Gauss-Newton, numeric derivatives, weights
/// that give a residual over 10 ms less say).
fn joint(pts: &[(f64, f64, f64)], shape: &[(u32, u32, bool)], init: &[f64]) -> Vec<f64> {
    joint_by(pts, shape, init, &|x: &[f64]| x.to_vec())
}

/// [`joint`] over reduced parameters that `expand` turns into a map's (origin, then per piece `from`, `to`).
fn joint_by(pts: &[(f64, f64, f64)], shape: &[(u32, u32, bool)], init: &[f64], expand: &dyn Fn(&[f64]) -> Vec<f64>) -> Vec<f64> {
    let mut x = init.to_vec();
    let np = x.len();
    for _ in 0..12 {
        let m = map_of(&expand(&x), shape);
        let res: Vec<f64> = pts.iter().map(|p| p.1 - m.at(p.0)).collect();
        let w: Vec<f64> = pts.iter().zip(&res).map(|(p, r)| p.2 * (0.010 / r.abs().max(0.010))).collect();
        let mut jac = vec![vec![0f64; np]; pts.len()];
        for j in 0..np {
            let h = if j == 0 { 1e-4 } else { 1e-4 * x[j].abs().max(1.0) };
            let mut xp = x.clone();
            xp[j] += h;
            let mp = map_of(&expand(&xp), shape);
            for (i, p) in pts.iter().enumerate() {
                jac[i][j] = (mp.at(p.0) - m.at(p.0)) / h;
            }
        }
        let mut g = vec![vec![0f64; np]; np];
        let mut r = vec![0f64; np];
        for i in 0..pts.len() {
            for a in 0..np {
                r[a] += w[i] * jac[i][a] * res[i];
                for b in 0..np {
                    g[a][b] += w[i] * jac[i][a] * jac[i][b];
                }
            }
        }
        let dx = solve(&g, &r);
        let mut step = 0f64;
        for j in 0..np {
            x[j] += dx[j];
            step = step.max(if j == 0 { dx[j].abs() * 1000.0 } else { dx[j].abs() });
        }
        for v in x.iter_mut().skip(1) {
            *v = v.clamp(40.0, 300.0);
        }
        if step < 1e-5 {
            break;
        }
    }
    x
}

/// A continuous curve's tempo knots: per piece, the knots its start and end tempos are (a constant's are one knot); a
/// ramp starts on the tempo before it and the piece after a ramp starts on the ramp's end. Two constants meet with a
/// step (their own knots). Returns the pairs and the number of knots.
fn knots(shape: &[(u32, u32, bool)]) -> (Vec<(usize, usize)>, usize) {
    let mut out: Vec<(usize, usize)> = Vec::new();
    let mut n = 0usize;
    for (k, (_, _, ramp)) in shape.iter().enumerate() {
        let s = if k > 0 && (*ramp || shape[k - 1].2) {
            out[k - 1].1
        } else {
            n += 1;
            n - 1
        };
        let e = if *ramp {
            n += 1;
            n - 1
        } else {
            s
        };
        out.push((s, e));
    }
    (out, n)
}

/// A continuous curve's map parameters from its origin and knots.
fn expand_tied(shape: &[(u32, u32, bool)], red: &[f64]) -> Vec<f64> {
    let (ks, _) = knots(shape);
    let mut x = vec![red[0]];
    for ((_, _, ramp), (s, e)) in shape.iter().zip(&ks) {
        x.push(red[1 + s]);
        if *ramp {
            x.push(red[1 + e]);
        }
    }
    x
}

/// The origin and knots nearest a map's parameters: a knot a constant piece is on takes that piece's tempo, else the
/// mean of the ramp ends on it.
fn reduce_tied(shape: &[(u32, u32, bool)], x: &[f64]) -> Vec<f64> {
    let (ks, n) = knots(shape);
    let (mut sum, mut cnt, mut fixed) = (vec![0f64; n], vec![0f64; n], vec![None; n]);
    let mut i = 1;
    for ((_, _, ramp), (s, e)) in shape.iter().zip(&ks) {
        if *ramp {
            sum[*s] += x[i];
            cnt[*s] += 1.0;
            sum[*e] += x[i + 1];
            cnt[*e] += 1.0;
            i += 2;
        } else {
            fixed[*s].get_or_insert(x[i]);
            i += 1;
        }
    }
    let mut red = vec![x[0]];
    red.extend((0..n).map(|k| fixed[k].unwrap_or(sum[k] / cnt[k].max(1.0))));
    red
}

/// [`joint`] with the curve held continuous at every ramp's ends (the map's parameters in, and out).
fn joint_tied(pts: &[(f64, f64, f64)], shape: &[(u32, u32, bool)], init: &[f64]) -> Vec<f64> {
    let red = joint_by(pts, shape, &reduce_tied(shape, init), &|r: &[f64]| expand_tied(shape, r));
    expand_tied(shape, &red)
}

/// Move each boundary between pieces to where the joint fit is best, within 2 bars of where it is: one boundary at a
/// time, or (a continuous curve with at most 3 boundaries, whose ramp's two ends move together) all at once.
fn refine(pts: &[(f64, f64, f64)], shape: &mut Vec<(u32, u32, bool)>, x: &mut Vec<f64>, tied: bool) {
    let fit_shape = |sh: &[(u32, u32, bool)], init: &[f64]| if tied { joint_tied(pts, sh, init) } else { joint(pts, sh, init) };
    let nb = shape.len().saturating_sub(1);
    if tied && (1..=3).contains(&nb) {
        let base: Vec<u32> = shape[..nb].iter().map(|g| g.1).collect();
        let mut best = (sse(pts, x, shape), shape.clone(), x.clone());
        for code in 0..5usize.pow(nb as u32) {
            let mut sh = shape.clone();
            let mut c = code;
            for (i, b0) in base.iter().enumerate() {
                let b = *b0 as i64 + (c % 5) as i64 - 2;
                c /= 5;
                sh[i].1 = b.max(0) as u32;
                sh[i + 1].0 = b.max(0) as u32;
            }
            if sh.iter().any(|g| g.1 <= g.0) || sh == *shape {
                continue;
            }
            let xs = fit_shape(&sh, x);
            let e = sse(pts, &xs, &sh);
            if e < best.0 * 0.999 {
                best = (e, sh, xs);
            }
        }
        *shape = best.1;
        *x = best.2;
        return;
    }
    for _ in 0..3 {
        let mut moved = false;
        for i in 0..shape.len().saturating_sub(1) {
            let cur = shape[i].1;
            let mut best = (sse(pts, x, shape), cur, x.clone());
            for c in cur.saturating_sub(2)..=cur + 2 {
                if c == cur || c <= shape[i].0 || c >= shape[i + 1].1 {
                    continue;
                }
                let mut sh = shape.clone();
                sh[i].1 = c;
                sh[i + 1].0 = c;
                let xs = fit_shape(&sh, x);
                let e = sse(pts, &xs, &sh);
                if e < best.0 * 0.999 {
                    best = (e, c, xs);
                }
            }
            if best.1 != cur {
                shape[i].1 = best.1;
                shape[i + 1].0 = best.1;
                *x = best.2;
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
}

/// The weighted sum of squared residuals of a map's parameters.
fn sse(pts: &[(f64, f64, f64)], x: &[f64], shape: &[(u32, u32, bool)]) -> f64 {
    let m = map_of(x, shape);
    pts.iter().map(|p| p.2 * (p.1 - m.at(p.0)).powi(2)).sum()
}

/// The points of the indexed beats on the bar axis, bar 0 at the index `k0`.
pub fn points(ix: &Indexed, k0: i64) -> Pts {
    (0..ix.k.len()).filter(|i| ix.w[*i] > 0.0).map(|i| ((ix.k[i] - k0) as f64 / 4.0, ix.t[i], ix.w[i])).collect()
}

/// The first downbeat: the index of phase `phase4` (modulo 4) whose time is at or after the start, or a few
/// milliseconds before it (an encoder's delay), extrapolating the first beats' period backwards.
pub fn first_downbeat(ix: &Indexed, phase4: usize) -> i64 {
    let pts: Vec<(f64, f64, f64)> = (0..ix.k.len()).filter(|i| ix.w[*i] > 0.0).take(16).map(|i| (ix.k[i] as f64, ix.t[i], 1.0)).collect();
    let (a, b) = line(&pts).unwrap_or((ix.t[0] - ix.k[0] as f64 * ix.period, ix.period));
    let kmin = ix.k[0] - 8;
    let mut k = kmin + ((phase4 as i64 - kmin).rem_euclid(4));
    while a + b * (k as f64) < -b / 8.0 {
        k += 4;
    }
    k
}

/// Snap a tempo to the whole number when that moves the beats by less than 10 ms over `secs` seconds, else to 2 decimals.
fn snap(bpm: f64, secs: f64) -> f64 {
    let r = bpm.round();
    if (r - bpm).abs() / bpm * secs < 0.010 {
        return r;
    }
    (bpm * 100.0).round() / 100.0
}

/// Fit the curve to indexed beats with bar 0 at index `k0`, over `nbars` bars: one constant tempo unless that moves
/// the beats by more than `TOL` somewhere; else constant and linear pieces between bar lines.
pub fn fit(ix: &Indexed, k0: i64, phase4: usize, nbars_hint: Option<usize>, source: &str) -> Map {
    let pts = points(ix, k0);
    let last_bar = pts.iter().map(|p| p.0).fold(0.0f64, f64::max).ceil().max(1.0) as u32;
    let nb = nbars_hint.map_or(last_bar, |n| n as u32).max(1);
    // the whole as one constant first
    let p_all: Pts = pts.iter().filter(|p| p.0 >= -1.0).copied().collect();
    let lin = poly_fit(&p_all, 0.0, 1);
    let mut shape: Vec<(u32, u32, bool)> = vec![(0, nb, false)];
    let constant_ok = lin.as_ref().map_or(true, |c| deviation(&p_all, |x| eval_poly(c, x * 4.0)).0 <= TOL);
    if !constant_ok {
        let inside: Pts = pts.iter().filter(|p| p.0 >= 0.0).copied().collect();
        let mut s = Vec::new();
        split(&inside, 0, last_bar.min(nb).max(2), &mut s);
        // merge neighbours that one model fits
        loop {
            let mut merged = false;
            for i in 0..s.len().saturating_sub(1) {
                let (a, _, _) = s[i];
                let (_, b, _) = s[i + 1];
                if let (Some(r), _) = simplest(&inside, a, b) {
                    s[i] = (a, b, r);
                    s.remove(i + 1);
                    merged = true;
                    break;
                }
            }
            if !merged {
                break;
            }
        }
        if let Some(l) = s.last_mut() {
            l.1 = nb.max(l.0 + 1);
        }
        shape = s;
    }
    // initial parameters from the line's period
    let per = lin.as_ref().map_or(ix.period, |c| c[1].max(1e-3));
    let mut init = vec![lin.as_ref().map_or(ix.t[0], |c| c[0])];
    for (a, b, ramp) in &shape {
        let p = pts_in(&pts, *a as f64, *b as f64);
        let bp = poly_fit(&p, *a as f64, 1).map_or(per, |c| c[1].max(1e-3));
        init.push(60.0 / bp);
        if *ramp {
            init.push(60.0 / bp);
        }
    }
    let mut x = joint(&pts, &shape, &init);
    // each boundary between pieces where the joint fit is best, within 2 bars of where the split put it
    refine(&pts, &mut shape, &mut x, false);
    // simplify: a ramp whose ends are within a hair is a constant; neighbouring constants within a hair are one; and
    // a piece whose removal still keeps every beat within TOL goes
    for _ in 0..4 {
        let m = map_of(&x, &shape);
        let mut changed = false;
        let mut s2: Vec<(u32, u32, bool)> = Vec::new();
        for (i, g) in m.segs.iter().enumerate() {
            let ramp = shape[i].2 && (g.to - g.from).abs() / g.from > 1e-4;
            changed |= ramp != shape[i].2;
            if let Some(prev) = s2.last_mut() {
                let pm = &m.segs[i - 1];
                if !ramp && !prev.2 && (pm.to - g.from).abs() / g.from < 2e-4 {
                    prev.1 = shape[i].1;
                    changed = true;
                    continue;
                }
            }
            s2.push((shape[i].0, shape[i].1, ramp));
        }
        if !changed {
            break;
        }
        let m2 = map_of(&x, &shape);
        let mut init = vec![m2.origin];
        for (a, b, ramp) in &s2 {
            let mid = 0.5 * (*a + *b) as f64;
            init.push(m2.bpm_at(*a as f64));
            if *ramp {
                init.push(m2.bpm_at(*b as f64));
            } else {
                *init.last_mut().unwrap() = m2.bpm_at(mid);
            }
        }
        shape = s2;
        x = joint(&pts, &shape, &init);
    }
    // a curve that never moves a bar line more than TOL from the best single tempo is that tempo: a local bump a few
    // milliseconds over TOL (a passage where the tracker's beats sit late) is jitter, not a tempo change
    if shape.len() > 1 || shape[0].2 {
        let one = [(0u32, nb, false)];
        let m = map_of(&x, &shape);
        let xc = joint(&pts, &one, &[m.origin, 240.0 * nb as f64 / m.secs(nb as f64).max(1e-6)]);
        let mc = map_of(&xc, &one);
        let apart = (0..=nb).map(|b| (m.at(b as f64) - mc.at(b as f64)).abs()).fold(0f64, f64::max);
        if apart <= TOL {
            shape = one.to_vec();
            x = xc;
        }
    }
    // a curve without a jump at a ramp's ends (the ramp from the tempo before it to the tempo after it), if it stays
    // within TOL: fewer numbers, and a tracker's few late beats near a ramp's end do not bend its ends away from the
    // tempos either side
    let mut tied = false;
    if shape.iter().any(|g| g.2) {
        let mut sh = shape.clone();
        let mut xt = joint_tied(&pts, &sh, &x);
        refine(&pts, &mut sh, &mut xt, true);
        let mt = map_of(&xt, &sh);
        if deviation(&pts, |b| mt.at(b)).0 <= TOL {
            shape = sh;
            x = xt;
            tied = true;
        }
    }
    // the numbers the program writes: whole where that costs under 10 ms over the piece, else 2 decimals (a continuous
    // curve keeps its knots shared); then the origin again
    {
        let m = map_of(&x, &shape);
        let mut i = 1;
        for (k, g) in m.segs.iter().enumerate() {
            let secs = m.secs((g.bar + g.bars) as f64) - m.secs(g.bar as f64);
            let span = if k + 1 == m.segs.len() { m.secs(nb as f64) - m.secs(g.bar as f64) } else { secs };
            x[i] = snap(g.from, span.max(secs));
            i += 1;
            if shape[k].2 {
                x[i] = snap(g.to, span.max(secs) / 2.0);
                i += 1;
            }
        }
        if tied {
            x = expand_tied(&shape, &reduce_tied(&shape, &x));
        }
        let m = map_of(&x, &shape);
        let sw: f64 = pts.iter().map(|p| p.2).sum::<f64>().max(1e-12);
        let off = pts.iter().map(|p| p.2 * (p.1 - m.at(p.0))).sum::<f64>() / sw;
        x[0] += off;
    }
    let mut m = map_of(&x, &shape);
    let (dev, rms) = deviation(&pts, |b| m.at(b));
    m.nbars = nb as usize;
    m.phase4 = phase4;
    m.source = source.into();
    m.beats = ix.k.len();
    m.outliers = ix.outliers;
    m.rms_ms = rms * 1000.0;
    m.dev_ms = dev * 1000.0;
    m
}

/// For diagnosis (`beatscript-round tempomap --dump`): per inlier beat, its bar, seconds, weight, residual about the map,
/// residual about the best single tempo, and the median of `SMOOTH` such residuals from it (milliseconds).
pub fn residual_table(ix: &Indexed, k0: i64, m: &Map) -> String {
    let pts = points(ix, k0);
    let lin = poly_fit(&pts, 0.0, 1).unwrap_or(vec![m.origin, 0.0]);
    let rc: Vec<f64> = pts.iter().map(|p| p.1 - eval_poly(&lin, p.0 * 4.0)).collect();
    let mut out = String::from("bar secs weight res_map_ms res_const_ms smoothed_const_ms\n");
    for (i, p) in pts.iter().enumerate() {
        let sm = if i + SMOOTH <= rc.len() { median(&mut rc[i..i + SMOOTH].to_vec()) * 1000.0 } else { f64::NAN };
        out += &format!("{:.2} {:.4} {:.2} {:.1} {:.1} {:.1}\n", p.0, p.1, p.2, (p.1 - m.at(p.0)) * 1000.0, rc[i] * 1000.0, sm);
    }
    out
}

/// A map from a beats file alone (no audio): the bar phase its downbeats vote (else phase 0), and the map fitted on it.
pub fn map_of_beats(b: &Beats) -> Option<(Indexed, i64, Map)> {
    let ix = index(b)?;
    let (ph, _, _) = vote_downbeats(&ix);
    let ph = ph.unwrap_or(0);
    let k0 = first_downbeat(&ix, ph);
    let m = fit(&ix, k0, ph, None, &b.source);
    Some((ix, k0, m))
}

/// Whole bars from bar 0 to `secs` seconds (the input's length).
pub fn whole_bars(m: &Map, secs: f64) -> usize {
    let mut n = 0usize;
    while m.at((n + 1) as f64) <= secs + 1e-9 {
        n += 1;
        if n > 100_000 {
            break;
        }
    }
    n
}

/// Warp `pcm` so that bar `b` of `m` starts at `x0 + b * bf` frames (a steady grid), a sixteenth at a time: each step's
/// frames are copied from where the step starts in the input (a whole-frame shift, no resampling: the pitch is kept and
/// an onset on the step lands on it), the steps joined by a raised-cosine crossfade of `XF` frames that ends before the
/// next step's own audio could sound early. Before bar 0 and after the last bar the input is copied as it is.
pub fn warp(pcm: &Pcm, m: &Map, bf: f64, x0: usize) -> Pcm {
    const XF: i64 = 96;
    let sr = pcm.sr as f64;
    let src_n = pcm.frames() as i64;
    let steps = m.nbars * 16;
    // shift of each step: source frame minus output frame at the step's start; then the lead (step -1) and the tail
    let o_at = |s: usize| x0 as f64 + s as f64 * bf / 16.0;
    let mut shift: Vec<i64> = (0..=steps).map(|s| (m.at(s as f64 / 16.0) * sr - o_at(s)).round() as i64).collect();
    let lead_shift = (m.origin * sr).round() as i64 - x0 as i64;
    shift.insert(0, lead_shift);
    // boundaries: copy j (j = 0 the lead, j = s + 1 step s, j = steps + 1 the tail) covers [bd[j] - XF, bd[j + 1])
    let out_n = (o_at(steps).round() as i64 + (src_n - (m.at(m.nbars as f64) * sr).round() as i64).max(0)).max(0);
    let mut bd: Vec<i64> = vec![i64::MIN / 4];
    for s in 0..=steps {
        let o = o_at(s).round() as i64;
        let delta = shift[s + 1] - shift[s];
        bd.push(o + delta.min(0));
    }
    bd.push(i64::MAX / 4);
    let mut acc = vec![0f32; out_n as usize * 2];
    let get = |f: i64, c: usize| -> f32 {
        if f < 0 || f >= src_n {
            0.0
        } else {
            pcm.samples[f as usize * 2 + c] as f32
        }
    };
    for j in 0..shift.len() {
        let (a, b) = ((bd[j] - XF).max(0), bd[j + 1].min(out_n));
        let sh = shift[j];
        for o in a..b {
            let mut w = 1.0f32;
            if j > 0 && o < bd[j] {
                let x = (o - (bd[j] - XF)) as f32 / XF as f32;
                w *= 0.5 - 0.5 * (std::f32::consts::PI * x).cos();
            }
            if j + 1 < shift.len() && o >= bd[j + 1] - XF {
                let x = (o - (bd[j + 1] - XF)) as f32 / XF as f32;
                w *= 0.5 + 0.5 * (std::f32::consts::PI * x).cos();
            }
            if w <= 0.0 {
                continue;
            }
            for c in 0..2 {
                acc[o as usize * 2 + c] += w * get(o + sh, c);
            }
        }
    }
    Pcm { sr: pcm.sr, samples: acc.into_iter().map(|v| v.round().clamp(-32768.0, 32767.0) as i16).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn beats_of(m: &Map, from_bar: f64, to_bar: f64) -> Vec<f64> {
        let mut out = Vec::new();
        let mut x = from_bar;
        while x < to_bar {
            out.push(m.at(x));
            x += 0.25;
        }
        out
    }

    fn truth(segs: Vec<Seg>, origin: f64) -> Map {
        let n = segs.iter().map(|s| s.bar + s.bars).max().unwrap() as usize;
        let mut m = Map::constant(120.0, origin, n, "truth");
        m.segs = segs;
        m
    }

    fn jitter(v: &mut [f64], amp: f64) {
        let mut s = 7u64;
        for x in v.iter_mut() {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            *x += amp * (((s >> 33) as f64 / (1u64 << 31) as f64) - 1.0);
        }
    }

    fn recover(times: Vec<f64>, down: Option<Vec<bool>>) -> Map {
        let n = times.len();
        let b = Beats { times, down, weight: vec![1.0; n], source: "test".into() };
        let ix = index(&b).unwrap();
        let (ph, _, _) = vote_downbeats(&ix);
        let ph = ph.unwrap_or(0);
        let k0 = first_downbeat(&ix, ph);
        fit(&ix, k0, ph, None, "test")
    }

    #[test]
    fn steady_beats_are_one_tempo() {
        let t = truth(vec![Seg { bar: 0, bars: 64, from: 124.0, to: 124.0 }], 0.37);
        let mut b = beats_of(&t, 0.0, 64.0);
        jitter(&mut b, 0.008);
        let m = recover(b, None);
        assert!(m.is_constant(), "{}", m.text());
        assert_eq!(m.constant_bpm(), Some(124.0), "{}", m.text());
        assert!((m.origin - 0.37).abs() < 0.005, "{}", m.text());
    }

    #[test]
    fn a_ramp_and_a_step_are_found() {
        let t = truth(
            vec![Seg { bar: 0, bars: 8, from: 120.0, to: 120.0 }, Seg { bar: 8, bars: 8, from: 120.0, to: 132.0 }, Seg { bar: 16, bars: 8, from: 132.0, to: 132.0 }, Seg { bar: 24, bars: 8, from: 128.0, to: 128.0 }],
            0.5,
        );
        let mut b = beats_of(&t, 0.0, 32.0);
        jitter(&mut b, 0.006);
        let down: Vec<bool> = (0..b.len()).map(|i| i % 4 == 0).collect();
        let m = recover(b, Some(down));
        assert!(!m.is_constant());
        for x in 0..32 {
            let (a, w) = (m.bpm_at(x as f64 + 0.5), t.bpm_at(x as f64 + 0.5));
            assert!((a / w - 1.0).abs() < 0.005, "bar {x}: {a} against {w}: {}", m.text());
            assert!((m.at(x as f64) - t.at(x as f64)).abs() < 0.030, "bar line {x}: {}", m.text());
        }
        let lines = m.lines();
        assert_eq!(lines[0], "tempo 120", "{lines:?}");
        assert!(lines.iter().any(|l| l.starts_with("at bar 8: tempo 120 -> 132 over 8 bars")), "{lines:?}");
        assert!(lines.iter().any(|l| l == "at bar 24: tempo 128"), "{lines:?}");
    }

    #[test]
    fn a_local_bump_is_not_a_curve() {
        // a steady track whose tracker sits 24 ms late through one passage of 6 bars, with frame jitter elsewhere
        let t = truth(vec![Seg { bar: 0, bars: 160, from: 128.0, to: 128.0 }], 0.3);
        let mut b = beats_of(&t, 0.0, 160.0);
        jitter(&mut b, 0.010);
        for x in b[380..404].iter_mut() {
            *x += 0.024;
        }
        let down: Vec<bool> = (0..b.len()).map(|i| i % 4 == 0).collect();
        let m = recover(b, Some(down));
        assert!(m.is_constant(), "{}", m.text());
        assert_eq!(m.constant_bpm(), Some(128.0), "{}", m.text());
    }

    #[test]
    fn a_ramp_from_frame_quantized_beats_stays_continuous() {
        // a tracker that reports beats on 20 ms frames (Beat This!'s 50 fps), a few of them late near the ramp's end
        let t = truth(vec![Seg { bar: 0, bars: 8, from: 120.0, to: 120.0 }, Seg { bar: 8, bars: 8, from: 120.0, to: 132.0 }, Seg { bar: 16, bars: 16, from: 132.0, to: 132.0 }], 0.0);
        let mut b = beats_of(&t, 0.0, 32.0);
        for x in b.iter_mut() {
            *x = (*x / 0.02).round() * 0.02 + 0.02;
        }
        for (i, d) in [(56usize, 0.012), (57, 0.010), (59, 0.026), (60, 0.008)] {
            b[i] += d;
        }
        let down: Vec<bool> = (0..b.len()).map(|i| i % 4 == 0).collect();
        let m = recover(b, Some(down));
        let lines = m.lines();
        assert_eq!(lines, vec!["tempo 120".to_string(), "at bar 8: tempo 120 -> 132 over 8 bars".to_string()], "{}", m.text());
        for x in 0..32 {
            let (a, w) = (m.bpm_at(x as f64 + 0.5), t.bpm_at(x as f64 + 0.5));
            assert!((a / w - 1.0).abs() < 0.005, "bar {x}: {a} against {w}: {}", m.text());
        }
    }

    #[test]
    fn flips_and_spurious_downbeats_do_not_move_the_bars() {
        let t = truth(vec![Seg { bar: 0, bars: 48, from: 128.0, to: 128.0 }], 1.1);
        let mut b = beats_of(&t, 0.0, 48.0);
        // bars 10-13: the tracker on the off-beats (half a beat late); bars 30-33: a downbeat every two beats
        let half = 60.0 / 128.0 / 2.0;
        let mut down: Vec<bool> = (0..b.len()).map(|i| i % 4 == 1).collect();
        for i in 40..56 {
            b[i] += half;
        }
        for i in 120..136 {
            down[i] = i % 2 == 1;
        }
        // an extra beat and a missing one
        b.insert(90, b[89] + 0.13);
        down.insert(90, false);
        b.remove(150);
        down.remove(150);
        let m = recover(b, Some(down));
        assert!(m.is_constant(), "{}", m.text());
        assert_eq!(m.constant_bpm(), Some(128.0));
        assert_eq!(m.phase4, 1);
        // bar 0 is the first downbeat at or after the start: beat 1 of the file
        assert!((m.origin - (1.1 + 60.0 / 128.0)).abs() < 0.005, "{}", m.text());
        assert!(m.outliers >= 14, "{}", m.text());
    }

    #[test]
    fn the_map_is_the_program_s() {
        // the exact integral of a linear ramp in beats, against a sum of small steps
        let g = Seg { bar: 0, bars: 4, from: 100.0, to: 130.0 };
        let mut s = 0.0;
        let n = 160000;
        for i in 0..n {
            let u = (i as f64 + 0.5) / n as f64 * 16.0;
            s += 16.0 / n as f64 * 60.0 / g.bpm(u);
        }
        assert!((g.secs(16.0) - s).abs() < 1e-6);
        let m = truth(vec![Seg { bar: 0, bars: 4, from: 100.0, to: 130.0 }, Seg { bar: 4, bars: 4, from: 130.0, to: 130.0 }], 0.0);
        for x in [0.3, 2.0, 4.0, 6.5, 9.0] {
            assert!((m.bar_at(m.secs(x)) - x).abs() < 1e-9);
        }
    }

    #[test]
    fn warp_keeps_steady_audio() {
        // a steady map at the grid's tempo: the warp is the identity
        let sr = 44100u32;
        let samples: Vec<i16> = (0..sr as usize * 2 * 9).map(|i| ((i as f64 * 0.01).sin() * 8000.0) as i16).collect();
        let pcm = Pcm { sr, samples };
        let m = Map::constant(120.0, 0.25, 4, "t");
        let bf = 2.0 * sr as f64;
        let w = warp(&pcm, &m, bf, (0.25 * sr as f64) as usize);
        assert_eq!(w.samples.len(), pcm.samples.len());
        let maxd = w.samples.iter().zip(&pcm.samples).map(|(a, b)| (*a as i32 - *b as i32).abs()).max().unwrap();
        assert!(maxd <= 1, "{maxd}");
    }

    #[test]
    fn warp_puts_clicks_on_the_grid() {
        // clicks on the beats of a ramp land on a steady grid's beats
        let sr = 44100u32;
        let m = truth(vec![Seg { bar: 0, bars: 4, from: 110.0, to: 130.0 }, Seg { bar: 4, bars: 4, from: 130.0, to: 130.0 }], 0.2);
        let n = ((m.at(8.0) + 0.5) * sr as f64) as usize;
        let mut samples = vec![0i16; n * 2];
        for k in 0..32 {
            let s = (m.at(k as f64 / 4.0) * sr as f64).round() as usize;
            for c in 0..2 {
                samples[(s + 3) * 2 + c] = 20000;
            }
        }
        let pcm = Pcm { sr, samples };
        let bf = 240.0 / 120.0 * sr as f64;
        let x0 = (0.2 * sr as f64) as usize;
        let w = warp(&pcm, &m, bf, x0);
        for k in 0..32 {
            let want = x0 + (k as f64 * bf / 4.0).round() as usize + 3;
            let got = (want.saturating_sub(40)..want + 40).max_by_key(|i| w.samples[i * 2].abs()).unwrap();
            assert!((got as i64 - want as i64).abs() <= 1, "beat {k}: {got} against {want}");
            assert!(w.samples[got * 2] > 15000);
        }
    }
}
