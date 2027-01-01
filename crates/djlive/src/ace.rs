//! Generated samples (docs/beatscript/ext-ace.md): `sample NAME from ace [MODE SOURCE] ["PROMPT"] {param} [else NAME]` names
//! a clip a music model (ACE-Step) makes on the desktop booth, the way `sample NAME from "sha256:..."` names a file, and
//! `row: clip NAME [pattern] [crop=..] [gain=] [fade=] [route=vocoder]` places it, as it places any sample.
//!
//! This module is the language's half: the modes, the params and their defaults, the canonical form, the checks and the
//! request a host sends. It is pure: no model, no file, no worker, no clock. **Desktop only**: every host parses and checks
//! a generated sample; only the desktop booth ([`crate::env::Registry::desktop_booth`]) makes or plays one, and any other
//! host says so at the line. A generated clip is private: the program must say `use restricted`, and the audio never
//! leaves the machine that made it.
//!
//! Determinism: [`AceClip::request`] is the SHA-256 of everything in the text that makes the audio (mode, source, prompt,
//! lyrics, key, tempo, length, seed, takes and the mode's params; not the sample's name, nor where or when it plays). The host
//! adds the model's revision and its sources' hashes to make its cache key. A clip the person kept is pinned by the SHA-256
//! of its file (`pin="sha256:..."`): a pinned sample is never made again, and one whose file is missing says so.
//! Nothing here is in the CID of a program without an `ace`.

use crate::ast::{AceDecl, AceSource, Param, ParamValue, Word};
use crate::diag::Diagnostic;
use djengine::json::{JsonObject, JsonValue};

/// The modes after `ace` (none: `make`, from the prompt alone). Each but `make` names a source.
pub const MODES: [&str; 7] = ["remix", "repaint", "retake", "rewrite", "lego", "complete", "extract"];
/// The params with a number, range or word value.
pub const PARAMS: [&str; 17] = ["ask", "bars", "cap", "crop", "every", "gate", "key", "range", "seed", "shift", "stem", "steps", "strength", "swap", "take", "takes", "voice"];
/// The params whose value is quoted.
pub const STRING_PARAMS: [&str; 2] = ["lyrics", "pin"];
/// The stems `lego`, `complete` and `extract` name (ACE-Step's track names).
pub const STEMS: [&str; 12] = ["vocals", "backing_vocals", "drums", "bass", "guitar", "keyboard", "percussion", "strings", "synth", "fx", "brass", "woodwinds"];
pub const DEFAULT_SEED: u64 = 1;
pub const DEFAULT_BARS: u32 = 8;
pub const MAX_BARS: u32 = 32;
pub const MAX_TAKES: u32 = 4;
/// `every N bars` makes the clip again at most this many times (`cap=`); with no `cap=`, [`DEFAULT_CAP`].
pub const MAX_CAP: u32 = 16;
pub const DEFAULT_CAP: u32 = 4;
pub const MAX_EVERY: u32 = 64;
pub const DEFAULT_STRENGTH: f64 = 0.5;
pub const MAX_PROMPT: usize = 400;
pub const MAX_LYRICS: usize = 2000;
/// The longest clip, in seconds at the program's tempo (`bars=32` at 60 BPM is 128 s).
pub const MAX_SECONDS: f64 = 240.0;
/// A repaint's range ends at most at this bar of its source.
pub const MAX_RANGE_BAR: u32 = 256;
/// The bars a phrase is (`swap=phrase`).
pub const PHRASE_BARS: u32 = 8;
/// `steps=`: the sampler's steps, 1 to this (the worker's default, turbo's 8, when it is not said).
pub const MAX_STEPS: u32 = 100;
/// `shift=`: the timestep shift, 0 to this (the worker's default, 1.0, when it is not said).
pub const MAX_SHIFT: f64 = 10.0;
/// `voice=`: who sings; `none` is instrumental.
pub const VOICES: [&str; 4] = ["none", "male", "female", "duet"];
/// `gate=`: what a take must match to play: its measured key, its tempo, or both (`key+tempo`).
pub const GATES: [&str; 3] = ["key", "tempo", "key+tempo"];
/// `crop=A..B` ends at most at this beat of its source (256 bars of 4).
pub const MAX_CROP_BEAT: u32 = 1024;
/// What a line says on every host that is not the desktop booth.
pub const NOT_HERE: &str = "`ace` needs the desktop booth";

/// What a generated sample is made from, checked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// A sample of this program declared above it (a file by its hash, a spoken or another generated sample).
    Sample(String),
    /// A section of this program, rendered by the booth.
    Section(String),
    /// What a deck holds when the program is evaluated (by its content address).
    Deck(String),
    /// A stored program, by its CID: the booth finds its text among the programs it keeps and renders it headless.
    Program(String),
    /// A track of the seeded generator: the call as its canonical text says it (`gen@7 acid seed=42`). The booth generates the
    /// program (fitted to this program's key and tempo, as any call is) and renders it headless.
    Gen(String),
}

impl Source {
    pub fn json(&self) -> JsonValue {
        let (k, v) = match self {
            Source::Sample(n) => ("sample", n),
            Source::Section(n) => ("section", n),
            Source::Deck(n) => ("deck", n),
            Source::Program(n) => ("program", n),
            Source::Gen(n) => ("gen", n),
        };
        JsonValue::Object(JsonObject::from_pairs([(k, JsonValue::str(v.clone()))]))
    }
}

