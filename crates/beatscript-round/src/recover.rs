//! Recovery by analysis by synthesis (docs/ROUNDTRIP.md, sections 1, 3 and 10).
//!
//! 1. Grid. A `beatscript` render: tempo and bar count from its length (`bars * 240 / bpm` seconds), the tempo family
//!    settled by where the onsets fall. Any other audio: the onset tracker (`onset`): tempo, beats, downbeat.
//! 2. Bars. Every bar of every channel (the mix, or each stem) gets a feature; equal bars are clustered into bar
//!    types (`structure`).
//! 3. Per bar type: the bars of the type laid end to end make a short track of their own, and the rung-1 machine
//!    recovers its one repeating bar: orthogonal matching pursuit over rendered single-event templates in a
//!    phase-blind band-power space (`spec`), then a hill climb where every move is judged by really rendering it
//!    with `beatscript`, then (for a render) the velocities. For a render the judge is exact; for other audio it is
//!    blind to the overall level.
//! 4. Structure: each part's pattern in each bar, and the sections that describe them in the fewest words
//!    (`structure::segment`), written as BeatScript 2 (`song`).
//! 5. Score: L0 (samples) and, with a reference, L1/L2 (`same_as`) for a render; per-section perceptual scores
//!    (`perceptual`) for everything.

use std::collections::{BTreeMap, HashSet, VecDeque};
use std::sync::Mutex;

use crate::activity::{self, Activity};
use crate::beatscript::{self, BeatscriptCli};
use crate::dynamics;
use crate::model::{note_name, triads, State, Vel, DRUMS, FLIPPABLE, MONOS, STEPS};
use crate::onset;
use crate::perceptual::{self, Features, Scores};
use crate::score::{self, L0};
use crate::song::{self, Pattern, Song};
use crate::sound;
use crate::spec::{band_weights, spec_of, Spec, HOP, NFFT};
use crate::structure::{self, SegCosts, REST};
use crate::tempomap::{self, Map};
use crate::vel;
use crate::wav::Pcm;

#[derive(Clone, Debug)]
pub struct Options {
    pub bass_voices: Vec<String>,
    pub pad_voices: Vec<String>,
    pub lead_voices: Vec<String>,
    pub vox_voices: Vec<String>,
    /// MIDI ranges tried for each monophonic role.
    pub bass_notes: (u8, u8),
    pub lead_notes: (u8, u8),
    pub vox_notes: (u8, u8),
    /// Concurrent `beatscript render` processes.
    pub jobs: usize,
    pub verbose: bool,
    /// Treat the input as audio that is not a `beatscript` render even when its length fits a render's grid.
    pub perceptual: bool,
    /// At most this many bar types per channel (the closest are merged).
    pub max_types: usize,
    /// At most this many bars of a type are laid end to end for its recovery.
    pub type_bars: usize,
    /// Rounds of the render-scored climb for audio that is not a render.
    pub climb_rounds: usize,
    /// Cluster threshold: max(floor, scale * the median distance from a bar to its nearest other bar).
    pub cluster_floor: f64,
    pub cluster_scale: f64,
    /// Fit voices, kits, velocities and deck controls to the input (`sound`; audio that is not a render only).
    pub sound: bool,
    /// Fit each deck's level per section so that sections keep their loudness relative to each other (`dynamics`;
    /// audio that is not a render only, after the sound fit).
    pub dynamics: bool,
    /// Section typing by stem activity as well as bar types (`activity`; audio that is not a render only).
    pub activity: bool,
    /// Fit the tonal parts' onsets, rests and holds to their stems (`rhythm`, in the sound fit; section 14).
    pub rhythm: bool,
    /// After the rhythm, refit each tonal part's voice, length and velocity with each of its best rhythm candidates,
    /// keep a pair only if its stem's judge rises, and keep the set only if the mix's judge rises (section 16).
    pub joint: bool,
    /// Per-beat times from outside the crate (`--beats`, e.g. Beat This!), for the tempo map (section 15); the crate's
    /// own tracker gives them when there are none.
    pub beats: Option<crate::tempomap::Beats>,
}

impl Default for Options {
    fn default() -> Options {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect();
        Options {
            bass_voices: s(&["sub-bass", "bass", "fm-bass"]),
            pad_voices: s(&["warm-pad", "pad", "strings"]),
            lead_voices: s(&["lead", "bright-pluck", "detuned-saw", "pwm-lead"]),
            vox_voices: s(&["voice-choir-aah", "lead"]),
            bass_notes: (28, 64),
            lead_notes: (55, 91),
            vox_notes: (50, 81),
            jobs: 4,
            verbose: false,
            perceptual: false,
            max_types: 24,
            type_bars: 8,
            climb_rounds: 8,
            cluster_floor: 0.02,
            cluster_scale: 3.0,
            sound: true,
            dynamics: true,
            activity: true,
            rhythm: true,
            joint: true,
            beats: None,
        }
    }
}

/// One input to recover: the mix, or one stem, and the roles it may hold.
pub struct Channel {
    pub name: String,
    pub pcm: Pcm,
    pub roles: Vec<String>,
}

impl Channel {
    /// The roles a stem of `demucs-rs` (drums, bass, other, vocals) or the mix maps to.
    pub fn roles_for(name: &str) -> Vec<String> {
        let v: Vec<&str> = match name {
            "drums" => DRUMS.to_vec(),
            "bass" => vec!["bass"],
            "other" => vec!["harmony", "lead"],
            "vocals" => vec!["vox"],
            _ => vec!["kick", "snare", "hihat", "clap", "bass", "harmony", "lead"],
        };
        v.into_iter().map(String::from).collect()
    }
}

#[derive(Clone, Debug)]
pub struct SectionReport {
    pub name: String,
    /// Bars [start, end), counted from the first downbeat.
    pub start: usize,
    pub end: usize,
    pub scores: Scores,
}

#[derive(Debug)]
pub struct Report {
    pub text: String,
    /// `None` for audio that is not a render (no sample comparison is meaningful).
    pub l0: Option<L0>,
    pub same_as: Option<(bool, Vec<String>)>,
    pub exact: bool,
    pub bpm: f64,
    pub tracked_bpm: Option<f64>,
    /// The first downbeat, in seconds of the input.
    pub origin: f64,
    pub bars: usize,
    pub sections: Vec<SectionReport>,
    pub overall: Scores,
    /// Per channel (stem), its roles rendered alone against it.
    pub channel_scores: Vec<(String, Scores)>,
    /// The scorer's terms (`perceptual::judge`): the mix, then each stem's parts rendered alone (other audio only).
    pub judged: Vec<(String, perceptual::judge::Judged)>,
    /// The recovered program rendered (44.1 kHz), aligned with `origin`.
    pub render: Pcm,
    /// The tempo map (section 15): one tempo, or the curve the program writes.
    pub map: Map,
    pub log: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Key {
    Drum(String),
    Mono { role: String, inst: String, midi: u8 },
    Chord { chord: String, inst: String },
}

impl Key {
    fn role(&self) -> &str {
        match self {
            Key::Drum(d) => d,
            Key::Mono { role, .. } => role,
            Key::Chord { .. } => "harmony",
        }
    }
}

/// A rendered single event, as band powers.
struct Template {
    key: Key,
    /// nf frames x bands, starting at analysis frame `k0` of the template's own render.
    feat: Vec<f32>,
    nf: usize,
    k0: i64,
    /// Sample position the template's event had in its own render.
    p0: i64,
}

#[derive(Clone, Copy, Debug)]
pub struct Grid {
    pub bpm: f64,
    pub bars: u32,
}

impl Grid {
    fn bar_frames(&self) -> f64 {
        240.0 / self.bpm * 44100.0
    }
    fn step_frames(&self) -> f64 {
        self.bar_frames() / STEPS as f64
    }
    /// The frame an event of a step starts on: the renderer places an event on the next whole frame.
    fn pos(&self, bar: u32, step: usize) -> usize {
        (((bar as usize * STEPS + step) as f64) * self.step_frames()).ceil() as usize
    }
}

/// (bpm, bars) a render of `frames` frames could be: whole or half BPM in 60..=200, nearest 120 first.
pub fn grid_candidates(frames: usize, sr: u32) -> Vec<(f64, u32)> {
    let secs = frames as f64 / sr as f64;
    let mut v = Vec::new();
    for bars in 1..=4096u32 {
        let bpm = 240.0 * bars as f64 / secs;
        if bpm > 200.5 {
            break;
        }
        let r = (bpm * 2.0).round() / 2.0;
        // A render's length is bars * 240 / bpm seconds to the frame: within 3 frames, not 0.01 bpm.
        if (bpm - r).abs() < bpm * 3.0 / frames as f64 && (60.0..=200.0).contains(&r) {
            v.push((r, bars));
        }
    }
    v.sort_by(|a, b| (a.0 - 120.0).abs().partial_cmp(&(b.0 - 120.0).abs()).unwrap());
    v
}

pub(crate) fn par_map<T: Send, R: Send>(items: Vec<T>, jobs: usize, f: impl Fn(T) -> R + Sync) -> Vec<R> {
    let n = items.len();
    let queue = Mutex::new(items.into_iter().enumerate().collect::<VecDeque<_>>());
    let out: Mutex<Vec<Option<R>>> = Mutex::new((0..n).map(|_| None).collect());
    std::thread::scope(|s| {
        for _ in 0..jobs.max(1).min(n.max(1)) {
            s.spawn(|| loop {
                let job = queue.lock().unwrap().pop_front();
                let Some((i, item)) = job else { break };
                let r = f(item);
                out.lock().unwrap()[i] = Some(r);
            });
        }
    });
    out.into_inner().unwrap().into_iter().map(|x| x.unwrap()).collect()
}

/// Solve the (small, symmetric) normal equations by Gaussian elimination with partial pivoting.
fn solve(gram: &[Vec<f64>], rhs: &[f64]) -> Vec<f64> {
    let n = rhs.len();
    let mut m: Vec<Vec<f64>> = (0..n)
        .map(|i| {
            let mut row = gram[i].clone();
            row[i] += 1e-9 * gram[i][i].abs().max(1e-30); // a hair of ridge keeps duplicates solvable
            row.push(rhs[i]);
            row
        })
        .collect();
    for i in 0..n {
        let p = (i..n).max_by(|a, b| m[*a][i].abs().partial_cmp(&m[*b][i].abs()).unwrap()).unwrap();
        m.swap(i, p);
        let d = m[i][i];
        if d.abs() < 1e-300 {
            continue;
        }
        for r in 0..n {
            if r != i {
                let f = m[r][i] / d;
                if f != 0.0 {
                    for c in i..=n {
                        let x = m[i][c];
                        m[r][c] -= f * x;
                    }
                }
            }
        }
    }
    (0..n).map(|i| if m[i][i].abs() < 1e-300 { 0.0 } else { m[i][n] / m[i][i] }).collect()
}

/// Onset strength: the rise of a short amplitude envelope over the mean of the 8 hops before it (hop 128 frames).
fn onset_flux(pcm: &Pcm) -> Vec<f32> {
    let hop = 128;
    let s = &pcm.samples;
    let n = s.len() / 2 / hop;
    let env: Vec<f32> = (0..n).map(|k| s[k * hop * 2..(k + 1) * hop * 2].iter().map(|x| (*x as f32).abs()).sum::<f32>() / (hop * 2) as f32).collect();
    (0..n)
        .map(|k| {
            let lo = k.saturating_sub(8);
            let prev = if k > lo { env[lo..k].iter().sum::<f32>() / (k - lo) as f32 } else { 0.0 };
            (env[k] - prev).max(0.0)
        })
        .collect()
}

/// Choose the tempo and bar count that fit a render's length. They come in a family (62 x 4, 93 x 6, 124 x 8, ...),
/// so the length cannot say which. The onsets can: the right lattice of sixteenth steps catches onset mass the same
/// lattice shifted by half a step does not. Of the lattices within 10% of the best, the one at the tempo the onset
/// tracker heard (x1, within 3%) wins, else the coarsest (fewest bars): a half-tempo lattice also covers every
/// onset of a beat on the 8ths (arrange-every-n's 124 lost to 62 by 10% on contrast alone). `None` when the length is
/// no render's.
fn pick_render_grid(pcm: &Pcm, tracked: Option<f64>, log: &mut Vec<String>) -> Option<Grid> {
    let cands = grid_candidates(pcm.frames(), 44100);
    if cands.is_empty() {
        return None;
    }
    if cands.len() == 1 {
        return Some(Grid { bpm: cands[0].0, bars: cands[0].1 });
    }
    let flux = onset_flux(pcm);
    let hop = 128.0;
    let cover = |grid: Grid, shift: f64| -> f64 {
        let mut c = 0f64;
        for b in 0..grid.bars {
            for step in 0..STEPS {
                let p = (grid.pos(b, step) as f64 + shift * grid.step_frames()) / hop;
                let (lo, hi) = ((p - 4.0).max(0.0) as usize, ((p + 4.0) as usize).min(flux.len().saturating_sub(1)));
                if lo <= hi {
                    c += flux[lo..=hi].iter().fold(0f32, |m, x| m.max(*x)) as f64;
                }
            }
        }
        c
    };
    let mut scored: Vec<(f64, Grid)> = Vec::new();
    for (bpm, bars) in cands {
        let grid = Grid { bpm, bars };
        let contrast = cover(grid, 0.0) - cover(grid, 0.5);
        log.push(format!("grid candidate {bpm} bpm x {bars} bars: onset lattice contrast {contrast:.3}"));
        scored.push((contrast, grid));
    }
    let top = scored.iter().map(|x| x.0).fold(f64::MIN, f64::max);
    let near: Vec<&(f64, Grid)> = scored.iter().filter(|x| x.0 >= 0.9 * top).collect();
    if let Some(t) = tracked {
        if let Some(g) = near.iter().filter(|x| (x.1.bpm / t - 1.0).abs() < 0.03).max_by(|a, b| a.0.partial_cmp(&b.0).unwrap()) {
            return Some(g.1);
        }
    }
    Some(near.iter().min_by_key(|x| x.1.bars).unwrap().1)
}

/// Render the single-event templates for every role in `roles`: the event at slot 0 of every bar, 2 bars
/// rendered, bar 1's frames kept (so the previous bar's tail is in it, as it is in a loop).
fn build_bank(cli: &BeatscriptCli, opts: &Options, bpm: f64, roles: &HashSet<String>) -> Vec<Template> {
    let base = State::new(bpm, 2);
    let mut items: Vec<(Key, State, f64)> = Vec::new();
    for d in DRUMS {
        if roles.contains(d) {
            items.push((Key::Drum(d.to_string()), base.with_drum(d, 0), 4.0));
        }
    }
    for role in MONOS {
        if !roles.contains(role) {
            continue;
        }
        let (voices, (lo, hi)) = match role {
            "bass" => (&opts.bass_voices, opts.bass_notes),
            "lead" => (&opts.lead_voices, opts.lead_notes),
            _ => (&opts.vox_voices, opts.vox_notes),
        };
        for inst in voices {
            for midi in lo..=hi {
                items.push((Key::Mono { role: role.to_string(), inst: inst.clone(), midi }, base.with_mono(role, inst, 0, midi), 4.0));
            }
        }
    }
    if roles.contains("harmony") {
        for inst in &opts.pad_voices {
            for chord in triads() {
                items.push((Key::Chord { chord: chord.clone(), inst: inst.clone() }, base.with_chord(&chord, inst), 16.0));
            }
        }
    }
    let one = |(key, st, win_steps): (Key, State, f64)| -> Option<Template> {
        let pcm = cli.render(&st.text()).ok()?;
        let s = spec_of(&pcm.samples, 44100.0);
        let bar = 240.0 / st.bpm * 44100.0;
        let p0 = bar.ceil() as i64;
        let k0 = ((p0 - NFFT as i64) / HOP as i64).max(0);
        let win = (bar / STEPS as f64 * win_steps) as i64;
        let k_end = ((p0 + win) / HOP as i64).min(s.frames as i64 - 1);
        if k_end < k0 {
            return None;
        }
        let nf = (k_end - k0 + 1) as usize;
        let feat: Vec<f32> = s.data[k0 as usize * s.bands..(k0 as usize + nf) * s.bands].to_vec();
        if feat.iter().all(|x| *x == 0.0) {
            return None;
        }
        Some(Template { key, feat, nf, k0, p0 })
    };
    par_map(items, opts.jobs, one).into_iter().flatten().collect()
}

struct Recoverer<'a> {
    beatscript: &'a BeatscriptCli,
    opts: &'a Options,
    bank: &'a [Template],
    /// Weighted squared norm of each bank template against this target's band weights.
    norms: Vec<f64>,
    target_pcm: &'a Pcm,
    target: Spec,
    w: Vec<f32>,
    target_energy: f64,
    /// A `beatscript` render: judge by exact spectral distance and samples; otherwise level-blind.
    exact: bool,
    roles: Vec<String>,
    /// The bars of the grid that are this type's (the pursuit and every probe look at these only). A render is
    /// recovered against the whole track with its bars in place, since a `vel=lo..hi` hash and a pad's tails depend
    /// on where a bar is; other audio against a track of the type's bars laid end to end (every bar of it).
    bars: Vec<u32>,
    /// A render whose probe bars have only bars of this type before them: a loop of the bar then sounds as the
    /// target does sample for sample (noise voices, tails, a limiter's state), so velocities are judged by samples.
    /// Otherwise by the spectrum, which those differences barely touch.
    sample_judge: bool,
    log: Vec<String>,
    prefix: String,
    /// At most this many climb rounds (other audio: a type recovered afresh after the first gets fewer).
    climb_cap: usize,
}

