# `say`: spoken samples

**Local only (2026-12-23).** beatscript.app makes no sound for a spoken sample: its page loads no speech model, its server serves none,
and no MCP tool makes or plays one. A program with one still checks (with a warning), keeps its CID, and plays the rest. The clips are
made on your own machine: the offline render built with the `speech` feature, or a site you run yourself with `-local-speech`
("On a site of your own"). For a vocal that plays everywhere, use the formant voice: `deck B: sing "hands up" on melody`
([ext-sing.md](ext-sing.md)).

*Module `crates/djlive/src/say.rs` (the language: voices, defaults, checks), `crates/djlive/src/compile.rs` (`speech_effect`);
the host's half in `crates/beatscript-speech` (the model, the cache) and `crates/beatscript-cli/src/speech.rs` (the offline
render), the page's half in `site/web/js/speech.js`, `speech-worker.js` and `speech-voices.js`. Example:
`examples/beatscript/say-phonon-140.beatscript`. Tests: `crates/djlive/tests/ext_say.rs`, the unit tests in `say.rs`,
`beatscript-speech` and `beatscript-cli` (`speech`), `site/test/speech-unit.mjs`.*

```text
sample hands from say "hands up" voice=easton
sample drop from say "here comes the drop" voice=azgorath seed=7

section chop 2 bars {
  row: clip hands x ~ x x ~ ~ x ~ x ~ x x ~ x ~ ~ crop=0..1
}
section vocode 2 bars {
  do vocoder set carrier=B insert=true mix=1 on=true
  row: clip drop route=vocoder
}
```

A spoken sample is a short clip made from its text by a speech model, **ahead of playback**: a shout, a call, a line. The
program names it the way it names a file (`sample NAME from "sha256:..."`), and places it with the same `row: clip` line, so
it takes the same crop, gain, fade and vocoder route; a spoken clip may also be placed on a step pattern, each hit starting
it again. That is the whole feature: the words are spoken, not sung (for sung words see `sing`, docs/beatscript/ext-sing.md),
and the model chooses the delivery.

## Grammar

```ebnf
sample  = "sample" NAME "from" "say" STRING { say_param } ;   (* at the top of the program, beside the other samples *)
say_param = "seed=" INT                                       (* 0 to 4294967295, default 1: another seed is another take *)
          | "voice=" NAME ;                                    (* one of the voices below, default easton *)
row     = [ timing ":" ] "row" ":" "clip" NAME [ pattern ] { cparam } ;   (* the pattern only for a spoken sample *)
```

- The canonical form writes every param, sorted: `sample hands from say "hands up" seed=1 voice=easton`. A program that writes
  the defaults and one that leaves them out are one program (one CID).
- `say` is not a reserved word: it is the source only right after `from` and before a quoted text. Nothing else in the
  language changed, so every existing program keeps its text and its CID.
- The text: one line, something alphanumeric in it, at most 200 characters (a longer text is split by the model into
  sentences, each one more chance for two machines to differ). The model reads punctuation (`!`, `?`, `.`) as delivery.
- `row: clip NAME PATTERN`: a pattern as a part's, one bar a cycle (`<...>` alternates bars; at most 16 bars are read). Each
  hit starts the clip (or its crop) again and cuts the one before; the line's end cuts it too. With no pattern the clip
  starts with the line and plays out. A file sample takes no pattern (an error says so).
- `crop=A..B`: whole beats **of the clip, at the program's tempo** (a 140 BPM beat is 0.43 s of speech). `crop=0..1` is the
  first beat: the chop.
- `route=vocoder` (`vocoder:2`..`vocoder:4`): the clip is that vocoder's modulator for the line, and is not heard dry. Set the
  carrier with a `do vocoder set carrier=...` line (a deck, `synth`); the vocoder is let go where the line ends.
- Spoken samples are not assets: they need no `use restricted`, do not make a program private, and the render does not refuse
  them as files.

## The voices

Phonon 31M speaks English only. The table is every English voice of `gradium/phonon-voices` at revision
`0ee17205f254b5abc43b266c8a0f215565c352f7`, each pinned by the SHA-256 of its file (`say.rs`, `VOICES`):

