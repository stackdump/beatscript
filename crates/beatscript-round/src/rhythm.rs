//! The rhythm of a tonal part: which steps start a note, where it rests and how long a note holds
//! (docs/ROUNDTRIP.md, section 14).
//!
//! The lines of iteration 3 were read off the stems by pitch, step by step, and their lengths were one value per part:
//! a held note was written as a retrigger on every voiced step, or as a note of the part's length. The scorer's rhythm
//! term correlates onset envelopes (a held note has none, a retrigger has one), so the tonal stems' rhythm scored near
//! zero while their pitches were right. Here the stem gives, per 16th step,
//!
//! - an **onset strength**: the rectified rise of log band power (the scorer's onset envelope: 20-200 Hz, 200 Hz-2 kHz,
//!   2-11 kHz, each scaled by its own mean rise and weighted by its share of the stem's power) at the step's start;
//! - a **level**: the stem's power from 30 Hz to 5 kHz over the step after its attack.
//!
//! Over the bars of one pattern (a bar type) those become a plan: a step whose mean onset strength reaches a share of
//! the pattern's strongest starts a note; a note holds until its level drops sharply (a release: more than `STEP_DB`
//! from one step to the next) or far (`HOLD_DB` under its first step); the rest are rests. The language writes a hold two ways: `c2^` (a slide: without `glide=` it holds the note until
//! the next note starts, the compiler's `dur = next - step + 1`) when the note is held through to the next one, and the
//! part's one `len=` for the notes that stop before it (the median of their holds).

use crate::spec::fft;
use crate::wav::Pcm;

const N: usize = 2048;
const HOP: usize = 512;
/// A note holds while its step's level falls by less than `STEP_DB` from the step before (a release falls further; a
/// struck note's own decay does not) and stays within `HOLD_DB` of its first step's.
pub const STEP_DB: f64 = 6.0;
pub const HOLD_DB: f64 = 30.0;
/// The share of a pattern's strongest onset a step must reach to start a note: each is a candidate the guard judges.
/// A retrigger of a note still sounding rises less in log power than a note out of silence, hence the low share.
pub const SHARES: [f64; 4] = [0.15, 0.3, 0.5, 0.7];
/// A step whose onset strength is under this share of the stem's loud onsets (the 90th percentile over the steps where
/// the part plays) starts no note, whatever the pattern's strongest: a quiet bar type of bleed is not a riff.
const FLOOR: f64 = 0.15;
/// A pattern whose strongest step stands this little above its quiet steps (a share of the raw strongest) has no
/// rhythm of its own to read.
const FLAT: f64 = 0.2;

/// Per 16th step of the input from its first downbeat: onset strength and level (dB).
#[derive(Clone, Debug)]
pub struct StepEnv {
    pub onset: Vec<f64>,
    pub level: Vec<f64>,
}

