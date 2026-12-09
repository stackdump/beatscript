//! Timbre and level by the long-term spectrum (docs/ROUNDTRIP.md, section 11).
//!
//! The pure half: the long-term average spectrum (LTAS) of a stretch of audio in third-octave bands, distances
//! between two of them (level-blind and level-aware), and the small fits the recovery runs on them: the gains that
//! make a sum of parts best match a target, and a deck's level, EQ and one insert from measured response curves.
//! `sound` runs these against renders.
//!
//! Every distance is the mean absolute dB difference over the bands where the target is within `FLOOR_DB` of its
//! loudest band: a third-octave LTAS is what a listener reads as "dull" or "thin", and the captain's timbre score is
//! the same measure on mel bands.

use crate::spec::fft;
use crate::wav::Pcm;

/// Third-octave band centres, 31.5 Hz to 16 kHz.
pub const CENTRES: [f64; 28] = [
    31.5, 40.0, 50.0, 63.0, 80.0, 100.0, 125.0, 160.0, 200.0, 250.0, 315.0, 400.0, 500.0, 630.0, 800.0, 1000.0, 1250.0, 1600.0, 2000.0, 2500.0, 3150.0, 4000.0,
    5000.0, 6300.0, 8000.0, 10000.0, 12500.0, 16000.0,
];
pub const BANDS: usize = CENTRES.len();
/// Bands quieter than the target's loudest by more than this are not judged.
pub const FLOOR_DB: f64 = 60.0;
const N: usize = 4096;
const HOP: usize = 2048;

/// Bin range [lo, hi) of each third-octave band for a 4096-point FFT at `sr`.
fn band_bins(sr: f64) -> Vec<(usize, usize)> {
    let k = 2f64.powf(1.0 / 6.0);
    CENTRES
        .iter()
        .map(|c| {
            let lo = ((c / k) * N as f64 / sr).round().max(1.0) as usize;
            let hi = (((c * k) * N as f64 / sr).round() as usize).max(lo + 1).min(N / 2);
            (lo, hi)
        })
        .collect()
}

/// The mean power per band (linear) of interleaved stereo s16 over frame ranges [from, to) (stereo frames), mixed to
/// mono. Ranges past the end are cut; an empty input gives zeros.
pub fn ltas(pcm: &Pcm, ranges: &[(usize, usize)]) -> Vec<f64> {
    let bins = band_bins(pcm.sr as f64);
    let hann: Vec<f64> = (0..N).map(|i| 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / N as f64).cos()).collect();
    let (mut re, mut im) = (vec![0f64; N], vec![0f64; N]);
    let mut acc = vec![0f64; BANDS];
    let mut count = 0usize;
    let frames = pcm.frames();
    for &(a, b) in ranges {
        let b = b.min(frames);
        let mut s = a;
        while s + N <= b {
            for i in 0..N {
                let j = (s + i) * 2;
                re[i] = (pcm.samples[j] as f64 + pcm.samples[j + 1] as f64) * 0.5 / 32768.0 * hann[i];
                im[i] = 0.0;
            }
            fft(&mut re, &mut im);
            for (k, (lo, hi)) in bins.iter().enumerate() {
                acc[k] += (*lo..*hi).map(|q| re[q] * re[q] + im[q] * im[q]).sum::<f64>();
            }
            count += 1;
            s += HOP;
        }
    }
    if count > 0 {
        acc.iter_mut().for_each(|x| *x /= count as f64);
    }
    acc
}

pub fn to_db(p: &[f64]) -> Vec<f64> {
    p.iter().map(|x| 10.0 * (x.max(1e-20)).log10()).collect()
}

/// Total power in dB.
pub fn total_db(p: &[f64]) -> f64 {
    10.0 * p.iter().sum::<f64>().max(1e-20).log10()
}

/// The bands that are judged: within `FLOOR_DB` of the target's loudest.
pub fn mask(target_db: &[f64]) -> Vec<bool> {
    let top = target_db.iter().cloned().fold(f64::MIN, f64::max);
    target_db.iter().map(|x| *x > top - FLOOR_DB).collect()
}

