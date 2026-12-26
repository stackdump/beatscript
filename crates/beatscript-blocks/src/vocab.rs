//! The words of the language the pieces need: roles, param names, shapes, keys, and what a field's picker offers
//! (voices and kits from the instrument catalogue, notes and numerals from the key).

use crate::api::FieldKind;

/// The drum roles (the grammar's comment on `role`: "a hit plays the drum's note"); the rest are tonal.
pub const DRUMS: &[&str] = &["kick", "snare", "hihat", "clap"];

// The fixed words come from the grammar (src/generated.rs ALTERNATIONS, through src/catalogue.rs), not from a list here.

/// The roles: `role`.
pub fn roles() -> &'static [&'static str] {
    crate::catalogue::bare("role")
}
/// The param names (but `voice-lead`, which the grammar spells in `param`): `pname`.
pub fn pnames() -> &'static [&'static str] {
    crate::catalogue::bare("pname")
}
/// The shapes that are one word: `shape` (`step N` is the other).
pub fn shapes() -> &'static [&'static str] {
    crate::catalogue::bare("shape")
}
/// Actions that take a change (`reverb 0.3`, `level 0 -> 0.9 over 32 bars`): the two groups of `action`.
pub fn change_actions() -> Vec<&'static str> {
    ["action#delay", "action#level"].iter().flat_map(|id| crate::catalogue::bare(id).iter().copied()).collect()
}
/// Actions with no value: the one-word alternatives of `action`.
pub fn bare_actions() -> &'static [&'static str] {
    crate::catalogue::bare("action")
}

/// Actions whose word is told something past the two groups of [`change_actions`] and `filter` (`trim 2.5db`, `comp on`,
/// `resonator a2 0.45`, `tape 0.2`, `mute drums`): the longer alternatives of `action`, whatever the grammar has.
pub fn is_told_action(w: &str) -> bool {
    w != "filter" && (crate::catalogue::lead("action").contains(&w) || ["action#tape", "action#mute"].iter().any(|id| crate::catalogue::bare(id).contains(&w)))
}

/// Words a def may not be called (a line that starts with one is something else).
pub fn is_reserved(w: &str) -> bool {
    matches!(
        w,
        "tempo" | "swing" | "key" | "deck" | "master" | "control" | "let" | "def" | "repeat" | "section" | "arrange" | "start" | "launch" | "import" | "end" | "loop" | "evolve" | "wire" | "assert" | "sample" | "cue" | "use" | "set" | "station" | "sing" | "do" | "duck" | "mix" | "macro" | "move" | "swap" | "queue" | "crossfader"
    )
}

pub fn is_name(s: &str) -> bool {
    let mut c = s.chars();
    matches!(c.next(), Some(ch) if ch.is_ascii_alphabetic() || ch == '_') && s.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
}

pub fn is_deck(s: &str) -> bool {
    s == "A" || s == "B" || (s.starts_with('$') && is_name(&s[1..]))
}

pub fn is_param(tok: &str) -> bool {
    if tok == "voice-lead" {
        return true;
    }
    match tok.split_once('=') {
        Some((n, v)) => pnames().contains(&n) && !v.is_empty() && !v.contains(['(', '[', '<', ' ']),
        None => false,
    }
}

pub fn is_timing(s: &str) -> bool {
    let w: Vec<&str> = s.split(' ').collect();
    matches!(w.first(), Some(&"every" | &"on" | &"at" | &"after" | &"before" | &"for")) && !s.contains(':')
}

/// The statement nonterminal a line that starts with `word` is (for a raw piece).
pub fn statement_nt(word: &str) -> &'static str {
    match word {
        "tempo" | "swing" | "key" => "setting",
        "let" => "let",
        "def" => "def",
        "repeat" => "repeat",
        "section" => "section",
        "arrange" => "statement",
        "start" => "start",
        "launch" => "launch",
        "import" => "import",
        "end" => "end",
        "loop" => "statement",
        "evolve" => "evolve",
        "wire" => "wire",
        "assert" => "assert",
        "sample" => "sample",
        "cue" => "cue",
        "use" => "use",
        "set" => "set",
        "album" => "album",
        "station" => "station",
        _ => "headed",
    }
}

/// The keys a `key` picker offers: every tonic, major and minor.
pub fn keys() -> Vec<String> {
    const T: [&str; 12] = ["c", "c#", "d", "d#", "e", "f", "f#", "g", "g#", "a", "a#", "b"];
    let mut out: Vec<String> = Vec::new();
    for t in T {
        out.push(t.to_string());
        out.push(format!("{t}m"));
    }
    out
}

