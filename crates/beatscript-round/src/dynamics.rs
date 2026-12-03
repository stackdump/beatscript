//! Loudness across sections, per deck (docs/ROUNDTRIP.md, section 12).
//!
//! The sound fit (`sound`) gives each deck a level per section from the section's long-term spectrum, clamped at the
//! deck's top (knob 1, +1.9 dB against the neutral 0.8). When the loud sections need more than that, every one of them
//! sits at the top together with the quiet ones that did not need it, and the track loses its dynamics: in dance music
//! a drop's drums are often several dB louder than the intro's, and a clamped fit plays them alike.
//!
//! This stage reads the loudness the language can set (a deck's level, per section) by **RMS per bar**, the way the
//! original's loud and quiet passages differ, and fits it so that each section keeps its loudness *relative to the others*
//! on its deck. Where the loudest section would need more than the top, the others come down by the excess instead (the
//! language has no gain above it: master level is capped at 1, velocity barely moves most voices, and an EQ boost
//! clips). The fit is judged by a render: kept only if the per-bar loudness contour (each bar's level against the target
//! with the deck's overall offset taken out) improves by `KEEP_DB`, the onset F (`perceptual`) does not fall by more
//! than `GUARD`, and the **per-section long-term spectrum** (the measure the sound fit set the levels by: each section's
//! spectrum against the target's, level included, a mean over the sections weighted by their bars) does not get worse
//! by more than `LTAS_GUARD` dB. RMS is ruled by the loudest bands (kick and bass); a level that matches it can move the
//! rest of the spectrum away, and then this stage would undo the sound fit where the sound fit was right: trance-138 as
//! other audio, without that guard, kept levels with a contour 2.9 -> 1.0 dB and lost the captain's timbre score in its
//! middle sections (0.25 -> 0.17). The crate's spectral correlation is not part of the guard here, as it is in `sound`:
//! it is level-blind per band, and it fell where the levels came closer to the target by every level measure.

use std::collections::BTreeMap;

use crate::activity::{self, Activity};
use crate::beatscript::BeatscriptCli;
use crate::model::place_flipped;
use crate::onset;
use crate::perceptual::{self, Features, Scores};
use crate::recover::Channel;
use crate::song::Song;
use crate::timbre;
use crate::wav::Pcm;

/// The contour must improve by this much (dB, mean over bars) for the levels to be kept.
pub const KEEP_DB: f64 = 0.5;
/// The onset F may fall by at most this much (a level that buries a part's attacks).
pub const GUARD: f64 = 0.01;
/// A deck's level never goes under this (dB against neutral): about knob 0.025, near silence.
pub const FLOOR_DB: f64 = -30.0;
/// The per-section long-term spectrum may get worse by at most this much (dB): about what two renders of the same
/// levels differ by between sections whose bar edges fall mid-window.
pub const LTAS_GUARD: f64 = 0.1;
/// A bar of the render this far under its loudest bar is not judged (a part that does not play there).
const RENDER_SILENT_DB: f64 = 60.0;

pub struct Ctx<'a> {
    pub cli: &'a BeatscriptCli,
    pub verbose: bool,
    pub channels: &'a [Channel],
    pub mix: &'a Pcm,
    pub origin: f64,
    pub bf: f64,
    pub nbars: usize,
    /// One per channel (by name) when there are stems; the mix's bands otherwise (not used here).
    pub act: &'a [Activity],
}

fn say(log: &mut Vec<String>, verbose: bool, s: String) {
    if verbose {
        eprintln!("{s}");
    }
    log.push(s);
}

/// One loudness problem: a deck (or both, from the mix alone), its parts, and the target's level per bar.
struct Group {
    name: String,
    decks: Vec<&'static str>,
    roles: Vec<String>,
    /// Target level per bar (dB), and whether the bar is judged.
    target: Vec<f64>,
    judged: Vec<bool>,
    target_pcm: Pcm,
}

fn power(db: f64) -> f64 {
    10f64.powf(db / 10.0)
}

