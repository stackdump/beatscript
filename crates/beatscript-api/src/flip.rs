//! `flip`: a vocal and a style in, a whole BeatScript program out, with the beat in the vocal's key and at its tempo (or a
//! deliberate speed change), arranged around the vocal's phrases with an effect where each phrase ends. See
//! docs/beatscript/flip.md.
//!
//! Two kinds of vocal:
//!
//! - **A recording** ([`AudioVocal`]): the person's own stems or file, named by content address only. The program plays it
//!   with the audio notation (docs/beatscript/audio.md: `let vox = stems "sha256:…" bpm B key K`, `cue vox.hook at 12.3s`,
//!   `deck A: vox vocals @hook`). Without a `license` it is `restricted-private`: the program says `use restricted` and is
//!   private, and beatscript.app never stores it or the audio. The facts (tempo, key, phrases) come from the caller:
//!   `beatscript phrases` prints the phrases, `beatscript flip FILE.wav` measures the key.
//! - **Typed lyrics** ([`LyricVocal`]): BeatScript's own formant voice sings each line (`sing "…" on melody`), so the track
//!   is CC0 from end to end and can be shared.
//!
//! The program lowers to existing lines only: the audio notation, part lines on deck B, `master:` ramps and `macro` lines of
//! the DJ catalogue (`delay`, `stutter`, `wash`, `tape_stop`, `spin_back`, `half_time`, `riser`) for the phrase-end moves.
//!
//! Pure and deterministic: the same request is the same text (the seed stream is keyed by the vocal's CID or lyrics, the
//! style and the seed). No clock, no I/O.

use std::fmt::Write as _;

use djengine::json::{JsonObject, JsonValue};
use djengine::key::{compat, suggest_transpose, Compat, Key, NAMES};
use djengine::rng::Mulberry32;

use crate::generate::seed_value;

/// `#! generator:` names this; bump the version whenever the same request would print a different program.
pub const GENERATOR: &str = "flip";
pub const VERSION: u32 = 1;

/// The longest program the flip writes, in bars (vocal sections beyond it are left out, and a warning says so).
pub const MAX_BARS: u32 = 160;
/// The longest a vocal section is: a longer phrase plays its first 16 bars.
pub const MAX_SECTION_BARS: u32 = 16;

// ---------- the request ----------

/// A recording the person gave: their stems or file, by content address.
#[derive(Clone, Debug, Default)]
pub struct AudioVocal {
    /// The audio value's name in the program (`vox` when empty).
    pub name: String,
    /// `stems` (a stems set's manifest: the program plays its `vocals`) or `audio` (one file, the vocal itself).
    pub stems: bool,
    /// `sha256:` and 64 lower-case hex digits.
    pub cid: String,
    /// Its own tempo, the grid its phrases are counted on.
    pub bpm: f64,
    /// Its key as measured (`am`, `f#m`, `c`); empty: unknown (the flip then picks one and warns).
    pub key: String,
    /// Where its bar 0 starts, seconds.
    pub offset: f64,
    /// `cc0`, `cc-by` ...; empty: restricted-private.
    pub license: String,
    /// Its phrases, in the order they come in the recording. Empty: 8-bar phrases from `offset` to `seconds`.
    pub phrases: Vec<Phrase>,
    /// How long the recording is, seconds (used only when there are no phrases).
    pub seconds: f64,
}

/// A phrase of the vocal, as `beatscript phrases` finds it.
#[derive(Clone, Debug, PartialEq)]
pub struct Phrase {
    /// The cue point's name (`hook`, `verse_2`, `intro_talk`).
    pub name: String,
    /// Where it starts, seconds into the recording.
    pub at: f64,
    /// Its length in bars of the recording's own grid.
    pub bars: u32,
    /// What it is: `hook`, `chorus`, `verse` (or `active`), `quiet`, `silent`.
    pub label: String,
}

/// Typed lyrics for the formant voice: the CC0 route.
#[derive(Clone, Debug, Default)]
pub struct LyricVocal {
    /// One phrase a line, in order.
    pub lines: Vec<String>,
    /// A formant preset: `robot`, `robot-choir`, `android`, `choir-aah`, `choir-ooh`, `soprano`, `bass-choir`, `talkbox`
    /// (empty: the style's).
    pub voice: String,
}

#[derive(Clone, Debug)]
pub enum Vocal {
    Audio(AudioVocal),
    Lyrics(LyricVocal),
}

#[derive(Clone, Debug)]
pub struct FlipRequest {
    pub vocal: Vocal,
    /// One of [`styles`].
    pub style: String,
    /// A number or a word.
    pub seed: String,
    /// `` (the style's own), `natural` (as recorded, on a half- or double-time grid if that fits better), `keylock` (to the
    /// style's tempo, pitch kept), `varispeed` (to the style's tempo like a turntable: the pitch moves with it, snapped to a
    /// whole semitone so the beat stays in tune), or a ratio (`0.8`, `1.15`: exactly that, varispeed).
    pub speed: String,
    /// The beat's key; empty: follow the vocal (the default, and what the flip is for). A key that clashes with the vocal is
    /// written as asked, with a warning and the nearest key that does not.
    pub key: String,
    /// The program's `#! name:`; empty: made from the style and the vocal.
    pub name: String,
    /// For lyrics: the tempo (empty: the style's middle).
    pub bpm: Option<f64>,
}

impl Default for FlipRequest {
    fn default() -> Self {
        FlipRequest { vocal: Vocal::Lyrics(LyricVocal::default()), style: String::new(), seed: String::new(), speed: String::new(), key: String::new(), name: String::new(), bpm: None }
    }
}

/// One section the flip wrote.
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub name: String,
    pub bars: u32,
    /// The phrase it plays (a cue name, or the lyric line); None: the beat alone.
    pub phrase: Option<String>,
    /// The phrase-end move (`delay`, `stutter`, ...); None: none.
    pub end_move: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Flipped {
    pub text: String,
    pub style: String,
    pub seed: String,
    /// The program's tempo.
    pub bpm: f64,
    /// The vocal's own tempo as recorded (lyrics: the program's).
    pub source_bpm: f64,
    /// The grid the vocal is declared on: its tempo times 0.5, 1 or 2 (the same recording, its beats counted in halves or
    /// pairs), so it sits in the style's range without any change of speed.
    pub grid_bpm: f64,
    /// Program tempo over grid tempo: 1 is no change of speed.
    pub ratio: f64,
    /// `natural`, `keylock` or `varispeed`.
    pub speed: String,
    /// What the change of speed does to the vocal's pitch, in semitones (0 for natural and keylock).
    pub shift: f64,
    /// The vocal's key as recorded (lyrics: the program's).
    pub vocal_key: Option<Key>,
    /// The key the vocal is heard in, after the speed change.
    pub heard_key: Option<Key>,
    /// The beat's key.
    pub key: Key,
    pub sections: Vec<Section>,
    pub warnings: Vec<String>,
    /// The program is private (a sampled vocal with no reuse licence).
    pub private: bool,
}