/// Level-aware distance: mean |target - candidate| in dB over the judged bands.
pub fn level_dist(t: &[f64], c: &[f64]) -> f64 {
    let m = mask(t);
    let n = m.iter().filter(|x| **x).count().max(1);
    t.iter().zip(c).zip(&m).filter(|(_, k)| **k).map(|((a, b), _)| (a - b).abs()).sum::<f64>() / n as f64
}

/// The offset that best brings `c` onto `t` (the median of the differences: it minimises the mean absolute one).
pub fn best_offset(t: &[f64], c: &[f64]) -> f64 {
    let m = mask(t);
    let mut d: Vec<f64> = t.iter().zip(c).zip(&m).filter(|(_, k)| **k).map(|((a, b), _)| a - b).collect();
    if d.is_empty() {
        return 0.0;
    }
    d.sort_by(|a, b| a.partial_cmp(b).unwrap());
    d[d.len() / 2]
}

/// Level-blind distance: `level_dist` after the best offset.
pub fn shape_dist(t: &[f64], c: &[f64]) -> f64 {
    let o = best_offset(t, c);
    let shifted: Vec<f64> = c.iter().map(|x| x + o).collect();
    level_dist(t, &shifted)
}

/// The sum of parts (linear power), each scaled by its gain in dB, in dB.
pub fn mix_db(parts: &[Vec<f64>], gains_db: &[f64]) -> Vec<f64> {
    let mut s = vec![0f64; BANDS];
    for (p, g) in parts.iter().zip(gains_db) {
        let a = 10f64.powf(g / 10.0);
        for (x, y) in s.iter_mut().zip(p) {
            *x += a * y;
        }
    }
    to_db(&s)
}

/// Gains (dB, each in [lo, hi]) that make the sum of `parts` (linear power) best match `target_db` by `level_dist`:
/// coordinate descent from a common start, on a 0.5 dB grid, then refined. Returns (gains, distance).
pub fn fit_gains(target_db: &[f64], parts: &[Vec<f64>], lo: f64, hi: f64) -> (Vec<f64>, f64) {
    let n = parts.len();
    if n == 0 {
        return (Vec::new(), level_dist(target_db, &vec![-200.0; BANDS]));
    }
    // start: every part at the gain that brings the plain sum onto the target
    let o = best_offset(target_db, &mix_db(parts, &vec![0.0; n])).clamp(lo, hi);
    let mut g = vec![o; n];
    let mut best = level_dist(target_db, &mix_db(parts, &g));
    for step in [4.0, 1.0, 0.25] {
        for _round in 0..6 {
            let mut moved = false;
            for i in 0..n {
                for dir in [-1.0, 1.0] {
                    loop {
                        let v = (g[i] + dir * step).clamp(lo, hi);
                        if v == g[i] {
                            break;
                        }
                        let old = g[i];
                        g[i] = v;
                        let d = level_dist(target_db, &mix_db(parts, &g));
                        if d + 1e-9 < best {
                            best = d;
                            moved = true;
                        } else {
                            g[i] = old;
                            break;
                        }
                    }
                }
            }
            if !moved {
                break;
            }
        }
    }
    (g, best)
}

/// A deck's measured responses, each a per-band change in dB against the deck's plain render.
#[derive(Clone, Debug, Default)]
pub struct DeckResponse {
    /// EQ low, mid, high at +6 dB (knob 1) and at -24 dB (knob 0).
    pub eq_up: [Vec<f64>; 3],
    pub eq_down: [Vec<f64>; 3],
    /// Inserts tried, with their line (`filter hp 80`, `drive 0.2`) and response.
    pub inserts: Vec<(String, Vec<f64>)>,
}

/// What a deck's lines do: a level in dB (against the default 0.8), three EQ gains in dB (-24..6), one insert.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeckSetting {
    pub level_db: f64,
    pub eq_db: [f64; 3],
    pub insert: Option<usize>,
}

