//! `seeded@5`: the seeded generator, writing the way the tracks Claude composes on beatscript.app are written (a check, a
//! listen and an edit at a time), so that a seed is a song a newcomer hears as music on the first play: a groove the genre
//! is known by, chords that start at home and come back to it, a four-bar hook, a song's sections, and a mix that meets the
//! streaming target.
//!
//! What it does, and why (the gap report that chose it is in the 2026-12-05 entry of CHANGELOG.md):
//!
//! - **Conventions, not dice, for the groove.** Each genre has its drum patterns written out as sixteen steps (four on the
//!   floor and an offbeat hat for house; the two-step for drum and bass; the one drop for reggae; the ride's swing for jazz),
//!   its bass figure (an offbeat pump, a rolling sixteenth, an 808 that follows the kick, a walking line, a boogie), its chord
//!   style (a held pad, piano stabs, a skank, a comp) and its voices. The seed picks among a few conventional choices.
//! - **Harmony that starts at home.** A progression from a short list of the ones the genre is known by (i VI III VII,
//!   I V vi IV, the twelve-bar blues, ii V I), always from the tonic, as Roman numerals (sevenths where the genre has them),
//!   so a `key` line moves the whole song. A pad holds its chord for the bar (`len=16`).
//! - **A hook.** A motif of one bar on a rhythm cell, its strong steps on chord tones, sequenced onto the next chords
//!   (the same shape on each), answered in the last bar by a long note that leads home; generated eight ways from the seed
//!   and scored (steps over leaps, a range a voice can sing, an arch), the best kept. Two phrases are call and response;
//!   a twelve-bar blues is A A B.
//! - **A song's sections**: intro, groove, build, drop, breakdown, build, second drop, outro for the club genres; intro,
//!   verse, chorus, bridge for the song genres; a head and a bridge for jazz. Each section adds or takes away parts (the
//!   energy curve), sweeps the master filter where a DJ would (the intro opens, the build rises with a snare roll, the
//!   breakdown closes, the outro fades), and sets the whole master state and both decks' levels, so a `loop` wraps cleanly.
//! - **The bass and the kick share the low end by taking turns**: in the four-on-the-floor genres the bass plays between
//!   the kicks.
//! - **A mix calibrated with listen**: each genre's velocities, master level and master drive were tuned offline against
//!   the listen tool's streaming target (-14 LUFS, -1 dBTP), so a seed starts with no clipping and fewer warnings than the
//!   median Claude-authored track.
//!
//! Left out on purpose: `markov` (a random walk reads and sounds like an experiment), a semitone `transpose` in an `evolve`
//! (it leaves the key), `degrade` on a pitched part (its draws follow the pitch, so a `key` line would change the rhythm),
//! `def`s (a newcomer reads a section top to bottom), and macros and vocals (left for a later version: taste calls).
//!
//! Pure: no clock and no I/O, so the same request is the same text and the same CID; the body is canonical (`fmt` keeps it).

use std::fmt::Write as _;

use djengine::gen::composer::generate_track_name;
use djengine::gen::tables::BeatsTables;
use djengine::rng::Mulberry32;
use djlive::scale::{Quality, Roman};

use crate::generate::{genres, seed_value, GenRequest, Generated, GENERATOR, LOOP_LENGTH};
use crate::snapshot::web_env;

/// The oldest version this module prints.
pub const VERSION: u32 = 5;
/// The version that adds the mix stage ([`Mix`]): seeded@5's music, gain-staged, ducked and mastered.
pub const VERSION_MIX: u32 = 6;
/// The version that sets each pitched part's level from its voice's measured loudness ([`crate::voice_levels`]) and keeps the
/// chords out of the hook's register: seeded@6's mix, voiced.
pub const VERSION_VOICED: u32 = 7;

/// `seeded@8`: 7's music, balanced ([`Balance`]): sections within 6 LU of each other, acid, trap and reggae inside their tone
/// targets, and the `master: auto GENRE` line.
pub const VERSION_BALANCED: u32 = 8;
/// `seeded@9`: 8's music without the distortion on its decks, each part at its own level ([`Clean`]).
pub const VERSION_CLEAN: u32 = 9;

// ---------- the seed ----------

struct Rng(Mulberry32);

impl Rng {
    fn int(&mut self, n: usize) -> usize {
        if n <= 1 {
            0
        } else {
            self.0.next_int(n)
        }
    }
    fn chance(&mut self, p: f64) -> bool {
        self.0.next() < p
    }
    fn pick<T: Copy>(&mut self, v: &[T]) -> T {
        v[self.int(v.len())]
    }
}

// ---------- keys ----------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    Major,
    Minor,
    Dorian,
    Mixolydian,
    Phrygian,
    Harmonic,
}

impl Mode {
    fn scale(self) -> [i64; 7] {
        match self {
            Mode::Major => [0, 2, 4, 5, 7, 9, 11],
            Mode::Minor => [0, 2, 3, 5, 7, 8, 10],
            Mode::Dorian => [0, 2, 3, 5, 7, 9, 10],
            Mode::Mixolydian => [0, 2, 4, 5, 7, 9, 10],
            Mode::Phrygian => [0, 1, 3, 5, 7, 8, 10],
            Mode::Harmonic => [0, 2, 3, 5, 7, 8, 11],
        }
    }
    fn suffix(self) -> &'static str {
        match self {
            Mode::Major => "",
            Mode::Minor => "m",
            Mode::Dorian => ":dorian",
            Mode::Mixolydian => ":mixolydian",
            Mode::Phrygian => ":phrygian",
            Mode::Harmonic => ":harmonic",
        }
    }
    fn minorish(self) -> bool {
        self.scale()[2] == 3
    }
}

/// The key the program writes. A pentatonic or blues key is written as the seven-note key it comes from (so every degree
/// and numeral counts in seven notes, as a newcomer counts them), and the hook keeps to the five notes.
#[derive(Clone, Debug)]
struct Key {
    pc: i64,
    mode: Mode,
    text: String,
    /// The degrees (1..=7) the hook keeps to, for a pentatonic or blues key.
    pent: Option<&'static [i64]>,
}

const SHARPS: [&str; 12] = ["c", "c#", "d", "d#", "e", "f", "f#", "g", "g#", "a", "a#", "b"];
const FLATS: [&str; 12] = ["c", "db", "d", "eb", "e", "f", "gb", "g", "ab", "a", "bb", "b"];
const MAJOR_PENT: [i64; 5] = [1, 2, 3, 5, 6];
const MINOR_PENT: [i64; 5] = [1, 3, 4, 5, 7];

fn mode_word(word: &str) -> Option<(Mode, Option<&'static [i64]>)> {
    Some(match word {
        "" | "major" => (Mode::Major, None),
        "m" | "minor" => (Mode::Minor, None),
        "dorian" => (Mode::Dorian, None),
        "mixolydian" => (Mode::Mixolydian, None),
        "phrygian" => (Mode::Phrygian, None),
        "harmonic" => (Mode::Harmonic, None),
        "pent" => (Mode::Major, Some(&MAJOR_PENT)),
        "minpent" => (Mode::Minor, Some(&MINOR_PENT)),
        "blues" => (Mode::Dorian, Some(&MINOR_PENT)),
        _ => return None,
    })
}

fn table_mode(scale: &str) -> &'static str {
    match scale {
        "MinorScale" => "m",
        "DorianScale" => "dorian",
        "MixolydianScale" => "mixolydian",
        "PhrygianScale" => "phrygian",
        "HarmonicMinScale" => "harmonic",
        "PentatonicScale" => "pent",
        "MinPentatonicScale" => "minpent",
        "BluesScale" => "blues",
        _ => "",
    }
}

fn tonic(t: &str) -> Option<(i64, bool)> {
    let base = match t.as_bytes().first()? {
        b'c' => 0,
        b'd' => 2,
        b'e' => 4,
        b'f' => 5,
        b'g' => 7,
        b'a' => 9,
        b'b' => 11,
        _ => return None,
    };
    match &t[1..] {
        "" => Some((base, false)),
        "#" => Some(((base + 1) % 12, false)),
        "b" => Some(((base + 11) % 12, true)),
        _ => None,
    }
}

fn make_key(pc: i64, word: &str, flats: bool) -> Option<Key> {
    let (mode, pent) = mode_word(word)?;
    let names = if flats || (mode == Mode::Major && matches!(pc, 1 | 3 | 8 | 10)) { &FLATS } else { &SHARPS };
    Some(Key { pc, mode, text: format!("{}{}", names[pc as usize], mode.suffix()), pent })
}

/// `am`, `c`, `f#m`, `bb:dorian`, `c:pent` -> the key; None when it is not one.
fn parse_key(s: &str) -> Option<Key> {
    let s = s.trim().to_lowercase();
    if s.is_empty() {
        return None;
    }
    if let Some((t, m)) = s.split_once(':') {
        let (pc, flats) = tonic(t)?;
        return make_key(pc, m, flats);
    }
    if let Some((pc, flats)) = tonic(&s) {
        return make_key(pc, "", flats);
    }
    let (pc, flats) = tonic(s.strip_suffix('m')?)?;
    make_key(pc, "m", flats)
}

// ---------- chords ----------

/// A chord of the progression: its root as a scale degree (0..=6) and the numeral the program writes.
#[derive(Clone, Debug)]
struct Chord {
    root: i64,
    text: String,
}

/// The key's own chord on degree `d` (0-based), a triad or (with `seventh`) a seventh chord, as its numeral.
fn diatonic(key: &Key, d: i64, seventh: bool) -> Chord {
    let sc = key.mode.scale();
    let at = |i: i64| sc[i.rem_euclid(7) as usize] + 12 * i.div_euclid(7);
    let r = at(d);
    let (third, fifth, sev) = (at(d + 2) - r, at(d + 4) - r, at(d + 6) - r);
    let (upper, quality) = match (third, fifth, seventh, sev) {
        (3, 7, true, 10) => (false, Quality::Seventh),
        (4, 7, true, 11) => (true, Quality::Maj7),
        (4, 7, true, 10) => (true, Quality::Seventh),
        (3, 6, true, 10) => (false, Quality::HalfDim),
        (3, 6, true, 9) => (false, Quality::Dim7),
        (3, 6, _, _) => (false, Quality::Dim),
        (4, 8, _, _) => (true, Quality::Aug),
        (t, _, _, _) => (t == 4, Quality::Triad),
    };
    Chord { root: d.rem_euclid(7), text: Roman { acc: 0, degree: d.rem_euclid(7) as u8 + 1, upper, quality, inversion: None }.text() }
}

fn explicit(c: &(i64, bool, Quality)) -> Chord {
    Chord { root: c.0, text: Roman { acc: 0, degree: c.0 as u8 + 1, upper: c.1, quality: c.2, inversion: None }.text() }
}

/// The progressions a genre picks from, by the key's scale, from the tonic (degrees 0-based).
const MINOR_BANK: [&[i64]; 8] = [
    &[0, 5, 2, 6], // i VI III VII
    &[0, 6, 5, 6], // i VII VI VII
    &[0, 3, 6, 2], // i iv VII III
    &[0, 5, 3, 4], // i VI iv v
    &[0, 3, 5, 4], // i iv VI v
    &[0, 5],       // i VI
    &[0, 6],       // i VII
    &[0, 3],       // i iv
];
const MAJOR_BANK: [&[i64]; 8] = [
    &[0, 4, 5, 3], // I V vi IV
    &[0, 5, 3, 4], // I vi IV V
    &[0, 3, 4, 3], // I IV V IV
    &[0, 3, 0, 4], // I IV I V
    &[0, 3, 5, 4], // I IV vi V
    &[0, 4],       // I V
    &[0, 3],       // I IV
    &[0, 5, 1, 4], // I vi ii V
];
const DORIAN_BANK: [&[i64]; 4] = [&[0, 3], &[0, 2, 3, 3], &[0, 6, 3, 6], &[0, 3, 0, 4]];
const MIXO_BANK: [&[i64]; 3] = [&[0, 6, 3, 3], &[0, 3], &[0, 6]];
const PHRYG_BANK: [&[i64]; 3] = [&[0, 1, 0, 6], &[0, 5, 6, 1], &[0, 1]];

type Explicit = &'static [(i64, bool, Quality)];
const S: Quality = Quality::Seventh;
const M7: Quality = Quality::Maj7;
const HD: Quality = Quality::HalfDim;

const BLUES: [Explicit; 1] = [&[(0, true, S), (0, true, S), (0, true, S), (0, true, S), (3, true, S), (3, true, S), (0, true, S), (0, true, S), (4, true, S), (3, true, S), (0, true, S), (4, true, S)]];
const JAZZ_MINOR: [Explicit; 2] = [&[(1, false, HD), (4, true, S), (0, false, S), (0, false, S)], &[(0, false, S), (5, false, HD), (1, false, HD), (4, true, S)]];
const JAZZ_MAJOR: [Explicit; 2] = [&[(1, false, S), (4, true, S), (0, true, M7), (0, true, M7)], &[(0, true, M7), (5, false, S), (1, false, S), (4, true, S)]];
const BOSSA_MINOR: [Explicit; 2] = [&[(0, false, S), (3, false, S), (1, false, HD), (4, true, S)], &[(0, false, S), (0, false, S), (3, false, S), (4, true, S)]];
const BOSSA_MAJOR: [Explicit; 2] = [&[(0, true, M7), (5, false, S), (1, false, S), (4, true, S)], &[(0, true, M7), (3, true, M7), (2, false, S), (5, false, S)]];
const FUNK_MAJOR: [Explicit; 2] = [&[(0, true, S), (0, true, S), (3, true, S), (3, true, S)], &[(0, true, S), (6, true, Quality::Triad), (3, true, S), (0, true, S)]];
const FUNK_MINOR: [Explicit; 2] = [&[(0, false, S), (0, false, S), (3, true, S), (3, true, S)], &[(0, false, S), (3, true, S), (0, false, S), (6, true, Quality::Triad)]];

// ---------- genres ----------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Family {
    /// Four on the floor (or the club's two-step): intro, groove, build, drop, breakdown, build, drop 2, outro.
    Club,
    /// Drum and bass, dubstep, speedcore: the drop is the song; intro, build, drop, breakdown, build, drop 2, outro.
    Break,
    /// Verse and chorus: intro, verse, chorus, verse, chorus, bridge, chorus 2, outro.
    Song,
    /// The twelve-bar blues: verses and choruses of twelve bars.
    Blues,
    /// Jazz and bossa: a head (the hook), its repeat, a bridge, the head, a solo chorus, the head.
    Jazz,
    /// Ambient: intro, verse, chorus, breakdown, chorus 2, outro, the drums barely there.
    Chill,
}