impl<'a> Recoverer<'a> {
    #[allow(clippy::too_many_arguments)]
    fn new(beatscript: &'a BeatscriptCli, opts: &'a Options, bank: &'a [Template], target_pcm: &'a Pcm, exact: bool, roles: Vec<String>, bars: Vec<u32>, bpm: f64, prefix: String) -> Option<Recoverer<'a>> {
        let target = spec_of(&target_pcm.samples, 44100.0);
        if target.frames == 0 || bars.is_empty() {
            return None;
        }
        let mut w = band_weights(&target);
        if !exact {
            // Other audio: every band's squared error counts alike, and every octave alike. `band_weights` makes each
            // band's summed power count as 1, but the error is in squared power, so a band counted by its peak level:
            // the kick's bands outweighed a hihat's by 20 to 30 dB, and a drum stem's hats were never proposed (the
            // pursuit stopped at kick and clap with 96% of the signal unexplained). The bands are also one a bin below
            // 400 Hz and a sixth of an octave above, so by count the low end outweighed the highs about four to one.
            // A band far below the rest (an mp3's empty top octave) is floored 20 dB under the median band, so that a
            // template's energy there is not punished without bound.
            let oct = octave_shares();
            let nb = target.bands;
            let sq: Vec<f64> = (0..nb).map(|b| (0..target.frames).map(|f| (target.data[f * nb + b] as f64).powi(2)).sum()).collect();
            let mut sorted = sq.clone();
            sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let floor = (sorted[nb / 2] * 1e-4).max(1e-24);
            for (b, x) in w.iter_mut().enumerate() {
                *x = (oct[b] / sq[b].max(floor)) as f32;
            }
        }
        let bar = 240.0 / bpm * 44100.0;
        let mut target_energy = 0f64;
        for b in &bars {
            let (from, to) = bar_frames_of(bar, *b, target.frames);
            for f in from..to {
                target_energy += target.row(f).iter().enumerate().map(|(i, x)| (x * x * w[i]) as f64).sum::<f64>();
            }
        }
        if target_energy == 0.0 {
            return None;
        }
        let norms = bank
            .iter()
            .map(|t| (0..t.nf).map(|j| (0..target.bands).map(|b| (t.feat[j * target.bands + b].powi(2) * w[b]) as f64).sum::<f64>()).sum())
            .collect();
        let mut rc = Recoverer { beatscript, opts, bank, norms, target_pcm, target, w, target_energy, exact, roles, bars, sample_judge: false, log: Vec::new(), prefix, climb_cap: usize::MAX };
        let last = *rc.probe_window(Grid { bpm, bars: 0 }).last().unwrap();
        rc.sample_judge = exact && (0..last).all(|b| rc.bars.contains(&b));
        Some(rc)
    }

    fn say(&mut self, s: String) {
        let s = format!("{}{s}", self.prefix);
        if self.opts.verbose {
            eprintln!("{s}");
        }
        self.log.push(s);
    }

    fn has(&self, role: &str) -> bool {
        self.roles.iter().any(|r| r == role)
    }

    fn allow(&self, k: &Key, step: usize) -> bool {
        if !self.has(k.role()) {
            return false;
        }
        match k {
            // In a render the pad is far quieter than the rest: the pursuit leaves it to the climb, which sees what
            // is left (rung 1). In other audio a pad can be the loudest thing in its stem.
            Key::Chord { .. } => !self.exact && step == 0,
            _ => true,
        }
    }

    /// Weighted inner product of a template with a spectrogram-shaped buffer, the template placed `delta` frames on.
    fn wdot_placed(&self, buf: &[f32], t: &Template, delta: i64) -> f64 {
        let bands = self.target.bands;
        let mut c = 0f64;
        for j in 0..t.nf {
            let k = t.k0 + j as i64 + delta;
            if k < 0 || k as usize >= self.target.frames {
                continue;
            }
            let (a, b) = (&buf[k as usize * bands..(k as usize + 1) * bands], &t.feat[j * bands..(j + 1) * bands]);
            for i in 0..bands {
                c += (a[i] * b[i] * self.w[i]) as f64;
            }
        }
        c
    }

    fn delta(&self, grid: Grid, t: &Template, bar: u32, step: usize) -> i64 {
        ((grid.pos(bar, step) as i64 - t.p0) as f64 / HOP as f64).round() as i64
    }

    /// Render a state (every bar).
    fn eval(&self, st: &State) -> Result<Pcm, String> {
        if st.is_empty() {
            return Ok(Pcm { sr: 44100, samples: Vec::new() });
        }
        self.beatscript.render(&st.text())
    }

    fn eval_n(&self, st: &State, bars: u32) -> Result<Pcm, String> {
        let mut probe = st.clone();
        probe.bars = bars.min(st.bars).max(1);
        self.eval(&probe)
    }

    /// The bars a probe compares: two of the type's (four for other audio), those whose bar before is of the type too
    /// first. Such a bar sounds as the loop does, tails included; the first bar of a run carries the tails of a
    /// different bar, and a render of the loop has none before its first.
    fn probe_window(&self, _grid: Grid) -> Vec<u32> {
        let n = if self.exact { 2 } else { 4 };
        let mut v: Vec<u32> = self.bars.iter().copied().filter(|b| *b > 0 && self.bars.contains(&(b - 1))).take(n).collect();
        for b in &self.bars {
            if v.len() >= n {
                break;
            }
            if !v.contains(b) {
                v.push(*b);
            }
        }
        v.sort();
        v
    }

    /// Spectral distance between a render of `st` and the target over the probe bars.
    fn eval_probe(&self, st: &State, grid: Grid) -> Result<f64, String> {
        let win = self.probe_window(grid);
        let pcm = self.eval_n(st, win.last().unwrap() + 1)?;
        let cand = spec_of(&pcm.samples, 44100.0);
        let bar = 240.0 / st.bpm * 44100.0;
        let ranges: Vec<(usize, usize)> = win.iter().map(|b| bar_frames_of(bar, *b, self.target.frames)).collect();
        Ok(self.spec_error_over(&cand, &ranges))
    }

    /// `eval_probe` over the target's own weighted energy in the probe bars: 0 is a perfect fit, 1 is silence.
    fn probe_rel(&self, st: &State, grid: Grid) -> Result<f64, String> {
        let bar = 240.0 / st.bpm * 44100.0;
        let bands = self.target.bands;
        let mut e = 0f64;
        for b in self.probe_window(grid) {
            let (from, to) = bar_frames_of(bar, b, self.target.frames);
            e += (from..to).map(|f| (0..bands).map(|k| (self.target.row(f)[k].powi(2) * self.w[k]) as f64).sum::<f64>()).sum::<f64>();
        }
        Ok(self.eval_probe(st, grid)? / e.max(1e-30))
    }

    /// `spec_error` over several frame ranges, with one gain for all of them.
    fn spec_error_over(&self, cand: &Spec, ranges: &[(usize, usize)]) -> f64 {
        if self.exact || ranges.len() == 1 {
            return ranges.iter().map(|(a, b)| self.spec_error(cand, *a, *b)).sum();
        }
        let bands = self.target.bands;
        let (mut tc, mut cc) = (0f64, 0f64);
        for (a, b) in ranges {
            for f in *a..(*b).min(cand.frames) {
                let (t, c) = (self.target.row(f), cand.row(f));
                for k in 0..bands {
                    tc += (t[k] * c[k] * self.w[k]) as f64;
                    cc += (c[k] * c[k] * self.w[k]) as f64;
                }
            }
        }
        let g = if cc > 0.0 { (tc / cc).max(0.0) as f32 } else { 0.0 };
        let mut e = 0f64;
        for (a, b) in ranges {
            for f in *a..*b {
                let t = self.target.row(f);
                let c = if f < cand.frames { Some(cand.row(f)) } else { None };
                for k in 0..bands {
                    let d = t[k] - c.map_or(0.0, |r| g * r[k]);
                    e += (d * d * self.w[k]) as f64;
                }
            }
        }
        e
    }

    /// Weighted squared band-power error over target frames [from, to); frames the candidate lacks count as
    /// silence. For audio that is not a render, the candidate is first scaled by the gain that fits it best.
    fn spec_error(&self, cand: &Spec, from: usize, to: usize) -> f64 {
        let bands = self.target.bands;
        let g = if self.exact {
            1.0f32
        } else {
            let (mut tc, mut cc) = (0f64, 0f64);
            for f in from..to.min(cand.frames) {
                let (t, c) = (self.target.row(f), cand.row(f));
                for b in 0..bands {
                    tc += (t[b] * c[b] * self.w[b]) as f64;
                    cc += (c[b] * c[b] * self.w[b]) as f64;
                }
            }
            if cc > 0.0 {
                (tc / cc).max(0.0) as f32
            } else {
                0.0
            }
        };
        let mut e = 0f64;
        for f in from..to {
            let t = self.target.row(f);
            let c = if f < cand.frames { Some(cand.row(f)) } else { None };
            for b in 0..bands {
                let d = t[b] - c.map_or(0.0, |r| g * r[b]);
                e += (d * d * self.w[b]) as f64;
            }
        }
        e
    }

    /// Squared sample error of `pcm` against the target over interleaved samples [from, to).
    fn wave_error(&self, pcm: &Pcm, from: usize, to: usize) -> f64 {
        let t = &self.target_pcm.samples;
        (from..to.min(t.len())).map(|i| (t[i] as f64 - pcm.samples.get(i).copied().unwrap_or(0) as f64).powi(2)).sum()
    }

    /// Predicted reduction of the weighted error from adding template `ti` at `step` on every bar, against residual `r`.
    fn predict(&self, grid: Grid, r: &[f32], ti: usize, step: usize) -> f64 {
        let t = &self.bank[ti];
        let mut c = 0f64;
        for b in &self.bars {
            c += self.wdot_placed(r, t, self.delta(grid, t, *b, step));
        }
        if c <= 0.0 || self.norms[ti] <= 0.0 {
            0.0
        } else {
            c * c / (self.bars.len() as f64 * self.norms[ti])
        }
    }

    /// The pursuit's column: the template placed at `step` of every bar.
    fn column(&self, grid: Grid, t: &Template, step: usize) -> Vec<f32> {
        let bands = self.target.bands;
        let mut v = vec![0f32; self.target.frames * bands];
        for b in &self.bars {
            let d = self.delta(grid, t, *b, step);
            for j in 0..t.nf {
                let k = t.k0 + j as i64 + d;
                if k < 0 || k as usize >= self.target.frames {
                    continue;
                }
                for i in 0..bands {
                    v[k as usize * bands + i] += t.feat[j * bands + i];
                }
            }
        }
        v
    }

    fn gdot(&self, a: &[f32], b: &[f32]) -> f64 {
        let bands = self.target.bands;
        let mut c = 0f64;
        for (i, (x, y)) in a.iter().zip(b).enumerate() {
            c += (x * y * self.w[i % bands]) as f64;
        }
        c
    }

    /// Orthogonal matching pursuit: pick the (template, step) that explains the most of what is left, refit all
    /// gains together (least squares, no negative gains), repeat. Joint refitting is the point: a kick and a bass
    /// share the low end, so judging one hit at a time against a residual that still holds the other misleads.
    fn omp(&mut self, grid: Grid, max_sel: usize, floor: f64) -> (Vec<(usize, usize, f64)>, f64) {
        struct Col {
            ti: usize,
            step: usize,
            v: Vec<f32>,
        }
        let mut sel: Vec<Col> = Vec::new();
        let mut gram: Vec<Vec<f64>> = Vec::new();
        let mut rhs: Vec<f64> = Vec::new();
        let mut gains: Vec<f64> = Vec::new();
        let mut banned: HashSet<(usize, usize)> = HashSet::new();
        let mut r = self.target.data.clone();
        let mut r_energy = self.target_energy;
        let mut guard = 0;
        while sel.len() < max_sel && guard < max_sel * 3 {
            guard += 1;
            let cands: Vec<(usize, usize)> = (0..self.bank.len())
                .flat_map(|ti| (0..STEPS).map(move |s| (ti, s)))
                .filter(|(ti, step)| self.allow(&self.bank[*ti].key, *step) && !banned.contains(&(*ti, *step)) && !sel.iter().any(|c| c.ti == *ti && c.step == *step))
                .collect();
            let rr = &r;
            let scored = par_map(cands, self.opts.jobs, |(ti, step)| (self.predict(grid, rr, ti, step), ti, step));
            let best = scored.into_iter().fold(None, |b: Option<(f64, usize, usize)>, x| if b.map_or(true, |b| x.0 > b.0) { Some(x) } else { b });
            let Some((p, ti, step)) = best else { break };
            if p < floor * self.target_energy {
                break;
            }
            let v = self.column(grid, &self.bank[ti], step);
            let mut row: Vec<f64> = sel.iter().map(|c| self.gdot(&c.v, &v)).collect();
            let selfdot = self.gdot(&v, &v);
            for (j, x) in row.iter().enumerate() {
                gram[j].push(*x);
            }
            row.push(selfdot);
            gram.push(row);
            rhs.push(self.gdot(&self.target.data, &v));
            sel.push(Col { ti, step, v });
            // A negative gain means the column explains nothing by itself: drop the worst and refit.
            loop {
                gains = solve(&gram, &rhs);
                let worst = (0..sel.len()).min_by(|a, b| gains[*a].partial_cmp(&gains[*b]).unwrap());
                match worst {
                    Some(w) if gains[w] < 0.0 => {
                        banned.insert((sel[w].ti, sel[w].step));
                        sel.remove(w);
                        gram.remove(w);
                        for row in gram.iter_mut() {
                            row.remove(w);
                        }
                        rhs.remove(w);
                    }
                    _ => break,
                }
            }
            r.copy_from_slice(&self.target.data);
            for (c, g) in sel.iter().zip(&gains) {
                let g = *g as f32;
                for (x, y) in r.iter_mut().zip(&c.v) {
                    *x -= g * y;
                }
            }
            r_energy = r.iter().enumerate().map(|(i, x)| (x * x * self.w[i % self.target.bands]) as f64).sum();
        }
        (sel.iter().zip(&gains).map(|(c, g)| (c.ti, c.step, *g)).collect(), r_energy)
    }

    /// The pursuit's selection as a bar: drums as found; per tonal role the voice that explains the most, one note
    /// a step; the strongest chord.
    fn state_from_selection(&self, grid: Grid, sel: &[(usize, usize, f64)]) -> State {
        let mut st = State::new(grid.bpm, grid.bars);
        let power = |ti: usize, g: f64| g * g * self.norms[ti];
        // per role, the voice with the most explained power
        let mut by_inst: BTreeMap<(String, String), f64> = BTreeMap::new();
        for (ti, _, g) in sel {
            match &self.bank[*ti].key {
                Key::Mono { role, inst, .. } => *by_inst.entry((role.clone(), inst.clone())).or_default() += power(*ti, *g),
                Key::Chord { inst, .. } => *by_inst.entry(("harmony".into(), inst.clone())).or_default() += power(*ti, *g),
                _ => {}
            }
        }
        let voice = |role: &str| by_inst.iter().filter(|((r, _), _)| r == role).max_by(|a, b| a.1.partial_cmp(b.1).unwrap()).map(|((_, i), _)| i.clone());
        // A render's gains are all near one level (1 for a loop of few parts; a fuller mix is mixed down, to about
        // 0.5 in multi-arrange's drop), so a render keeps a hit at 0.3 of its role's strongest, the role being at
        // least 0.08 of the loudest. Other audio has its own level: a quarter of the role's strongest.
        let mut role_max: BTreeMap<String, f64> = BTreeMap::new();
        for (ti, _, g) in sel {
            let e = role_max.entry(self.bank[*ti].key.role().to_string()).or_default();
            *e = e.max(*g);
        }
        let top = role_max.values().cloned().fold(0.0, f64::max);
        let keep = |ti: usize, g: f64| {
            let rm = role_max[self.bank[ti].key.role()];
            if self.exact {
                g >= 0.3 * rm && rm >= 0.08 * top && g >= 0.03
            } else {
                g >= 0.25 * rm
            }
        };
        let mut notes: Vec<(f64, String, usize, u8, String)> = Vec::new();
        let mut best_chord: Option<(f64, String, String)> = None;
        for (ti, step, g) in sel {
            if !keep(*ti, *g) {
                continue;
            }
            match &self.bank[*ti].key {
                Key::Drum(d) => st = st.with_drum(d, *step),
                Key::Mono { role, inst, midi } if Some(inst) == voice(role).as_ref() => notes.push((*g, role.clone(), *step, *midi, inst.clone())),
                Key::Chord { chord, inst } if Some(inst) == voice("harmony").as_ref() => {
                    let p = power(*ti, *g);
                    if best_chord.as_ref().map_or(true, |b| p > b.0) {
                        best_chord = Some((p, chord.clone(), inst.clone()));
                    }
                }
                _ => {}
            }
        }
        notes.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
        let mut taken: HashSet<(String, usize)> = HashSet::new();
        for (_, role, step, midi, inst) in notes {
            if taken.insert((role.clone(), step)) {
                st = st.with_mono(&role, &inst, step, midi);
            }
        }
        if let Some((_, c, i)) = best_chord {
            st = st.with_chord(&c, &i);
        }
        st
    }

    /// The best few events not in `st`, by what they would explain of what the current render leaves
    /// unexplained: the pursuit's proposals again, with every event already present subtracted.
    /// Drums also come as whole sets (every step above a fraction of the best), since a lone retriggered hit
    /// looks wrong until its neighbours are there.
    fn proposals(&self, grid: Grid, st: &State) -> Result<Vec<(String, State)>, String> {
        let pcm = self.eval(st)?;
        let cand = spec_of(&pcm.samples, 44100.0);
        let bands = self.target.bands;
        let mut r = self.target.data.clone();
        for f in 0..cand.frames.min(self.target.frames) {
            for b in 0..bands {
                r[f * bands + b] -= cand.data[f * bands + b];
            }
        }
        let mut items: Vec<(usize, usize, State, usize)> = Vec::new();
        for (ti, t) in self.bank.iter().enumerate() {
            for step in 0..STEPS {
                if !self.has(t.key.role()) {
                    continue;
                }
                let (class, cand) = match &t.key {
                    Key::Drum(d) => {
                        if st.drums.get(d).map_or(false, |s| s[step]) {
                            continue;
                        }
                        (0, st.with_drum(d, step))
                    }
                    Key::Mono { role, inst, midi } => {
                        if let Some((i, steps)) = st.mono.get(role) {
                            if i != inst || steps[step].is_some() {
                                continue;
                            }
                        }
                        (1, st.with_mono(role, inst, step, *midi))
                    }
                    Key::Chord { chord, inst } => {
                        if st.chord.is_some() || step != 0 {
                            continue;
                        }
                        (2, st.with_chord(chord, inst))
                    }
                };
                items.push((ti, step, cand, class));
            }
        }
        let rr = &r;
        let mut scored: Vec<(usize, f64, String, State, Key, usize)> = par_map(items, self.opts.jobs, |(ti, step, cand, class)| {
            let p = self.predict(grid, rr, ti, step);
            (class, p, format!("+ {:?} @ {step}", self.bank[ti].key), cand, self.bank[ti].key.clone(), step)
        })
        .into_iter()
        .filter(|x| x.1 > 0.0)
        .collect();
        scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
        let mut per_role: BTreeMap<String, Vec<(f64, usize)>> = Default::default();
        for x in &scored {
            if let Key::Drum(d) = &x.4 {
                per_role.entry(d.clone()).or_default().push((x.1, x.5));
            }
        }
        let mut out = Vec::new();
        for (class, take) in [(0, 4), (1, 6), (2, 4)] {
            out.extend(scored.iter().filter(|x| x.0 == class).take(take).map(|x| (x.2.clone(), x.3.clone())));
        }
        for (role, v) in per_role {
            let top = v[0].0;
            for frac in [0.5, 0.25, 0.1] {
                let mut c = st.clone();
                let mut n = 0;
                for (p, step) in &v {
                    if *p >= frac * top {
                        c = c.with_drum(&role, *step);
                        n += 1;
                    }
                }
                if n > 1 {
                    out.push((format!("+ {role} x{n} (>= {frac} of the best)"), c));
                }
            }
        }
        Ok(out)
    }

    /// Hill climb from the pursuit's program. Moves: remove an event, move a tonal note, add a proposal.
    /// Each is scored by a real render of the first bars; the best improvement is taken, and the climb
    /// stops when nothing improves by half a percent.
    fn hill_climb(&mut self, grid: Grid, st: &mut State, rounds: usize) -> Result<f64, String> {
        let mut err = self.eval_probe(st, grid)?;
        for round in 0..rounds {
            let mut moves: Vec<(String, State)> = Vec::new();
            for (role, steps) in &st.drums {
                for step in 0..STEPS {
                    if steps[step] {
                        let mut c = st.clone();
                        c.drums.get_mut(role).unwrap()[step] = false;
                        moves.push((format!("- {role} @ {step}"), c));
                    }
                }
            }
            for (role, (_, steps)) in &st.mono {
                for step in 0..STEPS {
                    if let Some(m) = steps[step] {
                        let mut c = st.clone();
                        c.mono.get_mut(role).unwrap().1[step] = None;
                        moves.push((format!("- {role} @ {step}"), c));
                        for d in [12i32, -12, 1, -1, 2, -2] {
                            let n = m as i32 + d;
                            if (0..128).contains(&n) {
                                let mut c = st.clone();
                                c.mono.get_mut(role).unwrap().1[step] = Some(n as u8);
                                moves.push((format!("{role} @ {step}: {} -> {}", note_name(m), note_name(n as u8)), c));
                            }
                        }
                    }
                }
            }
            if st.chord.is_some() && !self.exact {
                let mut c = st.clone();
                c.chord = None;
                moves.push(("- chord".into(), c));
            }
            // the other deck, for a part that overlaps others (its deck's limiter is heard)
            for role in FLIPPABLE {
                let present = if role == "harmony" { st.chord.is_some() } else { st.mono.contains_key(role) };
                if present && self.exact {
                    let mut c = st.clone();
                    if !c.flip.remove(role) {
                        c.flip.insert(role.to_string());
                    }
                    moves.push((format!("{role} to deck {}", c.place(role).0), c));
                }
            }
            moves.extend(self.proposals(grid, st)?);
            moves.retain(|(_, c)| c.text() != st.text());
            if moves.is_empty() {
                break;
            }
            let scored = par_map(moves, self.opts.jobs, |(label, c)| {
                let r = self.eval_probe(&c, grid);
                (label, c, r)
            });
            let mut best: Option<(f64, String, State)> = None;
            for (label, c, r) in scored {
                let e = r?;
                if best.as_ref().map_or(true, |b| e < b.0) {
                    best = Some((e, label, c));
                }
            }
            let (e, label, c) = best.unwrap();
            if e < err * 0.995 {
                self.say(format!("climb {round}: {label}: spectral error {err:.3e} -> {e:.3e}"));
                *st = c;
                err = e;
            } else {
                break;
            }
        }
        Ok(err)
    }

    /// The fitted gain of every hit of `part` (in step order), all hits of the program refitted together
    /// against the target in feature space. A hit's gain tracks its velocity: it is the shape of the
    /// velocities, and the scale is unknown (the deck's own gain staging), which a render settles.
    fn hit_gains(&self, grid: Grid, st: &State, part: &str) -> Option<Vec<f64>> {
        let mut cols: Vec<(String, usize, Vec<f32>)> = Vec::new();
        for (role, steps) in &st.drums {
            let t = self.bank.iter().find(|t| t.key == Key::Drum(role.clone()))?;
            for step in 0..STEPS {
                if steps[step] {
                    cols.push((role.clone(), step, self.column(grid, t, step)));
                }
            }
        }
        for (role, (inst, steps)) in &st.mono {
            for step in 0..STEPS {
                if let Some(m) = steps[step] {
                    let t = self.bank.iter().find(|t| t.key == Key::Mono { role: role.clone(), inst: inst.clone(), midi: m })?;
                    cols.push((role.clone(), step, self.column(grid, t, step)));
                }
            }
        }
        // The pad has no column: take its render out of the target first, or its attack (loud in the first bar of a
        // render) is read as the hits' level.
        let mut target = self.target.data.clone();
        if st.chord.is_some() {
            if let Ok(pcm) = self.eval(&st.only(&["harmony"])) {
                let cand = spec_of(&pcm.samples, 44100.0);
                let bands = self.target.bands;
                for f in 0..cand.frames.min(self.target.frames) {
                    for b in 0..bands {
                        target[f * bands + b] -= cand.data[f * bands + b];
                    }
                }
            }
        }
        // Only the type's own bars count: a hit late in the bar rings into the next, which may be another type's and
        // is not modelled here (a lone first bar read its last hihat 15% low from the kick of the bar after it).
        let bands = self.target.bands;
        let bar = 240.0 / grid.bpm * 44100.0;
        let mut keep = vec![false; self.target.frames];
        for b in &self.bars {
            let (from, to) = bar_frames_of(bar, *b, self.target.frames);
            for k in keep.iter_mut().take(to).skip(from) {
                *k = true;
            }
        }
        let mdot = |a: &[f32], c: &[f32]| -> f64 {
            let mut t = 0f64;
            for (f, k) in keep.iter().enumerate() {
                if *k {
                    for i in 0..bands {
                        t += (a[f * bands + i] * c[f * bands + i] * self.w[i]) as f64;
                    }
                }
            }
            t
        };
        let n = cols.len();
        let gram: Vec<Vec<f64>> = (0..n).map(|i| (0..n).map(|j| mdot(&cols[i].2, &cols[j].2)).collect()).collect();
        let rhs: Vec<f64> = cols.iter().map(|c| mdot(&target, &c.2)).collect();
        let g = solve(&gram, &rhs);
        let mut out: Vec<(usize, f64)> = cols.iter().zip(&g).filter(|(c, _)| c.0 == part).map(|(c, g)| (c.1, *g)).collect();
        out.sort_by_key(|x| x.0);
        if out.is_empty() {
            None
        } else {
            Some(out.into_iter().map(|x| x.1).collect())
        }
    }

    /// Total squared sample error of the first two bars of `st`.
    /// The velocity stage's judge over the probe bars: (sample error, or the spectral one where samples cannot be
    /// compared; the spectral error).
    fn total_probe(&self, grid: Grid, st: &State) -> Result<(f64, f64), String> {
        let win = self.probe_window(grid);
        let pcm = self.eval_n(st, win.last().unwrap() + 1)?;
        let cand = spec_of(&pcm.samples, 44100.0);
        let bar = 240.0 / st.bpm * 44100.0;
        let ranges: Vec<(usize, usize)> = win.iter().map(|b| bar_frames_of(bar, *b, self.target.frames)).collect();
        let spec = self.spec_error_over(&cand, &ranges);
        if !self.sample_judge {
            return Ok((spec, spec));
        }
        Ok((win.iter().map(|b| self.wave_error(&pcm, grid.pos(*b, 0) * 2, grid.pos(b + 1, 0) * 2)).sum(), spec))
    }

    /// Choose a part's velocity. Candidates: the default, a fixed value, and every `vel=lo..hi` whose compiled net
    /// has the shape the fitted gains show (a range gives each hit a velocity from a hash of its place, so the
    /// range is read off the nets, not guessed). The winner is the candidate with the least real sample error over
    /// the whole program; the default stays unless something beats it by a percent. Only for a render.
    fn fit_velocity(&mut self, grid: Grid, st: &mut State, part: &str) -> Result<(), String> {
        let Some(gains) = self.hit_gains(grid, st, part) else { return Ok(()) };
        if gains.len() < 2 {
            return Ok(());
        }
        let (deck, written) = st.place(part);
        let hits: Vec<(usize, u8)> = if let Some((_, b)) = st.mono.get(part) {
            (0..STEPS).filter_map(|s| b[s].map(|m| (s, m))).collect()
        } else {
            st.drums.get(part).map(|d| (0..STEPS).filter(|s| d[*s]).map(|s| (s, vel::drum_note(part))).collect()).unwrap_or_default()
        };
        let g2 = gains.iter().map(|x| x * x).sum::<f64>();
        self.say(format!("velocity: {part} fitted gains {:?}", gains.iter().map(|g| (g * 1000.0).round() / 1000.0).collect::<Vec<_>>()));

        // Shape: the least-squares scale of the range's velocities onto the gains, and what is left over.
        let mut shaped: Vec<(f64, u8, u8)> = Vec::new();
        for lo in 1..=126u8 {
            for hi in (lo + 1)..=127u8 {
                let v: Vec<f64> = hits.iter().map(|(step, note)| vel::pick(deck, written, 0, *step, *note, lo, hi) as f64).collect();
                let vv: f64 = v.iter().map(|x| x * x).sum();
                let sc = v.iter().zip(&gains).map(|(a, b)| a * b).sum::<f64>() / vv;
                let resid: f64 = v.iter().zip(&gains).map(|(a, b)| (b - sc * a).powi(2)).sum::<f64>() / g2.max(1e-30);
                shaped.push((resid, lo, hi));
            }
        }
        shaped.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        let mut cands: Vec<(String, Vel)> = vec![("default".into(), Vel::Default)];
        cands.extend((1..=16).map(|k| (format!("fixed {}", k * 8), Vel::Fixed((k * 8).min(127) as u8))));
        // Where samples judge, a probe is a bar or two and cheap, and the fitted gains are only roughly the
        // velocities (a lone first bar read first-beat's last hihat 15% low), so many shapes are tried; elsewhere few.
        let take = if self.sample_judge { 400 } else { 48 };
        cands.extend(shaped.iter().take(take).map(|(r, lo, hi)| (format!("{lo}..{hi} (shape residual {r:.3})"), Vel::Range(*lo, *hi))));
        let base = st.clone();
        let scored = par_map(cands, self.opts.jobs, |(label, v)| {
            let mut c = base.clone();
            c.vel.insert(part.to_string(), v);
            (label, v, self.total_probe(grid, &c))
        });
        // A velocity may not make the spectrum worse: with a quiet part still missing (a pad before the second
        // climb), the sample error can favour turning a loud part down, which the spectrum shows is wrong.
        let mut all: Vec<(f64, f64, String, Vel)> = Vec::new();
        let (mut default_err, mut default_spec) = (f64::MAX, f64::MAX);
        for (label, v, e) in scored {
            let (e, sp) = e?;
            if label == "default" {
                default_err = e;
                default_spec = sp;
            }
            all.push((e, sp, label, v));
        }
        let mut best: Option<(f64, String, Vel)> = None;
        for (e, sp, label, v) in all {
            if sp <= default_spec * 1.02 && best.as_ref().map_or(true, |b| e < b.0) {
                best = Some((e, label, v));
            }
        }
        let (e, label, v) = best.unwrap();
        // by samples a percent is a real difference; the spectrum, judging a bar whose history differs, needs a fifth
        let need = if self.sample_judge { 0.99 } else { 0.8 };
        if e < default_err * need {
            self.say(format!("velocity: {part} -> {label}: sample error {default_err:.3e} -> {e:.3e}"));
            st.vel.insert(part.to_string(), v);
        } else {
            self.say(format!("velocity: {part} stays at the default (best {label}: {e:.3e} against {default_err:.3e})"));
        }
        Ok(())
    }

    fn velocity_parts(&self, st: &State) -> Vec<String> {
        let mut v: Vec<String> = ["hihat", "snare", "kick", "clap"].iter().filter(|r| st.drums.contains_key(**r)).map(|r| r.to_string()).collect();
        v.extend(st.mono.keys().cloned());
        v
    }

    /// The pursuit's bar alone (no climb, no renders).
    fn pursuit_state(&mut self, grid: Grid) -> State {
        let (sel, _) = self.omp(grid, if self.exact { 24 } else { 32 }, 2e-3);
        self.state_from_selection(grid, &sel)
    }

    /// The whole rung-1 recovery of one repeating bar. `seeds` are bars already recovered (of other types): the climb
    /// starts from whichever of them and the pursuit's bar fits best.
    fn run(&mut self, grid: Grid, seeds: &[State]) -> Result<State, String> {
        let (sel, resid) = self.omp(grid, if self.exact { 24 } else { 32 }, 2e-3);
        self.say(format!("pursuit: {} columns, model residual {:.2e} of the signal", sel.len(), resid / self.target_energy));
        for (ti, step, g) in &sel {
            let k = format!("{:?}", self.bank[*ti].key);
            self.say(format!("  {k} @ {step}: gain {g:.3}"));
        }
        let mut st = self.state_from_selection(grid, &sel);
        self.say(format!("pursuit bar: {}", st.deck_lines().replace('\n', " / ")));
        // The pursuit cannot tell the decks apart (its templates add); a render can (section 10): try the bar with its
        // tonal parts on the other deck, and the bars already recovered, and climb from the best.
        let mut cands: Vec<State> = vec![st.clone()];
        if self.exact {
            for role in FLIPPABLE {
                let present = if role == "harmony" { st.chord.is_some() } else { st.mono.contains_key(role) };
                if present {
                    let mut c = st.clone();
                    c.flip.insert(role.to_string());
                    cands.push(c);
                }
            }
        }
        cands.extend(seeds.iter().cloned());
        if cands.len() > 1 {
            let scored = par_map(cands, self.opts.jobs, |c| {
                let e = self.eval_probe(&c, grid);
                (c, e)
            });
            let mut best: Option<(f64, State)> = None;
            for (c, e) in scored {
                let e = e?;
                if best.as_ref().map_or(true, |b| e < b.0) {
                    best = Some((e, c));
                }
            }
            let (_, b) = best.unwrap();
            if b.text() != st.text() {
                self.say(format!("start: {} fits better than the pursuit's bar", b.deck_lines().replace('\n', " / ")));
                st = b;
            }
        }
        let rounds = if self.exact { 30 } else { self.opts.climb_rounds.min(self.climb_cap) };
        let err = self.hill_climb(grid, &mut st, rounds)?;
        self.say(format!("after climb: spectral error {err:.3e}"));
        if self.exact {
            // Velocities, in the order the parts are heard, then climb again (where a quiet pad is found) and read
            // the velocities once more on the fuller program.
            for part in self.velocity_parts(&st) {
                self.fit_velocity(grid, &mut st, &part)?;
            }
            let before = st.text();
            let err = self.hill_climb(grid, &mut st, 30)?;
            self.say(format!("after velocities and a second climb: spectral error {err:.3e}"));
            if st.text() != before {
                for part in self.velocity_parts(&st) {
                    self.fit_velocity(grid, &mut st, &part)?;
                }
            }
        }
        Ok(st)
    }
}

