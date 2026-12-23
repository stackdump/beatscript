//! Audio as notation (docs/beatscript/audio.md): a deck plays a recording the way it plays a net.
//!
//! ```text
//! use restricted
//! let eden = stems "sha256:0e5f…" bpm 133.47 key dm      # an audio value: a stems set (or `audio "sha256:…"`, one file)
//! cue eden.verse at 86.077s                              # a named place in it: seconds, or `at bar 40` of its grid
//! section groove 16 bars {
//!   deck A: eden vocals @verse                           # the deck plays it, these stems, from that cue, on section entry
//!   at bar 8: deck A: eden vocals @hook
//! }
//! ```
//!
//! **Lowering.** Nothing here plays audio: every audio line becomes calls of the control registry that the booth already runs
//! (`deck stems`, `deck file`, `deck tempo`, `deck seek`, `deck stem_select`, `deck play`, `deck pause`), as flat lines at the
//! audio line's own time, so the program stays the one source of truth and its lowering is a pure function of its text. The rules:
//!
//! - **An audio line starts its deck where it is**: at its section's first bar (or its own `at bar N`), it seeks to its cue (the top
//!   of the file with none), selects its stems (all of them with none) and plays. Each play of the section does it again, so a
//!   section that is lengthened, repeated or looped starts the recording at the cue each time it is entered.
//! - **A deck that plays audio is silent where nothing says it plays**: at the start of each section that names no audio for it
//!   (from the section's first bar), and where a line's `for N bars` ends, the deck pauses.
//! - **Loads only where the source changes**: the deck's first source is loaded once when the program starts, and a line whose source
//!   differs from the one before it on that deck (in the song's order, round the loop when the song loops) loads its own.
//!
//! The audio lines themselves stay in the lowered program (the timeline report draws them as audio blocks); the compiler reads
//! only the calls made of them.

use std::collections::BTreeMap;

use crate::ast::*;
use crate::compile::Timing;
use crate::diag::{Diagnostic, Span};
use crate::expand::{FlatLine, Lowered};
use crate::lex::{Tok, Token};
use crate::parse::{Parsed, Parser};

/// The stems of a stems set, in the order a full selection takes them in.
pub const STEMS: [&str; 4] = ["drums", "bass", "other", "vocals"];

/// Is this the start of `let NAME = stems "…"` or `let NAME = audio "…"`? (The scalar-let prepass leaves it alone.)
pub fn is_audio_let(toks: &[Token]) -> bool {
    matches!(
        (toks.get(1).map(|t| &t.tok), toks.get(2).map(|t| &t.tok), toks.get(3).map(|t| &t.tok), toks.get(4).map(|t| &t.tok)),
        (Some(Tok::Word(_)), Some(Tok::Eq), Some(Tok::Word(w)), Some(Tok::Str(_))) if w == "stems" || w == "audio"
    )
}

/// Can a word after `deck A:` start an audio line? Anything no part, action, call, sugar or `do` starts.
pub fn starts_play(w: &str) -> bool {
    !crate::parse::ROLES.contains(&w)
        && !crate::parse::ACTION_WORDS.contains(&w)
        && !crate::algebra::WORDS.contains(&w)
        && crate::parse::sugar_noun(w).is_none()
        && !matches!(w, "do" | "sing" | "solo" | "loop" | "jump" | "tempo" | "drive" | "trim" | "duck" | "mix" | "macro")
        && !w.starts_with("macro@")
        && !w.starts_with('@')
        && w.chars().next().is_some_and(|c| c.is_ascii_lowercase() || c == '_')
}

/// Seconds as the canonical text writes them: at most three decimals, no trailing zeros (`86.077`, `90`).
pub fn secs_text(v: f64) -> String {
    let s = format!("{:.3}", (v * 1000.0).round() / 1000.0);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-0" {
        "0".into()
    } else {
        s.to_string()
    }
}

fn is_cid(s: &str) -> bool {
    s.strip_prefix("sha256:").is_some_and(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()))
}

