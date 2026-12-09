//! Tempo and downbeat for audio that need not be a `beatscript` render (docs/ROUNDTRIP.md, section 10).
//!
//! A render starts on a downbeat at frame 0 and is a whole number of bars long, so its grid is read off its
//! length (`recover::grid_candidates`). Other audio has neither: a lead-in, a fade, a tempo with decimals. Here:
//!
//! 1. Onset strength: log band energies of a short-time spectrum (2048 points, 100 frames a second), their
//!    positive differences summed (spectral flux), the local mean removed. The flux below 150 Hz is kept apart
//!    (the kick and the bass): it carries the downbeat more often than the rest.
//! 2. Tempo: the autocorrelation of the onset strength, read as a comb (a beat period explains its multiples
//!    too) under a mild prior around 120 BPM, then refined by fitting one lattice of beats to the whole track
//!    (a constant tempo is what the language can write: tempo curves are not rendered).
//! 3. Downbeat: of the four beat phases, the one where the low band strikes hardest and the spectrum changes
//!    most (chords and parts change on the bar line).
//!
//! Nothing here assumes a render; for a render the result agrees with the length-based grid, and the
//! recovery then prefers the exact one.

use crate::spec::fft;

/// Onset frames per second.
pub const FPS: f64 = 100.0;
const N: usize = 2048;
const NB: usize = 48;

pub struct Onsets {
    /// Samples per onset frame (`sr / FPS`).
    pub hop: usize,
    pub sr: f64,
    /// Full-band spectral flux, local mean removed, rectified.
    pub env: Vec<f32>,
    /// The same below 150 Hz.
    pub low: Vec<f32>,
    /// frames x NB log band energies.
    pub logmag: Vec<f32>,
    pub band_hz: Vec<f64>,
}

impl Onsets {
    pub fn frames(&self) -> usize {
        self.env.len()
    }
    /// The sample a frame stands for (the centre of its window).
    pub fn frame_sample(&self, t: f64) -> f64 {
        t * self.hop as f64 + N as f64 / 2.0
    }
    pub fn sample_frame(&self, s: f64) -> f64 {
        (s - N as f64 / 2.0) / self.hop as f64
    }
}

/// Interleaved stereo s16 to mono f32 in [-1, 1].
pub fn mono(interleaved: &[i16]) -> Vec<f32> {
    interleaved.chunks_exact(2).map(|c| (c[0] as f32 + c[1] as f32) * 0.5 / 32768.0).collect()
}

fn band_edges(sr: f64) -> (Vec<(usize, usize)>, Vec<f64>) {
    let bin = |f: f64| ((f * N as f64 / sr).round() as usize).clamp(1, N / 2);
    let (lo, hi) = (30f64.ln(), 16000f64.min(sr / 2.0 - 100.0).ln());
    let mut edges = Vec::new();
    let mut centres = Vec::new();
    let mut prev = bin(30.0);
    for i in 1..=NB {
        let e = bin((lo + (hi - lo) * i as f64 / NB as f64).exp()).max(prev + 1);
        if e > N / 2 {
            break;
        }
        edges.push((prev, e));
        centres.push((prev + e) as f64 / 2.0 * sr / N as f64);
        prev = e;
    }
    (edges, centres)
}

fn remove_local_mean(x: &[f32], half: usize) -> Vec<f32> {
    let n = x.len();
    let mut pre = vec![0f64; n + 1];
    for i in 0..n {
        pre[i + 1] = pre[i] + x[i] as f64;
    }
    (0..n)
        .map(|i| {
            let (a, b) = (i.saturating_sub(half), (i + half + 1).min(n));
            let m = (pre[b] - pre[a]) / (b - a) as f64;
            (x[i] as f64 - m).max(0.0) as f32
        })
        .collect()
}