impl Flipped {
    pub fn json(&self) -> JsonValue {
        let key = |k: &Option<Key>| k.map_or(JsonValue::Null, |k| JsonValue::str(k.short()));
        JsonValue::Object(JsonObject::from_pairs([
            ("ok", JsonValue::Bool(true)),
            ("text", JsonValue::str(self.text.clone())),
            ("style", JsonValue::str(self.style.clone())),
            ("seed", JsonValue::str(self.seed.clone())),
            ("bpm", JsonValue::Number(self.bpm)),
            ("source_bpm", JsonValue::Number(self.source_bpm)),
            ("grid_bpm", JsonValue::Number(self.grid_bpm)),
            ("ratio", JsonValue::Number(round3(self.ratio))),
            ("speed", JsonValue::str(self.speed.clone())),
            ("shift_semitones", JsonValue::Number(round3(self.shift))),
            ("vocal_key", key(&self.vocal_key)),
            ("heard_key", key(&self.heard_key)),
            ("key", JsonValue::str(self.key.short())),
            ("camelot", JsonValue::str(self.key.camelot())),
            ("private", JsonValue::Bool(self.private)),
            (
                "sections",
                JsonValue::Array(
                    self.sections
                        .iter()
                        .map(|s| {
                            JsonValue::Object(JsonObject::from_pairs([
                                ("name", JsonValue::str(s.name.clone())),
                                ("bars", JsonValue::Number(s.bars as f64)),
                                ("phrase", s.phrase.clone().map_or(JsonValue::Null, JsonValue::str)),
                                ("end_move", s.end_move.clone().map_or(JsonValue::Null, JsonValue::str)),
                            ]))
                        })
                        .collect(),
                ),
            ),
            ("warnings", JsonValue::Array(self.warnings.iter().cloned().map(JsonValue::str).collect())),
        ]))
    }
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

// ---------- the styles ----------

/// How a style moves the vocal's speed when the request does not say.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Speed {
    Natural,
    Keylock,
    Varispeed,
    /// Exactly this ratio, varispeed (chopped and screwed: 0.8).
    Ratio(f64),
}

struct Style {
    id: &'static str,
    /// What the style is, in a line (the MCP lists it).
    about: &'static str,
    /// Its tempo range: the grid is chosen to land in it, and keylock / varispeed move into it.
    lo: f64,
    hi: f64,
    speed: Speed,
    /// For varispeed: the lift a club edit takes, in semitones (house: +2, about 1.12x), when it lands in the range.
    lift: i32,
    kit: &'static str,
    kick: &'static [&'static str],
    /// The backbeat role (`snare` or `clap`) and its patterns.
    beat_role: &'static str,
    beat: &'static [&'static str],
    hats: &'static [&'static str],
    /// The hats of the fullest sections (rolls).
    hats_full: &'static [&'static str],
    /// Bass figures over one bar: `R` the chord's root, `O` its octave, `F` its fifth, `~` a rest; marks follow (`!` accent,
    /// `^` glide).
    bass: &'static [&'static str],
    bass_voice: &'static [&'static str],
    /// Extra params on the bass line.
    bass_params: &'static str,
    pad_voice: &'static [&'static str],
    /// The phrase-end moves, in the order they rotate (each a `macro` id).
    moves: &'static [&'static str],
    /// The formant preset the lyrics route sings with.
    voice: &'static str,
    /// The master's drive (0: none).
    drive: f64,
}

/// The master's level and drive (a style may drive harder), fitted with listen.
const MASTER_LEVEL: f64 = 0.85;
const MASTER_DRIVE: f64 = 0.45;

/// The master level a style's beat wants (fitted with listen on its kit: the 808 slides and claps of house, screwed and
/// half-time peak harder).
fn master_level(style: &str) -> f64 {
    match style {
        "house" => 0.55,
        "screwed" | "dubstep" => 0.6,
        "jersey" => 0.75,
        _ => MASTER_LEVEL,
    }
}

const FOUR: &str = "x...x...x...x...";
const BACKBEAT: &str = "....x.......x...";
const HALF: &str = "........x.......";
const EIGHTHS: &str = "x.x.x.x.x.x.x.x.";
const OFFHATS: &str = "..x...x...x...x.";