impl<'a> Parser<'a> {
    /// After `let NAME =`: `stems "sha256:…" [bpm N] [key K] [offset Ts] [license TAG]` or `audio "sha256:…" …`.
    pub(crate) fn audio_value(&mut self, name: Word) -> Result<SampleDecl, Diagnostic> {
        if let Some(why) = crate::parse::reserved(&name.text) {
            return Err(Diagnostic::error(name.span, format!("`{}` cannot name a sound: {why}", name.text)).help(crate::parse::rename_hint(&name.text)));
        }
        let kind = if self.bump().tok == Tok::Word("stems".into()) { SampleKind::Stems } else { SampleKind::Audio };
        let Tok::Str(text) = self.peek().clone() else { unreachable!("is_audio_let") };
        let sp = self.bump().span;
        if !is_cid(&text) {
            let what = if kind == SampleKind::Stems { "stems" } else { "audio" };
            return Err(Diagnostic::error(sp, "an audio value names its file by content address: \"sha256:\" and the 64 hex digits of the SHA-256 of its bytes")
                .found(format!("\"{text}\""))
                .help(format!("let {} = {what} \"sha256:<64 hex>\"   (a path never goes in a program: the booth finds the file by what it is; for a stems set, the CID of its manifest)", name.text)));
        }
        let src = Word { text, span: sp };
        let mut meta = AudioMeta::default();
        let mut license = None;
        loop {
            if self.word_is("bpm") {
                self.bump();
                meta.bpm = Some(self.num("the source's tempo")?);
            } else if self.word_is("key") {
                self.bump();
                meta.key = Some(self.key_word()?);
            } else if self.word_is("offset") {
                self.bump();
                let Some(secs) = self.time_part().filter(|_| matches!(self.peek_n(1), Tok::Unit(u) if u == "s")) else {
                    return Err(self.expected(&["seconds, like `0.12s`"], &format!("`offset` is where the source's bar 0 starts, in seconds, found {}", self.found())).help("offset 0.12s"));
                };
                let n = self.bump();
                let u = self.bump();
                meta.offset = Some(Num::lit(secs, false, n.span.to(u.span)));
            } else if self.word_is("keylock") {
                self.bump();
                meta.keylock = true;
            } else if self.word_is("license") {
                self.bump();
                let w = self.word("a license tag")?;
                if crate::assets::AssetRights::parse(&w.text).is_none() {
                    return Err(Diagnostic::error(w.span, format!("`{}` is not a sample license", w.text)).expected(&crate::assets::AssetRights::IDS).found(format!("`{}`", w.text)));
                }
                license = Some(w);
            } else {
                break;
            }
        }
        Ok(SampleDecl { kind, name, src, license, otherwise: None, meta })
    }

    /// After `deck A:`, at `name`: is this line a play of an audio value? It is when the program declares `name` as one
    /// (`let name = stems|audio "..."`), or when the token after it is one a play goes on with: a stem, a cue point, `when`
    /// or the end of the line. `deck A: kcik x ~ x ~` is neither, so it is parsed (and its error reported) as a part line.
    /// Does the program declare an audio value of this name (`let NAME = stems "…"` or `audio "…"`)?
    pub(crate) fn audio_let_named(&self, name: &str) -> bool {
        self.toks.iter().enumerate().any(|(i, t)| matches!(&t.tok, Tok::Word(l) if l == "let") && is_audio_let(&self.toks[i..]) && matches!(self.toks.get(i + 1).map(|t| &t.tok), Some(Tok::Word(n)) if n == name))
    }

    pub(crate) fn reads_as_play(&self, name: &str) -> bool {
        let follows = match self.peek_n(1) {
            Tok::Newline | Tok::Eof | Tok::RBrace => true,
            Tok::Word(w) => STEMS.contains(&w.as_str()) || w.starts_with('@') || w == "when",
            _ => false,
        };
        follows
            || self.toks.iter().enumerate().any(|(i, t)| {
                matches!(&t.tok, Tok::Word(l) if l == "let")
                    && is_audio_let(&self.toks[i..])
                    && matches!(self.toks.get(i + 1).map(|t| &t.tok), Some(Tok::Word(n)) if n == name)
            })
    }

