//! djweb: the one `.wasm` the page loads (site/DESIGN.md, "crates/djweb").
//!
//! It is two things in one module, so the language and the sound can never be from different builds:
//!
//! - **the language**: thin `wasm-bindgen` wrappers over `beatscript-api` (`beatscript_check`, `beatscript_fmt`, `beatscript_open`, ... and the
//!   [`BeatscriptRun`] class, the Live runtime behind a command queue). Strings in, JSON strings out. All the logic is
//!   in `beatscript-api`, which the `beatscript` binary shares, so the browser and the server answer the same bytes.
//! - **the engine**: djrust's public browser facade, re-exported (`Dj`, `DjComposer`, `render_offline`, ...), which
//!   runs in an AudioWorklet (`Dj`) and a Worker (`DjComposer`).
//! - **the Wheel** ([`wheel`]): windwheel's tonewheel, the booth's instrument, as `WheelVoice` (in the AudioWorklet,
//!   beside `Dj`) and `WheelWinder` (in the Worker, beside `DjComposer`): engine exports, defined in wheel.rs, which
//!   never had a `btw` name (as the engine's own never did).
//! - **the listener's EQ** ([`listener_eq`]): low, mid and high on what the page plays, in an AudioWorklet of its own.
//!
//! Native builds compile this crate too (the workspace tests do), but only the wasm32 target can *call* the
//! exports: `cargo test -p djweb` checks what does not need a JS host.

use wasm_bindgen::prelude::*;

// The engine: Dj, DjComposer, engine_version, render_offline, compose_project, share_cid, ...
pub use djrust::wasm::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = console, js_name = error)]
    fn console_error(s: &str);
}

/// Panics become a console error naming the place (the engine's own `Dj::new` silences the hook in the
/// worklet's instance; this is the page's instance, where a message helps).
pub(crate) fn init() {
    use std::sync::Once;
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        std::panic::set_hook(Box::new(|info| console_error(&format!("djweb panic: {info}"))));
    });
}

pub mod listener_eq;
pub mod wheel;

// ---- the language ----

/// `check(text)` -> CheckReport JSON (docs: site/DESIGN.md "JSON shapes"), with the language `version` and `renamed_cid`.
#[wasm_bindgen]
pub fn beatscript_check(text: &str) -> String {
    init();
    beatscript_api::check_json(text)
}

/// `speech(text)` -> `{"ok","clips":[{"name","text","voice","voice_id","voice_sha256","seed"}]}`: the spoken samples the page makes
/// (js/speech.js) before it plays a program that has them.
#[wasm_bindgen]
pub fn beatscript_speech(text: &str) -> String {
    init();
    beatscript_api::speech_json(text)
}

/// `audio(text)` -> `{"ok","tempo","files":[{"name","kind","sha256","bpm","key","offset","keylock","license"}]}`: the recordings the
/// program names, which the page finds in this browser (js/local-audio.js) before it plays it.
#[wasm_bindgen]
pub fn beatscript_audio(text: &str) -> String {
    init();
    beatscript_api::audio_json(text)
}

/// `fmt(text)` -> `{"ok","canonical","cid","version","comments","diagnostics","text"}` (and `from_cid`): the program formatted
/// and in BeatScript 2, a BeatScript 1 text upgraded (the editor's fmt button).
#[wasm_bindgen]
pub fn beatscript_fmt(text: &str) -> String {
    init();
    beatscript_api::fmt_json(text)
}

/// `write_eq(text, low, mid, high)` -> `{"ok","cid","from16","to16","insert","limited","left","held","text"}` or `{"ok":false,"error"}`:
/// the listener's EQ written into the program's text as `master: low / mid / high` (the editor's "Write to code"), as one edit.
#[wasm_bindgen]
pub fn beatscript_write_eq(text: &str, low: f64, mid: f64, high: f64) -> String {
    init();
    beatscript_api::write_eq_json(text, low, mid, high)
}

/// `expand(text, lineage)`: the program with its `seed(...)` references written out as plain BeatScript (beatscript-api).
#[wasm_bindgen]
pub fn beatscript_expand(text: &str, lineage: bool) -> String {
    init();
    beatscript_api::expand_json(text, lineage)
}

/// `generate(json)`: the seeded generator, no model. `{"genre","bpm","key","length","seed"}` (all optional) ->
/// `{"ok","text","cid","name","generator","seed",...,"check"}` or `{"ok":false,"error"}`. Same inputs, same text and CID.
#[wasm_bindgen]
pub fn beatscript_generate(request_json: &str) -> String {
    init();
    beatscript_api::generate_json(request_json)
}

