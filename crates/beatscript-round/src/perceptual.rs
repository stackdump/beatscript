//! A perceptual score, for audio that is not a `beatscript` render (L0 and L1 are then out of reach; docs/ROUNDTRIP.md
//! section 1). Three numbers in [0, 1], each blind to the overall level:
//!
//! - `spec`: the Pearson correlation of the two log band-energy spectrograms (48 bands, 100 frames a second), each
//!   band's mean over the segment removed: what changes when, in which band.
//! - `onset`: the F-measure of the onsets, matched within 50 ms.
//! - `chroma`: the mean cosine of the 12-bin chroma (80 Hz to 2 kHz), frame by frame.
//!
//! `mean()` is their mean. These are the crate's own numbers; they are not calibrated against listeners.

use crate::onset::{onsets, Onsets, FPS};
use crate::spec::fft;

pub struct Features {
    o: Onsets,
    /// frames (at CHROMA_FPS) x 12
    chroma: Vec<f32>,
    energy: Vec<f32>,
}

const CN: usize = 8192;
const CHROMA_FPS: f64 = 25.0;

impl Features {
    pub fn of(mono: &[f32], sr: f64) -> Features {
        let o = onsets(mono, sr);
        let hop = (sr / CHROMA_FPS).round() as usize;
        let frames = if mono.len() >= CN { (mono.len() - CN) / hop + 1 } else { 0 };
        let hann: Vec<f64> = (0..CN).map(|i| 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / CN as f64).cos()).collect();
        let pc: Vec<Option<usize>> = (0..CN / 2)
            .map(|k| {
                let f = k as f64 * sr / CN as f64;
                if (80.0..2000.0).contains(&f) {
                    Some(((12.0 * (f / 440.0).log2()).round() as i64 + 9).rem_euclid(12) as usize)
                } else {
                    None
                }
            })
            .collect();
        let mut chroma = vec![0f32; frames * 12];
        let mut energy = vec![0f32; frames];
        let (mut re, mut im) = (vec![0f64; CN], vec![0f64; CN]);
        for f in 0..frames {
            for i in 0..CN {
                re[i] = mono[f * hop + i] as f64 * hann[i];
                im[i] = 0.0;
            }
            fft(&mut re, &mut im);
            for k in 0..CN / 2 {
                if let Some(p) = pc[k] {
                    let m = (re[k] * re[k] + im[k] * im[k]).sqrt();
                    chroma[f * 12 + p] += m as f32;
                    energy[f] += m as f32;
                }
            }
        }
        Features { o, chroma, energy }
    }

    pub fn sr(&self) -> f64 {
        self.o.sr
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Scores {
    pub spec: f64,
    pub onset: f64,
    pub chroma: f64,
}

impl Scores {
    pub fn mean(&self) -> f64 {
        (self.spec + self.onset + self.chroma) / 3.0
    }
    pub fn text(&self) -> String {
        format!("{:.2} (spectral {:.2}, onset F {:.2}, chroma {:.2})", self.mean(), self.spec, self.onset, self.chroma)
    }
}

fn peaks(env: &[f32]) -> Vec<usize> {
    let n = env.len();
    if n == 0 {
        return Vec::new();
    }
    let max = env.iter().cloned().fold(0f32, f32::max);
    let mean = env.iter().map(|x| *x as f64).sum::<f64>() / n as f64;
    let sd = (env.iter().map(|x| (*x as f64 - mean).powi(2)).sum::<f64>() / n as f64).sqrt();
    let thr = (mean + 0.5 * sd).max(0.1 * max as f64) as f32;
    let mut out = Vec::new();
    let mut last: i64 = -100;
    for t in 0..n {
        let (lo, hi) = (t.saturating_sub(3), (t + 4).min(n));
        if env[t] >= thr && env[t] == env[lo..hi].iter().cloned().fold(0f32, f32::max) && t as i64 - last > 3 {
            out.push(t);
            last = t as i64;
        }
    }
    out
}

/// Score the audio's samples [a0, a1) against the render's [b0, b1) (sample indices into the mono signals the
/// features were made from).
pub fn score(fa: &Features, fb: &Features, a0: f64, a1: f64, b0: f64, b1: f64) -> Scores {
    let len = (a1 - a0).min(b1 - b0);
    // spectral
    let to_f = |o: &Onsets, s: f64| o.sample_frame(s).round().max(0.0) as usize;
    let (fa0, fb0) = (to_f(&fa.o, a0), to_f(&fb.o, b0));
    let nf = ((len / fa.o.hop as f64) as usize).min(fa.o.frames().saturating_sub(fa0)).min(fb.o.frames().saturating_sub(fb0));
    let nb = fa.o.band_hz.len();
    let spec = if nf < 4 {
        0.0
    } else {
        let (mut ma, mut mb) = (vec![0f64; nb], vec![0f64; nb]);
        for t in 0..nf {
            for k in 0..nb {
                ma[k] += fa.o.logmag[(fa0 + t) * nb + k] as f64;
                mb[k] += fb.o.logmag[(fb0 + t) * nb + k] as f64;
            }
        }
        ma.iter_mut().for_each(|x| *x /= nf as f64);
        mb.iter_mut().for_each(|x| *x /= nf as f64);
        let (mut ab, mut aa, mut bb) = (0f64, 0f64, 0f64);
        for t in 0..nf {
            for k in 0..nb {
                let x = fa.o.logmag[(fa0 + t) * nb + k] as f64 - ma[k];
                let y = fb.o.logmag[(fb0 + t) * nb + k] as f64 - mb[k];
                ab += x * y;
                aa += x * x;
                bb += y * y;
            }
        }
        if aa > 0.0 && bb > 0.0 {
            (ab / (aa * bb).sqrt()).max(0.0)
        } else {
            0.0
        }
    };
    // onsets
    let pa = peaks(&fa.o.env[fa0.min(fa.o.frames())..(fa0 + nf).min(fa.o.frames())]);
    let pb = peaks(&fb.o.env[fb0.min(fb.o.frames())..(fb0 + nf).min(fb.o.frames())]);
    let onset = if pa.is_empty() && pb.is_empty() {
        1.0
    } else if pa.is_empty() || pb.is_empty() {
        0.0
    } else {
        let tol = (0.05 * FPS) as i64;
        let mut used = vec![false; pb.len()];
        let mut hit = 0;
        for a in &pa {
            if let Some(j) = (0..pb.len()).filter(|j| !used[*j] && (pb[*j] as i64 - *a as i64).abs() <= tol).min_by_key(|j| (pb[*j] as i64 - *a as i64).abs()) {
                used[j] = true;
                hit += 1;
            }
        }
        let (p, r) = (hit as f64 / pb.len() as f64, hit as f64 / pa.len() as f64);
        if p + r > 0.0 {
            2.0 * p * r / (p + r)
        } else {
            0.0
        }
    };
    // chroma
    let hop = fa.sr() / CHROMA_FPS;
    let cf = |s: f64| ((s - CN as f64 / 2.0) / hop).round().max(0.0) as usize;
    let (ca0, cb0) = (cf(a0), cf(b0));
    let nc = ((len / hop) as usize).min(fa.energy.len().saturating_sub(ca0)).min(fb.energy.len().saturating_sub(cb0));
    let emax_a = fa.energy.iter().cloned().fold(0f32, f32::max);
    let emax_b = fb.energy.iter().cloned().fold(0f32, f32::max);
    let (mut cs, mut cn) = (0f64, 0f64);
    for t in 0..nc {
        let (ia, ib) = (ca0 + t, cb0 + t);
        if fa.energy[ia] < 1e-3 * emax_a || fb.energy[ib] < 1e-3 * emax_b {
            continue;
        }
        let (mut ab, mut aa, mut bb) = (0f64, 0f64, 0f64);
        for k in 0..12 {
            let (x, y) = (fa.chroma[ia * 12 + k] as f64, fb.chroma[ib * 12 + k] as f64);
            ab += x * y;
            aa += x * x;
            bb += y * y;
        }
        if aa > 0.0 && bb > 0.0 {
            cs += ab / (aa * bb).sqrt();
            cn += 1.0;
        }
    }
    let chroma = if cn > 0.0 { cs / cn } else { 0.0 };
    Scores { spec, onset, chroma }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(f: f64, secs: f64, sr: f64, pulse: f64) -> Vec<f32> {
        (0..(secs * sr) as usize)
            .map(|i| {
                let t = i as f64 / sr;
                let env = (-(t % pulse) * 20.0).exp();
                ((2.0 * std::f64::consts::PI * f * t).sin() * env * 0.5) as f32
            })
            .collect()
    }

    #[test]
    fn self_scores_high_and_other_scores_lower() {
        let sr = 44100.0;
        let a = tone(220.0, 6.0, sr, 0.5);
        let b = tone(311.0, 6.0, sr, 0.37);
        let (fa, fb) = (Features::of(&a, sr), Features::of(&b, sr));
        let n = a.len() as f64;
        let same = score(&fa, &fa, 0.0, n, 0.0, n);
        assert!(same.mean() > 0.99, "{same:?}");
        let diff = score(&fa, &fb, 0.0, n, 0.0, n);
        assert!(diff.mean() < 0.6, "{diff:?}");
        // level-blind
        let quiet: Vec<f32> = a.iter().map(|x| x * 0.25).collect();
        let q = score(&fa, &Features::of(&quiet, sr), 0.0, n, 0.0, n);
        assert!(q.mean() > 0.9, "{q:?}");
    }
}

/// The captain's scorer (`score.py`, docs/ROUNDTRIP.md section 13), ported: what the crate keeps or refuses is judged by
/// the same four terms the round trip is judged by. At 44.1 kHz with a 4096-point FFT and a hop of 1024 (the scorer's
/// 2048 and 512 at 22.05 kHz: the same time and frequency resolution), nothing above 11025 Hz:
///
/// - `spec`: log-mel (64 bands, Slaney, floored 80 dB under the original's loudest) correlation, half over the whole
///   section and half the mean of the frame-by-frame correlations (every second frame);
/// - `tim`: the long-term spectrum agreement `exp(-mean |dB| / 6)` of the two log-mel means: **level-aware**;
/// - `rhy`: the correlation of onset envelopes in three bands (20-200 Hz, 200 Hz-2 kHz, 2-11 kHz), each band's power
///   `log1p(p / mean * 100)`, half-wave rectified difference, mean over the bands;
/// - `harm`: the mean frame-wise chroma cosine (a frame where either side is silent counts 0), an 8192-point STFT
///   chroma from 55 Hz to 4 kHz every second frame, where the scorer uses a CQT chroma.
///
/// `s()` is their mean, each clipped to [0, 1], as the scorer's `S`. Before scoring, the render is shifted by the lag
/// (at most half a second) that best aligns the summed onset envelopes, as the scorer does.
pub mod judge {
    use crate::spec::fft;

    pub const SR: f64 = 44100.0;
    pub const N: usize = 4096;
    pub const HOP: usize = 1024;
    const CN: usize = 8192;
    const MELS: usize = 64;

    #[derive(Clone)]
    pub struct JFeat {
        /// frames x MELS, dB (power)
        pub mel: Vec<f32>,
        /// 3 bands x frames
        pub ons: [Vec<f32>; 3],
        /// frames/2 x 12 (every second frame)
        pub chroma: Vec<f32>,
        pub frames: usize,
        pub max_db: f32,
    }

    fn hz_to_mel(f: f64) -> f64 {
        let (f_sp, min_log_hz) = (200.0 / 3.0, 1000.0);
        let min_log_mel = min_log_hz / f_sp;
        let logstep = 6.4f64.ln() / 27.0;
        if f >= min_log_hz {
            min_log_mel + (f / min_log_hz).ln() / logstep
        } else {
            f / f_sp
        }
    }
    fn mel_to_hz(m: f64) -> f64 {
        let (f_sp, min_log_hz) = (200.0 / 3.0, 1000.0);
        let min_log_mel = min_log_hz / f_sp;
        let logstep = 6.4f64.ln() / 27.0;
        if m >= min_log_mel {
            min_log_hz * (logstep * (m - min_log_mel)).exp()
        } else {
            f_sp * m
        }
    }

    /// librosa's `filters.mel(sr=22050, n_fft=2048, n_mels=64)` (Slaney scale and norm), on this FFT's bins.
    fn mel_bank() -> Vec<Vec<(usize, f32)>> {
        let fmax = 11025.0;
        let (m0, m1) = (hz_to_mel(0.0), hz_to_mel(fmax));
        let pts: Vec<f64> = (0..MELS + 2).map(|i| mel_to_hz(m0 + (m1 - m0) * i as f64 / (MELS + 1) as f64)).collect();
        (0..MELS)
            .map(|m| {
                let (lo, c, hi) = (pts[m], pts[m + 1], pts[m + 2]);
                let enorm = 2.0 / (hi - lo);
                (0..=N / 2)
                    .filter_map(|k| {
                        let f = k as f64 * SR / N as f64;
                        let w = ((f - lo) / (c - lo)).min((hi - f) / (hi - c)).max(0.0) * enorm;
                        if w > 0.0 {
                            Some((k, w as f32))
                        } else {
                            None
                        }
                    })
                    .collect()
            })
            .collect()
    }

    /// The power spectra of two real frames by one complex FFT.
    fn two_power(a: &[f64], b: &[f64], re: &mut [f64], im: &mut [f64], pa: &mut [f64], pb: &mut [f64]) {
        let n = re.len();
        re.copy_from_slice(a);
        im.copy_from_slice(b);
        fft(re, im);
        for k in 0..=n / 2 {
            let j = (n - k) % n;
            let (xr, xi) = ((re[k] + re[j]) * 0.5, (im[k] - im[j]) * 0.5);
            let (yr, yi) = ((im[k] + im[j]) * 0.5, -(re[k] - re[j]) * 0.5);
            pa[k] = xr * xr + xi * xi;
            pb[k] = yr * yr + yi * yi;
        }
    }

    /// Centred frames of `n` samples every `hop`, windowed (zeros past either end); the power spectrum of each, two at
    /// a time.
    fn spectra(x: &[f32], n: usize, hop: usize, frames: usize, mut each: impl FnMut(usize, &[f64])) {
        let hann: Vec<f64> = (0..n).map(|i| 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / n as f64).cos()).collect();
        let frame = |t: usize, out: &mut [f64]| {
            let c = (t * hop) as i64 - (n / 2) as i64;
            for i in 0..n {
                let s = c + i as i64;
                out[i] = if s >= 0 && (s as usize) < x.len() { x[s as usize] as f64 * hann[i] } else { 0.0 };
            }
        };
        let (mut a, mut b) = (vec![0f64; n], vec![0f64; n]);
        let (mut re, mut im) = (vec![0f64; n], vec![0f64; n]);
        let (mut pa, mut pb) = (vec![0f64; n / 2 + 1], vec![0f64; n / 2 + 1]);
        let mut t = 0;
        while t < frames {
            frame(t, &mut a);
            if t + 1 < frames {
                frame(t + 1, &mut b);
            } else {
                b.iter_mut().for_each(|v| *v = 0.0);
            }
            two_power(&a, &b, &mut re, &mut im, &mut pa, &mut pb);
            each(t, &pa);
            if t + 1 < frames {
                each(t + 1, &pb);
            }
            t += 2;
        }
    }

    impl JFeat {
        /// Mono samples at 44.1 kHz in [-1, 1].
        pub fn of(x: &[f32]) -> JFeat {
            let frames = x.len() / HOP + 1;
            let bank = mel_bank();
            let mut mel = vec![0f32; frames * MELS];
            let mut bandp: [Vec<f64>; 3] = [vec![0.0; frames], vec![0.0; frames], vec![0.0; frames]];
            let edges = [(20.0, 200.0), (200.0, 2000.0), (2000.0, 11025.0)];
            let bins: Vec<(usize, usize)> = edges.iter().map(|(lo, hi)| (((lo * N as f64) / SR).ceil() as usize, ((hi * N as f64) / SR).ceil() as usize)).collect();
            spectra(x, N, HOP, frames, |t, p| {
                for (m, f) in bank.iter().enumerate() {
                    let v: f64 = f.iter().map(|(k, w)| p[*k] * *w as f64).sum();
                    mel[t * MELS + m] = (10.0 * v.max(1e-10).log10()) as f32;
                }
                for (i, (lo, hi)) in bins.iter().enumerate() {
                    bandp[i][t] = p[*lo..*hi].iter().sum();
                }
            });
            let max_db = mel.iter().cloned().fold(f32::MIN, f32::max);
            let ons = bandp.map(|b| {
                let mean = b.iter().sum::<f64>() / b.len().max(1) as f64 + 1e-12;
                let l: Vec<f64> = b.iter().map(|v| (v / mean * 100.0).ln_1p()).collect();
                (0..l.len()).map(|t| if t == 0 { 0.0 } else { (l[t] - l[t - 1]).max(0.0) as f32 }).collect::<Vec<f32>>()
            });
            // chroma, every second frame
            let cf = frames.div_ceil(2);
            let pc: Vec<Option<usize>> = (0..=CN / 2)
                .map(|k| {
                    let f = k as f64 * SR / CN as f64;
                    if (55.0..4000.0).contains(&f) {
                        Some(((12.0 * (f / 440.0).log2()).round() as i64 + 9).rem_euclid(12) as usize)
                    } else {
                        None
                    }
                })
                .collect();
            let mut chroma = vec![0f32; cf * 12];
            spectra(x, CN, HOP * 2, cf, |t, p| {
                for (k, c) in pc.iter().enumerate() {
                    if let Some(c) = c {
                        chroma[t * 12 + c] += p[k].sqrt() as f32;
                    }
                }
            });
            JFeat { mel, ons, chroma, frames, max_db }
        }
    }

    #[derive(Clone, Copy, Debug, Default)]
    pub struct Judged {
        pub spec: f64,
        pub tim: f64,
        pub rhy: f64,
        pub harm: f64,
        /// the lag applied to the render, seconds (positive: the render is late)
        pub lag: f64,
    }

    impl Judged {
        pub fn s(&self) -> f64 {
            (self.spec.clamp(0.0, 1.0) + self.tim.clamp(0.0, 1.0) + self.rhy.clamp(0.0, 1.0) + self.harm.clamp(0.0, 1.0)) / 4.0
        }
        pub fn text(&self) -> String {
            format!("S {:.3} (spec {:.2}, tim {:.2}, rhy {:.2}, harm {:.2})", self.s(), self.spec, self.tim, self.rhy, self.harm)
        }
    }

    fn corr(x: impl Iterator<Item = (f64, f64)> + Clone) -> f64 {
        let (mut n, mut sx, mut sy) = (0f64, 0f64, 0f64);
        for (a, b) in x.clone() {
            n += 1.0;
            sx += a;
            sy += b;
        }
        if n == 0.0 {
            return 0.0;
        }
        let (mx, my) = (sx / n, sy / n);
        let (mut xy, mut xx, mut yy) = (0f64, 0f64, 0f64);
        for (a, b) in x {
            let (a, b) = (a - mx, b - my);
            xy += a * b;
            xx += a * a;
            yy += b * b;
        }
        let d = (xx * yy).sqrt();
        if d > 0.0 {
            xy / d
        } else {
            0.0
        }
    }

    /// Score the render `b` against the original `a`. `a0` and `b0` are where the scored stretch starts (frames of
    /// `HOP`), `sections` its sections as frame ranges relative to that start; each section's terms are weighted by
    /// its length, as the scorer weights its sections.
    pub fn judge(a: &JFeat, b: &JFeat, a0: usize, b0: usize, sections: &[(usize, usize)], max_lag: usize) -> Judged {
        let len = sections.iter().map(|s| s.1).max().unwrap_or(0);
        // best lag over the summed onset envelopes, as score.py: b[t + lag] ~ a[t]
        let env = |f: &JFeat, t: usize| -> f64 { (0..3).map(|k| f.ons[k].get(t).copied().unwrap_or(0.0) as f64).sum() };
        let ea: Vec<f64> = (0..len).map(|t| env(a, a0 + t)).collect();
        let (mut best, mut lag) = (f64::MIN, 0i64);
        if max_lag > 0 {
            let eb: Vec<f64> = (0..len + 2 * max_lag).map(|t| if t + b0 >= max_lag { env(b, t + b0 - max_lag) } else { 0.0 }).collect();
            let z = |v: &[f64]| {
                let m = v.iter().sum::<f64>() / v.len().max(1) as f64;
                let s = (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / v.len().max(1) as f64).sqrt() + 1e-9;
                v.iter().map(|x| (x - m) / s).collect::<Vec<f64>>()
            };
            let za = z(&ea);
            let zb = z(&eb);
            for l in -(max_lag as i64)..=(max_lag as i64) {
                let c: f64 = (0..len).map(|t| za[t] * zb[(t as i64 + l + max_lag as i64) as usize]).sum::<f64>() / len.max(1) as f64;
                if c > best {
                    best = c;
                    lag = l;
                }
            }
        }
        let bt = |t: usize| -> Option<usize> {
            let x = (b0 + t) as i64 + lag;
            if x >= 0 && (x as usize) < b.frames {
                Some(x as usize)
            } else {
                None
            }
        };
        let floor = a.max_db - 80.0;
        let mel_a = |t: usize, m: usize| -> f64 { a.mel.get((a0 + t) * MELS + m).map_or(floor, |v| v.max(floor)) as f64 };
        let mel_b = |t: usize, m: usize| -> f64 { bt(t).map_or(floor, |x| b.mel[x * MELS + m].max(floor)) as f64 };
        let (mut out, mut wsum) = (Judged::default(), 0f64);
        for &(s0, s1) in sections {
            if s1 <= s0 + 8 {
                continue;
            }
            let w = (s1 - s0) as f64;
            let flat = corr((s0..s1).flat_map(|t| (0..MELS).map(move |m| (t, m))).map(|(t, m)| (mel_a(t, m), mel_b(t, m))));
            let fr: Vec<f64> = (s0..s1).step_by(2).map(|t| corr((0..MELS).map(|m| (mel_a(t, m), mel_b(t, m))))).collect();
            let spec = 0.5 * flat + 0.5 * fr.iter().sum::<f64>() / fr.len().max(1) as f64;
            let mut dsum = 0.0;
            for m in 0..MELS {
                let ma = (s0..s1).map(|t| mel_a(t, m)).sum::<f64>() / w;
                let mb = (s0..s1).map(|t| mel_b(t, m)).sum::<f64>() / w;
                dsum += (ma - mb).abs();
            }
            let tim = (-(dsum / MELS as f64) / 6.0).exp();
            let rhy = (0..3)
                .map(|k| corr((s0..s1).map(|t| (a.ons[k].get(a0 + t).copied().unwrap_or(0.0) as f64, bt(t).map_or(0.0, |x| b.ons[k][x] as f64)))))
                .sum::<f64>()
                / 3.0;
            let (mut hs, mut hn) = (0f64, 0f64);
            for t in (s0..s1).filter(|t| (a0 + t) % 2 == 0) {
                let ia = (a0 + t) / 2;
                hn += 1.0;
                let Some(xb) = bt(t) else { continue };
                let ib = xb / 2;
                if (ia + 1) * 12 > a.chroma.len() || (ib + 1) * 12 > b.chroma.len() {
                    continue;
                }
                let (ca, cb) = (&a.chroma[ia * 12..ia * 12 + 12], &b.chroma[ib * 12..ib * 12 + 12]);
                let (mut ab, mut aa, mut bb) = (0f64, 0f64, 0f64);
                for k in 0..12 {
                    ab += ca[k] as f64 * cb[k] as f64;
                    aa += (ca[k] as f64).powi(2);
                    bb += (cb[k] as f64).powi(2);
                }
                if aa > 1e-18 && bb > 1e-18 {
                    hs += ab / (aa * bb).sqrt();
                }
            }
            let harm = if hn > 0.0 { hs / hn } else { 0.0 };
            out.spec += spec.clamp(0.0, 1.0) * w;
            out.tim += tim.clamp(0.0, 1.0) * w;
            out.rhy += rhy.clamp(0.0, 1.0) * w;
            out.harm += harm.clamp(0.0, 1.0) * w;
            wsum += w;
        }
        if wsum > 0.0 {
            out.spec /= wsum;
            out.tim /= wsum;
            out.rhy /= wsum;
            out.harm /= wsum;
        }
        out.lag = lag as f64 * HOP as f64 / SR;
        out
    }

    /// Frames of `HOP` from samples.
    pub fn frame_of(s: f64) -> usize {
        (s / HOP as f64).round().max(0.0) as usize
    }

    /// Half a second, the scorer's largest lag.
    pub const MAX_LAG: usize = 22;

    /// The whole of two signals, in sections of about `secs` seconds (the scorer's sections are its own; fixed windows
    /// of a similar length weigh correlations alike).
    pub fn judge_whole(a: &JFeat, b: &JFeat, secs: f64) -> Judged {
        let n = a.frames.min(b.frames);
        let w = ((secs * SR / HOP as f64) as usize).max(16);
        let sections: Vec<(usize, usize)> = (0..n).step_by(w).map(|s| (s, (s + w).min(n))).collect();
        judge(a, b, 0, 0, &sections, MAX_LAG)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// A tone struck at irregular times (about every `pulse` seconds), so that no lag but the true one aligns it.
        fn sig(secs: f64, f: f64, pulse: f64, amp: f32) -> Vec<f32> {
            let mut on = vec![0.0f64];
            let mut k = 0.0f64;
            while *on.last().unwrap() < secs {
                k += 1.0;
                on.push(on.last().unwrap() + pulse * (0.6 + 0.8 * ((k * 2.39).sin() * 0.5 + 0.5)));
            }
            (0..(secs * SR) as usize)
                .map(|i| {
                    let t = i as f64 / SR;
                    let last = on.iter().rev().find(|x| **x <= t).copied().unwrap_or(0.0);
                    let env = (-(t - last) * 12.0).exp();
                    ((2.0 * std::f64::consts::PI * f * t).sin() * env) as f32 * amp
                })
                .collect()
        }

        #[test]
        fn self_is_one_quiet_costs_timbre_and_a_delay_is_found() {
            let a = sig(8.0, 220.0, 0.5, 0.5);
            let fa = JFeat::of(&a);
            let same = judge_whole(&fa, &fa, 4.0);
            assert!(same.s() > 0.99, "{same:?}");
            // level-aware timbre: 12 dB down costs it (bands at the 80 dB floor on both sides do not count against it, as
            // in the scorer, so a tone loses less than exp(-12/6))
            let q: Vec<f32> = a.iter().map(|x| x * 0.25).collect();
            let jq = judge_whole(&fa, &JFeat::of(&q), 4.0);
            assert!(jq.tim < 0.85 && jq.tim > (-2.0f64).exp() - 0.01, "{jq:?}");
            assert!(jq.rhy > 0.95 && jq.harm > 0.95, "{jq:?}");
            // a render 0.2 s late is aligned before scoring
            let mut late = vec![0f32; (0.2 * SR) as usize];
            late.extend_from_slice(&a);
            let jl = judge_whole(&fa, &JFeat::of(&late), 4.0);
            assert!((jl.lag - 0.2).abs() < 0.03, "{jl:?}");
            assert!(jl.rhy > 0.7, "{jl:?}"); // within a frame (23 ms) of the true lag
            // another pitch and pulse scores lower
            let o = sig(8.0, 311.0, 0.37, 0.5);
            let jo = judge_whole(&fa, &JFeat::of(&o), 4.0);
            assert!(jo.s() < same.s() - 0.2, "{jo:?}");
        }
    }
}