/// Each band's width in octaves over the mean width: weights that make every octave count alike.
fn octave_shares() -> Vec<f64> {
    let e = crate::spec::band_edges(44100.0);
    let o: Vec<f64> = e.iter().map(|(lo, hi)| ((*hi as f64) / (*lo as f64)).log2()).collect();
    let mean = o.iter().sum::<f64>() / o.len() as f64;
    o.iter().map(|x| x / mean).collect()
}

/// The spectrogram frames that lie wholly inside bar `b`.
fn bar_frames_of(bar: f64, b: u32, frames: usize) -> (usize, usize) {
    let from = ((b as f64 * bar) / HOP as f64).ceil() as usize;
    let to = (((b + 1) as f64 * bar) as usize).saturating_sub(NFFT) / HOP;
    (from.min(frames), to.min(frames).max(from.min(frames)))
}

/// The bars of one type laid end to end, each at the frame a render would start it.
fn pseudo_track(pcm: &Pcm, starts: &[f64], members: &[usize], grid: Grid) -> Pcm {
    let mut out = vec![0i16; grid.pos(grid.bars, 0) * 2];
    let total = pcm.frames();
    for (i, b) in members.iter().enumerate() {
        let (d0, d1) = (grid.pos(i as u32, 0), grid.pos(i as u32 + 1, 0));
        let s0 = starts[*b].round() as usize;
        for k in 0..(d1 - d0) {
            if s0 + k >= total {
                break;
            }
            out[(d0 + k) * 2] = pcm.samples[(s0 + k) * 2];
            out[(d0 + k) * 2 + 1] = pcm.samples[(s0 + k) * 2 + 1];
        }
    }
    Pcm { sr: 44100, samples: out }
}