/// The onset envelope and level of a stem, per step of 16 a bar (`bf` frames a bar, the first downbeat at `origin`).
pub fn step_env(pcm: &Pcm, origin: f64, bf: f64, nbars: usize) -> StepEnv {
    let sr = pcm.sr as f64;
    let x: Vec<f64> = pcm.samples.chunks_exact(2).map(|c| (c[0] as f64 + c[1] as f64) * 0.5 / 32768.0).collect();
    let frames = if x.len() > N { (x.len() - N) / HOP + 1 } else { 0 };
    let hann: Vec<f64> = (0..N).map(|i| 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / N as f64).cos()).collect();
    let bin = |f: f64| ((f * N as f64 / sr).ceil() as usize).min(N / 2);
    let bands = [(bin(20.0), bin(200.0)), (bin(200.0), bin(2000.0)), (bin(2000.0), bin(11025.0))];
    let lev = (bin(30.0), bin(5000.0));
    let mut bp: [Vec<f64>; 3] = [vec![0.0; frames], vec![0.0; frames], vec![0.0; frames]];
    let mut lp = vec![0f64; frames];
    let (mut re, mut im) = (vec![0f64; N], vec![0f64; N]);
    for t in 0..frames {
        for i in 0..N {
            re[i] = x[t * HOP + i] * hann[i];
            im[i] = 0.0;
        }
        fft(&mut re, &mut im);
        let p = |k: usize| re[k] * re[k] + im[k] * im[k];
        for (b, (lo, hi)) in bands.iter().enumerate() {
            bp[b][t] = (*lo..*hi).map(p).sum();
        }
        lp[t] = (lev.0..lev.1).map(p).sum();
    }
    // each band's rectified rise of log power, as the scorer's onset envelope; scaled by its mean rise and weighted
    // by its share of the power, so that an empty band's noise does not count as much as the bass's attacks
    let means: Vec<f64> = bp.iter().map(|b| b.iter().sum::<f64>() / b.len().max(1) as f64 + 1e-12).collect();
    let top = means.iter().cloned().fold(0.0, f64::max);
    let mut on = vec![0f64; frames];
    for (b, p) in bp.iter().enumerate() {
        let l: Vec<f64> = p.iter().map(|v| (v / means[b] * 100.0).ln_1p()).collect();
        let d: Vec<f64> = (0..frames).map(|t| if t == 0 { 0.0 } else { (l[t] - l[t - 1]).max(0.0) }).collect();
        let md = d.iter().sum::<f64>() / d.len().max(1) as f64 + 1e-12;
        let w = (means[b] / top).sqrt();
        for t in 0..frames {
            on[t] += w * d[t] / md;
        }
    }
    // a frame's time is its window's centre
    let centre = |t: usize| (t * HOP + N / 2) as f64;
    let frame_near = |s: f64| -> usize { (((s - N as f64 / 2.0) / HOP as f64).round().max(0.0) as usize).min(frames.saturating_sub(1)) };
    let step = bf / 16.0;
    let mut onset = Vec::with_capacity(nbars * 16);
    let mut level = Vec::with_capacity(nbars * 16);
    for s in 0..nbars * 16 {
        let t0 = origin + s as f64 * step;
        if frames == 0 {
            onset.push(0.0);
            level.push(-120.0);
            continue;
        }
        // the attack: 30 ms either side of the step's start
        let (a, b) = (frame_near(t0 - 0.03 * sr), frame_near(t0 + 0.03 * sr));
        onset.push((a..=b).map(|t| on[t]).fold(0.0, f64::max));
        // the body: from a third of the step to its end
        let (c, d) = (frame_near(t0 + step / 3.0), frame_near(t0 + step));
        let n = (c..=d).filter(|t| centre(*t) < t0 + step + HOP as f64).count().max(1);
        let pw = (c..=d).filter(|t| centre(*t) < t0 + step + HOP as f64).map(|t| lp[t]).sum::<f64>() / n as f64;
        level.push(10.0 * (pw + 1e-12).log10());
    }
    StepEnv { onset, level }
}

/// A bar's rhythm: per step, whether a note starts there, and for a note how many steps it sounds (itself included)
/// and whether it holds through to the next note (or the bar's end).
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub start: [bool; 16],
    pub hold: [u8; 16],
    pub legato: [bool; 16],
}

impl Plan {
    /// The median hold of the notes that stop before the next one starts (`len=` for them), if any.
    pub fn short_len(&self) -> Option<u8> {
        let mut h: Vec<u8> = (0..16).filter(|s| self.start[*s] && !self.legato[*s]).map(|s| self.hold[s]).collect();
        h.sort();
        h.get(h.len() / 2).copied()
    }
    pub fn notes(&self) -> usize {
        self.start.iter().filter(|x| **x).count()
    }
}

/// The loud onsets of a stem: the 90th percentile of the onset strength over the steps of `bars`.
pub fn loud_onset(env: &StepEnv, bars: &[usize]) -> f64 {
    let mut v: Vec<f64> = bars.iter().flat_map(|b| (0..16).map(move |s| b * 16 + s)).filter_map(|i| env.onset.get(i).copied()).collect();
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[(v.len() * 9 / 10).min(v.len() - 1)]
}