/// `station(json)`: radio (docs/beatscript/radio.md). A station request, `{"station": "<program>", "n", "count", "segue", "check",
/// "retune", "locks", "neighbours"}` -> `{"ok","version","station","n","tracks","segues",...}` or `{"ok":false,"error",
/// "diagnostics"}`: the answer the MCP `station` tool and `POST /api/station` give (beatscript_api::station_json).
#[wasm_bindgen]
pub fn beatscript_station(request_json: &str) -> String {
    init();
    beatscript_api::station_json(request_json)
}

/// The genres `gen@version` can write, a JSON array in the generator's order (a new one goes last); `[]` for a version it does
/// not have. The radio's genre picker offers these, so a genre the generator gains is there by itself.
#[wasm_bindgen]
pub fn beatscript_genres(version: u32) -> String {
    init();
    beatscript_api::generate::genres_json(version)
}

/// Tell the module a program by CID and canonical text (what `/api/programs/<cid>` answers, or a link carried): an `import`
/// of that CID then checks, plays and shares as it does where the program is saved. The text is re-hashed; one that is not
/// the program its CID names is refused (`{"ok":false,"error"}`).
#[wasm_bindgen]
pub fn beatscript_know(cid: &str, text: &str) -> String {
    init();
    beatscript_api::known::know_json(cid, text)
}

/// The voices, families, kits and palettes a part may name.
#[wasm_bindgen]
pub fn beatscript_instruments() -> String {
    init();
    beatscript_api::instruments_json()
}

/// A link, fragment (`#<CID>.<packed>`) or bare CID decoded and verified -> OpenReport JSON.
#[wasm_bindgen]
pub fn beatscript_open(url_or_cid_or_fragment: &str) -> String {
    init();
    beatscript_api::open_json(url_or_cid_or_fragment)
}

/// The self-sealing link for a program. `sig`: the author's signature over the CID, carried as given.
/// The link packs the text formatted (`#!` headers and comments kept,
/// unsealed: the CID is the canonical text's). `notes`: carry the comments in beats' link too (`~notes`). `origin`: the site's
/// origin (default `https://beatscript.app`).
#[wasm_bindgen]
pub fn beatscript_share(text: &str, sig: Option<String>, notes: bool, origin: Option<String>) -> String {
    init();
    beatscript_api::share_json(text, sig.as_deref().filter(|s| !s.is_empty()), notes, origin.as_deref().filter(|s| !s.is_empty()).unwrap_or(beatscript_api::DEFAULT_ORIGIN))
}

/// The CID of generation `n` of an `evolve` (`scope` empty: the first one's) -> JSON.
#[wasm_bindgen]
pub fn beatscript_generation(text: &str, scope: Option<String>, n: u32) -> String {
    init();
    beatscript_api::generation_json(text, scope.as_deref().filter(|s| !s.is_empty()), n)
}

/// Highlight spans as JSON `[[start16,end16,"class"],...]`, UTF-16 offsets so `text.slice(a, b)` works.
#[wasm_bindgen]
pub fn beatscript_highlight(text: &str) -> String {
    init();
    beatscript_api::highlight_json_utf16(text)
}

/// `timeline_view(text)`: the program as the Timeline draws it, `beatscript.timeline-view/1` JSON (djlive::view, docs/BEATSCRIPT.md
/// "The timeline view"): sections, lanes, blocks and chips, how far to draw (`extent`) and how long the song is (`song_bars`,
/// `seconds`), from the canonical text, so the same CID is the same bytes. Built as `check` resolves the program's references
/// (beatscript_api::view::view_known): a `gen@` call with the seeded generator, an `import` or a `use` of a stored program from
/// the programs the page knows (`beatscript_know`). The booth embeds the same view (beatscript_api::view::view, the same bytes
/// for every program that names no stored one). A text that does not check throws its first error (`line:col: message`).
#[wasm_bindgen]
pub fn beatscript_timeline_view(text: &str) -> Result<String, JsError> {
    init();
    beatscript_api::view::view_known(text).map(|v| v.to_json()).map_err(|e| JsError::new(&e.to_string()))
}

/// The Timeline of one program, checked once (as `beatscript_timeline_view` checks it), and what the page asks of it while it
/// plays, so the page works none of it out: its view (`json`, the same bytes), the section under the playhead (`section_at`),
/// where the playhead is drawn (`playhead`: a song held to its length, a program that plays on round its drawing), the bar a
/// tap lands on (`snap_bar`), the second that bar starts at (`bar_seconds`, through the program's tempo map) and the program's
/// clock (`clock`, a [`BeatscriptClock`] that outlives it). `new` throws the text's first error (`line:col: message`); `free()`
/// it when the text changes.
#[wasm_bindgen]
pub struct BeatscriptTimeline {
    view: djlive::view::View,
    clock: djlive::view::Clock,
}