#[derive(Clone, Copy)]
struct Vel {
    kick: (i64, i64),
    beat: (i64, i64),
    hats: (i64, i64),
    bass: (i64, i64),
    pad: (i64, i64),
    comp: (i64, i64),
    lead: (i64, i64),
    arp: (i64, i64),
}

const VEL: Vel = Vel { kick: (98, 108), beat: (80, 94), hats: (44, 64), bass: (98, 112), pad: (56, 68), comp: (62, 76), lead: (82, 96), arp: (42, 56) };

/// A genre as this generator writes it: its conventions, written out.
#[derive(Clone, Copy)]
struct Style {
    family: Family,
    kit: &'static str,
    /// The kick, the backbeat (on `beat_role`), the hats and the drop's hats: sixteen steps, `x` a hit, `.` a rest, `g` a
    /// ghost, `a` an accent, `r` two hits in a step and `t` three. Empty: no such part.
    kick: &'static str,
    beat_role: &'static str,
    beat: &'static str,
    fill: &'static str,
    hats: &'static str,
    hats2: &'static str,
    /// Bass figures for the drop, one is picked (sixteen tokens: `R` the root, `T` the third, `F` the fifth, `S` the
    /// sixth, `V` the seventh, `O` the octave, `N` a step below the next chord's root, `~` a rest; `!` an accent, `^` a
    /// slide); and the plainer one for the verse, the intro and the outro.
    bass: &'static [&'static str],
    bass_simple: &'static str,
    bass_voice: &'static [&'static str],
    /// The bass an octave higher (an electric bass, a 303).
    bass_up: i64,
    bass_len: i64,
    /// The chords (the pad, the comping, the arp) an octave higher: drum and bass's, out of the snare's low band.
    pad_up: i64,
    pad_voice: &'static [&'static str],
    /// A rhythm for the chords (`c` a chord), one is picked; none: the pad plays the chords everywhere.
    comp: &'static [&'static str],
    comp_voice: &'static [&'static str],
    comp_len: i64,
    lead_voice: &'static [&'static str],
    alt_voice: &'static [&'static str],
    lead_len: i64,
    arp_voice: &'static [&'static str],
    sevenths: bool,
    /// The mode of the genre's own key when the request names none (`m`, `dorian`, ...); empty: the genre table's.
    home: &'static str,
    minor: &'static [usize],
    major: &'static [usize],
    explicit_minor: &'static [Explicit],
    explicit_major: &'static [Explicit],
    bars_per_chord: usize,
    cells: &'static [&'static str],
    vel: Vel,
    /// The master fader, set so the genre lands near -14 LUFS with its true peak under -1 dBTP (calibrated with listen).
    master: f64,
    /// The master's drive (0: none): it rounds the peaks of a genre whose loudness its true peak holds back, so the level
    /// can reach the target (BeatScript has no limiter).
    drive: f64,
}

const CELLS: [&str; 8] = ["x..x..x...x.x...", "x.x.x...x.x.....", "..x...x...x.x...", "x...x..x..x.....", "x.....x.x...x...", "x..x..x.x.......", "x.x...x...x.x...", "..x.x...x.x.x..."];
const CELLS_TRANCE: [&str; 4] = ["x..x..x..x..x.x.", "x.x..x.x..x.x...", "x..x..x...x.x...", "x..x..x..x..x..."];
const CELLS_STAB: [&str; 4] = ["x..x..x.........", "x.....x...x.....", "..x..x....x..x..", "x..x......x....."];
const CELLS_SLOW: [&str; 5] = ["x.....x.x.......", "x..x....x..x....", "..x..x....x.....", "x.......x...x...", "x.....x...x....."];
const CELLS_AMBIENT: [&str; 3] = ["x.......x.......", "x...........x...", "x.....x........."];
const CELLS_FUNK: [&str; 4] = ["x..x..x...x.x...", "..x..x.x..x.....", "x.x...x.x..x....", "x..x..x.x......."];

const NO: &[&str] = &[];
const FOUR: &str = "x...x...x...x...";
const BACKBEAT: &str = "....x.......x...";
const BACKBEAT_FILL: &str = "....x.......x.xx";
const OFFHATS: &str = "..x...x...x...x.";
const EIGHTHS: &str = "x.x.x.x.x.x.x.x.";
const SIXTEENTHS: &str = "xxxxxxxxxxxxxxxx";
const BUSY: &str = "x.xxx.xxx.xxx.xx";

const BASE: Style = Style {
    family: Family::Club,
    kit: "drums-v8",
    kick: FOUR,
    beat_role: "clap",
    beat: BACKBEAT,
    fill: BACKBEAT_FILL,
    hats: OFFHATS,
    hats2: BUSY,
    bass: &["~ ~ R ~ ~ ~ R ~ ~ ~ R ~ ~ ~ O ~", "~ ~ R ~ ~ ~ R ~ ~ ~ R ~ ~ R O ~", "~ ~ R R ~ ~ R ~ ~ ~ R R ~ ~ O ~"],
    bass_simple: "~ ~ R ~ ~ ~ R ~ ~ ~ R ~ ~ ~ R ~",
    bass_voice: &["sub-bass", "bass"],
    bass_up: 0,
    bass_len: 2,
    pad_up: 0,
    pad_voice: &["warm-pad", "pad"],
    comp: NO,
    comp_voice: NO,
    comp_len: 2,
    lead_voice: &["bright-pluck", "pluck"],
    alt_voice: &["vibes", "electric-piano"],
    lead_len: 2,
    arp_voice: NO,
    sevenths: false,
    home: "",
    minor: &[0, 1, 2],
    major: &[0, 1],
    explicit_minor: &[],
    explicit_major: &[],
    bars_per_chord: 1,
    cells: &CELLS,
    vel: VEL,
    master: 1.0,
    drive: 0.5,
};

