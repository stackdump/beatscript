//! Phrases of a recording, found on its beat grid, as cue points a BeatScript program can paste in
//! (docs/beatscript/audio.md, "Finding the cue points").
//!
//! Pure and deterministic: no I/O, no clock, no model (`no_std` + `alloc`, like [`crate::beatgrid`]). Given a recording's
//! samples (a vocal stem works best) and its [`BeatGrid`] (Beat This!'s, or [`crate::beatgrid::dsp_analyze`]'s, or a known
//! tempo and first downbeat):
//!
//! 1. [`bar_energies`]: the loudness of every bar from the first downbeat, in dB, and its contour (the loudness of each
//!    sixteenth of the bar).
//! 2. [`segment`]: each bar is **active**, **quiet** (well under the recording's loud level: talk, a breath, a thin
//!    passage) or **silent**. Runs of one state are the sections of the recording; an active run is cut into phrases of
//!    `phrase_bars` bars counted from where it starts (vocals that come in at bar 10 make phrases at 10, 18, 26, ...); a
//!    short quiet run inside an active stretch is a **dip** (a mark of its own, not a phrase).
//! 3. Repetition: phrases whose contours match (cosine of their mean-removed sixteenth contours at least
//!    `repeat_similarity`) are one group. The group heard most often (at least three times) is the **hook**; other
//!    repeated groups are **chorus** material lettered by first appearance, and the rest is **verse**.
//! 4. [`cue_lines`]: `cue NAME.LABEL at bar N` lines (seconds instead when the grid is not steady), with a comment that
//!    says how long and what, and the `let` options (`bpm`, `offset`) that make the bars mean the grid's bars.
//!
//! The labels are a heuristic from loudness alone (the only thing measured): `intro_talk` is a quiet start, `hook` the
//! most repeated phrase. They are suggestions to read and rename, never engine facts.

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use libm::{log10, round, sqrt};

use crate::beatgrid::BeatGrid;

/// Sixteenths in a bar's contour (a bar of four beats: one value per sixteenth).
pub const CONTOUR: usize = 16;

/// What a bar's loudness says about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activity {
    Active,
    Quiet,
    Silent,
}

/// One bar of the recording, from the first downbeat: bar 0 starts there.
#[derive(Clone, Debug, PartialEq)]
pub struct BarEnergy {
    pub bar: u32,
    /// Where it starts, seconds into the recording.
    pub start: f64,
    /// Its RMS loudness, dBFS (-120 for digital silence).
    pub db: f64,
    /// The loudness of each sixteenth, dBFS.
    pub contour: [f64; CONTOUR],
}

/// How [`segment`] reads the bars.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhraseOpts {
    /// Bars in a phrase (8: the phrase of most dance music).
    pub phrase_bars: u32,
    /// A bar more than this many dB under the loud level (the 90th percentile of the bars) is quiet.
    pub quiet_db: f64,
    /// A bar more than this many dB under the loud level, or under -60 dBFS, is silent.
    pub silent_db: f64,
    /// A quiet run inside an active stretch this many bars long or shorter is a dip, not a section.
    pub dip_bars: u32,
    /// Phrases whose contours have at least this cosine are one group.
    pub repeat_similarity: f64,
}

impl Default for PhraseOpts {
    fn default() -> Self {
        PhraseOpts { phrase_bars: 8, quiet_db: 12.0, silent_db: 30.0, dip_bars: 2, repeat_similarity: 0.9 }
    }
}

/// A run of bars and what it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Phrase {
    /// The cue point's name: a label, and `_2`, `_3` for the second and third of one label.
    pub name: String,
    /// `intro_talk`, `intro`, `hook`, `chorus_a`, `verse`, `dip`, `break`, `gap`, `outro`.
    pub label: &'static str,
    pub start_bar: u32,
    pub bars: u32,
    /// Where it starts, seconds into the recording.
    pub start: f64,
    pub activity: Activity,
    /// Its mean loudness, dBFS.
    pub db: f64,
    /// The phrase group it repeats (an index into the groups, in order of first appearance), for an active phrase.
    pub group: Option<usize>,
    /// How many phrases are in its group.
    pub times: u32,
}

fn db(sum_sq: f64, n: usize) -> f64 {
    if n == 0 || !(sum_sq > 0.0) {
        return -120.0;
    }
    let rms = sqrt(sum_sq / n as f64);
    (20.0 * log10(rms)).max(-120.0)
}