const STYLES: [Style; 8] = [
    Style {
        id: "trap",
        about: "trap: half-time 808s at 130-160 BPM, rolling hats, the vocal dry with delay throws and stutters (a 70 or 140 BPM vocal fits as it is)",
        lo: 130.0,
        hi: 160.0,
        speed: Speed::Natural,
        lift: 0,
        kit: "drums-808",
        kick: &["x......x..x.....", "x......x..x...x.", "x.....x...x....."],
        beat_role: "snare",
        beat: &[HALF],
        hats: &[EIGHTHS],
        hats_full: &["x.x.x.t.x.x.r.x.", "x.x.r.x.x.x.t.x.", "x.xrx.x.x.t.x.x."],
        bass: &["R! ~ ~ ~ ~ ~ ~ R ~ ~ R ~ ~ ~ ~ ~", "R! ~ ~ ~ ~ ~ ~ R ~ ~ O^ ~ ~ ~ F ~"],
        bass_voice: &["sub-bass"],
        bass_params: "decay=900",
        pad_voice: &["dark-pad"],
        moves: &["delay", "stutter", "delay", "tape_stop"],
        voice: "robot",
        drive: 0.0,
    },
    Style {
        id: "screwed",
        about: "chopped and screwed: the vocal slowed to 0.8x like a turntable (its pitch falls about four semitones and the beat follows it), slow 808s, washes, stutters and tape stops",
        lo: 55.0,
        hi: 80.0,
        speed: Speed::Ratio(0.8),
        lift: 0,
        kit: "drums-808",
        kick: &["x.......x.x.....", "x......x..x....."],
        beat_role: "snare",
        beat: &[HALF],
        hats: &["x...x...x...x...", "x.x...x.x...x..."],
        hats_full: &["x.x.x.x.x.x.x.r.", "x.x.x.x.x.t.x.x."],
        bass: &["R! ~ ~ ~ ~ ~ ~ ~ R ~ ~ ~ ~ ~ ~ ~", "R! ~ ~ ~ ~ ~ R ~ ~ ~ ~ ~ ~ ~ ~ ~"],
        bass_voice: &["sub-bass"],
        bass_params: "decay=1200",
        pad_voice: &["dark-pad", "glass-pad"],
        moves: &["wash", "stutter", "tape_stop", "spin_back"],
        voice: "bass-choir",
        drive: 0.0,
    },
    Style {
        id: "house",
        about: "house / club edit: four to the floor at 118-152 BPM, the vocal sped up about 1.12x like a club edit (two semitones up, and the beat follows), delay throws and washes",
        lo: 118.0,
        hi: 152.0,
        speed: Speed::Varispeed,
        lift: 2,
        kit: "drums-v8",
        kick: &[FOUR],
        beat_role: "clap",
        beat: &[BACKBEAT],
        hats: &[OFFHATS],
        hats_full: &["x.xxx.xxx.xxx.xx", "..x...x...x...xx"],
        bass: &["~ ~ R ~ ~ ~ R ~ ~ ~ R ~ ~ ~ O ~", "~ ~ R ~ ~ ~ R ~ ~ ~ R ~ ~ R O ~"],
        bass_voice: &["bass", "sub-bass"],
        bass_params: "",
        pad_voice: &["warm-pad", "glass-pad"],
        moves: &["delay", "wash", "delay", "stutter"],
        voice: "choir-aah",
        drive: 0.0,
    },
    Style {
        id: "jersey",
        about: "jersey club: the bouncing triplet kick at 135-145 BPM, the vocal sped up like a club edit (varispeed, its key follows), chopped with stutters",
        lo: 135.0,
        hi: 145.0,
        speed: Speed::Varispeed,
        lift: 2,
        kit: "drums-v8",
        kick: &["x...x...x..x..x.", "x...x...x..x.x.."],
        beat_role: "clap",
        beat: &[BACKBEAT, "....x.......x.x."],
        hats: &["..x...x...x...x."],
        hats_full: &["x.x.x.x.x.x.x.x.", "..x.x.x...x.x.x."],
        bass: &["R ~ ~ ~ ~ ~ ~ ~ R ~ ~ ~ ~ ~ ~ ~", "R ~ ~ ~ ~ ~ R ~ ~ ~ ~ ~ ~ ~ ~ ~"],
        bass_voice: &["sub-bass"],
        bass_params: "",
        pad_voice: &["dark-pad"],
        moves: &["stutter", "stutter", "delay", "half_time"],
        voice: "android",
        drive: 0.0,
    },
    Style {
        id: "drill",
        about: "drill: 138-146 BPM, sliding 808s, the off-kilter snare and triplet hats, tape stops and delay throws",
        lo: 138.0,
        hi: 146.0,
        speed: Speed::Natural,
        lift: 0,
        kit: "drums-808",
        kick: &["x......x..x...x.", "x.....x...x....."],
        beat_role: "snare",
        beat: &["........x.....x.", "........x......."],
        hats: &["x..x..x.x..x..x.", "x..x..x...x..x.."],
        hats_full: &["x..x..t.x..x..r.", "x..t..x.x..x..t."],
        bass: &["R^ ~ ~ ~ ~ ~ F^ ~ ~ ~ R ~ ~ ~ O^ ~", "R! ~ ~ ~ ~ ~ ~ R^ ~ ~ F ~ ~ ~ ~ ~"],
        bass_voice: &["sub-bass"],
        bass_params: "decay=800",
        pad_voice: &["dark-pad"],
        moves: &["tape_stop", "delay", "stutter", "delay"],
        voice: "robot",
        drive: 0.0,
    },
    Style {
        id: "phonk",
        about: "phonk: 130-150 BPM, a driven 808 and a bell riff, the vocal dry with tape stops and spin backs",
        lo: 130.0,
        hi: 150.0,
        speed: Speed::Natural,
        lift: 0,
        kit: "drums-808",
        kick: &["x.....x...x.....", "x.....x.x...x..."],
        beat_role: "snare",
        beat: &[BACKBEAT],
        hats: &[EIGHTHS],
        hats_full: &["x.x.x.x.x.x.x.r.", "xxx.x.x.xxx.x.x."],
        bass: &["R! ~ ~ ~ R ~ ~ ~ R ~ ~ R ~ ~ ~ ~", "R! ~ ~ R ~ ~ R ~ ~ ~ R ~ ~ ~ ~ ~"],
        bass_voice: &["sub-bass", "drop-bass"],
        bass_params: "",
        pad_voice: &["fm-bell"],
        moves: &["tape_stop", "spin_back", "delay", "stutter"],
        voice: "talkbox",
        drive: 0.3,
    },
    Style {
        id: "footwork",
        about: "footwork: 155-165 BPM, the syncopated kick and triplet hats, the vocal chopped with stutters",
        lo: 155.0,
        hi: 165.0,
        speed: Speed::Keylock,
        lift: 0,
        kit: "drums-808",
        kick: &["x..x..x...x..x..", "x..x..x..x..x..."],
        beat_role: "clap",
        beat: &[BACKBEAT],
        hats: &["t.x.t.x.t.x.t.x.", "x.x.x.x.x.x.x.x."],
        hats_full: &["t.t.t.x.t.t.t.x.", "txt.txt.txt.txt."],
        bass: &["R ~ ~ R ~ ~ R ~ ~ ~ R ~ ~ R ~ ~", "R ~ ~ R ~ ~ ~ ~ R ~ ~ R ~ ~ ~ ~"],
        bass_voice: &["sub-bass"],
        bass_params: "",
        pad_voice: &["dark-pad"],
        moves: &["stutter", "stutter", "delay", "stutter"],
        voice: "android",
        drive: 0.0,
    },
    Style {
        id: "dubstep",
        about: "half-time dubstep drop: 138-142 BPM, the snare on three, a drop bass, tape stops and washes into the drop (a 140 or 70 BPM vocal fits as it is)",
        lo: 138.0,
        hi: 142.0,
        speed: Speed::Keylock,
        lift: 0,
        kit: "drums",
        kick: &["x.........x.....", "x.........x...x."],
        beat_role: "snare",
        beat: &[HALF],
        hats: &[EIGHTHS],
        hats_full: &["x.x.x.xxx.x.x.xx", "x.x.x.x.x.x.xxxx"],
        bass: &["R ~ ~ ~ ~ ~ R ~ ~ ~ R ~ R ~ ~ ~", "R ~ ~ ~ R ~ ~ ~ ~ ~ R ~ ~ ~ O ~"],
        bass_voice: &["drop-bass"],
        bass_params: "",
        pad_voice: &["dark-pad"],
        moves: &["tape_stop", "wash", "stutter", "tape_stop"],
        voice: "robot-choir",
        drive: 0.0,
    },
];

/// The styles the flip knows: (id, what it is).
pub fn styles() -> Vec<(&'static str, &'static str)> {
    STYLES.iter().map(|s| (s.id, s.about)).collect()
}

fn style(id: &str) -> Result<&'static Style, String> {
    let id = id.trim().to_ascii_lowercase().replace([' ', '_'], "-");
    let id = match id.as_str() {
        "" => "trap",
        "chopped-and-screwed" | "chopped-screwed" | "screw" | "chopped" | "c&s" => "screwed",
        "club" | "club-edit" | "deep-house" | "4/4" => "house",
        "jersey-club" => "jersey",
        "uk-drill" | "ny-drill" => "drill",
        "drift-phonk" => "phonk",
        "juke" => "footwork",
        "half-time" | "halftime" | "half-time-dubstep" | "dubstep-drop" => "dubstep",
        other => other,
    };
    STYLES.iter().find(|s| s.id == id).ok_or_else(|| format!("unknown style {id:?}; one of: {}", STYLES.iter().map(|s| s.id).collect::<Vec<_>>().join(", ")))
}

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
    fn pick<T: Copy>(&mut self, v: &[T]) -> T {
        v[self.int(v.len())]
    }
}

fn fnv(s: &str) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for b in s.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

// ---------- tempo and speed ----------

/// The grid: the vocal's tempo times 0.5, 1 or 2, whichever is nearest the style's range (ties: as recorded).
fn grid(bpm: f64, lo: f64, hi: f64) -> f64 {
    let dist = |t: f64| if t < lo { lo / t } else if t > hi { t / hi } else { 1.0 };
    let mut best = bpm;
    for m in [1.0, 2.0, 0.5] {
        if dist(bpm * m) < dist(best) - 1e-9 {
            best = bpm * m;
        }
    }
    best
}