/// Onset strength of mono audio.
pub fn onsets(mono: &[f32], sr: f64) -> Onsets {
    let hop = (sr / FPS).round() as usize;
    let (edges, band_hz) = band_edges(sr);
    let nb = edges.len();
    let frames = if mono.len() >= N { (mono.len() - N) / hop + 1 } else { 0 };
    let hann: Vec<f64> = (0..N).map(|i| 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / N as f64).cos()).collect();
    let mut logmag = vec![0f32; frames * nb];
    let (mut re, mut im) = (vec![0f64; N], vec![0f64; N]);
    for f in 0..frames {
        for i in 0..N {
            re[i] = mono[f * hop + i] as f64 * hann[i];
            im[i] = 0.0;
        }
        fft(&mut re, &mut im);
        for (b, (lo, hi)) in edges.iter().enumerate() {
            let e: f64 = (*lo..*hi).map(|k| re[k] * re[k] + im[k] * im[k]).sum::<f64>() / (hi - lo) as f64;
            logmag[f * nb + b] = (1.0 + 100.0 * e).ln() as f32;
        }
    }
    let (mut flux, mut lowf) = (vec![0f32; frames], vec![0f32; frames]);
    for f in 1..frames {
        for b in 0..nb {
            let d = (logmag[f * nb + b] - logmag[(f - 1) * nb + b]).max(0.0);
            flux[f] += d;
            if band_hz[b] < 150.0 {
                lowf[f] += d;
            }
        }
    }
    Onsets { hop, sr, env: remove_local_mean(&flux, 20), low: remove_local_mean(&lowf, 20), logmag, band_hz }
}

fn smooth(x: &[f32], sigma: f64) -> Vec<f32> {
    let r = (sigma * 3.0).ceil() as i64;
    let k: Vec<f64> = (-r..=r).map(|i| (-0.5 * (i as f64 / sigma).powi(2)).exp()).collect();
    let ks: f64 = k.iter().sum();
    (0..x.len() as i64)
        .map(|i| {
            let mut s = 0f64;
            for (j, w) in k.iter().enumerate() {
                let t = i + j as i64 - r;
                if t >= 0 && (t as usize) < x.len() {
                    s += w * x[t as usize] as f64;
                }
            }
            (s / ks) as f32
        })
        .collect()
}

fn interp(x: &[f32], t: f64) -> f64 {
    if t < 0.0 {
        return 0.0;
    }
    let i = t.floor() as usize;
    if i + 1 >= x.len() {
        return 0.0;
    }
    let f = t - i as f64;
    x[i] as f64 * (1.0 - f) + x[i + 1] as f64 * f
}

#[derive(Clone, Debug)]
pub struct Tempo {
    /// Onset frames per beat.
    pub period: f64,
    /// The onset frame of one beat (the lattice's phase).
    pub phase: f64,
    pub bpm: f64,
    /// Mean onset strength on the beats over the mean of all frames: 1 is no beat at all.
    pub contrast: f64,
    pub log: Vec<String>,
}

/// The strength the tracker beats on: full band plus the low band, each scaled to mean 1.
pub(crate) fn beat_signal(o: &Onsets) -> Vec<f32> {
    let m = |v: &[f32]| (v.iter().map(|x| *x as f64).sum::<f64>() / v.len().max(1) as f64).max(1e-12);
    let (me, ml) = (m(&o.env), m(&o.low));
    let e: Vec<f32> = o.env.iter().zip(&o.low).map(|(a, b)| (*a as f64 / me + *b as f64 / ml * 0.5) as f32).collect();
    smooth(&e, 1.0)
}