/// A generated sample, checked: everything a host needs to make it, to schedule it and to play it.
#[derive(Clone, Debug, PartialEq)]
pub struct AceClip {
    pub name: String,
    /// `make`, `remix`, ... (one of [`MODES`], or `make`).
    pub mode: &'static str,
    pub source: Option<Source>,
    pub prompt: Option<String>,
    /// The lyrics, one line a line (`/` in the text).
    pub lyrics: Option<String>,
    /// The key it is made in: `key=` or the program's ("A minor").
    pub key: String,
    /// The program's tempo.
    pub bpm: f64,
    /// `make`: its length in bars and seconds at the program's tempo. Other modes take their source's length (None).
    pub bars: Option<u32>,
    pub seconds: Option<f64>,
    pub seed: u64,
    pub takes: u32,
    /// The take that plays (0 to takes - 1).
    pub take: u32,
    pub strength: Option<f64>,
    /// `repaint`: the bars of the source made again, `[from, to)`.
    pub range: Option<(u32, u32)>,
    pub stem: Option<&'static str>,
    /// `every=N`: made again every N bars of playback, at most `cap` times (each time seed + takes·round).
    pub every: Option<u32>,
    pub cap: u32,
    /// `ask=N`: the request goes out at bar N of playback (None: when the program is evaluated).
    pub ask: Option<u32>,
    /// Where a newly ready take may replace the one playing: `bar` or `phrase`.
    pub swap: &'static str,
    /// `pin="sha256:..."`: the kept file; nothing is made.
    pub pin: Option<String>,
    /// `crop=A..B`: the beats of the source it is made from, `[from, to)` (not `make`).
    pub crop: Option<(u32, u32)>,
    /// `steps=`: the sampler's steps (None: the worker's default).
    pub steps: Option<u32>,
    /// `shift=`: the timestep shift (None: the worker's default).
    pub shift: Option<f64>,
    /// `voice=`: `none` (instrumental), `male`, `female` or `duet` (None: the worker reads the prompt).
    pub voice: Option<&'static str>,
    /// `gate=`: `key`, `tempo` or `key+tempo`: a take plays only when its measured key (the program's, or its relative) and tempo
    /// (the program's, or half or double it) match. Not in the request: it chooses among takes, it makes no audio.
    pub gate: Option<&'static str>,
    /// `else NAME`: the sample that plays while this one is not ready (None: silence).
    pub otherwise: Option<String>,
    /// The SHA-256 (hex) of the request ([`AceClip::request_doc`]).
    pub request: String,
    /// Where it is declared.
    pub span: crate::diag::Span,
}

impl AceClip {
    /// The document whose SHA-256 is [`AceClip::request`]: what makes the audio, from the text. Keys sorted (JsonObject keeps
    /// the order given, so it is given sorted).
    pub fn request_doc(&self) -> JsonValue {
        let mut f: Vec<(&str, JsonValue)> = Vec::new();
        if let Some(b) = self.bars {
            f.push(("bars", JsonValue::int(i64::from(b))));
        }
        f.push(("bpm", JsonValue::Number(self.bpm)));
        if let Some((a, b)) = self.crop {
            f.push(("crop", JsonValue::Array(vec![JsonValue::int(i64::from(a)), JsonValue::int(i64::from(b))])));
        }
        f.push(("format", JsonValue::str("beatscript-ace/1")));
        f.push(("key", JsonValue::str(self.key.clone())));
        if let Some(l) = &self.lyrics {
            f.push(("lyrics", JsonValue::str(l.clone())));
        }
        f.push(("mode", JsonValue::str(self.mode)));
        if let Some(p) = &self.prompt {
            f.push(("prompt", JsonValue::str(p.clone())));
        }
        if let Some((a, b)) = self.range {
            f.push(("range", JsonValue::Array(vec![JsonValue::int(i64::from(a)), JsonValue::int(i64::from(b))])));
        }
        f.push(("seed", JsonValue::int(self.seed as i64)));
        if let Some(s) = self.shift {
            f.push(("shift", JsonValue::Number(s)));
        }
        if let Some(s) = &self.source {
            f.push(("source", s.json()));
        }
        if let Some(s) = self.stem {
            f.push(("stem", JsonValue::str(s)));
        }
        if let Some(s) = self.steps {
            f.push(("steps", JsonValue::int(i64::from(s))));
        }
        if let Some(s) = self.strength {
            f.push(("strength", JsonValue::Number(s)));
        }
        f.push(("takes", JsonValue::int(i64::from(self.takes))));
        if let Some(v) = self.voice {
            f.push(("voice", JsonValue::str(v)));
        }
        JsonValue::Object(JsonObject::from_pairs(f))
    }

