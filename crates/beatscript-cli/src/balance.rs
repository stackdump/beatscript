//! Balance: a mix against its genre's targets (docs/beatscript/polish.md, "Balance"). The targets are djrust's
//! `fx::master_targets`, **the same table the auto master corrects toward**, so there is one place to edit them.
//!
//! What is measured, before the auto master and after it (so a mix the master props up still says so):
//!
//! - the six bands, dB relative to the mix's own RMS;
//! - `width`, and `sub_width`, the same measure of what is under 120 Hz;
//! - the loudness step from each section to the next;
//! - the bass over the kick (LU), both as they sit in the mix: the whole program renders with every other part's lanes down, so
//!   the engine's own balancing is the mix's. (A part soloed as a program of its own is levelled anew: that is `parts[].lufs`.)
//!
//! The genre is the caller's, or the program's (`master: auto techno`, the `#! genre:` header, `arrange from gen@7 techno`).
//! With none, the broad targets apply and the answer says so.

use std::collections::{BTreeMap, BTreeSet};

use djengine::fx::master_targets::{self as targets, Targets};
use djengine::json::{JsonObject, JsonValue};
use djlive::compile::{AutoMaster, Compiled};

use crate::mix::{band_hz, Warning, BANDS};

/// The targets a mix is held to, and why these.
#[derive(Clone, Debug, PartialEq)]
pub struct Genre {
    pub name: Option<&'static str>,
    /// Where the name came from, in words.
    pub from: String,
}

impl Genre {
    pub fn targets(&self) -> Targets {
        targets::targets(self.name)
    }
}

/// The genre of a program: what the caller `asked`, else what the program says. A word that is no known genre is not guessed at.
pub fn genre_of(c: &Compiled, text: &str, asked: Option<&str>) -> Genre {
    let known = |word: &str, from: &str| match targets::genre(word) {
        Some(g) => Genre { name: Some(g.name), from: from.to_string() },
        None => Genre { name: None, from: format!("none: {from} says `{word}`, which has no targets; the broad ones are used") },
    };
    if let Some(g) = asked.map(str::trim).filter(|g| !g.is_empty()) {
        return known(g, "the caller");
    }
    if let AutoMaster::On { word, written: true } = c.auto_master() {
        if word != "on" {
            return known(&word, "the program's `master: auto` line");
        }
    }
    let header = text.lines().map(str::trim).take_while(|l| l.is_empty() || l.starts_with('#')).find_map(|l| l.strip_prefix("#!")?.trim().strip_prefix("genre:"));
    if let Some(g) = header.map(str::trim).filter(|g| !g.is_empty()) {
        return known(g, "the program's `#! genre:` header");
    }
    // the whole song of a generator call
    let call = text.lines().find_map(|l| l.trim().strip_prefix("arrange from gen@")?.split_whitespace().nth(1));
    if let Some(g) = call {
        return known(g, "the program's `gen` call");
    }
    Genre { name: None, from: "none: neither the caller nor the program names a genre, so the broad targets are used (`master: auto GENRE` or `genre` names one)".into() }
}

/// The share of the side in what is under [`targets::MONO_BELOW_HZ`] (24 dB an octave).
pub struct LowWidth {
    a: [f64; 2],
    b: f64,
    /// Mid and side, two sections each.
    s: [[[f64; 2]; 2]; 2],
    sums: [f64; 2],
}

impl LowWidth {
    pub fn new(sr: f64) -> LowWidth {
        let w = 2.0 * std::f64::consts::PI * targets::MONO_BELOW_HZ / sr;
        let al = w.sin() * std::f64::consts::FRAC_1_SQRT_2;
        let d = 1.0 + al;
        LowWidth { a: [-2.0 * w.cos() / d, (1.0 - al) / d], b: 0.5 * (1.0 - w.cos()) / d, s: Default::default(), sums: [0.0; 2] }
    }

    pub fn push(&mut self, l: &[f32], r: &[f32]) {
        for (l, r) in l.iter().zip(r) {
            let (l, r) = (f64::from(*l), f64::from(*r));
            for (ch, x) in [(l + r) * 0.5, (l - r) * 0.5].into_iter().enumerate() {
                let mut x = x;
                for s in &mut self.s[ch] {
                    let y = self.b * x + s[0];
                    s[0] = 2.0 * self.b * x - self.a[0] * y + s[1];
                    s[1] = self.b * x - self.a[1] * y;
                    x = y;
                }
                self.sums[ch] += x * x;
            }
        }
    }

    pub fn share(&self) -> Option<f64> {
        let t = self.sums[0] + self.sums[1];
        (t > 1e-9).then(|| self.sums[1] / t)
    }
}

