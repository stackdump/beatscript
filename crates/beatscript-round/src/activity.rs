//! Which stems play where, bar by bar (docs/ROUNDTRIP.md, section 12).
//!
//! A bar type says what a bar sounds like as a whole. It can stay put while the instrumentation changes: dance tracks often bring
//! the bass in and out over the same drums and pads, and a bar-type clustering of the mix calls those passages one section.
//! This module reads each stem's level per bar (from the stems when they are given, otherwise from bands of the mix) and turns
//! it into a state: off, quiet or loud. The section search then requires a section to keep each stem's state (a section
//! is "the same passage" only if the same stems play in it), and parts are written as rests where their stem is off.
//!
//! The thresholds are relative to each channel's own loud level (its 95th percentile bar), so they do not depend on the
//! track's loudness:
//!
//! - **off**: more than `OFF_DB` below that level. Demucs-style stems leak, and a stem that stops leaves its tail and the
//!   other stems' bleed 30 to 60 dB down; a playing part is within 20 dB of its loud level (measured on CC0 renders and on
//!   real stems: a bass line plays at about its loud level, a breakdown's quiet drums 25 dB down).
//! - **quiet**: more than `QUIET_DB` below it (a breakdown, a filtered intro, a build's thin start).
//! - **loud**: otherwise.
//!
//! Sections are typed by a smoothed on/off (`Activity::held`), not by the three states bar by bar: a vocal phrase or a
//! fill leaves a stem silent for a bar or three without the passage changing, and a lone bar over the threshold is a
//! tail. A gap shorter than `GAP` bars between playing bars is closed, then a run shorter than `MIN_RUN` is dropped.
//! The quiet and loud levels are for the loudness fit (`dynamics`), which reads the levels themselves.

use crate::spec::{band_edges, Spec, HOP, NFFT};

/// A bar this far (dB) under the channel's loud level is off.
pub const OFF_DB: f64 = 30.0;
/// A bar this far (dB) under the channel's loud level is quiet.
pub const QUIET_DB: f64 = 10.0;
/// A channel whose loud level is under this (dBFS) is silent throughout.
pub const SILENT_DBFS: f64 = -70.0;
/// A stem silent for fewer bars than this between playing bars still plays in the passage (a phrase gap, a fill).
pub const GAP: usize = 4;
/// A stem playing for fewer bars than this does not make a passage (a tail, a one-bar hit).
pub const MIN_RUN: usize = 2;
/// What a bar against the section's activity costs in the section search, in part-bars: a stem's, as much as a part-bar
/// the section's pattern does not reproduce; a band of the mix's, a third of that. A band carries several instruments
/// and the master's automation: a filter sweep is a ramp of 5 to 15 dB a bar that crosses any threshold at some bar
/// (trance-138's intro opens its high band from -58 to -7 dB over 16 bars), so a band changes a section only when the
/// change is long.
pub const STEM_WEIGHT: f64 = 1.0;
pub const BAND_WEIGHT: f64 = 1.0 / 3.0;

pub const OFF: u8 = 0;
pub const QUIET: u8 = 1;
pub const LOUD: u8 = 2;

#[derive(Clone, Debug)]
pub struct Activity {
    /// The stem's name, or the band's (`low`, `lowmid`, `mid`, `high`) when read from the mix.
    pub name: String,
    /// Level per bar, dBFS (RMS).
    pub db: Vec<f64>,
    /// The loud level: the 95th percentile of `db`.
    pub ref_db: f64,
    /// `OFF`, `QUIET` or `LOUD` per bar.
    pub state: Vec<u8>,
    /// Whether the stem plays in the passage around each bar: the on/off of `state`, smoothed (`smooth`).
    pub held: Vec<bool>,
    /// Its weight in the section search (`STEM_WEIGHT`, `BAND_WEIGHT`).
    pub weight: f64,
}