fn style(genre: &str) -> Style {
    match genre {
        "house" => Style {
            comp: &["c..c..c...c..c..", "..c...c...c...c.", "...c..c....c..c."],
            comp_voice: &["piano", "electric-piano", "organ"],
            sevenths: true,
            minor: &[0, 2, 1, 4],
            lead_voice: &["bright-pluck", "pluck", "vibes"],
            ..BASE
        },
        "deephouse" => Style {
            bass: &["~ ~ ~ R ~ ~ R ~ ~ ~ ~ R ~ ~ O ~", "~ ~ R ~ ~ R ~ ~ ~ ~ R ~ ~ R ~ ~", "~ ~ R ~ ~ ~ R ~ ~ ~ R ~ ~ F O ~"],
            bass_voice: &["sub-bass"],
            hats2: EIGHTHS,
            comp: &["...c..c....c..c.", "..c.......c.....", "c..c......c....."],
            comp_voice: &["electric-piano"],
            comp_len: 3,
            pad_voice: &["warm-pad", "glass-pad"],
            lead_voice: &["vibes", "electric-piano", "kalimba"],
            alt_voice: &["music-box", "vibes"],
            sevenths: true,
            ..BASE
        },
        "techno" => Style {
            hats2: SIXTEENTHS,
            bass: &["~ R R ~ ~ R R ~ ~ R R ~ ~ R R ~", "~ ~ R R ~ ~ R R ~ ~ R R ~ ~ R R", "~ R ~ R ~ R ~ R ~ R ~ R ~ R ~ R"],
            bass_voice: &["fm-bass", "sub-bass"],
            pad_voice: &["dark-pad"],
            lead_voice: &["edm-stab", "rave-stab", "muted-pluck"],
            alt_voice: &["fm-bell", "muted-pluck"],
            // a minor key, i VII (the table's major key makes the ontology's 1 7 a diminished vii°)
            home: "m",
            minor: &[6, 1],
            major: &[5, 6],
            cells: &CELLS_STAB,
            ..BASE
        },
        "acid" => Style {
            bass: &["R R! O R^ R R R! F R R^ O R R! R F^ R", "R ~ R! R^ O ~ R R ~ R! F^ R ~ O R ~", "R R O! R R^ F R R! R R O R^ R F! R"],
            bass_simple: "R ~ R ~ R ~ R ~ R ~ R ~ R ~ R ~",
            bass_voice: &["acid-bass"],
            bass_up: 1,
            pad_voice: &["dark-pad"],
            lead_voice: &["square-lead", "muted-pluck"],
            alt_voice: &["fm-bell"],
            minor: &[5, 6, 7],
            major: &[5, 6],
            cells: &CELLS_STAB,
            master: 0.9,
            drive: 0.0,
            ..BASE
        },
        "trance" => Style {
            hats2: SIXTEENTHS,
            bass: &["~ R R R ~ R R R ~ R R R ~ R R R", "~ R R ~ ~ R R ~ ~ R R ~ ~ R R ~"],
            bass_voice: &["fm-bass", "sub-bass"],
            pad_voice: &["strings", "warm-pad"],
            lead_voice: &["trance-lead"],
            alt_voice: &["fm-bell", "bright-pluck"],
            arp_voice: &["muted-pluck", "edm-pluck"],
            minor: &[0, 1, 3],
            cells: &CELLS_TRANCE,
            ..BASE
        },
        "edm" => Style {
            bass: &["~ ~ R ~ ~ ~ R ~ ~ ~ R ~ ~ ~ O ~", "~ ~ R R ~ ~ R R ~ ~ R R ~ ~ O O"],
            bass_voice: &["fm-bass", "sub-bass"],
            comp: &["c..c..c...c..c..", "c..c..c.c..c..c."],
            comp_voice: &["edm-stab", "rave-stab"],
            lead_voice: &["edm-pluck", "bright-pluck"],
            arp_voice: &["muted-pluck"],
            minor: &[0, 1, 3],
            ..BASE
        },
        "electro" => Style {
            kit: "drums-808",
            kick: "x......x..x.....",
            beat_role: "snare",
            hats: EIGHTHS,
            hats2: SIXTEENTHS,
            bass: &["R ~ ~ R ~ ~ R ~ ~ ~ R ~ O ~ R ~", "R ~ ~ ~ R ~ ~ R ~ ~ O ~ R ~ ~ ~"],
            bass_simple: "R ~ ~ ~ ~ ~ ~ R ~ ~ R ~ ~ ~ ~ ~",
            bass_voice: &["fm-bass", "bass"],
            pad_voice: &["pad", "dark-pad"],
            lead_voice: &["square-lead", "sync-lead", "pwm-lead"],
            arp_voice: &["muted-pluck"],
            minor: &[1, 0, 2],
            ..BASE
        },
        "italo" => Style {
            kit: "drums",
            bass: &["R ~ O ~ R ~ O ~ R ~ O ~ R ~ O ~", "~ ~ O ~ R ~ O ~ ~ ~ O ~ R ~ O ~"],
            bass_simple: "R ~ ~ ~ R ~ ~ ~ R ~ ~ ~ R ~ ~ ~",
            bass_voice: &["bass", "fm-bass"],
            pad_voice: &["strings", "warm-pad"],
            lead_voice: &["pwm-lead", "square-lead", "duo-lead"],
            arp_voice: &["muted-pluck", "bright-pluck"],
            minor: &[0, 2, 3],
            ..BASE
        },
        "synthwave" => Style {
            family: Family::Song,
            kit: "drums",
            kick: "x.......x.x.....",
            beat_role: "snare",
            hats: EIGHTHS,
            hats2: SIXTEENTHS,
            bass: &["R ~ R ~ R ~ R ~ R ~ R ~ R ~ R ~", "R ~ O ~ R ~ O ~ R ~ O ~ R ~ O ~", "R R R R R R R R R R R R R R R R"],
            bass_simple: "R ~ ~ ~ R ~ ~ ~ R ~ ~ ~ R ~ ~ ~",
            bass_voice: &["bass", "fm-bass"],
            pad_voice: &["warm-pad", "strings", "dark-pad"],
            lead_voice: &["pwm-lead", "duo-lead", "tape-lead"],
            alt_voice: &["fm-bell", "electric-piano"],
            arp_voice: &["muted-pluck"],
            minor: &[0, 1, 2],
            ..BASE
        },
        "garage" => Style {
            kick: "x.........x.....",
            bass: &["~ ~ ~ R ~ ~ R ~ ~ ~ ~ ~ ~ R ~ ~", "R ~ ~ ~ ~ ~ ~ R ~ ~ ~ ~ ~ R ~ ~"],
            bass_simple: "~ ~ ~ R ~ ~ ~ ~ ~ ~ ~ R ~ ~ ~ ~",
            bass_voice: &["sub-bass"],
            comp: &["..c..c....c..c..", "c..c......c.c..."],
            comp_voice: &["organ", "electric-piano"],
            lead_voice: &["vibes", "pluck"],
            sevenths: true,
            ..BASE
        },
        "dnb" => Style {
            family: Family::Break,
            kit: "drums-breakbeat",
            kick: "x.........x.....",
            beat_role: "snare",
            hats: EIGHTHS,
            bass: &["R ~ ~ ~ ~ ~ ~ ~ ~ ~ R ~ ~ ~ ~ ~", "R ~ ~ ~ ~ ~ R ~ ~ ~ ~ ~ F ~ ~ ~"],
            bass_simple: "R ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~",
            bass_voice: &["drop-bass", "sub-bass"],
            bass_len: 6,
            pad_up: 1,
            pad_voice: &["warm-pad", "strings", "glass-pad"],
            lead_voice: &["bright-pluck", "fm-bell"],
            alt_voice: &["music-box", "vibes"],
            minor: &[0, 1, 3],
            master: 0.9,
            drive: 0.0,
            ..BASE
        },
        "dubstep" => Style {
            family: Family::Break,
            kit: "drums",
            kick: "x.........x.....",
            beat_role: "snare",
            beat: "........x.......",
            fill: "........x...x.xx",
            hats: EIGHTHS,
            hats2: "x.x.x.xxx.x.x.xx",
            bass: &["R ~ ~ ~ ~ ~ R ~ ~ ~ R ~ R ~ ~ ~", "R ~ ~ ~ R ~ ~ ~ ~ ~ R ~ ~ ~ O ~"],
            bass_simple: "R ~ ~ ~ ~ ~ ~ ~ R ~ ~ ~ ~ ~ ~ ~",
            bass_voice: &["drop-bass", "fm-bass"],
            bass_len: 3,
            pad_voice: &["dark-pad"],
            lead_voice: &["fm-bell", "music-box", "bright-pluck"],
            minor: &[0, 1, 3],
            master: 0.9,
            drive: 0.0,
            ..BASE
        },
        "trap" => Style {
            family: Family::Song,
            kit: "drums-808",
            kick: "x......x..x.....",
            beat: "........x.......",
            fill: "........x.....xx",
            hats: EIGHTHS,
            hats2: "x.x.x.t.x.x.r.x.",
            bass: &["R! ~ ~ ~ ~ ~ ~ R ~ ~ R ~ ~ ~ ~ ~", "R! ~ ~ ~ ~ ~ ~ R ~ ~ O^ ~ ~ ~ F ~"],
            bass_simple: "R ~ ~ ~ ~ ~ ~ ~ ~ ~ R ~ ~ ~ ~ ~",
            bass_voice: &["sub-bass", "drop-bass"],
            bass_len: 4,
            pad_voice: &["dark-pad"],
            lead_voice: &["fm-bell", "music-box", "piano"],
            alt_voice: &["flute", "kalimba"],
            minor: &[0, 1, 3],
            master: 0.9,
            drive: 0.0,
            ..BASE
        },
        "speedcore" => Style {
            kit: "drums",
            bass_voice: &["drop-bass"],
            bass: &["~ ~ R ~ ~ ~ R ~ ~ ~ R ~ ~ ~ R ~"],
            pad_voice: &["dark-pad"],
            lead_voice: &["hoover", "square-lead"],
            alt_voice: &["fm-bell"],
            minor: &[0, 1],
            master: 0.9,
            drive: 0.0,
            ..BASE
        },
        "metal" => Style {
            family: Family::Song,
            kit: "drums",
            kick: "x.....x.x.......",
            beat_role: "snare",
            hats: "x...x...x...x...",
            hats2: EIGHTHS,
            bass: &["R ~ R ~ R ~ R ~ R ~ R ~ R ~ R ~", "R R R ~ R R R ~ R R R ~ R ~ R ~"],
            bass_simple: "R ~ ~ ~ R ~ ~ ~ R ~ ~ ~ R ~ ~ ~",
            bass_voice: &["bass", "drop-bass"],
            comp: &["c.c.c.c.c.c.c.c.", "c.cc.cc.c.cc.c.."],
            comp_voice: &["distorted-guitar"],
            pad_voice: &["dark-pad", "strings"],
            lead_voice: &["distorted-lead", "electric-guitar"],
            alt_voice: &["electric-guitar", "strings"],
            minor: &[1, 0],
            master: 0.9,
            drive: 0.0,
            ..BASE
        },
        "country" => Style {
            family: Family::Song,
            kit: "drums",
            kick: "x.......x.......",
            beat_role: "snare",
            hats: EIGHTHS,
            hats2: EIGHTHS,
            bass: &["R ~ ~ ~ ~ ~ ~ ~ F ~ ~ ~ ~ ~ ~ ~", "R ~ ~ ~ ~ ~ ~ ~ F ~ ~ ~ ~ ~ N ~"],
            bass_simple: "R ~ ~ ~ ~ ~ ~ ~ F ~ ~ ~ ~ ~ ~ ~",
            bass_voice: &["bass"],
            bass_len: 4,
            comp: &["....c.......c...", "c.c.c.c.c.c.c.c."],
            comp_voice: &["acoustic-guitar", "piano"],
            pad_voice: &["strings", "organ"],
            lead_voice: &["electric-guitar", "piano"],
            alt_voice: &["strings", "flute"],
            major: &[2, 3, 0],
            minor: &[0, 1],
            ..BASE
        },
        "blues" => Style {
            family: Family::Blues,
            kit: "drums",
            kick: "x.......x.......",
            beat_role: "snare",
            hats: EIGHTHS,
            hats2: EIGHTHS,
            bass: &["R ~ R ~ F ~ F ~ S ~ S ~ F ~ F ~", "R ~ T ~ F ~ S ~ V ~ S ~ F ~ T ~"],
            bass_simple: "R ~ ~ ~ F ~ ~ ~ R ~ ~ ~ F ~ ~ ~",
            bass_voice: &["bass"],
            comp: &["....c.......c...", "c.....c.c......."],
            comp_voice: &["piano", "organ"],
            comp_len: 3,
            pad_voice: &["organ"],
            lead_voice: &["sax", "electric-guitar", "trumpet"],
            alt_voice: &["piano", "organ"],
            lead_len: 3,
            explicit_minor: &BLUES,
            explicit_major: &BLUES,
            cells: &CELLS_SLOW,
            ..BASE
        },
        "funk" => Style {
            family: Family::Song,
            kit: "drums-breakbeat",
            kick: "x......x..x.....",
            beat_role: "snare",
            beat: "....x..g.g..x..g",
            fill: "....x..g.g..x.xx",
            hats: SIXTEENTHS,
            hats2: SIXTEENTHS,
            bass: &["R ~ ~ O ~ ~ R ~ ~ R ~ ~ O ~ F ~", "R ~ ~ R ~ ~ O ~ ~ ~ R ~ O ~ F^ ~", "R ~ O ~ ~ R ~ O ~ ~ R ~ ~ F O ~"],
            bass_simple: "R ~ ~ ~ ~ ~ R ~ ~ ~ R ~ ~ ~ ~ ~",
            bass_voice: &["bass"],
            comp: &["..c..c....c..c..", "c..c...c..c.c..."],
            comp_voice: &["clavinet", "electric-guitar"],
            comp_len: 1,
            pad_voice: &["organ", "strings"],
            lead_voice: &["brass", "sax", "trumpet"],
            alt_voice: &["electric-piano", "organ"],
            explicit_minor: &FUNK_MINOR,
            explicit_major: &FUNK_MAJOR,
            cells: &CELLS_FUNK,
            master: 0.9,
            drive: 0.0,
            ..BASE
        },
        "reggae" => Style {
            family: Family::Song,
            kit: "drums-cr78",
            kick: "........x.......",
            beat_role: "snare",
            beat: "........x.......",
            fill: "........x...x.xx",
            hats: EIGHTHS,
            hats2: EIGHTHS,
            bass: &["~ ~ ~ ~ R ~ ~ R ~ ~ F ~ O ~ ~ ~", "R ~ ~ ~ ~ ~ R ~ F ~ ~ ~ O ~ F ~"],
            bass_simple: "R ~ ~ ~ ~ ~ ~ ~ F ~ ~ ~ ~ ~ ~ ~",
            bass_voice: &["bass", "sub-bass"],
            bass_len: 3,
            comp: &["....c.......c...", "..c...c...c...c."],
            comp_voice: &["organ", "electric-guitar", "piano"],
            pad_voice: &["organ"],
            lead_voice: &["flute", "sax", "trumpet", "kalimba"],
            alt_voice: &["organ", "vibes"],
            vel: Vel { kick: (92, 102), beat: (74, 88), comp: (72, 86), pad: (64, 76), bass: (104, 116), ..VEL },
            major: &[3, 6, 0],
            minor: &[7, 6],
            master: 1.0,
            drive: 0.7,
            ..BASE
        },
        "jazz" => Style {
            family: Family::Jazz,
            kit: "drums",
            kick: "x...x...x...x...",
            beat_role: "snare",
            beat: "......g.......g.",
            fill: "......g.....g.gg",
            hats: "x...x.x.x...x.x.",
            hats2: "x...x.x.x...x.x.",
            bass: &["R ~ ~ ~ T ~ ~ ~ F ~ ~ ~ N ~ ~ ~", "R ~ ~ ~ F ~ ~ ~ S ~ ~ ~ N ~ ~ ~", "R ~ ~ ~ O ~ ~ ~ F ~ ~ ~ N ~ ~ ~"],
            bass_simple: "R ~ ~ ~ ~ ~ ~ ~ F ~ ~ ~ ~ ~ ~ ~",
            bass_voice: &["bass"],
            bass_len: 4,
            comp: &["c.....c.........", "...c......c.....", "c.......c..c...."],
            comp_voice: &["piano", "electric-piano"],
            comp_len: 4,
            pad_voice: &["strings", "warm-pad"],
            lead_voice: &["sax", "trumpet", "vibes", "flute"],
            alt_voice: &["piano", "vibes"],
            lead_len: 3,
            explicit_minor: &JAZZ_MINOR,
            explicit_major: &JAZZ_MAJOR,
            cells: &CELLS_SLOW,
            vel: Vel { kick: (36, 48), beat: (30, 44), hats: (50, 72), ..VEL },
            ..BASE
        },
        "bossa" => Style {
            family: Family::Jazz,
            kit: "drums-cr78",
            kick: "x.....x.x.....x.",
            beat_role: "snare",
            beat: "x..x..x...x..x..",
            fill: "x..x..x...x..xxx",
            hats: EIGHTHS,
            hats2: SIXTEENTHS,
            bass: &["R ~ ~ ~ ~ ~ F ~ R ~ ~ ~ ~ ~ F ~", "R ~ ~ ~ ~ ~ F ~ F ~ ~ ~ ~ ~ R ~"],
            bass_simple: "R ~ ~ ~ ~ ~ ~ ~ F ~ ~ ~ ~ ~ ~ ~",
            bass_voice: &["bass"],
            bass_len: 4,
            comp: &["c..c..c...c.c...", "c..c..c...c..c.."],
            comp_voice: &["acoustic-guitar"],
            pad_voice: &["strings"],
            lead_voice: &["flute", "sax", "vibes"],
            alt_voice: &["electric-piano", "vibes"],
            lead_len: 3,
            explicit_minor: &BOSSA_MINOR,
            explicit_major: &BOSSA_MAJOR,
            cells: &CELLS_SLOW,
            vel: Vel { kick: (66, 80), beat: (48, 62), hats: (30, 46), comp: (70, 84), pad: (62, 74), ..VEL },
            ..BASE
        },
        "lofi" => Style {
            family: Family::Song,
            kit: "drums-lofi",
            kick: "x.........x.....",
            beat_role: "snare",
            hats: EIGHTHS,
            hats2: EIGHTHS,
            bass: &["R ~ ~ ~ ~ ~ ~ R ~ ~ F ~ ~ ~ ~ ~", "R ~ ~ ~ ~ ~ ~ ~ R ~ ~ F ~ ~ ~ ~"],
            bass_simple: "R ~ ~ ~ ~ ~ ~ ~ R ~ ~ ~ ~ ~ ~ ~",
            bass_voice: &["bass", "sub-bass"],
            bass_len: 4,
            comp: &["c.......c.......", "c.........c....."],
            comp_voice: &["electric-piano", "piano"],
            comp_len: 7,
            pad_voice: &["warm-pad"],
            lead_voice: &["vibes", "kalimba", "flute"],
            alt_voice: &["music-box", "electric-piano"],
            sevenths: true,
            minor: &[2, 0, 4],
            major: &[7, 1],
            cells: &CELLS_SLOW,
            vel: Vel { kick: (92, 102), beat: (74, 88), hats: (36, 54), pad: (64, 76), comp: (70, 84), ..VEL },
            master: 1.0,
            drive: 0.7,
            ..BASE
        },
        "ambient" => Style {
            family: Family::Chill,
            kit: "drums",
            kick: "",
            beat: "",
            fill: "",
            hats: OFFHATS,
            hats2: OFFHATS,
            bass: &["R ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~"],
            bass_simple: "R ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~",
            bass_voice: &["sub-bass"],
            bass_len: 16,
            pad_voice: &["am-pad", "glass-pad", "warm-pad"],
            lead_voice: &["music-box", "kalimba", "fm-bell"],
            alt_voice: &["vibes", "kalimba"],
            lead_len: 6,
            arp_voice: &["kalimba", "bright-pluck"],
            major: &[6, 0, 1],
            minor: &[5, 0],
            bars_per_chord: 2,
            cells: &CELLS_AMBIENT,
            vel: Vel { hats: (26, 40), bass: (104, 116), pad: (74, 88), lead: (90, 104), arp: (50, 62), ..VEL },
            master: 1.0,
            drive: 0.7,
            ..BASE
        },
        _ => BASE,
    }
}

// ---------- the mix stage (seeded@6) ----------

/// A part's job in the mix, for gain staging.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Role {
    Kick,
    /// The backbeat (a clap or a snare).
    Beat,
    /// The build's snare roll.
    Roll,
    Hats,
    Bass,
    Pad,
    Comp,
    Lead,
    Arp,
}

/// seeded@6's mix stage, calibrated with `beatscript listen` over seeded@5's genres and seeds. What it has to work with: the
/// engine balances each deck's parts against each other on its own (djrust `MixBalance`: a part moves at most 6 dB toward its
/// place) and brings each deck to one loudness, so deck A's drums and deck B's bass, chords and hook come out as loud as each
/// other, and a velocity moves a part only by what is left past that trim. So the stage:
///
/// - trims the decks (`deck A: trim`, a clean gain before the fader): the drums up, the music under them, so the kick and the
///   bass anchor the mix and the chords sit at or under the kick; by family, and by genre where one genre's voices need it
///   (metal's and funk's guitar comp, reggae's sparse one-drop);
/// - moves the velocities far enough to get past the engine's trim (the chords, the hook and the arp down, the bass up, the
///   hats and the build's roll a little down);
/// - ducks deck B under the kick wherever the kick and the bass play together, letting go over an eighth note;
/// - keeps the bass's root between E1 and D#2 (41 Hz to 78 Hz), out of the kick's sub; seeded@5 put it an octave lower in
///   half the keys, at 22 Hz to 31 Hz, under the kick and under most speakers;
/// - takes the hook up an octave, out of the chords' register;
/// - holds the resonance of a build's high-pass sweep down (its peak was the song's true peak);
/// - sets a lighter master drive, so the song lands near -14 LUFS with its true peak under -1 dBTP (each deck's own limiter
///   holds its peaks at -1 dBTP).
///
/// seeded@5 has none of it ([`Mix::of`] with `staged` false changes nothing).
struct Mix {
    /// seeded@8: how the genre's parts and sections are balanced (None before it).
    balance: Option<Balance>,
    /// seeded@9: the levels without the distortion (None before it).
    clean: Option<Clean>,
    staged: bool,
    /// seeded@7: each pitched part's velocities moved by its voice's measured loudness ([`Mix::voice_gain`]).
    voiced: bool,
    master: f64,
    drive: f64,
    /// Deck A's and deck B's trims, dB.
    trim: (f64, f64),
    /// dB deck B ducks under the kick (None: no duck).
    duck: Option<f64>,
    /// The master filter's resonance under a build's high-pass sweep (None: the engine's own).
    sweep_resonance: Option<f64>,
}