    /// Every field, for `Compiled::ace` as JSON (the host's input, the check report).
    pub fn json(&self) -> JsonValue {
        let opt_s = |v: &Option<String>| v.as_ref().map_or(JsonValue::Null, |s| JsonValue::str(s.clone()));
        JsonValue::Object(JsonObject::from_pairs([
            ("sample", JsonValue::str(self.name.clone())),
            ("mode", JsonValue::str(self.mode)),
            ("source", self.source.as_ref().map_or(JsonValue::Null, Source::json)),
            ("prompt", opt_s(&self.prompt)),
            ("lyrics", opt_s(&self.lyrics)),
            ("key", JsonValue::str(self.key.clone())),
            ("bpm", JsonValue::Number(self.bpm)),
            ("bars", self.bars.map_or(JsonValue::Null, |b| JsonValue::int(i64::from(b)))),
            ("seconds", self.seconds.map_or(JsonValue::Null, JsonValue::Number)),
            ("seed", JsonValue::int(self.seed as i64)),
            ("takes", JsonValue::int(i64::from(self.takes))),
            ("take", JsonValue::int(i64::from(self.take))),
            ("strength", self.strength.map_or(JsonValue::Null, JsonValue::Number)),
            ("range", self.range.map_or(JsonValue::Null, |(a, b)| JsonValue::Array(vec![JsonValue::int(i64::from(a)), JsonValue::int(i64::from(b))]))),
            ("stem", self.stem.map_or(JsonValue::Null, JsonValue::str)),
            ("every", self.every.map_or(JsonValue::Null, |b| JsonValue::int(i64::from(b)))),
            ("cap", JsonValue::int(i64::from(self.cap))),
            ("ask", self.ask.map_or(JsonValue::Null, |b| JsonValue::int(i64::from(b)))),
            ("swap", JsonValue::str(self.swap)),
            ("pin", opt_s(&self.pin)),
            ("crop", self.crop.map_or(JsonValue::Null, |(a, b)| JsonValue::Array(vec![JsonValue::int(i64::from(a)), JsonValue::int(i64::from(b))]))),
            ("steps", self.steps.map_or(JsonValue::Null, |b| JsonValue::int(i64::from(b)))),
            ("shift", self.shift.map_or(JsonValue::Null, JsonValue::Number)),
            ("voice", self.voice.map_or(JsonValue::Null, JsonValue::str)),
            ("gate", self.gate.map_or(JsonValue::Null, JsonValue::str)),
            ("else", opt_s(&self.otherwise)),
            ("request", JsonValue::str(self.request.clone())),
        ]))
    }

    /// The seed of take `n` of round `round` (round 0: when evaluated; `every` adds one a time): seed + takes·round + n.
    pub fn seed_of(&self, round: u32, n: u32) -> u64 {
        self.seed.wrapping_add(u64::from(self.takes) * u64::from(round)).wrapping_add(u64::from(n))
    }
}

/// The lyrics as the canonical form writes them: each line trimmed, the lines joined with ` / `, empty lines dropped.
pub fn canonical_lyrics(text: &str) -> String {
    text.split(['/', '\n']).map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" / ")
}

fn source_text(s: &AceSource) -> String {
    match s {
        AceSource::Sample(w) => w.text.clone(),
        AceSource::Section(w) => format!("section {}", w.text),
        AceSource::Deck(w) => format!("deck {}", w.text),
        AceSource::Program(w) => format!("program {}", w.text),
        AceSource::Gen(w) => w.text.clone(),
    }
}

/// A `gate=` value as its canonical text says it (`key`, `tempo`, `key+tempo`; each once, key first), or None when it is not
/// one.
pub fn gate_word(text: &str) -> Option<&'static str> {
    let words: Vec<&str> = text.split('+').collect();
    if words.is_empty() || words.iter().any(|w| !matches!(*w, "key" | "tempo")) {
        return None;
    }
    match (words.contains(&"key"), words.contains(&"tempo")) {
        (true, true) => Some("key+tempo"),
        (true, false) => Some("key"),
        (false, true) => Some("tempo"),
        _ => None,
    }
}

/// The generator call an `ace` source word holds (the lexer's collapsed spelling), read again.
pub fn gen_call(word: &str) -> Option<crate::gen::GenCall> {
    let toks = crate::lex::lex(word).tokens;
    crate::gen::runs(&toks).into_iter().next().and_then(|r| r.r.ok())
}

fn is_default(name: &str, v: &ParamValue) -> bool {
    let n = |x: f64| matches!(v, ParamValue::Num(k) if k.value == x);
    match name {
        "take" => n(0.0),
        "takes" => n(1.0),
        "cap" => n(f64::from(DEFAULT_CAP)),
        "swap" => matches!(v, ParamValue::Word(w) if w.text == "bar"),
        _ => false,
    }
}