/// Global tempo and beat phase.
pub fn tempo(o: &Onsets) -> Option<Tempo> {
    let e = beat_signal(o);
    let n = e.len();
    if n < 400 {
        return None;
    }
    let mut log = Vec::new();
    // Autocorrelation up to four periods of the slowest tempo (60 BPM = 100 frames).
    let maxlag = 420.min(n - 1);
    let mean = e.iter().map(|x| *x as f64).sum::<f64>() / n as f64;
    let c: Vec<f64> = e.iter().map(|x| *x as f64 - mean).collect();
    let acf: Vec<f32> = (0..=maxlag)
        .map(|l| ((0..n - l).map(|i| c[i] * c[i + l]).sum::<f64>() / (n - l) as f64) as f32)
        .collect();
    let mut best = (f64::MIN, 0f64);
    let mut p = 60.0 * FPS / 200.0;
    while p <= 60.0 * FPS / 60.0 {
        let s: f64 = (1..=4).map(|m| interp(&acf, m as f64 * p)).sum();
        let bpm = 60.0 * FPS / p;
        let prior = (-0.5 * ((bpm / 120.0).log2() / 1.0).powi(2)).exp();
        let v = s * prior;
        if v > best.0 {
            best = (v, p);
        }
        p += 0.05;
    }
    let p0 = best.1;
    log.push(format!("tempo: autocorrelation comb peaks at {:.2} BPM", 60.0 * FPS / p0));
    // One lattice of beats over the whole track: period within 1.5% of the comb's, every phase.
    let mut top = (f64::MIN, p0, 0.0);
    let mut p = p0 * 0.985;
    while p <= p0 * 1.015 {
        let mut ph = 0.0;
        while ph < p {
            let mut s = 0f64;
            let mut t = ph;
            while t < n as f64 - 1.0 {
                s += interp(&e, t);
                t += p;
            }
            if s > top.0 {
                top = (s, p, ph);
            }
            ph += 0.5;
        }
        p += 0.004;
    }
    let (_, mut period, mut phase) = top;
    // Refine: each beat's own onset peak near the lattice, then a weighted line through them.
    for _ in 0..3 {
        let mut pts: Vec<(f64, f64, f64)> = Vec::new(); // (k, t, w)
        let kmax = ((n as f64 - phase) / period) as i64;
        for k in 0..=kmax {
            let pred = phase + k as f64 * period;
            let (lo, hi) = ((pred - period / 6.0).max(0.0) as usize, ((pred + period / 6.0) as usize).min(n - 1));
            if lo >= hi {
                continue;
            }
            let (mut bt, mut bw) = (pred, 0f64);
            for t in lo..=hi {
                if e[t] as f64 > bw {
                    bw = e[t] as f64;
                    bt = t as f64;
                }
            }
            // sub-frame peak by a parabola through the neighbours
            let i = bt as usize;
            if i > 0 && i + 1 < n {
                let (a, b, c) = (e[i - 1] as f64, e[i] as f64, e[i + 1] as f64);
                let d = a - 2.0 * b + c;
                if d < 0.0 {
                    bt += (0.5 * (a - c) / d).clamp(-0.5, 0.5);
                }
            }
            if (bt - pred).abs() < period / 6.0 {
                pts.push((k as f64, bt, bw));
            }
        }
        // keep the stronger half: weak beats are where the lattice is a guess
        let mut ws: Vec<f64> = pts.iter().map(|p| p.2).collect();
        ws.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let med = ws.get(ws.len() / 2).copied().unwrap_or(0.0);
        let pts: Vec<_> = pts.into_iter().filter(|p| p.2 >= med).collect();
        if pts.len() < 8 {
            break;
        }
        let sw: f64 = pts.iter().map(|p| p.2).sum();
        let mk = pts.iter().map(|p| p.2 * p.0).sum::<f64>() / sw;
        let mt = pts.iter().map(|p| p.2 * p.1).sum::<f64>() / sw;
        let skk = pts.iter().map(|p| p.2 * (p.0 - mk).powi(2)).sum::<f64>();
        let skt = pts.iter().map(|p| p.2 * (p.0 - mk) * (p.1 - mt)).sum::<f64>();
        if skk <= 0.0 {
            break;
        }
        let b = skt / skk;
        if (b / period - 1.0).abs() > 0.01 {
            break;
        }
        period = b;
        phase = mt - b * mk;
        phase = phase.rem_euclid(period);
    }
    let mut bpm = 60.0 * FPS / period;
    // Producers set whole tempos: take the whole number when the fit is that close to it.
    if (bpm - bpm.round()).abs() < 0.03 {
        bpm = bpm.round();
        period = 60.0 * FPS / bpm;
    } else {
        bpm = (bpm * 100.0).round() / 100.0;
        period = 60.0 * FPS / bpm;
    }
    // The phase again for the settled period (the lattice may have moved by a fraction of a frame).
    let mut bestp = (f64::MIN, phase);
    let mut ph = phase - 2.0;
    while ph <= phase + 2.0 {
        let mut s = 0f64;
        let mut t = ph.rem_euclid(period);
        while t < n as f64 - 1.0 {
            s += interp(&e, t);
            t += period;
        }
        if s > bestp.0 {
            bestp = (s, ph.rem_euclid(period));
        }
        ph += 0.1;
    }
    phase = bestp.1;
    let beats = ((n as f64 - phase) / period).floor().max(1.0);
    let contrast = bestp.0 / beats / e.iter().map(|x| *x as f64).sum::<f64>() * n as f64;
    log.push(format!("tempo: {bpm} BPM (lattice fit over {beats} beats, onset contrast {contrast:.2})"));
    Some(Tempo { period, phase, bpm, contrast, log })
}