/// seeded@8's balance, set against the targets in djrust's `fx::master_targets` (docs/beatscript/auto-master.md has the numbers
/// before and after). What seeded@7 measured outside them, and what is done about it:
///
/// - every genre stepped more than 6 LU into its breakdown or its outro (dnb 10): a breakdown's chords and melody play harder
///   under a more open filter, and an outro fades to a little over half instead of a third. Drum and bass, dubstep, garage and
///   funk (their first bars have no kick on the beat), so their intros (and outros) stand higher too;
/// - acid was thick at 250 Hz to 500 Hz, bright over 2 kHz and thin at 60 Hz to 250 Hz against the reference: its bass line an
///   octave lower (in the octave every other genre's bass has), the drums over the kick and the chords softer;
/// - dnb's drums stood over its pads: deck B up against deck A, the build's roll softer;
/// - trap was dull over 2 kHz: the clap and hats up, the kit's low end down;
/// - reggae's bass and chords crowded 250 Hz to 500 Hz: the drums up, the music down.
#[derive(Clone, Copy)]
struct Balance {
    /// What the velocities of the hats, the backbeat, the build's roll and the chords are multiplied by.
    hats: f64,
    beat: f64,
    roll: f64,
    chords: f64,
    /// And the chords' and melody's in a breakdown.
    break_chords: f64,
    break_lead: f64,
    /// The genre starts with no kick: a higher intro and outro.
    lifted: bool,
    /// Octaves the bass moves.
    bass: i64,
    /// Deck trims in place of the family's.
    trim: Option<(f64, f64)>,
    /// Deck A's EQ (low, high), dB.
    eq: Option<(i64, i64)>,
}

impl Balance {
    fn of(genre: &str, family: Family) -> Balance {
        let b = Balance { hats: 1.0, beat: 1.0, roll: 1.0, chords: 1.0, break_chords: 2.0, break_lead: 1.6, lifted: family == Family::Break || matches!(genre, "funk" | "garage"), bass: 0, trim: None, eq: None };
        match genre {
            "acid" => Balance { hats: 0.6, beat: 0.6, roll: 0.6, chords: 0.6, break_chords: 2.4, break_lead: 2.0, bass: -1, ..b },
            "trap" => Balance { hats: 1.6, beat: 1.4, trim: Some((4.0, 0.5)), eq: Some((-3, 3)), ..b },
            "reggae" => Balance { trim: Some((6.0, 0.5)), ..b },
            "dnb" => Balance { roll: 0.85, break_chords: 3.0, break_lead: 2.0, trim: Some((2.0, 0.0)), ..b },
            _ => b,
        }
    }

    /// The factor on a role's velocities in a section.
    fn vel(&self, role: Role, kind: Kind) -> f64 {
        match role {
            Role::Hats => self.hats,
            Role::Beat => self.beat,
            Role::Roll => self.roll,
            Role::Pad | Role::Comp => match kind {
                Kind::Break => self.break_chords,
                Kind::Outro if self.lifted => self.chords * 2.0,
                Kind::Outro => self.chords * 1.4,
                Kind::Intro if self.lifted => self.chords * 1.6,
                _ => self.chords,
            },
            Role::Lead if kind == Kind::Break => self.break_lead,
            _ => 1.0,
        }
    }
}

/// seeded@9's levels: seeded@8 without `master: drive`. That line is the DJ's distortion, a wave shaper on each whole deck
/// (djrust `tone_distortion`: at 0.4 it lifts what is quiet by 13.6 dB and holds full scale to -9 dB), so it flattened the
/// kick and the snare and pulled the hats, the clap and the chords up around them. A drop kept 7 to 9 dB between its loudness
/// and its peaks, where the boxes' authored songs keep 12 to 14, and sounded too loud and cut off at any volume. In dnb and funk
/// the hats came out as the loudest part.
///
/// Without it the parts are at the levels their velocities say, and seeded@8's were written for the distortion, so each genre
/// has its own here. They were fitted with the stems of three seeds (`tools/genmix/README.md`, "The levels (seeded@9)"): the
/// kick and the bass in front, then the snare or the clap, the hook and the chords, and the hats.
#[derive(Clone, Copy)]
struct Clean {
    /// What each role's velocities are multiplied by, on top of seeded@8's. (A snare that is at full velocity already is brought
    /// up by the kick coming down: the engine holds the deck's loudness.)
    kick: f64,
    beat: f64,
    hats: f64,
    bass: f64,
    chords: f64,
    lead: f64,
    arp: f64,
    /// The chords' and the hook's, again, in an intro and a breakdown.
    quiet: f64,
    /// What a build's deck levels are multiplied by: dnb's and dubstep's were louder than the drop they lead to.
    build: f64,
    /// Octaves the bass moves: dnb's line sat on the kick's 60 to 250 Hz, with nothing under 60.
    octave: i64,
    /// Deck A's and deck B's trims, dB, in place of seeded@8's.
    trim: (f64, f64),
    /// Deck A's EQ (low, high), dB, in place of seeded@8's.
    eq: Option<(i64, i64)>,
}

impl Clean {
    #[rustfmt::skip]
    fn of(genre: &str) -> Clean {
        let c = Clean { kick: 1.0, beat: 1.0, hats: 1.0, bass: 1.0, chords: 2.0, lead: 2.0, arp: 2.0, quiet: 1.0, build: 1.0, octave: 0, trim: (2.5, 0.5), eq: None };
        match genre {
            "acid" => Clean { kick: 0.65, beat: 0.95, hats: 0.6, bass: 1.0, chords: 0.69, lead: 1.76, trim: (1.5, 1.5), quiet: 0.97, ..c },
            "ambient" => Clean { kick: 1.0, beat: 1.0, hats: 0.85, bass: 0.7, chords: 3.4, lead: 3.4, arp: 3.4, trim: (4.0, 4.0), ..c },
            "blues" => Clean { kick: 1.0, beat: 0.7, hats: 2.2, bass: 1.0, chords: 2.25, lead: 2.3, trim: (2.5, 0.5), quiet: 0.6, ..c },
            "bossa" => Clean { kick: 1.0, beat: 1.35, hats: 2.05, bass: 1.0, chords: 1.95, lead: 2.1, trim: (2.5, 0.5), quiet: 0.6, ..c },
            "country" => Clean { kick: 0.9, beat: 1.35, hats: 1.45, bass: 1.0, chords: 1.3, lead: 2.15, trim: (2.0, 1.0), quiet: 0.6, ..c },
            "deephouse" => Clean { kick: 0.7, beat: 1.35, hats: 0.7, bass: 1.0, chords: 1.9, lead: 1.9, trim: (2.5, 0.5), quiet: 0.6, ..c },
            "dnb" => Clean { kick: 0.65, beat: 1.35, hats: 0.75, bass: 0.6, chords: 0.96, lead: 2.31, trim: (2.0, -1.0), build: 0.6, octave: -1, ..c },
            "dubstep" => Clean { kick: 1.0, beat: 0.85, hats: 1.55, bass: 1.0, chords: 1.1, lead: 2.0, trim: (2.0, -0.5), build: 0.75, ..c },
            "edm" => Clean { kick: 0.65, beat: 1.35, hats: 0.75, bass: 1.0, chords: 1.85, lead: 1.85, arp: 0.95, trim: (1.5, 1.5), quiet: 0.6, ..c },
            "electro" => Clean { kick: 1.0, beat: 1.2, hats: 3.1, bass: 1.0, chords: 1.2, lead: 1.5, arp: 1.1, trim: (1.0, 2.0), quiet: 0.6, ..c },
            "funk" => Clean { kick: 1.0, beat: 1.15, hats: 0.35, bass: 1.0, chords: 2.1, lead: 1.9, trim: (2.5, -1.0), eq: Some((1, 0)), ..c },
            "garage" => Clean { kick: 0.65, beat: 1.35, hats: 0.9, bass: 1.0, chords: 1.6, lead: 2.55, trim: (1.5, 0.0), ..c },
            "house" => Clean { kick: 0.65, beat: 1.35, hats: 0.7, bass: 1.0, chords: 1.55, lead: 2.4, trim: (2.0, 1.0), quiet: 0.6, ..c },
            "italo" => Clean { kick: 0.7, beat: 1.35, hats: 0.65, bass: 1.0, chords: 1.15, lead: 1.55, arp: 1.45, trim: (2.0, 1.0), quiet: 0.6, ..c },
            "jazz" => Clean { kick: 0.65, beat: 1.35, hats: 1.8, bass: 1.0, chords: 1.55, lead: 1.9, trim: (2.5, 0.5), quiet: 0.6, ..c },
            "lofi" => Clean { kick: 1.0, beat: 0.9, hats: 3.35, bass: 1.0, chords: 1.95, lead: 4.3, trim: (2.5, 0.5), ..c },
            "metal" => Clean { kick: 0.65, beat: 1.35, hats: 1.8, bass: 1.0, chords: 1.55, lead: 3.15, trim: (1.0, -0.5), quiet: 0.6, ..c },
            "reggae" => Clean { kick: 0.65, beat: 1.35, hats: 1.0, bass: 1.0, chords: 1.55, lead: 4.27, trim: (5.5, 1.0), ..c },
            "speedcore" => Clean { kick: 0.65, beat: 1.35, hats: 0.85, bass: 1.0, chords: 1.1, lead: 1.7, trim: (2.0, 1.0), ..c },
            "synthwave" => Clean { kick: 0.65, beat: 1.35, hats: 1.8, bass: 1.0, chords: 1.45, lead: 2.15, arp: 1.1, trim: (1.0, 2.0), quiet: 0.6, ..c },
            "techno" => Clean { kick: 0.65, beat: 1.35, hats: 0.75, bass: 1.0, chords: 1.9, lead: 4.65, trim: (2.5, 0.5), quiet: 0.6, ..c },
            "trance" => Clean { kick: 0.65, beat: 1.35, hats: 0.75, bass: 1.0, chords: 1.65, lead: 2.16, arp: 1.95, trim: (2.0, 1.5), quiet: 0.7, ..c },
            "trap" => Clean { kick: 0.5, beat: 1.35, hats: 1.0, bass: 1.0, chords: 1.65, lead: 2.76, trim: (3.5, 0.0), eq: Some((-5, 5)), ..c },
            _ => c,
        }
    }

    /// The factor on a role's velocities in a section.
    fn vel(&self, role: Role, kind: Kind) -> f64 {
        let quiet = if matches!(kind, Kind::Intro | Kind::Break) { self.quiet } else { 1.0 };
        match role {
            Role::Kick => self.kick,
            Role::Beat => self.beat,
            Role::Hats => self.hats,
            Role::Roll => 1.0,
            Role::Bass => self.bass,
            Role::Pad | Role::Comp => self.chords * quiet,
            Role::Lead => self.lead * quiet,
            Role::Arp => self.arp,
        }
    }
}

impl Mix {
    fn of(staged: bool, voiced: bool, balanced: bool, clean: bool, genre: &str, family: Family) -> Mix {
        if !staged {
            return Mix { balance: None, clean: None, staged, voiced: false, master: 1.0, drive: 0.0, trim: (0.0, 0.0), duck: None, sweep_resonance: None };
        }
        let duck = match family {
            Family::Club | Family::Break => Some(9.0),
            Family::Song => Some(6.0),
            Family::Blues | Family::Jazz => Some(5.0),
            Family::Chill => None,
        };
        let trim = match (genre, family) {
            ("metal", _) => (2.0, -1.5),
            ("funk", _) => (2.5, -1.0),
            ("reggae", _) => (4.0, 1.5),
            (_, Family::Chill) => (4.0, 4.0),
            (_, Family::Break) => (2.5, -1.0),
            _ => (2.5, 0.5),
        };
        let balance = balanced.then(|| Balance::of(genre, family));
        let trim = balance.and_then(|b| b.trim).unwrap_or(trim);
        let clean = clean.then(|| Clean::of(genre));
        let trim = clean.map_or(trim, |c| c.trim);
        Mix { balance, clean, staged, voiced, master: 1.0, drive: if clean.is_some() { 0.0 } else { 0.4 }, trim, duck, sweep_resonance: Some(0.15) }
    }

    /// What each role's velocities are multiplied by: far enough to get past the engine's balance trim.
    fn gain(role: Role) -> f64 {
        match role {
            Role::Kick | Role::Beat => 1.0,
            Role::Roll | Role::Hats => 0.7,
            Role::Bass => 1.15,
            Role::Pad => 0.16,
            Role::Comp => 0.28,
            Role::Lead => 0.25,
            Role::Arp => 0.4,
        }
    }

    /// The velocities `v` (as seeded@5 wrote them for the role and the section) scaled by the role's gain, the whole range, so
    /// a section's own moves (an intro's -8, a breakdown's +4) keep their shape.
    fn vel(&self, role: Role, v: (i64, i64)) -> (i64, i64) {
        if !self.staged {
            return v;
        }
        let k = Self::gain(role);
        let scale = |x: i64| ((x as f64 * k).round() as i64).clamp(1, 127);
        (scale(v.0), scale(v.1))
    }

    /// [`Mix::vel`] for a pitched part on `voice`: seeded@6's velocities, and in seeded@7 those times the voice's gain
    /// ([`Mix::voice_gain`]), so a quiet voice plays harder and a loud one softer, each role at its own level whatever voice
    /// the seed picked.
    fn vel_on(&self, role: Role, voice: &str, oct: i64, v: (i64, i64)) -> (i64, i64) {
        if !self.voiced {
            return self.vel(role, v);
        }
        let k = Self::gain(role) * self.voice_gain(role, voice, oct);
        let scale = |x: i64| ((x as f64 * k).round() as i64).clamp(1, 127);
        (scale(v.0), scale(v.1))
    }