/// The loudness of every whole bar from the grid's first downbeat (mono samples at `sample_rate`).
pub fn bar_energies(samples: &[f32], sample_rate: f64, grid: &BeatGrid) -> Vec<BarEnergy> {
    let bpb = grid.beats_per_bar.max(1) as i64;
    let mut out = Vec::new();
    let mut bar = 0u32;
    loop {
        let t0 = grid.time(bar as i64 * bpb);
        let t1 = grid.time((bar as i64 + 1) * bpb);
        let (a, mut b) = ((t0 * sample_rate) as usize, (t1 * sample_rate) as usize);
        // a bar the recording ends a hair before (under 1% of a bar: rounding of its length) is still a whole bar
        if b > samples.len() && b - samples.len() <= (b - a) / 100 + 1 {
            b = samples.len();
        }
        if !(t1 > t0) || b > samples.len() || a >= b {
            break;
        }
        let mut contour = [0.0; CONTOUR];
        let mut all = 0.0;
        for (i, c) in contour.iter_mut().enumerate() {
            let (s, e) = (a + (b - a) * i / CONTOUR, a + (b - a) * (i + 1) / CONTOUR);
            let sq: f64 = samples[s..e].iter().map(|x| (*x as f64) * (*x as f64)).sum();
            all += sq;
            *c = db(sq, e - s);
        }
        out.push(BarEnergy { bar, start: t0, db: db(all, b - a), contour });
        bar += 1;
    }
    out
}

fn percentile(v: &[f64], p: f64) -> f64 {
    let mut s: Vec<f64> = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
    if s.is_empty() {
        return -120.0;
    }
    s[((s.len() - 1) as f64 * p) as usize]
}

/// Each bar's activity, against the recording's loud level.
pub fn activity(bars: &[BarEnergy], opts: &PhraseOpts) -> Vec<Activity> {
    let loud = percentile(&bars.iter().map(|b| b.db).collect::<Vec<_>>(), 0.9);
    bars.iter()
        .map(|b| {
            if b.db < loud - opts.silent_db || b.db < -60.0 {
                Activity::Silent
            } else if b.db < loud - opts.quiet_db {
                Activity::Quiet
            } else {
                Activity::Active
            }
        })
        .collect()
}

fn shape(bars: &[BarEnergy]) -> Vec<f64> {
    let v: Vec<f64> = bars.iter().flat_map(|b| b.contour.iter().map(|d| d.max(-90.0))).collect();
    let m = v.iter().sum::<f64>() / v.len().max(1) as f64;
    v.into_iter().map(|x| x - m).collect()
}

fn cosine(a: &[f64], b: &[f64]) -> f64 {
    let n = a.len().min(b.len());
    let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
    for i in 0..n {
        ab += a[i] * b[i];
        aa += a[i] * a[i];
        bb += b[i] * b[i];
    }
    if !(aa > 0.0 && bb > 0.0) {
        return 0.0;
    }
    ab / sqrt(aa * bb)
}