- US: `zoey` `juniper` `everly` `harper` `hadley` `delia` (female), `easton` `micah` `trevor` `russell` `preston` `miles` (male)
- UK: `maeve` `freya` `pippa` `elodie` `imogen` `lottie` `bryony` (female), `alfie` `hugh` `edwin` `spencer` `toby` `teddy` (male)
- characters: `silas` `morwenna` `mortlake` `azgorath` `fennick` `thing` `vyrmathrax` `grub` `aldric` `snowqueen` `bramwell`
  `godmother` (a character's name is the first word of Gradium's, lower-cased)

## What it lowers to

```text
row: clip hands x ~ x x crop=0..1     ->  speech {action: play, sample: hands, text: "hands up", voice: easton, seed: 1,
                                                  crop: [0, 1], bars: [[0, 0.5, 0.75]]}
row: clip drop route=vocoder          ->  vocoder {action: set, instance: 0, modulator: "input:speech-vox", on: true}
                                          speech {action: play, ..., route: 0}
(where the line ends)                 ->  speech {action: stop, sample: ...}  (and the vocoder let go)
```

`speech` is a new registry noun. The call carries everything that makes the clip, so a host needs nothing but the call and
the model. `bars` is one list of hit positions (0 to 1 in the bar) for each bar of the pattern's cycle. `Compiled::speech`
lists the program's spoken samples, checked, so a host can make every clip before the program starts.

## The model, and where it runs

- **Model**: Phonon 31M, `gradium/phonon-31m-en` at `8f7a37c94a4c58b04c8287300c53f11d2e208eae`, `model.q8.gguf` (64.5 MB,
  SHA-256 `a7d9aad2…dbae`), Apache-2.0 (its `LICENSE` and README). Voices: `gradium/phonon-voices`, Apache-2.0 (README).
  Not the Phonon 40M models, which are CC BY-NC.
- **Runtime**: `ptts` 0.8.1 (MIT OR Apache-2.0), vendored in `crates/beatscript-speech/vendor/` with a one-line patch for
  determinism (`vendor/PATCH.md`).
- **Fetched on demand**: `scripts/fetch-phonon.sh [DIR] [VOICE...]` (default `$BEATSCRIPT_PHONON_DIR`, else
  `~/.cache/beatscript/phonon-31m-en`), each file checked against its pin and checked again on every load. The model is in no
  repo, wasm or app bundle; a build without the `speech` feature does not link the runtime (`scripts/check-public-build.sh`).