/// The declaration as the canonical form writes it: `sample NAME from ace [MODE SOURCE] ["PROMPT"]` then every param sorted by
/// name (`seed=` always, the defaults `take=0 takes=1 cap=4 swap=bar` left out, the lyrics' lines joined by ` / `), then
/// `else NAME`. A program that writes the defaults and one that leaves them out are one program. A default is left out only
/// where leaving it out cannot hide an error (`clip` refuses a param said twice, and `cap=` with no `every=`): there it is
/// written as it was, so fmt never makes a program that does not check into one that does. A program that checks has neither,
/// so its canonical text is the same either way.
pub fn canonical(d: &AceDecl) -> String {
    let said = |name: &str| d.params.iter().filter(|p| p.name.text == name).count() + d.strings.iter().filter(|(k, _)| k.text == name).count();
    let mut t = format!("sample {} from ace", d.name.text);
    if let (Some(m), Some(s)) = (&d.mode, &d.source) {
        t.push_str(&format!(" {} {}", m.text, source_text(s)));
    }
    if let Some(p) = &d.prompt {
        t.push(' ');
        t.push_str(&crate::print::quoted(p.text.trim()));
    }
    let mut items: Vec<(String, String)> = Vec::new();
    let mut has_seed = false;
    for p in &d.params {
        if p.name.text == "seed" {
            has_seed = true;
        }
        if is_default(&p.name.text, &p.value) && said(&p.name.text) == 1 && (p.name.text != "cap" || said("every") > 0) {
            continue;
        }
        // `gate=tempo+key` and `gate=key+tempo` are one gate
        let value = match &p.value {
            ParamValue::Word(w) if p.name.text == "gate" => match gate_word(&w.text) {
                Some(g) => ParamValue::Word(Word { text: g.to_string(), span: w.span }),
                None => p.value.clone(),
            },
            v => v.clone(),
        };
        items.push((p.name.text.clone(), crate::print::param(&Param { span: p.span, name: p.name.clone(), value })));
    }
    for (k, v) in &d.strings {
        let text = if k.text == "lyrics" { canonical_lyrics(&v.text) } else { v.text.trim().to_string() };
        items.push((k.text.clone(), format!("{}={}", k.text, crate::print::quoted(&text))));
    }
    if !has_seed {
        items.push(("seed".into(), format!("seed={DEFAULT_SEED}")));
    }
    items.sort_by(|a, b| a.0.cmp(&b.0));
    for (_, s) in items {
        t.push(' ');
        t.push_str(&s);
    }
    if let Some(e) = &d.otherwise {
        t.push_str(&format!(" else {}", e.text));
    }
    t
}

fn whole(v: &ParamValue, lo: f64, hi: f64) -> Option<u32> {
    match v {
        ParamValue::Num(n) if n.value.is_finite() && n.value.fract() == 0.0 && (lo..=hi).contains(&n.value) => Some(n.value as u32),
        _ => None,
    }
}

/// What the program around a generated sample says, for its checks: its tempo and key, the samples declared above it and its
/// sections.
pub struct Context<'a> {
    pub bpm: f64,
    pub key: crate::music::Key,
    pub samples_above: &'a [String],
    pub sections: &'a [String],
}