    /// After `deck A:`: `NAME [STEM{+STEM}] [@CUE]`, the stems and the cue in either order.
    pub(crate) fn audio_play(&mut self) -> Result<AudioPlay, Diagnostic> {
        let name = self.word("an audio value's name")?;
        let mut stems: Vec<Word> = Vec::new();
        let mut cue: Option<Word> = None;
        loop {
            match self.peek().clone() {
                Tok::Word(w) if w.starts_with('@') && cue.is_none() => {
                    let sp = self.bump().span;
                    cue = Some(Word { text: w[1..].to_string(), span: sp });
                }
                Tok::Word(w) if STEMS.contains(&w.as_str()) && stems.is_empty() => {
                    stems.push(self.word("a stem")?);
                    while self.peek() == &Tok::Plus {
                        self.bump();
                        let s = self.word("a stem: drums, bass, other or vocals")?;
                        if !STEMS.contains(&s.text.as_str()) {
                            return Err(Diagnostic::error(s.span, format!("`{}` is no stem", s.text)).expected(&STEMS).found(format!("`{}`", s.text)));
                        }
                        stems.push(s);
                    }
                }
                Tok::Word(w) if !STEMS.contains(&w.as_str()) && !w.starts_with('@') && w != "when" => {
                    let sp = self.span();
                    return Err(Diagnostic::error(sp, format!("`{w}` is no stem of an audio value"))
                        .expected(&STEMS)
                        .found(format!("`{w}`"))
                        .help(format!("deck A: {} vocals @verse   (stems joined with `+`: drums+bass; a cue point after `@`)", name.text)));
                }
                _ => break,
            }
        }
        let span = name.span.to(self.prev_span());
        Ok(AudioPlay { name, stems, cue, span })
    }
}

/// The canonical text of an audio value's statement.
pub fn print_decl(d: &SampleDecl) -> String {
    let mut s = format!("let {} = {} \"{}\"", d.name.text, if d.kind == SampleKind::Stems { "stems" } else { "audio" }, d.src.text);
    if let Some(b) = &d.meta.bpm {
        s.push_str(&format!(" bpm {}", crate::print::numn(b)));
    }
    if let Some(k) = &d.meta.key {
        s.push_str(&format!(" key {}", k.text));
    }
    if let Some(o) = &d.meta.offset {
        s.push_str(&format!(" offset {}s", secs_text(o.value)));
    }
    if d.meta.keylock {
        s.push_str(" keylock");
    }
    let tag = d.license.as_ref().and_then(|w| crate::assets::AssetRights::parse(&w.text)).unwrap_or(crate::assets::AssetRights::RestrictedPrivate);
    if tag != crate::assets::AssetRights::RestrictedPrivate {
        s.push_str(&format!(" license {}", tag.id()));
    }
    s
}

/// The canonical text of an audio line's body: `eden vocals @verse`.
pub fn print_play(a: &AudioPlay) -> String {
    let mut s = a.name.text.clone();
    if !a.stems.is_empty() {
        s.push(' ');
        s.push_str(&a.stems.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join("+"));
    }
    if let Some(c) = &a.cue {
        s.push_str(&format!(" @{}", c.text));
    }
    s
}

/// One audio value of a program, as a host that has to find its file needs it.
#[derive(Clone, Debug, PartialEq)]
pub struct AudioValue {
    pub name: String,
    pub kind: SampleKind,
    /// The SHA-256 of its bytes (a stems set: of its manifest), 64 lower-case hex digits.
    pub sha256: String,
    pub bpm: Option<f64>,
    pub key: Option<String>,
    /// Where its bar 0 starts, seconds into the file.
    pub offset: f64,
    pub keylock: bool,
    pub license: crate::assets::AssetRights,
}

/// The audio values a program names, its own first and then its imports', in the order written. (The calls they lower to name a file
/// by its hash alone; its tempo, which its speed on the deck is worked out from, is only here.)
pub fn values(src: &str, env: &crate::env::Env) -> Vec<AudioValue> {
    let parsed = crate::parse::parse_with(src, env);
    let own = parsed.program.stmts.iter().filter_map(|st| match &st.kind {
        StmtKind::Sample(d) => Some(d),
        _ => None,
    });
    let mut out: Vec<AudioValue> = Vec::new();
    for d in own.chain(parsed.imports.iter().flat_map(|i| i.samples.iter())).filter(|d| d.kind.on_deck()) {
        if out.iter().any(|v| v.name == d.name.text) {
            continue;
        }
        out.push(AudioValue {
            name: d.name.text.clone(),
            kind: d.kind,
            sha256: d.src.text.strip_prefix("sha256:").unwrap_or(&d.src.text).to_string(),
            bpm: d.meta.bpm.as_ref().map(|b| b.value),
            key: d.meta.key.as_ref().map(|k| k.text.clone()),
            offset: d.meta.offset.as_ref().map_or(0.0, |o| o.value),
            keylock: d.meta.keylock,
            license: d.license.as_ref().and_then(|w| crate::assets::AssetRights::parse(&w.text)).unwrap_or(crate::assets::AssetRights::RestrictedPrivate),
        });
    }
    out
}