/// Where the style's range is nearest `t` (`t` itself when inside).
fn into_range(t: f64, lo: f64, hi: f64) -> f64 {
    t.clamp(lo, hi)
}

fn semis(ratio: f64) -> f64 {
    12.0 * ratio.log2()
}

fn tempo_text(t: f64) -> String {
    let t = (t * 100.0).round() / 100.0;
    if t.fract() == 0.0 {
        format!("{}", t as i64)
    } else {
        format!("{t}")
    }
}

// ---------- keys ----------

/// The seven pitch classes of a key's natural scale.
fn scale_pcs(k: Key) -> [u8; 7] {
    let steps: [u8; 7] = if k.minor { [0, 2, 3, 5, 7, 8, 10] } else { [0, 2, 4, 5, 7, 9, 11] };
    steps.map(|s| (k.root + s) % 12)
}

/// A key as a BeatScript `key` word: `am`, `f#m`, `eb`.
fn key_word(k: Key) -> String {
    format!("{}{}", NAMES[k.root as usize].to_ascii_lowercase(), if k.minor { "m" } else { "" })
}

/// What a beat in `beat` does under a vocal in `vocal`: None when they share their notes (same or relative), else a
/// warning that names the notes that differ and the key that would not clash.
pub fn key_clash(vocal: Key, beat: Key) -> Option<String> {
    let c = compat(vocal, beat);
    if matches!(c, Compat::Same | Compat::Relative) {
        return None;
    }
    let v = scale_pcs(vocal);
    let b = scale_pcs(beat);
    let only_v: Vec<&str> = v.iter().filter(|p| !b.contains(p)).map(|p| NAMES[*p as usize]).collect();
    let only_b: Vec<&str> = b.iter().filter(|p| !v.contains(p)).map(|p| NAMES[*p as usize]).collect();
    let t = suggest_transpose(vocal, beat);
    let fix = if matches!(t.compat, Compat::Same | Compat::Relative) && t.semitones != 0 {
        format!("; key {} ({:+} semitones) would share the vocal's notes", key_word(t.key), t.semitones)
    } else {
        String::new()
    };
    Some(format!(
        "the vocal is in {} ({}) and the beat in {} ({}): {} on the wheel, so the vocal's {} rub against the beat's {} (keep the beat in {} or {}{fix})",
        vocal.name(),
        vocal.camelot(),
        beat.name(),
        beat.camelot(),
        c.name(),
        only_v.join(" "),
        only_b.join(" "),
        key_word(vocal),
        key_word(vocal.relative()),
    ))
}

// ---------- the beat ----------

const MINOR_PROGS: [&str; 5] = ["i VI III VII", "i iv VI V", "i VII VI VII", "i i VI VII", "i VI iv V"];
const MAJOR_PROGS: [&str; 4] = ["I V vi IV", "I IV vi V", "vi IV I V", "I vi IV V"];

/// The root of a numeral, 0-based in the scale (i 0, VII 6).
fn numeral_root(n: &str) -> i64 {
    let t = n.trim_start_matches(['b', '#']).to_ascii_lowercase();
    let t: String = t.chars().take_while(|c| matches!(c, 'i' | 'v')).collect();
    match t.as_str() {
        "i" => 0,
        "ii" => 1,
        "iii" => 2,
        "iv" => 3,
        "v" => 4,
        "vi" => 5,
        "vii" => 6,
        _ => 0,
    }
}

/// A chord root's bass degree: VI and VII below the tonic, ii to iv above (as the seeded generator writes them).
fn bass_base(root: i64) -> i64 {
    if root <= 3 {
        root + 7
    } else {
        root
    }
}

/// One bar of a bass figure on the chord whose root is `root` (0-based), as degrees of the key.
fn bass_bar(fig: &str, root: i64) -> String {
    let base = bass_base(root);
    let terms: Vec<String> = fig
        .split_whitespace()
        .map(|t| {
            let (head, marks) = t.split_at(1);
            let off = match head {
                "R" => 0,
                "F" => 4,
                "O" => 7,
                _ => return "~".to_string(),
            };
            format!("{}{marks}", base + off + 1)
        })
        .collect();
    format!("[{}]", terms.join(" "))
}

fn drum_steps(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'x' => "x",
            'r' => "[x x]",
            't' => "[x x x]",
            _ => "~",
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The beat's material, chosen once.
struct Beat {
    prog: Vec<String>,
    kick: &'static str,
    beat: &'static str,
    hats: &'static str,
    hats_full: &'static str,
    bass_fig: &'static str,
    bass_voice: &'static str,
    pad_voice: &'static str,
    bass_oct: i64,
}

impl Beat {
    fn choose(st: &Style, key: Key, rng: &mut Rng) -> Beat {
        let prog = if key.minor { rng.pick(&MINOR_PROGS) } else { rng.pick(&MAJOR_PROGS) };
        Beat {
            prog: prog.split_whitespace().map(str::to_string).collect(),
            kick: rng.pick(st.kick),
            beat: rng.pick(st.beat),
            hats: rng.pick(st.hats),
            hats_full: rng.pick(st.hats_full),
            bass_fig: rng.pick(st.bass),
            bass_voice: rng.pick(st.bass_voice),
            pad_voice: rng.pick(st.pad_voice),
            // the bass's tonic in F1..E2: the tonic's degree is 8, an octave over `oct`
            bass_oct: if key.root >= 5 { 0 } else { 1 },
        }
    }

    /// The `let` lines of the beat.
    fn lets(&self, out: &mut String) {
        let bars: Vec<String> = self.prog.iter().map(|n| bass_bar(self.bass_fig, numeral_root(n))).collect();
        let _ = writeln!(out, "let kick_main = {}", drum_steps(self.kick));
        let _ = writeln!(out, "let backbeat = {}", drum_steps(self.beat));
        let _ = writeln!(out, "let hats = {}", drum_steps(self.hats));
        let _ = writeln!(out, "let hats_roll = {}", drum_steps(self.hats_full));
        let _ = writeln!(out, "let bassline = <{}>", bars.join(" "));
        let _ = writeln!(out, "let chords = <{}>", self.prog.join(" "));
    }
}

/// How full the beat is in a section.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Energy {
    /// Hats and the pad: an intro, the talk before the beat.
    Thin,
    /// Kick, backbeat, hats and bass: a verse.
    Groove,
    /// Everything, the hats rolling: a hook.
    Full,
    /// The pad and hats, no kick: a breakdown.
    Break,
}