fn groups(song: &Song, ctx: &Ctx) -> Vec<Group> {
    let deck_of = |r: &str| place_flipped(r, song.flip.contains(r)).0;
    let stems: Vec<&Channel> = ctx.channels.iter().filter(|c| c.name != "vocals" && c.name != "mix").collect();
    let mut out = Vec::new();
    let one_deck = |c: &Channel| {
        let ds: Vec<&str> = c.roles.iter().filter(|r| r.as_str() != "vox").map(|r| deck_of(r)).collect();
        !ds.is_empty() && ds.iter().all(|d| *d == ds[0])
    };
    if stems.is_empty() || !stems.iter().all(|c| one_deck(c)) {
        // the mix alone (or a stem on both decks): both decks move together against the mix
        let roles: Vec<String> = song.roles.iter().filter(|r| r.as_str() != "vox").cloned().collect();
        let starts: Vec<f64> = (0..ctx.nbars).map(|b| ctx.origin + b as f64 * ctx.bf).collect();
        let target = activity::bar_db(&onset::mono(&ctx.mix.samples), &starts, ctx.bf);
        let top = target.iter().cloned().fold(f64::MIN, f64::max);
        let judged = target.iter().map(|d| *d > top - activity::OFF_DB).collect();
        out.push(Group { name: "mix".into(), decks: vec!["A", "B"], roles, target, judged, target_pcm: ctx.mix.clone() });
        return out;
    }
    for d in ["A", "B"] {
        let chans: Vec<&&Channel> = stems.iter().filter(|c| c.roles.iter().filter(|r| r.as_str() != "vox").all(|r| deck_of(r) == d)).collect();
        if chans.is_empty() {
            continue;
        }
        let acts: Vec<&Activity> = chans.iter().filter_map(|c| ctx.act.iter().find(|a| a.name == c.name)).collect();
        if acts.len() != chans.len() {
            continue;
        }
        let target: Vec<f64> = (0..ctx.nbars).map(|b| 10.0 * acts.iter().map(|a| power(a.db[b])).sum::<f64>().max(1e-20).log10()).collect();
        let judged: Vec<bool> = (0..ctx.nbars).map(|b| acts.iter().any(|a| a.on(b))).collect();
        let roles: Vec<String> = chans.iter().flat_map(|c| c.roles.iter().filter(|r| r.as_str() != "vox").cloned()).collect();
        let target_pcm = crate::wav::mix(&chans.iter().map(|c| &c.pcm).collect::<Vec<_>>());
        out.push(Group { name: format!("deck {d} ({})", chans.iter().map(|c| c.name.as_str()).collect::<Vec<_>>().join("+")), decks: vec![d], roles, target, judged, target_pcm });
    }
    out
}

/// The level (dB against the neutral 0.8) a deck has in a section: its own line there, else the song's, else neutral.
fn level_db(song: &Song, deck: &str, def: usize) -> f64 {
    let prefix = format!("deck {deck}: level ");
    let knob = song
        .sec_lines
        .get(&def)
        .and_then(|ls| ls.iter().find_map(|l| l.strip_prefix(&prefix).and_then(|x| x.trim().parse::<f64>().ok())))
        .or_else(|| song.top.iter().find_map(|l| l.strip_prefix(&prefix).and_then(|x| x.trim().parse::<f64>().ok())))
        .unwrap_or(0.8);
    20.0 * (knob.max(1e-6) / 0.8).log10()
}

/// Bars of each definition, in song order of its occurrences.
fn def_bars(song: &Song) -> Vec<Vec<usize>> {
    let mut out = vec![Vec::new(); song.seg.defs.len()];
    for (i, j, d) in &song.seg.sections {
        out[*d].extend(*i..*j);
    }
    out
}

/// What a set of section levels does, as numbers: per bar, the target's level minus the render's.
struct Judged {
    /// Mean |e - median e| over the judged bars: the loudness contour, the deck's overall offset taken out.
    contour: f64,
    /// Mean |e|: the absolute level.
    absolute: f64,
    /// The per-section long-term spectrum's distance from the target's (dB, level included), weighted by bars.
    sec_ltas: f64,
    scores: Scores,
}

/// Per-bar errors (target - render, dB) over the bars both have.
fn errors(g: &Group, rdb: &[f64]) -> Vec<(usize, f64)> {
    let top = rdb.iter().cloned().fold(f64::MIN, f64::max);
    (0..g.target.len().min(rdb.len())).filter(|b| g.judged[*b] && rdb[*b] > top - RENDER_SILENT_DB).map(|b| (b, g.target[b] - rdb[b])).collect()
}

