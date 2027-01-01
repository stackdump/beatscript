//! Pitch words: notes (`c3`, `f#2`, `bb4`), keys (`am`, `d:dorian`) and chords (`am7`), and the
//! scales the key names (the generator's own tables, `djrust::gen::core::scale_intervals`).

use djengine::gen::core::scale_intervals;

/// A pitch class 0..11 (C = 0) from `a`..`g` and an accidental.
fn pitch_class(letter: char, acc: i32) -> u8 {
    let base = match letter {
        'c' => 0,
        'd' => 2,
        'e' => 4,
        'f' => 5,
        'g' => 7,
        'a' => 9,
        _ => 11,
    };
    (base + acc).rem_euclid(12) as u8
}

/// The tonic at the start of `s`: letter and accidental, and the rest.
fn tonic(s: &str) -> Option<(u8, &str)> {
    let mut it = s.chars();
    let l = it.next().map(|c| c.to_ascii_lowercase()).filter(|c| ('a'..='g').contains(c))?;
    let rest = it.as_str();
    match rest.chars().next() {
        Some('#') => Some((pitch_class(l, 1), &rest[1..])),
        // a `b` after the letter is a flat unless it is the start of a quality or a mode (`bb`, `ab`,
        // but not the `b` of `...b5`): a flat is only read where the rest cannot be a word of its own
        Some('b') => Some((pitch_class(l, -1), &rest[1..])),
        _ => Some((pitch_class(l, 0), rest)),
    }
}

/// `c3`, `f#2`, `bb4`, `a` (octave: None). Octave 4 is middle C.
pub fn parse_note(s: &str) -> Option<(u8, Option<i32>)> {
    let lower = s.to_ascii_lowercase();
    let (pc, rest) = tonic(&lower)?;
    if rest.is_empty() {
        return Some((pc, None));
    }
    let oct: i32 = rest.parse().ok()?;
    (-1..=9).contains(&oct).then_some((pc, Some(oct)))
}

/// The canonical spelling of a pitch word: a note (`Bb4` is `a#4`), a key (`Bbm` is `a#m`,
/// `D:Dorian` is `d:dorian`) or a chord (`Am7`, `BBMAJ7`): lower case, sharps for flats. A word that is
/// none of those is left as it is. Where a name is both (`am`, `c`) the spelling is the same.
pub fn canonical_pitch_word(w: &str) -> String {
    let lower = w.to_ascii_lowercase();
    let is_pitch = parse_note(&lower).is_some() || Key::parse(&lower).is_some() || Chord::plain(&lower).is_some();
    if !is_pitch {
        return w.to_string();
    }
    sharps(w, &lower)
}

/// [`canonical_pitch_word`] where a chord is asked for: `Bbmaj9` is `a#maj9` too.
pub fn canonical_chord_word(w: &str) -> String {
    let lower = w.to_ascii_lowercase();
    if Chord::parse(&lower).is_some() {
        sharps(w, &lower)
    } else {
        canonical_pitch_word(w)
    }
}

fn sharps(w: &str, lower: &str) -> String {
    const SHARP: [&str; 12] = ["c", "c#", "d", "d#", "e", "f", "f#", "g", "g#", "a", "a#", "b"];
    match tonic(lower) {
        Some((pc, rest)) => format!("{}{}", SHARP[usize::from(pc)], rest),
        None => w.to_string(),
    }
}

/// MIDI number of pitch class `pc` in octave `oct` (C4 = 60).
pub fn midi(pc: u8, oct: i32) -> i32 {
    12 * (oct + 1) + i32::from(pc)
}

/// The octave a part of this role plays in before `oct=` says another: bass 2, harmony 3, the rest 4.
pub fn role_octave(role: &str) -> i32 {
    match role {
        "bass" => 2,
        "harmony" => 3,
        _ => 4,
    }
}

pub const MODES: [&str; 9] = ["major", "minor", "dorian", "mixolydian", "phrygian", "harmonic", "pent", "minpent", "blues"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    pub tonic: u8,
    pub mode: usize,
}

impl Key {
    pub const C_MAJOR: Key = Key { tonic: 0, mode: 0 };

