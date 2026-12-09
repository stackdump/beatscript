//! Voices, kits, levels and tone for audio that is not a render (docs/ROUNDTRIP.md, section 11).
//!
//! After the notes and sections are recovered, each part's sound is still a first guess from a short list and every
//! level is the default. This fits them to the input, judged by the long-term spectrum (`timbre`), with
//! `beatscript render` as the forward model:
//!
//! 0. **Notes** (section 13). Proposed from the stem directly: a harmony pattern's chord from the stem's chroma (triads
//!    and sevenths, in the part's octave or one up), a vocal or bass pattern's line read step by step (harmonic sum),
//!    and a lead left out; each kept only if the guard says so.
//! 1. **Voices and kits.** For every part, every voice of `beatscript instruments` (for a drum part, every kit) plays the
//!    part's commonest bars in a short excerpt. Each excerpt's spectrum, with the other parts' and with the gains that fit
//!    best, is compared with the stem (or the mix): the few best per part are kept (the pruning). The finalists are then
//!    rendered with the channel, a part at a time, and the guard's best kept. The vocal stem's melody (a carrier for a
//!    voice the renderer cannot sing) is chosen the same way.
//! 1b. **Note lengths** (`len=`): a pad at the default two steps is a stab where the stem holds a chord for the bar.
//! 2b. **Rhythm** (`fit_rhythm`, section 14): per bar type, the steps that start a note, the rests and the holds, read
//!    off the stem's onsets and sustain; last in a channel's fit, after its voices, lengths and velocities.
//! 2c. **The rhythm and the sound together** (`refit_part`, section 16): each part's best rhythm candidates are tried
//!    again with the voice, length (holds written out, so that `len=` decides) and velocity refitted for them, and a
//!    pair is kept only if the stem's judge rises; the pairs kept are then judged once on the mix, as a set.
//! 2. **Velocities.** The gains of that fit, against a velocity curve measured on the chosen voice, give each part a
//!    `vel=` where the residual asks for one and the part's level follows velocity.
//! 3. **Decks.** Each deck's level, EQ (`low`, `mid`, `high`) and one insert (a filter), fitted from the deck's
//!    measured responses to its stems' sum (or, from the mix alone, both decks to the mix), then verified by a render.
//!    A control the fit does not need (its absence costs less than `KEEP_DB`) is left out: nothing is invented.
//! 4. **Sections.** Where a section is louder or quieter than the song by more than `SECTION_DB`, every section gets
//!    its deck's level; kept only if a render says so.
//!
//! Every stage is verified by a render of the parts concerned against its target and kept only if the captain's
//! scorer's mean `S` (`perceptual::judge`: log-mel spectral correlation, long-term spectrum, 3-band onset envelopes,
//! chroma) rises by `GAIN`, so that this crate and the scorer agree on what helps. Iteration 2's guard (the long-term
//! spectrum, then a level-blind spectral correlation plus onset F) passed a saturating insert the scorer punished and
//! refused voices it liked.

use std::collections::{BTreeMap, BTreeSet};

use crate::beatscript::BeatscriptCli;
use crate::model::{place, tempo_text, Vel};
use crate::onset;
use crate::perceptual::judge::{self, Judged};
use crate::recover::{par_map, Channel};
use crate::song::Song;
use crate::structure::REST;
use crate::timbre::{self, DeckModel, DeckResponse, DeckSetting, BANDS};
use crate::wav::Pcm;

/// A control is written only if leaving it out would cost at least this much (mean dB over the bands).
pub const KEEP_DB: f64 = 0.15;
/// A section's own level is written only when a section is this far (dB) from the song's level.
pub const SECTION_DB: f64 = 1.5;
/// Voices per part kept by the excerpt stage and rendered over the whole song.
pub const FINALISTS: usize = 3;
const EXCERPT_PATTERNS: usize = 4;
const EXCERPT_BARS: u32 = 4;

pub struct Ctx<'a> {
    pub cli: &'a BeatscriptCli,
    pub jobs: usize,
    pub verbose: bool,
    pub channels: &'a [Channel],
    /// The mix: the target when there are no stems.
    pub mix: &'a Pcm,
    /// The first downbeat in the input, in frames, and frames a bar.
    pub origin: f64,
    pub bf: f64,
    pub nbars: usize,
    /// Pattern id per bar per role (`song.roles` order); `REST` when silent.
    pub ids: &'a [Vec<u32>],
    /// Fit the tonal parts' rhythm to their stems (`rhythm`, section 14).
    pub rhythm: bool,
    /// With the rhythm, refit each part's voice, length and velocity (`refit_part`, section 16).
    pub joint: bool,
}

#[derive(Debug, Default, Clone)]
pub struct SoundReport {
    /// Human lines for the program's header and the log.
    pub lines: Vec<String>,
    /// Per channel: (name, LTAS distance before, after), level-aware, dB.
    pub channels: Vec<(String, f64, f64)>,
}

fn say(log: &mut Vec<String>, verbose: bool, s: String) {
    if verbose {
        eprintln!("{s}");
    }
    log.push(s);
}

/// The judge of every sound change: the captain's scorer's four terms (`perceptual::judge`: log-mel spectral
/// correlation, long-term spectrum agreement, 3-band onset-envelope correlation, chroma), averaged over the song's
/// sections, a render against its target (a stem, or the mix). A change is kept only if their mean `S` rises by `GAIN`.
/// Iteration 2's guard (this crate's level-blind spectral correlation plus onset F) disagreed with the scorer by about
/// 0.01: it passed `deck A: drive 0.3`, which cost the scorer's rhythm term 0.32 -> 0.18, and refused the other stem's
/// voices, which the scorer scored 0.35 -> 0.43 (docs/ROUNDTRIP.md sections 11 and 13).
struct Guard {
    fa: judge::JFeat,
    /// the song's sections, frames of `judge::HOP` from the first downbeat
    sections: Vec<(usize, usize)>,
}

/// How much `S` a change must add to be kept.
const GAIN: f64 = 0.002;

/// The guard's largest lag, frames of `judge::HOP` (4: 0.09 s). The recovery's render starts on the input's first
/// downbeat by construction, so a larger lag is never the right alignment, and the scorer's half-second search can lock
/// a line a beat off (at 120 BPM or faster a beat is half a second or less): a change that moved a part a beat late could pass as an improvement
/// (docs/ROUNDTRIP.md section 14).
pub const GUARD_LAG: usize = 4;

impl Guard {
    fn new(target: &Pcm, song: &Song, ctx: &Ctx) -> Guard {
        let fa = judge::JFeat::of(&onset::mono(&target.samples));
        let fr = |b: usize| judge::frame_of(b as f64 * ctx.bf);
        let mut sections: Vec<(usize, usize)> = song.seg.sections.iter().map(|(i, j, _)| (fr(*i), fr(*j))).collect();
        if sections.is_empty() {
            sections.push((0, fr(ctx.nbars)));
        }
        Guard { fa, sections }
    }
    fn score(&self, ctx: &Ctx, render: &Pcm) -> Judged {
        self.score_feat(ctx, &judge::JFeat::of(&onset::mono(&render.samples)))
    }
    fn score_feat(&self, ctx: &Ctx, fb: &judge::JFeat) -> Judged {
        judge::judge(&self.fa, fb, judge::frame_of(ctx.origin), 0, &self.sections, GUARD_LAG)
    }
    /// The same terms over some bars only (runs of bars [i, j)): how a change does where one pattern plays.
    fn score_bars(&self, ctx: &Ctx, fb: &judge::JFeat, runs: &[(usize, usize)]) -> Judged {
        let fr = |b: usize| judge::frame_of(b as f64 * ctx.bf);
        let secs: Vec<(usize, usize)> = runs.iter().map(|(i, j)| (fr(*i), fr(*j))).collect();
        judge::judge(&self.fa, fb, judge::frame_of(ctx.origin), 0, &secs, GUARD_LAG)
    }
}

fn keeps(before: &Judged, after: &Judged) -> bool {
    after.s() >= before.s() + GAIN
}

impl<'a> Ctx<'a> {
    fn input_range(&self, b: usize) -> (usize, usize) {
        let a = (self.origin + b as f64 * self.bf).round() as usize;
        (a, (self.origin + (b + 1) as f64 * self.bf).round() as usize)
    }
    fn render_range(&self, b: usize) -> (usize, usize) {
        ((b as f64 * self.bf).round() as usize, ((b + 1) as f64 * self.bf).round() as usize)
    }
    fn plays(&self, b: usize, ri: usize) -> bool {
        self.ids[b][ri] != REST
    }
}

/// A short program of some parts, each playing its commonest bars in turn (`EXCERPT_BARS` bars): what a voice, a kit
/// or a control sounds like on this song's own notes. `parts`: (role, patterns, params).
fn excerpt(bpm: f64, parts: &[(String, Vec<String>, String)], lines: &[String]) -> String {
    let mut lets = String::new();
    let mut decks: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for (i, (role, pats, params)) in parts.iter().enumerate() {
        let (deck, written) = place(role);
        let terms: Vec<String> = pats
            .iter()
            .enumerate()
            .map(|(j, p)| {
                if p.starts_with("chord(") {
                    p.clone()
                } else {
                    let n = format!("e{i}_{j}");
                    lets += &format!("let {n} = {p}\n");
                    n
                }
            })
            .collect();
        let pat = if terms.len() == 1 { terms[0].clone() } else { format!("<{}>", terms.join(" ")) };
        decks.entry(deck).or_default().push(format!("{written} {pat}{params}"));
    }
    let mut t = format!("#! beatscript 2\ntempo {}\n{lets}", tempo_text(bpm));
    for (d, ps) in decks {
        t += &format!("deck {d}: {}\n", ps.join(" | "));
    }
    for l in lines {
        t += l;
        t += "\n";
    }
    t + &format!("end at bar {EXCERPT_BARS}\n")
}

fn whole(p: &Pcm) -> Vec<(usize, usize)> {
    vec![(0, p.frames())]
}

/// The voice's params as a part writes them.
fn params(inst: Option<&str>, vel: Option<Vel>) -> String {
    let mut s = String::new();
    if let Some(i) = inst {
        s += &format!(" inst={i}");
    }
    if let Some(v) = vel {
        s += &v.param();
    }
    s
}

fn is_drum(role: &str) -> bool {
    crate::model::DRUMS.contains(&role)
}