/// A generated sample checked. Errors go to `diags`; None when there was one.
pub fn clip(d: &AceDecl, span: crate::diag::Span, cx: &Context, diags: &mut Vec<Diagnostic>) -> Option<AceClip> {
    let before = diags.len();
    let mode: &'static str = match &d.mode {
        None => "make",
        Some(m) => MODES.iter().copied().find(|x| *x == m.text).unwrap_or("make"),
    };
    let here = |w: &Word| w.span;
    let mut bad_source = false;
    // a generator call's own `key=` (the key the track is generated in, and so the clip's)
    let mut gen_key: Option<String> = None;
    // the source
    let source = match &d.source {
        None => None,
        Some(AceSource::Sample(w)) => {
            if w.text == d.name.text {
                diags.push(Diagnostic::error(w.span, format!("`{}` cannot be made from itself", w.text)).help("name another sample, declared above this one"));
            } else if !cx.samples_above.iter().any(|s| *s == w.text) {
                let mut e = Diagnostic::error(w.span, format!("`{}` is no sample declared above this one", w.text)).found(format!("`{}`", w.text));
                e = match crate::parse::nearest(&w.text, cx.samples_above.iter().map(String::as_str)) {
                    Some(n) => e.help(format!("did you mean `{n}`? (a source is declared above the sample made from it)")),
                    None => e.help(format!("declare it first: sample {} from \"sha256:...\"   (or `section NAME`, `deck A`)", w.text)),
                };
                diags.push(e);
            }
            Some(Source::Sample(w.text.clone()))
        }
        Some(AceSource::Section(w)) => {
            if !cx.sections.iter().any(|s| *s == w.text) {
                let mut e = Diagnostic::error(w.span, format!("`{}` is no section of this program", w.text)).found(format!("`{}`", w.text));
                if let Some(n) = crate::parse::nearest(&w.text, cx.sections.iter().map(String::as_str)) {
                    e = e.help(format!("did you mean `section {n}`?"));
                }
                diags.push(e);
            }
            Some(Source::Section(w.text.clone()))
        }
        Some(AceSource::Deck(w)) => {
            if !matches!(w.text.as_str(), "A" | "B") {
                diags.push(Diagnostic::error(w.span, format!("`deck {}`: a generated sample is made from deck A or B", w.text)).expected(&["A", "B"]));
            }
            Some(Source::Deck(w.text.clone()))
        }
        Some(AceSource::Program(w)) => {
            if !crate::stored::is_cid(&w.text) {
                diags.push(Diagnostic::error(w.span, format!("`program {}`: a stored program is named by its CID", w.text)).found(format!("`{}`", w.text)).help("program z4EBG9jDzsE2UHZfL8A9ouKLU5vUJsgHC8nVaTE7sWjci7PCukZ   (`z` and 20 to 80 base58 characters)"));
            }
            Some(Source::Program(w.text.clone()))
        }
        Some(AceSource::Gen(w)) => match gen_call(&w.text) {
            // a call that does not read was said where it was collapsed
            None => {
                bad_source = true;
                None
            }
            Some(call) => {
                if call.section.is_some() || call.part.is_some() {
                    diags.push(Diagnostic::error(w.span, "a generated sample is made from the whole generated track: `crop=` picks the beats of it it hears").help(format!("{} crop=0..64", call.program_text())));
                } else if let Some(g) = crate::gen::generator() {
                    // where the generator is installed, its versions and genres are checked here; elsewhere the booth checks them
                    if !g.versions().contains(&call.version) {
                        let have: Vec<String> = g.versions().iter().map(|v| format!("gen@{v}")).collect();
                        diags.push(Diagnostic::error(w.span, format!("this BeatScript has {}, not `gen@{}`", have.join(", "), call.version)));
                    } else if !g.genres(call.version).contains(&call.genre) {
                        let genres = g.genres(call.version);
                        let mut e = Diagnostic::error(w.span, format!("`{}` is not a genre of {}@{}", call.genre, g.name(), call.version)).found(format!("`{}`", call.genre));
                        e = match crate::parse::nearest(&call.genre, genres.iter().map(String::as_str)) {
                            Some(n) => e.help(format!("did you mean `{n}`?")),
                            None => e.help(format!("the genres: {}", genres.join(", "))),
                        };
                        diags.push(e);
                    }
                }
                gen_key = call.key.clone();
                Some(Source::Gen(call.program_text()))
            }
        },
    };
    // the prompt
    let prompt = d.prompt.as_ref().map(|p| p.text.trim().to_string());
    match (&d.prompt, &prompt) {
        (Some(w), Some(p)) if !p.chars().any(char::is_alphanumeric) => diags.push(Diagnostic::error(w.span, "a prompt needs words").help("sample hook from ace \"happy rave, male singalong\"")),
        (Some(w), Some(p)) if p.chars().count() > MAX_PROMPT => diags.push(Diagnostic::error(w.span, format!("a prompt is at most {MAX_PROMPT} characters, this is {}", p.chars().count())).help("say the style in a line: genre, mood, instruments, voice")),
        (Some(w), Some(p)) if p.contains('\n') => diags.push(Diagnostic::error(here(w), "a prompt is one line")),
        _ => {}
    }
    let needs_prompt = matches!(mode, "make" | "remix" | "repaint" | "lego" | "complete");
    if needs_prompt && prompt.is_none() {
        diags.push(Diagnostic::error(d.name.span, format!("`ace{}` needs a prompt: what to make, in quotes", d.mode.as_ref().map_or(String::new(), |m| format!(" {}", m.text)))).help(format!("sample {} from ace{} \"happy rave, male singalong\"", d.name.text, d.mode.as_ref().map_or(String::new(), |m| format!(" {} SOURCE", m.text)))));
    }
    if mode == "extract" {
        if let Some(w) = &d.prompt {
            diags.push(Diagnostic::error(w.span, "`ace extract` takes no prompt: it takes a stem out of its source").help("sample voc from ace extract tune stem=vocals"));
        }
    }
    // the quoted params
    let (mut lyrics, mut pin) = (None, None);
    let mut seen: Vec<String> = Vec::new();
    for (k, v) in &d.strings {
        if seen.contains(&k.text) {
            diags.push(Diagnostic::error(k.span, format!("`{}` is said twice on this sample", k.text)));
            continue;
        }
        seen.push(k.text.clone());
        match k.text.as_str() {
            "lyrics" => {
                let l = canonical_lyrics(&v.text);
                if l.is_empty() {
                    diags.push(Diagnostic::error(v.span, "the lyrics are empty").help("lyrics=\"hands up / all night\"   (`/` breaks a line)"));
                } else if l.chars().count() > MAX_LYRICS {
                    diags.push(Diagnostic::error(v.span, format!("lyrics are at most {MAX_LYRICS} characters, these are {}", l.chars().count())));
                } else {
                    lyrics = Some(l.split(" / ").collect::<Vec<_>>().join("\n"));
                }
            }
            "pin" => {
                let t = v.text.trim();
                let ok = t.strip_prefix("sha256:").is_some_and(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
                if ok {
                    pin = Some(t.to_string());
                } else {
                    diags.push(Diagnostic::error(v.span, "a pin is the kept file's content address: \"sha256:\" and 64 lower-case hex digits").help("the booth writes it when you keep a take"));
                }
            }
            _ => diags.push(param_error(k)),
        }
    }
    // the other params
    let (mut key, mut bars, mut seed, mut takes, mut take, mut strength, mut range, mut stem, mut every, mut cap, mut ask, mut swap) = (None, None, DEFAULT_SEED, 1u32, 0u32, None, None, None, None, None, None, "bar");
    let (mut crop, mut steps, mut shift, mut voice, mut gate) = (None, None, None, None, None);
    for p in &d.params {
        let k = p.name.text.as_str();
        if seen.iter().any(|s| s == k) {
            diags.push(Diagnostic::error(p.name.span, format!("`{k}` is said twice on this sample")));
            continue;
        }
        seen.push(k.to_string());
        let v = &p.value;
        match k {
            "key" => match v {
                ParamValue::Word(w) => match crate::music::Key::parse(&w.text) {
                    Some(kk) => key = Some(kk),
                    None => diags.push(Diagnostic::error(w.span, format!("`{}` is not a key", w.text)).help("key=em, key=f#m, key=c, key=bbm (the program's key when there is none)")),
                },
                _ => diags.push(Diagnostic::error(p.span, "a key is a name").help("key=em")),
            },
            "bars" => match whole(v, 1.0, f64::from(MAX_BARS)) {
                Some(b) => bars = Some(b),
                None => diags.push(Diagnostic::error(p.span, format!("`bars=` is the clip's length, 1 to {MAX_BARS} whole bars")).help("bars=8")),
            },
            "seed" => match v {
                ParamValue::Num(n) if n.value.is_finite() && n.value.fract() == 0.0 && (0.0..=4_294_967_295.0).contains(&n.value) => seed = n.value as u64,
                _ => diags.push(Diagnostic::error(p.span, "a seed is a whole number, 0 to 4294967295").help("seed=11")),
            },
            "takes" => match whole(v, 1.0, f64::from(MAX_TAKES)) {
                Some(t) => takes = t,
                None => diags.push(Diagnostic::error(p.span, format!("`takes=` is 1 to {MAX_TAKES}: how many takes are made to choose from")).help("takes=3")),
            },
            "take" => match whole(v, 0.0, f64::from(MAX_TAKES - 1)) {
                Some(t) => take = t,
                None => diags.push(Diagnostic::error(p.span, "`take=` is the take that plays, from 0").help("take=1")),
            },
            "strength" => match v {
                ParamValue::Num(n) if n.value.is_finite() && (0.0..=1.0).contains(&n.value) => strength = Some(n.value),
                _ => diags.push(Diagnostic::error(p.span, "`strength=` is 0 to 1: how much of the source is kept").help("strength=0.6")),
            },
            "range" => match v {
                ParamValue::Range(a, b) if a.value.is_finite() && b.value.is_finite() && a.value >= 0.0 && a.value.fract() == 0.0 && b.value.fract() == 0.0 && b.value > a.value && b.value <= f64::from(MAX_RANGE_BAR) => range = Some((a.value as u32, b.value as u32)),
                _ => diags.push(Diagnostic::error(p.span, "`range=` is the source's bars made again: whole bars from 0, the end after the start").help("range=4..8")),
            },
            "stem" => match v {
                ParamValue::Word(w) => match STEMS.iter().copied().find(|s| *s == w.text) {
                    Some(s) => stem = Some(s),
                    None => {
                        let mut e = Diagnostic::error(w.span, format!("`{}` is not a stem the model knows", w.text)).found(format!("`{}`", w.text));
                        e = match crate::parse::nearest(&w.text, STEMS) {
                            Some(n) => e.help(format!("did you mean `stem={n}`?")),
                            None => e.help(format!("stem= one of {}", STEMS.join(", "))),
                        };
                        diags.push(e);
                    }
                },
                _ => diags.push(Diagnostic::error(p.span, "a stem is a name").help("stem=vocals")),
            },
            "every" => match whole(v, 1.0, f64::from(MAX_EVERY)) {
                Some(b) => every = Some(b),
                None => diags.push(Diagnostic::error(p.span, format!("`every=` is how often it is made again, 1 to {MAX_EVERY} bars")).help("every=16 cap=4")),
            },
            "cap" => match whole(v, 1.0, f64::from(MAX_CAP)) {
                Some(c) => cap = Some(c),
                None => diags.push(Diagnostic::error(p.span, format!("`cap=` is how many times `every` makes it again, 1 to {MAX_CAP}")).help("cap=4")),
            },
            "ask" => match whole(v, 0.0, 100_000.0) {
                Some(b) => ask = Some(b),
                None => diags.push(Diagnostic::error(p.span, "`ask=` is the bar of playback the request goes out on, a whole bar from 0").help("ask=16")),
            },
            "swap" => match v {
                ParamValue::Word(w) if w.text == "bar" => swap = "bar",
                ParamValue::Word(w) if w.text == "phrase" => swap = "phrase",
                _ => diags.push(Diagnostic::error(p.span, "`swap=` is where a new take may come in: `bar` or `phrase`").expected(&["bar", "phrase"])),
            },
            "crop" => match v {
                ParamValue::Range(a, b) if a.value.is_finite() && b.value.is_finite() && a.value >= 0.0 && a.value.fract() == 0.0 && b.value.fract() == 0.0 && b.value > a.value && b.value <= f64::from(MAX_CROP_BEAT) => crop = Some((a.value as u32, b.value as u32)),
                _ => diags.push(Diagnostic::error(p.span, format!("`crop=` is the beats of the source it is made from: whole beats from 0, the end after the start, at most {MAX_CROP_BEAT}")).help("crop=0..420")),
            },
            "steps" => match whole(v, 1.0, f64::from(MAX_STEPS)) {
                Some(n) => steps = Some(n),
                None => diags.push(Diagnostic::error(p.span, format!("`steps=` is the sampler's steps, 1 to {MAX_STEPS} (turbo makes good takes in 8)")).help("steps=8")),
            },
            "shift" => match v {
                ParamValue::Num(n) if n.value.is_finite() && (0.0..=MAX_SHIFT).contains(&n.value) => shift = Some(n.value),
                _ => diags.push(Diagnostic::error(p.span, format!("`shift=` is the timestep shift, 0 to {MAX_SHIFT}")).help("shift=1.0")),
            },
            "voice" => match v {
                ParamValue::Word(w) => match VOICES.iter().copied().find(|x| *x == w.text) {
                    Some(x) => voice = Some(x),
                    None => diags.push(Diagnostic::error(w.span, format!("`voice={}`: who sings is none (instrumental), male, female or duet", w.text)).expected(&VOICES).found(format!("`{}`", w.text))),
                },
                _ => diags.push(Diagnostic::error(p.span, "`voice=` is none, male, female or duet").expected(&VOICES)),
            },
            "gate" => match v {
                ParamValue::Word(w) => match gate_word(&w.text) {
                    Some(g) => gate = Some(g),
                    None => diags.push(Diagnostic::error(w.span, format!("`gate={}`: a take is gated on its key, its tempo or both", w.text)).expected(&GATES).found(format!("`{}`", w.text)).help("gate=key+tempo")),
                },
                _ => diags.push(Diagnostic::error(p.span, "`gate=` is key, tempo or key+tempo").expected(&GATES)),
            },
            _ => diags.push(param_error(&p.name)),
        }
    }
    // what each mode takes
    let allow = |name: &str, ok: bool, diags: &mut Vec<Diagnostic>| {
        if !ok {
            if let Some(sp) = d.params.iter().find(|p| p.name.text == name).map(|p| p.span).or_else(|| d.strings.iter().find(|(k, _)| k.text == name).map(|(k, _)| k.span)) {
                diags.push(Diagnostic::error(sp, format!("`ace {mode}` takes no `{name}=`")).help(mode_help(mode)));
            }
        }
    };
    allow("bars", mode == "make", diags);
    allow("strength", matches!(mode, "remix" | "retake" | "lego" | "complete"), diags);
    allow("range", mode == "repaint", diags);
    allow("stem", matches!(mode, "lego" | "complete" | "extract"), diags);
    allow("lyrics", mode != "extract", diags);
    allow("crop", mode != "make", diags);
    allow("voice", mode != "extract", diags);
    // a generator call's track is in the call's key (the program's, when it says none): its `key=` says it
    if gen_key.is_some() || matches!(d.source, Some(AceSource::Gen(_))) {
        if let Some(sp) = d.params.iter().find(|p| p.name.text == "key").map(|p| p.span) {
            diags.push(Diagnostic::error(sp, "a generated sample made from a generator call is in the call's key: say `key=` on the call").help("remix gen@8 acid seed=42 key=am \"darker\""));
        }
    }
    if voice == Some("none") && d.strings.iter().any(|(k, _)| k.text == "lyrics") {
        diags.push(Diagnostic::error(d.strings.iter().find(|(k, _)| k.text == "lyrics").map_or(d.name.span, |(k, _)| k.span), "`voice=none` is instrumental: it sings no lyrics").help("drop `lyrics=`, or say who sings: voice=male"));
    }
    if mode == "repaint" && range.is_none() && !d.params.iter().any(|p| p.name.text == "range") {
        diags.push(Diagnostic::error(d.name.span, "`ace repaint` needs `range=`: the bars of the source made again").help(mode_help(mode)));
    }
    if matches!(mode, "lego" | "extract") && stem.is_none() && !d.params.iter().any(|p| p.name.text == "stem") {
        diags.push(Diagnostic::error(d.name.span, format!("`ace {mode}` needs `stem=`: which stem")).help(mode_help(mode)));
    }
    if mode == "rewrite" && lyrics.is_none() && !d.strings.iter().any(|(k, _)| k.text == "lyrics") {
        diags.push(Diagnostic::error(d.name.span, "`ace rewrite` needs `lyrics=`: the new words over the same music").help(mode_help(mode)));
    }
    if take >= takes && d.params.iter().any(|p| p.name.text == "take") {
        diags.push(Diagnostic::error(d.params.iter().find(|p| p.name.text == "take").map_or(d.name.span, |p| p.span), format!("take {take} of {takes}: takes count from 0")).help(format!("take={} takes={}", take, take + 1)));
    }
    if cap.is_some() && every.is_none() {
        diags.push(Diagnostic::error(d.params.iter().find(|p| p.name.text == "cap").map_or(d.name.span, |p| p.span), "`cap=` caps `every=`, and there is none").help("every=16 cap=4"));
    }
    if pin.is_some() && every.is_some() {
        diags.push(Diagnostic::error(d.params.iter().find(|p| p.name.text == "every").map_or(d.name.span, |p| p.span), "a pinned sample is the kept file: it is not made again").help("drop `pin=` to make it again every N bars, or `every=` to keep the take"));
    }
    if let Some(o) = &d.otherwise {
        if o.text == d.name.text {
            diags.push(Diagnostic::error(o.span, "`else` names another sample, not this one").help("else NAME   (or none: silence until it is ready)"));
        }
    }
    let bpm = cx.bpm;
    let bars = if mode == "make" { Some(bars.unwrap_or(DEFAULT_BARS)) } else { None };
    let seconds = bars.map(|b| f64::from(b) * 4.0 * 60.0 / bpm);
    if let Some(s) = seconds {
        if s > MAX_SECONDS {
            diags.push(Diagnostic::error(d.name.span, format!("{} bars at {bpm} BPM is {s:.0} s: a generated clip is at most {MAX_SECONDS:.0} s", bars.unwrap_or(0))).help("bars=8"));
        }
    }
    // a cropped source is as long as its beats at the program's tempo
    let seconds = match (seconds, crop) {
        (None, Some((a, b))) => {
            let s = f64::from(b - a) * 60.0 / bpm;
            if s > MAX_SECONDS {
                diags.push(Diagnostic::error(d.params.iter().find(|p| p.name.text == "crop").map_or(d.name.span, |p| p.span), format!("{} beats at {bpm} BPM is {s:.0} s: a generated clip is at most {MAX_SECONDS:.0} s", b - a)).help(format!("crop=0..{}", (MAX_SECONDS * bpm / 60.0).floor() as u32)));
            }
            Some(s)
        }
        (s, _) => s,
    };
    if diags.len() != before || bad_source {
        return None;
    }
    // the clip's key: `key=`, else a generator call's own, else the program's
    let key = key.or_else(|| gen_key.as_deref().and_then(crate::music::Key::parse));
    let mut c = AceClip {
        name: d.name.text.clone(),
        mode,
        source,
        prompt,
        lyrics,
        key: key_name(key.unwrap_or(cx.key)),
        bpm,
        bars,
        seconds,
        seed,
        takes,
        take,
        strength: strength.or((mode == "remix").then_some(DEFAULT_STRENGTH)),
        range,
        stem,
        every,
        cap: if every.is_some() { cap.unwrap_or(DEFAULT_CAP) } else { 0 },
        ask,
        swap,
        pin,
        crop,
        steps,
        shift,
        voice,
        gate,
        otherwise: d.otherwise.as_ref().map(|w| w.text.clone()),
        request: String::new(),
        span,
    };
    c.request = hex(&djengine::cid::sha256(c.request_doc().canonical_js().as_bytes()));
    Some(c)
}