    /// `am`, `c`, `f#m`, `bbmaj`, `d:dorian`, `a:minor`.
    pub fn parse(s: &str) -> Option<Key> {
        let lower = s.to_ascii_lowercase();
        let s = lower.as_str();
        if let Some((t, m)) = s.split_once(':') {
            let (pc, rest) = tonic(t)?;
            if !rest.is_empty() {
                return None;
            }
            let mode = MODES.iter().position(|x| *x == m)?;
            return Some(Key { tonic: pc, mode });
        }
        let (pc, rest) = tonic(s)?;
        let mode = match rest {
            "" | "maj" | "major" => 0,
            "m" | "min" | "minor" => 1,
            _ => return None,
        };
        Some(Key { tonic: pc, mode })
    }

    pub fn intervals(self) -> &'static [i64] {
        scale_intervals(match self.mode {
            0 => "MajorScale",
            1 => "MinorScale",
            2 => "DorianScale",
            3 => "MixolydianScale",
            4 => "PhrygianScale",
            5 => "HarmonicMinScale",
            6 => "PentatonicScale",
            7 => "MinPentatonicScale",
            _ => "BluesScale",
        })
    }

    /// Scale degree `deg` (1 = the tonic; 8 on a seven-note scale = the tonic an octave up) in `oct`.
    pub fn degree(self, deg: u32, oct: i32) -> i32 {
        let iv = self.intervals();
        let i = (deg.max(1) - 1) as usize;
        midi(self.tonic, oct) + iv[i % iv.len()] as i32 + 12 * (i / iv.len()) as i32
    }

    /// MIDI note `m` moved `k` degrees along this key's scale, so the result is a tone of the key: a note off the scale
    /// snaps down to a scale tone first (as the arrange pitch operators do). `k` = the scale's length is an octave.
    pub fn shift_degrees(self, m: i32, k: i64) -> i32 {
        let iv = self.intervals();
        let n = iv.len() as i64;
        let rel = i64::from(m - i32::from(self.tonic));
        let (oct, pc) = (rel.div_euclid(12), rel.rem_euclid(12));
        let pos = oct * n + iv.iter().rposition(|x| *x <= pc).unwrap_or(0) as i64 + k;
        (i64::from(self.tonic) + pos.div_euclid(n) * 12 + iv[pos.rem_euclid(n) as usize]) as i32
    }

    /// The name as it is written back: `am`, `c`, `d:dorian`.
    pub fn text(self) -> String {
        const NAMES: [&str; 12] = ["c", "c#", "d", "eb", "e", "f", "f#", "g", "ab", "a", "bb", "b"];
        let n = NAMES[usize::from(self.tonic)];
        match self.mode {
            0 => n.to_string(),
            1 => format!("{n}m"),
            m => format!("{n}:{}", MODES[m]),
        }
    }
}

/// A chord: its root and the semitones above it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chord {
    pub root: u8,
    pub intervals: Vec<i32>,
}

const QUALITIES: [(&str, &[i32]); 16] = [
    ("m7b5", &[0, 3, 6, 10]),
    ("maj7", &[0, 4, 7, 11]),
    ("sus2", &[0, 2, 7]),
    ("sus4", &[0, 5, 7]),
    ("maj", &[0, 4, 7]),
    ("min", &[0, 3, 7]),
    ("dim", &[0, 3, 6]),
    ("aug", &[0, 4, 8]),
    ("m7", &[0, 3, 7, 10]),
    ("m9", &[0, 3, 7, 10, 14]),
    ("m6", &[0, 3, 7, 9]),
    ("m", &[0, 3, 7]),
    ("7", &[0, 4, 7, 10]),
    ("9", &[0, 4, 7, 10, 14]),
    ("6", &[0, 4, 7, 9]),
    ("5", &[0, 7]),
];

