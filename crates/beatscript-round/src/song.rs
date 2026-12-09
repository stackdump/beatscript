//! A whole recovered track as BeatScript 2: lets for the bar patterns, sections whose parts are alternations of
//! them, and an arrange that plays the sections in order (docs/ROUNDTRIP.md, section 10).
//!
//! In BeatScript the arrange is what repeats a section (`arrange intro drop drop outro`), a `let` is what names a bar
//! that comes back, and an alternation `<a b>` is a part that changes bar by bar inside a section (it restarts with
//! every section). `repeat` copies timed lines (controls), which a recovery of notes does not have.

use std::collections::BTreeMap;

use crate::model::{place_flipped, tempo_text, Vel, ROLE_ORDER};
use crate::structure::{Segmentation, REST};

/// One bar of one part: its pattern text (`x ~ ...`, `a2 ~ ...` or `chord(am)`) and its velocity.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Pattern {
    pub text: String,
    pub vel: Vel,
}

pub struct Song<'a> {
    pub bpm: f64,
    /// Comment lines (without the `# `), written under the version line.
    pub header: Vec<String>,
    /// Roles, one per part column of the segmentation.
    pub roles: Vec<String>,
    /// The voice of each tonal role.
    pub inst: BTreeMap<String, String>,
    /// Roles on the other deck than `model::place` gives.
    pub flip: std::collections::BTreeSet<String>,
    /// Per role, the patterns its ids name.
    pub patterns: Vec<Vec<Pattern>>,
    pub seg: &'a Segmentation,
    pub bars: usize,
    /// A part's velocity for the whole song, in place of its patterns' (the level fit, `sound`).
    pub vel: BTreeMap<String, Vel>,
    /// Control lines at the top of the program (`deck B: low 0.6`): they hold for the whole song.
    pub top: Vec<String>,
    /// Control lines in a section's definition, by definition index (`deck A: level 0.7`). A section's line holds
    /// past its end, so a deck given a level in one section is given one in every section.
    pub sec_lines: BTreeMap<usize, Vec<String>>,
    /// Roles left out of the text (a render of some parts alone, with the same sections).
    pub mute: std::collections::BTreeSet<String>,
    /// The tempo map's lines (F3: `tempo A -> B over K bars`, `at bar N: tempo X`) in place of `tempo {bpm}`, where the
    /// source's tempo moves (docs/ROUNDTRIP.md, section 15).
    pub tempo_lines: Vec<String>,
}

impl<'a> Song<'a> {
    pub fn new(bpm: f64, roles: Vec<String>, inst: BTreeMap<String, String>, flip: std::collections::BTreeSet<String>, patterns: Vec<Vec<Pattern>>, seg: &'a Segmentation, bars: usize) -> Song<'a> {
        Song { bpm, header: Vec::new(), roles, inst, flip, patterns, seg, bars, vel: BTreeMap::new(), top: Vec::new(), sec_lines: BTreeMap::new(), mute: Default::default(), tempo_lines: Vec::new() }
    }

    /// The same song with only `roles` written (a role already left out stays out: the sound fit may drop a part).
    pub fn only(&self, roles: &[String]) -> Song<'a> {
        let mut s = self.clone_song();
        s.mute.extend(self.roles.iter().filter(|r| !roles.contains(r)).cloned());
        s
    }

    pub fn clone_song(&self) -> Song<'a> {
        Song {
            bpm: self.bpm,
            header: self.header.clone(),
            roles: self.roles.clone(),
            inst: self.inst.clone(),
            flip: self.flip.clone(),
            patterns: self.patterns.clone(),
            seg: self.seg,
            bars: self.bars,
            vel: self.vel.clone(),
            top: self.top.clone(),
            sec_lines: self.sec_lines.clone(),
            mute: self.mute.clone(),
            tempo_lines: self.tempo_lines.clone(),
        }
    }

    /// The deck a role is written on.
    pub fn deck_of(&self, role: &str) -> &'static str {
        place_flipped(role, self.flip.contains(role)).0
    }

    fn muted(&self, ri: usize) -> bool {
        self.mute.contains(&self.roles[ri])
    }
}

pub fn section_name(i: usize) -> String {
    let mut s = String::new();
    let mut k = i;
    loop {
        s.insert(0, (b'a' + (k % 26) as u8) as char);
        if k < 26 {
            break;
        }
        k = k / 26 - 1;
    }
    format!("sec_{s}")
}

fn role_rank(r: &str) -> usize {
    ROLE_ORDER.iter().position(|x| *x == r).unwrap_or(99)
}