/// Up to `cap` bars of a type, the longest run of consecutive bars first (a run sounds as the loop does: each
/// bar's tail lands on a bar of the same type).
fn pick_members(labels: &[Option<usize>], ty: usize, cap: usize) -> Vec<usize> {
    let mut runs: Vec<(usize, usize)> = Vec::new();
    let mut b = 0;
    while b < labels.len() {
        if labels[b] == Some(ty) {
            let s = b;
            while b < labels.len() && labels[b] == Some(ty) {
                b += 1;
            }
            runs.push((s, b));
        } else {
            b += 1;
        }
    }
    runs.sort_by_key(|r| std::cmp::Reverse(r.1 - r.0));
    let mut out = Vec::new();
    for (s, e) in runs {
        for b in s..e {
            if out.len() < cap {
                out.push(b);
            }
        }
    }
    out
}

fn say(log: &mut Vec<String>, verbose: bool, s: String) {
    if verbose {
        eprintln!("{s}");
    }
    log.push(s);
}

/// Recover a program from a render. `reference` is the original program text, for L1/L2 scoring only: it is
/// never read by the recovery.
pub fn recover(audio: &Pcm, beatscript: &BeatscriptCli, opts: &Options, reference: Option<&str>) -> Result<Report, String> {
    let ch = Channel { name: "mix".into(), pcm: audio.clone(), roles: Channel::roles_for("mix") };
    recover_song(vec![ch], audio, beatscript, opts, reference)
}