/// The recording's phrases, in order, covering every bar once.
pub fn segment(bars: &[BarEnergy], opts: &PhraseOpts) -> Vec<Phrase> {
    let act = activity(bars, opts);
    // runs of one activity
    let mut runs: Vec<(usize, usize, Activity)> = Vec::new();
    for (i, a) in act.iter().enumerate() {
        match runs.last_mut() {
            Some(r) if r.2 == *a => r.1 = i + 1,
            _ => runs.push((i, i + 1, *a)),
        }
    }
    // a short quiet or silent run between two active ones is a dip: it does not cut the active stretch's phrase grid
    let first_active = runs.iter().position(|r| r.2 == Activity::Active);
    let last_active = runs.iter().rposition(|r| r.2 == Activity::Active);
    let mut out: Vec<Phrase> = Vec::new();
    let mut i = 0;
    let phrase = opts.phrase_bars.max(1) as usize;
    let mean_db = |a: usize, b: usize| bars[a..b].iter().map(|x| x.db).sum::<f64>() / (b - a).max(1) as f64;
    let push = |out: &mut Vec<Phrase>, label: &'static str, a: usize, b: usize, act: Activity| {
        out.push(Phrase { name: String::new(), label, start_bar: a as u32, bars: (b - a) as u32, start: bars[a].start, activity: act, db: mean_db(a, b), group: None, times: 0 });
    };
    while i < runs.len() {
        let (a, b, k) = runs[i];
        if k == Activity::Active {
            // the active stretch: this run and every later one joined across dips
            let mut end = b;
            let mut dips: Vec<(usize, usize)> = Vec::new();
            let mut j = i + 1;
            while j + 1 < runs.len() && runs[j].2 != Activity::Active && runs[j].1 - runs[j].0 <= opts.dip_bars as usize && runs[j + 1].2 == Activity::Active {
                dips.push((runs[j].0, runs[j].1));
                end = runs[j + 1].1;
                j += 2;
            }
            let mut s = a;
            while s < end {
                let e = (s + phrase).min(end);
                push(&mut out, "verse", s, e, Activity::Active);
                s = e;
            }
            for (da, db_) in dips {
                push(&mut out, "dip", da, db_, Activity::Quiet);
            }
            i = j;
        } else {
            let label = match (Some(i) < first_active || first_active.is_none(), Some(i) > last_active, k) {
                (true, _, Activity::Quiet) => "intro_talk",
                (true, _, Activity::Silent) => "intro",
                (_, true, _) => "outro",
                (_, _, Activity::Quiet) => "break",
                _ => "gap",
            };
            push(&mut out, label, a, b, k);
            i += 1;
        }
    }
    out.sort_by_key(|p| (p.start_bar, p.label == "dip"));
    // repetition among the active phrases of the full length
    let mut groups: Vec<(Vec<f64>, Vec<usize>)> = Vec::new();
    for (pi, p) in out.iter().enumerate() {
        if p.activity != Activity::Active || p.bars as usize != phrase {
            continue;
        }
        let sh = shape(&bars[p.start_bar as usize..(p.start_bar + p.bars) as usize]);
        match groups.iter_mut().find(|g| cosine(&g.0, &sh) >= opts.repeat_similarity) {
            Some(g) => g.1.push(pi),
            None => groups.push((sh, vec![pi])),
        }
    }
    let most = groups.iter().map(|g| g.1.len()).max().unwrap_or(0);
    let hook = if most >= 3 { groups.iter().position(|g| g.1.len() == most) } else { None };
    let mut letter = 0u8;
    for (gi, g) in groups.iter().enumerate() {
        let label: &'static str = if Some(gi) == hook {
            "hook"
        } else if g.1.len() >= 2 {
            let l = ["chorus_a", "chorus_b", "chorus_c", "chorus_d"].get(letter as usize).copied().unwrap_or("chorus");
            letter += 1;
            l
        } else {
            "verse"
        };
        for &pi in &g.1 {
            out[pi].label = label;
            out[pi].group = Some(gi);
            out[pi].times = g.1.len() as u32;
        }
    }
    // names: the label, and _2, _3 ... for the later ones of one label
    let mut seen: Vec<(&'static str, u32)> = Vec::new();
    for p in out.iter_mut() {
        let n = match seen.iter_mut().find(|s| s.0 == p.label) {
            Some(s) => {
                s.1 += 1;
                s.1
            }
            None => {
                seen.push((p.label, 1));
                1
            }
        };
        p.name = if n == 1 { String::from(p.label) } else { format!("{}_{n}", p.label) };
    }
    out
}

fn num(x: f64, places: i32) -> String {
    let f = libm::pow(10.0, places as f64);
    let v = round(x * f) / f;
    let mut s = format!("{v:.*}", places as usize);
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    s
}