/// The richer chords. They came later than the programs that may have a `let` or a section of such a name (`a13`), so they are
/// chords only where a chord is asked for ([`Chord::parse`]): they reserve no name and respell no word ([`Chord::plain`]).
const RICH: [(&str, &[i32]); 24] = [
    ("69", &[0, 4, 7, 9, 14]),
    ("add9", &[0, 4, 7, 14]),
    ("maj9", &[0, 4, 7, 11, 14]),
    ("maj7#11", &[0, 4, 7, 11, 18]),
    ("maj9#11", &[0, 4, 7, 11, 14, 18]),
    ("m69", &[0, 3, 7, 9, 14]),
    ("madd9", &[0, 3, 7, 14]),
    ("m11", &[0, 3, 7, 10, 14, 17]),
    ("mmaj7", &[0, 3, 7, 11]),
    ("mmaj9", &[0, 3, 7, 11, 14]),
    ("13", &[0, 4, 7, 10, 14, 21]),
    ("7b5", &[0, 4, 6, 10]),
    ("7#5", &[0, 4, 8, 10]),
    ("7b9", &[0, 4, 7, 10, 13]),
    ("7#9", &[0, 4, 7, 10, 15]),
    ("7#11", &[0, 4, 7, 10, 18]),
    ("7b13", &[0, 4, 7, 10, 20]),
    ("9#11", &[0, 4, 7, 10, 14, 18]),
    ("13#11", &[0, 4, 7, 10, 14, 18, 21]),
    ("7sus4", &[0, 5, 7, 10]),
    ("9sus4", &[0, 5, 7, 10, 14]),
    ("13sus4", &[0, 5, 7, 10, 14, 21]),
    ("dim7", &[0, 3, 6, 9]),
    ("m9b5", &[0, 3, 6, 10, 14]),
];

impl Chord {
    /// A chord symbol where a chord is asked for: `am7`, `c`, `cmaj7`, `f#m7b5`, `g7`, `dsus4`, and the richer `c69`, `cmaj9#11`, `d13`.
    pub fn parse(s: &str) -> Option<Chord> {
        Chord::of(s, QUALITIES.iter().chain(&RICH))
    }

    /// The chords that are words of the language wherever they stand: a name may not be one, and a flat in one is respelled.
    pub fn plain(s: &str) -> Option<Chord> {
        Chord::of(s, QUALITIES.iter())
    }