#[wasm_bindgen]
impl BeatscriptTimeline {
    #[wasm_bindgen(constructor)]
    pub fn new(text: &str) -> Result<BeatscriptTimeline, JsError> {
        init();
        Self::of(text).map_err(|e| JsError::new(&e))
    }

    /// The view: `beatscript_timeline_view`'s bytes.
    pub fn json(&self) -> String {
        self.view.to_json()
    }

    /// The index in the view's `sections` of the section that holds `bar` (from 0, fractional), -1 for none.
    pub fn section_at(&self, bar: f64) -> i32 {
        self.view.section_index(bar).and_then(|i| i32::try_from(i).ok()).unwrap_or(-1)
    }

    /// Where the playhead is drawn, in bars from 0, for the song at `bar` (from 0, fractional, as the runtime counts the song):
    /// a song held to 0..song_bars, a program that plays on round its drawing (`bar` modulo `extent`); 0 for NaN or before 0.
    pub fn playhead(&self, bar: f64) -> f64 {
        self.view.playhead(bar)
    }

    /// The bar a tap at `bar` (from 0, fractional) seeks to: the start of its bar, within the song (a program that plays on:
    /// its drawing).
    pub fn snap_bar(&self, bar: f64) -> u32 {
        self.view.snap(bar)
    }

    /// Seconds from the song's bar 0 to `bar` (from 0, fractional) through the program's tempo map, as `beatscript_bar_seconds`
    /// gives them (0 for a bar that is not finite, or at or before 0).
    pub fn bar_seconds(&self, bar: f64) -> f64 {
        self.clock.seconds_at(bar)
    }

    /// The program's clock (djlive::view::Clock): a copy of its own, so a player keeps it after this Timeline is freed.
    pub fn clock(&self) -> BeatscriptClock {
        BeatscriptClock { clock: self.clock.clone() }
    }
}

impl BeatscriptTimeline {
    fn of(text: &str) -> Result<BeatscriptTimeline, String> {
        let c = beatscript_api::view::checked_known(text).map_err(|e| e.to_string())?;
        Ok(BeatscriptTimeline { view: djlive::view::of(&c), clock: djlive::view::Clock::of(&c) })
    }
}

/// One program's clock (djlive::view::Clock), from [`BeatscriptTimeline::clock`]: its bars and its seconds both ways through
/// its tempo map, four beats a bar, so a page that plays the program by the second (a render, a stream) tells the runtime where
/// the song is, and reads its position line and its time line, without a tempo of its own. The song's count (`seconds_at`,
/// `bar_at`, `bars_in`, `status_at`: one pass) and the runtime's (`run_seconds`, `run_bar`, `run_beat`, `bpm_at`, `bars_for`: a
/// song that loops goes round its tempo map each pass). Bars are from 0; a time within 0.1 ms before a beat is on it.
#[wasm_bindgen]
pub struct BeatscriptClock {
    clock: djlive::view::Clock,
}

#[wasm_bindgen]
impl BeatscriptClock {
    /// Seconds from the song's first bar to `bar` (0 at or before 0, or not finite).
    pub fn seconds_at(&self, bar: f64) -> f64 {
        self.clock.seconds_at(bar)
    }

    /// The song's bar `seconds` after its first (the inverse of `seconds_at`).
    pub fn bar_at(&self, seconds: f64) -> f64 {
        self.clock.bar_at(seconds)
    }

    /// The most whole bars of the song that fit in `seconds`.
    pub fn bars_in(&self, seconds: f64) -> u32 {
        self.clock.bars_in(seconds)
    }

    /// Seconds from the first bar to the runtime's bar `bar` (a song that loops goes round).
    pub fn run_seconds(&self, bar: f64) -> f64 {
        self.clock.run_seconds(bar)
    }

    /// The runtime's bar `seconds` after the first (the inverse of `run_seconds`).
    pub fn run_bar(&self, seconds: f64) -> f64 {
        self.clock.run_bar(seconds)
    }

    /// The runtime's beat `seconds` after the first: the grid's `beat`.
    pub fn run_beat(&self, seconds: f64) -> f64 {
        self.clock.run_beat(seconds)
    }

    /// The tempo `seconds` after the first bar: the grid's `bpm`.
    pub fn bpm_at(&self, seconds: f64) -> f64 {
        self.clock.bpm_at(seconds)
    }

    /// The whole bars (the runtime's) a play of `seconds` takes: the first bar line at or past it, at least 1.
    pub fn bars_for(&self, seconds: f64) -> u32 {
        self.clock.bars_for(seconds)
    }