/// The plan of a pattern from the bars it plays in: a step starts a note where the bars' mean onset strength, less the
/// pattern's quiet steps' (the lower quartile), reaches `share` of the strongest step's (and the raw strength `FLOOR` of
/// `loud`, the stem's loud onsets); a note holds while the median over
/// the bars of its step's level falls less than `STEP_DB` from the step before and less than `HOLD_DB` from its first
/// step. A pattern with no onset at all (a pad
/// held from the bar before) starts its note on the bar line, as the language must (a note does not tie across bars).
pub fn plan(env: &StepEnv, bars: &[usize], share: f64, loud: f64) -> Plan {
    let mut o = [0f64; 16];
    let bars: Vec<usize> = bars.iter().copied().filter(|b| (b + 1) * 16 <= env.onset.len()).collect();
    for b in &bars {
        for s in 0..16 {
            o[s] += env.onset[b * 16 + s] / bars.len() as f64;
        }
    }
    // Strength above the pattern's quiet steps (its lower quartile): a pad's modulation or a reverb's tail rises a
    // little on every step, and a share of the raw strongest would make every step a note.
    let mut sorted = o;
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let base = sorted[4];
    let top_raw = sorted[15];
    let c: Vec<f64> = o.iter().map(|x| (x - base).max(0.0)).collect();
    let top = c.iter().cloned().fold(0.0, f64::max);
    let mut start = [false; 16];
    if top_raw > 0.0 && top < FLAT * top_raw {
        // no step stands out: every step a note when they are all loud (a run of sixteenths), else the bar line only
        let mean = o.iter().sum::<f64>() / 16.0;
        if mean >= 0.5 * loud {
            start = [true; 16];
        }
    } else {
        for s in 0..16 {
            start[s] = top > 0.0 && c[s] >= share * top && o[s] >= FLOOR * loud;
        }
    }
    if !start.iter().any(|x| *x) {
        start[0] = true;
    }
    let mut hold = [0u8; 16];
    let mut legato = [false; 16];
    for s in (0..16).filter(|s| start[*s]) {
        let next = (s + 1..16).find(|t| start[*t]).unwrap_or(16);
        let mut h = 1;
        let median = |f: &dyn Fn(usize) -> f64| -> f64 {
            let mut d: Vec<f64> = bars.iter().map(|b| f(*b)).collect();
            d.sort_by(|a, b| a.partial_cmp(b).unwrap());
            d.get(d.len() / 2).copied().unwrap_or(f64::MIN)
        };
        for t in s + 1..next {
            let step = median(&|b| env.level[b * 16 + t] - env.level[b * 16 + t - 1]);
            let total = median(&|b| env.level[b * 16 + t] - env.level[b * 16 + s]);
            if step < -STEP_DB || total < -HOLD_DB {
                break;
            }
            h += 1;
        }
        hold[s] = h as u8;
        legato[s] = s + h == next;
    }
    Plan { start, hold, legato }
}

/// A note name (`c#2`, `bb3`) as MIDI, marks after it ignored.
pub fn parse_note(t: &str) -> Option<u8> {
    let t = t.trim_end_matches(|c: char| c == '^' || c == '!' || c == '.' || c == '&');
    let mut ch = t.chars();
    let pc: i32 = match ch.next()? {
        'c' => 0,
        'd' => 2,
        'e' => 4,
        'f' => 5,
        'g' => 7,
        'a' => 9,
        'b' => 11,
        _ => return None,
    };
    let rest: String = ch.collect();
    let (acc, oct) = if let Some(r) = rest.strip_prefix('#') {
        (1, r)
    } else if let Some(r) = rest.strip_prefix('b') {
        (-1, r)
    } else {
        (0, rest.as_str())
    };
    let oct: i32 = oct.parse().ok()?;
    let m = (oct + 1) * 12 + pc + acc;
    (0..=127).contains(&m).then_some(m as u8)
}

