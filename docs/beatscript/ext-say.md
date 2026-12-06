# `say`: spoken samples

*Module `crates/djlive/src/say.rs` (the language: voices, defaults, checks), `crates/djlive/src/compile.rs` (`speech_effect`);
the host's half in `crates/beatscript-speech` (the model, the cache) and `crates/beatscript-cli/src/speech.rs` (the offline
render). Example: `examples/beatscript/say-phonon-140.beatscript`. Tests: `crates/djlive/tests/ext_say.rs`, the unit tests in
`say.rs`, `beatscript-speech` and `beatscript-cli` (`speech`). Status: on branch `feat/phonon-speech`, not merged.*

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
- **Hosts**: the offline render (`beatscript render`, built with `--features speech`) plays spoken clips: two engine input
  strips, `speech` (heard) and `speech-vox` (muted; the vocoder taps it), fed from timelines laid out before the first block.
  The browser and the booth do not yet (`check` warns, as for any call a host does not play); see "Not done".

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

**So the clip a program means is the reference renderer's**: the server (x86_64 Linux, this crate, one thread) makes the
canonical clip of each key, and the cache is shared by key, with the PCM's SHA-256 to tell a canonical clip from a local
draft. A local render with no canonical clip at hand makes a draft of the same words. A browser fetches the canonical clip
rather than synthesizing (WASM synthesis works, about 0.6 to 1.0x real time, but is a third take). A relaxed-SIMD or GPU
build would add more takes, one per hardware: do not use one for the reference.

## Cost

Load 20 ms (64.5 MB mapped). Synthesis on one thread, patched: about 0.3x real time on an M4 Pro (a 2 s shout in 0.6 s) and
0.4 to 0.9x on an i7-4790; unpatched and threaded it was 0.08 to 0.15x on the M4 Pro. A program's clips are made once and
then come from the cache. A clip is about 1.4 to 2.2 s, 135 to 210 KB as float WAV.

## Not done

- The booth (djapp) and the browser do not play `speech` calls yet. The booth: the same two input strips and a feed from the
  host's clip cache. The browser: fetch the canonical clip by key from the server and play it from an AudioWorklet on the
  same timeline (its engine has input strips through the WASM build).
- The server does not yet keep or serve canonical clips: an endpoint that makes (x86_64, one thread) and serves
  `<key>.wav` + `<key>.json`, and a render that prefers them. (`beatscript-serve` has a `speech` feature, off by default, so the
  render it links can play spoken samples; nothing calls it yet.)
- `beatscript export` (stems) leaves spoken clips out.
- Android: assessed only. ptts builds for Android (the upstream repo has an Android TTS engine); its CPU is ARM, so a phone
  makes a draft take; it should fetch canonical clips like the browser.
- Rendered clips are the model's output from Apache-2.0 weights; whether they may be CC0 like the program is Matt's call.