/// A generated sample's rights: generated audio is private (its prompt, its model, and maybe a third party's source), so a
/// program with one is private, as one with a restricted file is: it must say `use restricted` (or `#! visibility: private`),
/// it is never shared or made public, and its audio never leaves the machine. A remix of a restricted file inherits that.
pub fn rights(clips: &[AceClip], rep: &mut crate::assets::RightsReport, diags: &mut Vec<Diagnostic>) {
    let Some(first) = clips.first() else { return };
    rep.tier = crate::assets::Tier::Private;
    rep.private_required = true;
    rep.outside_only = false;
    if rep.license.is_none() || rep.license < Some(crate::assets::AssetRights::RestrictedPrivate) {
        rep.license = Some(crate::assets::AssetRights::RestrictedPrivate);
    }
    rep.why.retain(|w| w != "it names no assets");
    for c in clips {
        rep.why.push(format!("`{}` is generated audio (ace, {}): private to the machine that made it", c.name, c.mode));
    }
    if !rep.declared_private {
        diags.push(
            Diagnostic::error(first.span, format!("`{}` is generated audio: the program must declare `use restricted` (or `#! visibility: private`) and stays private", first.name))
                .help("add `use restricted` at the top: generated clips stay on this machine and a shared program never carries them"),
        );
    }
}