#[derive(Clone, Debug)]
pub struct Downbeat {
    /// Which of four beat phases is beat 1.
    pub phase4: usize,
    /// The sample of the first downbeat at or after the start (may be 0).
    pub first_sample: f64,
    pub scores: [f64; 4],
}

/// Which of the four beat phases is the downbeat.
pub fn downbeat(o: &Onsets, t: &Tempo) -> Downbeat {
    let n = o.frames();
    let nb = o.band_hz.len();
    let low = smooth(&o.low, 1.0);
    let mut lows = [0f64; 4];
    let mut chg = [0f64; 4];
    let mut cnt = [0f64; 4];
    let mean_vec = |a: f64, b: f64| -> Vec<f64> {
        let (a, b) = (a.max(0.0) as usize, (b.max(0.0) as usize).min(n));
        let mut v = vec![0f64; nb];
        for f in a..b {
            for k in 0..nb {
                v[k] += o.logmag[f * nb + k] as f64;
            }
        }
        let c = (b.saturating_sub(a)).max(1) as f64;
        v.iter_mut().for_each(|x| *x /= c);
        v
    };
    let tonal: Vec<usize> = (0..nb).filter(|k| (80.0..4000.0).contains(&o.band_hz[*k])).collect();
    let cosdist = |a: &[f64], b: &[f64]| {
        let (mut ab, mut aa, mut bb) = (0f64, 0f64, 0f64);
        for k in &tonal {
            ab += a[*k] * b[*k];
            aa += a[*k] * a[*k];
            bb += b[*k] * b[*k];
        }
        if aa <= 0.0 || bb <= 0.0 {
            0.0
        } else {
            1.0 - ab / (aa * bb).sqrt()
        }
    };
    let mut k = 1i64;
    loop {
        let tk = t.phase + k as f64 * t.period;
        if tk + t.period >= n as f64 {
            break;
        }
        let r = (k % 4) as usize;
        let (lo, hi) = ((tk - 2.0).max(0.0) as usize, ((tk + 2.0) as usize).min(n - 1));
        lows[r] += low[lo..=hi].iter().fold(0f32, |m, x| m.max(*x)) as f64;
        let before = mean_vec(tk - t.period, tk);
        let after = mean_vec(tk, tk + t.period);
        chg[r] += cosdist(&before, &after);
        cnt[r] += 1.0;
        k += 1;
    }
    let mut scores = [0f64; 4];
    let ml = lows.iter().sum::<f64>() / 4.0;
    let mc = chg.iter().sum::<f64>() / 4.0;
    for r in 0..4 {
        let c = cnt[r].max(1.0);
        let l = if ml > 0.0 { lows[r] / c / (ml / cnt.iter().sum::<f64>() * 4.0) } else { 1.0 };
        let h = if mc > 0.0 { chg[r] / c / (mc / cnt.iter().sum::<f64>() * 4.0) } else { 1.0 };
        scores[r] = l + h;
    }
    let phase4 = (0..4).max_by(|a, b| scores[*a].partial_cmp(&scores[*b]).unwrap()).unwrap();
    let bar = 4.0 * t.period;
    let mut first = t.phase + phase4 as f64 * t.period;
    // the first downbeat at or after the start, or a few milliseconds before it (an encoder's delay, a sample of
    // silence trimmed): that one is taken as the start
    while first - bar >= o.sample_frame(0.0) - t.period / 8.0 {
        first -= bar;
    }
    let first_sample = o.frame_sample(first).max(0.0);
    Downbeat { phase4, first_sample, scores }
}

