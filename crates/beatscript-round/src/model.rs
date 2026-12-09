//! The slice of BeatScript one bar of a recovery is written in: drum parts on deck A, monophonic tonal parts
//! (`bass` and `melody` on deck B, a vocal stand-in `melody` on deck A), and a chord pad on deck B; one bar of 16
//! steps repeated to `end at bar N`. A whole track is several of these bars put in sections (`song`).

use std::collections::BTreeMap;

pub const STEPS: usize = 16;
pub const DRUMS: [&str; 4] = ["kick", "snare", "hihat", "clap"];
/// The monophonic roles, in the order they are written.
pub const MONOS: [&str; 3] = ["bass", "lead", "vox"];

/// Where a role is written: its deck and the part name in the language.
/// Roles that may be moved to the other deck (`State::flip`). A deck is not just a sum of its parts: parts on one deck
/// share its limiter (a kick and a bass on deck A peak at the kick's level, on two decks they add), so the deck is
/// heard where parts overlap. `vox` and `lead` are both written `melody`, so they stay put.
pub const FLIPPABLE: [&str; 2] = ["bass", "harmony"];

pub fn place(role: &str) -> (&'static str, &'static str) {
    match role {
        "kick" => ("A", "kick"),
        "snare" => ("A", "snare"),
        "hihat" => ("A", "hihat"),
        "clap" => ("A", "clap"),
        "vox" => ("A", "melody"),
        "bass" => ("B", "bass"),
        "harmony" => ("B", "harmony"),
        "lead" => ("B", "melody"),
        _ => ("B", "arp"),
    }
}

/// Every role in the order a deck line writes them (the examples' order: drums, then bass, harmony, melody).
/// `place`, or the other deck when `flipped`.
pub fn place_flipped(role: &str, flipped: bool) -> (&'static str, &'static str) {
    let (d, w) = place(role);
    if flipped {
        (if d == "A" { "B" } else { "A" }, w)
    } else {
        (d, w)
    }
}