    /// The runtime's status words at `seconds` into one pass, the song's bar held to `bars` (0: the song's), as JSON:
    /// `{"song_bar","section","section_bar","section_bars"}`, else `{"song_bar","song_bars"}`.
    pub fn status_at(&self, seconds: f64, bars: u32) -> String {
        self.clock.status_at(seconds, bars).to_json()
    }

    /// The one tempo the song plays at (the view's `tempo`); none (undefined) when its tempo moves or it says no tempo.
    pub fn tempo(&self) -> Option<f64> {
        self.clock.tempo()
    }

    /// The clock's own data (`beatscript.clock/1` JSON, djlive::view::Clock::data): what a Worker that checked the program hands
    /// the page, which rebuilds the clock from it (`BeatscriptClock.from_data`) without checking the program again.
    pub fn data(&self) -> String {
        self.clock.data()
    }

    /// The clock `data` says (`data()`'s, from this module or another instance of it, a Worker's): every answer the same, to the
    /// bit, without the program or a check. Throws for data that is not a clock's.
    pub fn from_data(data: &str) -> Result<BeatscriptClock, JsError> {
        Self::of_data(data).map_err(|e| JsError::new(&e))
    }
}

impl BeatscriptClock {
    fn of_data(data: &str) -> Result<BeatscriptClock, String> {
        djlive::view::Clock::from_data(data).map(|clock| BeatscriptClock { clock })
    }
}

/// The beats in a bar, as the engine counts them (djlive's `BEATS_PER_BAR`): what a page that names the beat a place within a bar
/// falls on counts in (the Timeline's words for a chip that fires within a bar), so it keeps no count of its own.
#[wasm_bindgen]
pub fn beatscript_beats_per_bar() -> f64 {
    djlive::runtime::BEATS_PER_BAR
}

/// The bar ruler's label step at `px_per_bar` css px a bar: 1, 2, 4 ... bars (powers of two, up to 2^31), labels at least 32 px
/// apart however long the song (djlive::view).
#[wasm_bindgen]
pub fn beatscript_ruler_step(px_per_bar: f64) -> u32 {
    djlive::view::ruler_step(px_per_bar)
}

/// The bar a tap at `bar` (from 0, fractional) seeks to: the start of its bar, 0 to `song_bars - 1` (djlive::view).
#[wasm_bindgen]
pub fn beatscript_snap_bar(bar: f64, song_bars: u32) -> u32 {
    djlive::view::snap_bar(bar, song_bars)
}

/// Seconds from the song's bar 0 to `bar` (from 0, fractional) through the program's tempo map (a curve, a section's own tempo;
/// 120 before its first tempo, as the render plays it): where a tap on the Timeline seeks a render of the program to. A bar that
/// is not finite, or at or before 0: 0. Checked as `beatscript_timeline_view` checks (a stored program the page knows, a `gen@`
/// call). A text that does not check throws its first error (`line:col: message`).
#[wasm_bindgen]
pub fn beatscript_bar_seconds(text: &str, bar: f64) -> Result<f64, JsError> {
    init();
    bar_seconds(text, bar).map_err(|e| JsError::new(&e))
}

fn bar_seconds(text: &str, bar: f64) -> Result<f64, String> {
    // a `gen@` call resolves here as it does in beatscript_timeline_view, and a stored program the page knows
    beatscript_api::generate::install();
    let chk = djlive::compile::check_with(text, &beatscript_api::view::known_env());
    match chk.compiled {
        Some(c) if bar.is_finite() => Ok(c.tempo_map().seconds_at_f(bar)),
        Some(_) => Ok(0.0),
        None => Err(match chk.diagnostics.iter().find(|d| d.is_error()) {
            Some(d) => {
                let (line, col, _) = d.position(text);
                format!("{line}:{col}: {}", d.message)
            }
            None => "the program does not check".into(),
        }),
    }
}

/// The compact grammar, generated from docs/BEATSCRIPT.md (markdown).
#[wasm_bindgen]
pub fn beatscript_cheatsheet() -> String {
    init();
    beatscript_api::cheatsheet()
}

/// Versions of what is in this module: `{"djweb","engine"}`.
#[wasm_bindgen]
pub fn beatscript_build_info() -> String {
    format!("{{\"djweb\":\"{}\",\"engine\":\"{}\"}}", env!("CARGO_PKG_VERSION"), djrust::wasm::engine_version())
}

// ---- the runtime ----

/// A program running on a clock the page keeps: the Live runtime with a host that is a command queue.
///
/// The page calls `eval` when the person evaluates, then `service(grid)` about every 25 ms with where the
/// sound's clock is (`engine.grid()`), applies the commands it returns (`engine.apply`), and reads `marks()`
/// to light the text. `stop()` returns the commands that put back what lines held. See
/// `beatscript_api::run` for the shapes.
#[wasm_bindgen]
pub struct BeatscriptRun {
    inner: beatscript_api::run::Run,
}