fn beat_line(st: &Style, b: &Beat, e: Energy) -> String {
    let bass = |b: &Beat| {
        let mut s = format!("bass bassline inst={} oct={}", b.bass_voice, b.bass_oct);
        if !st.bass_params.is_empty() {
            s.push(' ');
            s.push_str(st.bass_params);
        }
        s
    };
    let pad = format!("harmony chords inst={} oct=3 vel=45..60", b.pad_voice);
    let kick = format!("kick kick_main kit={}", st.kit);
    let back = format!("{} backbeat", st.beat_role);
    let parts: Vec<String> = match e {
        Energy::Thin => vec![format!("hihat hats kit={} vel=40..60", st.kit), pad],
        Energy::Break => vec![format!("hihat hats kit={} vel=45..70", st.kit), pad, bass(b)],
        Energy::Groove => vec![kick, back, "hihat hats vel=55..80".to_string(), bass(b)],
        Energy::Full => vec![kick, back, "hihat hats_roll vel=60..95".to_string(), bass(b), pad],
    };
    format!("deck B: {}", parts.join(" | "))
}

// ---------- phrases ----------

/// A name as a section and cue may carry it: lower-case letters, digits and `_`, starting with a letter.
fn ident(s: &str) -> String {
    let mut out: String = s.trim().to_ascii_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    while out.contains("__") {
        out = out.replace("__", "_");
    }
    let out = out.trim_matches('_').to_string();
    if out.is_empty() || !out.starts_with(|c: char| c.is_ascii_alphabetic()) {
        format!("p_{out}")
    } else {
        out
    }
}

/// Section names the flip uses for itself, and words a section may not be named (numerals read as chords).
fn reserved(name: &str) -> bool {
    matches!(name, "intro" | "build" | "outro" | "vox")
        || djlive::parse::reserved(name).is_some()
        || name.starts_with("kick") || name.starts_with("hats") || name.starts_with("mel_") || matches!(name, "backbeat" | "bassline" | "chords")
}

fn energy_of(label: &str, name: &str) -> Energy {
    let l = label.to_ascii_lowercase();
    let n = name.to_ascii_lowercase();
    if l == "quiet" || n.contains("talk") || n.contains("intro") {
        Energy::Break
    } else if l == "hook" || l == "chorus" || n.starts_with("hook") || n.starts_with("chorus") {
        Energy::Full
    } else {
        Energy::Groove
    }
}