/// A monophonic pattern's notes, a step each (`~` and anything that is not a note: none).
pub fn parse_line(text: &str) -> Option<[Option<u8>; 16]> {
    let terms: Vec<&str> = text.split_whitespace().collect();
    if terms.len() != 16 {
        return None;
    }
    let mut out = [None; 16];
    for (s, t) in terms.iter().enumerate() {
        out[s] = parse_note(t);
    }
    Some(out)
}

/// A line written to a plan: each note's pitch is the first pitch `read` gives over the steps it sounds, else the
/// nearest note of `cur` (the pattern as it was), else `fallback`; `^` on a note held to the next.
pub fn mono_text(p: &Plan, read: &[Option<u8>; 16], cur: Option<&[Option<u8>; 16]>, fallback: u8) -> String {
    let mut out = Vec::with_capacity(16);
    for s in 0..16 {
        if !p.start[s] {
            out.push("~".to_string());
            continue;
        }
        let next = (s + 1..16).find(|t| p.start[*t]).unwrap_or(16);
        let span = s..(s + p.hold[s].max(1) as usize).min(next);
        let pitch = span
            .clone()
            .find_map(|t| read[t])
            .or_else(|| (s..next).find_map(|t| read[t]))
            .or_else(|| cur.and_then(|c| (0..16).filter_map(|d| [s.checked_sub(d), Some(s + d)].into_iter().flatten().find_map(|t| c.get(t).copied().flatten())).next()))
            .unwrap_or(fallback);
        out.push(format!("{}{}", crate::model::note_name(pitch), if p.legato[s] { "^" } else { "" }));
    }
    out.join(" ")
}

/// A chord pattern written to a plan: `term` (`chord(am)`) on every note, `^` on a chord held to the next.
pub fn chord_text(p: &Plan, term: &str) -> String {
    (0..16).map(|s| if !p.start[s] { "~".to_string() } else { format!("{term}{}", if p.legato[s] { "^" } else { "" }) }).collect::<Vec<_>>().join(" ")
}