/// Fit voices, kits, velocities and deck controls into `song`. Only for audio that is not a render.
pub fn fit(song: &mut Song, ctx: &Ctx, log: &mut Vec<String>) -> Result<SoundReport, String> {
    let v = ctx.verbose;
    let mut rep = SoundReport::default();
    let (voices, kits) = ctx.cli.instruments()?;
    // a name that starts with a digit cannot be written (`inst=808-bass` reads as a sum)
    let voices: Vec<String> = voices.into_iter().filter(|n| n.chars().next().map_or(false, |c| c.is_ascii_alphabetic())).collect();
    say(log, v, format!("sound: {} voices, {} kits", voices.len(), kits.len()));
    let all_roles = song.roles.clone();
    let ri_of = |r: &str| all_roles.iter().position(|x| x == r);

    // the commonest patterns of each role
    let top_patterns = |song: &Song, ri: usize| -> Vec<String> {
        let mut count: BTreeMap<u32, usize> = BTreeMap::new();
        for row in ctx.ids {
            if row[ri] != REST {
                *count.entry(row[ri]).or_default() += 1;
            }
        }
        let mut c: Vec<(u32, usize)> = count.into_iter().collect();
        c.sort_by_key(|x| std::cmp::Reverse(x.1));
        c.into_iter().take(EXCERPT_PATTERNS).map(|(id, _)| song.patterns[ri][id as usize].text.clone()).collect()
    };

    // the joint step's pairs, with what the rhythm stage alone would have left (for the mix judge at the end)
    let mut kept: Vec<JointKept> = Vec::new();
    // 1 + 2. Per channel: voices, then velocities.
    for ch in ctx.channels {
        let roles: Vec<String> = ch.roles.iter().filter(|r| ri_of(r).map_or(false, |ri| (0..ctx.nbars).any(|b| ctx.plays(b, ri)))).cloned().collect();
        if roles.is_empty() {
            continue;
        }
        let guard = Guard::new(&ch.pcm, song, ctx);
        // 0. The notes: chords, lines read off the stem, a lead left out (each kept only if the guard says so).
        fit_notes(song, ctx, ch, &roles, &guard, &mut rep, log)?;
        let ch_roles = roles.clone();
        let roles: Vec<String> = roles.into_iter().filter(|r| !song.mute.contains(r)).collect();
        if roles.is_empty() {
            continue;
        }
        let ris: Vec<usize> = roles.iter().map(|r| ri_of(r).unwrap()).collect();
        let active: Vec<usize> = (0..ctx.nbars).filter(|b| ris.iter().any(|ri| ctx.plays(*b, *ri))).collect();
        let tgt = timbre::to_db(&timbre::ltas(&ch.pcm, &active.iter().map(|b| ctx.input_range(*b)).collect::<Vec<_>>()));
        let occ: Vec<f64> = ris.iter().map(|ri| active.iter().filter(|b| ctx.plays(**b, *ri)).count() as f64 / active.len().max(1) as f64).collect();
        let pats: Vec<Vec<String>> = ris.iter().map(|ri| top_patterns(song, *ri)).collect();

        // candidates per role: None is the part as it is (its current voice, or the default kit)
        let cands: Vec<Vec<Option<String>>> = roles
            .iter()
            .map(|r| {
                let mut c: Vec<Option<String>> = vec![song.inst.get(r).cloned()];
                let pool = if is_drum(r) { &kits } else { &voices };
                c.extend(pool.iter().filter(|x| Some(*x) != song.inst.get(r)).map(|x| Some(x.clone())));
                c
            })
            .collect();
        let items: Vec<(usize, usize, String)> = roles
            .iter()
            .enumerate()
            .flat_map(|(k, r)| {
                let vel = song.vel.get(r).copied();
                cands[k].iter().enumerate().map(move |(x, c)| (k, x, (r.clone(), c.clone(), vel))).collect::<Vec<_>>()
            })
            .map(|(k, x, (r, c, vel))| (k, x, excerpt(song.bpm, &[(r.clone(), pats[k].clone(), params(c.as_deref(), vel))], &[])))
            .collect();
        let n_items = items.len();
        let rendered = par_map(items, ctx.jobs, |(k, x, text)| (k, x, ctx.cli.render(&text).map(|p| timbre::ltas(&p, &whole(&p)))));
        let mut ex: Vec<Vec<Option<Vec<f64>>>> = cands.iter().map(|c| vec![None; c.len()]).collect();
        for (k, x, l) in rendered {
            if let Ok(l) = l {
                if l.iter().any(|y| *y > 0.0) {
                    ex[k][x] = Some(l.iter().map(|y| y * occ[k]).collect());
                }
            }
        }
        say(log, v, format!("sound [{}]: {} excerpt renders for {} parts", ch.name, n_items, roles.len()));
        let score = |assign: &[usize], ex: &Vec<Vec<Option<Vec<f64>>>>| -> Option<f64> {
            let parts: Option<Vec<Vec<f64>>> = assign.iter().enumerate().map(|(k, x)| ex[k][*x].clone()).collect();
            Some(timbre::fit_gains(&tgt, &parts?, -60.0, 30.0).1)
        };
        let mut assign = vec![0usize; roles.len()];
        let before = score(&assign, &ex).unwrap_or(f64::NAN);
        let mut finalists: Vec<Vec<usize>> = vec![vec![0]; roles.len()];
        let mut order: Vec<usize> = (0..roles.len()).collect();
        order.sort_by(|a, b| occ[*b].partial_cmp(&occ[*a]).unwrap());
        for _pass in 0..2 {
            for &k in &order {
                let mut ranked: Vec<(f64, usize)> = Vec::new();
                for x in 0..cands[k].len() {
                    let mut a = assign.clone();
                    a[k] = x;
                    if let Some(s) = score(&a, &ex) {
                        ranked.push((s, x));
                    }
                }
                ranked.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
                // candidates that sound alike (a kit that is the default under another name) count once
                let mut fin: Vec<usize> = Vec::new();
                for (_, x) in &ranked {
                    let l = ex[k][*x].as_ref().unwrap();
                    if fin.iter().any(|y| timbre::level_dist(&timbre::to_db(ex[k][*y].as_ref().unwrap()), &timbre::to_db(l)) < 0.05) {
                        continue;
                    }
                    fin.push(*x);
                    if fin.len() >= FINALISTS {
                        break;
                    }
                }
                if !fin.contains(&0) && ex[k][0].is_some() {
                    fin.push(0);
                }
                if let Some((_, x)) = ranked.first() {
                    assign[k] = *x;
                }
                finalists[k] = fin;
            }
        }
        let after_ex = score(&assign, &ex).unwrap_or(f64::NAN);
        say(
            log,
            v,
            format!(
                "sound [{}]: excerpt fit {before:.2} dB -> {after_ex:.2} dB; finalists {}",
                ch.name,
                roles.iter().enumerate().map(|(k, r)| format!("{r}: {}", finalists[k].iter().map(|x| cands[k][*x].clone().unwrap_or_else(|| "(default)".into())).collect::<Vec<_>>().join(", "))).collect::<Vec<_>>().join("; ")
            )
        );

        // The finalists over the whole song: each part alone, every section judged level-blind with the gains that
        // fit the whole channel.
        let sections: Vec<Vec<usize>> = song.seg.sections.iter().map(|(i, j, _)| (*i..*j).filter(|b| active.contains(b)).collect()).filter(|s: &Vec<usize>| !s.is_empty()).collect();
        let sec_tgt: Vec<Vec<f64>> = sections.iter().map(|bs| timbre::to_db(&timbre::ltas(&ch.pcm, &bs.iter().map(|b| ctx.input_range(*b)).collect::<Vec<_>>()))).collect();
        let jobs: Vec<(usize, usize)> = (0..roles.len()).flat_map(|k| finalists[k].iter().map(move |x| (k, *x))).collect();
        let full = par_map(jobs, ctx.jobs, |(k, x)| {
            let mut s = song.only(&[roles[k].clone()]);
            match &cands[k][x] {
                Some(i) => {
                    s.inst.insert(roles[k].clone(), i.clone());
                }
                None => {
                    s.inst.remove(&roles[k]);
                }
            }
            let text = crate::song::emit(&s);
            let r = ctx.cli.render(&text).map(|p| sections.iter().map(|bs| timbre::ltas(&p, &bs.iter().map(|b| ctx.render_range(*b)).collect::<Vec<_>>())).collect::<Vec<_>>());
            (k, x, r)
        });
        let mut per: BTreeMap<(usize, usize), Vec<Vec<f64>>> = BTreeMap::new();
        for (k, x, r) in full {
            per.insert((k, x), r?);
        }
        // the whole channel, a sum over sections weighted by their bars
        let wsum = |secs: &Vec<Vec<f64>>| -> Vec<f64> {
            let mut s = vec![0f64; BANDS];
            for (sec, bs) in secs.iter().zip(&sections) {
                for (a, b) in s.iter_mut().zip(sec) {
                    *a += b * bs.len() as f64;
                }
            }
            s
        };
        let tgt_all = {
            let mut s = vec![0f64; BANDS];
            for (t, bs) in sec_tgt.iter().zip(&sections) {
                for (a, b) in s.iter_mut().zip(t) {
                    *a += 10f64.powf(b / 10.0) * bs.len() as f64;
                }
            }
            timbre::to_db(&s)
        };
        let judge = |a: &[usize]| -> (f64, Vec<f64>) {
            let parts: Vec<Vec<f64>> = a.iter().enumerate().map(|(k, x)| wsum(&per[&(k, *x)])).collect();
            let (g, _) = timbre::fit_gains(&tgt_all, &parts, -60.0, 30.0);
            let total: usize = sections.iter().map(|s| s.len()).sum();
            let mut d = 0.0;
            for (si, bs) in sections.iter().enumerate() {
                let sp: Vec<Vec<f64>> = a.iter().enumerate().map(|(k, x)| per[&(k, *x)][si].clone()).collect();
                d += timbre::shape_dist(&sec_tgt[si], &timbre::mix_db(&sp, &g)) * bs.len() as f64;
            }
            (d / total.max(1) as f64, g)
        };
        let mut choice: Vec<usize> = vec![0; roles.len()];
        let (d0, _) = judge(&choice);
        for _pass in 0..2 {
            for &k in &order {
                let mut best = (judge(&choice).0, choice[k]);
                for &x in &finalists[k] {
                    let mut c = choice.clone();
                    c[k] = x;
                    let d = judge(&c).0;
                    if d < best.0 - 1e-9 {
                        best = (d, x);
                    }
                }
                choice[k] = best.1;
            }
        }
        let (d1, _) = judge(&choice);
        say(log, v, format!("sound [{}]: whole song, per section, level-blind: {d0:.2} dB -> {d1:.2} dB ({})", ch.name, roles.iter().enumerate().map(|(k, r)| format!("{r} {}", cands[k][choice[k]].clone().unwrap_or_else(|| "(default)".into()))).collect::<Vec<_>>().join(", ")));
        // The channel as it will be heard, judged by the scorer's terms (`Guard`): the long-term spectrum's choice
        // first, then each part in turn over its finalists, a render of the channel for each, the best `S` kept.
        let real = |s: &Song| -> Result<(f64, Judged), String> {
            let pcm = ctx.cli.render(&crate::song::emit(&s.only(&roles)))?;
            let total: usize = sections.iter().map(|s| s.len()).sum();
            let mut d = 0.0;
            for (si, bs) in sections.iter().enumerate() {
                let l = timbre::to_db(&timbre::ltas(&pcm, &bs.iter().map(|b| ctx.render_range(*b)).collect::<Vec<_>>()));
                d += timbre::shape_dist(&sec_tgt[si], &l) * bs.len() as f64;
            }
            Ok((d / total.max(1) as f64, guard.score(ctx, &pcm)))
        };
        let with = |a: &[usize]| -> Song {
            let mut cand = song.clone_song();
            for (k, r) in roles.iter().enumerate() {
                match &cands[k][a[k]] {
                    Some(i) => {
                        cand.inst.insert(r.clone(), i.clone());
                    }
                    None => {
                        cand.inst.remove(r);
                    }
                }
            }
            cand
        };
        let (mut cur_d, mut cur_s) = real(song)?;
        let mut cur = vec![0usize; roles.len()];
        say(log, v, format!("sound [{}]: as recovered: {}", ch.name, cur_s.text()));
        if choice.iter().any(|x| *x != 0) {
            let (d, sc) = real(&with(&choice))?;
            let ok = keeps(&cur_s, &sc);
            say(log, v, format!("sound [{}]: the long-term spectrum's voices rendered: {cur_d:.2} -> {d:.2} dB, {} -> {}{}", ch.name, cur_s.text(), sc.text(), if ok { "" } else { ": no" }));
            if ok {
                (cur, cur_d, cur_s) = (choice.clone(), d, sc);
            }
        }
        for &k in &order {
            let trial: Vec<usize> = finalists[k].iter().copied().filter(|x| *x != cur[k]).collect();
            if trial.is_empty() {
                continue;
            }
            let res = par_map(trial, ctx.jobs, |x| {
                let mut a = cur.clone();
                a[k] = x;
                (x, real(&with(&a)))
            });
            let mut best: Option<(usize, f64, Judged)> = None;
            for (x, r) in res {
                let (d, sc) = r?;
                say(log, v, format!("sound [{}]: {} inst={}: {}", ch.name, roles[k], cands[k][x].clone().unwrap_or_else(|| "(default)".into()), sc.text()));
                if keeps(&cur_s, &sc) && best.as_ref().map_or(true, |b| sc.s() > b.2.s()) {
                    best = Some((x, d, sc));
                }
            }
            if let Some((x, d, sc)) = best {
                cur[k] = x;
                cur_d = d;
                cur_s = sc;
            }
        }
        if cur.iter().any(|x| *x != 0) {
            for (k, r) in roles.iter().enumerate() {
                if cur[k] != 0 {
                    let was = song.inst.get(r).cloned().unwrap_or_else(|| "(default)".into());
                    rep.lines.push(format!("{} {r}: inst={} (was {was})", ch.name, cands[k][cur[k]].clone().unwrap_or_else(|| "(default)".into())));
                }
            }
            song.inst = with(&cur).inst;
            say(log, v, format!("sound [{}]: voices kept: {}", ch.name, cur_s.text()));
        }
        // the gains of the long-term spectrum's fit, for the voices now chosen
        let (_, gains) = judge(&cur);
        // note lengths, on the voices now chosen
        if fit_len(song, ctx, ch, &roles, &guard, &mut rep, log)? {
            (cur_d, cur_s) = real(song)?;
        }

        // 2. Velocities from the gains: the loudest part (against how far its velocity can lift it) stays at the
        // default, the others come down by velocity where their level follows it.
        let curves: Vec<Vec<(u8, f64)>> = par_map((0..roles.len()).collect(), ctx.jobs, |k| {
            let inst = song.inst.get(&roles[k]).cloned();
            let base = ctx.cli.render(&excerpt(song.bpm, &[(roles[k].clone(), pats[k].clone(), params(inst.as_deref(), None))], &[]));
            let Ok(base) = base else { return Vec::new() };
            let b0 = timbre::total_db(&timbre::ltas(&base, &whole(&base)));
            let mut c = Vec::new();
            for vel in [12u8, 24, 40, 64, 90, 110, 127] {
                if let Ok(p) = ctx.cli.render(&excerpt(song.bpm, &[(roles[k].clone(), pats[k].clone(), params(inst.as_deref(), Some(Vel::Fixed(vel))))], &[])) {
                    c.push((vel, timbre::total_db(&timbre::ltas(&p, &whole(&p))) - b0));
                }
            }
            c
        });
        let head: Vec<f64> = curves.iter().map(|c| c.iter().map(|x| x.1).fold(0.0, f64::max)).collect();
        let offset = gains.iter().zip(&head).map(|(g, h)| g - h).fold(f64::MIN, f64::max);
        let mut props: Vec<(String, u8, f64)> = Vec::new();
        for (k, r) in roles.iter().enumerate() {
            let want = gains[k] - offset;
            let curve_txt = curves[k].iter().map(|(v, d)| format!("{v}:{d:.1}")).collect::<Vec<_>>().join(" ");
            match timbre::vel_for(&curves[k], want, 1.5) {
                Some(vel) => {
                    say(log, v, format!("sound [{}]: {r} gain {want:+.1} dB -> vel={vel}? (curve {curve_txt})", ch.name));
                    props.push((r.clone(), vel, want));
                }
                None => say(log, v, format!("sound [{}]: {r} gain {want:+.1} dB: velocity left as it is (curve {curve_txt})", ch.name)),
            }
        }
        // verified by renders: all of them, else the one that helps most alone
        let mut trials: Vec<Vec<(String, u8, f64)>> = vec![props.clone()];
        if props.len() > 1 {
            trials.extend(props.iter().map(|p| vec![p.clone()]));
        }
        let trials: Vec<Vec<(String, u8, f64)>> = trials.into_iter().filter(|t| !t.is_empty()).collect();
        let res = par_map(trials, ctx.jobs, |t| {
            let mut cand = song.clone_song();
            for (r, vel, _) in &t {
                cand.vel.insert(r.clone(), Vel::Fixed(*vel));
            }
            (real(&cand), t)
        });
        let mut best: Option<(f64, Judged, Vec<(String, u8, f64)>)> = None;
        for (r, t) in res {
            let (d, sc) = r?;
            let ok = keeps(&cur_s, &sc);
            say(log, v, format!("sound [{}]: velocities {:?} rendered: {cur_d:.2} -> {d:.2} dB, {} -> {}{}", ch.name, t.iter().map(|x| format!("{} {}", x.0, x.1)).collect::<Vec<_>>(), cur_s.text(), sc.text(), if ok { "" } else { ": no" }));
            if ok && best.as_ref().map_or(true, |b| sc.s() > b.1.s()) {
                best = Some((d, sc, t));
            }
        }
        if let Some((_, _, t)) = best {
            for (r, vel, want) in t {
                song.vel.insert(r.clone(), Vel::Fixed(vel));
                rep.lines.push(format!("{} {r}: vel={vel} (fitted gain {want:+.1} dB against the loudest part)", ch.name));
            }
        }
        // 2b. The tonal parts' rhythm: which steps start a note, where it rests, how long it holds, per bar type
        // (section 14). Last, on the voices, lengths and velocities now chosen: run first, it moved the later stages
        // to another optimum (on the private track a retriggered harmony kept the length and velocity fits from raising
        // its long-term spectrum, and the mix's `tim` fell).
        if ctx.rhythm {
            let t0 = std::time::Instant::now();
            // what the joint step may try per part: the voice stage's finalists (pruned on the notes as they were
            // before the rhythm: pruned on a rhythm's short notes, the brightest voices fall out) and the level a
            // velocity gives on the voice chosen
            let mut joint = Joint::default();
            for (k, r) in roles.iter().enumerate() {
                let mut vs: Vec<String> = finalists[k].iter().filter_map(|x| cands[k][*x].clone()).collect();
                vs.extend(song.inst.get(r).cloned());
                joint.voices.insert(r.clone(), vs);
                joint.curves.insert(r.clone(), curves[k].clone());
            }
            kept.extend(fit_rhythm(song, ctx, ch, &ch_roles, &guard, &joint, &mut rep, log)?);
            say(log, v, format!("sound [{}]: rhythm stage {:.0} s", ch.name, t0.elapsed().as_secs_f64()));
        }
    }

    // 2d. The pairs the joint step kept, judged once on the mix as a set (else a channel's pairs, or one pair, alone),
    // against the rhythm stage's own choices: a stem's gain must not cost the whole.
    if !kept.is_empty() {
        judge_joint_on_mix(song, ctx, &kept, &mut rep, log);
    }
    // 3. Decks: level, EQ, one insert.
    fit_decks(song, ctx, &mut rep, log)?;
    // 4. Section levels.
    fit_sections(song, ctx, &mut rep, log)?;
    Ok(rep)
}