impl Activity {
    pub fn on(&self, bar: usize) -> bool {
        self.state.get(bar).map_or(false, |s| *s != OFF)
    }

    /// The states as one character a bar (`.` off, `q` quiet, `L` loud), for the log.
    pub fn text(&self) -> String {
        self.state.iter().map(|s| match *s {
            OFF => '.',
            QUIET => 'q',
            _ => 'L',
        }).collect()
    }

    /// `held` as one character a bar (`-` out, `#` in).
    pub fn held_text(&self) -> String {
        self.held.iter().map(|h| if *h { '#' } else { '-' }).collect()
    }
}

/// Close gaps shorter than `gap` bars between playing bars, then drop playing runs shorter than `min_run`.
pub fn smooth(on: &[bool], gap: usize, min_run: usize) -> Vec<bool> {
    let n = on.len();
    let mut out = on.to_vec();
    let runs = |v: &[bool]| -> Vec<(bool, usize, usize)> {
        let mut r = Vec::new();
        let mut i = 0;
        while i < v.len() {
            let mut j = i;
            while j < v.len() && v[j] == v[i] {
                j += 1;
            }
            r.push((v[i], i, j));
            i = j;
        }
        r
    };
    for (val, i, j) in runs(on) {
        if !val && i > 0 && j < n && j - i < gap {
            out[i..j].iter_mut().for_each(|x| *x = true);
        }
    }
    for (val, i, j) in runs(&out.clone()) {
        if val && j - i < min_run {
            out[i..j].iter_mut().for_each(|x| *x = false);
        }
    }
    out
}

fn db_of(power: f64) -> f64 {
    10.0 * (power + 1e-20).log10()
}

/// RMS level (dBFS) of each bar of a mono signal (full scale 1.0): bar `b` is `[starts[b], starts[b] + bar)` samples.
pub fn bar_db(mono: &[f32], starts: &[f64], bar: f64) -> Vec<f64> {
    starts
        .iter()
        .map(|&s| {
            let a = (s.max(0.0).round() as usize).min(mono.len());
            let b = ((s + bar).max(0.0).round() as usize).min(mono.len());
            if b <= a {
                return db_of(0.0);
            }
            let p: f64 = mono[a..b].iter().map(|x| (*x as f64) * (*x as f64)).sum::<f64>() / (b - a) as f64;
            db_of(p)
        })
        .collect()
}

/// The bands the mix is read in when there are no stems, with what usually fills them: below 150 Hz the kick and the
/// bass, 150 to 600 Hz the bass's harmonics and the low pads, 600 Hz to 4 kHz the chords, leads and voices, above 4 kHz
/// the hats and the air.
pub const MIX_BANDS: [(&str, f64, f64); 4] = [("low", 0.0, 150.0), ("lowmid", 150.0, 600.0), ("mid", 600.0, 4000.0), ("high", 4000.0, 1e9)];

/// Level (dB, relative: the spectrogram's own scale) of each bar in each of `MIX_BANDS`, from a band spectrogram.
pub fn band_bar_db(spec: &Spec, sr: f64, starts: &[f64], bar: f64) -> Vec<Vec<f64>> {
    let edges = band_edges(sr);
    let hz = |bin: usize| bin as f64 * sr / NFFT as f64;
    let group: Vec<Option<usize>> = edges
        .iter()
        .map(|(lo, hi)| {
            let c = 0.5 * (hz(*lo) + hz(*hi));
            MIX_BANDS.iter().position(|(_, a, b)| c >= *a && c < *b)
        })
        .collect();
    let frame_of = |s: f64| ((s - NFFT as f64 / 2.0) / HOP as f64).ceil().max(0.0) as usize;
    let mut out = vec![Vec::with_capacity(starts.len()); MIX_BANDS.len()];
    for &st in starts {
        let a = frame_of(st).min(spec.frames.saturating_sub(1));
        let b = frame_of(st + bar).min(spec.frames).max(a + 1).min(spec.frames.max(1));
        let mut acc = vec![0f64; MIX_BANDS.len()];
        for f in a..b {
            for (k, g) in group.iter().enumerate() {
                if let Some(g) = g {
                    acc[*g] += spec.data[f * spec.bands + k] as f64;
                }
            }
        }
        for (g, v) in acc.iter().enumerate() {
            out[g].push(db_of(v / (b - a).max(1) as f64));
        }
    }
    out
}