/// The highest a deck's level goes: knob 1 against the default 0.8.
pub fn max_level_db() -> f64 {
    20.0 * (1.0f64 / 0.8).log10()
}

/// The deck level knob for a gain in dB against the default 0.8 (0..1).
pub fn level_knob(db: f64) -> f64 {
    (0.8 * 10f64.powf(db / 20.0)).clamp(0.0, 1.0)
}

/// The mixer's EQ knob for a gain in dB (flat at 0.5, -24 dB at 0, +6 dB at 1), as `djlive::mixmoves::eq_knob`.
pub fn eq_knob(db: f64) -> f64 {
    if db < 0.0 {
        0.5 + db / 48.0
    } else {
        0.5 + db / 12.0
    }
}

impl DeckResponse {
    /// The predicted per-band change of a setting, in dB.
    pub fn apply(&self, s: &DeckSetting) -> Vec<f64> {
        let mut d = vec![s.level_db; BANDS];
        for k in 0..3 {
            let g = s.eq_db[k];
            if g == 0.0 {
                continue;
            }
            let (curve, scale) = if g > 0.0 { (&self.eq_up[k], g / 6.0) } else { (&self.eq_down[k], -g / 24.0) };
            if curve.len() == BANDS {
                for (x, c) in d.iter_mut().zip(curve) {
                    *x += c * scale;
                }
            }
        }
        if let Some(i) = s.insert {
            for (x, c) in d.iter_mut().zip(&self.inserts[i].1) {
                *x += c;
            }
        }
        d
    }
}

/// One deck's part of a target: its plain LTAS (linear) and its responses.
pub struct DeckModel<'a> {
    pub plain: &'a [f64],
    pub resp: &'a DeckResponse,
}

fn decks_db(decks: &[DeckModel], set: &[DeckSetting]) -> Vec<f64> {
    let mut s = vec![0f64; BANDS];
    for (m, st) in decks.iter().zip(set) {
        let d = m.resp.apply(st);
        for k in 0..BANDS {
            s[k] += m.plain[k] * 10f64.powf(d[k] / 10.0);
        }
    }
    to_db(&s)
}

/// Fit every deck's level and EQ (and, when `inserts`, its insert) so the decks' sum best matches `target_db`.
/// Coordinate descent on a grid (level in [-30, max], EQ in [-24, 6]); the inserts are tried one at a time with the
/// rest re-fitted. Returns the settings and the predicted distance.
pub fn fit_decks(target_db: &[f64], decks: &[DeckModel], inserts: bool) -> (Vec<DeckSetting>, f64) {
    let dist = |set: &[DeckSetting]| level_dist(target_db, &decks_db(decks, set));
    let descend = |set: &mut Vec<DeckSetting>| -> f64 {
        let mut best = dist(set);
        for step in [3.0, 1.0, 0.5] {
            for _ in 0..8 {
                let mut moved = false;
                for d in 0..set.len() {
                    for p in 0..4 {
                        for dir in [-1.0, 1.0] {
                            loop {
                                let mut c = set.clone();
                                let (v, lo, hi) = if p == 0 { (&mut c[d].level_db, -30.0, max_level_db()) } else { (&mut c[d].eq_db[p - 1], -24.0, 6.0) };
                                let nv = (*v + dir * step).clamp(lo, hi);
                                if nv == *v {
                                    break;
                                }
                                *v = nv;
                                let e = dist(&c);
                                if e + 1e-9 < best {
                                    best = e;
                                    *set = c;
                                    moved = true;
                                } else {
                                    break;
                                }
                            }
                        }
                    }
                }
                if !moved {
                    break;
                }
            }
        }
        best
    };
    let mut set = vec![DeckSetting::default(); decks.len()];
    let mut best = descend(&mut set);
    if inserts {
        for d in 0..decks.len() {
            for i in 0..decks[d].resp.inserts.len() {
                let mut c = set.clone();
                c[d].insert = Some(i);
                let e = descend(&mut c);
                if e < best {
                    best = e;
                    set = c;
                }
            }
        }
    }
    (set, best)
}