/// A section as heard: its name and its loudness.
pub type Section = (String, Option<f64>);

/// What a mix measures.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Measures {
    pub lufs: Option<f64>,
    pub bands: [Option<f64>; 6],
    pub width: Option<f64>,
    pub sub_width: Option<f64>,
    pub sections: Vec<Section>,
    /// LU. The parts are measured once, before the master.
    pub bass_to_kick: Option<f64>,
}

/// One thing outside its target: a stable id, the value, how far outside (over 0 too much, under 0 too little).
#[derive(Clone, Debug, PartialEq)]
pub struct Miss {
    pub id: String,
    pub value: f64,
    pub by: f64,
}

/// The steps from section to section, LU (over 0: louder), between the sections that sound.
pub fn steps(sections: &[Section]) -> Vec<(String, String, f64)> {
    let heard: Vec<(&str, f64)> = sections.iter().filter_map(|(n, l)| Some((n.as_str(), (*l)?))).collect();
    heard.windows(2).map(|w| (w[0].0.to_string(), w[1].0.to_string(), w[1].1 - w[0].1)).collect()
}

fn beyond(v: f64, lo: f64, hi: f64) -> f64 {
    if v > hi {
        v - hi
    } else if v < lo {
        v - lo
    } else {
        0.0
    }
}

/// A target this far under the mix says the band is empty in that genre: too little there is no miss ([`misses`]).
const EMPTY_BAND_DB: f64 = -25.0;

/// What is outside `t`, in the order to fix it: bass and kick, tone (the worst band first), sections (the largest step first),
/// width.
pub fn misses(m: &Measures, t: &Targets) -> Vec<Miss> {
    let mut out = Vec::new();
    // (what is reported to a tenth is judged to a tenth)
    let tenth = |x: f64| (x * 10.0).round() / 10.0;
    let mut add = |id: String, value: f64, by: f64| {
        if by != 0.0 {
            out.push(Miss { id, value, by });
        }
    };
    if let Some(v) = m.bass_to_kick.map(tenth) {
        add("bass_to_kick".into(), v, beyond(v, t.bass_to_kick.0, t.bass_to_kick.1));
    }
    let mut tone: Vec<(usize, f64, f64)> = m.bands.iter().enumerate().filter_map(|(b, v)| v.map(tenth).map(|v| (b, v, t.outside(b, v)))).collect();
    tone.sort_by(|a, b| b.2.abs().total_cmp(&a.2.abs()));
    for (b, v, by) in tone {
        // a band the genre has nothing in (ambient's sub, 28 dB under the mix): less of it is not heard
        if by < 0.0 && t.bands[b] <= EMPTY_BAND_DB {
            continue;
        }
        add(format!("tone:{}", BANDS[b].0), v, by);
    }
    let mut st = steps(&m.sections);
    st.sort_by(|a, b| b.2.abs().total_cmp(&a.2.abs()));
    let mut seen = BTreeSet::new();
    for (a, b, d) in st {
        let d = tenth(d);
        let id = format!("step:{a}>{b}");
        if seen.insert(id.clone()) {
            add(id, d, beyond(d, -t.section_step, t.section_step));
        }
    }
    if let Some(v) = m.width {
        add("width".into(), v, beyond(v, 0.0, t.width_max));
    }
    if let Some(v) = m.sub_width {
        add("width:sub".into(), v, beyond(v, 0.0, t.sub_width_max));
    }
    out
}

fn n1(x: f64) -> JsonValue {
    JsonValue::Number((x * 10.0).round() / 10.0)
}
fn n2(x: f64) -> JsonValue {
    JsonValue::Number((x * 100.0).round() / 100.0)
}
fn opt(x: Option<f64>, f: fn(f64) -> JsonValue) -> JsonValue {
    x.map_or(JsonValue::Null, f)
}

fn targets_json(t: &Targets) -> JsonValue {
    let range = |a: f64, b: f64| JsonValue::Array(vec![n1(a), n1(b)]);
    let mut bands = JsonObject::new();
    for (b, (name, ..)) in BANDS.iter().enumerate() {
        bands.set(*name, range(t.bands[b] - t.tolerance[b], t.bands[b] + t.tolerance[b]));
    }
    let mut o = JsonObject::new();
    o.set("bands", JsonValue::Object(bands));
    o.set("bass_to_kick", range(t.bass_to_kick.0, t.bass_to_kick.1));
    o.set("section_step_max", n1(t.section_step));
    o.set("width_max", n2(t.width_max));
    o.set("sub_width_max", n2(t.sub_width_max));
    JsonValue::Object(o)
}