/// What is read off the audio before any recovery: the grid, the bars, their types per channel, the novelty.
pub struct Analysis {
    pub log: Vec<String>,
    pub exact: bool,
    pub tracked_bpm: Option<f64>,
    pub bpm: f64,
    /// The first downbeat, in samples.
    pub origin: f64,
    pub nbars: usize,
    /// The sample each bar starts on.
    pub starts: Vec<f64>,
    /// Samples a bar.
    pub bf: f64,
    pub feats: Vec<structure::BarFeats>,
    pub clus: Vec<structure::Clustering>,
    /// The mix's bar types (the structure of audio that is not a render is read from these alone).
    pub mix_labels: Vec<Option<usize>>,
    pub nov: Vec<f64>,
    /// Which stems play in each bar (one per stem; from the mix's bands when there are no stems). Used by the
    /// sections of audio that is not a render (`Options::activity`).
    pub act: Vec<Activity>,
    pub use_activity: bool,
    /// The tempo map of the input (section 15).
    pub map: Map,
    /// Where the map moves: each channel's audio and the mix warped to a steady grid at `bpm` (bar `b` at `origin + b *
    /// bf`), in the order of the channels. Everything above is read off these.
    pub warped: Option<(Vec<Pcm>, Pcm)>,
}

impl Analysis {
    /// Sections from the bar types alone (before any recovery): what the structure looks like. A render's from
    /// every channel's types (it repeats exactly); other audio's from the mix's.
    pub fn label_sections(&self) -> structure::Segmentation {
        if self.exact {
            let ids: Vec<Vec<u32>> = (0..self.nbars).map(|b| self.clus.iter().map(|c| c.labels[b].map_or(REST, |x| x as u32)).collect()).collect();
            return structure::segment(&ids, &self.nov, seg_costs(self.exact));
        }
        // other audio: the mix's bar type, and (section 12) each stem's activity, held through a section
        let acts: &[Activity] = if self.use_activity { &self.act } else { &[] };
        let ids: Vec<Vec<u32>> = self
            .mix_labels
            .iter()
            .enumerate()
            .map(|(b, l)| std::iter::once(l.map_or(REST, |x| x as u32)).chain(acts.iter().map(|a| a.held[b] as u32)).collect())
            .collect();
        let fixed: Vec<f64> = std::iter::once(0.0).chain(acts.iter().map(|a| a.weight)).collect();
        structure::segment_with(&ids, &self.nov, seg_costs(self.exact), &fixed)
    }
}

/// Rounds of the climb for a bar type recovered afresh on audio that is not a render (section 13 set 4; a knob for
/// experiments: BEATSCRIPT_ROUND_FRESH_ROUNDS=N).
pub fn fresh_rounds() -> usize {
    std::env::var("BEATSCRIPT_ROUND_FRESH_ROUNDS").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(FRESH_ROUNDS)
}
pub const FRESH_ROUNDS: usize = 4;

pub fn seg_costs(exact: bool) -> SegCosts {
    // A render repeats exactly, so a section break is cheap (one arrange word) and a bar it does not reproduce is
    // impossible. Other audio repeats only roughly: a break costs as much as one part-bar left unreproduced, so a
    // stray fill bar is absorbed into its phrase rather than made a section of its own.
    let mut c = if exact {
        SegCosts { arrange: 1.0, section: 2.5, mismatch: f64::INFINITY, novelty: 0.5, max_len: 64 }
    } else {
        SegCosts { arrange: 3.0, section: 2.5, mismatch: 3.0, novelty: 0.5, max_len: 64 }
    };
    // a knob for experiments: BEATSCRIPT_ROUND_COSTS=arrange,section,mismatch,novelty (mismatch stays infinite for a render)
    if let Ok(v) = std::env::var("BEATSCRIPT_ROUND_COSTS") {
        let x: Vec<f64> = v.split(',').filter_map(|t| t.trim().parse().ok()).collect();
        if x.len() == 4 {
            c.arrange = x[0];
            c.section = x[1];
            if !exact {
                c.mismatch = x[2];
            }
            c.novelty = x[3];
        }
    }
    c
}

/// The tempo the onsets give, as `onset::Tempo`, for a tempo and one beat's time (seconds).
fn tempo_at(ons: &onset::Onsets, bpm: f64, beat_secs: f64) -> onset::Tempo {
    let period = 60.0 * onset::FPS / bpm;
    let phase = ons.sample_frame(beat_secs * 44100.0).rem_euclid(period);
    onset::Tempo { period, phase, bpm, contrast: 0.0, log: Vec::new() }
}