/// What the lowering knows of a source.
struct Source {
    kind: SampleKind,
    cid: String,
    bpm: Option<f64>,
    offset: f64,
    keylock: bool,
    /// Its `key`, as written.
    key: Option<String>,
}

/// One audio line, placed on the song.
struct Placed {
    /// None: outside every section.
    seg: Option<usize>,
    index: usize,
    deck: &'static str,
    start: u32,
    end: Option<u32>,
}

fn word(text: &str, span: Span) -> Word {
    Word { text: text.to_string(), span }
}

fn call(verb: &str, span: Span, params: Vec<(&str, DoValue)>) -> Body {
    call_on("deck", verb, span, params)
}

fn call_on(noun: &str, verb: &str, span: Span, params: Vec<(&str, DoValue)>) -> Body {
    Body::Do(DoCall {
        sugar: false,
        noun: word(noun, span),
        verb: Some(word(verb, span)),
        positional: Vec::new(),
        params: params.into_iter().map(|(k, v)| DoParam { span, name: word(k, span), value: v }).collect(),
        over: None,
        shape: None,
    })
}

fn w(text: &str, span: Span) -> DoValue {
    DoValue::Word(word(text, span))
}

fn n(v: f64, span: Span) -> DoValue {
    let v = (v * 1000.0).round() / 1000.0;
    DoValue::Num(Num::lit(v, v.fract() == 0.0, span))
}

fn flat(model: &FlatLine, deck: &'static str, timing: Timing, body: Body, tag: &str) -> FlatLine {
    let line = Line { when: None, hold: None, target: Some((Target::Deck(if deck == "A" { Deck::A } else { Deck::B }), model.span)), control: None, body, guard: None };
    FlatLine { span: model.span, line, timing, hold: None, path: format!("{}[{tag}] ", model.path), via: model.via.clone(), phase: None, untimed: false, from_audio: true }
}