/// A candidate change to a channel's parts, rendered and judged: `None` when it does not render (a text the
/// language refuses is a refusal, not an error of the recovery).
fn judge_song(ctx: &Ctx, guard: &Guard, s: &Song, roles: &[String]) -> Option<Judged> {
    let pcm = ctx.cli.render(&crate::song::emit(&s.only(roles))).ok()?;
    Some(guard.score(ctx, &pcm))
}

/// Of several candidate songs (with a label each), the one the guard scores best, if it beats `cur` by `GAIN`.
fn pick_best<'s>(ctx: &Ctx, guard: &Guard, roles: &[String], cur: &Judged, cands: Vec<(String, Song<'s>)>, name: &str, log: &mut Vec<String>) -> Option<(String, Song<'s>, Judged)> {
    let v = ctx.verbose;
    let scored = par_map(cands, ctx.jobs, |(label, c)| {
        let j = judge_song(ctx, guard, &c, roles);
        (label, c, j)
    });
    let mut best: Option<(String, Song, Judged)> = None;
    for (label, c, j) in scored {
        match j {
            Some(j) => {
                say(log, v, format!("sound [{name}]: {label}: {} -> {}{}", cur.text(), j.text(), if keeps(cur, &j) { "" } else { ": no" }));
                if keeps(cur, &j) && best.as_ref().map_or(true, |b| j.s() > b.2.s()) {
                    best = Some((label, c, j));
                }
            }
            None => say(log, v, format!("sound [{name}]: {label}: does not render")),
        }
    }
    best
}

/// The bars where a role plays each of its patterns, as input sample ranges (at most `cap` bars each).
fn bars_by_pattern(ctx: &Ctx, ri: usize, cap: usize) -> BTreeMap<u32, Vec<(usize, usize)>> {
    let mut m: BTreeMap<u32, Vec<(usize, usize)>> = BTreeMap::new();
    for b in 0..ctx.nbars {
        let id = ctx.ids[b][ri];
        if id != REST {
            let e = m.entry(id).or_default();
            if e.len() < cap {
                e.push(ctx.input_range(b));
            }
        }
    }
    m
}