/// Grid, bars and bar types of a track (the mix gives the grid; each channel its own bar types).
pub fn analyze(channels: &[Channel], mix: &Pcm, opts: &Options) -> Result<Analysis, String> {
    let mut log: Vec<String> = Vec::new();
    let v = opts.verbose;
    if mix.sr != 44100 || channels.iter().any(|c| c.pcm.sr != 44100) {
        return Err("only 44100 Hz (resample first: wav::read_44k)".into());
    }
    let mono = onset::mono(&mix.samples);
    let ons = onset::onsets(&mono, 44100.0);
    let tracked = onset::tempo(&ons);
    if let Some(t) = &tracked {
        for l in &t.log {
            say(&mut log, v, l.clone());
        }
    }
    // 0. Per-beat times and the tempo map they make (section 15): from a beats file, else the crate's tracker.
    let beats = match &opts.beats {
        Some(b) => Some(b.clone()),
        None => tracked.as_ref().map(|t| tempomap::track(&ons, t)),
    };
    // a knob for diagnosis: BEATSCRIPT_ROUND_DUMP_BEATS=FILE writes the beats (seconds, weight)
    if let (Ok(p), Some(b)) = (std::env::var("BEATSCRIPT_ROUND_DUMP_BEATS"), beats.as_ref()) {
        let _ = std::fs::write(&p, b.times.iter().zip(&b.weight).map(|(t, w)| format!("{t:.4} {w:.3}\n")).collect::<String>());
    }
    let ix = beats.as_ref().and_then(tempomap::index);
    let source = beats.as_ref().map_or("none".to_string(), |b| b.source.clone());
    let secs = mix.frames() as f64 / 44100.0;
    let provisional = ix.as_ref().map(|ix| tempomap::fit(ix, tempomap::first_downbeat(ix, 0), 0, None, &source));
    if let Some(m) = &provisional {
        say(&mut log, v, format!("tempo map (bar phase not yet voted): {}", m.text()));
    }
    let moving = provisional.as_ref().map_or(false, |m| !m.is_constant());
    // the stems the downbeat vote reads: the drum stem's onsets and the tonal stems' sum
    let vote_inputs = |chs: &[&Pcm], names: &[&str], mixm: &[f32]| -> (Option<onset::Onsets>, Vec<f32>) {
        let drum_ons = names.iter().position(|n| *n == "drums").map(|i| onset::onsets(&onset::mono(&chs[i].samples), 44100.0));
        let tonal: Vec<usize> = (0..names.len()).filter(|i| names[*i] == "bass" || names[*i] == "other").collect();
        let harm: Vec<f32> = if tonal.is_empty() {
            mixm.to_vec()
        } else {
            let ms: Vec<Vec<f32>> = tonal.iter().map(|i| onset::mono(&chs[*i].samples)).collect();
            (0..ms.iter().map(|m| m.len()).max().unwrap_or(0)).map(|i| ms.iter().map(|m| m.get(i).copied().unwrap_or(0.0)).sum()).collect()
        };
        (drum_ons, harm)
    };
    let names: Vec<&str> = channels.iter().map(|c| c.name.as_str()).collect();

    // 1. The grid.
    let mut exact = false;
    let render_grid = if opts.perceptual || moving { None } else { pick_render_grid(mix, tracked.as_ref().map(|t| t.bpm), &mut log) };
    if moving && !opts.perceptual {
        say(&mut log, v, "the beats' tempo moves: not a render at one tempo".into());
    }
    if let Some(g) = render_grid {
        let agrees = match &tracked {
            Some(t) => [0.5, 1.0, 2.0].iter().any(|m| (t.bpm * m / g.bpm - 1.0).abs() < 0.03),
            None => true,
        };
        if agrees {
            exact = true;
        } else {
            say(&mut log, v, format!("the length fits {} bpm x {} bars, but the onsets say {:.2} bpm: not a render", g.bpm, g.bars, tracked.as_ref().unwrap().bpm));
        }
    }
    let mut warped: Option<(Vec<Pcm>, Pcm)> = None;
    let stats = |m: &mut Map| {
        if let Some(p) = &provisional {
            m.source = p.source.clone();
            m.beats = p.beats;
            m.outliers = p.outliers;
            m.rms_ms = p.rms_ms;
            m.dev_ms = p.dev_ms;
        }
    };
    let (bpm, origin, nbars, map) = if exact {
        let g = render_grid.unwrap();
        say(&mut log, v, format!("grid: a beatscript render, {} bpm, {} bars from frame 0", g.bpm, g.bars));
        let mut m = Map::constant(g.bpm, 0.0, g.bars as usize, "the render's length");
        stats(&mut m);
        m.source = format!("the render's length ({})", m.source);
        (g.bpm, 0.0, g.bars as usize, m)
    } else {
        // the tempo map's pieces, the bar phase, and whether the map still moves once the bars are on it
        let file_vote = ix.as_ref().map(tempomap::vote_downbeats);
        if let (Some(ix), Some((p, c, a))) = (ix.as_ref(), file_vote.as_ref()) {
            if ix.down.is_some() {
                say(&mut log, v, format!("downbeats of the beats file per beat phase: {c:?}; {}", match p { Some(p) => format!("phase {p}"), None => format!("undecided between {a:?}: the audio votes") }));
            }
        }
        let (file_phase, allowed) = file_vote.map_or((None, vec![0, 1, 2, 3]), |(p, _, a)| (p, a));
        let fit_at = |ph: usize| -> Option<Map> {
            let ix = ix.as_ref()?;
            let k0 = tempomap::first_downbeat(ix, ph);
            let m = tempomap::fit(ix, k0, ph, None, &source);
            let n = tempomap::whole_bars(&m, secs);
            Some(tempomap::fit(ix, k0, ph, Some(n), &source))
        };
        let audio_phase = |m: &Map, chs: &[&Pcm], mixp: &Pcm, bpm: f64, origin_s: f64, log: &mut Vec<String>| -> usize {
            let mm = onset::mono(&mixp.samples);
            let o = onset::onsets(&mm, 44100.0);
            let t = tempo_at(&o, bpm, origin_s);
            let (drum_ons, harm) = vote_inputs(chs, &names, &mm);
            let (_, vote) = onset::downbeat_vote(&o, &t, drum_ons.as_ref(), &harm);
            // the vote's phases are counted from the lattice's first beat; bar 0 is a whole number of beats from it
            let first_beat = (o.sample_frame(origin_s * 44100.0) - t.phase) / t.period;
            let shift = (first_beat.round() as i64).rem_euclid(4) as usize;
            let rel = |r: usize| (r + shift) % 4;
            let best = (0..4).filter(|r| allowed.contains(&((m.phase4 + *r) % 4))).max_by(|a, b| vote.total[rel(*a)].partial_cmp(&vote.total[rel(*b)]).unwrap()).unwrap_or(0);
            say(log, v, format!("downbeat vote on the map's beats (phases from bar 0): {}", vote.text()));
            (m.phase4 + best) % 4
        };
        let warp_all = |m: &Map, bpm: f64, x0: usize, which: &dyn Fn(&str) -> bool| -> (Vec<Option<Pcm>>, Pcm) {
            let bf = 240.0 / bpm * 44100.0;
            let ws: Vec<Option<Pcm>> = channels.iter().map(|c| which(&c.name).then(|| tempomap::warp(&c.pcm, m, bf, x0))).collect();
            (ws, tempomap::warp(mix, m, bf, x0))
        };
        let grid_of = |m: &Map| -> (f64, usize) { ((m.mean_bpm() * 100.0).round() / 100.0, (m.origin * 44100.0).round().max(0.0) as usize) };
        let mut moving_map: Option<Map> = None;
        if moving {
            let mut map = fit_at(file_phase.unwrap_or(0)).ok_or("no beats to make a tempo map of")?;
            if file_phase.is_none() {
                // the audio votes the bar phase on the map's beats, warped to a steady grid
                let (b, x0) = grid_of(&map);
                let (ws, wm) = warp_all(&map, b, x0, &|n| n == "drums" || n == "bass" || n == "other");
                let chs: Vec<&Pcm> = channels.iter().zip(&ws).map(|(c, w)| w.as_ref().unwrap_or(&c.pcm)).collect();
                let ph = audio_phase(&map, &chs, &wm, b, x0 as f64 / 44100.0, &mut log);
                if ph != map.phase4 {
                    map = fit_at(ph).unwrap();
                }
            }
            if map.is_constant() {
                say(&mut log, v, format!("tempo map: one tempo once the bars are voted ({})", map.text()));
            } else {
                moving_map = Some(map);
            }
        }
        match moving_map {
            Some(map) => {
                let (b, x0) = grid_of(&map);
                say(&mut log, v, format!("tempo map: {}", map.text()));
                say(&mut log, v, format!("grid: the map's bars warped to a steady {} bpm (bar 0 at {:.3} s), {} whole bars", crate::model::tempo_text(b), x0 as f64 / 44100.0, map.nbars));
                let (ws, wm) = warp_all(&map, b, x0, &|_| true);
                warped = Some((ws.into_iter().map(|w| w.unwrap()).collect(), wm));
                (b, x0 as f64, map.nbars, map)
            }
            None if opts.beats.is_none() => {
                // one tempo, from the crate's tracker: the grid as it always was (section 10, the downbeat by section 11's vote)
                let t = tracked.clone().ok_or("no beat found (too short or no onsets)")?;
                let chs: Vec<&Pcm> = channels.iter().map(|c| &c.pcm).collect();
                let (drum_ons, harm) = vote_inputs(&chs, &names, &mono);
                let (d, vote) = onset::downbeat_vote(&ons, &t, drum_ons.as_ref(), &harm);
                let bf = 240.0 / t.bpm * 44100.0;
                let n = ((mix.frames() as f64 - d.first_sample) / bf).floor() as usize;
                say(&mut log, v, format!("downbeat vote (phases from the first beat): {}", vote.text()));
                say(&mut log, v, format!("grid: tracked {} bpm, first downbeat at {:.3} s (beat phase {} of 4), {n} whole bars", t.bpm, d.first_sample / 44100.0, d.phase4));
                let mut m = Map::constant(t.bpm, d.first_sample / 44100.0, n, "");
                stats(&mut m);
                (t.bpm, d.first_sample, n, m)
            }
            None => {
                // one tempo, from the beats file: its tempo, and the bar phase its downbeats vote (else the audio's)
                let ph = match file_phase {
                    Some(p) => p,
                    None => {
                        let m0 = fit_at(0).ok_or("no beats to make a tempo map of")?;
                        let b = m0.constant_bpm().unwrap_or(m0.mean_bpm());
                        let chs: Vec<&Pcm> = channels.iter().map(|c| &c.pcm).collect();
                        audio_phase(&m0, &chs, mix, b, m0.origin, &mut log)
                    }
                };
                let mut map = fit_at(ph).ok_or("no beats to make a tempo map of")?;
                say(&mut log, v, format!("tempo map: {}", map.text()));
                let b = map.constant_bpm().unwrap_or_else(|| map.mean_bpm());
                let first = (map.origin * 44100.0).max(0.0);
                // the bars where the file puts them, on the crate's tracker's beats when the two agree: the tracker's
                // beats sit on the onsets the analysis reads (to the sample), a tracker such as Beat This! reports beats
                // on frames (20 ms) and a little late or early of them; the file still decides the tempo is one and
                // which beat is the bar's first. When they disagree (more than an eighth of a beat apart, or another
                // tempo: a tracker on the off-beats), the file's grid stands.
                let beat = 60.0 / b * 44100.0;
                let on_tracker = tracked.as_ref().filter(|t| (t.bpm / b - 1.0).abs() < 0.002).and_then(|t| {
                    let j = ((ons.sample_frame(first) - t.phase) / t.period).round();
                    let mut c = ons.frame_sample(t.phase + j * t.period);
                    if (c - first).abs() >= beat / 8.0 {
                        return None;
                    }
                    let bf = 240.0 / t.bpm * 44100.0;
                    if c < 0.0 && c > -beat / 8.0 {
                        c = 0.0; // a hair before the start (an encoder's delay, the tracker's window): the first bar
                    }
                    while c < 0.0 {
                        c += bf;
                    }
                    Some((t.bpm, c, ((mix.frames() as f64 - c) / bf).floor() as usize))
                });
                match on_tracker {
                    Some((tb, c, n)) => {
                        say(&mut log, v, format!("grid: {} bpm, the bars of the beats file on the tracker's beats (they agree: {:.1} ms apart), first downbeat at {:.3} s (beat phase {ph} of 4), {n} whole bars", crate::model::tempo_text(tb), (c - first).abs() / 44.1, c / 44100.0));
                        let src = map.source.clone();
                        let (beats, outliers, rms, dev) = (map.beats, map.outliers, map.rms_ms, map.dev_ms);
                        map = Map::constant(tb, c / 44100.0, n, &format!("{src}, on the tracker's beats"));
                        (map.beats, map.outliers, map.rms_ms, map.dev_ms, map.phase4) = (beats, outliers, rms, dev, ph);
                        (tb, c, n, map)
                    }
                    None => {
                        say(&mut log, v, format!("grid: {} bpm from the beats, first downbeat at {:.3} s (beat phase {ph} of 4), {} whole bars", crate::model::tempo_text(b), first / 44100.0, map.nbars));
                        (b, first, map.nbars, map)
                    }
                }
            }
        }
    };
    if nbars == 0 {
        return Err("shorter than a bar".into());
    }
    // what the rest is read off: the input, or where the map moves its warp to a steady grid
    let eff: Vec<Channel> = match &warped {
        Some((ws, _)) => channels.iter().zip(ws).map(|(c, w)| Channel { name: c.name.clone(), pcm: w.clone(), roles: c.roles.clone() }).collect(),
        None => Vec::new(),
    };
    let channels: &[Channel] = if warped.is_some() { &eff } else { channels };
    let mix: &Pcm = warped.as_ref().map_or(mix, |w| &w.1);
    let bf = 240.0 / bpm * 44100.0;
    let grid_all = Grid { bpm, bars: nbars as u32 };
    let starts: Vec<f64> = (0..nbars).map(|b| if exact { grid_all.pos(b as u32, 0) as f64 } else { origin + b as f64 * bf }).collect();

    // 2. Bars and their types, per channel.
    let mut feats = Vec::new();
    let mut clus = Vec::new();
    for ch in channels {
        let spec = spec_of(&ch.pcm.samples, 44100.0);
        let f = structure::bar_features(&spec, &starts, bf);
        let mut c = structure::cluster(&f, opts.cluster_floor, opts.cluster_scale, opts.max_types);
        // A render's first bar has no bar before it, so none of the tails its repeats carry: alone in its type and
        // within three thresholds of another bar, it is that bar's type (first-beat's bar 1).
        if exact {
            if let Some(Some(t0)) = c.labels.first().copied() {
                if c.labels.iter().filter(|l| **l == Some(t0)).count() == 1 {
                    let near = (1..nbars).filter(|b| c.labels[*b].is_some()).map(|b| (structure::dist(&f.v[0], &f.v[b]), b)).min_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
                    if let Some((d, b)) = near {
                        if d < 3.0 * c.threshold {
                            say(&mut log, v, format!("{}: bar 1 joins bar {}'s type (distance {d:.4}: only the tails before it differ)", ch.name, b + 1));
                            let mut raw = c.labels.clone();
                            raw[0] = c.labels[b];
                            let (labels, types) = structure::renumber(&raw);
                            c.labels = labels;
                            c.types = types;
                        }
                    }
                }
            }
        }
        say(&mut log, v, format!("{}: {} bar types over {} bars (threshold {:.4}, median nearest-bar distance {:.4}, {} silent)", ch.name, c.types, nbars, c.threshold, c.nn_median, c.labels.iter().filter(|l| l.is_none()).count()));
        say(&mut log, v, format!("{}: types by bar {}", ch.name, c.labels.iter().map(|l| l.map_or("-".to_string(), |x| x.to_string())).collect::<Vec<_>>().join(" ")));
        feats.push(f);
        clus.push(c);
    }
    let nov = structure::novelty(&feats.iter().collect::<Vec<_>>());
    let mix_labels = match channels.iter().position(|c| c.name == "mix") {
        Some(ci) => clus[ci].labels.clone(),
        None => {
            let f = structure::bar_features(&spec_of(&mix.samples, 44100.0), &starts, bf);
            let c = structure::cluster(&f, opts.cluster_floor, opts.cluster_scale, opts.max_types);
            say(&mut log, v, format!("mix: {} bar types (the structure)", c.types));
            say(&mut log, v, format!("mix: types by bar {}", c.labels.iter().map(|l| l.map_or("-".to_string(), |x| x.to_string())).collect::<Vec<_>>().join(" ")));
            c.labels
        }
    };
    // 3. Which stems play in each bar (section 12): from the stems, or from bands of the mix.
    let stems: Vec<&Channel> = channels.iter().filter(|c| c.name != "mix").collect();
    let act: Vec<Activity> = if !stems.is_empty() {
        stems.iter().map(|c| activity::classify(&c.name, activity::bar_db(&onset::mono(&c.pcm.samples), &starts, bf), true)).collect()
    } else {
        let bands = activity::band_bar_db(&spec_of(&mix.samples, 44100.0), 44100.0, &starts, bf);
        activity::MIX_BANDS.iter().zip(bands).map(|((name, _, _), db)| activity::classify(name, db, false)).collect()
    };
    for a in &act {
        say(&mut log, v, format!("activity {} (loud level {:.1} dB; . off, q quiet, L loud): {}", a.name, a.ref_db, a.text()));
        say(&mut log, v, format!("activity {} held (- out, # in the passage): {}", a.name, a.held_text()));
    }
    Ok(Analysis { log, exact, tracked_bpm: tracked.map(|t| t.bpm), bpm, origin, nbars, starts, bf, feats, clus, mix_labels, nov, act, use_activity: opts.activity, map, warped })
}