    /// The role's place in the voice table ([`crate::voice_levels`]): the chords, the hook and the arp. The bass is measured
    /// there too (so the drift check hears every voice) but keeps seeded@6's velocities: it already plays at or near full
    /// velocity, where the engine's loudness stage holds every bass voice at one level, and seeded@6's duck and trims are
    /// calibrated on it.
    fn table_role(role: Role) -> Option<&'static str> {
        match role {
            Role::Pad => Some("pad"),
            Role::Comp => Some("comp"),
            Role::Lead => Some("lead"),
            Role::Arp => Some("arp"),
            Role::Bass | Role::Kick | Role::Beat | Role::Roll | Role::Hats => None,
        }
    }

    /// The loudness (LUFS, as the voice table measures it: the role's reference program, the part alone on its deck, at the
    /// role's working velocity) a role's voice is moved to. Calibrated with listen over the genres' seeds (tools/genmix/README.md).
    fn target(&self, role: Role) -> f64 {
        match role {
            Role::Pad => VT_PAD,
            Role::Comp => VT_COMP,
            Role::Lead => VT_LEAD,
            Role::Arp => VT_ARP,
            Role::Bass | Role::Kick | Role::Beat | Role::Roll | Role::Hats => 0.0,
        }
    }

    /// How far (dB) a role's velocity can rise from its working velocity to 127 (`20 log10(127 / working)`, written out).
    fn lift(role: Role) -> f64 {
        match role {
            Role::Pad => LIFT_PAD,
            Role::Comp | Role::Arp => LIFT_COMP_ARP,
            Role::Lead => LIFT_LEAD,
            Role::Bass | Role::Kick | Role::Beat | Role::Roll | Role::Hats => 0.0,
        }
    }

    /// A voice's level (LUFS, at the role's working velocity) at octave `oct`: the table's `alt` at the role's other octave, or
    /// nearer to it than to the probe octave, else its `hi`.
    fn level_at(role: &str, l: &crate::voice_levels::VoiceLevel, oct: i64) -> f64 {
        let (probe, alt) = crate::voice_levels::PROBE_OCT.iter().find(|(r, ..)| *r == role).map_or((oct, oct), |(_, o, a)| (*o, *a));
        if (oct - alt).abs() < (oct - probe).abs() {
            l.alt
        } else {
            l.hi
        }
    }

    /// A voice's slope: how many dB of level a dB of velocity gives it (its two probe levels, a doubled velocity apart), held to
    /// [`MIN_SLOPE`] .. 1.
    fn slope(l: &crate::voice_levels::VoiceLevel) -> f64 {
        ((l.hi - l.lo) / PROBE_SPAN_DB).clamp(MIN_SLOPE, 1.0)
    }

    /// seeded@7: what a part's velocities are multiplied by for its voice, by plain arithmetic on the static voice table (no
    /// rendering): the role's target less the voice's level at the working velocity, divided by the voice's slope (a pluck whose
    /// velocity mostly opens its filter needs more velocity for a decibel than a square lead), rounded to a half-decibel grid of
    /// velocity, and that step's gain read off [`HALF_DB`]. A voice the table does not have, the bass and the drums keep
    /// seeded@6's velocities (1).
    fn voice_gain(&self, role: Role, voice: &str, oct: i64) -> f64 {
        let Some((r, l)) = Self::table_role(role).and_then(|r| crate::voice_levels::level(r, voice).map(|l| (r, l))) else { return 1.0 };
        let vel_db = (self.target(role) - Self::level_at(r, l, oct)) / Self::slope(l);
        let step = (vel_db * 2.0).round().clamp(HALF_DB_LO as f64, HALF_DB_HI as f64) as i64;
        HALF_DB[(step - HALF_DB_LO) as usize]
    }

    /// seeded@7: whether `voice` can play `role` at its target: its level at velocity 127 (the working level plus its slope
    /// times the role's [`Mix::lift`]) is within [`REACH_DB`] of the target. A voice that cannot (the muted pluck as a hook: its
    /// velocity opens its filter more than it adds level, and at 127 it is still 2 dB short) is not picked for the role; the
    /// seed's draw is the same, and the role's first candidate that can reach takes its place ([`Mix::cast`]). seeded@5 and
    /// seeded@6 pick as they always did.
    fn reaches(&self, role: Role, voice: &str, oct: i64) -> bool {
        if !self.voiced {
            return true;
        }
        let Some((r, l)) = Self::table_role(role).and_then(|r| crate::voice_levels::level(r, voice).map(|l| (r, l))) else { return true };
        Self::level_at(r, l, oct) + Self::slope(l) * Self::lift(role) >= self.target(role) - REACH_DB
    }

    /// The voice the seed drew for `role` (`drawn`, from `cands`), or in seeded@7, when it cannot reach the role's target
    /// ([`Mix::reaches`]), the first of `cands` that can (the draw itself is unchanged, so every later pick and the hook are the
    /// same as seeded@6's).
    fn cast(&self, role: Role, drawn: &'static str, cands: &[&'static str], oct: i64) -> &'static str {
        if self.reaches(role, drawn, oct) {
            return drawn;
        }
        cands.iter().copied().filter(|v| web_env().catalog.voices.iter().any(|x| x == v)).find(|v| self.reaches(role, v, oct)).unwrap_or(drawn)
    }

    /// The bass's octave for a key whose tonic is pitch class `pc` (0 = C): seeded@5's, or the staged one that keeps the root
    /// between E1 and D#2.
    fn bass_oct(&self, pc: i64, up: i64) -> i64 {
        let base = match (self.staged, pc) {
            (true, 4..) => 1,
            (true, _) => 2,
            (false, 5..) => 0,
            (false, _) => 1,
        };
        base + up
    }
}

/// seeded@7's register rule: the chords (pad and comp) and the hook kept at least [`REGISTER_GAP`] octaves apart, so the two
/// stop putting most of their power in the same 500 Hz..2 kHz band. seeded@6 sets them one octave apart in any key whose tonic
/// is C..E (and dnb lifts its pad one more). There the hook goes up (no higher than [`LEAD_OCT_MAX`]) when `lifts`: the genre
/// has drums and the hook's voice keeps its level an octave up (the voice table's `alt`, [`hook_lifts`]). Otherwise the chords
/// come down (no lower than [`PAD_OCT_MIN`]): in ambient, whose bass is a drone under held chords, and under a hook voice that
/// fades up there (a bright pluck loses 6.6 dB an octave up, an electric guitar 4.8). What the hook's cap leaves short comes off
/// the chords too. Lowering the chords everywhere took them into the bass's 60..250 Hz (song, blues and jazz bass lines clashed
/// with them there two and a half times as often), so the hook moves when it can. Keys already two octaves apart are left
/// alone. Integer arithmetic on the key, the genre's family and a comparison of two tabled numbers: the same seed gives the
/// same text everywhere.
fn separate(pad_oct: i64, lead_oct: i64, lifts: bool) -> (i64, i64) {
    if lead_oct - pad_oct >= REGISTER_GAP {
        return (pad_oct, lead_oct);
    }
    let lead = if lifts { (pad_oct + REGISTER_GAP).min(LEAD_OCT_MAX).max(lead_oct) } else { lead_oct };
    let pad = pad_oct.min(lead - REGISTER_GAP).max(PAD_OCT_MIN);
    (pad, lead)
}

/// Whether [`separate`] lifts the hook: the genre has drums (not ambient) and the hook's voice, an octave up, loses no more
/// than [`HOOK_LIFT_LOSS_DB`] (the voice table's `alt` against its `hi`; a voice the table lacks lifts).
fn hook_lifts(family: Family, voice: &str) -> bool {
    family != Family::Chill && crate::voice_levels::level("lead", voice).is_none_or(|l| l.alt - l.hi >= -HOOK_LIFT_LOSS_DB)
}

/// How much quieter an octave up a hook's voice may play and still be lifted there ([`hook_lifts`]).
const HOOK_LIFT_LOSS_DB: f64 = 2.0;

/// The octaves seeded@7 keeps between the chords and the hook ([`separate`]).
const REGISTER_GAP: i64 = 2;
/// The highest octave [`separate`] lifts a hook to, and the lowest it takes the chords to.
const LEAD_OCT_MAX: i64 = 6;
const PAD_OCT_MIN: i64 = 3;

// seeded@7's voice targets ([`Mix::target`]), LUFS on the voice table's probe at the role's working velocity.
const VT_PAD: f64 = -21.0;
const VT_COMP: f64 = -22.5;
const VT_LEAD: f64 = -22.0;
const VT_ARP: f64 = -22.5;
/// How far under its target a voice may stay at velocity 127 and still be picked for the role ([`Mix::reaches`]).
const REACH_DB: f64 = 1.5;
/// `20 log10(127 / working velocity)` for the pad (10), the comp and the arp (20) and the hook (24).
const LIFT_PAD: f64 = 22.076074419119138;
const LIFT_COMP_ARP: f64 = 16.055474505839513;
const LIFT_LEAD: f64 = 14.471849584887018;
/// 20 log10 of the voice table's probe span ([`crate::voice_levels::PROBE_SPAN`], 2): the decibels of velocity between a
/// voice's two probe levels.
const PROBE_SPAN_DB: f64 = 6.020599913279624;
/// The least a decibel of velocity is taken to move a voice (a voice that barely answers its velocity is not driven to 127).
const MIN_SLOPE: f64 = 0.3;
/// The velocity grid [`HALF_DB`] covers, in half decibels: -18 dB to +24 dB.
const HALF_DB_LO: i64 = -36;
const HALF_DB_HI: i64 = 48;
/// `10^(step / 40)` for each half-decibel step from [`HALF_DB_LO`] to [`HALF_DB_HI`], written out, so a voice's gain is a
/// table lookup and the same on every platform (no `powf` in generation).
#[rustfmt::skip]
const HALF_DB: [f64; 85] = [
    0.12589254117941673, 0.1333521432163324, 0.14125375446227545, 0.14962356560944334, 0.15848931924611134, 0.16788040181225602,
    0.1778279410038923, 0.18836490894898006, 0.19952623149688797, 0.21134890398366465, 0.22387211385683395, 0.23713737056616552,
    0.251188643150958, 0.26607250597988097, 0.28183829312644537, 0.29853826189179594, 0.31622776601683794, 0.33496543915782767,
    0.35481338923357547, 0.3758374042884442, 0.3981071705534972, 0.4216965034285822, 0.44668359215096315, 0.47315125896148047,
    0.5011872336272722, 0.5308844442309884, 0.5623413251903491, 0.5956621435290105, 0.6309573444801932, 0.6683439175686147,
    0.7079457843841379, 0.7498942093324559, 0.7943282347242815, 0.8413951416451951, 0.8912509381337456, 0.9440608762859234,
    1.0, 1.0592537251772889, 1.1220184543019633, 1.1885022274370185, 1.2589254117941673, 1.333521432163324,
    1.4125375446227544, 1.4962356560944334, 1.5848931924611136, 1.6788040181225603, 1.7782794100389228, 1.8836490894898006,
    1.9952623149688795, 2.113489039836647, 2.2387211385683394, 2.371373705661655, 2.51188643150958, 2.6607250597988097,
    2.8183829312644537, 2.9853826189179595, 3.1622776601683795, 3.3496543915782766, 3.548133892335755, 3.758374042884441,
    3.9810717055349722, 4.216965034285822, 4.466835921509632, 4.731512589614805, 5.011872336272722, 5.3088444423098835,
    5.623413251903491, 5.956621435290105, 6.309573444801933, 6.6834391756861455, 7.079457843841379, 7.498942093324558,
    7.943282347242816, 8.413951416451951, 8.912509381337454, 9.440608762859233, 10.0, 10.592537251772887,
    11.220184543019636, 11.885022274370183, 12.589254117941675, 13.33521432163324, 14.12537544622754, 14.962356560944336,
    15.848931924611133,
];

// ---------- the parts ----------