/// The notes of a channel's parts, proposed from the stem directly and kept where the guard says so
/// (docs/ROUNDTRIP.md section 13):
///
/// - `harmony`: each pattern's chord from the stem's chroma over that pattern's bars (triads and sevenths, `rank_chords`),
///   in the part's octave and an octave up;
/// - `vox` and `bass`: each pattern's line read step by step (`read_line`: a harmonic-sum pitch, the commonest over the
///   pattern's bars), every voiced step or only where a note starts;
/// - `lead`: left out altogether, since the pursuit's lead on a dense stem can be noise that costs more than it explains.
fn fit_notes(song: &mut Song, ctx: &Ctx, ch: &Channel, roles: &[String], guard: &Guard, rep: &mut SoundReport, log: &mut Vec<String>) -> Result<(), String> {
    let v = ctx.verbose;
    let ri_of = |r: &str| song.roles.iter().position(|x| x == r);
    let Some(mut cur) = judge_song(ctx, guard, song, roles) else { return Ok(()) };
    say(log, v, format!("sound [{}]: notes as recovered: {}", ch.name, cur.text()));
    for role in roles {
        let Some(ri) = ri_of(role) else { continue };
        let by = bars_by_pattern(ctx, ri, 8);
        let mut cands: Vec<(String, Song)> = Vec::new();
        match role.as_str() {
            "harmony" => {
                let mut est: BTreeMap<u32, String> = BTreeMap::new();
                for (id, ranges) in &by {
                    let r = timbre::rank_chords(&timbre::chroma(&ch.pcm, ranges));
                    if let Some((c, _)) = r.first() {
                        est.insert(*id, c.clone());
                    }
                }
                let summary = est.iter().map(|(id, c)| format!("{} -> {c}", song.patterns[ri][*id as usize].text)).collect::<Vec<_>>().join(", ");
                for oct in [None, Some(4)] {
                    let mut c = song.clone_song();
                    for (id, chord) in &est {
                        c.patterns[ri][*id as usize].text = match oct {
                            None => format!("chord({chord})"),
                            Some(o) => format!("chord({chord}, {o})"),
                        };
                    }
                    cands.push((format!("harmony from the chroma ({summary}){}", oct.map_or(String::new(), |o| format!(", octave {o}"))), c));
                }
            }
            "vox" | "bass" => {
                let (lo, hi) = if role == "vox" { (48, 84) } else { (28, 55) };
                let lines: BTreeMap<u32, [Option<u8>; 16]> = by.iter().map(|(id, r)| (*id, timbre::read_line(&ch.pcm, r, lo, hi))).collect();
                for (label, onsets) in [("every voiced step", false), ("note starts", true)] {
                    let mut c = song.clone_song();
                    for (id, line) in &lines {
                        let l = if onsets { timbre::onsets_only(line) } else { *line };
                        c.patterns[ri][*id as usize].text = crate::model::mono_text(&l);
                    }
                    cands.push((format!("{role} read from the stem, {label} ({} patterns)", lines.len()), c));
                }
            }
            "lead" => {
                let mut c = song.clone_song();
                c.mute.insert(role.clone());
                cands.push(("lead left out".into(), c));
            }
            _ => {}
        }
        if cands.is_empty() {
            continue;
        }
        if let Some((label, c, j)) = pick_best(ctx, guard, roles, &cur, cands, &ch.name, log) {
            rep.lines.push(format!("{} {role}: {label} ({} -> {})", ch.name, cur.text(), j.text()));
            song.patterns = c.patterns;
            song.mute = c.mute;
            cur = j;
        }
    }
    Ok(())
}

/// The pitch range a role's line is read in.
fn line_range(role: &str) -> (u8, u8) {
    match role {
        "bass" => (28, 55),
        "vox" => (48, 84),
        _ => (48, 88),
    }
}

/// Every bar where a role plays each of its patterns.
fn bars_of_patterns(ctx: &Ctx, ri: usize) -> BTreeMap<u32, Vec<usize>> {
    let mut m: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
    for b in 0..ctx.nbars {
        if ctx.ids[b][ri] != REST {
            m.entry(ctx.ids[b][ri]).or_default().push(b);
        }
    }
    m
}

/// Sorted bars as runs of consecutive bars, [i, j).
fn runs(bars: &[usize]) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for &b in bars {
        match out.last_mut() {
            Some(r) if r.1 == b => r.1 = b + 1,
            _ => out.push((b, b + 1)),
        }
    }
    out
}

/// The median of values weighted by counts.
fn weighted_median(mut v: Vec<(u8, usize)>) -> Option<u8> {
    v.sort();
    let total: usize = v.iter().map(|x| x.1).sum();
    let mut acc = 0;
    for (x, n) in v {
        acc += n;
        if acc * 2 >= total {
            return Some(x);
        }
    }
    None
}

/// A pattern change must add this much `S` on the bars where the pattern plays to be chosen for it.
const LOCAL_GAIN: f64 = 0.005;

/// A role's patterns' bars, read lines and plans at each threshold (`fit_rhythm`).
struct RoleRhythm {
    ri: usize,
    by: BTreeMap<u32, Vec<usize>>,
    read: BTreeMap<u32, [Option<u8>; 16]>,
    fallback: u8,
    /// per threshold, per pattern
    plans: Vec<BTreeMap<u32, crate::rhythm::Plan>>,
    /// Write no holds and leave `len=` alone: a lead on a stem it shares with a pad hears the pad's sustain as its own.
    no_holds: bool,
}

/// A song with some of a role's patterns written to plans, and the part's `len=` the median hold of the notes that stop
/// before the next (weighted by the bars each pattern plays). With `holds` false every note is written short, `^`
/// left off: a note held to the next onset ignores `len=`, so a part written all in holds cannot be given a length (the
/// joint step's length fit, section 16).
fn write_plans<'s>(base: &Song<'s>, role: &str, rr: &RoleRhythm, choice: &BTreeMap<u32, crate::rhythm::Plan>, holds: bool) -> Song<'s> {
    let mut c = base.clone_song();
    let mut lens: Vec<(u8, usize)> = Vec::new();
    for (id, p) in choice {
        let mut p = p.clone();
        if !holds {
            p.legato = [false; 16];
        }
        let old = &base.patterns[rr.ri][*id as usize].text;
        let text = if role == "harmony" {
            crate::rhythm::single_chord(old).map(|t| crate::rhythm::chord_text(&p, t))
        } else {
            Some(crate::rhythm::mono_text(&p, &rr.read[id], crate::rhythm::parse_line(old).as_ref(), rr.fallback))
        };
        if let Some(t) = text {
            c.patterns[rr.ri][*id as usize].text = t;
            if let Some(l) = p.short_len() {
                lens.push((l, rr.by[id].len()));
            }
        }
    }
    if let (Some(inst), Some(l), false) = (base.inst.get(role), weighted_median(lens), rr.no_holds) {
        c.inst.insert(role.to_string(), with_param(inst, "len", &l.to_string()));
    }
    c
}

/// What the joint step (section 16) may try for each part of a channel, from the stages before the rhythm.
#[derive(Default)]
struct Joint {
    /// Per role: the voice stage's finalists and the voice chosen (as `Song::inst` writes them; the default voice,
    /// which cannot carry a `len=`, is left out).
    voices: BTreeMap<String, Vec<String>>,
    /// Per role: level (dB, against the default velocity) by velocity, measured on the voice chosen.
    curves: BTreeMap<String, Vec<(u8, f64)>>,
}

/// What a rhythm decision changes in a song: one role's patterns, voice, velocity and whether it plays.
#[derive(Clone)]
struct RoleState {
    patterns: Vec<crate::song::Pattern>,
    inst: Option<String>,
    vel: Option<Vel>,
    muted: bool,
}

impl RoleState {
    fn of(s: &Song, role: &str, ri: usize) -> RoleState {
        RoleState { patterns: s.patterns[ri].clone(), inst: s.inst.get(role).cloned(), vel: s.vel.get(role).copied(), muted: s.mute.contains(role) }
    }
    fn apply(&self, s: &mut Song, role: &str, ri: usize) {
        s.patterns[ri] = self.patterns.clone();
        match &self.inst {
            Some(i) => s.inst.insert(role.to_string(), i.clone()),
            None => s.inst.remove(role),
        };
        match self.vel {
            Some(v) => s.vel.insert(role.to_string(), v),
            None => s.vel.remove(role),
        };
        if self.muted {
            s.mute.insert(role.to_string());
        } else {
            s.mute.remove(role);
        }
    }
}

/// A pair the joint step kept for a role, and the role as the rhythm stage alone would have left it.
struct JointKept {
    channel: String,
    role: String,
    ri: usize,
    alt: RoleState,
}

/// Rhythm candidates of a part refitted with the sound (`refit_part`), the best by raw `S` first.
const JOINT_CANDS: usize = 2;
/// A rhythm candidate is refitted only if its raw `S` is within this of the part as it is: a rhythm that loses more
/// than a voice, a length and a velocity ever won back here is not worth ten renders.
const JOINT_SLACK: f64 = 0.03;

/// The note lengths a role's length fit tries (`fit_len`, and the joint step's with holds written out).
fn role_lens(role: &str) -> &'static [u32] {
    match role {
        "harmony" => &[4, 8, 16],
        "lead" => &[1, 4],
        "vox" => &[1, 4, 8],
        "bass" => &[1, 4, 8, 16],
        _ => &[],
    }
}

/// A voice's name (the first word of `Song::inst`'s text) put in place of `inst`'s, its params kept.
fn swap_voice(inst: &str, voice: &str) -> String {
    let name = voice.split_whitespace().next().unwrap_or(voice);
    std::iter::once(name).chain(inst.split_whitespace().skip(1)).collect::<Vec<_>>().join(" ")
}

/// A velocity curve's level at `vel` (dB, linear between its points; flat past its ends).
fn curve_db(curve: &[(u8, f64)], vel: u8) -> Option<f64> {
    let (first, last) = (curve.first()?, curve.last()?);
    if vel <= first.0 {
        return Some(first.1);
    }
    if vel >= last.0 {
        return Some(last.1);
    }
    curve.windows(2).find(|w| vel >= w[0].0 && vel <= w[1].0).map(|w| {
        let t = if w[1].0 == w[0].0 { 0.0 } else { (vel - w[0].0) as f64 / (w[1].0 - w[0].0) as f64 };
        w[0].1 + t * (w[1].1 - w[0].1)
    })
}

/// Velocities that move a part's level by about -6, -3 and +3 dB from where `cur` puts it, on its velocity curve (each
/// within 1 dB of its aim; none where the curve cannot reach). A retriggered or held part carries more or less energy
/// than the part the velocity stage leveled: this is its level matched again.
fn vel_steps(curve: &[(u8, f64)], cur: Option<Vel>) -> Vec<u8> {
    let at = match cur {
        Some(Vel::Fixed(v)) => curve_db(curve, v),
        _ => Some(0.0),
    };
    let Some(at) = at else { return Vec::new() };
    let mut out: Vec<u8> = Vec::new();
    for d in [-6.0, -3.0, 3.0] {
        let want = at + d;
        let best = (1u8..=127).filter_map(|v| curve_db(curve, v).map(|x| ((x - want).abs(), v))).min_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        if let Some((e, v)) = best {
            if e < 1.0 && Some(Vel::Fixed(v)) != cur && !out.contains(&v) {
                out.push(v);
            }
        }
    }
    out
}