impl Default for BeatscriptRun {
    fn default() -> Self {
        BeatscriptRun::new()
    }
}

#[wasm_bindgen]
impl BeatscriptRun {
    #[wasm_bindgen(constructor)]
    pub fn new() -> BeatscriptRun {
        init();
        BeatscriptRun { inner: beatscript_api::run::Run::new() }
    }

    /// Evaluate: the app's eval answer as JSON (`ok`, `diagnostics`, `cid`, `nets`, `changes`, `lands`, `lineage`, `kept`...).
    /// A program with errors changes nothing.
    pub fn eval(&mut self, text: &str) -> String {
        self.inner.eval_str(text)
    }

    /// `eval`'s answer without staging the program.
    pub fn check(&self, text: &str) -> String {
        self.inner.check(text).js_stringified()
    }

    /// Turn knobs the program declares: `{"cutoff":900}`. The answer is `eval`'s, with `commands` to apply now (what makes the
    /// turn heard before the bar line); `ok` false and `error` when there is no such knob or nothing plays.
    pub fn turn(&mut self, knobs_json: &str) -> Result<String, JsError> {
        self.inner.turn_str(knobs_json).map_err(|e| JsError::new(&e))
    }

    /// The knobs a program declares, for a face to draw: `[{name, value, lo, hi, exp, position}]`.
    pub fn knobs(text: &str) -> String {
        init();
        beatscript_api::run::Run::knobs(text).js_stringified()
    }

    /// End the program: the commands (JSON array) that put back what its lines held. The decks play on.
    pub fn stop(&mut self) -> String {
        self.inner.stop_str()
    }

    /// One pass. `grid_json` is `{"deck":"A","beat":12.5,"bpm":140,"playing":{"A":true,"B":false}}`
    /// or `null` (no clock). Returns the commands as a JSON array.
    pub fn service(&mut self, grid_json: &str) -> Result<String, JsError> {
        self.inner.service_str(grid_json).map_err(|e| JsError::new(&e))
    }

    /// What the next bar line will ask of the decks' recordings, a bar early (JSON; `null` when nothing).
    pub fn ahead(&self) -> String {
        self.inner.ahead_str()
    }

    /// What to light: active lines, header playhead, fires, controls, generation (`Live::marks().to_json()`),
    /// every span with `start`/`end` (UTF-8) and `start16`/`end16` (UTF-16, into the evaluated text).
    pub fn marks(&self) -> String {
        self.inner.marks_str()
    }

    /// `Live::status()`: section, bar, ended, staged, the last words.
    pub fn status(&self) -> String {
        self.inner.status_str()
    }

    /// The CID of the program that is running, if one is.
    pub fn running_cid(&self) -> Option<String> {
        self.inner.running_cid()
    }
}


// ---- the language service ----

/// The language service for the editor (crates/beatscriptls): the same server `beatscript lsp` runs, with positions in UTF-16 (JS string
/// offsets) and no `initialize` needed. Documents are named by any string (`"main"`).
///
/// - `open(uri, text)` / `change(uri, text)` -> the parser's diagnostics (JSON array), at once: every keystroke.
/// - `check(uri)` -> the check's diagnostics (the compile: a few ms, seconds on a long evolving song), for the page to call
///   once the text has rested (and from a Worker for long programs).
/// - `request(method, params)` -> the LSP result as JSON (`textDocument/completion`, `textDocument/hover`, ...), or
///   `{"error":{code,message}}`.
/// - `handle(message)` -> every message to send back (JSON array): a whole JSON-RPC message in, as over stdio.
#[wasm_bindgen]
pub struct BeatscriptLs {
    inner: beatscriptls::Server,
}

impl Default for BeatscriptLs {
    fn default() -> Self {
        BeatscriptLs::new()
    }
}

#[wasm_bindgen]
impl BeatscriptLs {
    #[wasm_bindgen(constructor)]
    pub fn new() -> BeatscriptLs {
        init();
        let mut inner = beatscriptls::Server::with_encoding(beatscriptls::Encoding::Utf16);
        inner.deferred = true;
        BeatscriptLs { inner }
    }

    /// Open or replace a document: its diagnostics as JSON.
    pub fn open(&mut self, uri: &str, text: &str) -> String {
        beatscriptls::wasm::open(&mut self.inner, uri, text)
    }

    /// The document's whole new text: its diagnostics as JSON.
    pub fn change(&mut self, uri: &str, text: &str) -> String {
        beatscriptls::wasm::open(&mut self.inner, uri, text)
    }

    /// The check of an open document (computed now if it is not done): its diagnostics as JSON.
    pub fn check(&mut self, uri: &str) -> String {
        beatscriptls::wasm::check(&mut self.inner, uri)
    }