/// Sixteen steps of a drum pattern, as the program writes them.
fn drum_steps(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'x' => "x",
            'g' => "x.",
            'a' => "x!",
            'r' => "[x x]",
            't' => "[x x x]",
            _ => "~",
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Where a chord's root sits in the bass: degrees counted from the tonic an octave up, so the roots stay within a fifth
/// either side of it (VI and VII below, ii to iv above).
fn bass_base(root: i64) -> i64 {
    if root <= 3 {
        root + 7
    } else {
        root
    }
}

/// One bar of a bass figure over `chord`, `next` the chord after it.
fn bass_bar(fig: &str, chord: &Chord, next: &Chord) -> String {
    let base = bass_base(chord.root);
    let terms: Vec<String> = fig
        .split_whitespace()
        .map(|t| {
            let (head, marks) = t.split_at(1);
            let off = match head {
                "R" => 0,
                "T" => 2,
                "F" => 4,
                "S" => 5,
                "V" => 6,
                "O" => 7,
                "N" => bass_base(next.root) - 1 - base,
                _ => return "~".to_string(),
            };
            format!("{}{marks}", (base + off).max(0) + 1)
        })
        .collect();
    format!("[{}]", terms.join(" "))
}

/// One bar of the chord rhythm `fig` (`c` a hit) on `chord`.
fn comp_bar(fig: &str, chord: &Chord) -> String {
    let terms: Vec<&str> = fig.chars().map(|c| if c == 'c' { chord.text.as_str() } else { "~" }).collect();
    format!("[{}]", terms.join(" "))
}

// ---------- the hook ----------

/// The hook's lowest and highest degree (0-based: 0 is the tonic, 7 the tonic an octave up).
const HOOK_LO: i64 = 0;
const HOOK_HI: i64 = 8;

fn chord_tone(d: i64, c: &Chord) -> bool {
    (d - c.root).rem_euclid(7) % 2 == 0 && (d - c.root).rem_euclid(7) <= 4
}

fn allowed(d: i64, key: &Key) -> bool {
    key.pent.is_none_or(|p| p.contains(&(d.rem_euclid(7) + 1)))
}

/// The chord tones of `c` in the hook's range that the key's hook may use, nearest `from` first.
fn tones_near(c: &Chord, key: &Key, from: i64) -> Vec<i64> {
    let mut v: Vec<i64> = (HOOK_LO..=HOOK_HI).filter(|d| chord_tone(*d, c) && allowed(*d, key)).collect();
    if v.is_empty() {
        v = (HOOK_LO..=HOOK_HI).filter(|d| chord_tone(*d, c)).collect();
    }
    v.sort_by_key(|d| ((d - from).abs(), *d));
    v
}

fn snap(d: i64, key: &Key) -> i64 {
    if allowed(d, key) {
        return d;
    }
    for k in 1..4 {
        for c in [d - k, d + k] {
            if (HOOK_LO..=HOOK_HI).contains(&c) && allowed(c, key) {
                return c;
            }
        }
    }
    d
}

fn hits(cell: &str) -> Vec<usize> {
    cell.char_indices().filter(|(_, c)| *c == 'x').map(|(i, _)| i).collect()
}

/// A bar of the hook: (step, degree 0-based).
type Bar = Vec<(usize, i64)>;

/// The motif: a bar on `cell` over `c`, strong steps on chord tones, the rest stepping between them.
fn motif(rng: &mut Rng, cell: &str, c: &Chord, key: &Key) -> Bar {
    let steps = hits(cell);
    let start_opts: Vec<i64> = tones_near(c, key, 4).into_iter().filter(|d| (2..=5).contains(d)).collect();
    let mut cur = if start_opts.is_empty() { 4 } else { start_opts[rng.int(start_opts.len().min(3))] };
    let mut dir: i64 = if rng.chance(0.6) { 1 } else { -1 };
    let mut out = vec![(steps[0], cur)];
    for (i, &s) in steps.iter().enumerate().skip(1) {
        if i == steps.len() / 2 && rng.chance(0.6) {
            dir = -dir;
        }
        let next = if s % 4 == 0 {
            // a strong step: the next chord tone the way the line is going (else the nearest other one, and turn)
            let others: Vec<i64> = tones_near(c, key, cur).into_iter().filter(|d| *d != cur).collect();
            match others.iter().find(|d| (**d - cur) * dir > 0) {
                Some(d) if rng.chance(0.85) => *d,
                _ => match others.first() {
                    Some(d) => {
                        dir = if *d > cur { 1 } else { -1 };
                        *d
                    }
                    None => cur,
                },
            }
        } else {
            let r = rng.0.next();
            if r < 0.65 {
                snap(cur + dir, key)
            } else if r < 0.85 {
                snap(cur + 2 * dir, key)
            } else {
                cur
            }
        };
        let next = if next < HOOK_LO || next > HOOK_HI {
            dir = -dir;
            snap((cur + dir).clamp(HOOK_LO, HOOK_HI), key)
        } else {
            next
        };
        out.push((s, next));
        cur = next;
    }
    out
}

/// `m` moved onto chord `to` (from `from`): the same shape on the new root, the octave that sits nearest `prev`.
fn sequence(m: &Bar, from: &Chord, to: &Chord, prev: i64, key: &Key) -> Bar {
    let mut shift = (to.root - from.root).rem_euclid(7);
    if shift > 3 {
        shift -= 7;
    }
    // the shape kept whole: in the hook's range if an octave fits, else up to a third over its top (a phrase may peak
    // there), and only then pressed into the range
    let mut best: Option<(i64, Bar)> = None;
    for top in [HOOK_HI, HOOK_HI + 2] {
        for oct in [-7, 0, 7] {
            let bar: Bar = m.iter().map(|(s, d)| (*s, d + shift + oct)).collect();
            if bar.iter().any(|(_, d)| *d < HOOK_LO || *d > top) {
                continue;
            }
            let dist = (bar[0].1 - prev).abs();
            if best.as_ref().is_none_or(|(b, _)| dist < *b) {
                best = Some((dist, bar));
            }
        }
        if best.is_some() {
            break;
        }
    }
    let bar = best.map(|(_, b)| b).unwrap_or_else(|| m.iter().map(|(s, d)| (*s, (d + shift).clamp(HOOK_LO, HOOK_HI))).collect());
    bar.into_iter().map(|(s, d)| (s, if s % 4 == 0 { d } else { snap(d, key) })).collect()
}

/// The answer bar over `c`: the motif's first half on `c`, then one long note that leads home (`home`: the chord tone
/// nearest the tonic; else nearest the fifth, a question).
fn answer(m: &Bar, from: &Chord, c: &Chord, prev: i64, key: &Key, home: bool) -> Bar {
    let seq = sequence(m, from, c, prev, key);
    let mut bar: Bar = seq.into_iter().filter(|(s, _)| *s < 8).collect();
    let last = bar.last().map_or(prev, |(_, d)| *d);
    let target = if home { [0, 7] } else { [4, 4] };
    let mut tones = tones_near(c, key, last);
    tones.sort_by_key(|d| (target.iter().map(|t| (d - t).abs()).min().unwrap_or(0), (d - last).abs()));
    let end = tones.first().copied().unwrap_or(last);
    let at = if bar.last().is_some_and(|(s, _)| *s >= 6) { 12 } else { 8 };
    bar.push((at, end));
    bar
}

fn phrase(rng: &mut Rng, chords: &[Chord], cell: &str, key: &Key, m: Option<(&Bar, &Chord)>, home: bool, prev: i64) -> (Bar, Vec<Bar>) {
    let (mot, from) = match m {
        Some((b, c)) => (b.clone(), c.clone()),
        None => (motif(rng, cell, &chords[0], key), chords[0].clone()),
    };
    let mut bars = Vec::new();
    let mut last = prev;
    for (i, c) in chords.iter().enumerate() {
        let bar = if i + 1 == chords.len() { answer(&mot, &from, c, last, key, home) } else { sequence(&mot, &from, c, last, key) };
        last = bar.last().map_or(last, |(_, d)| *d);
        bars.push(bar);
    }
    // the third bar reaches up at its end, the tension before the answer
    if chords.len() == 4 && rng.chance(0.5) {
        if let Some((s, d)) = bars[2].last().copied() {
            if let Some(up) = tones_near(&chords[2], key, d).into_iter().find(|t| *t > d && *t - d <= 3) {
                let n = bars[2].len();
                bars[2][n - 1] = (s, up);
            }
        }
    }
    (mot, bars)
}

fn score(bars: &[Bar]) -> f64 {
    let notes: Vec<i64> = bars.iter().flat_map(|b| b.iter().map(|(_, d)| *d)).collect();
    if notes.len() < 2 {
        return -10.0;
    }
    let iv: Vec<i64> = notes.windows(2).map(|w| w[1] - w[0]).collect();
    let n = iv.len() as f64;
    let steps = iv.iter().filter(|d| (1..=2).contains(&d.abs())).count() as f64 / n;
    let repeats = iv.iter().filter(|d| **d == 0).count() as f64 / n;
    let leaps = iv.iter().filter(|d| d.abs() > 4).count() as f64;
    let span = notes.iter().max().unwrap() - notes.iter().min().unwrap();
    let mut distinct = notes.clone();
    distinct.sort_unstable();
    distinct.dedup();
    let peak = notes.iter().max().unwrap();
    let peak_late = bars[0].iter().all(|(_, d)| d < peak);
    3.0 * steps - 4.0 * (repeats - 0.2).max(0.0) - 0.8 * leaps - 0.4 * ((span - 8).max(0) as f64) + if peak_late { 0.5 } else { 0.0 } + if distinct.len() >= 4 { 0.5 } else { 0.0 }
}

/// The hook over the bars' chords (four, eight or twelve bars): eight candidates from the seed, the best by [`score`].
fn hook(rng: &mut Rng, bar_chords: &[Chord], cells: &[&str], key: &Key) -> Vec<Bar> {
    let mut best: Option<(f64, Vec<Bar>)> = None;
    for _ in 0..8 {
        let cell = rng.pick(cells);
        let mut bars: Vec<Bar> = Vec::new();
        let phrases = bar_chords.len() / 4;
        let mut a: Option<(Bar, Chord)> = None;
        let mut prev = 4;
        for p in 0..phrases {
            let chords = &bar_chords[p * 4..p * 4 + 4];
            let last = p + 1 == phrases;
            // two phrases: call and response on one motif; three (the blues): A A B
            let fresh = a.is_none() || (phrases == 3 && p == 2);
            let (m, pb) = if fresh {
                phrase(rng, chords, cell, key, None, last || phrases == 1, prev)
            } else {
                let (am, ac) = a.as_ref().unwrap();
                phrase(rng, chords, cell, key, Some((am, ac)), last, prev)
            };
            if a.is_none() {
                a = Some((m, chords[0].clone()));
            }
            prev = pb.last().and_then(|b| b.last()).map_or(prev, |(_, d)| *d);
            bars.extend(pb);
        }
        let s = score(&bars);
        if best.as_ref().is_none_or(|(b, _)| s > *b) {
            best = Some((s, bars));
        }
    }
    best.map(|(_, b)| b).unwrap_or_default()
}

fn hook_bar_text(bar: &Bar) -> String {
    let mut t = vec!["~".to_string(); 16];
    for (s, d) in bar {
        t[*s] = (d + 1).to_string();
    }
    t.join(" ")
}

// ---------- the form ----------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Intro,
    Verse,
    Build,
    Drop,
    Break,
    Drop2,
    Outro,
}