/// The tonal parts' rhythm from their stem (docs/ROUNDTRIP.md section 14; `rhythm`): per pattern (bar type), the steps
/// that start a note, the rests, and the holds (`^` to the next note, else the part's `len=`), at three onset
/// thresholds. Each threshold is rendered for all of the part's patterns at once; then each pattern takes the threshold
/// that does best on its own bars (by `LOCAL_GAIN`, else it stays as it was), and that mix is rendered too. The guard
/// keeps the best of them if `S` rises. On a stem with a harmony and a lead (the other stem) the two share its rhythm:
/// the harmony's own candidates come first (a chord retriggered at the onsets), then the lead's, and a lead the notes
/// stage left out (its pitches from the pursuit were noise) is tried again playing the stem's onsets, over the harmony
/// as it stands (a chord held through the bar): the pad holds, the riff retriggers. The lead's notes there are written
/// without holds: the stem's level is held by the pad, not by the lead. Only for a stem with no drum parts:
/// on a mix the drums' onsets are not the tonal parts'.
///
/// With `ctx.joint` (section 16) the best rhythm candidates are also refitted with the sound (`refit_part`: voice,
/// length, velocity) and the best of all that raises `S` is kept; a pair kept that way is returned with what the rhythm
/// alone would have left, for the mix judge at the end of the sound fit.
fn fit_rhythm(song: &mut Song, ctx: &Ctx, ch: &Channel, roles: &[String], guard: &Guard, joint: &Joint, rep: &mut SoundReport, log: &mut Vec<String>) -> Result<Vec<JointKept>, String> {
    let v = ctx.verbose;
    let mut kept: Vec<JointKept> = Vec::new();
    if roles.iter().any(|r| is_drum(r)) {
        return Ok(kept);
    }
    let env = crate::rhythm::step_env(&ch.pcm, ctx.origin, ctx.bf, ctx.nbars);
    let render = |s: &Song| -> Option<(Judged, judge::JFeat)> {
        let pcm = ctx.cli.render(&crate::song::emit(&s.only(roles))).ok()?;
        let f = judge::JFeat::of(&onset::mono(&pcm.samples));
        Some((guard.score_feat(ctx, &f), f))
    };
    let Some((mut cur, mut cur_f)) = render(song) else { return Ok(kept) };
    say(log, v, format!("sound [{}]: rhythm, as it is: {}", ch.name, cur.text()));
    // a lead the notes stage left out comes back here if its rhythm earns it (the pad holds, the riff retriggers)
    let tonal: Vec<String> = roles.iter().filter(|r| matches!(r.as_str(), "bass" | "vox" | "lead" | "harmony") && (!song.mute.contains(*r) || r.as_str() == "lead")).cloned().collect();

    let prepare = |song: &Song, role: &str| -> Option<RoleRhythm> {
        let ri = song.roles.iter().position(|x| x == role)?;
        let by = bars_of_patterns(ctx, ri);
        if by.is_empty() {
            return None;
        }
        let all: Vec<usize> = by.values().flatten().copied().collect();
        let loud = crate::rhythm::loud_onset(&env, &all);
        let (lo, hi) = line_range(role);
        let read: BTreeMap<u32, [Option<u8>; 16]> = if role == "harmony" {
            BTreeMap::new()
        } else {
            by.iter().map(|(id, bars)| (*id, timbre::read_line(&ch.pcm, &bars.iter().take(8).map(|b| ctx.input_range(*b)).collect::<Vec<_>>(), lo, hi))).collect()
        };
        // the commonest note the part already plays, for a note nothing else gives a pitch
        let mut count: BTreeMap<u8, usize> = BTreeMap::new();
        for p in &song.patterns[ri] {
            for n in crate::rhythm::parse_line(&p.text).into_iter().flatten().flatten() {
                *count.entry(n).or_default() += 1;
            }
        }
        let fallback = count.into_iter().max_by_key(|x| x.1).map(|x| x.0).unwrap_or((lo + hi) / 2);
        // a lead over a pad on one stem: the stem's level holds where the pad does, so its notes are written short
        // (the length fit after the voices sets their `len=`)
        let no_holds = role == "lead" && roles.iter().any(|r| r == "harmony" && !song.mute.contains(r));
        let plans = crate::rhythm::SHARES
            .iter()
            .map(|sh| {
                by.iter()
                    .map(|(id, bars)| {
                        let mut p = crate::rhythm::plan(&env, bars, *sh, loud);
                        if no_holds {
                            p.legato = [false; 16];
                        }
                        (*id, p)
                    })
                    .collect()
            })
            .collect();
        Some(RoleRhythm { ri, by, read, fallback, plans, no_holds })
    };
    for role in &tonal {
        let Some(rr) = prepare(song, role) else { continue };
        let back = song.mute.contains(role);
        let notes = |k: usize| -> f64 {
            let n: usize = rr.plans[k].iter().map(|(id, p)| p.notes() * rr.by[id].len()).sum();
            n as f64 / rr.by.values().map(|b| b.len()).sum::<usize>().max(1) as f64
        };
        // every candidate: its label and the plan per pattern it writes
        let mut plans: Vec<(String, BTreeMap<u32, crate::rhythm::Plan>)> = (0..crate::rhythm::SHARES.len())
            .map(|k| (format!("{role} rhythm from the stem{}, onsets at {} of the strongest ({:.1} notes a bar)", if back { " (back in)" } else { "" }, crate::rhythm::SHARES[k], notes(k)), rr.plans[k].clone()))
            .collect();
        let uniform = plans.len();
        let write = |choice: &BTreeMap<u32, crate::rhythm::Plan>, holds: bool| -> Song {
            let mut c = write_plans(song, role, &rr, choice, holds);
            c.mute.remove(role);
            c
        };
        let rendered = par_map(plans.clone(), ctx.jobs, |(_, choice)| render(&write(&choice, true)));
        // each pattern its best threshold, on its own bars
        let runs_of: BTreeMap<u32, Vec<(usize, usize)>> = rr.by.iter().map(|(id, b)| (*id, runs(b))).collect();
        let mut choice: BTreeMap<u32, crate::rhythm::Plan> = BTreeMap::new();
        let mut picked = vec![0usize; uniform];
        for (id, r) in &runs_of {
            let base = guard.score_bars(ctx, &cur_f, r).s();
            let mut best: Option<(f64, usize)> = None;
            for (k, res) in rendered.iter().enumerate().take(uniform) {
                if let Some((_, f)) = res {
                    let s = guard.score_bars(ctx, f, r).s();
                    if s > base + LOCAL_GAIN && best.map_or(true, |b| s > b.0) {
                        best = Some((s, k));
                    }
                }
            }
            if let Some((_, k)) = best {
                choice.insert(*id, rr.plans[k][id].clone());
                picked[k] += 1;
            }
        }
        say(log, v, format!("sound [{}]: {role} rhythm per pattern: {} of {} patterns take a threshold ({})", ch.name, choice.len(), rr.by.len(), crate::rhythm::SHARES.iter().zip(&picked).map(|(s, n)| format!("{s}: {n}")).collect::<Vec<_>>().join(", ")));
        let mut results: Vec<Option<(Judged, judge::JFeat)>> = rendered;
        // a part brought back plays only where a pattern earned it on its own bars: the others are written as plans too
        // (the bars where it was left out are not compared here), so the mixed candidate is for a part that plays
        if !back && (!choice.is_empty() && picked.iter().filter(|n| **n > 0).count() > 1 || (!choice.is_empty() && choice.len() < rr.by.len())) {
            results.push(render(&write(&choice, true)));
            plans.push((format!("{role} rhythm from the stem, each pattern its own threshold ({} of {} patterns)", choice.len(), rr.by.len()), choice.clone()));
        }
        // the rhythm alone (section 14): the best candidate the guard keeps
        let mut best: Option<(usize, Judged)> = None;
        for (i, ((label, _), r)) in plans.iter().zip(&results).enumerate() {
            match r {
                Some((j, _)) => {
                    say(log, v, format!("sound [{}]: {label}: {} -> {}{}", ch.name, cur.text(), j.text(), if keeps(&cur, j) { "" } else { ": no" }));
                    if keeps(&cur, j) && best.as_ref().map_or(true, |b| j.s() > b.1.s()) {
                        best = Some((i, j.clone()));
                    }
                }
                None => say(log, v, format!("sound [{}]: {label}: does not render", ch.name)),
            }
        }
        let alone: Option<(String, Song, Judged, judge::JFeat)> = best.map(|(i, j)| (plans[i].0.clone(), write(&plans[i].1, true), j, results[i].as_ref().unwrap().1.clone()));
        // the rhythm and the sound together (section 16): the best few candidates by raw `S`, each with the part's
        // voice, length and velocity refitted for it
        let mut together: Option<(String, Song, Judged, judge::JFeat)> = None;
        if ctx.joint {
            let mut order: Vec<(usize, f64)> = results.iter().enumerate().filter_map(|(i, r)| r.as_ref().map(|(j, _)| (i, j.s()))).filter(|(_, s)| *s >= cur.s() - JOINT_SLACK).collect();
            order.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
            // two thresholds can write the same notes: refit each writing once
            let mut seen: Vec<Vec<crate::song::Pattern>> = Vec::new();
            order.retain(|(i, _)| {
                let p = write(&plans[*i].1, true).patterns[rr.ri].clone();
                let new = !seen.contains(&p);
                seen.push(p);
                new
            });
            for (i, _) in order.into_iter().take(JOINT_CANDS) {
                let (j0, f0) = results[i].clone().unwrap();
                let (label, c, j, f) = refit_part(ctx, &ch.name, &render, &write, role, &plans[i], write(&plans[i].1, true), j0, f0, joint, log);
                let floor = alone.as_ref().map_or(cur.s(), |a| a.2.s());
                let ok = keeps(&cur, &j) && j.s() > floor && together.as_ref().map_or(true, |t| j.s() > t.2.s());
                say(log, v, format!("sound [{}]: {label}: {} -> {}{}", ch.name, cur.text(), j.text(), if ok { "" } else { ": no" }));
                if ok {
                    together = Some((label, c, j, f));
                }
            }
        }
        let ri = rr.ri;
        if let Some((label, c, j, f)) = together {
            // the role as the rhythm alone leaves it: the mix judge's alternative
            let alt = match &alone {
                Some((_, a, _, _)) => RoleState::of(a, role, ri),
                None => RoleState::of(song, role, ri),
            };
            kept.push(JointKept { channel: ch.name.clone(), role: role.clone(), ri, alt });
            rep.lines.push(format!("{} {label} ({} -> {})", ch.name, cur.text(), j.text()));
            RoleState::of(&c, role, ri).apply(song, role, ri);
            cur = j;
            cur_f = f;
        } else if let Some((label, c, j, f)) = alone {
            rep.lines.push(format!("{} {label} ({} -> {})", ch.name, cur.text(), j.text()));
            RoleState::of(&c, role, ri).apply(song, role, ri);
            cur = j;
            cur_f = f;
        }
    }
    Ok(kept)
}