    pub fn close(&mut self, uri: &str) {
        self.inner.docs.remove(uri);
    }

    /// One LSP request; `params_json` is its params (with `textDocument.uri` naming an open document).
    pub fn request(&mut self, method: &str, params_json: &str) -> String {
        beatscriptls::wasm::request(&mut self.inner, method, params_json)
    }

    /// One JSON-RPC message in; every message out, as a JSON array.
    pub fn handle(&mut self, message_json: &str) -> String {
        beatscriptls::wasm::handle(&mut self.inner, message_json)
    }
}

#[cfg(test)]
mod tests {
    // The wasm-bindgen exports cannot be called off wasm32 (JsError, console); what they wrap is tested in
    // beatscript-api, and the built module by scripts/test-web-wasm.mjs. This only keeps the pieces that need no JS host honest.
    #[test]
    fn the_runtime_wrapper_is_the_beatscript_api_one() {
        let mut r = beatscript_api::run::Run::new();
        let ev = r.eval_str("deck A: kick x ~ x ~\n");
        assert!(ev.contains("\"ok\":true"), "{ev}");
        // nothing plays, so the program starts at once: its nets, then the deck
        let first = r.service_str("null").unwrap();
        assert!(first.starts_with("[{\"op\":\"load_net\",\"deck\":\"A\"") && first.contains("{\"op\":\"play\",\"deck\":\"A\",\"on\":true}"), "{first}");
        assert_eq!(r.service_str("null").unwrap(), "[]");
    }