fn measures_json(m: &Measures, t: &Targets) -> JsonValue {
    let mut o = JsonObject::new();
    o.set("lufs", opt(m.lufs, n1));
    o.set("bands", crate::mix::bands_json(&m.bands));
    o.set("bass_to_kick", opt(m.bass_to_kick, n1));
    let worst = steps(&m.sections).into_iter().max_by(|a, b| a.2.abs().total_cmp(&b.2.abs()));
    o.set(
        "largest_step",
        worst.map_or(JsonValue::Null, |(a, b, d)| {
            let mut s = JsonObject::new();
            s.set("from", JsonValue::str(a));
            s.set("to", JsonValue::str(b));
            s.set("lu", n1(d));
            JsonValue::Object(s)
        }),
    );
    o.set("width", opt(m.width, n2));
    o.set("sub_width", opt(m.sub_width, n2));
    o.set("outside", JsonValue::Array(misses(m, t).into_iter().map(|x| JsonValue::str(x.id)).collect()));
    JsonValue::Object(o)
}

/// The answer's `balance`.
pub fn json(g: &Genre, before: &Measures, after: &Measures) -> JsonValue {
    let t = g.targets();
    let mut o = JsonObject::new();
    o.set("genre", g.name.map_or(JsonValue::Null, JsonValue::str));
    o.set("genre_from", JsonValue::str(g.from.clone()));
    o.set("profile", JsonValue::str(t.profile));
    o.set("targets", targets_json(&t));
    o.set("before_auto_master", measures_json(before, &t));
    o.set("after_auto_master", measures_json(after, &t));
    JsonValue::Object(o)
}

/// What the warnings' lines need to know of the program.
pub struct Facts<'a> {
    /// The deck each band is loudest on.
    pub loudest: [Option<&'a str>; 6],
    /// How many parts a deck has.
    pub roles: &'a dyn Fn(&str) -> usize,
    /// Each section's deck levels.
    pub levels: BTreeMap<String, BTreeMap<String, f64>>,
    /// The decks the kick and the bass are on.
    pub kick: Option<&'a str>,
    pub bass: Option<&'a str>,
}

/// The warnings: what of the mix itself, before the auto master, is outside its targets, and the line that fixes it. At most
/// two bands and two steps are named (`balance` has them all). `applied`: the auto master is on, so say what it leaves.
pub fn warnings(before: &Measures, after: &Measures, g: &Genre, applied: bool, f: &Facts) -> Vec<Warning> {
    let t = g.targets();
    let who = g.name.map_or("the broad targets".to_string(), |n| format!("the {n} targets"));
    let left = misses(after, &t);
    let end = |id: &str| -> String {
        if !applied || id == "bass_to_kick" {
            return String::new();
        }
        match left.iter().find(|m| m.id == id) {
            Some(m) if id.starts_with("width") => format!(" (after the auto master it is still {:.2})", m.value),
            Some(m) => format!(" (the auto master leaves it {:.1} dB out)", m.by.abs()),
            None => " (the auto master brings it inside; the mix is better fixed here)".into(),
        }
    };
    let num = |x: f64| JsonValue::Number(x).js_stringified();
    let (mut tones, mut jumps) = (0, 0);
    let mut out = Vec::new();
    for m in misses(before, &t) {
        let more = m.by > 0.0;
        let words = if m.id == "bass_to_kick" {
            let (Some(kick), Some(bass)) = (f.kick, f.bass) else { continue };
            let by = m.by.abs().ceil();
            let what = if more { "over" } else { "under" };
            let fix = if kick == bass || (f.roles)(bass) > 1 {
                format!("{} the bass's `vel=` on deck {bass}, or `mix {{ {bass} eq low {}{} }}`", if more { "lower" } else { "raise" }, if more { "-" } else { "" }, num(by))
            } else {
                format!("`deck {bass}: trim {}{}db`", if more { "-" } else { "+" }, num(by))
            };
            format!("the bass is {:.1} LU {what} the kick, outside {who} ({} to {} LU): {fix}", m.value.abs(), num(t.bass_to_kick.0), num(t.bass_to_kick.1))
        } else if let Some(name) = m.id.strip_prefix("tone:") {
            tones += 1;
            let Some(b) = BANDS.iter().position(|x| x.0 == name).filter(|_| tones <= 2) else { continue };
            let eq = ["low", "low", "mid", "mid", "high", "high"][b];
            let fix = match f.loudest[b] {
                Some(d) => {
                    let wide = if (f.roles)(d) > 1 { format!(" (on all of deck {d}, where most of it is)") } else { String::new() };
                    format!("`mix {{ {d} eq {eq} {}{} }}`{wide}, or the `vel=` of the part that makes it", if more { "-" } else { "" }, num(m.by.abs().ceil().min(12.0)))
                }
                None => format!("{} the parts in that range", if more { "lower" } else { "raise" }),
            };
            format!("the mix has {} {} ({name}) for {who}: {:.1} dB against its own level, {:.1} dB outside: {fix}", if more { "too much" } else { "too little" }, band_hz(b), m.value, m.by.abs())
        } else if let Some((a, b)) = m.id.strip_prefix("step:").and_then(|s| s.split_once('>')) {
            jumps += 1;
            if jumps > 2 {
                continue;
            }
            // turn the louder one down: a fader has room below it, not always above
            let loud = if more { b } else { a };
            let k = 10f64.powf(-m.by.abs() / 20.0);
            let lines = f.levels.get(loud).filter(|l| !l.is_empty()).map_or_else(
                || "lower its decks' `level`".to_string(),
                |l| l.iter().map(|(d, v)| format!("`deck {d}: level {}`", num((v * k * 100.0).round() / 100.0))).collect::<Vec<_>>().join(" and "),
            );
            format!("section {b} is {:.1} LU {} than {a}, over the {} LU step of {who}: in {loud}, {lines}, or give the quieter one another part", m.value.abs(), if more { "louder" } else { "quieter" }, num(t.section_step))
        } else if m.id == "width" {
            format!("the mix is wide ({:.2}, {who} go to {:.2}): try a narrower voice (`inst=`) for the widest part, or take a `jux` out", m.value, t.width_max)
        } else {
            format!("what is under {} Hz is wide ({:.2}, {who} go to {:.2}): give the bass a mono voice (`inst=sub-bass`)", targets::MONO_BELOW_HZ, m.value, t.sub_width_max)
        };
        out.push((format!("balance:{}", m.id), words + &end(&m.id)));
    }
    out
}