/// Velocity for a wanted gain (dB against the default velocity) from a measured curve of (velocity, dB against the
/// default). `None` when the default is as close as any (within `tol` dB) or the curve is flat (a part whose level
/// does not follow velocity).
pub fn vel_for(curve: &[(u8, f64)], want_db: f64, tol: f64) -> Option<u8> {
    if want_db.abs() < tol || curve.len() < 2 {
        return None;
    }
    let span = curve.iter().map(|c| c.1).fold(f64::MIN, f64::max) - curve.iter().map(|c| c.1).fold(f64::MAX, f64::min);
    if span < 1.0 {
        return None;
    }
    let mut best: Option<(f64, u8)> = None;
    for w in curve.windows(2) {
        let ((v0, d0), (v1, d1)) = (w[0], w[1]);
        for v in v0..=v1 {
            let t = if v1 == v0 { 0.0 } else { (v - v0) as f64 / (v1 - v0) as f64 };
            let d = d0 + t * (d1 - d0);
            let e = (d - want_db).abs();
            if best.map_or(true, |b| e < b.0) {
                best = Some((e, v));
            }
        }
    }
    let (e, v) = best?;
    // the default (0 dB) is as good: leave it
    if e >= want_db.abs() - tol {
        return None;
    }
    Some(v)
}

/// The mean chroma (12 bins from C, magnitudes) of stretches of audio, 55 Hz to 2 kHz, 8192-point frames.
pub fn chroma(pcm: &Pcm, ranges: &[(usize, usize)]) -> [f64; 12] {
    const CN: usize = 8192;
    let sr = pcm.sr as f64;
    let hann: Vec<f64> = (0..CN).map(|i| 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / CN as f64).cos()).collect();
    let pc: Vec<Option<usize>> = (0..CN / 2)
        .map(|k| {
            let f = k as f64 * sr / CN as f64;
            if (55.0..2000.0).contains(&f) {
                Some(((12.0 * (f / 440.0).log2()).round() as i64 + 9).rem_euclid(12) as usize)
            } else {
                None
            }
        })
        .collect();
    let (mut re, mut im) = (vec![0f64; CN], vec![0f64; CN]);
    let mut acc = [0f64; 12];
    for &(a, b) in ranges {
        let b = b.min(pcm.frames());
        let mut s = a;
        while s + CN <= b {
            for i in 0..CN {
                let j = (s + i) * 2;
                re[i] = (pcm.samples[j] as f64 + pcm.samples[j + 1] as f64) * 0.5 / 32768.0 * hann[i];
                im[i] = 0.0;
            }
            fft(&mut re, &mut im);
            for (k, c) in pc.iter().enumerate() {
                if let Some(c) = c {
                    acc[*c] += (re[k] * re[k] + im[k] * im[k]).sqrt();
                }
            }
            s += CN / 2;
        }
    }
    acc
}

const NOTE: [&str; 12] = ["c", "c#", "d", "d#", "e", "f", "f#", "g", "g#", "a", "a#", "b"];

/// Chords of the language (`chord(am7)`) ranked by how well their pitch classes match a chroma: the cosine with a
/// template of the chord's tones (the root weighted 1.25). Triads and the three sevenths, every root.
pub fn rank_chords(c: &[f64; 12]) -> Vec<(String, f64)> {
    let kinds: [(&str, &[usize]); 5] = [("", &[0, 4, 7]), ("m", &[0, 3, 7]), ("7", &[0, 4, 7, 10]), ("m7", &[0, 3, 7, 10]), ("maj7", &[0, 4, 7, 11])];
    let norm = c.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-30);
    let mut out = Vec::new();
    for root in 0..12 {
        for (suffix, tones) in kinds {
            let mut t = [0f64; 12];
            for (i, d) in tones.iter().enumerate() {
                t[(root + d) % 12] = if i == 0 { 1.25 } else { 1.0 };
            }
            let tn = t.iter().map(|x| x * x).sum::<f64>().sqrt();
            let cos = (0..12).map(|k| c[k] * t[k]).sum::<f64>() / (norm * tn);
            out.push((format!("{}{suffix}", NOTE[root]), cos));
        }
    }
    out.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
    out
}