/// Lower every audio line of `lw` to registry calls (see the module's doc). Errors go to `diags`.
pub fn lower(lw: &mut Lowered, parsed: &Parsed, src: &str, diags: &mut Vec<Diagnostic>) {
    let mut sources: BTreeMap<String, Source> = BTreeMap::new();
    let mut others: BTreeMap<String, SampleKind> = BTreeMap::new();
    let mut cues: BTreeMap<(String, String), (CueAt, Span)> = BTreeMap::new();
    let mut tempo: Option<f64> = None;
    let mut song_key: Option<String> = None;
    let mut any_audio = false;
    for st in &parsed.program.stmts {
        match &st.kind {
            StmtKind::Sample(d) if d.kind.on_deck() => {
                any_audio = true;
                sources.insert(d.name.text.clone(), Source { kind: d.kind, cid: d.src.text.clone(), bpm: d.meta.bpm.as_ref().map(|b| b.value), offset: d.meta.offset.as_ref().map_or(0.0, |o| o.value), keylock: d.meta.keylock, key: d.meta.key.as_ref().map(|k| k.text.clone()) });
            }
            StmtKind::Sample(d) => {
                others.insert(d.name.text.clone(), d.kind);
            }
            StmtKind::Cue(c) => {
                cues.entry((c.source.text.clone(), c.name.text.clone())).or_insert((c.at.clone(), c.name.span));
            }
            StmtKind::Setting(Setting::Tempo(t)) => tempo = Some(t.value),
            StmtKind::Setting(Setting::Key(k)) => song_key = Some(k.text.clone()),
            _ => {}
        }
    }
    for imp in &parsed.imports {
        for d in imp.samples.iter().filter(|d| d.kind.on_deck()) {
            sources.entry(d.name.text.clone()).or_insert(Source { kind: d.kind, cid: d.src.text.clone(), bpm: d.meta.bpm.as_ref().map(|b| b.value), offset: d.meta.offset.as_ref().map_or(0.0, |o| o.value), keylock: d.meta.keylock, key: d.meta.key.as_ref().map(|k| k.text.clone()) });
        }
    }
    for st in &parsed.program.stmts {
        if let StmtKind::Sample(d) = &st.kind {
            if let Some(b) = d.meta.bpm.as_ref().filter(|b| !(20.0..=400.0).contains(&b.value)) {
                diags.push(Diagnostic::error(b.span, "a source's tempo is 20 to 400 BPM").found(b.span.text(src).to_string()));
            }
        }
    }
    // a cue point in bars of an audio value needs its tempo
    for st in &parsed.program.stmts {
        if let StmtKind::Cue(c) = &st.kind {
            if let (Some(s), CueAt::Pos(_)) = (sources.get(&c.source.text), &c.at) {
                if s.bpm.is_none() {
                    diags.push(Diagnostic::error(c.name.span, format!("`{}.{}` is in bars, and `{}` says no tempo: where a bar of it falls needs its `bpm`", c.source.text, c.name.text, c.source.text)).help(format!("let {} = ... bpm 128   or say the cue in seconds: cue {}.{} at 86.077s", c.source.text, c.source.text, c.name.text)));
                }
            }
        }
    }
    let has_lines = lw.globals.iter().chain(lw.segments.iter().flat_map(|s| s.lines.iter())).any(|fl| matches!(fl.line.body, Body::Audio(_)));
    if !has_lines {
        let _ = any_audio;
        return;
    }
    // ---- place the audio lines on the song
    let mut placed: Vec<Placed> = Vec::new();
    let mut place = |seg: Option<usize>, index: usize, fl: &FlatLine, seg_start: u32, seg_end: Option<u32>, diags: &mut Vec<Diagnostic>| {
        let Body::Audio(a) = &fl.line.body else { return };
        let deck = match &fl.line.target {
            Some((Target::Deck(d), _)) => d.name(),
            _ => return,
        };
        if fl.phase.is_some() {
            return;
        }
        let start = match fl.timing {
            Timing::Now => seg_start,
            Timing::At(b) => b,
            Timing::AtPos(r) => match r.as_u32() {
                Some(b) => b,
                None => {
                    diags.push(Diagnostic::error(a.span, "an audio line starts on a bar line").help("at bar 8: deck A: eden vocals @hook"));
                    return;
                }
            },
            _ => {
                let at = fl.line.when.as_ref().map_or(a.span, |(_, s)| *s);
                diags.push(Diagnostic::error(at, "an audio line plays from where it starts until something else is said: it takes `at bar N` (and `for M bars`), or no time word")
                    .help("deck A: eden vocals @verse   (in a section: from its first bar)   at bar 8 for 8 bars: deck A: eden vocals @hook"));
                return;
            }
        };
        let end = match fl.hold {
            Some(h) => match h.whole_bars() {
                Some(b) => Some(start + b),
                None => {
                    let sp = fl.line.hold.as_ref().map_or(a.span, |(_, s)| *s);
                    diags.push(Diagnostic::error(sp, "an audio line plays whole bars").help("for 8 bars"));
                    return;
                }
            },
            None => seg_end,
        };
        placed.push(Placed { seg, index, deck, start, end });
    };
    for (i, fl) in lw.globals.iter().enumerate() {
        place(None, i, fl, 0, None, diags);
    }
    for (si, seg) in lw.segments.iter().enumerate() {
        for (i, fl) in seg.lines.iter().enumerate() {
            place(Some(si), i, fl, seg.start, Some(seg.start + seg.bars), diags);
        }
    }
    let line_of = |lw: &Lowered, p: &Placed| -> FlatLine {
        match p.seg {
            None => lw.globals[p.index].clone(),
            Some(s) => lw.segments[p.seg.unwrap_or(s)].lines[p.index].clone(),
        }
    };
    // ---- check each line's name, stems and cue
    let mut ok: Vec<bool> = Vec::new();
    for p in &placed {
        let fl = line_of(lw, p);
        let Body::Audio(a) = &fl.line.body else { unreachable!() };
        let good = match sources.get(&a.name.text) {
            None => {
                let mut d = match others.get(&a.name.text) {
                    Some(SampleKind::Loop) => Diagnostic::error(a.name.span, format!("`{}` is an Apple Loop: the loop row plays it", a.name.text)).help(format!("row: clip {}", a.name.text)),
                    Some(_) => Diagnostic::error(a.name.span, format!("`{}` is a sample: an instrument plays it (`inst={}`), or the loop row (`row: clip {}`)", a.name.text, a.name.text, a.name.text)).help(format!("for a deck, name the file as an audio value: let {} = audio \"sha256:...\"", a.name.text)),
                    None => Diagnostic::error(a.name.span, format!("`{}` is no audio value of this program", a.name.text)),
                };
                if !others.contains_key(&a.name.text) {
                    d = match crate::parse::nearest(&a.name.text, sources.keys().map(String::as_str)) {
                        Some(near) => d.help(format!("did you mean `{near}`?")),
                        None => d.help(format!("let {} = stems \"sha256:...\" bpm 128   (a deck plays a part, `deck A: kick x ~ x ~`, or an audio value)", a.name.text)),
                    };
                }
                diags.push(d);
                false
            }
            Some(s) => {
                let mut good = true;
                for (i, st) in a.stems.iter().enumerate() {
                    if a.stems[..i].iter().any(|x| x.text == st.text) {
                        diags.push(Diagnostic::error(st.span, format!("`{}` is said twice", st.text)).help("each stem once: drums+bass"));
                        good = false;
                    }
                }
                if s.kind == SampleKind::Audio && !a.stems.is_empty() {
                    diags.push(Diagnostic::error(a.stems[0].span.to(a.stems[a.stems.len() - 1].span), format!("`{}` is one file: it has no stems to pick", a.name.text)).help(format!("let {} = stems \"sha256:...\"   (a stems set's manifest), or drop the stems", a.name.text)));
                    good = false;
                }
                if let Some(c) = &a.cue {
                    if !cues.contains_key(&(a.name.text.clone(), c.text.clone())) {
                        let have: Vec<&str> = cues.keys().filter(|(s, _)| *s == a.name.text).map(|(_, n)| n.as_str()).collect();
                        let mut d = Diagnostic::error(c.span, format!("`{}.{}` is no cue point of this program", a.name.text, c.text));
                        d = match crate::parse::nearest(&c.text, have.iter().copied()) {
                            Some(near) => d.help(format!("did you mean `@{near}`?")),
                            None => d.help(format!("cue {}.{} at 86.077s   (or `at bar 40` of its grid)", a.name.text, c.text)),
                        };
                        diags.push(d);
                        good = false;
                    }
                }
                good
            }
        };
        ok.push(good);
    }
    // ---- one deck plays audio or parts
    let audio_decks: Vec<&'static str> = {
        let mut v: Vec<&'static str> = placed.iter().map(|p| p.deck).collect();
        v.sort();
        v.dedup();
        v
    };
    for fl in lw.globals.iter().chain(lw.segments.iter().flat_map(|s| s.lines.iter())) {
        if let (Body::Parts(_), Some((Target::Deck(d), sp))) = (&fl.line.body, &fl.line.target) {
            if audio_decks.contains(&d.name()) && fl.phase.is_none() {
                let d = Diagnostic::error(*sp, format!("deck {} plays an audio value in this program, so it plays no parts: a deck holds a recording or a net", d.name()))
                    .help("play the parts on the other deck");
                if !diags.iter().any(|x| x.span == d.span && x.message == d.message) {
                    diags.push(d);
                }
            }
        }
    }
    if ok.iter().any(|g| !g) {
        return;
    }
    // ---- the key a recording is heard in against the key in force where it plays (docs/beatscript/flip.md, "Key-follow")
    let mut said: Vec<(String, String)> = Vec::new();
    for p in &placed {
        let fl = line_of(lw, p);
        let Body::Audio(a) = &fl.line.body else { continue };
        let s = &sources[&a.name.text];
        let here = p.seg.and_then(|si| lw.segments[si].key.as_ref().map(|k| k.text.clone())).or_else(|| song_key.clone());
        let (Some(src), Some(here)) = (s.key.as_deref(), here) else { continue };
        // a recording played at another tempo without keylock is heard transposed, like a turntable
        let shift = match (s.bpm, tempo) {
            (Some(b), Some(t)) if !s.keylock && (b - t).abs() > 1e-9 => (12.0 * (t / b).log2()).round() as i32,
            _ => 0,
        };
        if let Some(msg) = key_rub(&a.name.text, src, shift, &here) {
            if !said.contains(&(a.name.text.clone(), here.clone())) {
                said.push((a.name.text.clone(), here.clone()));
                diags.push(msg.with_span(a.name.span));
            }
        }
    }
    // ---- the calls
    let secs_of = |name: &str, cue: Option<&Word>| -> f64 {
        let s = &sources[name];
        match cue.and_then(|c| cues.get(&(name.to_string(), c.text.clone()))) {
            None => s.offset,
            Some((CueAt::Secs(n), _)) => n.value,
            Some((CueAt::Pos(p), _)) => s.offset + p.to_f64() * crate::dur::BEATS_PER_BAR as f64 * 60.0 / s.bpm.unwrap_or(120.0),
        }
    };
    let load = |model: &FlatLine, deck: &'static str, timing: Timing, name: &str, tag: &str| -> Vec<FlatLine> {
        let s = &sources[name];
        let sp = model.span;
        let mut out = Vec::new();
        let body = if s.kind == SampleKind::Stems {
            let mut ps = vec![("deck", w(deck, sp)), ("asset", DoValue::Str(s.cid.clone(), sp))];
            if let Some(b) = s.bpm {
                ps.push(("bpm", n(b, sp)));
            }
            call("stems", sp, ps)
        } else {
            call("file", sp, vec![("deck", w(deck, sp)), ("asset", DoValue::Str(s.cid.clone(), sp))])
        };
        out.push(flat(model, deck, timing, body, tag));
        // the deck plays at the program's tempo: its grid is the source's, said by its bpm
        if let (Some(b), Some(t)) = (s.bpm, tempo) {
            if (b - t).abs() > 1e-9 {
                if s.keylock {
                    // stretched, its pitch kept: the key lock, then the key-locked tempo
                    out.push(flat(model, deck, timing, call_on("key", "lock", sp, vec![("deck", w(deck, sp)), ("on", w("true", sp))]), tag));
                    out.push(flat(model, deck, timing, call_on("key", "tempo", sp, vec![("deck", w(deck, sp)), ("bpm", n(t, sp))]), tag));
                } else {
                    out.push(flat(model, deck, timing, call("tempo", sp, vec![("deck", w(deck, sp)), ("bpm", n(t, sp))]), tag));
                }
            }
        }
        out
    };
    // the song's order of the audio lines, deck by deck: globals first, then the segments in time
    let mut adds: Vec<(Option<usize>, FlatLine)> = Vec::new();
    for deck in &audio_decks {
        let mine: Vec<&Placed> = placed.iter().filter(|p| p.deck == *deck).collect();
        let names: Vec<String> = mine
            .iter()
            .map(|p| match &line_of(lw, p).line.body {
                Body::Audio(a) => a.name.text.clone(),
                _ => unreachable!(),
            })
            .collect();
        // the first source, once, when the program starts
        let first = line_of(lw, mine[0]);
        for fl in load(&first, deck, Timing::Now, &names[0], &format!("audio {deck} load")) {
            adds.push((None, fl));
        }
        for (k, p) in mine.iter().enumerate() {
            let fl = line_of(lw, p);
            let Body::Audio(a) = &fl.line.body else { unreachable!() };
            let timing = if p.seg.is_none() && p.start == 0 { fl.timing } else { Timing::At(p.start) };
            let tag = format!("audio {deck}");
            let sp = fl.span;
            let prev = if k > 0 {
                Some(&names[k - 1])
            } else if lw.looped {
                names.last()
            } else {
                None
            };
            if prev.is_some_and(|pn| *pn != names[k]) {
                // the booth decodes a recording off its window's thread, for longer than a bar: what this line asks of the deck can
                // land on the recording still loaded
                let was = prev.cloned().unwrap_or_default();
                diags.push(
                    Diagnostic::warning(a.name.span, format!("deck {deck} changes from `{was}` to `{}` here: the booth decodes a recording off its window's thread, which can take more than a bar, so the seek, stems and play may land on `{was}`", names[k]))
                        .help("give each recording a deck of its own, so both are loaded when the program starts"),
                );
                for l in load(&fl, deck, timing, &names[k], &tag) {
                    adds.push((p.seg, l));
                }
            }
            adds.push((p.seg, flat(&fl, deck, timing, call("seek", sp, vec![("deck", w(deck, sp)), ("seconds", n(secs_of(&names[k], a.cue.as_ref()), sp))]), &tag)));
            if sources[&names[k]].kind == SampleKind::Stems {
                let picked: Vec<&str> = if a.stems.is_empty() { STEMS.to_vec() } else { a.stems.iter().map(|w| w.text.as_str()).collect() };
                for (i, stem) in picked.iter().enumerate() {
                    let mut ps = vec![("deck", w(deck, sp)), ("stem", w(stem, sp))];
                    if i > 0 {
                        ps.push(("add", w("true", sp)));
                    }
                    ps.push(("quant", w("now", sp)));
                    adds.push((p.seg, flat(&fl, deck, timing, call("stem_select", sp, ps), &tag)));
                }
            }
            adds.push((p.seg, flat(&fl, deck, timing, call("play", sp, vec![("deck", w(deck, sp))]), &tag)));
            // `for N bars`: the deck pauses where it ends (unless another line of the deck starts there)
            if fl.hold.is_some() {
                if let Some(e) = p.end {
                    if !mine.iter().any(|q| q.start == e) {
                        adds.push((p.seg, flat(&fl, deck, Timing::At(e), call("pause", sp, vec![("deck", w(deck, sp))]), &format!("audio {deck} rest"))));
                    }
                }
            }
        }
        // a section that names no audio for the deck from its first bar: the deck rests from there
        if !mine.iter().any(|p| p.seg.is_none()) {
            for (si, seg) in lw.segments.iter().enumerate() {
                if seg.chain {
                    continue;
                }
                if mine.iter().any(|p| p.seg.is_some() && p.start == seg.start) {
                    continue;
                }
                let model = FlatLine { span: seg.header.unwrap_or(first.span), path: format!("[{}] ", seg.name), via: Vec::new(), ..first.clone() };
                adds.push((Some(si), flat(&model, deck, Timing::At(seg.start), call("pause", model.span, vec![("deck", w(deck, model.span))]), &format!("audio {deck} rest"))));
            }
        }
    }
    for (seg, fl) in adds {
        match seg {
            None => lw.globals.push(fl),
            Some(s) => lw.segments[s].lines.push(fl),
        }
    }
}