/// One chord term of a pattern (`chord(am)`, `chord(c#m7, 4)`), if the pattern is that and nothing else.
pub fn single_chord(text: &str) -> Option<&str> {
    let t = text.trim();
    (t.starts_with("chord(") && t.ends_with(')') && t.matches('(').count() == 1 && t.matches(')').count() == 1).then_some(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tone of `f` Hz struck on the given steps of every bar, each note held for its number of steps (then silent).
    fn riff(bpm: f64, bars: usize, notes: &[(usize, usize)], f: f64) -> Pcm {
        let sr = 44100.0;
        let bf = 240.0 / bpm * sr;
        let n = (bars as f64 * bf) as usize + 4096;
        let mut x = vec![0f64; n];
        for b in 0..bars {
            for &(s, h) in notes {
                let a = (b as f64 * bf + s as f64 * bf / 16.0) as usize;
                let e = (a as f64 + h as f64 * bf / 16.0) as usize;
                for i in a..e.min(n) {
                    let t = (i - a) as f64 / sr;
                    // a struck tone: a quick attack, a slow decay
                    let env = (t / 0.003).min(1.0) * (-t / 0.3).exp();
                    x[i] += 0.4 * env * (2.0 * std::f64::consts::PI * f * t).sin() + 0.1 * env * (4.0 * std::f64::consts::PI * f * t).sin();
                }
            }
        }
        let samples = x.iter().flat_map(|v| {
            let s = (v * 32767.0) as i16;
            [s, s]
        });
        Pcm { sr: 44100, samples: samples.collect() }
    }

    #[test]
    fn onsets_rests_and_holds() {
        // notes at 0 (held 3, then a rest), 4 (held to 8), 8 (one step), 10 (held to the bar's end)
        let notes = [(0, 3), (4, 4), (8, 1), (10, 6)];
        let pcm = riff(126.0, 8, &notes, 110.0);
        let bf = 240.0 / 126.0 * 44100.0;
        let env = step_env(&pcm, 0.0, bf, 8);
        let bars: Vec<usize> = (1..8).collect();
        let loud = loud_onset(&env, &bars);
        let p = plan(&env, &bars, 0.3, loud);
        let starts: Vec<usize> = (0..16).filter(|s| p.start[*s]).collect();
        assert_eq!(starts, vec![0, 4, 8, 10], "{p:?}");
        assert_eq!(p.hold[0], 3, "{p:?}");
        assert!(!p.legato[0] && p.legato[4] && p.legato[10], "{p:?}");
        assert_eq!(p.hold[8], 1, "{p:?}");
        let read = [None; 16];
        let text = mono_text(&p, &read, None, 45);
        assert_eq!(text, "a2 ~ ~ ~ a2^ ~ ~ ~ a2 ~ a2^ ~ ~ ~ ~ ~");
        assert_eq!(p.short_len(), Some(3));
        assert_eq!(chord_text(&p, "chord(am)"), "chord(am) ~ ~ ~ chord(am)^ ~ ~ ~ chord(am) ~ chord(am)^ ~ ~ ~ ~ ~");
    }

    #[test]
    fn a_pad_under_the_riff() {
        // a riff on 2, 5, 10, 13 over a pad that swells a little on every step (a tremolo)
        let sr = 44100.0;
        let bpm = 124.0;
        let bf = 240.0 / bpm * sr;
        let riff = riff(bpm, 8, &[(2, 1), (5, 1), (10, 1), (13, 1)], 440.0);
        let mut x: Vec<i16> = riff.samples.clone();
        for (i, v) in x.chunks_exact_mut(2).enumerate() {
            let t = i as f64 / sr;
            let step = (i as f64 / (bf / 16.0)).fract();
            let p = 0.15 * (0.8 + 0.2 * (1.0 - step)) * ((2.0 * std::f64::consts::PI * 220.0 * t).sin() + 0.5 * (2.0 * std::f64::consts::PI * 277.2 * t).sin());
            let s = (v[0] as f64 + p * 32767.0).clamp(-32768.0, 32767.0) as i16;
            v[0] = s;
            v[1] = s;
        }
        let pcm = Pcm { sr: 44100, samples: x };
        let env = step_env(&pcm, 0.0, bf, 8);
        let bars: Vec<usize> = (1..8).collect();
        let loud = loud_onset(&env, &bars);
        let p = plan(&env, &bars, 0.3, loud);
        assert_eq!((0..16).filter(|s| p.start[*s]).collect::<Vec<_>>(), vec![2, 5, 10, 13], "{p:?}");
    }

    #[test]
    fn notes_parse_and_print() {
        assert_eq!(parse_note("a2"), Some(45));
        assert_eq!(parse_note("c#4^"), Some(61));
        assert_eq!(parse_note("bb3"), Some(58));
        assert_eq!(parse_note("~"), None);
        let l = parse_line("a2 ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ c3").unwrap();
        assert_eq!((l[0], l[15]), (Some(45), Some(48)));
        // pitches from the read line first, then the pattern as it was
        let p = Plan { start: [true, false, false, false, true, false, false, false, false, false, false, false, false, false, false, false], hold: [2, 0, 0, 0, 12, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], legato: [false, false, false, false, true, false, false, false, false, false, false, false, false, false, false, false] };
        let mut read = [None; 16];
        read[5] = Some(52);
        assert_eq!(mono_text(&p, &read, Some(&l), 40), "a2 ~ ~ ~ e3^ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~");
        assert_eq!(single_chord("chord(c#m7, 4)"), Some("chord(c#m7, 4)"));
        assert_eq!(single_chord("chord(am) ~"), None);
    }
}