/// The phrases as BeatScript lines for the audio value `name`: a comment with the `let` options that make the bars the
/// grid's (`bpm`, `offset`), then one `cue` line per phrase (not the dips' and gaps', which are said in comments), in
/// bars when the grid is steady and in seconds when it is not.
pub fn cue_lines(name: &str, grid: &BeatGrid, phrases: &[Phrase]) -> String {
    let mut s = format!(
        "# phrases of `{name}`, found from its loudness on the beat grid (a suggestion: read, rename, keep what you use)\n# let {name} = stems \"sha256:...\" bpm {} offset {}s\n",
        num(grid.bpm(), 2),
        num(grid.first_downbeat_time(), 3)
    );
    for p in phrases {
        let what = match p.label {
            "hook" => format!("{} bars, the most repeated phrase ({}x)", p.bars, p.times),
            l if l.starts_with("chorus") => format!("{} bars, repeated {}x", p.bars, p.times),
            "dip" => format!("{} bars quieter ({} dB)", p.bars, num(p.db, 1)),
            _ => format!("{} bars, {}", p.bars, match p.activity {
                Activity::Active => "active",
                Activity::Quiet => "quiet",
                Activity::Silent => "silent",
            }),
        };
        let at = if grid.steady { format!("bar {}", p.start_bar) } else { format!("{}s", num(p.start, 3)) };
        let line = format!("cue {name}.{} at {at}", p.name);
        if matches!(p.label, "dip" | "gap") {
            s.push_str(&format!("# {line}   # {what}\n"));
        } else {
            s.push_str(&format!("{line}   # {what}\n"));
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::beatgrid::GridSource;

    const SR: f64 = 8000.0;

    fn grid(bpm: f64, first: f64, seconds: f64) -> BeatGrid {
        let period = 60.0 / bpm;
        let n = (seconds / period) as usize + 1;
        BeatGrid { source: GridSource::Known, period, beats_per_bar: 4, steady: true, confidence: 1.0, residual_ms: 0.0, beats: (0..n).map(|k| k as f64 * period).collect(), first_downbeat: (first / period) as usize }
    }

    /// A made-up recording (CC0: it is arithmetic): per bar, a level and a rhythm (which sixteenths sound).
    fn render(bars: &[(f32, u16)], bpm: f64) -> Vec<f32> {
        let bar = (SR * 240.0 / bpm) as usize;
        let mut out = vec![0.0f32; bar * bars.len()];
        for (bi, (lvl, rhythm)) in bars.iter().enumerate() {
            for i in 0..bar {
                let six = i * 16 / bar;
                let on = rhythm & (1 << six) != 0;
                let ph = (bi * bar + i) as f32 * 440.0 * 2.0 * core::f32::consts::PI / SR as f32;
                out[bi * bar + i] = if on { lvl * libm::sinf(ph) } else { lvl * 0.05 * libm::sinf(ph) };
            }
        }
        out
    }

    #[test]
    fn a_quiet_start_then_eight_bar_phrases_a_dip_and_an_outro_gap() {
        const HOOK: u16 = 0b1011_0110_1101_1011;
        const VERSE: u16 = 0b0101_0101_0101_0101;
        let mut bars: Vec<(f32, u16)> = vec![(0.02, 0xffff); 4]; // talk
        for blk in 0..6 {
            let r = if blk % 2 == 0 { HOOK } else { VERSE };
            bars.extend(core::iter::repeat((0.5, r)).take(8));
        }
        bars.extend(core::iter::repeat((0.5, HOOK)).take(8));
        bars[55] = (0.03, 0xffff); // a one-bar dip inside the seventh phrase
        bars.extend(core::iter::repeat((0.0, 0)).take(3)); // the end
        let s = render(&bars, 120.0);
        let g = grid(120.0, 0.0, s.len() as f64 / SR);
        let e = bar_energies(&s, SR, &g);
        assert_eq!(e.len(), bars.len());
        let ps = segment(&e, &PhraseOpts::default());
        let names: Vec<(&str, u32, u32)> = ps.iter().map(|p| (p.name.as_str(), p.start_bar, p.bars)).collect();
        assert_eq!(names[0], ("intro_talk", 0, 4), "{names:?}");
        assert_eq!(names[1], ("hook", 4, 8), "{names:?}");
        assert_eq!(names[2], ("chorus_a", 12, 8), "{names:?}");
        // the dip is a mark of its own and the phrase grid runs on across it
        assert!(names.contains(&("dip", 55, 1)), "{names:?}");
        assert!(ps.iter().any(|p| p.start_bar == 52 && p.bars == 8 && p.label != "dip"), "{names:?}");
        assert_eq!(*names.last().unwrap(), ("outro", 60, 3), "{names:?}");
        assert!(ps.iter().filter(|p| p.label == "hook").count() >= 3, "{names:?}");
        // every bar is in exactly one phrase that is not a dip
        let covered: u32 = ps.iter().filter(|p| p.label != "dip").map(|p| p.bars).sum();
        assert_eq!(covered, bars.len() as u32);
    }

    #[test]
    fn the_cue_lines_are_beatscript_in_bars_or_seconds() {
        let mut bars: Vec<(f32, u16)> = vec![(0.0, 0); 2];
        bars.extend(core::iter::repeat((0.5, 0xffff)).take(8));
        let s = render(&bars, 140.0);
        let mut g = grid(140.0, 0.0, s.len() as f64 / SR);
        let ps = segment(&bar_energies(&s, SR, &g), &PhraseOpts::default());
        let t = cue_lines("crank", &g, &ps);
        assert!(t.contains("# let crank = stems \"sha256:...\" bpm 140 offset 0s"), "{t}");
        assert!(t.contains("cue crank.intro at bar 0"), "{t}");
        assert!(t.contains("cue crank.verse at bar 2   # 8 bars, active"), "{t}");
        g.steady = false;
        let t = cue_lines("crank", &g, &ps);
        assert!(t.contains("cue crank.verse at 3.429s"), "{t}");
    }

    #[test]
    fn it_is_deterministic() {
        let bars: Vec<(f32, u16)> = (0..40).map(|i| (0.1 + (i % 5) as f32 * 0.1, (i * 2654435761u32 as usize) as u16)).collect();
        let s = render(&bars, 128.0);
        let g = grid(128.0, 0.0, s.len() as f64 / SR);
        let a = segment(&bar_energies(&s, SR, &g), &PhraseOpts::default());
        let b = segment(&bar_energies(&s, SR, &g), &PhraseOpts::default());
        assert_eq!(a, b);
    }
}