fn median(v: &mut [f64]) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[v.len() / 2]
}

/// The per-bar contour and absolute errors of a set of per-bar errors.
pub fn contour(e: &[f64]) -> (f64, f64) {
    if e.is_empty() {
        return (0.0, 0.0);
    }
    let m = median(&mut e.to_vec());
    (e.iter().map(|x| (x - m).abs()).sum::<f64>() / e.len() as f64, e.iter().map(|x| x.abs()).sum::<f64>() / e.len() as f64)
}

/// Section levels (dB against neutral) that keep the sections' loudness relative to each other: `want` per section, and
/// where the loudest exceeds `top`, every one lowered by the excess (never under `FLOOR_DB`).
pub fn relative_levels(want: &[f64], top: f64) -> Vec<f64> {
    let max = want.iter().cloned().fold(f64::MIN, f64::max);
    let shift = (max - top).max(0.0);
    want.iter().map(|w| (w - shift).clamp(FLOOR_DB, top)).collect()
}

/// Each section's long-term spectrum against the target's (`timbre::level_dist`), the mean weighted by its bars.
fn sec_ltas(ctx: &Ctx, song: &Song, target: &Pcm, render: &Pcm) -> f64 {
    let (mut sum, mut n) = (0.0, 0usize);
    for (i, j, _) in &song.seg.sections {
        let r = |o: f64, b: usize| (o + b as f64 * ctx.bf).max(0.0).round() as usize;
        let t = timbre::to_db(&timbre::ltas(target, &[(r(ctx.origin, *i), r(ctx.origin, *j))]));
        let c = timbre::to_db(&timbre::ltas(render, &[(r(0.0, *i), r(0.0, *j))]));
        if t.iter().all(|x| *x <= -190.0) {
            continue;
        }
        sum += timbre::level_dist(&t, &c) * (j - i) as f64;
        n += j - i;
    }
    if n == 0 {
        0.0
    } else {
        sum / n as f64
    }
}

fn render_db(ctx: &Ctx, song: &Song) -> Result<(Vec<f64>, Pcm), String> {
    let pcm = ctx.cli.render(&crate::song::emit(song))?;
    let starts: Vec<f64> = (0..ctx.nbars).map(|b| b as f64 * ctx.bf).collect();
    Ok((activity::bar_db(&onset::mono(&pcm.samples), &starts, ctx.bf), pcm))
}