/// One step's pitch: the MIDI note whose harmonics (six, weighted 0.8 per harmonic) carry the most magnitude in the
/// step's window, and the window's energy from 80 Hz to 4 kHz. `None` for silence.
fn step_pitch(x: &[f64], sr: f64, lo: u8, hi: u8) -> Option<(u8, f64, f64)> {
    const PN: usize = 8192;
    let n = x.len().min(PN);
    if n < 512 {
        return None;
    }
    let (mut re, mut im) = (vec![0f64; PN], vec![0f64; PN]);
    for i in 0..n {
        let w = 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / n as f64).cos();
        re[i] = x[i] * w;
    }
    fft(&mut re, &mut im);
    let mag: Vec<f64> = (0..PN / 2).map(|k| (re[k] * re[k] + im[k] * im[k]).sqrt()).collect();
    let at = |f: f64| -> f64 {
        let b = f * PN as f64 / sr;
        let k = b.floor() as usize;
        if k + 1 >= mag.len() {
            return 0.0;
        }
        let t = b - k as f64;
        mag[k] * (1.0 - t) + mag[k + 1] * t
    };
    let energy: f64 = (0..PN / 2).filter(|k| (80.0..4000.0).contains(&(*k as f64 * sr / PN as f64))).map(|k| mag[k] * mag[k]).sum();
    if energy <= 0.0 {
        return None;
    }
    let mut best = (0u8, 0f64);
    let mut total = 0.0;
    for m in lo..=hi {
        let f0 = 440.0 * 2f64.powf((m as f64 - 69.0) / 12.0);
        let sal: f64 = (1..=6).map(|h| 0.8f64.powi(h - 1) * at(f0 * h as f64)).sum();
        total += sal;
        if sal > best.1 {
            best = (m, sal);
        }
    }
    let mean = total / (hi - lo + 1) as f64;
    Some((best.0, energy, best.1 / mean.max(1e-30)))
}

/// A monophonic line read off audio, a bar of 16 steps: for each step of each bar (`bars`: sample ranges of whole
/// bars, mono-mixed), its pitch by harmonic sum; a step is voiced when its energy is at least a tenth of the loudest
/// tenth of steps and its pitch stands out (salience 2.5 times the mean over the range). The bar's note on a step is
/// the commonest pitch where at least half the bars are voiced (a pitch an octave apart counts with it), else a rest.
pub fn read_line(pcm: &Pcm, bars: &[(usize, usize)], lo: u8, hi: u8) -> [Option<u8>; 16] {
    let sr = pcm.sr as f64;
    let mut cells: Vec<Vec<Option<(u8, f64, f64)>>> = Vec::new();
    for &(a, b) in bars {
        let len = (b - a) as f64 / 16.0;
        let mut row = Vec::new();
        for s in 0..16 {
            // the step's window, its first tenth (the attack) left out
            let s0 = a + (s as f64 * len + 0.1 * len) as usize;
            let s1 = (a + ((s + 1) as f64 * len) as usize).min(pcm.frames());
            if s1 <= s0 {
                row.push(None);
                continue;
            }
            let x: Vec<f64> = (s0..s1).map(|i| (pcm.samples[i * 2] as f64 + pcm.samples[i * 2 + 1] as f64) * 0.5 / 32768.0).collect();
            row.push(step_pitch(&x, sr, lo, hi));
        }
        cells.push(row);
    }
    let mut energies: Vec<f64> = cells.iter().flatten().flatten().map(|c| c.1).collect();
    energies.sort_by(|a, b| b.partial_cmp(a).unwrap());
    let loud = if energies.is_empty() { 0.0 } else { energies[..(energies.len() / 10).max(1)].iter().sum::<f64>() / (energies.len() / 10).max(1) as f64 };
    let mut out = [None; 16];
    for s in 0..16 {
        let voiced: Vec<u8> = cells.iter().filter_map(|row| row[s]).filter(|c| c.1 >= 0.1 * loud && c.2 >= 2.5).map(|c| c.0).collect();
        if voiced.len() * 2 < cells.len().max(1) {
            continue;
        }
        // commonest pitch class first (octave errors agree on it), then the commonest pitch of that class
        let mut pcs = [0usize; 12];
        for m in &voiced {
            pcs[(*m % 12) as usize] += 1;
        }
        let pc = (0..12).max_by_key(|k| pcs[*k]).unwrap();
        let mut count: std::collections::BTreeMap<u8, usize> = Default::default();
        for m in voiced.iter().filter(|m| (**m % 12) as usize == pc) {
            *count.entry(*m).or_default() += 1;
        }
        out[s] = count.into_iter().max_by_key(|x| (x.1, std::cmp::Reverse(x.0))).map(|x| x.0);
    }
    out
}