/// The evidence the downbeat vote weighed, per beat phase (relative to the tempo's own phase), for the log.
#[derive(Clone, Debug, Default)]
pub struct Vote {
    /// Low-band onsets (the kick), harmonic change (chroma), spectral change: each a fraction above or below the mean
    /// of the four phases.
    pub kick: [f64; 4],
    pub harmony: [f64; 4],
    pub change: [f64; 4],
    /// The backbeat: snare-band onsets on the beats after a phase and three after it, less those on it and two after
    /// it, over all four. Positive for a phase whose second and fourth beats carry the snare or clap.
    pub backbeat: [f64; 4],
    /// Of the passages (16 bars each), the share whose backbeat agrees with the whole track's.
    pub backbeat_agree: f64,
    /// The phases the backbeat allows (all four when it is weak or inconsistent).
    pub allowed: Vec<usize>,
    pub total: [f64; 4],
}

impl Vote {
    pub fn text(&self) -> String {
        let f = |a: &[f64; 4]| format!("[{}]", a.iter().map(|x| format!("{x:+.2}")).collect::<Vec<_>>().join(" "));
        format!(
            "kick {} harmony {} change {} backbeat {} (agrees in {:.0}% of passages; phases allowed {:?}) total {}",
            f(&self.kick),
            f(&self.harmony),
            f(&self.change),
            f(&self.backbeat),
            self.backbeat_agree * 100.0,
            self.allowed,
            f(&self.total)
        )
    }
}

/// Mean 12-bin chroma (80 Hz to 2 kHz) of `mono` over samples [a, b).
fn chroma_of(mono: &[f32], a: f64, b: f64, sr: f64) -> [f64; 12] {
    const CN: usize = 4096;
    let mut out = [0f64; 12];
    let (a, b) = (a.max(0.0) as usize, (b.max(0.0) as usize).min(mono.len()));
    if b < a + CN {
        return out;
    }
    let hann: Vec<f64> = (0..CN).map(|i| 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / CN as f64).cos()).collect();
    let (mut re, mut im) = (vec![0f64; CN], vec![0f64; CN]);
    let mut s = a;
    while s + CN <= b {
        for i in 0..CN {
            re[i] = mono[s + i] as f64 * hann[i];
            im[i] = 0.0;
        }
        fft(&mut re, &mut im);
        for k in 1..CN / 2 {
            let f = k as f64 * sr / CN as f64;
            if (80.0..2000.0).contains(&f) {
                let p = ((12.0 * (f / 440.0).log2()).round() as i64 + 9).rem_euclid(12) as usize;
                out[p] += (re[k] * re[k] + im[k] * im[k]).sqrt();
            }
        }
        s += CN / 2;
    }
    out
}