/// A warning (its span still to be set) when a recording in `src` (moved `shift` semitones by a change of speed) plays where
/// the key is `here` and the two do not share their notes: anything but the same key or its relative major / minor. A
/// fifth apart ("adjacent" on the Camelot wheel) mixes for two records, but a vocal held over a bass line and a pad in the
/// neighbouring key rubs on the one note they do not share (an A minor rap over a D minor acid line: B against Bb).
fn key_rub(name: &str, src: &str, shift: i32, here: &str) -> Option<KeyRub> {
    use djengine::key::{compat, Compat, Key, NAMES};
    let parse = |t: &str| Key::parse(&t.replace(':', " "));
    let (rec, k) = (parse(src)?.transposed(shift), parse(here)?);
    let c = compat(rec, k);
    if matches!(c, Compat::Same | Compat::Relative) {
        return None;
    }
    let pcs = |k: Key| -> [u8; 7] {
        let steps: [u8; 7] = if k.minor { [0, 2, 3, 5, 7, 8, 10] } else { [0, 2, 4, 5, 7, 9, 11] };
        steps.map(|x| (k.root + x) % 12)
    };
    let (a, b) = (pcs(rec), pcs(k));
    let only = |x: &[u8; 7], y: &[u8; 7]| x.iter().filter(|p| !y.contains(p)).map(|p| NAMES[*p as usize]).collect::<Vec<_>>().join(" ");
    let word = |k: Key| format!("{}{}", NAMES[k.root as usize].to_ascii_lowercase(), if k.minor { "m" } else { "" });
    let heard = if shift != 0 { format!(" heard {shift:+} semitones at this tempo, in {} ({})", rec.name(), rec.camelot()) } else { format!(" in {} ({})", rec.name(), rec.camelot()) };
    Some(KeyRub {
        message: format!(
            "`{name}` is{heard} and the key here is {} ({}): {} on the wheel, so its {} rub against the key's {}",
            k.name(),
            k.camelot(),
            c.name(),
            only(&a, &b),
            only(&b, &a)
        ),
        help: format!("key {} (or {}) where it plays, so the bass and the pads follow it", word(rec), word(rec.relative())),
    })
}

struct KeyRub {
    message: String,
    help: String,
}

impl KeyRub {
    fn with_span(self, span: Span) -> Diagnostic {
        Diagnostic::warning(span, self.message).help(self.help)
    }
}