    #[test]
    fn the_language_service_wrapper_answers_json() {
        let mut ls = beatscriptls::Server::with_encoding(beatscriptls::Encoding::Utf16);
        ls.deferred = true;
        let d = beatscriptls::wasm::open(&mut ls, "main", "tempo 12x\n");
        assert!(d.starts_with('[') && d.contains("\"severity\":1"), "{d}");
        // an unknown voice: only the check says so
        assert_eq!(beatscriptls::wasm::open(&mut ls, "main", "deck A: bass a1 inst=nopenope\n"), "[]");
        assert!(beatscriptls::wasm::check(&mut ls, "main").contains("nopenope"));
        let bad = beatscriptls::wasm::request(&mut ls, "nope", "{}");
        assert!(bad.contains("\"error\""), "{bad}");
        let out = beatscriptls::wasm::handle(&mut ls, r#"{"jsonrpc":"2.0","id":7,"method":"shutdown"}"#);
        assert_eq!(out, r#"[{"jsonrpc":"2.0","id":7,"result":null}]"#);
    }

    /// What the page asks of a reference (docs/beatscriptls.md "The web editor"): `beatscript/expand` and the copy command, in UTF-16.
    #[test]
    fn the_language_service_answers_a_references_expansion() {
        let mut ls = beatscriptls::Server::with_encoding(beatscriptls::Encoding::Utf16);
        ls.deferred = true;
        let text = "# é\ntempo 128\nkey c\nlet bed = gen@2 techno seed=42 section=drop part=bass\nsection groove 4 bars {\n  deck A: bass bed\n}\narrange groove\n";
        beatscriptls::wasm::open(&mut ls, "main", text);
        let all = beatscriptls::wasm::request(&mut ls, "beatscript/expand", r#"{"textDocument":{"uri":"main"}}"#);
        assert!(all.contains(r#""kind":"gen""#) && all.contains(r#""range":{"start":{"line":3,"character":10}"#) && all.contains("let bed_1 = "), "{all}");
        let copy = beatscriptls::wasm::request(&mut ls, "workspace/executeCommand", r#"{"command":"beatscript.expand.copy","arguments":[{"uri":"main","position":{"line":3,"character":12}}]}"#);
        assert!(copy.contains(r##""text":"# from: gen@2 techno seed=42 section=drop part=bass -> z"##), "{copy}");
    }

    /// The timeline view's exports are djlive::view's, byte for byte (the error path throws a JsError, which needs a JS host), and
    /// the booth's call (beatscript_api::view::view) gives the same bytes: for a program that names nothing, and for a `gen@` one.
    #[test]
    fn the_timeline_view_exports_are_djlive_view() {
        let text = "tempo 120\nsection verse 4 bars {\n  deck A: kick x ~ x ~\n}\narrange verse verse\n";
        let want = djlive::view::view(text).expect("it checks").to_json();
        let got = crate::beatscript_timeline_view(text);
        // the export set its panic hook (a console import): put the default one back, so a failing assertion says what failed
        let _ = std::panic::take_hook();
        match got {
            Ok(j) => assert_eq!(j, want),
            Err(_) => panic!("beatscript_timeline_view refused a program that checks"),
        }
        assert_eq!(crate::beatscript_ruler_step(9.0), djlive::view::ruler_step(9.0));
        assert_eq!(crate::beatscript_snap_bar(7.9, 8), 7);
        // a generated program: the page and the booth draw the same bytes (both install the seeded generator)
        let gen = "#! beatscript 2\ntempo 128\nkey c\nlet bed = gen@2 techno seed=42 section=drop part=bass\nsection groove 4 bars {\n  deck A: bass bed\n}\narrange groove\n";
        let page = crate::beatscript_timeline_view(gen);
        let _ = std::panic::take_hook();
        let booth = beatscript_api::view::view(gen).expect("the booth draws a gen@ program").to_json();
        match page {
            Ok(j) => assert_eq!(j, booth),
            Err(_) => panic!("beatscript_timeline_view refused a gen@ program"),
        }
        assert!(booth.contains("\"lane\":\"A.bass\""), "{booth}");
    }

    /// The Timeline class: one check, the view's bytes, and the section, playhead, snap and seconds the view and the tempo map give.
    #[test]
    fn the_timeline_class_answers_from_one_view() {
        let text = "#! beatscript 2\ntempo 120\nsection verse 4 bars {\n  deck A: kick x ~ x ~\n}\nsection ballad 4 bars {\n  tempo 60\n  deck A: kick x ~ x ~\n}\narrange verse ballad verse\n";
        let t = crate::BeatscriptTimeline::of(text).expect("it checks");
        let v = djlive::view::view(text).unwrap();
        assert_eq!(t.json(), v.to_json());
        assert_eq!((t.section_at(0.0), t.section_at(4.5), t.section_at(11.99), t.section_at(12.0), t.section_at(-1.0), t.section_at(f64::NAN)), (0, 1, 2, -1, -1, -1));
        assert_eq!((t.playhead(5.5), t.playhead(99.0), t.playhead(-2.0), t.playhead(f64::NAN)), (5.5, 12.0, 0.0, 0.0));
        assert_eq!((t.snap_bar(5.7), t.snap_bar(40.0), t.snap_bar(f64::NAN)), (5, 11, 0));
        assert_eq!((t.bar_seconds(4.0), t.bar_seconds(5.0), t.bar_seconds(f64::INFINITY)), (8.0, 12.0, 0.0));
        assert_eq!(t.bar_seconds(9.5), crate::bar_seconds(text, 9.5).unwrap());
        // the tempo moves: no one tempo, and the song's seconds through the map (4 bars x 2 s, then the ballad's 60 holds on
        // into the verse after it: 8 x 4 s)
        assert!(t.json().contains("\"tempo\":null,\"tempo_changes\":true,\"song_bars\":12,\"seconds\":40,\"extent\":12,"), "{}", t.json());
        // a program that plays on: its playhead goes round the drawing, a tap snaps within it
        let on = crate::BeatscriptTimeline::of("tempo 120\ndeck A: kick x ~ x ~\n").unwrap();
        assert!(on.json().contains("\"song_bars\":null,\"seconds\":null,\"extent\":16,\"plays_on\":true,"), "{}", on.json());
        assert_eq!((on.playhead(17.25), on.playhead(16.0), on.snap_bar(40.0)), (1.25, 0.0, 15));
        assert!(matches!(crate::BeatscriptTimeline::of("deck A: kick x ~ x ~\ndeck Q: nonsense ((\n"), Err(e) if e.starts_with("2:")));
    }

    /// The clock the Timeline hands out is djlive::view::Clock's, and outlives the Timeline: the song's bars and seconds both ways,
    /// the runtime's count round a song that loops, the grid's beat and tempo, and the status words.
    #[test]
    fn the_clock_class_is_the_engines_clock() {
        let text = "#! beatscript 2\ntempo 120\nsection verse 4 bars {\n  deck A: kick x ~ x ~\n}\nsection ballad 4 bars {\n  tempo 60\n  deck A: kick x ~ x ~\n}\narrange verse ballad\nloop\n";
        let t = crate::BeatscriptTimeline::of(text).expect("it checks");
        let k = t.clock();
        drop(t);
        let c = djlive::view::Clock::of(&djlive::check(text).compiled.unwrap());
        for x in [0.0, 3.5, 4.0, 9.25, 12.0, 30.0, -1.0, f64::NAN] {
            assert_eq!(k.seconds_at(x).to_bits(), c.seconds_at(x).to_bits(), "seconds_at({x})");
            assert_eq!(k.run_seconds(x).to_bits(), c.run_seconds(x).to_bits(), "run_seconds({x})");
            assert_eq!(k.bar_at(x).to_bits(), c.bar_at(x).to_bits(), "bar_at({x})");
            assert_eq!(k.run_bar(x).to_bits(), c.run_bar(x).to_bits(), "run_bar({x})");
            assert_eq!(k.run_beat(x).to_bits(), c.run_beat(x).to_bits(), "run_beat({x})");
            assert_eq!(k.bpm_at(x).to_bits(), c.bpm_at(x).to_bits(), "bpm_at({x})");
            assert_eq!((k.bars_in(x), k.bars_for(x)), (c.bars_in(x), c.bars_for(x)), "bars({x})");
            assert_eq!(k.status_at(x, 8), c.status_at(x, 8).to_json(), "status_at({x})");
        }
        // one pass is 4 x 2 s + 4 x 4 s: the second pass starts at 24 s, at 120 again
        assert_eq!((k.run_seconds(8.0), k.run_bar(26.0), k.run_beat(26.0), k.bpm_at(26.0)), (24.0, 9.0, 36.0, 120.0));
        assert_eq!(k.status_at(12.0, 0), r#"{"song_bar":6,"section":"ballad","section_bar":2,"section_bars":4}"#);
        // its data rebuilds it (a Worker's clock, handed to the page): the same answers, to the bit
        let back = crate::BeatscriptClock::of_data(&k.data()).expect("a clock's data");
        assert_eq!(back.data(), k.data());
        for x in [0.0, 3.5, 4.0, 9.25, 12.0, 26.0, 30.0, -1.0, f64::NAN] {
            assert_eq!((back.seconds_at(x).to_bits(), back.run_bar(x).to_bits(), back.run_beat(x).to_bits(), back.bpm_at(x).to_bits()), (k.seconds_at(x).to_bits(), k.run_bar(x).to_bits(), k.run_beat(x).to_bits(), k.bpm_at(x).to_bits()), "{x}");
            assert_eq!((back.bars_in(x), back.bars_for(x), back.status_at(x, 0)), (k.bars_in(x), k.bars_for(x), k.status_at(x, 0)), "{x}");
        }
        // the tempo moves: no one tempo; a steady one is the view's
        assert_eq!((k.tempo(), back.tempo()), (None, None));
        let steady = crate::BeatscriptTimeline::of("tempo 126\nsection verse 4 bars {\n  deck A: kick x ~ x ~\n}\narrange verse\n").unwrap().clock();
        assert_eq!(steady.tempo(), Some(126.0));
        assert!(crate::BeatscriptClock::of_data("{}").is_err());
        assert_eq!(crate::beatscript_beats_per_bar(), 4.0);
    }

    /// Where a tap seeks a render to: the tempo map's seconds at the bar (4 beats a bar), a section's own tempo included; nothing
    /// before bar 0, and a text that does not check says its first error.
    #[test]
    fn bar_seconds_is_the_tempo_maps() {
        let text = "tempo 120\nsection verse 4 bars {\n  deck A: kick x ~ x ~\n}\nsection ballad 4 bars {\n  tempo 60\n  deck A: kick x ~ x ~\n}\narrange verse ballad\n";
        let at = |bar: f64| crate::bar_seconds(text, bar).expect("it checks");
        assert_eq!(at(0.0), 0.0);
        assert_eq!(at(1.0), 2.0, "a bar of 4 beats at 120 is 2 s");
        assert_eq!(at(4.0), 8.0);
        assert_eq!(at(5.0), 12.0, "the ballad section's bar at 60 is 4 s");
        assert_eq!(at(-3.0), 0.0);
        assert_eq!(at(f64::NAN), 0.0);
        assert_eq!(at(f64::INFINITY), 0.0);
        let c = djlive::check(text).compiled.expect("it checks");
        assert_eq!(at(6.5), c.tempo_map().seconds_at_f(6.5));
        let err = crate::bar_seconds("deck A: kick x ~ x ~\ndeck Q: nonsense ((\n", 1.0).unwrap_err();
        assert!(err.starts_with("2:"), "{err}");
    }

    #[test]
    fn share_default_origin_is_the_site() {
        assert_eq!(beatscript_api::DEFAULT_ORIGIN, "https://beatscript.app");
        // what beatscript_share does with no origin given; the link opens to the text as written, comment and all
        let j = beatscript_api::share_json("# a comment\ndeck A: kick x ~ x ~\n", None, false, beatscript_api::DEFAULT_ORIGIN);
        assert!(j.contains("\"url\":\"https://beatscript.app/#z") && !j.contains("btw.bitwrap.io"), "{j}");
        let url = j.split("\"url\":\"").nth(1).and_then(|r| r.split('"').next()).unwrap();
        let o = beatscript_api::open_json(url);
        assert!(o.contains("\"text\":\"# a comment\\ndeck A: kick x ~ x ~\\n\""), "{o}");
    }
}