/// The answer's `auto_master`: whether it was on in what was measured, which one, and what it did.
pub fn auto_json(a: &AutoMaster, gain: Option<(f64, f64)>, glue: f64) -> JsonValue {
    let mut o = JsonObject::new();
    let on = matches!(a, AutoMaster::On { .. });
    o.set("applied", JsonValue::Bool(on));
    o.set(
        "why",
        JsonValue::str(match a {
            AutoMaster::On { written: true, .. } => "the program's `master: auto` line",
            AutoMaster::On { .. } => "the default: the program sets no master of its own",
            AutoMaster::Off => "`master: auto off`",
            AutoMaster::Own => "the program sets its own master, which is left as written",
        }),
    );
    o.set("genre", if on && a.word() != "on" { JsonValue::str(a.word()) } else { JsonValue::Null });
    o.set("version", JsonValue::str(djengine::fx::master_auto::AUTO_VERSION));
    if on {
        let (lo, hi) = gain.unwrap_or((0.0, 0.0));
        o.set("gain_db", JsonValue::Array(vec![n1(lo), n1(hi)]));
        o.set("glue_max_db", n1(glue));
    }
    JsonValue::Object(o)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at_target(t: &Targets) -> Measures {
        Measures { lufs: Some(-14.0), bands: t.bands.map(Some), width: Some(0.05), sub_width: Some(0.0), sections: vec![("a".into(), Some(-14.0)), ("b".into(), Some(-10.0))], bass_to_kick: Some(0.0) }
    }

    fn program(lines: &str) -> (Compiled, String) {
        let text = format!("#! beatscript 2\n{lines}");
        (djlive::compile::check(&text).compiled.unwrap_or_else(|| panic!("{text}")), text)
    }

    /// The table the master corrects toward is the one that is judged with.
    #[test]
    fn the_targets_are_the_auto_masters() {
        let t = Genre { name: Some("acid"), from: String::new() }.targets();
        assert_eq!(t, djengine::fx::master_targets::genre("acid").unwrap().targets);
        assert!(misses(&at_target(&t), &t).is_empty());
    }

    #[test]
    fn a_miss_says_which_way_and_how_far() {
        let t = targets::targets(Some("techno"));
        let mut m = at_target(&t);
        m.bands[3] = Some(t.bands[3] + t.tolerance[3] + 2.0);
        m.bands[5] = Some(t.bands[5] - t.tolerance[5] - 3.0);
        m.sections = vec![("drop".into(), Some(-10.0)), ("gap".into(), None), ("break".into(), Some(-18.0))];
        m.sub_width = Some(0.2);
        m.bass_to_kick = Some(9.0);
        let got = misses(&m, &t);
        assert_eq!(got.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), ["bass_to_kick", "tone:high", "tone:mid", "step:drop>break", "width:sub"]);
        assert!((got[1].by + 3.0).abs() < 1e-9 && (got[2].by - 2.0).abs() < 1e-9 && (got[3].by + 2.0).abs() < 1e-9, "{got:?}");
    }

    #[test]
    fn less_of_an_empty_band_is_no_miss() {
        let t = targets::targets(Some("ambient"));
        let mut m = at_target(&t);
        m.bands[0] = Some(-60.0);
        assert!(misses(&m, &t).is_empty(), "ambient has no sub to miss");
        m.bands[0] = Some(-5.0);
        assert_eq!(misses(&m, &t)[0].id, "tone:sub", "too much of it is one");
    }

    #[test]
    fn a_genre_is_said_never_guessed() {
        const D: &str = "tempo 120\ndeck A: kick x ~ x ~\n";
        let of = |l: &str, asked: Option<&str>| {
            let (c, t) = program(l);
            genre_of(&c, &t, asked)
        };
        assert_eq!(of(D, Some("Acid")).name, Some("acid"));
        assert_eq!(of(&format!("{D}master: auto techno\n"), None).name, Some("techno"));
        assert_eq!(of(&format!("#! genre: house\n{D}"), None).name, Some("house"));
        assert_eq!(of(&format!("#! genre: house\n{D}master: auto techno\n"), Some("dnb")).name, Some("dnb"), "the caller's word first");
        for (g, says) in [(of(D, None), "broad"), (of(D, Some("polka")), "polka"), (of(&format!("#! genre: polka\n{D}"), None), "polka")] {
            assert!(g.name.is_none() && g.from.contains(says), "{g:?}");
            assert_eq!(g.targets().profile, "broad");
        }
    }

    #[test]
    fn every_warning_has_a_line_and_says_what_the_master_leaves() {
        let g = Genre { name: Some("techno"), from: String::new() };
        let t = g.targets();
        let mut m = at_target(&t);
        m.bands[3] = Some(t.bands[3] + t.tolerance[3] + 2.0);
        m.sections = vec![("drop".into(), Some(-10.0)), ("break".into(), Some(-18.0))];
        m.bass_to_kick = Some(-8.0);
        let after = at_target(&t);
        let roles = |_: &str| 1usize;
        let f = Facts { loudest: [Some("B"); 6], roles: &roles, levels: BTreeMap::from([("drop".to_string(), BTreeMap::from([("A".to_string(), 1.0)]))]), kick: Some("A"), bass: Some("B") };
        let w = warnings(&m, &after, &g, true, &f);
        assert_eq!(w.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["balance:bass_to_kick", "balance:tone:mid", "balance:step:drop>break"]);
        assert!(w[0].1.contains("`deck B: trim +3db`") && w[1].1.contains("`mix { B eq mid -2 }`") && w[2].1.contains("in drop, `deck A: level 0.79`"), "{w:?}");
        assert!(w[1].1.contains("brings it inside"), "{w:?}");
        assert!(!warnings(&m, &m, &g, false, &f)[1].1.contains("auto master"));
        // the lines are BeatScript
        for l in ["deck B: trim +3db", "mix { B eq mid -2 }", "deck A: level 0.79"] {
            program(&format!("tempo 120\ndeck A: kick x ~ x ~\ndeck B: bass a1 ~\n{l}\n"));
        }
    }

    #[test]
    fn the_low_end_is_measured_on_its_own() {
        let sr = 22_050.0;
        let tone = |hz: f64, ph: f64| (0..22_050).map(|i| ((i as f64 / sr * hz * std::f64::consts::TAU + ph).sin() * 0.3) as f32).collect::<Vec<f32>>();
        let mut m = LowWidth::new(sr);
        m.push(&tone(60.0, 0.0), &tone(60.0, 0.0));
        assert!(m.share().unwrap() < 1e-6);
        let mut w = LowWidth::new(sr);
        w.push(&tone(60.0, 0.0), &tone(60.0, 1.6));
        assert!(w.share().unwrap() > 0.4);
        // a wide hat over a mono bass leaves it mono
        let mut h = LowWidth::new(sr);
        let add = |a: Vec<f32>, b: Vec<f32>| a.iter().zip(&b).map(|(x, y)| x + y).collect::<Vec<f32>>();
        h.push(&add(tone(60.0, 0.0), tone(5000.0, 0.0)), &add(tone(60.0, 0.0), tone(5000.0, 3.1)));
        assert!(h.share().unwrap() < 1e-3);
    }
}