/// Recover a whole track from its channels (the mix alone, or stems, each recovered with its own roles; the stems'
/// deck lines are joined into one program). `mix` is what the grid is read from and what the program is scored against.
pub fn recover_song(channels: Vec<Channel>, mix: &Pcm, cli: &BeatscriptCli, opts: &Options, reference: Option<&str>) -> Result<Report, String> {
    let t_start = std::time::Instant::now();
    let an = analyze(&channels, mix, opts)?;
    let v = opts.verbose;
    let struct_seg = an.label_sections();
    let Analysis { mut log, exact, tracked_bpm, bpm, origin, nbars, starts, bf, feats: _, clus, mix_labels: _, nov, act, use_activity, map, warped } = an;
    // Where the map moves (section 15) the recovery runs on the audio warped to a steady grid; the originals are kept
    // to score the program, whose tempo lines follow the map, against.
    let mut channels = channels;
    let orig_mix: &Pcm = mix;
    let mut orig_pcms: Vec<Pcm> = Vec::new();
    let warped_mix: Option<Pcm> = match warped {
        Some((ws, wm)) => {
            for (c, w) in channels.iter_mut().zip(ws) {
                orig_pcms.push(std::mem::replace(&mut c.pcm, w));
            }
            Some(wm)
        }
        None => None,
    };
    let moving = warped_mix.is_some();
    let mix: &Pcm = warped_mix.as_ref().unwrap_or(mix);
    let mono = onset::mono(&mix.samples);

    let grid_all = Grid { bpm, bars: nbars as u32 };
    // 3. The bank, then one recovery per bar type.
    let roles: HashSet<String> = channels.iter().flat_map(|c| c.roles.iter().cloned()).collect();
    let bank = build_bank(cli, opts, bpm, &roles);
    say(&mut log, v, format!("bank: {} templates", bank.len()));
    let mut states: Vec<Vec<State>> = Vec::new();
    for (ci, ch) in channels.iter().enumerate() {
        // The largest types first; each later type first tries the bars already recovered (a type split off by the
        // tails of a different bar before it, or by noise, is the same bar), and recovers afresh only if none fits
        // about as well as they fit their own.
        // (A render: in the order the types are first heard, so a type whose bars all follow its own is judged by
        // samples, and the ones after reuse it.)
        let mut order: Vec<usize> = (0..clus[ci].types).collect();
        if exact {
            order.sort_by_key(|t| clus[ci].labels.iter().position(|l| *l == Some(*t)));
        } else {
            order.sort_by_key(|t| std::cmp::Reverse(clus[ci].labels.iter().filter(|l| **l == Some(*t)).count()));
        }
        let mut per: Vec<Option<State>> = vec![None; clus[ci].types];
        let mut done: Vec<(State, f64)> = Vec::new();
        for ty in order {
            let members = pick_members(&clus[ci].labels, ty, opts.type_bars);
            let pt_owned;
            let (g, target, bars): (Grid, &Pcm, Vec<u32>) = if exact {
                (grid_all, &ch.pcm, members.iter().map(|b| *b as u32).collect())
            } else {
                let g = Grid { bpm, bars: members.len() as u32 };
                pt_owned = pseudo_track(&ch.pcm, &starts, &members, g);
                (g, &pt_owned, (0..g.bars).collect())
            };
            let prefix = format!("[{} type {ty}] ", ch.name);
            say(&mut log, v, format!("{prefix}{} bars, recovering from bars {:?}", clus[ci].labels.iter().filter(|l| **l == Some(ty)).count(), members.iter().map(|b| b + 1).collect::<Vec<_>>()));
            let st = match Recoverer::new(cli, opts, &bank, target, exact, ch.roles.clone(), bars, bpm, prefix.clone()) {
                Some(mut rc) => {
                    let seeds: Vec<State> = done.iter().map(|(s, _)| { let mut s = s.clone(); s.bars = g.bars; s }).collect();
                    let mut reuse: Option<(f64, State)> = None;
                    let tries = par_map(seeds.iter().zip(&done).collect::<Vec<_>>(), 1, |(s, (_, own))| (s.clone(), *own, rc.probe_rel(s, g)));
                    for (s, own, e) in tries {
                        let e = e?;
                        // a render: within 0.3% of the signal (the same bar; tails differ a little, a missing pad is 1.5%);
                        // other audio: as good as on its own bars, give or take 15% more error (and 3% of the signal)
                        let ok = if exact { e < 0.003 } else { e <= (own * 1.15).max(own + 0.03) };
                        if ok && reuse.as_ref().map_or(true, |r| e < r.0) {
                            reuse = Some((e, s));
                        }
                    }
                    // Other audio: "as good as on its own bars" is no test when the model explains little (a stem's
                    // bars at relative errors of 0.9 to 1.0 all passed it, so the bass and the other stem were one bar
                    // for the whole song, docs/ROUNDTRIP.md section 13). The type's own pursuit (no climb, one probe
                    // render) is the yardstick: a bar already recovered is reused only if it fits within 0.01 of it;
                    // else the type is recovered afresh (a type of one bar keeps the pursuit's bar, or the best seed).
                    let mut fresh: Option<(f64, State)> = None;
                    let mut seeds = seeds;
                    // A monophonic stem (bass, vocals): its line read off the stem step by step (`timbre::read_line`) is
                    // a start for the climb, and a bar already recovered is reused only if its notes agree with that
                    // line on 12 of the 16 steps (a note's pitch class, or a rest). The spectral yardstick cannot tell
                    // two bass bars apart when the bank's voices explain 5% of the stem (both fit at 0.99).
                    let mono_role = match ch.roles.as_slice() {
                        [r] if r == "bass" || r == "vox" => Some(r.clone()),
                        _ => None,
                    };
                    if let (false, Some(role)) = (exact, &mono_role) {
                        let (lo, hi) = if role == "bass" { opts.bass_notes } else { opts.vox_notes };
                        let ranges: Vec<(usize, usize)> = members.iter().map(|b| (starts[*b].round() as usize, (starts[*b] + bf).round() as usize)).collect();
                        let line = crate::timbre::read_line(&ch.pcm, &ranges, lo, hi);
                        if line.iter().any(|n| n.is_some()) {
                            let voice = reuse.as_ref().and_then(|r| r.1.mono.get(role).map(|m| m.0.clone())).or_else(|| done.iter().find_map(|d| d.0.mono.get(role).map(|m| m.0.clone()))).unwrap_or_else(|| if role == "bass" { opts.bass_voices[0].clone() } else { opts.vox_voices[0].clone() });
                            let mut rs = State::new(bpm, g.bars);
                            for (k, n) in line.iter().enumerate() {
                                if let Some(m) = n {
                                    rs = rs.with_mono(role, &voice, k, *m);
                                }
                            }
                            if let Some((e, r)) = &reuse {
                                let notes = r.mono.get(role).map(|m| m.1).unwrap_or([None; STEPS]);
                                let agree = (0..STEPS).filter(|k| match (line[*k], notes[*k]) {
                                    (None, None) => true,
                                    (Some(a), Some(b)) => a % 12 == b % 12,
                                    _ => false,
                                }).count();
                                if agree < 12 {
                                    rc.say(format!("the bar already recovered (relative error {e:.3}) agrees with the line read off the stem on {agree} of 16 steps: recovered afresh"));
                                    reuse = None;
                                    let re = rc.probe_rel(&rs, g)?;
                                    fresh = Some((re, rs.clone()));
                                }
                            }
                            seeds.push(rs);
                        }
                    }
                    if !exact && !seeds.is_empty() && fresh.is_none() {
                        if let Some((e, _)) = &reuse {
                            let ps = rc.pursuit_state(g);
                            if !ps.is_empty() {
                                let pe = rc.probe_rel(&ps, g)?;
                                if pe < e - 0.01 {
                                    rc.say(format!("its own pursuit fits better (relative error {pe:.3} against the best bar already recovered, {e:.3}): recovered afresh"));
                                    reuse = None;
                                    fresh = Some((pe, ps));
                                }
                            }
                        }
                    }
                    let n_bars = clus[ci].labels.iter().filter(|l| **l == Some(ty)).count();
                    let r = match (reuse, fresh) {
                        (Some((e, s)), _) => {
                            say(&mut log, v, format!("{prefix}a bar already recovered fits (relative error {e:.3}): {}", s.deck_lines().replace('\n', " / ")));
                            Ok((s, e))
                        }
                        (None, Some((pe, ps))) if n_bars < 2 => {
                            // one bar: the pursuit's bar or the line read off the stem, whichever fits
                            let ps2 = rc.pursuit_state(g);
                            let pe2 = if ps2.is_empty() { f64::MAX } else { rc.probe_rel(&ps2, g)? };
                            Ok(if pe2 < pe { (ps2, pe2) } else { (ps, pe) })
                        }
                        (None, Some(_)) => {
                            rc.climb_cap = fresh_rounds();
                            rc.run(g, &seeds).and_then(|s| {
                                let e = rc.probe_rel(&s, g)?;
                                Ok((s, e))
                            })
                        }
                        _ => rc.run(g, &seeds).and_then(|s| {
                            let e = rc.probe_rel(&s, g)?;
                            Ok((s, e))
                        }),
                    };
                    log.append(&mut rc.log);
                    let (s, e) = r?;
                    say(&mut log, v, format!("{prefix}relative error {e:.3}"));
                    if !done.iter().any(|(d, _)| d.deck_lines() == s.deck_lines()) {
                        done.push((s.clone(), e));
                    }
                    s
                }
                None => State::new(bpm, 1),
            };
            say(&mut log, v, format!("{prefix}bar: {}", st.deck_lines().replace('\n', " / ")));
            per[ty] = Some(st);
        }
        states.push(per.into_iter().map(|s| s.unwrap()).collect());
    }

    // One voice per tonal role for the whole song: the one most bars chose.
    let mut inst: BTreeMap<String, String> = BTreeMap::new();
    // and one deck per role: the other one if most of its bars chose it
    let mut flip: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for role in FLIPPABLE {
        let (mut yes, mut no) = (0usize, 0usize);
        for (ci, per) in states.iter().enumerate() {
            for b in 0..nbars {
                if let Some(ty) = clus[ci].labels[b] {
                    let st = &per[ty];
                    let present = if role == "harmony" { st.chord.is_some() } else { st.mono.contains_key(role) };
                    if present {
                        if st.flip.contains(role) {
                            yes += 1;
                        } else {
                            no += 1;
                        }
                    }
                }
            }
        }
        if yes > no {
            flip.insert(role.to_string());
        }
    }
    for role in MONOS.iter().copied().chain(std::iter::once("harmony")) {
        let mut tally: BTreeMap<String, usize> = BTreeMap::new();
        for (ci, per) in states.iter().enumerate() {
            for b in 0..nbars {
                if let Some(ty) = clus[ci].labels[b] {
                    let st = &per[ty];
                    let i = if role == "harmony" { st.chord.as_ref().map(|c| c.1.clone()) } else { st.mono.get(role).map(|m| m.0.clone()) };
                    if let Some(i) = i {
                        *tally.entry(i).or_default() += 1;
                    }
                }
            }
        }
        if let Some((i, _)) = tally.into_iter().max_by_key(|x| x.1) {
            inst.insert(role.to_string(), i);
        }
    }

    // 4. Each part's pattern in each bar, then the sections.
    let mut role_list: Vec<String> = Vec::new();
    for ch in &channels {
        for r in &ch.roles {
            if !role_list.contains(r) {
                role_list.push(r.clone());
            }
        }
    }
    let mut patterns: Vec<Vec<Pattern>> = vec![Vec::new(); role_list.len()];
    let mut ids: Vec<Vec<u32>> = vec![vec![REST; role_list.len()]; nbars];
    for (ri, role) in role_list.iter().enumerate() {
        let ci = channels.iter().position(|c| c.roles.contains(role)).unwrap();
        for b in 0..nbars {
            let Some(ty) = clus[ci].labels[b] else { continue };
            let st = &states[ci][ty];
            let text = if role == "harmony" {
                st.chord.as_ref().map(|c| format!("chord({})", c.0))
            } else {
                st.part(role).map(|p| p.0)
            };
            let Some(text) = text else { continue };
            let p = Pattern { text, vel: st.vel.get(role).copied().unwrap_or_default() };
            let id = match patterns[ri].iter().position(|x| *x == p) {
                Some(i) => i,
                None => {
                    patterns[ri].push(p);
                    patterns[ri].len() - 1
                }
            };
            ids[b][ri] = id as u32;
        }
    }
    // A part whose stem is off in a bar rests there (section 12): a stem's bleed or tail can still form a bar type, and a
    // pattern recovered from it would play where the original is silent.
    if !exact && use_activity {
        let mut rested = 0usize;
        for (ri, role) in role_list.iter().enumerate() {
            let ci = channels.iter().position(|c| c.roles.contains(role)).unwrap();
            let Some(a) = act.iter().find(|a| a.name == channels[ci].name) else { continue };
            for b in 0..nbars {
                if ids[b][ri] != REST && !a.on(b) {
                    ids[b][ri] = REST;
                    rested += 1;
                }
            }
        }
        say(&mut log, v, format!("activity: {rested} part-bars rest where their stem is off"));
    }
    let costs = seg_costs(exact);
    // A render: sections from the recovered patterns themselves (they repeat exactly). Other audio: sections from
    // the mix's bar types, their parts from the patterns (each section's majority over its occurrences).
    let seg = if exact { structure::segment(&ids, &nov, costs) } else { structure::refit(&struct_seg, &ids, costs.mismatch) };
    let nbars_out = nbars;
    let mut song = Song::new(bpm, role_list.clone(), inst.clone(), flip.clone(), patterns, &seg, nbars_out);
    let draft = song::emit(&song);
    let (ok, _) = beatscript::check(&draft)?;
    if !ok {
        return Err(format!("the recovered program does not check (a bug):\n{draft}"));
    }
    // 4b. The sound: voices and kits from the whole list, velocities, deck level, EQ and a filter, section levels
    // (`sound`). Only for audio that is not a render: a render's parts are exact already.
    let mut sound_lines: Vec<String> = Vec::new();
    if !exact && opts.sound {
        let ctx = sound::Ctx { cli, jobs: opts.jobs, verbose: v, channels: &channels, mix, origin, bf, nbars, ids: &ids, rhythm: opts.rhythm, joint: opts.joint };
        say(&mut log, v, format!("time: grid, bar types and notes {:.0} s", t_start.elapsed().as_secs_f64()));
        let t0 = std::time::Instant::now();
        let sr = sound::fit(&mut song, &ctx, &mut log)?;
        say(&mut log, v, format!("time: sound fit {:.0} s", t0.elapsed().as_secs_f64()));
        sound_lines = sr.lines;
    }
    // 4c. Loudness across sections, per deck, relative to each other (`dynamics`, section 12).
    if !exact && opts.dynamics {
        let ctx = dynamics::Ctx { cli, verbose: v, channels: &channels, mix, origin, bf, nbars, act: &act };
        sound_lines.extend(dynamics::fit(&mut song, &ctx, &mut log)?);
    }
    let draft = song::emit(&song);
    let (ok, _) = beatscript::check(&draft)?;
    if !ok {
        return Err(format!("the recovered program does not check after the sound fit (a bug):\n{draft}"));
    }

    // 4d. The tempo map (section 15): where it moves, the program says it in F3's lines, and is scored from here on
    // against the input as it is (not warped).
    let mut tempo_note: Option<String> = None;
    let (origin, mono) = if moving {
        song.tempo_lines = map.lines();
        let text = song::emit(&song);
        let (ok, _) = beatscript::check(&text)?;
        if !ok {
            return Err(format!("the recovered program does not check with its tempo lines (a bug):\n{text}"));
        }
        let (bars_s, _) = beatscript::tempo_curve(&text).ok_or("the tempo lines make no curve (a bug)")?;
        let worst = (0..=nbars).map(|b| (bars_s[b.min(bars_s.len() - 1)] - map.secs(b as f64)).abs()).fold(0f64, f64::max);
        let note = format!("tempo map: {}; the program's lines: {}; its bar lines are within {:.1} ms of the map's", map.text(), map.lines().join(" / "), worst * 1000.0);
        say(&mut log, v, note.clone());
        tempo_note = Some(note);
        ((map.origin * 44100.0).max(0.0), onset::mono(&orig_mix.samples))
    } else {
        (origin, mono)
    };
    // the bar lines: of the input, and of the render (the program's own map where it has one)
    let curve: Option<Vec<f64>> = if moving { beatscript::tempo_curve(&song::emit(&song)).map(|c| c.0) } else { None };
    let bfp = 240.0 / bpm * 44100.0;
    let in_bar = |b: usize| -> f64 { if moving { map.at(b as f64) * 44100.0 } else { origin + b as f64 * bf } };
    let out_bar = |b: usize| -> f64 {
        match &curve {
            Some(c) => c[b.min(c.len() - 1)] * 44100.0,
            None => b as f64 * bfp,
        }
    };

    // 5. Render it and score it.
    let render = cli.render(&draft_with(&song))?;
    let fa = Features::of(&mono, 44100.0);
    let fb = Features::of(&onset::mono(&render.samples), 44100.0);
    let mut sections = Vec::new();
    for (i, j, d) in &seg.sections {
        let s = perceptual::score(&fa, &fb, in_bar(*i), in_bar(*j), out_bar(*i), out_bar(*j));
        sections.push(SectionReport { name: song::section_name(*d), start: *i, end: *j, scores: s });
    }
    let overall = perceptual::score(&fa, &fb, in_bar(0), in_bar(nbars), 0.0, out_bar(nbars));
    // the captain's scorer's terms (`perceptual::judge`) over the song's sections, the mix and each stem
    let jsec: Vec<(usize, usize)> = seg.sections.iter().map(|(i, j, _)| (perceptual::judge::frame_of(out_bar(*i)), perceptual::judge::frame_of(out_bar(*j)))).collect();
    let jmix = {
        let ja = perceptual::judge::JFeat::of(&mono);
        let jb = perceptual::judge::JFeat::of(&onset::mono(&render.samples));
        perceptual::judge::judge(&ja, &jb, perceptual::judge::frame_of(origin), 0, &jsec, perceptual::judge::MAX_LAG)
    };
    say(&mut log, v, format!("judge (the scorer's terms), mix: {}", jmix.text()));
    let mut judged = vec![("mix".to_string(), jmix)];
    let mut channel_scores = Vec::new();
    if channels.len() > 1 {
        for (ci, ch) in channels.iter().enumerate() {
            let sub_ids: Vec<Vec<u32>> = ids.iter().map(|row| row.iter().enumerate().map(|(ri, x)| if ch.roles.contains(&role_list[ri]) { *x } else { REST }).collect()).collect();
            // a render: the channel's own sections; other audio: the song's, with the channel's parts alone (so the
            // sound fit's lines and voices are in it)
            let text = if exact {
                let sub_seg = structure::segment(&sub_ids, &nov, costs);
                let mut sub = Song::new(bpm, role_list.clone(), song.inst.clone(), flip.clone(), song.patterns.clone(), &sub_seg, nbars_out);
                sub.vel = song.vel.clone();
                song::emit(&sub)
            } else {
                song::emit(&song.only(&ch.roles))
            };
            if sub_ids.iter().all(|r| r.iter().all(|x| *x == REST)) {
                channel_scores.push((ch.name.clone(), Scores::default()));
                continue;
            }
            let r = cli.render(&text)?;
            let target: &Pcm = if moving { &orig_pcms[ci] } else { &ch.pcm };
            let fc = Features::of(&onset::mono(&target.samples), 44100.0);
            let fr = Features::of(&onset::mono(&r.samples), 44100.0);
            let s = perceptual::score(&fc, &fr, in_bar(0), in_bar(nbars), 0.0, out_bar(nbars));
            say(&mut log, v, format!("stem {} alone: {}", ch.name, s.text()));
            if !exact {
                let ja = perceptual::judge::JFeat::of(&onset::mono(&target.samples));
                let jb = perceptual::judge::JFeat::of(&onset::mono(&r.samples));
                let j = perceptual::judge::judge(&ja, &jb, perceptual::judge::frame_of(origin), 0, &jsec, perceptual::judge::MAX_LAG);
                say(&mut log, v, format!("judge, stem {} alone: {}", ch.name, j.text()));
                judged.push((ch.name.clone(), j));
            }
            channel_scores.push((ch.name.clone(), s));
        }
    }

    let l0 = if exact { Some(score::l0(mix, &render)) } else { None };
    let same = match reference {
        Some(r) => Some(beatscript::same_as(&song::emit(&song), r)?),
        None => None,
    };

    // The header: what this is, the grid, and how well each section matches.
    let mut header = vec!["recovered by beatscript-round from audio, by analysis by synthesis (docs/ROUNDTRIP.md)".to_string()];
    if exact {
        let l = l0.as_ref().unwrap();
        header.push(format!(
            "the input is a beatscript render (its length is {nbars} bars at {} bpm to the frame); L0: {}",
            crate::model::tempo_text(bpm),
            if l.identical() { "sample identical".to_string() } else { format!("{} samples differ, max {}", l.differing, l.max_diff) }
        ));
    } else {
        header.push("the input is not a beatscript render: this program approximates it, it does not reproduce it".into());
        match &tempo_note {
            Some(n) => header.push(format!("{n}; first downbeat at {:.3} s (the audio before it is left out), {nbars} bars", origin / 44100.0)),
            None => header.push(format!(
                "grid: {} bpm {}, first downbeat at {:.3} s (the audio before it is left out), {nbars} bars",
                crate::model::tempo_text(bpm),
                if opts.beats.is_some() { "from the beats file" } else { "tracked" },
                origin / 44100.0
            )),
        }
        if channels.len() > 1 {
            header.push(format!("from stems: {}", channels.iter().map(|c| format!("{} -> {}", c.name, c.roles.join("+"))).collect::<Vec<_>>().join(", ")));
        }
    }
    header.push(format!("match per section (0..1: mean of spectral correlation, onset F, chroma; level-blind), overall {}", overall.text()));
    for s in &sections {
        let miss = seg.sections.iter().zip(&seg.mismatches).find(|(x, _)| x.0 == s.start).map_or(0, |x| *x.1);
        header.push(format!(
            "  {} bars {}-{}: {}{}",
            s.name,
            s.start + 1,
            s.end,
            s.scores.text(),
            if miss > 0 { format!(", {miss} part-bars approximated by the section's pattern") } else { String::new() }
        ));
    }
    for (n, s) in &channel_scores {
        header.push(format!("  stem {n} alone: {}", s.text()));
    }
    if !exact {
        header.push("the scorer's terms (log-mel spectral, long-term spectrum, 3-band onsets, chroma; level-aware), rendered parts against the input:".into());
        for (n, j) in &judged {
            header.push(format!("  {n}: {}", j.text()));
        }
    }
    if !sound_lines.is_empty() {
        header.push("sound fitted to the input's long-term spectrum (voices and kits from `beatscript instruments`, levels, EQ):".into());
        for l in &sound_lines {
            header.push(format!("  {l}"));
        }
    }
    song.header = header;
    let text = song::emit(&song);
    say(&mut log, v, format!("sections: {}", sections.iter().map(|s| format!("{} [{}-{}] {:.2}", s.name, s.start + 1, s.end, s.scores.mean())).collect::<Vec<_>>().join(", ")));

    Ok(Report {
        text,
        l0,
        same_as: same,
        exact,
        bpm,
        tracked_bpm,
        origin: origin / 44100.0,
        bars: nbars,
        sections,
        overall,
        channel_scores,
        judged,
        render,
        map,
        log,
    })
}