/// A line's notes only where they start: a step that repeats the note before it is a rest (the note is held by the
/// part's `len=`).
pub fn onsets_only(line: &[Option<u8>; 16]) -> [Option<u8>; 16] {
    let mut out = *line;
    for s in 1..16 {
        if line[s].is_some() && line[s] == line[s - 1] {
            out[s] = None;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(f: f64, amp: f64, secs: f64) -> Pcm {
        let n = (secs * 44100.0) as usize;
        let samples = (0..n)
            .flat_map(|i| {
                let v = ((2.0 * std::f64::consts::PI * f * i as f64 / 44100.0).sin() * amp) as i16;
                [v, v]
            })
            .collect();
        Pcm { sr: 44100, samples }
    }

    #[test]
    fn ltas_finds_the_band_and_the_level() {
        let a = ltas(&sine(1000.0, 8000.0, 1.0), &[(0, 44100)]);
        let top = (0..BANDS).max_by(|x, y| a[*x].partial_cmp(&a[*y]).unwrap()).unwrap();
        assert_eq!(CENTRES[top], 1000.0);
        let b = ltas(&sine(1000.0, 4000.0, 1.0), &[(0, 44100)]);
        let d = to_db(&a)[top] - to_db(&b)[top];
        assert!((d - 6.02).abs() < 0.1, "{d}");
        // a range past the end is cut, not a panic
        let c = ltas(&sine(1000.0, 4000.0, 0.5), &[(0, 44100)]);
        assert!(c[top] > 0.0);
    }

    #[test]
    fn distances() {
        let t: Vec<f64> = (0..BANDS).map(|k| -(k as f64)).collect();
        let c: Vec<f64> = t.iter().map(|x| x - 5.0).collect();
        assert!((level_dist(&t, &c) - 5.0).abs() < 1e-9);
        assert!(shape_dist(&t, &c) < 1e-9);
        assert!((best_offset(&t, &c) - 5.0).abs() < 1e-9);
        // a band 70 dB below the loudest is not judged
        let mut t2 = t.clone();
        t2[0] = 0.0;
        t2[5] = -80.0;
        let mut c2 = t2.clone();
        c2[5] = 0.0;
        assert!(level_dist(&t2, &c2) < 1e-9);
    }

    #[test]
    fn gains_recover_a_mix() {
        // two parts with different shapes; the target is part a at +3 dB plus part b at -9 dB
        let a: Vec<f64> = (0..BANDS).map(|k| if k < 14 { 1.0 } else { 0.01 }).collect();
        let b: Vec<f64> = (0..BANDS).map(|k| if k >= 14 { 1.0 } else { 0.01 }).collect();
        let t = mix_db(&[a.clone(), b.clone()], &[3.0, -9.0]);
        let (g, d) = fit_gains(&t, &[a, b], -40.0, 20.0);
        assert!(d < 0.1, "{d} {g:?}");
        assert!((g[0] - 3.0).abs() < 0.5 && (g[1] + 9.0).abs() < 0.5, "{g:?}");
    }

    #[test]
    fn decks_fit_an_eq_tilt() {
        let plain = vec![1.0; BANDS];
        let up_high: Vec<f64> = (0..BANDS).map(|k| if k >= 20 { 6.0 } else { 0.0 }).collect();
        let down_high: Vec<f64> = (0..BANDS).map(|k| if k >= 20 { -24.0 } else { 0.0 }).collect();
        let resp = DeckResponse { eq_up: [vec![0.0; BANDS], vec![0.0; BANDS], up_high], eq_down: [vec![0.0; BANDS], vec![0.0; BANDS], down_high], inserts: vec![] };
        // the target: 1 dB louder, highs 4 dB up
        let target: Vec<f64> = (0..BANDS).map(|k| 1.0 + if k >= 20 { 4.0 } else { 0.0 }).collect();
        let (set, d) = fit_decks(&target, &[DeckModel { plain: &plain, resp: &resp }], false);
        assert!(d < 0.2, "{d} {set:?}");
        assert!((set[0].level_db - 1.0).abs() < 0.5 && (set[0].eq_db[2] - 4.0).abs() < 0.6, "{set:?}");
        assert!((level_knob(max_level_db()) - 1.0).abs() < 1e-9);
        assert!((eq_knob(6.0) - 1.0).abs() < 1e-9 && eq_knob(-24.0).abs() < 1e-9 && (eq_knob(0.0) - 0.5).abs() < 1e-9);
    }

    #[test]
    fn velocity_from_a_curve() {
        let curve = [(20u8, -8.6), (40, -2.7), (64, -0.8), (100, 0.0), (127, 0.2)];
        assert_eq!(vel_for(&curve, 0.3, 1.0), None);
        let v = vel_for(&curve, -6.0, 1.0).unwrap();
        assert!((25..=32).contains(&v), "{v}");
        // a part whose level does not follow velocity (the kick): no velocity
        assert_eq!(vel_for(&[(20, 0.0), (127, 0.1)], -6.0, 1.0), None);
        // louder than the curve reaches: the top is no better than... it is, by 0.2 dB, but within tolerance
        assert_eq!(vel_for(&curve, 5.0, 1.0), None);
    }

    #[test]
    fn chords_and_lines_are_read() {
        let sr = 44100u32;
        let bar = (240.0 / 120.0 * sr as f64) as usize;
        // an A minor triad held for a bar, then a line a2 c3 e3 a3, a note a quarter
        let tone = |f: f64, i: usize| (2.0 * std::f64::consts::PI * f * i as f64 / sr as f64).sin();
        let mut s = Vec::new();
        for i in 0..bar {
            let v = (tone(220.0, i) + tone(261.63, i) + tone(329.63, i)) * 0.2;
            s.push((v * 32767.0) as i16);
            s.push((v * 32767.0) as i16);
        }
        let notes = [45u8, 48, 52, 57];
        for i in 0..bar {
            let m = notes[i * 4 / bar] as f64;
            let f = 440.0 * 2f64.powf((m - 69.0) / 12.0);
            let v: f64 = (1..=4).map(|h| tone(f * h as f64, i) / h as f64).sum::<f64>() * 0.2;
            s.push((v * 32767.0) as i16);
            s.push((v * 32767.0) as i16);
        }
        let pcm = Pcm { sr, samples: s };
        let c = chroma(&pcm, &[(0, bar)]);
        let r = rank_chords(&c);
        assert_eq!(r[0].0, "am", "{:?}", &r[..4]);
        let line = read_line(&pcm, &[(bar, 2 * bar)], 40, 72);
        let want: Vec<Option<u8>> = (0..16).map(|k| Some(notes[k / 4])).collect();
        assert_eq!(line.to_vec(), want);
        let on = onsets_only(&line);
        assert_eq!(on.iter().filter(|x| x.is_some()).count(), 4);
        assert_eq!(on[4], Some(48));
    }
}