/// The sections, in the order the arrange plays them: (name, kind, bars).
fn form(family: Family, length: &str) -> Vec<(&'static str, Kind, i64)> {
    use Kind::*;
    let s = |v: &[(&'static str, Kind, i64)]| v.to_vec();
    match (family, length) {
        (Family::Club, "short") => s(&[("intro", Intro, 8), ("buildup", Build, 8), ("drop", Drop, 16), ("outro", Outro, 8)]),
        (Family::Club, "long") => s(&[("intro", Intro, 16), ("groove", Verse, 16), ("buildup", Build, 8), ("drop", Drop, 16), ("breakdown", Break, 16), ("buildup", Build, 8), ("drop2", Drop2, 32), ("outro", Outro, 16)]),
        (Family::Club, "loop") => s(&[("groove", Verse, 16), ("buildup", Build, 8), ("drop", Drop, 16), ("breakdown", Break, 8)]),
        (Family::Club, _) => s(&[("intro", Intro, 8), ("groove", Verse, 16), ("buildup", Build, 8), ("drop", Drop, 16), ("breakdown", Break, 8), ("buildup", Build, 8), ("drop2", Drop2, 16), ("outro", Outro, 8)]),
        (Family::Break, "short") => s(&[("intro", Intro, 8), ("buildup", Build, 8), ("drop", Drop, 16), ("outro", Outro, 8)]),
        (Family::Break, "long") => s(&[("intro", Intro, 16), ("buildup", Build, 8), ("drop", Drop, 32), ("breakdown", Break, 16), ("buildup", Build, 8), ("drop2", Drop2, 32), ("outro", Outro, 16)]),
        (Family::Break, "loop") => s(&[("buildup", Build, 8), ("drop", Drop, 16), ("breakdown", Break, 8)]),
        (Family::Break, _) => s(&[("intro", Intro, 8), ("buildup", Build, 8), ("drop", Drop, 16), ("breakdown", Break, 8), ("buildup", Build, 8), ("drop2", Drop2, 16), ("outro", Outro, 8)]),
        (Family::Song, "short") => s(&[("intro", Intro, 8), ("verse", Verse, 16), ("chorus", Drop, 8), ("outro", Outro, 8)]),
        (Family::Song, "long") => s(&[("intro", Intro, 8), ("verse", Verse, 16), ("chorus", Drop, 8), ("verse", Verse, 16), ("chorus", Drop, 8), ("bridge", Break, 8), ("chorus", Drop, 8), ("chorus2", Drop2, 16), ("outro", Outro, 8)]),
        (Family::Song, "loop") => s(&[("verse", Verse, 16), ("chorus", Drop, 8)]),
        (Family::Song, _) => s(&[("intro", Intro, 8), ("verse", Verse, 16), ("chorus", Drop, 8), ("verse", Verse, 16), ("chorus", Drop, 8), ("bridge", Break, 8), ("chorus2", Drop2, 16), ("outro", Outro, 8)]),
        (Family::Blues, "short") => s(&[("intro", Intro, 4), ("verse", Verse, 12), ("chorus", Drop, 12), ("outro", Outro, 4)]),
        (Family::Blues, "long") => s(&[("intro", Intro, 4), ("verse", Verse, 12), ("chorus", Drop, 12), ("verse", Verse, 12), ("chorus", Drop, 12), ("chorus2", Drop2, 12), ("chorus2", Drop2, 12), ("outro", Outro, 4)]),
        (Family::Blues, "loop") => s(&[("verse", Verse, 12), ("chorus", Drop, 12)]),
        (Family::Blues, _) => s(&[("intro", Intro, 4), ("verse", Verse, 12), ("chorus", Drop, 12), ("verse", Verse, 12), ("chorus2", Drop2, 12), ("outro", Outro, 4)]),
        (Family::Jazz, "short") => s(&[("intro", Intro, 8), ("head", Drop, 8), ("head", Drop, 8), ("outro", Outro, 8)]),
        (Family::Jazz, "long") => s(&[("intro", Intro, 8), ("head", Drop, 8), ("head", Drop, 8), ("bridge", Verse, 8), ("head", Drop, 8), ("solo", Drop2, 16), ("solo", Drop2, 16), ("head", Drop, 8), ("outro", Outro, 8)]),
        (Family::Jazz, "loop") => s(&[("head", Drop, 8), ("bridge", Verse, 8)]),
        (Family::Jazz, _) => s(&[("intro", Intro, 8), ("head", Drop, 8), ("head", Drop, 8), ("bridge", Verse, 8), ("head", Drop, 8), ("solo", Drop2, 16), ("head", Drop, 8), ("outro", Outro, 8)]),
        (Family::Chill, "short") => s(&[("intro", Intro, 8), ("chorus", Drop, 16), ("outro", Outro, 8)]),
        (Family::Chill, "long") => s(&[("intro", Intro, 16), ("verse", Verse, 16), ("chorus", Drop, 16), ("breakdown", Break, 16), ("verse", Verse, 16), ("chorus2", Drop2, 16), ("outro", Outro, 16)]),
        (Family::Chill, "loop") => s(&[("verse", Verse, 16), ("chorus", Drop, 16), ("breakdown", Break, 8)]),
        (Family::Chill, _) => s(&[("intro", Intro, 8), ("verse", Verse, 16), ("chorus", Drop, 16), ("breakdown", Break, 8), ("chorus2", Drop2, 16), ("outro", Outro, 8)]),
    }
}

// ---------- printing ----------

struct Part {
    role: &'static str,
    pat: String,
    params: Vec<(&'static str, String)>,
}

impl Part {
    fn new(role: &'static str, pat: impl Into<String>) -> Part {
        Part { role, pat: pat.into(), params: Vec::new() }
    }
    fn p(mut self, k: &'static str, v: impl Into<String>) -> Part {
        self.params.push((k, v.into()));
        self
    }
    fn vel(self, v: (i64, i64)) -> Part {
        self.p("vel", format!("{}..{}", v.0, v.1))
    }
    /// Its velocities (`lo..hi`) times `k`, held to 1..127.
    fn louder(&mut self, k: f64) {
        for (_, v) in self.params.iter_mut().filter(|(p, _)| *p == "vel") {
            if let Some((Ok(lo), Ok(hi))) = v.split_once("..").map(|(a, b)| (a.parse::<f64>(), b.parse::<f64>())) {
                let f = |x: f64| ((x * k).round() as i64).clamp(1, 127);
                *v = format!("{}..{}", f(lo), f(hi));
            }
        }
    }
    fn text(&self) -> String {
        let mut ps = self.params.clone();
        ps.sort_by(|a, b| a.0.cmp(b.0));
        let mut s = format!("{} {}", self.role, self.pat);
        for (k, v) in ps {
            let _ = write!(s, " {k}={v}");
        }
        s
    }
}

fn shift(v: (i64, i64), by: i64) -> (i64, i64) {
    ((v.0 + by).clamp(1, 127), (v.1 + by).clamp(1, 127))
}

fn lvl(v: f64) -> String {
    let r = (v * 100.0).round() / 100.0;
    if r.fract() == 0.0 {
        format!("{}", r as i64)
    } else {
        format!("{r}")
    }
}

/// Every (role, voice) seeded@5 to seeded@7 can pick, by role then voice: the role is the mix's (`bass`, `pad`, `comp`, `lead`,
/// `arp`; the verse's and the breakdown's other voice is a `lead`), the voices those of [`voice`]'s candidates the catalog has,
/// and each role's fallback. `crates/beatscript-api/src/voice_levels.rs` measures exactly these.
pub fn voice_roles() -> Vec<(&'static str, &'static str)> {
    let mut out: Vec<(&'static str, &'static str)> = Vec::new();
    let known = |v: &&'static str| web_env().catalog.voices.iter().any(|x| x == v);
    for g in genres() {
        let st = style(&g);
        let mut add = |role: &'static str, cands: &[&'static str], fallback: &'static str| {
            let ok: Vec<&'static str> = cands.iter().copied().filter(known).collect();
            for v in if ok.is_empty() { vec![fallback] } else { ok } {
                if !out.contains(&(role, v)) {
                    out.push((role, v));
                }
            }
        };
        add("bass", st.bass_voice, "sub-bass");
        add("pad", st.pad_voice, "pad");
        if !st.comp.is_empty() {
            add("comp", st.comp_voice, "piano");
        }
        add("lead", st.lead_voice, "lead");
        add("lead", st.alt_voice, "vibes");
        if !st.arp_voice.is_empty() {
            add("arp", st.arp_voice, "muted-pluck");
        }
    }
    let rank = |r: &str| ["bass", "pad", "comp", "lead", "arp"].iter().position(|x| *x == r).unwrap_or(9);
    out.sort_by(|a, b| (rank(a.0), a.1).cmp(&(rank(b.0), b.1)));
    out
}

fn voice(rng: &mut Rng, cands: &[&'static str], fallback: &'static str) -> &'static str {
    let ok: Vec<&'static str> = cands.iter().copied().filter(|v| web_env().catalog.voices.iter().any(|x| x == v)).collect();
    if ok.is_empty() {
        fallback
    } else {
        rng.pick(&ok)
    }
}

/// What `seeded@5` prints for `req`.
pub fn generate(req: &GenRequest) -> Result<Generated, String> {
    generate_as(req, VERSION)
}

/// What `seeded@version` prints for `req`: 5, 6 (5's music with the mix stage, [`Mix`]) or 7 (6 with each part's level set
/// from its voice's measured loudness and the chords kept out of the hook's register) or 8 (7 balanced, [`Balance`]) or 9 (8 without the distortion, [`Clean`]).
pub fn generate_as(req: &GenRequest, version: u32) -> Result<Generated, String> {
    if !(VERSION..=VERSION_CLEAN).contains(&version) {
        return Err(format!("{GENERATOR}@{version} is not printed by this module"));
    }
    let staged = version >= VERSION_MIX;
    let voiced = version >= VERSION_VOICED;
    let balanced = version >= VERSION_BALANCED;
    let clean = version >= VERSION_CLEAN;
    let t = BeatsTables::shared();
    let genre = if req.genre.trim().is_empty() { "techno".to_string() } else { req.genre.trim().to_lowercase() };
    let def = t.genres.get(&genre).filter(|d| !d.kick.is_empty()).ok_or_else(|| format!("unknown genre {genre:?}; one of: {}", genres().join(", ")))?;
    let seed_text = if req.seed.trim().is_empty() { "1".to_string() } else { req.seed.trim().to_string() };
    let sv = seed_value(&seed_text);
    let length = match req.length.trim() {
        "" | "standard" | "medium" => "standard",
        "short" | "minimal" => "short",
        "long" | "extended" => "long",
        "loop" => LOOP_LENGTH,
        other => return Err(format!("unknown length {other:?}; one of: short, standard, long, loop")),
    };
    let loop_form = length == LOOP_LENGTH;
    let looped = match req.ending.trim() {
        "" if loop_form => true,
        "end" if loop_form => return Err("length=loop always ends in `loop`; leave ending out (or say loop)".to_string()),
        "" | "end" => false,
        "loop" => true,
        other => return Err(format!("unknown ending {other:?}; one of: end, loop")),
    };
    let bpm = req.bpm.unwrap_or(def.bpm);
    if !(40.0..=300.0).contains(&bpm) {
        return Err(format!("bpm {bpm} is out of range (40..300)"));
    }
    let st = style(&genre);
    let home = {
        let pc = def.root_note.rem_euclid(12);
        let mode = if st.home.is_empty() { table_mode(&def.scale_name) } else { st.home };
        make_key(pc, mode, false).expect("a table mode is a mode")
    };
    let key = if req.key.trim().is_empty() {
        home
    } else {
        let asked = parse_key(&req.key).ok_or_else(|| format!("{:?} is not a key (write am, c, f#m, d:dorian)", req.key))?;
        // The key line the genre's home key prints, asked for, is the home key, hook and all: a pentatonic or blues home
        // prints the seven-note key it comes from (`key c`), and a program made again from its own `key` line (the
        // phone's next seed) must be the same program.
        if asked.pc == home.pc && asked.mode == home.mode && asked.text == home.text {
            home
        } else {
            asked
        }
    };
    let swing = (def.swing / 100.0).clamp(0.0, 0.6);
    let mut rng = Rng(Mulberry32::new(sv as f64));

    // ---- harmony: a progression the genre is known by, from the tonic
    let explicit_set = if key.mode.minorish() { st.explicit_minor } else { st.explicit_major };
    let prog: Vec<Chord> = if !explicit_set.is_empty() {
        rng.pick(explicit_set).iter().map(explicit).collect()
    } else {
        let degrees: &[i64] = match key.mode {
            Mode::Dorian => rng.pick(&DORIAN_BANK),
            Mode::Mixolydian => rng.pick(&MIXO_BANK),
            Mode::Phrygian => rng.pick(&PHRYG_BANK),
            Mode::Major => MAJOR_BANK[rng.pick(st.major)],
            Mode::Minor | Mode::Harmonic => MINOR_BANK[rng.pick(st.minor)],
        };
        degrees.iter().map(|d| diatonic(&key, *d, st.sevenths)).collect()
    };
    let mut bar_chords: Vec<Chord> = prog.iter().flat_map(|c| std::iter::repeat_n(c.clone(), st.bars_per_chord)).collect();
    while bar_chords.len() % 4 != 0 {
        let again = bar_chords.clone();
        bar_chords.extend(again);
    }

    // ---- the parts' material
    let bass_fig = rng.pick(st.bass);
    let comp_fig = if st.comp.is_empty() { None } else { Some(rng.pick(st.comp)) };
    let v_bass = voice(&mut rng, st.bass_voice, "sub-bass");
    let v_pad = voice(&mut rng, st.pad_voice, "pad");
    let v_comp = if st.comp.is_empty() { v_pad } else { voice(&mut rng, st.comp_voice, "piano") };
    let v_lead = voice(&mut rng, st.lead_voice, "lead");
    let v_alt = voice(&mut rng, st.alt_voice, "vibes");
    let v_arp = if st.arp_voice.is_empty() { None } else { Some(voice(&mut rng, st.arp_voice, "muted-pluck")) };
    let arp_mode = if rng.chance(0.5) { "up" } else { "updown" };
    let hook_bars = hook(&mut rng, &bar_chords, st.cells, &key);
    let verse_seed = 1 + rng.int(98) as i64;
    let hook_max = hook_bars.iter().flat_map(|b| b.iter().map(|(_, d)| *d)).max().unwrap_or(0);

    // registers: the bass's tonic in F1..E2 (the 303 an octave up), the pad's in F3..E4, the hook's from C4..B4 up to the
    // ninth above
    let mix = Mix::of(staged, voiced, balanced, clean, &genre, st.family);
    let bass_oct = mix.bass_oct(key.pc, st.bass_up + mix.balance.map_or(0, |b| b.bass) + mix.clean.map_or(0, |c| c.octave));
    let pad_oct = if key.pc >= 5 { 3 } else { 4 } + st.pad_up;
    // seeded@6: the hook an octave over the chords (the pad's tonic in F3..E4, the hook's from C5), so the melody and the
    // harmony stop sharing the mid band
    let lead_oct = if staged { 5 } else { 4 };
    // the arp keeps the chords' seeded@6 octave: it spans the chord tones, so moving it does not take it out of the band
    let arp_oct = pad_oct;
    let (pad_oct, lead_oct) = if voiced { separate(pad_oct, lead_oct, hook_lifts(st.family, v_lead)) } else { (pad_oct, lead_oct) };
    // seeded@7: a voice drawn for a role it cannot reach (Mix::reaches) gives way to the role's first candidate that can; the
    // draws themselves are seeded@6's, so nothing else moves
    let v_pad = mix.cast(Role::Pad, v_pad, st.pad_voice, pad_oct);
    let v_comp = if st.comp.is_empty() { v_pad } else { mix.cast(Role::Comp, v_comp, st.comp_voice, pad_oct) };
    let v_lead = mix.cast(Role::Lead, v_lead, st.lead_voice, lead_oct);
    let v_alt = mix.cast(Role::Lead, v_alt, st.alt_voice, lead_oct);
    let v_arp = v_arp.map(|a| mix.cast(Role::Arp, a, st.arp_voice, arp_oct));

    // ---- print
    let mut b = String::new();
    let ln = |b: &mut String, s: &str| {
        b.push_str(s);
        b.push('\n');
    };
    ln(&mut b, &format!("tempo {}", lvl(bpm)));
    ln(&mut b, &format!("key {}", key.text));
    if swing > 0.0 {
        ln(&mut b, &format!("swing {}", lvl(swing)));
    }
    let has = |p: &str| !p.is_empty();
    let kick_name = if st.kick == FOUR { "four" } else { "kicks" };
    if has(st.kick) {
        ln(&mut b, &format!("let {kick_name} = {}", drum_steps(st.kick)));
    }
    if has(st.beat) {
        ln(&mut b, &format!("let backbeat = {}", drum_steps(st.beat)));
        ln(&mut b, &format!("let fillbar = {}", drum_steps(st.fill)));
        ln(&mut b, "let beats = <backbeat backbeat backbeat backbeat backbeat backbeat backbeat fillbar>");
    }
    ln(&mut b, &format!("let hats = {}", drum_steps(st.hats)));
    if st.hats2 != st.hats {
        ln(&mut b, &format!("let hats2 = {}", drum_steps(st.hats2)));
    }
    let hats2 = if st.hats2 != st.hats { "hats2" } else { "hats" };
    let builds = form(st.family, length).iter().any(|s| s.1 == Kind::Build);
    if builds {
        ln(&mut b, "let roll = <x*2 x*2 x*4 x*4 x*8 x*8 x*16 x*16>");
    }
    let chord_bars: Vec<&str> = bar_chords.iter().map(|c| c.text.as_str()).collect();
    ln(&mut b, &format!("let chords = <{}>", chord_bars.join(" ")));
    if let Some(f) = comp_fig {
        ln(&mut b, &format!("let comp = <{}>", bar_chords.iter().map(|c| comp_bar(f, c)).collect::<Vec<_>>().join(" ")));
    }
    if v_arp.is_some() {
        ln(&mut b, &format!("let arps = <{}>", bar_chords.iter().map(|c| format!("arp({}, {arp_mode}, 16)", c.text)).collect::<Vec<_>>().join(" ")));
    }
    let n = bar_chords.len();
    let line = |fig: &str| -> String { (0..n).map(|i| bass_bar(fig, &bar_chords[i], &bar_chords[(i + 1) % n])).collect::<Vec<_>>().join(" ") };
    ln(&mut b, &format!("let bassline = <{}>", line(bass_fig)));
    if st.bass_simple != bass_fig {
        ln(&mut b, &format!("let bass_low = <{}>", line(st.bass_simple)));
    }
    let bass_low = if st.bass_simple != bass_fig { "bass_low" } else { "bassline" };
    let motif_name = if hook_bars.len() == 4 {
        for (i, bar) in hook_bars.iter().enumerate() {
            ln(&mut b, &format!("let hook{} = {}", i + 1, hook_bar_text(bar)));
        }
        ln(&mut b, "let hook = <hook1 hook2 hook3 hook4>");
        "hook1"
    } else {
        ln(&mut b, &format!("let motif = {}", hook_bar_text(&hook_bars[0])));
        ln(&mut b, &format!("let hook = <{}>", hook_bars.iter().map(|bar| format!("[{}]", hook_bar_text(bar))).collect::<Vec<_>>().join(" ")));
        "motif"
    };
    // a verse's melody under the chorus's: the hook thinned (each bar keeps its first and last notes and about half of the
    // rest), written out, so it moves with the key as every other pitched line does
    let verse_melody = !matches!(st.family, Family::Club | Family::Jazz) && form(st.family, length).iter().any(|s| s.1 == Kind::Verse);
    if verse_melody {
        let mut thin = Rng(Mulberry32::new(verse_seed as f64));
        let bars: Vec<String> = hook_bars
            .iter()
            .map(|bar| {
                let kept: Bar = bar.iter().enumerate().filter(|(i, _)| *i == 0 || *i + 1 == bar.len() || thin.chance(0.5)).map(|(_, n)| *n).collect();
                format!("[{}]", hook_bar_text(&kept))
            })
            .collect();
        ln(&mut b, &format!("let verse_hook = <{}>", bars.join(" ")));
    }
    let (master_level, master_drive) = if staged { (mix.master, mix.drive) } else { (st.master, st.drive) };
    ln(&mut b, &format!("master: level {}", lvl(master_level)));
    if master_drive > 0.0 {
        ln(&mut b, &format!("master: drive {}", lvl(master_drive)));
    }
    if balanced {
        // (the genre is in the program, so the auto master works to its targets wherever it plays)
        ln(&mut b, &format!("master: auto {genre}"));
    }
    for (deck, db) in [("A", mix.trim.0), ("B", mix.trim.1)] {
        if db != 0.0 {
            ln(&mut b, &format!("deck {deck}: trim {}db", lvl(db)));
        }
    }
    if let Some((low, high)) = mix.clean.and_then(|c| c.eq).or(mix.balance.and_then(|b| b.eq)) {
        ln(&mut b, &format!("mix {{\n  A eq low {low}\n  A eq high {high}\n}}"));
    }

    // the parts, as each section uses them
    let vel = st.vel;
    let kit = st.kit;
    let kick = |v: (i64, i64)| Part::new("kick", kick_name).p("kit", kit).vel(mix.vel(Role::Kick, v));
    let beat = |pat: &str, v: (i64, i64)| Part::new(st.beat_role, pat).p("kit", kit).vel(mix.vel(Role::Beat, v));
    let hat = |pat: &str, v: (i64, i64)| Part::new("hihat", pat).p("kit", kit).vel(mix.vel(Role::Hats, v));
    let bass = |pat: &str, v: (i64, i64)| {
        let p = Part::new("bass", pat).p("inst", v_bass).p("oct", bass_oct.to_string()).vel(mix.vel_on(Role::Bass, v_bass, bass_oct, v));
        if st.bass_len != 2 {
            p.p("len", st.bass_len.to_string())
        } else {
            p
        }
    };
    let pad = |v: (i64, i64)| Part::new("harmony", "chords").p("inst", v_pad).p("len", "16").p("oct", pad_oct.to_string()).p("voice-lead", "on").vel(mix.vel_on(Role::Pad, v_pad, pad_oct, v));
    let comp = |v: (i64, i64)| {
        let p = Part::new("harmony", "comp").p("inst", v_comp).p("oct", pad_oct.to_string()).p("voice-lead", "on").vel(mix.vel_on(Role::Comp, v_comp, pad_oct, v));
        if st.comp_len != 2 {
            p.p("len", st.comp_len.to_string())
        } else {
            p
        }
    };
    let lead = |pat: String, inst: &'static str, v: (i64, i64)| {
        // the octave the hook sounds at: `octave(hook, 1)` (a drop 2's lift) plays it one over its oct=
        let sounds = lead_oct + i64::from(pat.starts_with("octave(hook, 1)"));
        let p = Part::new("melody", pat).p("inst", inst).p("oct", lead_oct.to_string()).vel(mix.vel_on(Role::Lead, inst, sounds, v));
        if st.lead_len != 2 {
            p.p("len", st.lead_len.to_string())
        } else {
            p
        }
    };
    let arp = |v: (i64, i64)| v_arp.map(|a| Part::new("arp", "arps").p("inst", a).p("oct", arp_oct.to_string()).vel(mix.vel_on(Role::Arp, a, arp_oct, v)));
    let harmony = |main: bool| if main && comp_fig.is_some() { comp(vel.comp) } else { pad(vel.pad) };
    let drums_full = st.family != Family::Chill;
    let club = matches!(st.family, Family::Club);

    let sections = form(st.family, length);
    let mut printed: Vec<&str> = Vec::new();
    let mut order: Vec<&str> = Vec::new();
    let wet = if st.family == Family::Chill { 0.2 } else { 0.0 };
    for (name, kind, bars) in &sections {
        order.push(name);
        if printed.contains(name) {
            continue;
        }
        printed.push(name);
        ln(&mut b, &format!("section {name} {bars} bars {{"));
        let (filter, reverb) = match kind {
            Kind::Intro => (format!("lp 500 -> 8000 over {bars} bars exp"), 0.3),
            Kind::Verse => ("off".to_string(), 0.2),
            Kind::Build => (format!("hp 100 -> 1200 over {bars} bars exp"), 0.3),
            Kind::Drop | Kind::Drop2 => ("off".to_string(), 0.18),
            Kind::Break => (format!("lp 5000 -> 1800 over {bars} bars"), 0.45),
            Kind::Outro => (format!("lp 8000 -> 500 over {bars} bars"), 0.35),
        };
        // seeded@8: the quiet sections' filters stay further open
        let filter = match (kind, mix.balance) {
            (Kind::Break, Some(_)) => format!("lp 6000 -> 3000 over {bars} bars"),
            (Kind::Outro, Some(x)) if x.lifted => format!("lp 9000 -> 3500 over {bars} bars"),
            (Kind::Outro, Some(_)) => format!("lp 8000 -> 1500 over {bars} bars"),
            (Kind::Intro, Some(x)) if x.lifted => format!("lp 1000 -> 9000 over {bars} bars exp"),
            _ => filter,
        };
        ln(&mut b, &format!("  master: filter {filter}"));
        if let (Some(r), true) = (mix.sweep_resonance, filter.starts_with("hp ")) {
            ln(&mut b, &format!("  master: resonance {}", lvl(r)));
        }
        ln(&mut b, &format!("  master: reverb {}", lvl(reverb + wet)));
        let mut a: Vec<Part> = Vec::new();
        let mut m: Vec<Part> = Vec::new();
        let kicks = has(st.kick);
        let beats = has(st.beat);
        match kind {
            Kind::Intro => {
                if kicks && club {
                    a.push(kick(shift(vel.kick, -8)));
                }
                if drums_full {
                    a.push(hat("hats", shift(vel.hats, -8)));
                }
                if matches!(st.family, Family::Song | Family::Blues | Family::Jazz) {
                    m.push(bass(bass_low, shift(vel.bass, -8)));
                    m.push(harmony(true));
                } else {
                    m.push(pad(vel.pad));
                }
            }
            Kind::Verse => {
                if drums_full {
                    if kicks {
                        a.push(kick(vel.kick));
                    }
                    if beats {
                        a.push(beat("backbeat", vel.beat));
                    }
                    a.push(hat("hats", vel.hats));
                } else {
                    a.push(hat("hats", vel.hats));
                }
                m.push(bass(if club { bass_low } else { "bassline" }, vel.bass));
                m.push(harmony(true));
                if st.family == Family::Jazz {
                    // the bridge: the motif slowed, on the other voice
                    m.push(lead(format!("slow({motif_name}, 2)"), v_alt, shift(vel.lead, -6)));
                } else if !club {
                    // a verse: the hook thinned, on the other voice, under the chorus's
                    m.push(lead("verse_hook".to_string(), v_alt, shift(vel.lead, -12)));
                }
            }
            Kind::Build => {
                if kicks && club {
                    a.push(kick(shift(vel.kick, -6)));
                }
                a.push(Part::new("snare", "roll").p("kit", kit).vel(mix.vel(Role::Roll, (50, 96))));
                a.push(hat(hats2, shift(vel.hats, -4)));
                m.push(pad(vel.pad));
                m.push(lead("hook".to_string(), v_lead, shift(vel.lead, -14)));
            }
            Kind::Drop | Kind::Drop2 => {
                if drums_full {
                    if kicks {
                        a.push(kick(vel.kick));
                    }
                    if beats {
                        a.push(beat("beats", vel.beat));
                    }
                    a.push(hat(if *kind == Kind::Drop2 { hats2 } else { "hats" }, vel.hats));
                } else if *kind == Kind::Drop2 || st.family == Family::Chill {
                    a.push(hat("hats", vel.hats));
                }
                m.push(bass("bassline", vel.bass));
                m.push(harmony(true));
                let up = *kind == Kind::Drop2 && hook_max <= 7;
                let (pat, inst) = if *kind == Kind::Drop2 && st.family == Family::Jazz {
                    ("hook".to_string(), v_alt)
                } else if up {
                    ("octave(hook, 1)".to_string(), v_lead)
                } else {
                    ("hook".to_string(), v_lead)
                };
                m.push(lead(pat, inst, if up { shift(vel.lead, -4) } else { vel.lead }));
                if let Some(p) = arp(vel.arp) {
                    m.push(p);
                }
            }
            Kind::Break => {
                if matches!(st.family, Family::Song) {
                    a.push(hat("hats", shift(vel.hats, -8)));
                    if beats {
                        a.push(beat("backbeat", shift(vel.beat, -12)));
                    }
                    m.push(bass(bass_low, shift(vel.bass, -8)));
                }
                m.push(pad(shift(vel.pad, 4)));
                m.push(lead(format!("slow({motif_name}, 2)"), v_alt, shift(vel.lead, -10)));
            }
            Kind::Outro => {
                if drums_full {
                    if kicks {
                        a.push(kick(shift(vel.kick, -6)));
                    }
                    a.push(hat("hats", shift(vel.hats, -6)));
                }
                if st.family != Family::Chill {
                    m.push(bass(bass_low, shift(vel.bass, -8)));
                }
                m.push(harmony(st.family == Family::Jazz || st.family == Family::Blues));
                if st.family == Family::Chill {
                    m.push(lead(format!("slow({motif_name}, 2)"), v_alt, shift(vel.lead, -14)));
                }
            }
        }
        if let Some(x) = mix.balance {
            for p in a.iter_mut().chain(m.iter_mut()) {
                let role = match p.role {
                    "hihat" => Role::Hats,
                    "snare" if *kind == Kind::Build => Role::Roll,
                    "harmony" => Role::Pad,
                    "melody" => Role::Lead,
                    r if r == st.beat_role => Role::Beat,
                    _ => continue,
                };
                p.louder(x.vel(role, *kind));
            }
        }
        if let Some(x) = mix.clean {
            for p in a.iter_mut().chain(m.iter_mut()) {
                let role = match p.role {
                    "kick" => Role::Kick,
                    "hihat" => Role::Hats,
                    "snare" if *kind == Kind::Build => Role::Roll,
                    "bass" => Role::Bass,
                    "harmony" => Role::Pad,
                    "melody" => Role::Lead,
                    "arp" => Role::Arp,
                    _ => Role::Beat,
                };
                p.louder(x.vel(role, *kind));
            }
        }
        if !a.is_empty() {
            ln(&mut b, &format!("  deck A: {}", a.iter().map(Part::text).collect::<Vec<_>>().join(" | ")));
        }
        if !m.is_empty() {
            ln(&mut b, &format!("  deck B: {}", m.iter().map(Part::text).collect::<Vec<_>>().join(" | ")));
        }
        // seeded@6: where the kick and the bass play together, deck B ducks under the kick (the engine's sidechain pump), so the
        // two stop masking each other in the sub band; it recovers in an eighth note, in time for the offbeat
        if let Some(db) = mix.duck {
            if a.iter().any(|p| p.role == "kick") && m.iter().any(|p| p.role == "bass") {
                ln(&mut b, &format!("  duck B under A.kick {}db attack=5ms release={}ms", lvl(db), (30_000.0 / bpm).round() as i64));
            }
        }
        let (la, lb) = match kind {
            Kind::Intro => ("0.85".to_string(), format!("0.7 -> 0.9 over {bars} bars")),
            Kind::Verse => ("0.95".to_string(), "0.85".to_string()),
            Kind::Build => (format!("0.8 -> 1 over {bars} bars"), "0.85".to_string()),
            Kind::Drop | Kind::Drop2 => ("1".to_string(), "0.9".to_string()),
            Kind::Break => ("0.7".to_string(), "0.9".to_string()),
            Kind::Outro => (format!("0.9 -> 0.3 over {bars} bars"), format!("0.85 -> 0.3 over {bars} bars")),
        };
        // seeded@8: no section more than about 6 LU from the one before it
        let (la, lb) = match (kind, mix.balance) {
            (Kind::Break, Some(_)) => (la, "1".to_string()),
            (Kind::Outro, Some(x)) if x.lifted => (format!("1 -> 0.8 over {bars} bars"), format!("1 -> 0.8 over {bars} bars")),
            (Kind::Outro, Some(_)) => (format!("0.9 -> 0.6 over {bars} bars"), format!("0.85 -> 0.6 over {bars} bars")),
            (Kind::Intro, Some(x)) if x.lifted => ("1".to_string(), format!("0.9 -> 1 over {bars} bars")),
            _ => (la, lb),
        };
        // seeded@9: no build louder than the drop it leads to
        let (la, lb) = match (kind, mix.clean) {
            (Kind::Build, Some(x)) if x.build < 1.0 => (format!("{} -> {} over {bars} bars", lvl(x.build * 0.8), lvl(x.build)), lvl(x.build * 0.85)),
            _ => (la, lb),
        };
        ln(&mut b, &format!("  deck A: level {la}"));
        ln(&mut b, &format!("  deck B: level {lb}"));
        ln(&mut b, "}");
    }
    ln(&mut b, &format!("arrange {}", order.join(" ")));
    if looped {
        ln(&mut b, "loop");
    }

    let name = generate_track_name(&genre, sv as f64);
    let mut text = String::new();
    let _ = writeln!(text, "{}", djlive::version::LINE);
    let _ = writeln!(text, "#! name: {name}");
    let _ = writeln!(text, "#! generator: {GENERATOR}@{version}");
    let _ = writeln!(text, "#! seed: {seed_text}");
    let _ = writeln!(text, "#! genre: {genre}");
    let _ = writeln!(text, "#! length: {length}");
    text.push_str(&b);
    Ok(Generated { text, body: b, name, genre, seed: seed_text, seed_value: sv, bpm, key: key.text, length: length.to_string() })
}