- **Ahead of playback, cached**: a clip is made before the program's first block, never in an audio callback, and kept in
  `$BEATSCRIPT_SPEECH_CACHE` (else `~/.cache/beatscript/speech`) as `<key>.wav` (32-bit float, 24 kHz mono) and `<key>.json`
  (its recipe, the PCM's SHA-256, the CPU that made it). The key is the SHA-256 of the recipe: runtime and patch, model
  revision and weights hash, quantization, voice file hash, language, temperature 0.3, seed, decode mode, threads, rate,
  text (`beatscript speech key "hands up" voice=easton` prints both). A cached clip whose PCM is not its sidecar's is remade.
- **Hosts**: beatscript.app plays none. A site you run yourself (below) plays them dry. The offline render (`beatscript render`, built with
  `--features speech`) plays them too, with the vocoder route: two engine input strips, `speech` (heard) and `speech-vox`
  (muted; the vocoder taps it), fed from timelines laid out before the first block. The booth does not yet; see "Not done".

## On a site of your own

The page can make the clips in the browser, from a server on the same machine that was told to:

```text
scripts/fetch-speech-web.sh site/web/speech        # the runtime, the model and the voices, about 75 MB
beatscript-serve -local-speech -addr 127.0.0.1:18098 -public-url http://localhost:18098 -web site/web
```

`-local-speech` is off by default, is read from the command line only (not from the environment), and the server refuses to start with
it unless both `-addr` and `-public-url` are this machine. It answers `/speech/` only to a localhost address. The deploy fetches no
speech file and never passes the flag (`scripts/check-public-build.sh`), and the page asks for one only when it is itself open on
localhost. Then:

- **Only a program that speaks pays for it.** The page looks for `from say "` in the text; a program without it loads no
  module, starts no worker, fetches nothing and waits for nothing.
- **Made before the program starts, off both threads.** `js/speech.js` asks the language for the clips
  (`beatscript_speech`), then `js/speech-worker.js` (a Worker) makes the missing ones and hands them to the engine's worklet,
  where `js/speech-voices.js` plays each `speech` call on the leading deck's grid: one hit at the line's start, or a hit on
  every hit of its pattern, cropped, with its gain and fade (the offline render's layout, on a live clock).
- **The model loads once.** The runtime (5.1 MB), the model (64.5 MB) and the voices (256 KB each) come from the local server, at
  `/speech/` (`scripts/fetch-speech-web.sh` puts them there at their pins; `beatscript-serve` streams them, immutable), each
  checked against its SHA-256, and are kept in the browser (Cache API), as is every clip. The banner shows the download and
  the clips being spoken, with "Play without them".
- **Asked first on a small or metered device**: with data saver on, a 2G/3G link, or under 4 GB of device memory, the page
  asks before the 64.5 MB download; "Play without them" plays the program at once, and the page does not ask again until it
  is reloaded.
- **Never in the way**: a model that cannot load (offline, a blocked file, out of memory) leaves the program playing
  without its spoken samples, and the page says why, once.
- **Not in the browser**: `route=vocoder` (its engine has no input strip to feed): the clip is skipped there, with a note,
  and `check` warns at the line. Streaming and the in-page render are off for a program that speaks (the engine plays it).

## Determinism

Measured on 2026-12-06 with 6 phrases in 3 voices (18 clips), seed 7:

- **ptts 0.8.1 as published is not deterministic on the CPU**: 13 to 18 of 18 clips differed from run to run in the last
  bits (lengths equal), at 14 threads and at 1. Its Mimi decoder thread decodes "whatever latents are queued", so the batch
  sizes depend on thread timing. The vendored patch decodes frame by frame (the Metal path's mode).
- **Patched, on one machine**: an Apple M4 Pro gave bit-identical PCM run to run and at 1, 4 and 14 threads (18 of 18). An
  Intel i7-4790 (x86_64, AVX2) gave bit-identical PCM run to run at one thread count, but 18 of 18 differed between 1 and 8
  threads: the thread count is fixed at 1.
- **Across machines it is not**: aarch64 and x86_64 give the same lengths but different takes (the PCM parts within the
  first 344 samples and then wanders: same words, another performance). The WASM runtime (`ptts-wasm` 0.8.1, simd128) is
  deterministic run to run but agrees with neither (one clip is even a different length).

**The WebAssembly build is the same everywhere** (measured 2026-12-07): phonon-tts 0.8.1's single-threaded module without
Relaxed SIMD, on the CPU, gave bit-identical PCM for 9 clips (3 voices, 3 phrases, seed 1) in Node 25 and headless Chromium
147 (V8), Playwright WebKit 26.4 (JavaScriptCore) and Firefox 161 (SpiderMonkey) on x86_64, and Node 23 on arm64 (Apple M4
Pro). WebAssembly fixes its float arithmetic; nothing in that build reads the CPU's own SIMD width or a thread's timing.

**So the clip a program means in a browser is the WebAssembly build's**, and every browser makes the same one: the page
synthesizes, and the clip's key (`speech-worker.js` `recipe`) names that runtime. No server makes clips. The native render's
clips are drafts of the same words (another take per CPU architecture). The Relaxed-SIMD, threaded and WebGPU builds would
add takes, one per hardware: the page never loads them.

## Cost

Load 20 ms (64.5 MB mapped). Synthesis on one thread, patched: about 0.3x real time on an M4 Pro (a 2 s shout in 0.6 s) and
0.4 to 0.9x on an i7-4790; unpatched and threaded it was 0.08 to 0.15x on the M4 Pro. A program's clips are made once and
then come from the cache. A clip is about 1.4 to 2.2 s, 135 to 210 KB as float WAV.

## Not done

- The booth (djapp) does not play `speech` calls yet: the same two input strips and a feed from the host's clip cache.
- The server's render (`/api/render`, the MCP `render`) leaves spoken samples out, on purpose, and says so.
- The vocoder route in the browser (an engine input strip fed from the worklet).
- `beatscript export` (stems) leaves spoken clips out.
- Android: assessed only. ptts builds for Android (the upstream repo has an Android TTS engine); its CPU is ARM, so a phone
  makes a draft take; it should fetch canonical clips like the browser.

## Rights

The program text keeps its own licence (CC0 by default). A spoken clip is the output of Phonon 31M (Apache-2.0) speaking in
one of Gradium's published voices (Apache-2.0); the page says so the first time a program speaks, and the clips are not
marked CC0. No voice is cloned: the page's runtime has no encoder, and only the 37 published voices can be named. The
third-party notices are fetched beside the files (`/speech/NOTICE.md`, the runtime's `THIRD_PARTY_LICENSES.md`).