/// The joint step for one rhythm candidate (docs/ROUNDTRIP.md section 16): from the candidate as the rhythm stage writes
/// it (`c`, judged `j`), in turn and each a few renders of the channel, the best `S` kept at every turn:
///
/// 1. the voice, over the voice stage's finalists (pruned on the notes before the rhythm);
/// 2. the length: every note written short (no `^`, which holds a note to the next onset whatever `len=` says) at each of
///    the role's lengths, against the holds as the plan writes them;
/// 3. the velocity, a few dB either way of where the part is (`vel_steps`): a retriggered or held part carries more or
///    less energy than the part the velocity stage leveled.
///
/// The order is the iteration's lesson: a stage fitted before the rhythm is not refitted after it, and on the private
/// test track's other stem a part written all in holds had a length fit that could not act (`len=` changes nothing on
/// held notes) and voices pruned on its short notes.
#[allow(clippy::too_many_arguments)]
fn refit_part<'s>(
    ctx: &Ctx,
    name: &str,
    render: &(dyn Fn(&Song) -> Option<(Judged, judge::JFeat)> + Sync),
    write: &(dyn Fn(&BTreeMap<u32, crate::rhythm::Plan>, bool) -> Song<'s> + Sync),
    role: &str,
    plan: &(String, BTreeMap<u32, crate::rhythm::Plan>),
    c: Song<'s>,
    j: Judged,
    f: judge::JFeat,
    joint: &Joint,
    log: &mut Vec<String>,
) -> (String, Song<'s>, Judged, judge::JFeat) {
    let v = ctx.verbose;
    let (label, choice) = plan;
    let mut best = (c, j, f);
    let mut steps: Vec<String> = Vec::new();
    // a part's sound as a song: the candidate's notes (with or without holds) and a voice and a velocity
    let with = |holds: bool, inst: Option<&String>, vel: Option<Vel>| -> Song<'s> {
        let mut s = write(choice, holds);
        match inst {
            Some(i) => s.inst.insert(role.to_string(), i.clone()),
            None => s.inst.remove(role),
        };
        match vel {
            Some(x) => s.vel.insert(role.to_string(), x),
            None => s.vel.remove(role),
        };
        s
    };
    let try_all = |opts: Vec<(String, Song<'s>)>, best: &mut (Song<'s>, Judged, judge::JFeat), steps: &mut Vec<String>, log: &mut Vec<String>| {
        let res = par_map(opts, ctx.jobs, |(l, s)| {
            let r = render(&s);
            (l, s, r)
        });
        let mut win: Option<(String, Song<'s>, Judged, judge::JFeat)> = None;
        for (l, s, r) in res {
            if let Some((jj, ff)) = r {
                say(log, v, format!("sound [{name}]: {role} joint, {l}: {}", jj.text()));
                if jj.s() > win.as_ref().map_or(best.1.s(), |w| w.2.s()) {
                    win = Some((l, s, jj, ff));
                }
            }
        }
        match win {
            Some((l, s, jj, ff)) => {
                steps.push(l);
                *best = (s, jj, ff);
                true
            }
            None => false,
        }
    };
    // the notes as the plan writes them (holds where it holds) until the length step writes them short
    let mut holds = true;
    // 1. the voice
    let cur_inst = best.0.inst.get(role).cloned();
    if let Some(ci) = &cur_inst {
        let here = ci.split_whitespace().next().unwrap_or("").to_string();
        let mut seen: BTreeSet<String> = BTreeSet::from([here]);
        let opts: Vec<(String, Song<'s>)> = joint
            .voices
            .get(role)
            .into_iter()
            .flatten()
            .filter_map(|vo| {
                let n = vo.split_whitespace().next()?.to_string();
                if !seen.insert(n.clone()) {
                    return None;
                }
                let inst = swap_voice(ci, &n);
                Some((format!("inst={n}"), with(true, Some(&inst), best.0.vel.get(role).copied())))
            })
            .collect();
        try_all(opts, &mut best, &mut steps, log);
    }
    // 2. the length, the notes written short
    if let Some(ci) = best.0.inst.get(role).cloned() {
        let vel = best.0.vel.get(role).copied();
        let opts: Vec<(String, Song<'s>)> = role_lens(role).iter().map(|l| (format!("no holds, len={l}"), with(false, Some(&with_param(&ci, "len", &l.to_string())), vel))).collect();
        if try_all(opts, &mut best, &mut steps, log) {
            holds = false;
        }
    }
    // 3. the velocity
    if let Some(curve) = joint.curves.get(role) {
        let inst = best.0.inst.get(role).cloned();
        let cur = best.0.vel.get(role).copied();
        let opts: Vec<(String, Song<'s>)> = vel_steps(curve, cur).into_iter().map(|x| (format!("vel={x}"), with(holds, inst.as_ref(), Some(Vel::Fixed(x))))).collect();
        try_all(opts, &mut best, &mut steps, log);
    }
    let l = if steps.is_empty() { format!("{label}, refit: nothing better") } else { format!("{label}, refit: {}", steps.join(", ")) };
    (l, best.0, best.1, best.2)
}

/// The joint step's pairs judged once on the mix (section 16): the song as it stands against the song with every
/// kept pair's role as the rhythm stage alone left it. The set, each channel's pairs alone (where pairs were kept on more
/// than one channel) and each pair alone (where there are several) are rendered once each, and the best that raises the
/// mix's `S` by `GAIN` is kept; if none does, every pair goes back. A render of the whole song per decision, not per
/// candidate: a stem's judge can pass a voice that trades the long-term spectrum for spectral correlation, which the
/// mix, where the parts' levels meet, does not forgive.
fn judge_joint_on_mix(song: &mut Song, ctx: &Ctx, kept: &[JointKept], rep: &mut SoundReport, log: &mut Vec<String>) {
    let v = ctx.verbose;
    let guard = Guard::new(ctx.mix, song, ctx);
    let mix_s = |s: &Song| -> Option<Judged> { ctx.cli.render(&crate::song::emit(s)).ok().map(|p| guard.score(ctx, &p)) };
    fn without<'s>(s: &Song<'s>, kept: &[JointKept], keep: &dyn Fn(&JointKept) -> bool) -> Song<'s> {
        let mut c = s.clone_song();
        for k in kept.iter().filter(|k| !keep(k)) {
            k.alt.apply(&mut c, &k.role, k.ri);
        }
        c
    }
    let base = without(song, kept, &|_| false);
    let mut cands: Vec<(String, Song)> = vec![("every pair".into(), song.clone_song())];
    let chans: BTreeSet<&str> = kept.iter().map(|k| k.channel.as_str()).collect();
    if chans.len() > 1 {
        for c in &chans {
            cands.push((format!("the pairs of {c} alone"), without(song, kept, &|k: &JointKept| k.channel == *c)));
        }
    }
    // each pair alone, where a channel has more than one (else its channel's set is the pair)
    if kept.len() > 1 {
        for k in kept.iter().filter(|k| kept.iter().filter(|x| x.channel == k.channel).count() > 1 || chans.len() == 1) {
            cands.push((format!("the {} {} pair alone", k.channel, k.role), without(song, kept, &|x: &JointKept| x.channel == k.channel && x.role == k.role)));
        }
    }
    let mut all: Vec<(String, Song)> = vec![("the rhythm alone".into(), base)];
    all.extend(cands);
    let scored = par_map(all, ctx.jobs, |(l, s)| {
        let j = mix_s(&s);
        (l, s, j)
    });
    let mut it = scored.into_iter();
    let Some((_, base, Some(bj))) = it.next() else {
        say(log, v, "sound [mix]: joint step: the rhythm alone does not render; the pairs stand".into());
        return;
    };
    let mut best: Option<(String, Song, Judged)> = None;
    for (l, s, j) in it {
        let Some(j) = j else { continue };
        let ok = keeps(&bj, &j);
        say(log, v, format!("sound [mix]: joint step, {l}: {} -> {}{}", bj.text(), j.text(), if ok { "" } else { ": no" }));
        if ok && best.as_ref().map_or(true, |b| j.s() > b.2.s()) {
            best = Some((l, s, j));
        }
    }
    match best {
        Some((l, s, j)) => {
            let roles: Vec<String> = kept.iter().map(|k| format!("{} {}", k.channel, k.role)).collect();
            rep.lines.push(format!("mix: the joint step's pairs ({}), {l}, kept ({} -> {})", roles.join(", "), bj.text(), j.text()));
            for k in kept {
                RoleState::of(&s, &k.role, k.ri).apply(song, &k.role, k.ri);
            }
        }
        None => {
            rep.lines.push(format!("mix: the joint step's pairs refused on the mix ({}): the rhythm alone stands", bj.text()));
            for k in kept {
                RoleState::of(&base, &k.role, k.ri).apply(song, &k.role, k.ri);
            }
        }
    }
}

/// A param of a part rides on its voice's text in `Song::inst` (`warm-pad len=16`), which is written after `inst=` as it
/// is: the voice with `key=value` set (or replaced).
fn with_param(inst: &str, key: &str, value: &str) -> String {
    let mut words: Vec<String> = inst.split_whitespace().filter(|w| !w.starts_with(&format!("{key}="))).map(String::from).collect();
    words.push(format!("{key}={value}"));
    words.join(" ")
}

/// Note lengths (`len=`): a recovered pad sounds for two steps (the default) where the stem holds it for the bar, which a
/// render shows as a pad 20 dB short of its energy. Per tonal part, a few lengths, each rendered and judged.
fn fit_len(song: &mut Song, ctx: &Ctx, ch: &Channel, roles: &[String], guard: &Guard, rep: &mut SoundReport, log: &mut Vec<String>) -> Result<bool, String> {
    let v = ctx.verbose;
    let Some(mut cur) = judge_song(ctx, guard, song, roles) else { return Ok(false) };
    let mut changed = false;
    for role in roles {
        let lens = role_lens(role);
        let Some(inst) = song.inst.get(role).cloned() else { continue };
        if lens.is_empty() || song.mute.contains(role) {
            continue;
        }
        let cands: Vec<(String, Song)> = lens
            .iter()
            .map(|l| {
                let mut c = song.clone_song();
                c.inst.insert(role.clone(), with_param(&inst, "len", &l.to_string()));
                (format!("{role} len={l}"), c)
            })
            .collect();
        if let Some((label, c, j)) = pick_best(ctx, guard, roles, &cur, cands, &ch.name, log) {
            say(log, v, format!("sound [{}]: kept {label}", ch.name));
            rep.lines.push(format!("{} {label} ({} -> {})", ch.name, cur.text(), j.text()));
            song.inst = c.inst;
            cur = j;
            changed = true;
        }
    }
    Ok(changed)
}

/// A fitting problem for the deck stage: a target and the decks that make it.
struct Problem {
    name: String,
    target: Vec<f64>,
    /// Roles rendered for it (the parts that make the target).
    roles: Vec<String>,
    decks: Vec<&'static str>,
    /// Bars judged.
    bars: Vec<usize>,
    /// The channels that make the target (empty: the mix).
    chans: Vec<usize>,
}

impl Problem {
    fn target_pcm(&self, ctx: &Ctx) -> Pcm {
        if self.chans.is_empty() {
            ctx.mix.clone()
        } else {
            crate::wav::mix(&self.chans.iter().map(|c| &ctx.channels[*c].pcm).collect::<Vec<_>>())
        }
    }
}

fn problems(song: &Song, ctx: &Ctx) -> Vec<Problem> {
    let ri_of = |r: &str| song.roles.iter().position(|x| x == r);
    // a part the notes stage left out is not played
    let playing = |r: &String| !song.mute.contains(r) && ri_of(r).map_or(false, |ri| (0..ctx.nbars).any(|b| ctx.plays(b, ri)));
    let bars_of = |roles: &[String]| -> Vec<usize> { (0..ctx.nbars).filter(|b| roles.iter().any(|r| ri_of(r).map_or(false, |ri| ctx.plays(*b, ri)))).collect() };
    let mut out = Vec::new();
    let stems: Vec<&Channel> = ctx.channels.iter().filter(|c| c.name != "vocals").collect();
    if stems.len() == 1 && stems[0].name == "mix" || stems.iter().any(|c| c.roles.iter().map(|r| place(r).0).collect::<BTreeSet<_>>().len() > 1) {
        // the mix alone (or a channel on both decks): both decks against it
        let roles: Vec<String> = song.roles.iter().filter(|r| r.as_str() != "vox" && playing(r)).cloned().collect();
        let bars = bars_of(&roles);
        let target = timbre::to_db(&timbre::ltas(ctx.mix, &bars.iter().map(|b| ctx.input_range(*b)).collect::<Vec<_>>()));
        let decks: Vec<&'static str> = ["A", "B"].into_iter().filter(|d| roles.iter().any(|r| song.deck_of(r) == *d)).collect();
        out.push(Problem { name: "mix".into(), target, roles, decks, bars, chans: Vec::new() });
        return out;
    }
    for d in ["A", "B"] {
        let chans: Vec<&&Channel> = stems.iter().filter(|c| c.roles.iter().filter(|r| r.as_str() != "vox" && playing(r)).all(|r| song.deck_of(r) == d) && c.roles.iter().any(|r| r.as_str() != "vox" && playing(r))).collect();
        let roles: Vec<String> = chans.iter().flat_map(|c| c.roles.iter().filter(|r| r.as_str() != "vox" && playing(r)).cloned()).collect();
        if roles.is_empty() {
            continue;
        }
        let bars = bars_of(&roles);
        let ranges: Vec<(usize, usize)> = bars.iter().map(|b| ctx.input_range(*b)).collect();
        let mut sum = vec![0f64; BANDS];
        for c in &chans {
            for (a, b) in sum.iter_mut().zip(timbre::ltas(&c.pcm, &ranges)) {
                *a += b;
            }
        }
        let idx: Vec<usize> = chans.iter().map(|c| ctx.channels.iter().position(|x| x.name == c.name).unwrap()).collect();
        out.push(Problem { name: format!("deck {d} ({})", chans.iter().map(|c| c.name.as_str()).collect::<Vec<_>>().join("+")), target: timbre::to_db(&sum), roles, decks: vec![d], bars, chans: idx });
    }
    out
}

fn deck_lines(deck: &str, s: &DeckSetting, resp: &DeckResponse, with_level: bool) -> Vec<String> {
    let mut l = Vec::new();
    if with_level && s.level_db != 0.0 {
        l.push(format!("deck {deck}: level {:.2}", timbre::level_knob(s.level_db)));
    }
    for (k, name) in ["low", "mid", "high"].iter().enumerate() {
        if s.eq_db[k] != 0.0 {
            l.push(format!("deck {deck}: {name} {:.3}", timbre::eq_knob(s.eq_db[k])));
        }
    }
    if let Some(i) = s.insert {
        l.push(format!("deck {deck}: {}", resp.inserts[i].0));
    }
    l
}

fn fit_decks(song: &mut Song, ctx: &Ctx, rep: &mut SoundReport, log: &mut Vec<String>) -> Result<(), String> {
    let v = ctx.verbose;
    let ri_of = |r: &str| song.roles.iter().position(|x| x == r);
    for p in problems(song, ctx) {
        let ranges_r: Vec<(usize, usize)> = p.bars.iter().map(|b| ctx.render_range(*b)).collect();
        // each deck's plain render over the problem's bars, and its responses on an excerpt of its parts
        let mut plains: Vec<Vec<f64>> = Vec::new();
        let mut resps: Vec<DeckResponse> = Vec::new();
        for d in &p.decks {
            let droles: Vec<String> = p.roles.iter().filter(|r| song.deck_of(r) == *d).cloned().collect();
            let text = crate::song::emit(&song.only(&droles));
            let pcm = ctx.cli.render(&text)?;
            plains.push(timbre::ltas(&pcm, &ranges_r));
            let parts: Vec<(String, Vec<String>, String)> = droles
                .iter()
                .map(|r| {
                    let ri = ri_of(r).unwrap();
                    let mut count: BTreeMap<u32, usize> = BTreeMap::new();
                    for row in ctx.ids {
                        if row[ri] != REST {
                            *count.entry(row[ri]).or_default() += 1;
                        }
                    }
                    let mut c: Vec<(u32, usize)> = count.into_iter().collect();
                    c.sort_by_key(|x| std::cmp::Reverse(x.1));
                    let pats = c.into_iter().take(EXCERPT_PATTERNS).map(|(id, _)| song.patterns[ri][id as usize].text.clone()).collect();
                    (r.clone(), pats, params(song.inst.get(r).map(|s| s.as_str()), song.vel.get(r).copied()))
                })
                .collect();
            let mut variants: Vec<String> = Vec::new();
            for name in ["low", "mid", "high"] {
                variants.push(format!("deck {d}: {name} 1"));
                variants.push(format!("deck {d}: {name} 0"));
            }
            // Filters only: `drive` is a saturator, and what it does to transients the long-term spectrum cannot see.
            // On the private test track `deck A: drive 0.3` bought 4 dB of long-term spectrum and cost the captain's
            // rhythm score 0.32 -> 0.18 (an ablation, docs/ROUNDTRIP.md section 11); the guard's onset F missed it.
            let inserts: Vec<String> = ["filter hp 40", "filter hp 80", "filter hp 160", "filter hp 320", "filter lp 12000", "filter lp 8000", "filter lp 5000", "filter lp 3000"].iter().map(|s| s.to_string()).collect();
            variants.extend(inserts.iter().map(|s| format!("deck {d}: {s}")));
            let mut texts = vec![excerpt(song.bpm, &parts, &[])];
            texts.extend(variants.iter().map(|l| excerpt(song.bpm, &parts, &[l.clone()])));
            let ls: Vec<Result<Vec<f64>, String>> = par_map(texts, ctx.jobs, |t| ctx.cli.render(&t).map(|p| timbre::to_db(&timbre::ltas(&p, &whole(&p)))));
            let ls: Vec<Vec<f64>> = ls.into_iter().collect::<Result<_, _>>()?;
            let base = &ls[0];
            let top = base.iter().cloned().fold(f64::MIN, f64::max);
            let delta = |x: &Vec<f64>| -> Vec<f64> { x.iter().zip(base).map(|(a, b)| if *b < top - 70.0 { 0.0 } else { (a - b).clamp(-60.0, 30.0) }).collect() };
            let mut r = DeckResponse::default();
            for k in 0..3 {
                r.eq_up[k] = delta(&ls[1 + 2 * k]);
                r.eq_down[k] = delta(&ls[2 + 2 * k]);
            }
            r.inserts = inserts.iter().enumerate().map(|(i, s)| (s.clone(), delta(&ls[7 + i]))).collect();
            resps.push(r);
        }
        let models: Vec<DeckModel> = plains.iter().zip(&resps).map(|(pl, r)| DeckModel { plain: pl, resp: r }).collect();
        let neutral = vec![DeckSetting::default(); p.decks.len()];
        let pred = |set: &[DeckSetting]| -> f64 {
            let mut s = vec![0f64; BANDS];
            for (m, st) in models.iter().zip(set) {
                let d = m.resp.apply(st);
                for k in 0..BANDS {
                    s[k] += m.plain[k] * 10f64.powf(d[k] / 10.0);
                }
            }
            timbre::level_dist(&p.target, &timbre::to_db(&s))
        };
        let d_before = pred(&neutral);
        let (mut set, _) = timbre::fit_decks(&p.target, &models, true);
        // leave out what the fit does not need, the least needed first
        loop {
            let base = pred(&set);
            let mut cands: Vec<(f64, Vec<DeckSetting>)> = Vec::new();
            for d in 0..set.len() {
                let mut c = set.clone();
                if c[d].level_db != 0.0 {
                    c[d].level_db = 0.0;
                    cands.push((pred(&c) - base, c));
                }
                for k in 0..3 {
                    let mut c = set.clone();
                    if c[d].eq_db[k] != 0.0 {
                        c[d].eq_db[k] = 0.0;
                        cands.push((pred(&c) - base, c));
                    }
                }
                let mut c = set.clone();
                if c[d].insert.is_some() {
                    c[d].insert = None;
                    cands.push((pred(&c) - base, c));
                }
            }
            cands.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
            match cands.into_iter().next() {
                Some((cost, c)) if cost < KEEP_DB => set = c,
                _ => break,
            }
        }
        let d_pred = pred(&set);
        let lines: Vec<String> = p.decks.iter().zip(&set).zip(&resps).flat_map(|((d, s), r)| deck_lines(d, s, r, true)).collect();
        if lines.is_empty() {
            say(log, v, format!("sound [{}]: deck controls: none needed ({d_before:.2} dB)", p.name));
            continue;
        }
        // verify by a render of the problem's parts with the lines: the whole set, then without the inserts, then the
        // levels alone
        let guard = Guard::new(&p.target_pcm(ctx), song, ctx);
        let measure = |s: &Song| -> Result<(f64, Judged), String> {
            let pcm = ctx.cli.render(&crate::song::emit(s))?;
            Ok((timbre::level_dist(&p.target, &timbre::to_db(&timbre::ltas(&pcm, &ranges_r))), guard.score(ctx, &pcm)))
        };
        let (real_before, sc_before) = measure(&song.only(&p.roles))?;
        let mut options: Vec<Vec<String>> = vec![lines.clone()];
        let no_insert: Vec<DeckSetting> = set.iter().map(|x| DeckSetting { insert: None, ..x.clone() }).collect();
        let levels_only: Vec<DeckSetting> = set.iter().map(|x| DeckSetting { level_db: x.level_db, ..DeckSetting::default() }).collect();
        let eq_only: Vec<DeckSetting> = set.iter().map(|x| DeckSetting { eq_db: x.eq_db, ..DeckSetting::default() }).collect();
        for alt in [no_insert, levels_only, eq_only] {
            let l: Vec<String> = p.decks.iter().zip(&alt).zip(&resps).flat_map(|((d, s), r)| deck_lines(d, s, r, true)).collect();
            if !l.is_empty() && !options.contains(&l) {
                options.push(l);
            }
        }
        // every option rendered; the best `S` that the guard keeps
        let res = par_map(options, ctx.jobs, |lines| {
            let mut s = song.only(&p.roles);
            s.top.extend(lines.iter().cloned());
            (measure(&s), lines)
        });
        let mut best: Option<(f64, Judged, Vec<String>)> = None;
        for (r, lines) in res {
            let (real_after, sc_after) = r?;
            let ok = keeps(&sc_before, &sc_after);
            say(log, v, format!("sound [{}]: deck lines {:?}: predicted {d_before:.2} -> {d_pred:.2} dB, rendered {real_before:.2} -> {real_after:.2} dB, {} -> {}{}", p.name, lines, sc_before.text(), sc_after.text(), if ok { "" } else { ": no" }));
            if ok && best.as_ref().map_or(true, |b| sc_after.s() > b.1.s()) {
                best = Some((real_after, sc_after, lines));
            }
        }
        let mut kept = false;
        if let Some((real_after, sc_after, lines)) = best {
            song.top.extend(lines.iter().cloned());
            rep.lines.push(format!("{}: {} (long-term spectrum {real_before:.1} -> {real_after:.1} dB from the target; {} -> {})", p.name, lines.join(", "), sc_before.text(), sc_after.text()));
            rep.channels.push((p.name.clone(), real_before, real_after));
            kept = true;
        }
        if !kept {
            say(log, v, format!("sound [{}]: the renders do not confirm deck lines: none written", p.name));
            rep.channels.push((p.name.clone(), real_before, real_before));
        }
    }
    Ok(())
}

/// Per section, each deck's level where sections differ in loudness from the song by more than `SECTION_DB`.
fn fit_sections(song: &mut Song, ctx: &Ctx, rep: &mut SoundReport, log: &mut Vec<String>) -> Result<(), String> {
    let v = ctx.verbose;
    if song.seg.defs.len() < 2 {
        return Ok(());
    }
    for p in problems(song, ctx) {
        // a problem of two decks (the mix alone) moves both decks together
        let guard = Guard::new(&p.target_pcm(ctx), song, ctx);
        let render_secs = |s: &Song| -> Result<(Vec<Vec<f64>>, Judged), String> {
            let pcm = ctx.cli.render(&crate::song::emit(s))?;
            let secs = song
                .seg
                .defs
                .iter()
                .enumerate()
                .map(|(d, _)| {
                    let bars: Vec<usize> = song.seg.sections.iter().filter(|x| x.2 == d).flat_map(|x| x.0..x.1).filter(|b| p.bars.contains(b)).collect();
                    timbre::to_db(&timbre::ltas(&pcm, &bars.iter().map(|b| ctx.render_range(*b)).collect::<Vec<_>>()))
                })
                .collect();
            Ok((secs, guard.score(ctx, &pcm)))
        };
        let tgt: Vec<(usize, Vec<f64>)> = song
            .seg
            .defs
            .iter()
            .enumerate()
            .map(|(d, _)| {
                let bars: Vec<usize> = song.seg.sections.iter().filter(|x| x.2 == d).flat_map(|x| x.0..x.1).filter(|b| p.bars.contains(b)).collect();
                let t = if p.name == "mix" {
                    timbre::ltas(ctx.mix, &bars.iter().map(|b| ctx.input_range(*b)).collect::<Vec<_>>())
                } else {
                    let mut sum = vec![0f64; BANDS];
                    for c in ctx.channels.iter().filter(|c| c.name != "vocals" && c.roles.iter().any(|r| p.roles.contains(r))) {
                        for (a, b) in sum.iter_mut().zip(timbre::ltas(&c.pcm, &bars.iter().map(|b| ctx.input_range(*b)).collect::<Vec<_>>())) {
                            *a += b;
                        }
                    }
                    sum
                };
                (bars.len(), timbre::to_db(&t))
            })
            .collect();
        let only = song.only(&p.roles);
        let (rec, sc_before) = render_secs(&only)?;
        let judge = |rec: &[Vec<f64>]| -> f64 {
            let (mut d, mut n) = (0.0, 0usize);
            for ((len, t), r) in tgt.iter().zip(rec) {
                if *len >= 2 {
                    d += timbre::level_dist(t, r) * *len as f64;
                    n += len;
                }
            }
            d / n.max(1) as f64
        };
        let offs: Vec<Option<f64>> = tgt.iter().zip(&rec).map(|((len, t), r)| if *len >= 2 && r.iter().any(|x| *x > -150.0) { Some(timbre::best_offset(t, r)) } else { None }).collect();
        let mut known: Vec<f64> = offs.iter().flatten().cloned().collect();
        if known.len() < 2 {
            continue;
        }
        known.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let med = known[known.len() / 2];
        let spread = known.iter().map(|x| (x - med).abs()).fold(0.0, f64::max);
        if spread < SECTION_DB {
            say(log, v, format!("sound [{}]: sections within {spread:.1} dB of each other: no section levels", p.name));
            continue;
        }
        // the deck's song-wide level (from the deck stage) is the start; a section moves it by its offset
        let mut cand = song.clone_song();
        let mut lines_by_def: BTreeMap<usize, Vec<String>> = BTreeMap::new();
        for d in &p.decks {
            let prefix = format!("deck {d}: level ");
            let base_knob: f64 = song.top.iter().find_map(|l| l.strip_prefix(&prefix).and_then(|x| x.parse().ok())).unwrap_or(0.8);
            let base_db = 20.0 * (base_knob / 0.8f64).log10();
            for (def, off) in offs.iter().enumerate() {
                // the render already has the song-wide level: a section's offset is what it still lacks. A section with
                // too few bars to judge takes the median (and is said: a level holds past a section's end).
                let db = (base_db + off.unwrap_or(med)).clamp(-30.0, timbre::max_level_db());
                let knob = timbre::level_knob(db);
                lines_by_def.entry(def).or_default().push(format!("deck {d}: level {knob:.2}"));
            }
            cand.top.retain(|l| !l.starts_with(&prefix));
        }
        for (def, ls) in &lines_by_def {
            cand.sec_lines.entry(*def).or_default().extend(ls.iter().cloned());
        }
        let before = judge(&rec);
        let (rec2, sc_after) = render_secs(&cand.only(&p.roles))?;
        let after = judge(&rec2);
        let ok = keeps(&sc_before, &sc_after);
        say(log, v, format!("sound [{}]: section offsets {:?} dB (median {med:.1}); per-section distance {before:.2} -> {after:.2} dB, {} -> {}{}", p.name, offs.iter().map(|o| o.map(|x| (x * 10.0).round() / 10.0)).collect::<Vec<_>>(), sc_before.text(), sc_after.text(), if ok { "" } else { ": no" }));
        if ok {
            song.top = cand.top;
            song.sec_lines = cand.sec_lines;
            rep.lines.push(format!("{}: a level in every section (sections {spread:.1} dB apart; per-section spectrum {before:.1} -> {after:.1} dB)", p.name));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_voice_swapped_keeps_its_params() {
        assert_eq!(swap_voice("strings len=8", "screech"), "screech len=8");
        assert_eq!(swap_voice("sub-bass", "chiptune len=2"), "chiptune");
        assert_eq!(with_param(&swap_voice("warm-pad len=2", "strings"), "len", "16"), "strings len=16");
    }

    #[test]
    fn velocities_level_a_part_again() {
        // a voice whose level follows velocity only below 40 (a pad), and one that follows it all the way (a bass)
        let pad = vec![(12u8, -10.7), (24, -4.7), (40, -0.6), (64, 0.0), (90, 0.0), (110, 0.0), (127, 0.0)];
        let bass = vec![(12u8, -18.4), (24, -12.1), (40, -7.8), (64, -3.7), (90, -0.8), (110, 0.0), (127, 0.0)];
        assert!((curve_db(&pad, 18).unwrap() + 7.7).abs() < 1e-9);
        assert_eq!(curve_db(&pad, 127), Some(0.0));
        assert_eq!(curve_db(&pad, 1), Some(-10.7));
        // at the default (0 dB): -6 and -3 dB, nothing louder on the pad
        let p = vel_steps(&pad, None);
        assert_eq!(p.len(), 2, "{p:?}");
        for (x, want) in p.iter().zip([-6.0, -3.0]) {
            assert!((curve_db(&pad, *x).unwrap() - want).abs() < 1.0, "{x} for {want}");
        }
        // from vel=40 on the bass: -6, -3 and +3 dB of where it is
        let b = vel_steps(&bass, Some(Vel::Fixed(40)));
        assert_eq!(b.len(), 3, "{b:?}");
        for (x, want) in b.iter().zip([-13.8, -10.8, -4.8]) {
            assert!((curve_db(&bass, *x).unwrap() - want).abs() < 1.0, "{x} for {want}");
        }
        assert!(!b.contains(&40));
        // a flat curve (a voice velocity does not move) gives nothing to try
        assert!(vel_steps(&[(12, 0.0), (127, 0.0)], None).is_empty());
    }

    #[test]
    fn a_role_goes_back_to_what_the_rhythm_alone_left() {
        // the mix judge's revert: one role's patterns, voice, velocity and mute, the other roles untouched
        let seg = crate::structure::Segmentation { sections: Vec::new(), defs: Vec::new(), mismatches: Vec::new(), cost: 0.0 };
        let pat = |t: &str| crate::song::Pattern { text: t.into(), vel: Vel::Default };
        let roles: Vec<String> = vec!["bass".into(), "harmony".into()];
        let mut inst = BTreeMap::new();
        inst.insert("bass".to_string(), "sub-bass".to_string());
        let mut song = Song::new(124.0, roles, inst, Default::default(), vec![vec![pat("a1 ~ ~ ~")], vec![pat("chord(am)")]], &seg, 4);
        let alone = RoleState::of(&song, "bass", 0);
        song.patterns[0][0].text = "a1^ ~ c2 ~".into();
        song.patterns[1][0].text = "chord(am)^ ~".into();
        song.inst.insert("bass".into(), "chiptune len=4".into());
        song.vel.insert("bass".into(), Vel::Fixed(40));
        song.mute.insert("bass".into());
        alone.apply(&mut song, "bass", 0);
        assert_eq!(song.patterns[0][0].text, "a1 ~ ~ ~");
        assert_eq!(song.inst.get("bass").map(String::as_str), Some("sub-bass"));
        assert!(song.vel.get("bass").is_none() && !song.mute.contains("bass"));
        assert_eq!(song.patterns[1][0].text, "chord(am)^ ~", "another role is not the pair's");
    }

    #[test]
    fn holds_written_short_let_the_length_act() {
        // a chord held to the next onset ignores `len=`; written short it takes the part's length
        let mut p = crate::rhythm::Plan { start: [false; 16], hold: [0; 16], legato: [false; 16] };
        p.start[0] = true;
        p.start[8] = true;
        p.hold[0] = 8;
        p.hold[8] = 8;
        p.legato[0] = true;
        p.legato[8] = true;
        assert!(crate::rhythm::chord_text(&p, "chord(am)").contains("chord(am)^"));
        assert_eq!(p.short_len(), None);
        p.legato = [false; 16];
        assert!(!crate::rhythm::chord_text(&p, "chord(am)").contains('^'));
        assert_eq!(p.short_len(), Some(8));
    }

    #[test]
    fn excerpt_text() {
        let t = excerpt(126.0, &[("bass".into(), vec!["a2 ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~".into(), "c3 ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~".into()], " inst=fm-bass".into()), ("harmony".into(), vec!["chord(am)".into()], " inst=pad".into()), ("hihat".into(), vec!["~ ~ x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ x ~".into()], " vel=40".into())], &["deck B: low 0.6".into()]);
        assert!(t.starts_with("#! beatscript 2\ntempo 126\n"), "{t}");
        assert!(t.contains("let e0_1 = c3"), "{t}");
        assert!(t.contains("deck A: hihat e2_0 vel=40\n"), "{t}");
        assert!(t.contains("deck B: bass <e0_0 e0_1> inst=fm-bass | harmony chord(am) inst=pad\n"), "{t}");
        assert!(t.ends_with("deck B: low 0.6\nend at bar 4\n"), "{t}");
        let (ok, _) = crate::beatscript::check(&t).unwrap();
        assert!(ok, "{t}");
    }
}