/// A key as the model is told it: "E minor", "D dorian", "A minor pentatonic".
pub fn key_name(k: crate::music::Key) -> String {
    const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    let mode = match k.mode {
        0 => "major",
        1 => "minor",
        2 => "dorian",
        3 => "mixolydian",
        4 => "phrygian",
        5 => "harmonic minor",
        6 => "major pentatonic",
        7 => "minor pentatonic",
        _ => "blues",
    };
    format!("{} {mode}", NAMES[usize::from(k.tonic % 12)])
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn param_error(k: &Word) -> Diagnostic {
    let all: Vec<&str> = PARAMS.iter().chain(STRING_PARAMS.iter()).copied().collect();
    let mut e = Diagnostic::error(k.span, format!("`{}` is not a param of a generated sample", k.text)).expected(&all).found(format!("`{}`", k.text));
    if let Some(n) = crate::parse::nearest(&k.text, all.iter().copied()) {
        e = e.help(format!("did you mean `{n}=`?"));
    }
    e
}

/// How each mode is written, for a help line.
pub fn mode_help(mode: &str) -> &'static str {
    match mode {
        "remix" => "sample v2 from ace remix hook \"darker, half-time\" strength=0.6",
        "repaint" => "sample fix from ace repaint hook \"a bigger drop\" range=4..8",
        "retake" => "sample alt from ace retake hook seed=2",
        "rewrite" => "sample v2 from ace rewrite hook lyrics=\"new words / same tune\"",
        "lego" => "sample bass2 from ace lego beat \"rolling acid bass\" stem=bass",
        "complete" => "sample full from ace complete voc \"festival trance\" stem=vocals",
        "extract" => "sample voc from ace extract tune stem=vocals",
        _ => "sample hook from ace \"happy rave, male singalong\" lyrics=\"hands up / all night\" bars=8 seed=11",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lyrics_lines_are_trimmed_and_joined() {
        assert_eq!(canonical_lyrics("  hands up /all night/ / "), "hands up / all night");
    }

    #[test]
    fn seeds_count_on_by_take_and_round() {
        let d = crate::parse::parse("sample h from ace \"x\" seed=10 takes=3\n");
        let crate::ast::StmtKind::Ace(d) = &d.program.stmts[0].kind else { panic!("an ace") };
        let mut diags = Vec::new();
        let cx = Context { bpm: 120.0, key: crate::music::Key::C_MAJOR, samples_above: &[], sections: &[] };
        let c = clip(d, d.name.span, &cx, &mut diags).expect("checks");
        assert_eq!((c.seed_of(0, 0), c.seed_of(0, 2), c.seed_of(1, 0), c.seed_of(2, 1)), (10, 12, 13, 17));
        assert_eq!(c.seconds, Some(16.0));
        assert_eq!(c.key, "C major");
        assert_eq!(c.request.len(), 64);
    }
}