/// The most common velocity of a set of terms (one velocity per part line: an alternation of bars that differ in it
/// keeps the most common; the recovery fits velocities per bar type, so this is exact when they agree).
fn line_vel(song: &Song, ri: usize, terms: &[u32]) -> Vel {
    let mut count: Vec<(Vel, usize)> = Vec::new();
    for t in terms.iter().filter(|t| **t != REST) {
        let v = song.patterns[ri][*t as usize].vel;
        match count.iter_mut().find(|c| c.0 == v) {
            Some(c) => c.1 += 1,
            None => count.push((v, 1)),
        }
    }
    count.into_iter().max_by_key(|c| c.1).map(|c| c.0).unwrap_or_default()
}

fn params(song: &Song, ri: usize, terms: &[u32]) -> String {
    let role = &song.roles[ri];
    let mut s = String::new();
    if let Some(i) = song.inst.get(role) {
        s += &format!(" inst={i}");
    }
    let v = song.vel.get(role).copied().unwrap_or_else(|| line_vel(song, ri, terms));
    s + &v.param()
}

/// The program text.
pub fn emit(song: &Song) -> String {
    let mut out = String::from("#! beatscript 2\n");
    for h in &song.header {
        out += &format!("# {h}\n");
    }
    if song.tempo_lines.is_empty() {
        out += &format!("tempo {}\n", tempo_text(song.bpm));
    } else {
        for l in &song.tempo_lines {
            out += l;
            out += "\n";
        }
    }
    for l in &song.top {
        out += l;
        out += "\n";
    }
    let mut order: Vec<usize> = (0..song.roles.len()).collect();
    order.sort_by_key(|i| role_rank(&song.roles[*i]));
    let seg = song.seg;

    // One section, every part one bar: the plain form (no section), as a loop would be written.
    if seg.defs.len() == 1 && seg.sections.len() == 1 && seg.defs[0].parts.iter().all(|p| p.0 == 1) {
        let def = &seg.defs[0];
        for deck in ["A", "B"] {
            let parts: Vec<String> = order
                .iter()
                .filter(|ri| place_flipped(&song.roles[**ri], song.flip.contains(&song.roles[**ri])).0 == deck && def.parts[**ri].1[0] != REST && !song.muted(**ri))
                .map(|ri| {
                    let t = def.parts[*ri].1[0];
                    format!("{} {}{}", place_flipped(&song.roles[*ri], song.flip.contains(&song.roles[*ri])).1, song.patterns[*ri][t as usize].text, params(song, *ri, &[t]))
                })
                .collect();
            if !parts.is_empty() {
                out += &format!("deck {deck}: {}\n", parts.join(" | "));
            }
        }
        for l in song.sec_lines.get(&0).into_iter().flatten() {
            out += l;
            out += "\n";
        }
        out += &format!("end at bar {}\n", song.bars);
        return out;
    }

    // Lets: every drum or note pattern a section uses, named by role and order of first use.
    let mut names: BTreeMap<(usize, u32), String> = BTreeMap::new();
    let mut lets: Vec<String> = Vec::new();
    let mut count: BTreeMap<String, usize> = BTreeMap::new();
    let mut need_rest = false;
    for &(_, _, d) in &seg.sections {
        let def = &seg.defs[d];
        for &ri in &order {
            let role = &song.roles[ri];
            let (per, terms) = &def.parts[ri];
            if terms.iter().all(|t| *t == REST) || song.muted(ri) {
                continue;
            }
            for t in terms.iter().take(*per) {
                if *t == REST {
                    if role != "harmony" {
                        need_rest = true;
                    }
                    continue;
                }
                if role == "harmony" || names.contains_key(&(ri, *t)) {
                    continue;
                }
                let k = count.entry(role.clone()).or_insert(0);
                *k += 1;
                let name = format!("{role}_{k}");
                lets.push(format!("let {name} = {}", song.patterns[ri][*t as usize].text));
                names.insert((ri, *t), name);
            }
        }
    }
    if need_rest {
        lets.push(format!("let rst = {}", vec!["~"; 16].join(" ")));
    }
    if !lets.is_empty() {
        out += "\n";
        for l in &lets {
            out += l;
            out += "\n";
        }
    }
    let term = |ri: usize, t: u32| -> String {
        if song.roles[ri] == "harmony" {
            if t == REST {
                "~".into()
            } else {
                song.patterns[ri][t as usize].text.clone()
            }
        } else if t == REST {
            "rst".into()
        } else {
            names[&(ri, t)].clone()
        }
    };
    for (d, def) in seg.defs.iter().enumerate() {
        out += &format!("\nsection {} {} bars {{\n", section_name(d), def.bars);
        let mut wrote = false;
        for deck in ["A", "B"] {
            let parts: Vec<String> = order
                .iter()
                .filter(|ri| place_flipped(&song.roles[**ri], song.flip.contains(&song.roles[**ri])).0 == deck)
                .filter(|ri| def.parts[**ri].1.iter().any(|t| *t != REST) && !song.muted(**ri))
                .map(|ri| {
                    let (per, terms) = &def.parts[*ri];
                    let ts: Vec<String> = terms.iter().take(*per).map(|t| term(*ri, *t)).collect();
                    let pat = if ts.len() == 1 { ts[0].clone() } else { format!("<{}>", ts.join(" ")) };
                    format!("{} {pat}{}", place_flipped(&song.roles[*ri], song.flip.contains(&song.roles[*ri])).1, params(song, *ri, &terms[..*per]))
                })
                .collect();
            if !parts.is_empty() {
                out += &format!("  deck {deck}: {}\n", parts.join(" | "));
                wrote = true;
            }
        }
        for l in song.sec_lines.get(&d).into_iter().flatten() {
            out += &format!("  {l}\n");
        }
        if !wrote {
            // a silent section still needs a line; `rst` is a part that never plays
            if !need_rest {
                out += &format!("  deck A: kick {}\n", vec!["~"; 16].join(" "));
            } else {
                out += "  deck A: kick rst\n";
            }
        }
        out += "}\n";
    }
    out += &format!("\narrange {}\n", seg.sections.iter().map(|s| section_name(s.2)).collect::<Vec<_>>().join(" "));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::structure::SectionDef;

    #[test]
    fn names() {
        assert_eq!(section_name(0), "sec_a");
        assert_eq!(section_name(25), "sec_z");
        assert_eq!(section_name(26), "sec_aa");
    }

    #[test]
    fn writes_sections_lets_and_arrange() {
        let seg = Segmentation {
            sections: vec![(0, 2, 0), (2, 6, 1), (6, 8, 0)],
            defs: vec![
                SectionDef { bars: 2, parts: vec![(1, vec![0]), (1, vec![REST]), (1, vec![REST])] },
                SectionDef { bars: 4, parts: vec![(1, vec![0]), (2, vec![0, 1]), (2, vec![0, REST])] },
            ],
            mismatches: vec![0, 0, 0],
            cost: 0.0,
        };
        let p = |t: &str| Pattern { text: t.into(), vel: Vel::Default };
        let mut song = Song::new(
            124.0,
            vec!["kick".into(), "bass".into(), "harmony".into()],
            [("bass".to_string(), "sub-bass".to_string()), ("harmony".to_string(), "warm-pad".to_string())].into_iter().collect(),
            Default::default(),
            vec![vec![p("x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ x ~ ~ ~")], vec![p("a2 ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~"), p("c3 ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~")], vec![p("chord(am)")]],
            &seg,
            8,
        );
        song.header = vec!["hello".into()];
        let t = emit(&song);
        assert!(t.starts_with("#! beatscript 2\n# hello\ntempo 124\n"), "{t}");
        assert!(t.contains("let kick_1 = x ~ ~ ~ x"), "{t}");
        assert!(t.contains("let bass_2 = c3"), "{t}");
        assert!(t.contains("section sec_a 2 bars {\n  deck A: kick kick_1\n}"), "{t}");
        assert!(t.contains("  deck B: bass <bass_1 bass_2> inst=sub-bass | harmony <chord(am) ~> inst=warm-pad\n"), "{t}");
        assert!(t.ends_with("arrange sec_a sec_b sec_a\n"), "{t}");

        // the sound fit's lines and velocities; a part left out
        song.top = vec!["deck B: low 0.6".into()];
        song.sec_lines.insert(1, vec!["deck A: level 0.7".into()]);
        song.vel.insert("kick".into(), Vel::Fixed(90));
        song.inst.insert("kick".into(), "drums-808".into());
        let t = emit(&song);
        assert!(t.contains("tempo 124\ndeck B: low 0.6\n"), "{t}");
        assert!(t.contains("deck A: kick kick_1 inst=drums-808 vel=90\n"), "{t}");
        assert!(t.contains("inst=warm-pad\n  deck A: level 0.7\n}"), "{t}");
        let only = song.only(&["kick".to_string()]);
        let t = emit(&only);
        assert!(!t.contains("bass") && !t.contains("chord"), "{t}");
    }
}