    fn of<'a>(s: &str, mut table: impl Iterator<Item = &'a (&'static str, &'static [i32])>) -> Option<Chord> {
        let lower = s.to_ascii_lowercase();
        let (root, rest) = tonic(&lower)?;
        if rest.is_empty() {
            return Some(Chord { root, intervals: vec![0, 4, 7] });
        }
        table.find(|(q, _)| *q == rest).map(|(_, iv)| Chord { root, intervals: iv.to_vec() })
    }

    /// Is `head`, then `tail` from its `#` on, a chord with a sharp tone (`c9`, `#11 ...`)?
    pub fn sharp_tail(head: &str, tail: &str) -> bool {
        let n = 1 + tail[1..].bytes().take_while(u8::is_ascii_alphanumeric).count();
        Chord::parse(&format!("{head}{}", &tail[..n])).is_some()
    }

    /// Every quality a chord symbol may say after its root, the plain ones first.
    pub fn qualities() -> impl Iterator<Item = &'static str> {
        QUALITIES.iter().chain(&RICH).map(|(q, _)| *q)
    }

    /// The semitones from the root up to the chord's own `degree` (1 is the root, 3 its third, 9 its ninth): the tone it has, and
    /// for one it has not the plain one of its kind (a ninth is 14, a seventh is minor unless the chord is a major one).
    pub fn tone(&self, degree: u32) -> i32 {
        let d = degree.max(1) as i32 - 1;
        let pick = |among: &[i32], or: i32| among.iter().copied().find(|s| self.intervals.contains(s)).unwrap_or(or);
        let minor = self.intervals.contains(&3);
        let step = match d % 7 {
            0 => 0,
            1 => pick(&[13, 14, 15], 14) - 12,
            // (a suspended chord has a fourth or a second where its third would be)
            2 => pick(&[4, 3, 5, 2], 4),
            3 => pick(&[17, 18, 5], 17) % 12,
            4 => pick(&[7, 6, 8], 7),
            5 => pick(&[21, 20, 9], if minor { 20 } else { 21 }) % 12,
            _ => pick(&[10, 11], if self.intervals.contains(&6) && minor { 9 } else if minor { 10 } else { 11 }),
        };
        step + 12 * (d / 7)
    }

    /// The notes with the root in octave `oct`.
    pub fn notes(&self, oct: i32) -> Vec<i32> {
        self.intervals.iter().map(|i| midi(self.root, oct) + i).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes() {
        assert_eq!(parse_note("c3"), Some((0, Some(3))));
        assert_eq!(parse_note("f#2"), Some((6, Some(2))));
        assert_eq!(parse_note("bb4"), Some((10, Some(4))));
        assert_eq!(parse_note("b"), Some((11, None)));
        assert_eq!(parse_note("eb"), Some((3, None)));
        assert_eq!(parse_note("h3"), None);
        assert_eq!(parse_note("c3x"), None);
        assert_eq!(midi(0, 4), 60);
    }

    #[test]
    fn keys_and_chords() {
        assert_eq!(Key::parse("am"), Some(Key { tonic: 9, mode: 1 }));
        assert_eq!(Key::parse("c"), Some(Key::C_MAJOR));
        assert_eq!(Key::parse("d:dorian"), Some(Key { tonic: 2, mode: 2 }));
        assert_eq!(Key::parse("d:nope"), None);
        assert_eq!(Key::parse("am").unwrap().text(), "am");
        assert_eq!(Key::parse("f#m").unwrap().degree(1, 3), 54);
        assert_eq!(Chord::parse("am7").unwrap().intervals, vec![0, 3, 7, 10]);
        assert_eq!(Chord::parse("c").unwrap().notes(4), vec![60, 64, 67]);
        assert_eq!(Chord::parse("f#m7b5").unwrap().root, 6);
        assert_eq!(Chord::parse("cx"), None);
    }

    #[test]
    fn richer_chords_are_chords_only_where_one_is_asked_for() {
        for (w, iv) in [
            ("c69", vec![0, 4, 7, 9, 14]),
            ("cmaj9", vec![0, 4, 7, 11, 14]),
            ("am11", vec![0, 3, 7, 10, 14, 17]),
            ("am69", vec![0, 3, 7, 9, 14]),
            ("ammaj9", vec![0, 3, 7, 11, 14]),
            ("g13", vec![0, 4, 7, 10, 14, 21]),
            ("g7b9", vec![0, 4, 7, 10, 13]),
            ("g7b13", vec![0, 4, 7, 10, 20]),
            ("g9sus4", vec![0, 5, 7, 10, 14]),
            ("bdim7", vec![0, 3, 6, 9]),
            ("c9#11", vec![0, 4, 7, 10, 14, 18]),
        ] {
            assert_eq!(Chord::parse(w).unwrap().intervals, iv, "{w}");
            assert_eq!(Chord::plain(w), None, "{w}");
        }
        // every quality is said once, and is made of a root and notes going up
        let q: Vec<&str> = Chord::qualities().collect();
        assert_eq!(q.len(), q.iter().collect::<std::collections::BTreeSet<_>>().len());
        assert!(QUALITIES.iter().chain(&RICH).all(|(_, iv)| iv[0] == 0 && iv.windows(2).all(|w| w[0] < w[1])));
        assert_eq!((canonical_pitch_word("Bb13"), canonical_chord_word("Bb13")), ("Bb13".into(), "a#13".into()));
        assert_eq!((canonical_pitch_word("Bbm7"), canonical_chord_word("Bbm7")), ("a#m7".into(), "a#m7".into()));
    }

    #[test]
    fn a_chord_knows_its_own_tones() {
        let t = |c: &str| (1..=9).map(|d| Chord::parse(c).unwrap().tone(d)).collect::<Vec<_>>();
        assert_eq!(t("cmaj9"), [0, 2, 4, 5, 7, 9, 11, 12, 14]);
        assert_eq!(t("cm7"), [0, 2, 3, 5, 7, 8, 10, 12, 14]);
        assert_eq!(t("c7b9"), [0, 1, 4, 5, 7, 9, 10, 12, 13]);
        assert_eq!(t("cm7b5"), [0, 2, 3, 5, 6, 8, 10, 12, 14]);
        assert_eq!(t("cdim7")[4..7], [6, 9, 9]);
        assert_eq!(t("c9sus4")[2], 5);
        assert_eq!(Chord::parse("c9#11").unwrap().tone(11), 18);
        assert_eq!(Chord::parse("g13").unwrap().tone(13), 21);
    }

    #[test]
    fn degrees_climb_the_scale() {
        let a = Key::parse("am").unwrap();
        assert_eq!(a.degree(1, 2), 45);
        assert_eq!(a.degree(3, 2), 48);
        assert_eq!(a.degree(8, 2), 57);
    }
}