fn cos_dist(a: &[f64], b: &[f64]) -> f64 {
    let (mut ab, mut aa, mut bb) = (0f64, 0f64, 0f64);
    for (x, y) in a.iter().zip(b) {
        ab += x * y;
        aa += x * x;
        bb += y * y;
    }
    if aa <= 0.0 || bb <= 0.0 {
        0.0
    } else {
        1.0 - ab / (aa * bb).sqrt()
    }
}

fn rel(x: [f64; 4]) -> [f64; 4] {
    let m = x.iter().sum::<f64>() / 4.0;
    if m <= 0.0 {
        return [0.0; 4];
    }
    [x[0] / m - 1.0, x[1] / m - 1.0, x[2] / m - 1.0, x[3] / m - 1.0]
}

/// The downbeat by a vote over cues, from stems where there are any (docs/ROUNDTRIP.md, section 11):
///
/// - the **backbeat**: snare-band (1 to 5 kHz) onsets on beats two and four. In music with a drum kit this is the
///   firmest cue there is, and it is weighed across the whole track passage by passage: when it is clear (a contrast
///   of `BACKBEAT_MIN`) and most passages agree, only the two phases it allows are candidates. A kick on every beat
///   says nothing, and a backbeat alone cannot tell beat one from beat three;
/// - the **kick**: low-band onsets, strongest on beat one where the kick is not on every beat;
/// - **harmonic change**: the chroma of the beat before against the beat after (and two against two): chords and
///   bass notes change on the bar line;
/// - **spectral change** across the beat (`downbeat`'s second cue): parts enter on the bar line.
///
/// `drums` are the onsets of a drum stem, `harm` the mono of the tonal stems (bass and other); without stems the mix
/// stands for both.
pub fn downbeat_vote(mix: &Onsets, t: &Tempo, drums: Option<&Onsets>, harm: &[f32]) -> (Downbeat, Vote) {
    const BACKBEAT_MIN: f64 = 0.08;
    const AGREE_MIN: f64 = 0.7;
    let base = downbeat(mix, t);
    let d = drums.unwrap_or(mix);
    let n = mix.frames().min(d.frames());
    let nb = d.band_hz.len();
    let snare: Vec<usize> = (0..nb).filter(|k| (1000.0..5000.0).contains(&d.band_hz[*k])).collect();
    let low = smooth(&d.low, 1.0);
    let flux_at = |f: usize| -> f64 {
        if f == 0 || f >= d.frames() {
            return 0.0;
        }
        snare.iter().map(|k| (d.logmag[f * nb + k] - d.logmag[(f - 1) * nb + k]).max(0.0) as f64).sum()
    };
    let mut kick = [0f64; 4];
    let mut sn = [0f64; 4];
    let mut cnt = [0f64; 4];
    let mut seg_sn: Vec<[f64; 4]> = Vec::new();
    let mut beats: Vec<(usize, f64)> = Vec::new();
    let mut k = 0i64;
    loop {
        let tk = t.phase + k as f64 * t.period;
        if tk + t.period >= n as f64 {
            break;
        }
        if tk >= 2.0 {
            let r = k.rem_euclid(4) as usize;
            let (lo, hi) = ((tk - 2.0) as usize, ((tk + 2.0) as usize).min(n - 1));
            kick[r] += low[lo..=hi].iter().fold(0f32, |m, x| m.max(*x)) as f64;
            let s = (lo..=hi).map(flux_at).fold(0f64, f64::max);
            sn[r] += s;
            cnt[r] += 1.0;
            let seg = (k / 64) as usize;
            if seg_sn.len() <= seg {
                seg_sn.resize(seg + 1, [0.0; 4]);
            }
            seg_sn[seg][r] += s;
            beats.push((r, tk));
        }
        k += 1;
    }
    for r in 0..4 {
        let c = cnt[r].max(1.0);
        kick[r] /= c;
        sn[r] /= c;
    }
    let bb = |m: &[f64; 4], r: usize| -> f64 {
        let tot: f64 = m.iter().sum();
        if tot <= 0.0 {
            0.0
        } else {
            (m[(r + 1) % 4] + m[(r + 3) % 4] - m[r] - m[(r + 2) % 4]) / tot
        }
    };
    let backbeat = [bb(&sn, 0), bb(&sn, 1), bb(&sn, 2), bb(&sn, 3)];
    // harmonic change at each beat: the beat before against the beat after, and two against two
    let sr = mix.sr;
    let ch: Vec<[f64; 12]> = beats.iter().map(|(_, tk)| chroma_of(harm, mix.frame_sample(*tk), mix.frame_sample(tk + t.period), sr)).collect();
    let mut harmony = [0f64; 4];
    let mut hc = [0f64; 4];
    for i in 2..ch.len().saturating_sub(2) {
        let w1 = cos_dist(&ch[i - 1], &ch[i]);
        let a: Vec<f64> = (0..12).map(|j| ch[i - 2][j] + ch[i - 1][j]).collect();
        let b: Vec<f64> = (0..12).map(|j| ch[i][j] + ch[i + 1][j]).collect();
        let w2 = cos_dist(&a, &b);
        harmony[beats[i].0] += (w1 + w2) / 2.0;
        hc[beats[i].0] += 1.0;
    }
    for r in 0..4 {
        harmony[r] /= hc[r].max(1.0);
    }
    // the base cue's spectral-change part is in its scores with the low band; take it as one
    let change = rel(base.scores);
    let (kick, harmony) = (rel(kick), rel(harmony));
    // the backbeat: which parity, how strong, how consistent
    let best_bb = (0..4).max_by(|a, b| backbeat[*a].partial_cmp(&backbeat[*b]).unwrap()).unwrap();
    let segs: Vec<f64> = seg_sn.iter().filter(|m| m.iter().sum::<f64>() > 0.0).map(|m| bb(m, best_bb)).collect();
    let agree = if segs.is_empty() { 0.0 } else { segs.iter().filter(|x| **x > 0.0).count() as f64 / segs.len() as f64 };
    let allowed: Vec<usize> = if backbeat[best_bb] >= BACKBEAT_MIN && agree >= AGREE_MIN { vec![best_bb, (best_bb + 2) % 4] } else { vec![0, 1, 2, 3] };
    let mut total = [0f64; 4];
    for r in 0..4 {
        total[r] = kick[r] + harmony[r] + change[r] + backbeat[r];
    }
    let phase4 = *allowed.iter().max_by(|a, b| total[**a].partial_cmp(&total[**b]).unwrap()).unwrap();
    let bar = 4.0 * t.period;
    let mut first = t.phase + phase4 as f64 * t.period;
    while first - bar >= mix.sample_frame(0.0) - t.period / 8.0 {
        first -= bar;
    }
    let first_sample = mix.frame_sample(first).max(0.0);
    let vote = Vote { kick, harmony, change, backbeat, backbeat_agree: agree, allowed, total };
    (Downbeat { phase4, first_sample, scores: total }, vote)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A click track: a loud low click on every downbeat, quieter high clicks on the other beats.
    fn clicks(bpm: f64, secs: f64, offset: f64, sr: f64) -> Vec<f32> {
        let n = (secs * sr) as usize;
        let mut x = vec![0f32; n];
        let beat = 60.0 / bpm * sr;
        let mut k = 0;
        loop {
            let s = (offset * sr + k as f64 * beat) as usize;
            if s >= n {
                break;
            }
            let (f, a) = if k % 4 == 0 { (60.0, 0.9) } else { (3000.0, 0.3) };
            for i in 0..(0.08 * sr) as usize {
                if s + i < n {
                    let env = (-(i as f64) / (0.02 * sr)).exp();
                    x[s + i] += (a * env * (2.0 * std::f64::consts::PI * f * i as f64 / sr).sin()) as f32;
                }
            }
            k += 1;
        }
        x
    }

    /// Four on the floor (the same kick on every beat), a noise clap on beats two and four, and a chord that
    /// changes on the bar line: the kick says nothing, the backbeat picks the parity, the chords the bar.
    fn house(bpm: f64, secs: f64, offset: f64, sr: f64) -> Vec<f32> {
        let n = (secs * sr) as usize;
        let mut x = vec![0f32; n];
        let beat = 60.0 / bpm * sr;
        let mut seed = 12345u64;
        let mut noise = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((seed >> 33) as f64 / (1u64 << 31) as f64 - 1.0) as f32
        };
        let chords = [[220.0, 261.6, 329.6], [174.6, 220.0, 261.6], [261.6, 329.6, 392.0], [196.0, 246.9, 293.7]];
        let mut k = 0i64;
        loop {
            let s = (offset * sr + k as f64 * beat) as i64;
            if s >= n as i64 {
                break;
            }
            let bar = k.div_euclid(4);
            let c = chords[bar.rem_euclid(4) as usize];
            for i in 0..beat as i64 {
                let j = s + i;
                if j < 0 || j >= n as i64 {
                    continue;
                }
                let tt = i as f64 / sr;
                let kickv = 0.8 * (-tt / 0.05).exp() * (2.0 * std::f64::consts::PI * 55.0 * tt).sin();
                let pad: f64 = c.iter().map(|f| 0.08 * (2.0 * std::f64::consts::PI * f * (j as f64 / sr)).sin()).sum();
                let clap = if k.rem_euclid(4) % 2 == 1 { 0.5 * (-tt / 0.03).exp() * noise() as f64 } else { 0.0 };
                x[j as usize] += (kickv + pad + clap) as f32;
            }
            k += 1;
        }
        x
    }

    #[test]
    fn backbeat_and_chords_find_the_bar() {
        let sr = 44100.0;
        for (bpm, offset) in [(126.0, 0.0), (126.0, 60.0 / 126.0), (124.0, 2.0 * 60.0 / 124.0 + 0.1), (128.0, 3.0 * 60.0 / 128.0)] {
            let x = house(bpm, 40.0, offset, sr);
            let o = onsets(&x, sr);
            let t = tempo(&o).unwrap();
            assert!((t.bpm - bpm).abs() < 0.05, "bpm {} for {bpm}", t.bpm);
            let (d, v) = downbeat_vote(&o, &t, None, &x);
            let bar = 240.0 / bpm * sr;
            let want = (offset * sr).rem_euclid(bar);
            let err = (d.first_sample - want).abs().min(bar - (d.first_sample - want).abs());
            assert!(err < 0.012 * sr, "downbeat at {} want {want} ({bpm}, {offset}): {}", d.first_sample, v.text());
            assert_eq!(v.allowed.len(), 2, "{}", v.text());
        }
    }

    #[test]
    fn finds_tempo_and_downbeat() {
        let sr = 44100.0;
        for (bpm, offset) in [(126.0, 0.0), (124.0, 0.37), (97.5, 1.1), (140.0, 0.2)] {
            let x = clicks(bpm, 40.0, offset, sr);
            let o = onsets(&x, sr);
            let t = tempo(&o).unwrap();
            assert!((t.bpm - bpm).abs() < 0.05, "bpm {} for {bpm}", t.bpm);
            let d = downbeat(&o, &t);
            let bar = 240.0 / bpm * sr;
            let want = (offset * sr).rem_euclid(bar);
            let err = (d.first_sample - want).abs().min(bar - (d.first_sample - want).abs());
            assert!(err < 0.012 * sr, "downbeat at {} want {want} ({bpm}, {offset}): {:?}", d.first_sample, d.scores);
            // the vote agrees where only the kick marks the bar
            let (d2, v) = downbeat_vote(&o, &t, None, &x);
            let err = (d2.first_sample - want).abs().min(bar - (d2.first_sample - want).abs());
            assert!(err < 0.012 * sr, "vote: downbeat at {} want {want} ({bpm}, {offset}): {}", d2.first_sample, v.text());
        }
    }
}