fn percentile(v: &[f64], q: f64) -> f64 {
    let mut s: Vec<f64> = v.iter().copied().filter(|x| x.is_finite()).collect();
    if s.is_empty() {
        return f64::NEG_INFINITY;
    }
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    s[((s.len() - 1) as f64 * q).round() as usize]
}

/// States from levels. `absolute` says the levels are dBFS, so a channel whose loud level is under `SILENT_DBFS` is off
/// throughout (a stem the track does not use); band levels from a spectrogram are on their own scale and are only
/// compared with each other.
pub fn classify(name: &str, db: Vec<f64>, absolute: bool) -> Activity {
    let ref_db = percentile(&db, 0.95);
    let silent = absolute && ref_db < SILENT_DBFS;
    let state: Vec<u8> = db
        .iter()
        .map(|d| {
            if silent || *d < ref_db - OFF_DB {
                OFF
            } else if *d < ref_db - QUIET_DB {
                QUIET
            } else {
                LOUD
            }
        })
        .collect();
    let on: Vec<bool> = state.iter().map(|s| *s != OFF).collect();
    let held = smooth(&on, GAP, MIN_RUN);
    Activity { name: name.to_string(), db, ref_db, state, held, weight: if absolute { STEM_WEIGHT } else { BAND_WEIGHT } }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn states_are_relative_to_the_loud_level() {
        // a bass that plays, stops (its tail, then bleed), and plays again quieter
        let db = vec![-16.0, -15.0, -18.0, -15.0, -35.0, -60.0, -70.0, -72.0, -28.0, -27.0, -16.0, -15.0];
        let a = classify("bass", db, true);
        assert_eq!(a.text(), "LLLLq...qqLL", "{a:?}");
        assert!(a.on(0) && !a.on(5));
        // the same shape 30 dB quieter is the same states
        let b = classify("bass", a.db.iter().map(|d| d - 30.0).collect(), true);
        assert_eq!(b.state, a.state);
        // a stem at -80 dBFS throughout is not used
        let c = classify("vocals", vec![-80.0, -78.0, -95.0], true);
        assert_eq!(c.text(), "...");
        // band levels are only relative: no absolute floor
        let d = classify("low", vec![-120.0, -121.0, -160.0], false);
        assert_eq!(d.text(), "LL.");
    }

    #[test]
    fn smoothing_closes_gaps_and_drops_blips() {
        let on = |s: &str| s.chars().map(|c| c == '#').collect::<Vec<bool>>();
        let txt = |v: Vec<bool>| v.iter().map(|h| if *h { '#' } else { '-' }).collect::<String>();
        // vocal phrases with gaps of 1 to 3 bars are one passage; a gap of 4 is not; a lone bar is a tail
        assert_eq!(txt(smooth(&on("##-##---##----##------#---"), 4, 2)), "##########----##----------");
        // a gap at the edges is not closed (nothing plays before it)
        assert_eq!(txt(smooth(&on("--####"), 4, 2)), "--####");
    }

    #[test]
    fn levels_of_bars() {
        let sr = 1000.0;
        // two bars of 1000 samples: a full-scale square wave, then silence
        let mono: Vec<f32> = (0..2000).map(|i| if i < 1000 { if i % 2 == 0 { 1.0 } else { -1.0 } } else { 0.0 }).collect();
        let db = bar_db(&mono, &[0.0, sr], sr);
        assert!(db[0].abs() < 1e-6, "{db:?}");
        assert!(db[1] < -150.0, "{db:?}");
    }
}