/// Fit each deck's level per section to the target's loudness per section, relative to the deck's other sections.
/// Returns human lines for the program's header.
pub fn fit(song: &mut Song, ctx: &Ctx, log: &mut Vec<String>) -> Result<Vec<String>, String> {
    let v = ctx.verbose;
    let mut lines = Vec::new();
    if song.seg.defs.len() < 2 {
        return Ok(lines);
    }
    let bars_of = def_bars(song);
    let top = timbre::max_level_db();
    for g in groups(song, ctx) {
        let fa = Features::of(&onset::mono(&g.target_pcm.samples), 44100.0);
        let judge = |s: &Song| -> Result<Judged, String> {
            let (rdb, pcm) = render_db(ctx, &s.only(&g.roles))?;
            let e: Vec<f64> = errors(&g, &rdb).into_iter().map(|x| x.1).collect();
            let (c, a) = contour(&e);
            let fb = Features::of(&onset::mono(&pcm.samples), 44100.0);
            let scores = perceptual::score(&fa, &fb, ctx.origin, ctx.origin + ctx.nbars as f64 * ctx.bf, 0.0, ctx.nbars as f64 * ctx.bf);
            let sl = sec_ltas(ctx, s, &g.target_pcm, &pcm);
            Ok(Judged { contour: c, absolute: a, sec_ltas: sl, scores })
        };
        let (rdb, _) = render_db(ctx, &song.only(&g.roles))?;
        // each section's offset: the target's mean power over its judged bars against the render's, in dB
        let errs: BTreeMap<usize, f64> = errors(&g, &rdb).into_iter().collect();
        let offs: Vec<Option<f64>> = bars_of
            .iter()
            .map(|bars| {
                let bs: Vec<usize> = bars.iter().copied().filter(|b| errs.contains_key(b)).collect();
                if bs.len() < 2 {
                    return None;
                }
                let t: f64 = bs.iter().map(|b| power(g.target[*b])).sum::<f64>() / bs.len() as f64;
                let r: f64 = bs.iter().map(|b| power(rdb[*b])).sum::<f64>() / bs.len() as f64;
                Some(10.0 * (t / r).log10())
            })
            .collect();
        let mut known: Vec<f64> = offs.iter().flatten().copied().collect();
        if known.len() < 2 {
            say(log, v, format!("dynamics [{}]: fewer than two sections to compare: no change", g.name));
            continue;
        }
        let med = median(&mut known);
        let before = judge(song)?;
        // per deck: the level each section wants, then the relative fit
        let mut cand = song.clone_song();
        let mut text = Vec::new();
        for d in &g.decks {
            let want: Vec<f64> = (0..bars_of.len()).map(|def| level_db(song, d, def) + offs[def].unwrap_or(med)).collect();
            let lv = relative_levels(&want, top);
            let prefix = format!("deck {d}: level ");
            cand.top.retain(|l| !l.starts_with(&prefix));
            for (def, db) in lv.iter().enumerate() {
                let ls = cand.sec_lines.entry(def).or_default();
                ls.retain(|l| !l.starts_with(&prefix));
                ls.push(format!("deck {d}: level {:.2}", timbre::level_knob(*db)));
            }
            text.push(format!(
                "deck {d} {:?} dB (was {:?})",
                lv.iter().map(|x| (x * 10.0).round() / 10.0).collect::<Vec<_>>(),
                (0..bars_of.len()).map(|def| (level_db(song, d, def) * 10.0).round() / 10.0).collect::<Vec<_>>()
            ));
        }
        let after = judge(&cand)?;
        let ok = after.contour < before.contour - KEEP_DB
            && after.scores.onset >= before.scores.onset - GUARD
            && after.sec_ltas <= before.sec_ltas + LTAS_GUARD;
        say(
            log,
            v,
            format!(
                "dynamics [{}]: section offsets {:?} dB (RMS); levels {}; per-bar contour {:.2} -> {:.2} dB, absolute {:.2} -> {:.2} dB, per-section spectrum {:.2} -> {:.2} dB, {} -> {}{}",
                g.name,
                offs.iter().map(|o| o.map(|x| (x * 10.0).round() / 10.0)).collect::<Vec<_>>(),
                text.join(", "),
                before.contour,
                after.contour,
                before.absolute,
                after.absolute,
                before.sec_ltas,
                after.sec_ltas,
                before.scores.text(),
                after.scores.text(),
                if ok { "" } else { ": no" }
            ),
        );
        if ok {
            song.top = cand.top;
            song.sec_lines = cand.sec_lines;
            lines.push(format!("{}: section levels kept relative to each other (per-bar loudness contour {:.1} -> {:.1} dB; absolute {:.1} -> {:.1} dB; per-section spectrum {:.1} -> {:.1} dB)", g.name, before.contour, after.contour, before.absolute, after.absolute, before.sec_ltas, after.sec_ltas));
        }
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_levels_keep_the_differences() {
        // the loud sections want +6 dB, the intro 0: the top is +1.9, so the intro comes down to -4.1
        let lv = relative_levels(&[0.0, 6.0, 6.0, -2.0], 1.94);
        assert!((lv[1] - 1.94).abs() < 1e-9 && (lv[2] - 1.94).abs() < 1e-9, "{lv:?}");
        assert!((lv[0] - (1.94 - 6.0)).abs() < 1e-9 && (lv[3] - (1.94 - 8.0)).abs() < 1e-9, "{lv:?}");
        // nothing over the top: unchanged
        assert_eq!(relative_levels(&[0.0, -3.0], 1.94), vec![0.0, -3.0]);
        // never under the floor
        assert_eq!(relative_levels(&[40.0, 0.0], 0.0)[1], FLOOR_DB);
    }

    #[test]
    fn contour_takes_the_offset_out() {
        // a render 6 dB short everywhere has no contour error; one short only in half the bars has
        let (c, a) = contour(&[6.0, 6.0, 6.0, 6.0]);
        assert_eq!((c, a), (0.0, 6.0));
        let (c, _) = contour(&[0.0, 0.0, 6.0, 6.0, 6.0]);
        assert!((c - 2.4).abs() < 1e-9, "{c}");
    }
}