/// The voices and kits the host knows (`catalogue::set_host`), else the engine's.
pub fn voices() -> Vec<String> {
    crate::catalogue::voices()
}

pub fn kits() -> Vec<String> {
    crate::catalogue::kits()
}

/// What a param's value field is.
pub fn param_field(name: &str, _role: &str) -> FieldKind {
    match name {
        "inst" | "kit" => FieldKind::Choice { options: crate::catalogue::param_source(name).unwrap_or_default() },
        "voice-lead" => FieldKind::Choice { options: crate::catalogue::words("param#on") },
        "route" | "sound" | "gain" | "exciter" => FieldKind::Text,
        _ => FieldKind::Number,
    }
}

/// What an atom's field offers: for a drum part a hit or a rest; for a tonal part also the degrees and the Roman
/// numerals (the key's notes are added where the key is known: [`atom_options`]).
pub fn atom_field(role: &str) -> FieldKind {
    FieldKind::Choice { options: atom_options(role, None) }
}

pub fn atom_options(role: &str, key: Option<&str>) -> Vec<String> {
    let mut out: Vec<String> = vec!["x".into(), "~".into()];
    if DRUMS.contains(&role) {
        out.push("x!".into());
        return out;
    }
    for d in 1..=7 {
        out.push(d.to_string());
    }
    let minor = key.is_some_and(|k| k.ends_with('m') || k.contains(":minor"));
    let numerals: &[&str] = if minor { &["i", "ii°", "III", "iv", "v", "VI", "VII"] } else { &["I", "ii", "iii", "IV", "V", "vi", "vii°"] };
    out.extend(numerals.iter().map(|s| s.to_string()));
    if let Some(k) = key.and_then(djlive::music::Key::parse) {
        let oct = djlive::music::role_octave(role);
        const SHARP: [&str; 12] = ["c", "c#", "d", "d#", "e", "f", "f#", "g", "g#", "a", "a#", "b"];
        for o in [oct - 1, oct, oct + 1] {
            for deg in 1..=k.intervals().len() as u32 {
                let m = k.degree(deg, o);
                let name = format!("{}{}", SHARP[(m.rem_euclid(12)) as usize], m.div_euclid(12) - 1);
                if !out.contains(&name) {
                    out.push(name);
                }
            }
        }
    }
    out
}

/// What each of `options` (from [`atom_options`]) is called in a picker, one for each: `x` is "hit" (a tonal part's: the key's
/// root), `3` is "degree 3" with the note it is in the key, a numeral is a chord.
pub fn atom_labels(role: &str, key: Option<&str>, options: &[String]) -> Vec<String> {
    let tonal = !DRUMS.contains(&role);
    let k = key.and_then(djlive::music::Key::parse);
    const SHARP: [&str; 12] = ["c", "c#", "d", "d#", "e", "f", "f#", "g", "g#", "a", "a#", "b"];
    let oct = djlive::music::role_octave(role);
    options
        .iter()
        .map(|o| match o.as_str() {
            "x" if tonal => format!("x  hit (the key's root{})", k.as_ref().map(|k| format!(": {}", note_name(SHARP, k.degree(1, oct)))).unwrap_or_default()),
            "x" => "x  hit".into(),
            "x!" => "x!  accented hit".into(),
            "~" => "~  rest".into(),
            d if tonal && d.len() == 1 && d.chars().all(|c| c.is_ascii_digit()) => {
                let n: u32 = d.parse().unwrap_or(1);
                match &k {
                    Some(k) => format!("{d}  degree {d}: {}", note_name(SHARP, k.degree(n, oct))),
                    None => format!("{d}  degree {d}"),
                }
            }
            n if tonal && crate::build::is_roman(n) => format!("{n}  chord {n}"),
            n => n.to_string(),
        })
        .collect()
}

fn note_name(sharp: [&str; 12], m: i32) -> String {
    format!("{}{}", sharp[(m.rem_euclid(12)) as usize], m.div_euclid(12) - 1)
}

/// A field's value spelled the canonical way: pitch words lower case with sharps (`Bb4` is `a#4`).
pub fn canonical_value(nt: &str, v: &str) -> String {
    let v = v.trim();
    match nt {
        "atom" | "KEY" | "arg" => v.split(' ').map(djlive::music::canonical_pitch_word).collect::<Vec<_>>().join(" "),
        _ => v.to_string(),
    }
}