/// `beatscript phrases` output (docs/beatscript/audio.md, "Finding the cue points") -> the vocal's facts: the `# let`
/// header's name, kind, CID, tempo and offset, and every `cue NAME.LABEL at bar N   # 8 bars, ...` line (cues in seconds too).
/// Commented-out cues (dips, gaps) are skipped.
pub fn parse_phrases(text: &str) -> Result<AudioVocal, String> {
    let mut v = AudioVocal { stems: true, ..AudioVocal::default() };
    let mut cues: Vec<(String, Option<f64>, Option<f64>, u32, String)> = Vec::new(); // name, bar, secs, bars, label
    for raw in text.lines() {
        let line = raw.trim();
        if let Some(rest) = line.strip_prefix("# let ") {
            // # let NAME = stems "sha256:..." bpm B offset Ss
            let toks: Vec<&str> = rest.split_whitespace().collect();
            if let Some(n) = toks.first() {
                v.name = n.to_string();
            }
            v.stems = !toks.contains(&"audio");
            for (i, t) in toks.iter().enumerate() {
                let next = toks.get(i + 1).copied().unwrap_or("");
                match *t {
                    "bpm" => v.bpm = next.parse().unwrap_or(0.0),
                    "offset" => v.offset = next.trim_end_matches('s').parse().unwrap_or(0.0),
                    "key" => v.key = next.to_string(),
                    "license" => v.license = next.to_string(),
                    _ if t.starts_with("\"sha256:") => {
                        let c = t.trim_matches('"');
                        if c.len() == 71 && c[7..].chars().all(|h| h.is_ascii_hexdigit()) {
                            v.cid = c.to_string();
                        }
                    }
                    _ => {}
                }
            }
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        let Some(rest) = line.strip_prefix("cue ") else { continue };
        let (code, comment) = rest.split_once('#').map_or((rest, ""), |(a, b)| (a, b));
        let toks: Vec<&str> = code.split_whitespace().collect();
        let Some((src, label)) = toks.first().and_then(|t| t.split_once('.')) else { continue };
        if v.name.is_empty() {
            v.name = src.to_string();
        }
        let (bar, secs) = match toks.get(1..) {
            Some(["at", "bar", n, rest @ ..]) => {
                let mut b: f64 = n.parse().map_err(|_| format!("`{line}`: the bar is not a number"))?;
                if let ["beat", bt, ..] = rest {
                    b += bt.parse::<f64>().unwrap_or(0.0) / 4.0;
                }
                (Some(b), None)
            }
            Some(["at", s, ..]) if s.ends_with('s') => (None, Some(s.trim_end_matches('s').parse().map_err(|_| format!("`{line}`: the time is not a number"))?)),
            _ => return Err(format!("`{line}`: a cue is `at bar N` or `at 12.3s`")),
        };
        let comment = comment.trim();
        let bars: u32 = comment.split_whitespace().next().and_then(|n| n.parse().ok()).unwrap_or(8);
        let kind = if comment.contains("most repeated") {
            "hook"
        } else if comment.contains("repeated") {
            "chorus"
        } else if comment.contains("silent") {
            "silent"
        } else if comment.contains("quiet") {
            "quiet"
        } else {
            "active"
        };
        cues.push((label.to_string(), bar, secs, bars, kind.to_string()));
    }
    if cues.is_empty() {
        return Err("no `cue NAME.LABEL at ...` lines: pass what `beatscript phrases` prints".to_string());
    }
    if cues.iter().any(|c| c.1.is_some()) && v.bpm <= 0.0 {
        return Err("the cues are in bars and there is no `# let ... bpm B` line to say how long a bar is".to_string());
    }
    for (name, bar, secs, bars, label) in cues {
        let at = match (bar, secs) {
            (Some(b), _) => v.offset + b * 4.0 * 60.0 / v.bpm,
            (_, Some(s)) => s,
            _ => unreachable!(),
        };
        v.phrases.push(Phrase { name, at, bars, label });
    }
    Ok(v)
}

/// Syllables of a lyric line, roughly (vowel groups, a hyphen cuts, `_` is a rest): how many notes it wants.
fn syllables(line: &str) -> usize {
    let mut n = 0;
    for word in line.split(|c: char| c.is_whitespace() || c == '-') {
        if word == "_" {
            n += 1;
            continue;
        }
        let w: Vec<char> = word.to_ascii_lowercase().chars().filter(|c| c.is_ascii_alphabetic()).collect();
        if w.is_empty() {
            continue;
        }
        let vowel = |c: char| matches!(c, 'a' | 'e' | 'i' | 'o' | 'u' | 'y');
        let mut groups = 0;
        let mut prev = false;
        for c in &w {
            let v = vowel(*c);
            if v && !prev {
                groups += 1;
            }
            prev = v;
        }
        // a silent final e ("time", "slow-e")
        if groups > 1 && w.last() == Some(&'e') && !vowel(w[w.len() - 2]) {
            groups -= 1;
        }
        n += groups.max(1);
    }
    n
}

/// Rhythm cells for a sung line: one note per hit; the line wraps over the cell bar by bar.
const SING_CELLS: [&str; 6] = ["x.x.x.x.x...x...", "x..x..x.x.x.....", "x.x.x...x.x.x...", "..x.x.x...x.x.x.", "x.xxx...x.x.....", "x...x.x.x...x.x."];
/// Melodic contours over the key (degrees), low: the vocal about A3 to F4.
const CONTOURS: [[i64; 8]; 5] = [[1, 3, 5, 3, 1, 3, 2, 1], [5, 5, 3, 1, 3, 3, 2, 1], [1, 1, 3, 5, 6, 5, 3, 2], [3, 2, 1, 2, 3, 5, 3, 1], [5, 3, 2, 1, 2, 3, 1, 1]];

fn melody_bar(cell: &str, contour: &[i64; 8], from: usize) -> (String, usize) {
    let mut k = from;
    let terms: Vec<String> = cell
        .chars()
        .map(|c| {
            if c == 'x' {
                let d = contour[k % contour.len()];
                k += 1;
                d.to_string()
            } else {
                "~".to_string()
            }
        })
        .collect();
    (format!("[{}]", terms.join(" ")), k)
}

// ---------- the program ----------

/// Write the flip.
pub fn flip(req: &FlipRequest) -> Result<Flipped, String> {
    let st = style(&req.style)?;
    let seed_text = if req.seed.trim().is_empty() { "1".to_string() } else { req.seed.trim().to_string() };
    let sv = seed_value(&seed_text);
    let mut warnings: Vec<String> = Vec::new();

    // what the seed stream is keyed by: the vocal (its content address, or its words), the style and the seed
    let vocal_id = match &req.vocal {
        Vocal::Audio(a) => a.cid.clone(),
        Vocal::Lyrics(l) => l.lines.join("\n"),
    };
    let mut rng = Rng(Mulberry32::new((sv ^ fnv(&vocal_id) ^ fnv(st.id).rotate_left(7)) as f64));

    // ---- tempo and speed
    let (source_bpm, vocal_key) = match &req.vocal {
        Vocal::Audio(a) => {
            if !(a.cid.len() == 71 && a.cid.starts_with("sha256:") && a.cid[7..].chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))) {
                return Err(format!("the vocal's content address {:?} is not `sha256:` and 64 lower-case hex digits: a program names audio by content address only", a.cid));
            }
            if !(20.0..=400.0).contains(&a.bpm) {
                return Err(format!("the vocal's tempo {} is out of range (20 to 400 BPM): say the tempo its phrases are counted on", a.bpm));
            }
            let k = if a.key.trim().is_empty() {
                warnings.push("the vocal's key is not known, so the beat could not follow it: measure it (`beatscript flip FILE.wav` reads it from the audio) and say it".to_string());
                None
            } else {
                Some(Key::parse(&a.key).ok_or_else(|| format!("{:?} is not a key (write am, f#m, c, 8A)", a.key))?)
            };
            (a.bpm, k)
        }
        Vocal::Lyrics(l) => {
            if l.lines.iter().all(|x| x.trim().is_empty()) {
                return Err("no lyrics: give one phrase a line".to_string());
            }
            let t = req.bpm.unwrap_or((st.lo + st.hi) / 2.0).round();
            if !(40.0..=300.0).contains(&t) {
                return Err(format!("bpm {t} is out of range (40..300)"));
            }
            (t, None)
        }
    };
    let lyrics = matches!(req.vocal, Vocal::Lyrics(_));
    let speed = if req.speed.trim().is_empty() {
        st.speed
    } else {
        match req.speed.trim().to_ascii_lowercase().as_str() {
            "natural" | "none" | "1" | "1x" => Speed::Natural,
            "keylock" | "key-lock" | "stretch" => Speed::Keylock,
            "varispeed" | "vari" | "turntable" | "tape" => Speed::Varispeed,
            r => {
                let r = r.trim_end_matches('x');
                let v: f64 = r.parse().map_err(|_| format!("speed {:?} is not natural, keylock, varispeed or a ratio (0.8, 1.15)", req.speed))?;
                if !(0.5..=2.0).contains(&v) {
                    return Err(format!("speed {v} is out of range (0.5 to 2)"));
                }
                Speed::Ratio(v)
            }
        }
    };
    let grid_bpm = if lyrics { source_bpm } else { grid(source_bpm, st.lo, st.hi) };
    let (bpm, speed_word, keylock, shift) = if lyrics {
        (grid_bpm, "natural", false, 0.0)
    } else {
        match speed {
            Speed::Natural => (grid_bpm, "natural", false, 0.0),
            Speed::Keylock => (into_range(grid_bpm, st.lo, st.hi), "keylock", true, 0.0),
            Speed::Varispeed => {
                // a club edit: whole semitones (so the beat sits in the key the vocal is heard in), the style's lift first, then
                // the nearest that lands in the range, from a semitone down to four up; further than that is key-locked
                let order: Vec<i32> = (0..=6).flat_map(|d| [st.lift - d, st.lift + d]).filter(|k| (-1..=4).contains(k)).collect();
                match order.iter().map(|k| (*k, grid_bpm * 2f64.powf(*k as f64 / 12.0))).find(|(_, t)| *t >= st.lo - 0.5 && *t <= st.hi + 0.5) {
                    Some((k, t)) => (t, "varispeed", false, k as f64),
                    None => {
                        let t = into_range(grid_bpm, st.lo, st.hi);
                        warnings.push(format!(
                            "the vocal at {} BPM is {:+.1} semitones from {}'s {}-{} BPM: too far to move like a turntable (it would sound chipmunked or dragged), so it is key-locked at {} BPM",
                            tempo_text(grid_bpm),
                            semis(t / grid_bpm),
                            st.id,
                            st.lo,
                            st.hi,
                            tempo_text(t)
                        ));
                        (t, "keylock", true, 0.0)
                    }
                }
            }
            Speed::Ratio(r) => {
                let s = semis(r);
                let cents = (s - s.round()) * 100.0;
                if cents.abs() > 10.0 {
                    warnings.push(format!("{r}x moves the vocal {s:+.2} semitones, {cents:+.0} cents off the nearest semitone: the beat is tuned to {:+} and the vocal sits {:.0} cents from it (speed varispeed snaps to a semitone)", s.round(), cents.abs()));
                }
                (grid_bpm * r, "varispeed", false, s)
            }
        }
    };
    let bpm = (bpm * 100.0).round() / 100.0;
    if !(40.0..=300.0).contains(&bpm) {
        return Err(format!("the flip's tempo {bpm} is out of range (40 to 300 BPM)"));
    }
    if !lyrics && speed_word == "natural" && (bpm < st.lo - 0.5 || bpm > st.hi + 0.5) {
        warnings.push(format!("the vocal at {} BPM is outside {}'s {}-{} BPM even on a half- or double-time grid: speed keylock or varispeed moves it into the range", tempo_text(source_bpm), st.id, st.lo, st.hi));
    }
    let ratio = bpm / grid_bpm;

    // ---- keys: the beat follows the key the vocal is heard in
    let heard_key = vocal_key.map(|k| k.transposed(shift.round() as i32));
    let key = if !req.key.trim().is_empty() {
        let k = Key::parse(&req.key).ok_or_else(|| format!("{:?} is not a key (write am, f#m, c, 8A)", req.key))?;
        if let Some(h) = heard_key {
            if let Some(w) = key_clash(h, k) {
                warnings.push(w);
            }
        }
        k
    } else if let Some(h) = heard_key {
        h
    } else {
        let minors = [9u8, 4, 2, 7, 0, 5];
        Key::new(rng.pick(&minors), true)
    };

    // ---- the beat
    let beat = Beat::choose(st, key, &mut rng);
    let move_from = rng.int(st.moves.len());
    let next_move = |i: usize| st.moves[(move_from + i) % st.moves.len()];

    // ---- the sections: intro, the vocal's phrases (a build before the first hook), outro
    struct Sec {
        name: String,
        bars: u32,
        energy: Energy,
        body: Vec<String>,
        phrase: Option<String>,
        end_move: Option<String>,
    }
    let mut secs: Vec<Sec> = Vec::new();
    let mut head: Vec<String> = Vec::new();
    let mut lets: Vec<String> = Vec::new();
    let vname;
    let mut private = false;
    let mut total: u32 = 0;
    let intro_bars = 8;
    secs.push(Sec { name: "intro".to_string(), bars: intro_bars, energy: Energy::Thin, body: vec!["master: filter lp 500 -> 16000 over 8 bars".to_string()], phrase: None, end_move: None });
    total += intro_bars;
    let mut used = std::collections::BTreeSet::new();
    let mut unique = |base: String| {
        let mut n = if reserved(&base) { format!("{base}_v") } else { base };
        let stem = n.clone();
        let mut i = 2;
        while used.contains(&n) {
            n = format!("{stem}_{i}");
            i += 1;
        }
        used.insert(n.clone());
        n
    };
    let mut built = false;
    let mut moves_used = 0usize;
    match &req.vocal {
        Vocal::Audio(a) => {
            vname = match ident(&a.name) {
                n if a.name.trim().is_empty() || reserved(&n) => "vox".to_string(),
                n => n,
            };
            private = a.license.trim().is_empty() || a.license.contains("restricted");
            // the phrases: as given, or 8-bar runs of the recording
            let mut phrases = a.phrases.clone();
            if phrases.is_empty() {
                let bar_s = 4.0 * 60.0 / a.bpm;
                let n = (((a.seconds - a.offset) / bar_s) / 8.0).floor().max(1.0) as usize;
                phrases = (0..n.min(12)).map(|i| Phrase { name: format!("part_{}", i + 1), at: a.offset + i as f64 * 8.0 * bar_s, bars: 8, label: "active".to_string() }).collect();
                warnings.push("no phrases were given, so the vocal is cut into 8-bar runs from its offset: run `beatscript phrases` on the vocal stem for its real phrases".to_string());
            }
            let m = grid_bpm / a.bpm;
            let stem_sel = if a.stems { " vocals" } else { "" };
            let mut cue_lines: Vec<String> = Vec::new();
            let mut skipped = 0;
            for p in phrases.iter().filter(|p| p.label != "silent") {
                let bars = ((p.bars as f64 * m).round() as u32).clamp(1, MAX_SECTION_BARS);
                if total + bars + 8 > MAX_BARS {
                    skipped += 1;
                    continue;
                }
                // the cue and the section share one name, unique in the program
                let cue = unique(ident(&p.name));
                cue_lines.push(format!("cue {vname}.{cue} at {}s", secs_text(p.at)));
                let energy = energy_of(&p.label, &p.name);
                if energy == Energy::Full && !built {
                    built = true;
                    secs.push(Sec {
                        name: "build".to_string(),
                        bars: 4,
                        energy: Energy::Break,
                        body: vec!["master: filter hp 20 -> 900 over 4 bars".to_string(), "macro riser on B over 4 bars".to_string()],
                        phrase: None,
                        end_move: None,
                    });
                    total += 4;
                }
                let mv = next_move(moves_used);
                moves_used += 1;
                let mut body = vec![format!("deck A: {vname}{stem_sel} @{cue}")];
                if built && energy == Energy::Full {
                    body.push("master: filter off".to_string());
                }
                body.push(format!("at bar {}: macro {mv} on A{}", bars - 1, if mv == "tape_stop" || mv == "spin_back" { " over 1 bars" } else { "" }));
                secs.push(Sec { name: cue.clone(), bars, energy, body, phrase: Some(cue), end_move: Some(mv.to_string()) });
                total += bars;
            }
            if skipped > 0 {
                warnings.push(format!("{skipped} phrase(s) left out to keep the flip under {MAX_BARS} bars"));
            }
            if secs.len() == 1 {
                return Err("no phrase to flip: every phrase given is silent".to_string());
            }
            let mut decl = format!("let {vname} = {} \"{}\" bpm {}", if a.stems { "stems" } else { "audio" }, a.cid, tempo_text(grid_bpm));
            if let Some(k) = vocal_key {
                let _ = write!(decl, " key {}", key_word(k));
            }
            if a.offset.abs() > 1e-9 {
                let _ = write!(decl, " offset {}s", secs_text(a.offset));
            }
            if keylock {
                decl.push_str(" keylock");
            }
            if !private {
                let _ = write!(decl, " license {}", a.license.trim());
            }
            if private {
                head.push("use restricted".to_string());
            }
            lets.push(decl);
            lets.extend(cue_lines);
        }
        Vocal::Lyrics(l) => {
            vname = String::new();
            let voice = if l.voice.trim().is_empty() { st.voice.to_string() } else { l.voice.trim().to_string() };
            let cell = rng.pick(&SING_CELLS);
            let hits = cell.chars().filter(|c| *c == 'x').count().max(1);
            let mut contour_i = rng.int(CONTOURS.len());
            let mut melody_lets: Vec<String> = Vec::new();
            for (i, line) in l.lines.iter().map(|x| x.trim()).filter(|x| !x.is_empty()).enumerate() {
                if line.contains('"') {
                    return Err(format!("lyric line {} has a `\"`: write it without quotes", i + 1));
                }
                let syl = syllables(line).max(1);
                // the bars the line needs, then a section of 4 or 8 that it wraps over (a short line repeats, as a hook does)
                let bars = if syl.div_ceil(hits) <= 4 { 4 } else { 8 };
                if total + bars + 8 > MAX_BARS {
                    warnings.push(format!("lyric lines from {} on are left out to keep the flip under {MAX_BARS} bars", i + 1));
                    break;
                }
                let contour = CONTOURS[contour_i % CONTOURS.len()];
                contour_i += 1;
                let mut k = 0;
                let mut mbars = Vec::new();
                for _ in 0..bars {
                    let (t, k2) = melody_bar(cell, &contour, k);
                    k = k2;
                    mbars.push(t);
                }
                let mel = format!("mel_{}", i + 1);
                melody_lets.push(format!("let {mel} = <{}>", mbars.join(" ")));
                let energy = if i % 4 == 3 || (i > 0 && i % 2 == 1) { Energy::Full } else { Energy::Groove };
                if energy == Energy::Full && !built {
                    built = true;
                    secs.push(Sec {
                        name: "build".to_string(),
                        bars: 4,
                        energy: Energy::Break,
                        body: vec!["master: filter hp 20 -> 900 over 4 bars".to_string(), "macro riser on B over 4 bars".to_string()],
                        phrase: None,
                        end_move: None,
                    });
                    total += 4;
                }
                let mv = next_move(moves_used);
                moves_used += 1;
                let mut body = vec![format!("deck A: melody {mel} oct=5 inst=fm-bell vel=8..12"), format!("deck A: sing \"{line}\" on melody bars={bars} voice={voice}")];
                if built && energy == Energy::Full {
                    body.push("master: filter off".to_string());
                }
                body.push(format!("at bar {}: macro {mv} on A{}", bars - 1, if mv == "tape_stop" || mv == "spin_back" { " over 1 bars" } else { "" }));
                secs.push(Sec { name: unique(format!("line_{}", i + 1)), bars, energy, body, phrase: Some(line.to_string()), end_move: Some(mv.to_string()) });
                total += bars;
            }
            lets.extend(melody_lets);
        }
    }
    secs.push(Sec {
        name: "outro".to_string(),
        bars: 8,
        energy: Energy::Groove,
        body: vec!["master: filter lp 16000 -> 400 over 8 bars".to_string(), "at bar 7: macro tape_stop on B over 1 bars".to_string()],
        phrase: None,
        end_move: Some("tape_stop".to_string()),
    });

    // ---- the text
    let name = if !req.name.trim().is_empty() {
        req.name.trim().replace('\n', " ")
    } else {
        let what = match &req.vocal {
            Vocal::Audio(_) => vname.clone(),
            Vocal::Lyrics(_) => "lyrics".to_string(),
        };
        format!("{} flip of {what} ({})", st.id, key_word(key))
    };
    let mut text = String::new();
    let _ = writeln!(text, "#! beatscript 2");
    let _ = writeln!(text, "#! name: {name}");
    let _ = writeln!(text, "#! generator: {GENERATOR}@{VERSION}");
    let _ = writeln!(text, "#! seed: {seed_text}");
    let _ = writeln!(text, "#! genre: {}", st.id);
    if private {
        let _ = writeln!(text, "#! visibility: private");
    } else if lyrics {
        let _ = writeln!(text, "#! license: CC0-1.0");
    }
    // the why, in comments a reader keeps
    match &req.vocal {
        Vocal::Audio(_) => {
            let _ = writeln!(text, "# A {} flip: the vocal on deck A, played from its phrases; the beat on deck B in the key the vocal is heard in.", st.id);
            let how = match speed_word {
                "natural" if (grid_bpm - source_bpm).abs() > 1e-9 => format!("as recorded, its {} BPM counted as {} on this grid", tempo_text(source_bpm), tempo_text(grid_bpm)),
                "natural" => "as recorded".to_string(),
                "keylock" => format!("stretched from {} to {} BPM with its pitch kept (keylock)", tempo_text(grid_bpm), tempo_text(bpm)),
                _ => format!("{} to {} BPM like a turntable ({:.3}x), so its pitch moves {:+.2} semitones and the beat follows", tempo_text(grid_bpm), tempo_text(bpm), ratio, shift),
            };
            let _ = writeln!(text, "# The vocal plays {how}.");
            if let (Some(v), Some(h)) = (vocal_key, heard_key) {
                if v != h {
                    let _ = writeln!(text, "# Recorded in {}, heard in {} ({}): the bass and pad are in {}.", v.name(), h.name(), h.camelot(), key.name());
                } else {
                    let _ = writeln!(text, "# The vocal is in {} ({}): the bass and pad are in {}.", v.name(), v.camelot(), key.name());
                }
            }
            if private {
                let _ = writeln!(text, "# A sampled vocal with no reuse licence: this program is private, and its audio stays with you.");
            }
        }
        Vocal::Lyrics(_) => {
            let _ = writeln!(text, "# A {} flip of typed lyrics: BeatScript's formant voice sings each line on deck A, the beat is on deck B. CC0.", st.id);
        }
    }
    for h in &head {
        let _ = writeln!(text, "{h}");
    }
    let _ = writeln!(text, "tempo {}", tempo_text(bpm));
    let _ = writeln!(text, "key {}", key_word(key));
    for l in &lets {
        let _ = writeln!(text, "{l}");
    }
    let mut beat_lets = String::new();
    beat.lets(&mut beat_lets);
    text.push_str(&beat_lets);
    // the master: a level and a little drive to round the peaks (BeatScript has no limiter), fitted with listen so the beat
    // lands near -14 LUFS with its true peak under -1 dBTP
    let _ = writeln!(text, "master: level {}", master_level(st.id));
    let _ = writeln!(text, "master: drive {}", st.drive.max(MASTER_DRIVE));
    if lyrics {
        // the sung line keeps the low end to the bass
        let _ = writeln!(text, "deck A: filter hp 150");
    }
    if !lyrics {
        // the booth starts clean: what a set before it left on the decks (a pitch fader, a filter, the vocoder, a key lock) would
        // move the vocal off the key and tempo this program is written in
        let _ = writeln!(text, "# start clean: pitch faders at zero, no filter on the vocal, the vocoder off{}", if keylock { "" } else { ", no key lock" });
        let _ = writeln!(text, "do deck pitch deck=A value=0");
        let _ = writeln!(text, "do deck pitch deck=B value=0");
        let _ = writeln!(text, "do inserts on effect=filter on=false target=A");
        let _ = writeln!(text, "do vocoder set on=false");
        if !keylock {
            let _ = writeln!(text, "do key lock deck=A on=false");
        }
        let _ = writeln!(text, "do mixer deck=A volume=0.7");
        let _ = writeln!(text, "do mixer deck=B volume=0.85");
        let _ = writeln!(text, "do mixer crossfader=0.5");
    }
    for s in &secs {
        let _ = writeln!(text, "section {} {} bars {{", s.name, s.bars);
        for b in &s.body {
            if b.starts_with("deck A:") {
                let _ = writeln!(text, "  {b}");
            }
        }
        let _ = writeln!(text, "  {}", beat_line(st, &beat, s.energy));
        for b in &s.body {
            if !b.starts_with("deck A:") {
                let _ = writeln!(text, "  {b}");
            }
        }
        let _ = writeln!(text, "}}");
    }
    let _ = writeln!(text, "arrange {}", secs.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(" "));

    Ok(Flipped {
        text,
        style: st.id.to_string(),
        seed: seed_text,
        bpm,
        source_bpm,
        grid_bpm,
        ratio,
        speed: speed_word.to_string(),
        shift,
        vocal_key,
        heard_key,
        key,
        sections: secs.iter().map(|s| Section { name: s.name.clone(), bars: s.bars, phrase: s.phrase.clone(), end_move: s.end_move.clone() }).collect(),
        warnings,
        private,
    })
}

fn secs_text(v: f64) -> String {
    djlive::audio::secs_text(v)
}

/// `flip` as JSON: the program and what it chose, or `{ok: false, error}`.
pub fn flip_json(req: &FlipRequest) -> String {
    match flip(req) {
        Ok(f) => f.json().js_stringified(),
        Err(e) => JsonValue::Object(JsonObject::from_pairs([("ok", JsonValue::Bool(false)), ("error", JsonValue::str(e))])).js_stringified(),
    }
}