pub const ROLE_ORDER: [&str; 8] = ["kick", "snare", "hihat", "clap", "vox", "bass", "harmony", "lead"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Vel {
    #[default]
    Default,
    Fixed(u8),
    Range(u8, u8),
}

impl Vel {
    pub fn param(self) -> String {
        match self {
            Vel::Default => String::new(),
            Vel::Fixed(v) => format!(" vel={v}"),
            Vel::Range(a, b) => format!(" vel={a}..{b}"),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct State {
    pub bpm: f64,
    pub bars: u32,
    /// Drum role -> which steps hit.
    pub drums: BTreeMap<String, [bool; STEPS]>,
    /// Velocity by role (drums and monos).
    pub vel: BTreeMap<String, Vel>,
    /// Monophonic role -> (voice, a note per step as a MIDI number).
    pub mono: BTreeMap<String, (String, [Option<u8>; STEPS])>,
    /// A chord name (`am`) and the pad voice, one chord a bar.
    pub chord: Option<(String, String)>,
    /// Roles on the other deck than `place` gives (only `FLIPPABLE` ones).
    pub flip: std::collections::BTreeSet<String>,
}

pub fn note_name(midi: u8) -> String {
    const N: [&str; 12] = ["c", "c#", "d", "d#", "e", "f", "f#", "g", "g#", "a", "a#", "b"];
    format!("{}{}", N[(midi % 12) as usize], (midi as i32 / 12) - 1)
}

pub fn tempo_text(bpm: f64) -> String {
    if (bpm - bpm.round()).abs() < 1e-9 {
        format!("{}", bpm.round() as i64)
    } else {
        let s = format!("{bpm:.2}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

/// A drum row as pattern text.
pub fn drum_text(steps: &[bool; STEPS]) -> String {
    steps.iter().map(|h| if *h { "x" } else { "~" }).collect::<Vec<_>>().join(" ")
}

/// A note row as pattern text.
pub fn mono_text(steps: &[Option<u8>; STEPS]) -> String {
    steps.iter().map(|n| n.map(note_name).unwrap_or_else(|| "~".into())).collect::<Vec<_>>().join(" ")
}

impl State {
    pub fn new(bpm: f64, bars: u32) -> State {
        State { bpm, bars, ..State::default() }
    }

    pub fn is_empty(&self) -> bool {
        self.drums.values().all(|d| d.iter().all(|h| !h)) && self.mono.values().all(|m| m.1.iter().all(|n| n.is_none())) && self.chord.is_none()
    }

    /// The part of a role as (pattern text, params), if it plays.
    pub fn part(&self, role: &str) -> Option<(String, String)> {
        let v = self.vel.get(role).copied().unwrap_or_default().param();
        if let Some(steps) = self.drums.get(role) {
            if steps.iter().any(|h| *h) {
                return Some((drum_text(steps), v));
            }
            return None;
        }
        if let Some((inst, steps)) = self.mono.get(role) {
            if steps.iter().any(|n| n.is_some()) {
                return Some((mono_text(steps), format!(" inst={inst}{v}")));
            }
            return None;
        }
        if role == "harmony" {
            if let Some((chord, inst)) = &self.chord {
                return Some((format!("chord({chord})"), format!(" inst={inst}")));
            }
        }
        None
    }

    /// The deck and written name of a role in this bar.
    pub fn place(&self, role: &str) -> (&'static str, &'static str) {
        place_flipped(role, self.flip.contains(role))
    }

    /// The deck lines of this bar, repeated: `deck A: kick x ~ ... | ...`.
    pub fn deck_lines(&self) -> String {
        let mut s = String::new();
        for deck in ["A", "B"] {
            let parts: Vec<String> = ROLE_ORDER
                .iter()
                .filter(|r| self.place(r).0 == deck)
                .filter_map(|r| self.part(r).map(|(p, params)| format!("{} {p}{params}", self.place(r).1)))
                .collect();
            if !parts.is_empty() {
                s += &format!("deck {deck}: {}\n", parts.join(" | "));
            }
        }
        s
    }

    /// The program text (BeatScript 1, the probe's form; `song` writes the BeatScript 2 answer).
    pub fn text(&self) -> String {
        format!("#! btw 1\ntempo {}\n{}end at bar {}\n", tempo_text(self.bpm), self.deck_lines(), self.bars)
    }

    pub fn with_drum(&self, role: &str, step: usize) -> State {
        let mut n = self.clone();
        n.drums.entry(role.to_string()).or_insert([false; STEPS])[step] = true;
        n
    }

    pub fn with_mono(&self, role: &str, inst: &str, step: usize, midi: u8) -> State {
        let mut n = self.clone();
        let e = n.mono.entry(role.to_string()).or_insert_with(|| (inst.to_string(), [None; STEPS]));
        e.1[step] = Some(midi);
        n
    }

    pub fn with_chord(&self, chord: &str, inst: &str) -> State {
        let mut n = self.clone();
        n.chord = Some((chord.to_string(), inst.to_string()));
        n
    }

    /// Only the roles in `roles`.
    pub fn only(&self, roles: &[&str]) -> State {
        let mut n = self.clone();
        n.drums.retain(|r, _| roles.contains(&r.as_str()));
        n.mono.retain(|r, _| roles.contains(&r.as_str()));
        n.vel.retain(|r, _| roles.contains(&r.as_str()));
        if !roles.contains(&"harmony") {
            n.chord = None;
        }
        n.flip.retain(|r| roles.contains(&r.as_str()));
        n
    }

    /// The union of two states over disjoint roles (stems recovered apart, joined).
    pub fn merged(&self, o: &State) -> State {
        let mut n = self.clone();
        for (k, v) in &o.drums {
            n.drums.insert(k.clone(), *v);
        }
        for (k, v) in &o.mono {
            n.mono.insert(k.clone(), v.clone());
        }
        for (k, v) in &o.vel {
            n.vel.insert(k.clone(), *v);
        }
        if o.chord.is_some() {
            n.chord = o.chord.clone();
        }
        n.flip.extend(o.flip.iter().cloned());
        n
    }
}

/// Chord names the pad stage tries: major and minor triads on the twelve tonics.
pub fn triads() -> Vec<String> {
    const T: [&str; 12] = ["c", "c#", "d", "d#", "e", "f", "f#", "g", "g#", "a", "a#", "b"];
    let mut v = Vec::new();
    for t in T {
        v.push(t.to_string());
        v.push(format!("{t}m"));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_text() {
        assert_eq!(note_name(45), "a2");
        assert_eq!(note_name(60), "c4");
        assert_eq!(note_name(40), "e2");
        assert_eq!(note_name(46), "a#2");
        let mut s = State::new(124.0, 8);
        s = s.with_drum("kick", 0).with_drum("kick", 4).with_mono("bass", "sub-bass", 0, 45).with_chord("am", "warm-pad");
        s.vel.insert("kick".into(), Vel::Range(60, 90));
        let t = s.text();
        assert!(t.contains("tempo 124\n"));
        assert!(t.contains("deck A: kick x ~ ~ ~ x ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ vel=60..90\n"));
        assert!(t.contains("deck B: bass a2 ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ inst=sub-bass | harmony chord(am) inst=warm-pad\n"));
        assert!(t.ends_with("end at bar 8\n"));
        assert_eq!(triads().len(), 24);
        let v = s.with_mono("vox", "lead", 2, 64).with_mono("lead", "pluck", 0, 72);
        assert!(v.text().contains("vel=60..90 | melody ~ ~ e4"), "{}", v.text());
        assert!(v.text().contains("| melody c5 ~"), "{}", v.text());
        assert_eq!(tempo_text(125.5), "125.5");
        assert_eq!(tempo_text(127.98), "127.98");
    }
}