/// The program text of a song (a name for `song::emit` where the tempo lines matter to the reader).
fn draft_with(song: &Song) -> String {
    song::emit(song)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_from_length() {
        // first-beat: 8 bars at 124 bpm
        let frames = (8.0f64 * 240.0 / 124.0 * 44100.0).round() as usize;
        let c = grid_candidates(frames, 44100);
        assert!(c.contains(&(124.0, 8)), "{c:?}");
        assert!(c.contains(&(62.0, 4)), "the family shares a length: {c:?}");
        assert!(grid_candidates(12345, 44100).is_empty());
    }

    #[test]
    fn grid_positions() {
        let g = Grid { bpm: 124.0, bars: 8 };
        assert_eq!(g.pos(0, 0), 0);
        // the renderer starts an event on the next whole frame: 5334.67 -> 5335, 16004.03 -> 16005
        assert_eq!(g.pos(0, 1), 5335);
        assert_eq!(g.pos(0, 3), 16005);
    }

    #[test]
    fn solve_small() {
        let g = vec![vec![2.0, 1.0], vec![1.0, 3.0]];
        let x = solve(&g, &[3.0, 5.0]);
        assert!((x[0] - 0.8).abs() < 1e-6 && (x[1] - 1.4).abs() < 1e-6, "{x:?}");
    }

    #[test]
    fn members_prefer_runs() {
        let l = vec![Some(0), Some(1), Some(1), Some(1), Some(0), Some(0), None, Some(1)];
        assert_eq!(pick_members(&l, 1, 3), vec![1, 2, 3]);
        assert_eq!(pick_members(&l, 0, 8), vec![4, 5, 0]);
    }
}
