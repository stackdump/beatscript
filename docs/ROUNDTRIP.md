# ROUNDTRIP: audio -> BeatScript program

Goal: take a rendered BeatScript track (audio) and recover a program for which
`check same_as <original>` is true, that is, a program that compiles to the same nets as the
original. If the round trip closes on programs we wrote ourselves, we can trust the same machinery
on audio we did not write.

Status: plan, plus rung 1 **closed**: `crates/beatscript-round` (branch `feat/btw-roundtrip`) recovers first-beat from
its audio alone, sample identical, `same_as` true, and with the original's own program CID (section 7).
2026-12-02: whole tracks (section 10): a tempo and downbeat tracker for any audio, bar types, per-type recovery,
stems, and sections found by description length, written as BeatScript 2 with lets, sections and an arrange.
Renders keep rung 1's exactness; other audio gets an approximation with a perceptual score per section.
2026-12-02, iteration 2 (section 11): for other audio, voices and kits chosen from the whole instrument list, velocities,
deck level, EQ and filter, and section levels, each verified by a render; band weights that let a drum stem's hats in;
and a downbeat vote (backbeat, kick, harmonic change, spectral change) tested on cut CC0 renders. Private test track:
captain's scorer 0.446 -> 0.487, drums 0.50 -> 0.55, bass 0.47 -> 0.53, other 0.33 -> 0.35.
2026-12-03, iteration 3A (section 12): sections follow which stems play (each stem's on/off per bar, held through a
section in the section search), parts rest where their stem is off, and identical definitions merge; a new CC0 fixture
whose sections differ only in instrumentation. Section levels by RMS, relative across sections, guarded by the
per-section spectrum (kept on the fixture, refused on real audio). Private test track: 0.487 -> 0.538, boundary F1
0.48 -> 0.595, bass 0.53 -> 0.58, other 0.35 -> 0.44.
2026-12-03, iteration 3B (section 13): the scorer's four terms in the crate (`perceptual::judge`, `beatscript-round
score`) and every sound change kept only if they rise; chords and lines read off the stems; note lengths; a tonal stem's
bar types no longer collapse to one bar. Private track: captain's scorer 0.487 -> 0.550, other 0.35 -> 0.46; bass 0.53 -> 0.46 (a beat off).
2026-12-03, iteration 4 (section 14): the tonal parts' rhythm (onsets, rests, holds with `^`, `len=`) read off each
stem per bar type and kept only if the guard's `S` rises; a CC0 fixture with rests and held notes (mix 0.599 -> 0.674,
bass 0.899 -> 0.929). Private track (iteration 3 merged -> this): mix 0.626 -> 0.624 at lag 0.5, 0.640 -> 0.635 at 0.1;
other 0.526 -> 0.539. The rhythm is there (run first, mix `rhy` 0.40 -> 0.50, bass 0.09 -> 0.18) but costs the timbre;
a joint rhythm and sound step is open.
2026-12-03, iteration 5 (section 15): a tempo map. Per-beat times from a beats file (`--beats`, Beat This! run outside
the crate) or the crate's own tracker, a piecewise tempo curve (constant and linear-in-beats pieces) robust to half-beat
flips and spurious downbeats, the bar phase voted over the whole track, bars read off the audio warped to a steady
grid, and F3 tempo lines in the program. CC0 renders with a ramp and with a step recover their curves exactly (bar
lines within 6 ms; within 12 ms from Beat This!'s beats); steady renders stay one tempo; first-beat stays L0
identical. Private track: the map comes out constant, the grid is iteration 4's, and the program and its
render are byte-identical to iteration 4's (captain's scorer mix 0.624 at lag 0.5, 0.635 at 0.1; unchanged).
2026-12-03, iteration 6 (section 16): the rhythm and the sound together. Why `tim` fell with the rhythm first: the
voice finalists were pruned on the rhythm's short notes (the bright voices fell out) and a part written all in holds
ignores `len=`. Each part's best rhythm candidates are now refitted with the voice stage's finalists, written short at
each length and with its velocity matched again, kept if the stem's judge rises and, as a set, only if the mix's does.
CC0 fixtures unchanged (a harmony pair on `rests-and-holds` raised its stem and was refused on the mix). Private track:
mix 0.635 -> 0.641 at lag 0.1 (rhy 0.42 -> 0.46, tim held at 0.57), 0.624 -> 0.625 at 0.5; bass 0.548 -> 0.572 (rhy
0.09 -> 0.18), other 0.539 -> 0.559 (rhy 0.16 -> 0.26). Short of a 0.02 gain on the mix.
**Order of the next iterations (2026-12-03).** Timing comes first: until bars and downbeats sit on the source's
own beats, every other score on external audio is measured against a possibly misaligned grid.

1. Iteration 4 (section 14, merged): the rhythm of the tonal parts. Its open item, a joint rhythm-and-sound step,
   waited for the tempo map; **iteration 6 (section 16, done)** closed it: the rhythm and the timbre now rise together
   on both tonal stems (bass and other about +0.02 each on the scorer, `tim` held), but the mix gains 0.006, not
   0.02. What is left of the mix is mostly the drums stem and the vocals, which the ranked items below address.
2. **Iteration 5 (section 15, done): a tempo map.** Per-beat times from a beat tracker (Beat This!, MIT, run outside the crate and passed
   in as a beats file, as stems are; the crate's own tracker gives per-beat times when none is given), a piecewise
   tempo curve fitted to them that holds through the tracker's half-beat flips and spurious half-bar downbeats, and
   bars and downbeats aligned to the curve instead of one global tempo. The program says it with the tempo curves of
   extension F3 (`docs/beatscript/ext-tempo.md`: `at bar N: tempo A -> B over K bars`), which the desktop's offline
   render follows (`beatscript render` does not: section 15 renders such a program in process); analysis may warp
   the source to a steady grid per bar, and the report records the map. Acceptance: a CC0
   render with a tempo curve recovers its curve and its bar lines; a steady render's map comes out constant; the
   first-beat L0 test holds.
   Checked first on the private test track: Beat This! finds no drift there (its beats fit one tempo to well under a
   frame over the whole track) and its downbeats agree with the recovered bar lines, not one beat later. The
   one-beat offset reported since iteration 1 is the scorer's lag search choosing a neighbouring beat on a
   beat-periodic signal, not drift and not the grid; the captain's log now also scores with the lag held near zero.
3. Then, ranked by expected gain (each source's license checked before any use; ideas from papers are free, code
   and weights only under permissive terms):
   1. **Per-instrument transcription on the stems** (the multi-instrument systems of the 2025 AMT Challenge,
      arXiv 2603.27528; MT3 is Apache-2.0, each entry's code and weights to be checked). As *candidates* for the
      analysis-by-synthesis fit, not as its answer: a transcribed onset and pitch list seeds the notes the judge then
      verifies by render. Fits the stem-first pipeline; expected to help the tonal stems' rhythm and the drums.
   2. **Drum transcription for the drum stem** (as in MusicRE's pipeline, github.com/AaronSigel/MusicRE,
      Apache-2.0: a pipeline over Demucs, Basic Pitch, Beat This!, All-In-One and a drum transcriber). Worth
      borrowing: a timeline file (beats, downbeats, tempo map, sections) shared by every stage, and a quality report
      that refuses to score what has no reference. Its section model rests on madmom, whose model files are
      CC BY-NC-SA: not usable here.
   3. **Self-supervised audio embeddings** as one more term of the judge (for timbre and drums), only from models
      whose weights are permissive (for example BEATs or EnCodec under MIT; MERT's weights are CC BY-NC and are
      out). Kept as a guard term beside the four measured ones, never as the only judge.
   4. **Alignment of the recovered render to the source** by time warping (score following in the style of
      arXiv 2505.05078, symbol-level tracking after transcription): a diagnostic for the scorer and a check on the
      tempo map, not a step of recovery; lowest, since the source here is steady.

Written 2026-11-21. Everything here is CC0-compatible: public or permissive sources only, no
Demucs weights bundled, no GPL code (openDJ is GPL-2.0: ideas only).

## 1. The idea: analysis by synthesis

Most "audio to score" work has to guess at an unknown instrument and an unknown renderer. We have
neither problem.

- The **renderer is known and deterministic**: `beatscript render` (`djhost::deck::offline`, blocks of 128
  frames, no threads, no randomness; chance in the language is a hash of text and bar).
- The **instrument set is known and finite**: `beatscript instruments`.
- The **language is total and small**: one line per deck, 16 steps a bar, `let` / `def` / `repeat`,
  sections and an arrange, no recursion.
- The **forward model is free to call**, locally, as many times as we like. The public `render` MCP
  tool is rate limited to about 30 an hour, so the local `beatscript` is the search engine and the public
  tool is only the cross-check. Measured 2026-11-21: `beatscript render` is **bit-identical** to the server's
  r2 render, on first-beat (682,839 frames, 0 samples differ) and on acid-line (1,282,909 frames, 0
  differ, control lines included). L0 against a downloaded server render is real.

So inversion is a search over programs scored by re-rendering, and transcription is only a way to
propose good candidates. A transcriber that is wrong 5% of the time is fine, because the render
and the comparison catch it. This is the opposite of the usual order, and it is why we build the
scoring loop first and the fancy transcription last.

```
audio --> grid (bpm, bar 1) --> per-slot decomposition against rendered templates
      --> program lines --> pattern induction (lets, e(k,n,rot), repeat, sections, arrange)
      --> candidate program --> beatscript render --> compare with the audio --> residual
      --> (residual says where to look next) ... --> check same_as original
```

### The score, three levels, strictest first

| level | test | meaning |
|---|---|---|
| L0 sample | recovered render == input PCM, bit for bit (or within 1 LSB of s16 rounding) | exact; only possible when the input is a `beatscript` render |
| L1 net | `beatscript check --same-as original` -> `same: true` | the same song by compiled nets; text, lets, defs, section names may differ |
| L2 music | `same_as.diff.summary` | when L1 is false, what differs in music: "drop bass: 1 note changed (1:7 c3 -> d3)". This is the progress meter and the failure report. |

For audio that is not a `beatscript` render (a browser capture, an Opus transcode, a stem), L0 is
unavailable and the score is a perceptual distance (multi-resolution log-STFT, onset F-measure,
chroma distance) between input and re-render, plus L1/L2 when the ground-truth program is known.
Ground truth is always the program text, because we wrote the fixtures.

## 2. What exists and what is missing (survey 2026-11-21)

Everything in the maintainer's workspace; BeatScript work is spread over worktrees
because `main` of the engine repo is behind its feature branches.

### Exists

| piece | where | notes |
|---|---|---|
| BeatScript engine (parser, compiler, nets) | the BeatScript repo (private then, stackdump/beatscript now) `crates/beatscript-api`, `crates/beatscript-cli`, `djlive` (`ast`, `compile`); branch `feat/btw-same-as` and its merge worktrees | `beatscript check [--same-as]`, `diff`, `nets`, `fmt`, `instruments`, `render`. Not on the main checkout's `main` yet. |
| Deterministic offline renderer | `beatscript render` (`crates/beatscript-cli/src/render.rs`), `djhost::deck::offline` | raw PCM on stdout, events on stderr. Renders control lines since 2026-11-19 (see section 6). |
| Server (beatscript-serve), MCP `check`/`render`/`list_examples` | Rust: `crates/beatscript-serve`; Go front: `beats-bitwrap-io` `internal/btwsite` (worktree `btwserve-ref`) | the public path; rate limited |
| MIDI and stem export | `origin/feat/midi-stems`: `beatscript export` (cc1fabc), `beatscript-serve` `render?format=midi|stems|stems-opus` (cbe7ac8); the beatscript.app Export button is `beats-bitwrap-io` 088e8ed | **ground truth note events**: use it to score a transcriber's notes directly, never as an input to recovery |
| listen / state report | `feat/listen-state`, sibling run `bs-listen-ci` | the state of a browser tab, not audio analysis; not needed for this work |
| Beat, downbeat, tempo | public `djrust` `src/musicality/beat_tracker.rs` (onset flux, autocorrelation tempo, Ellis DP beats, downbeat by low-band phase); `docs/BEAT-DETECTION.md` Beat This! (`beat-this` crate 1.1.0, MIT, model weights MIT, ~11 MB fetched on first use), DSP fallback | licences checked 2026-11-17 in that doc |
| Key detection | `djrust` `src/musicality/loop_key.rs` (Krumhansl-Kessler chroma correlation, confidence); `djengine::key` (Camelot) | so key detection is **not** missing, it is a 12-bin guess: fine for a hint, not for transcription |
| Pitch of a held note | `djrust` `src/musicality/pitch_measure.rs` (YIN, 30 Hz to 2 kHz), `voices::pitch` | monophonic only |
| Spectrum, FFT, loudness, energy curve, section segmenter | `djrust` `src/musicality/{fft,spectrum,energy_curve,section_segmenter,loudness}.rs` | reusable as is |
| Euclidean and Markov generators | `djrust` `src/gen` | the same Bjorklund the language uses: the inverse fit (steps -> `e(k,n,rot)`) must agree with it |
| Stem separation | `demucs-rs` (stackdump/demucs-rs; branch `feat/htdemucs-ort` then): `demucs-rs separate/batch`, htdemucs via `ort`, 4 stems, CPU, model downloaded and sha256-pinned to `~/.cache`, never committed | only needed for audio that is **not** a clean render; for our own renders the decks are separable by synthesis (section 3) |

### Missing (after rung 1)

1. ~~Anything beyond one repeating bar~~: bar types, sections, `let`s, alternations and an arrange are found (section 10).
   Still missing: `def`, `repeat` of controls, `evolve`, generators and chance, named arranges (`then`, `loop`).
2. More instrument identification than a short list of candidate voices (rung 1 tries 3 bass voices and 3 pads; the template bank is cheap to widen, the cost is renders).
3. Tonal parts that are not one note a step (`melody`, `arp`, chords other than a triad on the pad; polyphony).
4. Accents (`!`) and slides (`^`) as per-note flags, `len=`, `swing`, `key`, tempo curves (rung 2).
5. Control-line inference from audio (the controls *are* in the render, section 6, so this is analysis, not a ceiling).
6. Audio that is not a `beatscript` render: a grid tracker, resampling, stems and a perceptual score now exist (section 10); the
   recovery is an approximation from a short voice list, and a voice outside it (a sung vocal, a supersaw lead) is matched by
   its nearest neighbour at best.
7. Deck assignment: rung 1 used the convention drums on A, tonal on B. It is in fact observable where parts overlap, because a
   deck limits its own sum (section 10): the climb now tries the bass and the pad on either deck.
8. The `key` line and other metadata that the nets record (multi-arrange's `key am`) are not inferred.

## 3. Why synthesis beats transcription here (and what rung 1 taught)

| subproblem | the usual approach | what we do instead |
|---|---|---|
| tempo and bar 1 | beat tracker, then hope | a `beatscript` render starts at frame 0 and is exactly `bars * 240 / bpm` seconds, to the frame. That fixes `bars / bpm = 1/15.5` for first-beat, but not which: 62 x 4, 93 x 6, 124 x 8 all fit. The onsets pick: the right 16th lattice catches onset mass that the same lattice shifted half a step does not; ties go to the coarsest lattice. |
| drum hit classification | trained classifier | each kit piece is rendered once into a template and matched in a band-power feature space (below) |
| pitch and polyphony | pitch tracker, chord recogniser | render every candidate pitch of every candidate voice; the pursuit picks. Chords are a small dictionary (24 triads), not open polyphony |
| instrument identity | embedding classifier | try each voice in a short list; keep the one whose templates explain the most |
| velocity | amplitude heuristics | a range `vel=lo..hi` gives each hit a velocity from a hash (`fnv("{deck}:{role}:{bar}:{step}:{note}") % (hi-lo+1)`); fitted gains give the *shape*, every (lo, hi) is ranked by that shape for free (the hash is replicated in `vel.rs`, pinned to the compiler by a test), and a real render picks the winner. It found `vel=60..90` exactly. |
| pattern structure | none, usually | the language **is** the structure: equal bars become one `repeat` or one `let`; a hit row that is Bjorklund(k, n) rotated becomes `e(k,n,rot)` (not needed yet) |

What the first rung measured, each of which changed the design:

- **Decks add exactly** (render of A+B differs from the full mix by at most 1 LSB), so the mix splits by deck for free. Parts *within* a deck are **not** additive (a deck-level bus: fitted part gains were 0.86 / 0.32 / 0.75 and left 20% residual). A template sum is a proposal, never a verdict.
- **Noise voices draw different noise for every hit** (hihat, snare): a hit at another step is a different waveform, so waveform correlation cannot propose hats. Band powers can.
- **Kick and bass interfere by phase** and share the low end; judging one hit at a time against a residual that still holds the other is confounded (a correct kick *raised* the error). Fix: orthogonal matching pursuit, all gains refitted together, in a phase-blind feature (band powers of a 4096-point spectrum, one band per bin from 32 Hz to 400 Hz so a bass note is resolved to a semitone, log bands above, every band weighted to count alike).
- **Retriggering** (a kick's long tail is cut by the next kick) makes a lone added event look wrong until its neighbours exist. Hence the climb scores whole programs by a real render, and proposes drum events also as sets.
- **An event lands on the next whole frame**: `ceil(step * bar_frames / 16)` (5334.68 -> 5335, 16004.03 -> 16005).
- **Velocity is a sample question only after the events are right.** Reading velocities per hit window while other parts still had the wrong velocity let the parts compensate (a kick read as 127). The shape-from-gains plus whole-program render fixes that.
- **Cost**: 187 single-event renders for the template bank (4 drums, 3 bass voices x 37 pitches, 3 pads x 24 triads), a few hundred probe renders for the climb and velocity stages; 3.5 minutes on a loaded box (load 30), 3 render processes. Every probe is 2 bars; only the end is a full render.

Because `same_as` compares **nets**, not text, the recovered program does not need the original's
spelling. A `let` refactor, a renamed section, `x*8` against eight `x`'s are all the same song.
The induction step only needs to find *a* program with those nets, so the cheapest one (everything
written longhand, one section) is a valid answer for L1; compression (lets, repeats, euclid) is a
separate, later goal scored by program length.

## 4. The ladder

Each rung adds one thing to prove. A rung is done when its fixtures reach L1 `same: true` and, for
`beatscript` renders, L0.

| rung | fixture | what it adds | expected hard part |
|---|---|---|---|
| 1 | `first-beat` (CID `z4EBG9jFzzkVrdxGXZhj7EUYYSYzLhhZJ4rGkQXpuGm7KeDA7Ya`): 8 bars, tempo 124, 3 drum voices on deck A, bass and a pad chord on deck B | grid, template bank, drums by NNLS, bass pitch, one chord, `vel=60..90` (velocity from a hash of place) | the hihat velocity range: the net records a range and a hash, not 8 numbers; and the pad's tail overlapping the next bar |
| 2 | `acid-line` (`z4EBG9j3EdRodQCNYE84djfsVgKs4XeSvKQDyXhLBzRuLJuXmtq`): FM bass with accent `!` and slide `^`, kick, hats, filter cutoff and resonance ramps over 16 bars | accents and slides as per-note flags, monophonic legato, **first control lines** | ramps are control nets: needs the fidelity policy of section 6 |
| 3 | `evolve-demo`, `markers-demo`, `trance-138` | sections, `let`/`def`, `repeat`, `evolve` (a program that changes itself: induction must find the generation rule or settle for longhand) | recognising equal bars and the arrange |
| 4 | Deep Hours `z4EBG9j7sAyRKuuVhha6DACwUEvCeuLZPRC1fhj9kU73EwNFzTW` (the track that ends) and its loop fork `z4EBG9j288TZehcWFMcZrtyFnKE1TPuRxizk5D2Rfg9TS9vYo2x` | a real multi-section track; the fork is a free **diff test**: the recovered programs of the two must differ exactly where the programs do | scale (bars, decks), markov and seeded chance (`maybe`, `?0.45`) which must be re-derived from the text hash, not fitted |
| 5 | `matrix-130`, `hand-dubstep-140-v2/v4` | wobble basses, risers, 9 sections | control-heavy |
| 6 | browser capture and Opus transcodes of the above | the first audio that is not a `beatscript` render: L0 is lost, stems may help | separation, perceptual score |

Status 2026-12-02 (section 10): rung 1 closed; rung 3's structure (bars to sections, lets, alternations, an arrange)
is found on renders, with multi-arrange's boundaries, order and repeats right but L1 open; rung 6 started: any audio
gets a tracked grid and a perceptual approximation.

Chance and generators (`markov`, `maybe`, `degrade`, `?p`) are deterministic functions of the part's
text and the bar, so a recovered program that *contains* `markov(am, 0.7)` reproduces the notes by
construction, but fitting the notes back to a `markov(...)` call is a hash inversion. Policy: write
generated parts longhand as notes (valid for L1 only if the original's nets are note-level, which
they are: a generator compiles to its notes), and treat finding the generator as compression.

## 5. Components (Rust, `crates/beatscript-round`, a new crate: no existing crate changed)

`beatscript-api` is used in process (`check`, `nets`, `same_as`); `beatscript render` is a subprocess, because `beatscript` is a
bin crate and rung 1 must not touch it. (Exposing its render as a library function would remove the process
spawn per probe; that is a change to an existing crate, so it waits.)

| module | job |
|---|---|
| `wav` | read WAV (s16 or f32; a streaming header with a bogus data length is fine), write WAV |
| `beatscript` | `render` (subprocess; a program whose tempo moves through the desktop's offline render in process, section 15), `check`, `part_velocities`, `same_as` (in process), `tempo_curve`, `length` |
| `model` | the slice of the language one bar is written in (drums, a vocal `melody` on A; a bass, a triad pad, a lead on B, or the bass and pad moved to the other deck): `State` -> deck lines |
| `spec` | the phase-blind feature: band powers of a Hann-windowed 4096-point FFT, hop 512 |
| `vel` | the `vel=lo..hi` hash, pinned to the compiler's nets by a test |
| `onset` | spectral-flux onsets; tempo (comb, lattice fit); downbeat (a vote over backbeat, kick, harmonic and spectral change) |
| `tempomap` | per-beat times (a beats file, or a dynamic-programming tracker), their beat indices, the bar phase, a piecewise tempo curve (constant and linear-in-beats pieces, F3's shapes), its F3 lines, and a warp of the audio to a steady grid (section 15) |
| `timbre` | long-term average spectrum in third octaves; gain, deck (level, EQ, insert) and velocity fits |
| `sound` | voices and kits from `beatscript instruments`, velocities, deck lines, section levels: each verified by a render; the tonal parts' rhythm and the joint step that refits a part's voice, length and velocity with it (sections 14, 16) |
| `structure` | bar features, bar types (clustering), novelty, sections by description length (`segment`, `segment_with` for columns held through a section), `refit` |
| `activity` | which stems play where: each stem's level per bar (or each band's, from the mix), off / quiet / loud, smoothed on/off (section 12) |
| `dynamics` | each deck's level per section, by RMS, kept relative to the deck's other sections (section 12) |
| `perceptual` | level-blind scores: spectral correlation, onset F-measure, chroma |
| `song` | a whole track as BeatScript 2: lets, sections with alternations, the arrange |
| `recover` | grid; template bank; per bar type: pursuit, render-scored climb, velocity fit; stems; sections; scores |
| `score` | L0 (sample diff) |
| `bin/beatscript-round` | `beatscript-round recover [in.wav] [--stems DIR] [--beats FILE] [--ref program.beatscript] [--out out.beatscript] [--beatscript PATH] [--jobs N] [--perceptual] [--no-sound] [--no-dynamics] [--no-activity] [--no-rhythm] [--no-joint] [--max-types N] [--render OUT.wav] [--ab OUT.wav] [--report OUT.json] [-v]`; `beatscript-round grid [in.wav] [--stems DIR] [--beats FILE]`; `beatscript-round tempomap --beats FILE [--out TABLE]` (the map of a beats file alone, no audio, and each beat's residuals); `beatscript-round render prog.beatscript out.wav` |

Tests: unit tests for every pure piece (`cargo test -p beatscript-round`); two acceptance tests (`#[ignore]`, need a
built `beatscript`, minutes): `tests/first_beat.rs` renders first-beat, recovers, and asserts L0 identical, `same_as` true
and an equal program CID (the recovery is BeatScript 2, so the CID compared is the fixture's `renamed_cid`);
`tests/multi_section.rs` renders `examples/beatscript/multi-arrange.beatscript` and asserts the recovered sections' bars,
order and repeats; `tests/downbeat.rs` cuts beats off three renders and asserts the downbeat (section 11);
`tests/instrumentation.rs` renders `fixtures/instrumentation.beatscript` with its stems and asserts sections that differ only in
instrumentation, and the section levels (section 12); `tests/tempo_map.rs` recovers the tempo curves of two CC0 renders
and keeps steady renders at one tempo (section 15). `fixtures/` holds the CC0 programs, `fixtures/beats/` the beats
files Beat This! wrote for four of their renders.

## 6. The fidelity ceiling: control lines (measured, and not where the task statement put it)

The task statement said the offline render plays notes and sounds but not control lines. Measured on
2026-11-21 with acid-line (`master: filter lp 300 -> 3200 over 16 bars`, `master: resonance 0.2 -> 0.7`):

| comparison | result |
|---|---|
| server `render` (r2) vs local `beatscript render` of the program | **bit-identical**, 1,282,909 frames, 0 samples differ |
| server render vs local render with the two `master:` lines deleted | 31,477 max difference; 0.02% of samples equal |

So the public render **does** play at least master filter and resonance ramps (the `render` tool's note
saying otherwise is out of date for r2). The `beatscript render` documentation (`crates/beatscript-cli/RENDER.md`) lists what
is rendered (deck and master level, EQ, mute, crossfader, ducking, ramps and lfos, filter/reverb/delay/crush
inserts, timed lines) and what is not: a `do` call to another noun, vocals, most moves, tempo curves (a program with
a tempo curve is rendered at its first tempo; this crate renders such a program with the desktop's offline render,
which follows the curve: section 15). The
start event's `notes` array names what a given program leaves out (empty for both fixtures).

Consequences:

1. Controls are **in the audio**, so recovering them is analysis, not a ceiling. Rung 2 does it by
   synthesis: recover the notes, render them without the control lines, divide the input spectrum by that
   frame by frame, and the ratio *is* the filter/reverb trajectory; fit it to the language's vocabulary (a ramp
   `filter lp A -> B over N bars`, an lfo, a step) with a small parametric search, then verify by re-render.
   Start with one control (the master low-pass cutoff of acid-line).
2. The real ceiling is the list `beatscript` itself skips (`do` calls to other nouns, vocals, samples and
   `restricted` programs, which the renderer refuses; tempo curves were on this list until section 15 rendered them
   in process). Audio made with those is unrecoverable
   *by this method*, and the report must name which part of the program it could not hear.
3. Audio from the **browser engine** (a capture) can contain more than `beatscript` renders; for that the
   claim drops to a perceptual score (rung 6).
4. **Never invent.** If a control cannot be fitted below a residual threshold, the recovered program omits
   it and the report lists the residual's band and bars.
5. Score notes and controls separately (`same_as` already reports per-deck `diffs`), so a control-bearing
   fixture can read "notes: same; controls: not yet attempted", which is true and not a failure.

## 7. Rung 1: first-beat, closed

Input: first-beat's audio, downloaded from the public server (`render?format=wav`, r2, CID
`z4EBG9jFzzkVrdxGXZhj7EUYYSYzLhhZJ4rGkQXpuGm7KeDA7Ya`). The recovery sees only the samples. The original
program is passed to `--ref` for scoring and is never read by the recovery.

```
beatscript-round recover first-beat.wav --ref first-beat.beatscript --beatscript target/release/beatscript --jobs 3 -v
```

Recovered (3 min 38 s on a shared Linux box at load 30, 3 render processes):

```
#! btw 1
tempo 124
deck A: kick x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ | snare ~ ~ ~ ~ x ~ ~ ~ ~ ~ ~ ~ x ~ ~ ~ | hihat ~ ~ x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ x ~ vel=60..90
deck B: bass a2 ~ ~ a2 ~ ~ a2 ~ ~ ~ c3 ~ e2 ~ ~ ~ inst=sub-bass | harmony chord(am) inst=warm-pad
end at bar 8
```

| level | result |
|---|---|
| L0 | **sample identical** to the server render: 682,839 frames, max difference 0, 0 samples differ |
| L1, local `beatscript check --same-as` | `same: true` |
| L1, public BeatScript MCP `check` with `same_as` = first-beat's CID | `same: true`, `text_same: true`, `sections_same`, `song_nets_same`, no diffs |
| program CID | the recovered text has the original's own CID, `z4EBG9jFzzkVrdxGXZhj7EUYYSYzLhhZJ4rGkQXpuGm7KeDA7Ya` |

What the pipeline did, in order (from the `-v` log): the length fixes bars/bpm, the onsets pick 124 x 8
over 62 x 4, 93 x 6 and the rest of the family; 187 templates (4 drums, 3 bass voices x 37 pitches, 3 pad voices
x 24 triads) were rendered; the pursuit found, in one pass of 15 columns, all four kicks, both
snares, all four hats and all five bass notes with the right pitches and the right voice (`sub-bass`), leaving
the pad; the climb added `chord(am)` on `warm-pad` once the loud parts were right (spectral error 3.7 -> 0); the
velocity stage turned the hat's fitted gains [0.445, 0.509, 0.558, 0.610] into `vel=60..90` (sample error
4.8e11 -> 3.6e9 with the pad missing, -> 0 with it) and left kick, snare and bass at the default.

Honest limits of this result, so it is not read as more than it is:

- The instrument search was over a **short list** (3 bass voices, 3 pad voices), the default drum kit, a
  triad pad, bass notes in MIDI 28..64. The truth was inside that space. The method scales with the size of
  the bank, which costs renders; it does not yet find a voice outside the list.
- The pattern model is **one bar repeated** (`end at bar N`), the shape of first-beat. Nothing here yet
  recovers sections, repeats, lets, evolve or per-bar variation.
- Deck assignment is a convention (drums A, tonal B); it is not observable from audio (section 3).
- It is one fixture. The claim is "rung 1 closes", not "round trips work".
- First-beat has no control lines; section 6 covers what is known about those.

Reproduce: build `beatscript` and `beatscript-round` (`cargo build --release -p beatscript-cli -p beatscript-round` in this repo
on `feat/btw-roundtrip`), then `cargo test --release -p beatscript-round -- --ignored --nocapture`.

## 8. Later rung: provenance, "was this track generated by our stack?"

Plan only, not built. It reuses the recovery machinery; it adds a decision and a fast path.

### Tiers

| tier | test | verdict |
|---|---|---|
| 1 exact | the recovered program re-renders sample-identical (L0) **and** its CID is in the store | proof of reproducibility, plus the stored record's lineage and signatures |
| 2 near | transcoded, trimmed, gained, re-encoded or remixed audio: score by re-render similarity (multi-resolution spectral distance, onset F, chroma) with a calibrated confidence threshold | likely derived from program P at similarity s, with the explained fraction reported |
| 3 negative | nothing in the language reproduces it above the null threshold | not reproducible by our stack: say so, with the best partial |

### Cheap fast path: fingerprint index

Index an audio fingerprint of **every stored render** (landmark or chroma-hash style, built from
`beatscript` renders at store time, content-addressed by program CID). A query first looks up the
fingerprint; a hit on a long enough aligned run names the candidate CID, which is then verified by
re-render (tiers 1/2), so a known track never needs the round trip. The round trip is for audio
that never hit the server: local and private programs, and post-export edits. The index is derived
data (rebuildable from the store), so it lives beside the store, not in it.

### Confidence scales with specificity

A four-on-the-floor kick matches millions of programs. The confidence reported must grow with how
much of the track the program explains **and how unlikely that explanation is**:

- *explained fraction*: the share of spectral energy (and onsets) the recovered program accounts
  for;
- *specificity*: description length of the program under the language's own prior (bits to specify
  its notes, voices, sections), so a one-line kick pattern is a few bits and a 9-section track is
  thousands;
- *null calibration*: the similarity a random or foreign track reaches against the same candidate
  set, measured, not assumed; the threshold is a quantile of that null at a stated false-positive
  rate;
- a floor on specificity below which the answer is "consistent with, not evidence of".

### What it does and does not prove

It proves **reproducibility**: this audio can be produced by this program on this stack. It does not
prove **authorship**. Authorship stays with signatures (the program's signature and the account that
stored it). A trivial pattern can be reproduced by anyone; the tier and the specificity say how much
that means.

### Order of work

First-beat rung first (this document's section 7), then the ladder in section 4. Provenance follows
rung 2 at the earliest: tier 1 needs only L0 plus a store lookup, so it is the first provenance
milestone and costs almost nothing once L0 works; the fingerprint index and the null calibration
come after.

## 9. Rules and risks

- **Licences.** Public or permissive sources only. Beat This! and its weights: MIT. rten, rubato:
  MIT/Apache. Demucs: the htdemucs weights are **never** bundled or committed (`demucs-rs` fetches
  and sha256-pins into a user cache); recovery of our own renders does not need them. No GPL code
  (openDJ ideas only). Fixtures are CC0 programs and their CC0 renders. Outputs are CC0-compatible.
- **Memory.** The ops host ran out of memory today; build and search jobs run niced, `-j` limited, and
  the render is in process (no 30-process fan-out). Bank building is cached by CID.
- **Rate limits.** The public `render` is about 30 an hour: used only to fetch fixtures and one
  parity check, never in the search loop.
- **Divergence.** Local `beatscript` and the server's r2 render were bit-identical on both fixtures tried
  (first-beat, acid-line). If a future server version differs, L0 against a downloaded server render is
  impossible and the claim drops to L1 plus a spectral bound; the report must say which renderer produced
  each side, and the render version (`v=r2`) belongs in the record.
- **Branch hygiene.** All work on `feat/btw-roundtrip` (off `feat/btw-same-as`); nothing pushed to
  `main`. The change is self-contained: a new crate (`crates/beatscript-round`), one line in the workspace
  `members`, its `Cargo.lock` entry, and this document. No existing crate's behaviour changes.

## 10. Whole tracks: grid, bar types, sections (structure discovery)

Added 2026-12-02 (`crates/beatscript-round`, val run 099f9846). Rung 1 recovered one repeating bar of a
render. This adds what a whole track needs, for renders **and** for audio not made with BeatScript:

```
audio (mix, or demucs-style stems) --> grid: tempo + first downbeat --> bars
  --> per channel: bar features --> bar types (clusters of bars that sound alike)
  --> per bar type: rung 1's decomposition (pursuit, climb, velocities) on that type's bars
  --> per bar, per part: a pattern id --> sections by minimum description length (+ novelty)
  --> BeatScript 2: lets, sections whose parts are alternations, an arrange --> render --> scores
```

### Grid (`onset`)

- **A render** is recognised by its length: it fits a whole number of bars at a tempo to the frame
  (`grid_candidates`), and the onsets must agree with that tempo (x0.5, x1, x2, within 3%). Then the grid is
  exact: bar `b` starts at `ceil(b * bar_frames)` and the recovery is judged by samples (L0).
- **Other audio**: spectral-flux onsets at 100 frames a second (2048-point FFT, 48 log bands), an
  autocorrelation comb over 60..200 BPM with a log-normal prior at 120, then a lattice fit over the whole
  track (phase and period by weighted regression on the onset peaks near each predicted beat), snapped to a
  whole BPM when within 0.03. The downbeat is the beat phase (of 4) with the most low-band flux and the most
  spectral change across it. A downbeat a few milliseconds before the start (an encoder's delay) counts as the
  start. Tested on click tracks at 126, 124, 97.5 and 140 BPM with offsets (`onset::tests`).
- Audio at another rate is resampled to 44.1 kHz on read (`wav::read_44k`, windowed sinc).

### Bar types (`structure::cluster`)

Each bar becomes a vector: 16 steps x the spectral bands, log-compressed and normalised. Distance is
`sum (a-b)^2 / (sum a^2 + sum b^2)`. Bars are clustered by average linkage with a threshold of three times
the median nearest-bar distance (floor 0.02), at most 24 types; a near-silent bar is a rest. A render's
bars of one pattern differ only by tails and the first bar of the song (no tails before it), so they fall
within the floor; other audio's repeats differ by mix automation and fills, which the median scales to.

### Per-type recovery (rung 1 reused)

Each type is recovered once, by rung 1's pursuit, climb and velocity fit, against **that type's bars only**:

- **A render** is recovered against the whole track with the type's bars in place: the pursuit and every
  probe look only at those bars. In place matters: `vel=lo..hi` is a hash of the absolute bar, and
  a pad's tail and a noise voice depend on what came before. The first attempt laid the type's bars end to end
  in a pseudo-track and lost first-beat's `vel=60..90` (the hash moved with the bar index).
- Velocities are judged by **samples** only where the probe bars have nothing but bars of their own type
  before them (a loop of the bar then sounds sample for sample like the track). Elsewhere they are judged
  by the spectrum, because a different history (multi-arrange's build follows two bars of kick alone) makes the
  sample error measure noise and tails, not velocity: it turned a correct build's kick to `vel=8`. And a
  velocity may never make the spectral error worse, since with a quiet part still missing the sample error
  can prefer turning a loud part down.
- **Decks are observable.** A deck is not the plain sum of its parts: on one deck a kick and a bass peak at the kick's
  level (16400), on two decks they add (27988). Section 3's "decks add exactly" holds between decks, not inside
  one. So the climb has a move that puts the bass or the pad on the other deck, and the pursuit's bar is also
  tried with them moved (multi-arrange's drop has its bass on deck A).
- Types are recovered in the order they are first heard (a render) or largest first (other audio). Each later
  type first tries the bars already recovered: a render reuses one if it fits within 0.3% of the signal (a
  missing pad is 1.5%), other audio if it fits as well as on its own bars give or take 15%.
- **Other audio** is recovered against a pseudo-track of the type's bars (up to 8, longest run first) laid end
  to end. It is judged level-blind: the candidate is scaled by its best gain before the spectral error, the
  pursuit may pick a chord, and velocities are not fitted. A render's mixdown puts parts at about half the level
  of single-event templates (multi-arrange's drop), so a render keeps a pursuit hit at 0.3 of its role's
  strongest, not at a fixed gain.
- **Stems** (`--stems DIR`, demucs-rs's `drums`, `bass`, `other`, `vocals`): each is a channel with its own
  roles (drums: kick, snare, hihat, clap; bass: bass; other: harmony and lead; vocals: vox, a `melody` on deck
  A on `voice-choir-aah` or `lead`). Each channel has its own bar types and its own recovery, and the parts are
  joined into one program. The mix (the given file, or the stems' sum) gives the grid and is what the result is
  scored against.

### Sections (`structure::segment`, `song::emit`)

Each bar gets one pattern id per part. Sections are chosen by **minimum description length**:

- A section's definition costs 2.5 plus its parts' alternation periods. A part is an alternation of
  1, 2, 3, 4, 6, 8, 12, 16, 24, 32, 48 or 64 bars, or the section's length; `<a b>` restarts with every
  section, so a section with an inner period is legal BeatScript.
- Each occurrence costs an arrange word.
- A part-bar the definition does not reproduce is impossible for a render and costs 3 for other audio, charged to that
  occurrence. A section break there costs 3 as well, as much as one unreproduced part-bar, so a stray fill
  is absorbed and not made a section.
- Checkerboard novelty (half-widths 2, 4 and 8 bars) gives a small bonus to a boundary where the sound changes.
- A dynamic program finds the segmentation, with each definition's cost shared by its occurrences. A local
  search on the true cost (each distinct definition counted once) then splits, merges and shifts sections.

The program is BeatScript 2. Every bar pattern a section uses becomes a `let` (`kick_1`, `bass_2`), a silent
part-bar is `rst`, and a chord is written inline in an alternation (`<chord(am) ~>`). Sections are named
`sec_a`, `sec_b`, ...: a single letter would read as a note. The `arrange` plays them in order. One section of
one-bar parts is written in the plain form (`end at bar N`), so rung 1's answer keeps its CID. `repeat` is
not used: it copies timed lines (controls), which a recovery of notes does not have. The header comment
gives the match per section and says, for other audio, that the program approximates it.

### Scores

- **L0, L1, L2** as in section 1, when the input is a render and `--ref` gives the program.
- **Perceptual**, per section and overall, for anything (`perceptual`, level-blind, 0..1):
  - spectral: the correlation of the mean-removed log band powers;
  - onset F: within 50 ms;
  - chroma: the mean cosine of 12-bin chroma.

  With stems, each stem is also scored against the render of its own roles.
- `beatscript-round grid AUDIO [--stems DIR]` shows the grid, the bar types and the sections without rendering
  anything.
- `--render OUT.wav` writes the program's render, `--ab OUT.wav` a few bars of the original then the same bars
  of the recovery, and `--report OUT.json` the scores.

### Results (2026-12-02, local `beatscript render`, gir)

| fixture (CC0) | grid | sections recovered | match per section | L0 | L1 |
|---|---|---|---|---|---|
| `first-beat` (8 bars) | render, 124 x 8 | one loop, written in the plain form | 1.00 | **identical** | **`same_as` true**, CID = the original's `renamed_cid` |
| `examples/beatscript/multi-arrange` (14 bars: intro 2, build 2, drop 4 x 2, outro 2) | render, 124 x 14 | bars 1-2, 3-4, 5-12, 13-14, `arrange sec_a sec_b sec_c sec_a`: **boundaries and order right**, intro and outro found to be one section | 1.00, 1.00, 0.98, 1.00 | different | false: `key am` is not inferred; the drop's bass has f2 for e2 at step 14 and its fourth bar misses three notes; the build's hihat gets `vel=96` in one bar of its alternation |
| `examples/trance-138` (64 bars, structure only: `grid`) | render, 138 x 64 | 1-8, 9-16 (the same), 17-32, 33-56, 57-64 (the intro's again) | | | boundaries at 17, 33 and 57 are the program's intro / breakdown / drop / outro |
| `examples/beatscript/arrange-every-n` (100 bars, structure only) | render, 124 x 100 | 1, 2-40, 41-60, 61-64, 65-88, 89-100 | | | **open**: its passes differ by design (`~3 riff rev`, `~2 bass_* drift`, `@4 kik double`), and the 16-bar passes are not found |

The run that produced these took 13.7 minutes for first-beat (3 render processes, 400 velocity shapes tried per part where
samples judge) and 16 minutes for multi-arrange (4 processes): probes now render the track up to the bars they compare,
not 2 bars.

What was learned on the way, each from a failure:

- **The pseudo-track broke rung 1.** Laying first-beat's bars 2-8 end to end shifted their bar index, and a render with
  `vel=lo..hi` is not a loop of one bar: the hash of the bar changes the velocities (`60..90` is
  `[67, 77, 78, 89]` in bar 1 and `[71, 85, 60, 72]` in bar 2). Hence the recovery in place.
- **Section starts reset what bar-dependent parts hear.** The same parts split into sections render differently from the
  plain loop (675k of 1.02M samples differ in a 6-bar test). A recovered program with sections is not sample-identical to
  a loop even when every bar's parts are right; L0 is for the plain form.
- **A lone first bar has no tails before it**, so it clusters apart from its repeats; a four-hit gain shape from one bar
  ranks the true range 1444th of 8001. A render's first bar now joins its nearest type when it is within three
  thresholds (first-beat's bar 1 at 0.063 against 0.059).
- **The half-tempo lattice ties.** arrange-every-n's onsets covered a 62 BPM lattice 10% better than the true 124; of the
  near ties, the tracked tempo now decides.

**Other audio.** A private test track (not BeatScript, not in the repo; its tempo, length, key and content stay out of
this document; stems from demucs-rs):

| | |
|---|---|
| tempo | tracked within 0.5% of a line fit through the captain's scorer's beats |
| first downbeat | at the first bar line; the beat-phase scores were close, and the scorer's best alignment is one beat off: the bar phase is possibly rotated by a beat (open; see sections 11 and 13) |
| sections | 14, four of them repeats of earlier ones |
| match, this crate's perceptual | overall 0.51 with stems, 0.44 from the mix alone; per section 0.45 to 0.64; per stem drums 0.67, bass 0.49, other 0.34, vocals 0.15 |
| match, the captain's scorer (`score.py`, fixed version) | mix mean_S 0.446 (spectral 0.44, timbre 0.19, rhythm 0.34, harmony 0.82); the program's own section starts against the original's: boundary F1 0.48 |

That is an approximation, as the program's header says. It is far from the stop thresholds (mean_S 0.85, boundary F1
0.70, stems 0.75). The voice list is short: nothing in it sings, so a sung vocal
is matched by `voice-choir-aah` or a `lead` at best. The rhythm and harmony carry over; the timbre does not. The recovery is not tuned to
this track: the cost weights are justified on their own terms in the text above, and nothing in the crate names it.

### Open

1. multi-arrange to L1: the `key` line (a chroma key estimate would do it); bass notes judged by the spectrum where the
   history differs (render the candidate in context: the bars already recovered, then the type's bars).
2. A recovered program with sections is not the loop it came from at the sample level (section starts reset
   bar-dependent state), so L0 holds for one-loop renders only. Emitting a section at the original's section boundaries is
   what would close it.
3. Downbeat: the beat phase is chosen by low-band flux and spectral change, with a thin margin on real audio; a
   harmonic-change or bass-onset cue, or Beat This! (MIT), is the next step. (Iteration 2: a vote with a backbeat and
   a harmonic-change cue, section 11.)
4. Voices outside the short lists, polyphony beyond one triad, and the vocal.
5. Cost: a 14-bar render takes 16 minutes, and the private track with stems about as long, on 4 processes. In-process
   rendering would remove the spawn per probe; that needs a library entry point in `beatscript-cli`, an existing crate.


## 11. Sound: voices, levels, tone; and the downbeat (iteration 2)

Added 2026-12-02 (val run 27ae900d). Section 10 recovers the notes and the form; every part's sound was still a first
guess from a short list and every level the default. Measured on the private test track (recovery minus original, per
stem): the mix several dB low overall and far lower in the highs; the drums well short in the highs; the bass a
sub-bass with none of the original's upper harmonics.

### The drum stem's hats (`recover`, band weights)

The first cause was not the sound at all. On the drum stem the pursuit stopped at kick and clap with 96% of the signal
unexplained, and never proposed a hihat. `spec::band_weights` makes each band's *summed power* count as 1, but the
pursuit's error is in *squared* power, so a band counted by its peak level and the kick's bands outweighed a hat's by
20 to 30 dB. For audio that is not a render each band's summed squared power now counts as 1, times its width in
octaves (the bands are one a bin below 400 Hz, so by count the low end also outweighed the highs about four to one),
with near-silent bands floored 20 dB under the median band so that an mp3's empty top octave does not punish a
template without bound. Renders keep the old weights (rung 1's exactness is untouched). The drum stem now gives
hihats besides the kick, snare and clap; its onset F went 0.53 -> 0.59.

### Sound fit (`timbre`, `sound`)

`timbre` is the measure: the long-term average spectrum in 28 third-octave bands (31.5 Hz to 16 kHz), in dB, with
gains fitted by coordinate descent, and the decks' measured responses. `sound::fit` runs after the notes, per channel
(stem) or on the mix, the vocal stem excepted:

1. **Voices and kits from the whole list.** Every voice of `beatscript instruments` (73, less those whose name starts
   with a digit, which cannot be written) for a tonal part, every kit (6) for a drum part, plays the part's commonest
   patterns in a 4-bar excerpt. Its spectrum, times the part's occupancy, joins the other parts' with the gains that
   fit best; two passes of coordinate descent over the parts pick the best, and the best three per part (plus the
   current one) are the finalists. Only those are rendered over the whole song, judged section by section with the
   level taken out. A tonal channel costs about 72 excerpt renders per part and a handful of full renders.
2. **Velocities** where the fitted gain asks for one: a curve per part (velocities 12 to 127 against the default,
   measured, since velocity barely moves some voices: the kick ignores it, a hihat at 64 is only 0.8 dB down).
3. **Decks**: level (0..1, neutral 0.8, so at most +1.9 dB), EQ (`low`/`mid`/`high`, flat at 0.5, -24 dB at 0, +6 dB
   at 1) and one insert, a filter (`hp` 40..320 Hz, `lp` 3..12 kHz), from each deck's measured responses, fitted to
   the sum of the stems on that deck (or, from the mix alone, both decks to the mix). A control whose absence costs less
   than 0.15 dB is left out: nothing is invented.
4. **Sections**: a deck level in every section (a section's line persists past its end, so one written anywhere must
   be written everywhere) when the sections' offsets spread more than 1.5 dB.

Every stage is **verified by a render** and kept only if the long-term spectrum improves by 0.15 dB and the level-blind
spectral correlation plus onset F of `perceptual` does not fall by more than 0.01. The guard exists because the
long-term spectrum alone buys its average with the timing: on multi-arrange (rendered, recovered as other audio) the fit
asked for `kick vel=12` (4.1 -> 1.2 dB), which the guard refused (onset F 0.98 -> 0.77). `drive` was dropped from the
inserts after an ablation: on the private track `deck A: drive 0.3` bought 4 dB of long-term spectrum and cost the
captain's rhythm score 0.32 -> 0.18, a loss of transients the guard's onset F did not see.

### Downbeat (`onset::downbeat_vote`)

Section 10's downbeat was the beat phase with the most low-band flux and spectral change. It is now a vote over four
cues per phase, each as a fraction above or below the mean of the four phases, taken from stems where there are any:

- **backbeat**: snare-band (1 to 5 kHz) onsets on beats two and four of the drum stem. When it is clear (contrast 0.08)
  and at least 70% of the 16-bar passages agree, only the two phases it allows are candidates. It cannot tell beat one
  from beat three, and four on the floor says nothing;
- **kick**: low-band onsets;
- **harmonic change**: chroma (80 Hz to 2 kHz) of the bass and other stems, beat before against beat after and two
  against two: chords and bass notes change on the bar line;
- **spectral change** (section 10's cue).

Tests: `onset::tests::backbeat_and_chords_find_the_bar` (synthetic four on the floor with a clap on two and four and
chords changing per bar, at four offsets), and `tests/downbeat.rs` (ignored; renders trance-138, first-beat and
multi-arrange, cuts 0 to 3 beats plus 13 ms off the front, and requires the first downbeat within 30 ms of the
original's next bar line): **12 of 12** within 3 to 13 ms. Section 10's cue also passes those 12 (checked with its
binary), so the fixtures show no regression rather than a gain; the vote's backbeat is what decides when the low band
does not (multi-arrange's backbeat is flat, trance-138's and first-beat's are clear).

On the private track the vote keeps the phase it had before: the backbeat there is flat, the harmonic and spectral
cues favour that phase, and the recovered drums put the snare on the backbeat of that bar. The scorer's best lag in
iteration 1 (one beat) is therefore not evidence of a rotated bar by itself; see the results.

### Results (2026-12-02, gir for fixtures, valoper for the private track)

Fixtures (CC0), unchanged where they must be:

| check | before | after |
|---|---|---|
| `first_beat_round_trips` (render: L0, `same_as`, CID) | pass | **pass** (L0 identical; the sound fit and the new weights do not run on renders) |
| `multi_arrange_sections` (render: section bars, order, repeats) | pass | **pass** |
| `downbeat_after_a_cut` (new: 3 fixtures x 4 cuts) | (section 10's cue: 12/12) | **12/12**, 3 to 13 ms |
| multi-arrange as other audio (`--perceptual`), level-blind overall | 0.97 | 0.97 (sound fit: deck A level and high kept; `kick vel=12` refused by the guard) |
| trance-138 as other audio (`--perceptual`), overall | 0.60 | 0.60 (spectral 0.33 -> 0.35; kept: deck levels, a level per section, `lead vel=12`; voices and the EQ refused) |

The private test track (section 10), the captain's scorer, mix and per stem (`--orig-stems` the original's demucs
stems, `--rec-stems` the recovery's):

| | iteration 1 | iteration 2, first run | iteration 2, committed |
|---|---|---|---|
| mix mean_S | 0.446 | 0.482 | **0.487** |
| mix spec / tim / rhy / harm | 0.44 / 0.19 / 0.34 / 0.82 | 0.53 / 0.37 / 0.18 / 0.85 | 0.39 / 0.34 / **0.40** / 0.83 |
| stem drums | 0.50 | 0.54 | **0.55** |
| stem bass | 0.47 | 0.53 | **0.53** |
| stem other | 0.33 | 0.43 | 0.35 |
| program boundary F1 | 0.48 | 0.48 | 0.48 |
| best lag | one beat | half a beat | one beat |

The first run had `drive` among the inserts and a guard of 0.02; it chose `deck A: drive 0.3` and two new voices for
the other stem. An ablation of that program (each group of sound lines removed in turn)
scored: no sound lines 0.446, no deck lines 0.513, **no drive 0.519** (rhythm 0.32), no section levels 0.482. Hence
drive went and the guard tightened to 0.01; the committed run then refused the other stem's voices (its spectral
correlation plus onset F fell by 0.01), which is why the other stem gives back what the first run gained. The guard is
this crate's level-blind score, not the captain's, and it does not agree with it to 0.01.

What the committed program writes for this track: a new voice for the bass (the stem's upper harmonics are what moved
it), deck EQ on both decks, a deck level per section on both decks, and a velocity for the pad. Iteration 1's measured
shortfall in the highs is narrowed by the hats the pursuit now finds and deck A's high shelf; deck level cannot exceed
+1.9 dB, so the overall level deficit is only partly closed.

The downbeat on this track stays where it was (above). The best lag is again one beat, while the first run's was half a beat with
the same grid and notes: the lag moves with the sound lines, so it measures the drums' envelope as much as the bar
phase, and it is not taken here as evidence that the bar is rotated.

### Open (iteration 2)

1. A guard that agrees with the judge: the level-blind score refused the other stem's voices that the captain's scorer
   liked (0.33 -> 0.43), and passed a drive the scorer punished. An onset-envelope correlation per band (the scorer's
   rhythm term) is the obvious addition.
2. Deck level stops at +1.9 dB; master level is neutral at 1.0 and also capped at 1, so a quiet recovery cannot be
   brought up by the language's own vocabulary beyond that. Velocity barely moves most voices.
3. The drum stem's pursuit still leaves 87% of the signal unexplained (the kit is synthetic, the stem is not), and every
   other drum bar type reuses the first bar found.
4. The downbeat vote's backbeat is flat on this track; a learned downbeat tracker (Beat This!, MIT) remains the next
   step if the fixtures ever disagree with a listener.
5. Cost: on the private track with stems the sound fit made 244 excerpt renders and a few dozen full renders; the whole
   recovery took 16 minutes (19 under `nice 19` on a loaded host) against iteration 1's 16 without it, so most of the
   sound fit hides in the pursuit's idle processes. trance-138 as other audio: 10 to 13 minutes on gir.


## 12. Structure by stem activity; loudness across sections (iteration 3A)

Added 2026-12-03 (val run 0bf118f4). Sections of audio that is not a render were typed by the mix's bar types alone, so
passages that sound alike as a whole but differ in which stems play were one section. Measured on the private test track
(section 10), stem RMS per 4 bars, original against iteration 2's recovery: the bass was missing from passages where it
plays (the arrange reused a bass-less section, and one long section covered passages of different instrumentation),
played where it does not, the drums gated inside that long section in a pattern a 16-bar alternation did not follow,
and the loud drum sections were several dB short while the intro matched.

### Stem activity (`activity`)

Each stem's RMS per bar, in dBFS, against the stem's own loud level (its 95th-percentile bar): **off** more than 30 dB
under it, **quiet** more than 10 dB under it, **loud** otherwise. On the private track the stems separate cleanly: a
playing stem and an off one (bleed and tails) are tens of dB apart. Without stems, the same is read from four bands of the mix (below 150 Hz, 150-600 Hz, 600 Hz-4 kHz, above).

Sections are typed by a **smoothed on/off** (`held`), not the three states bar by bar: a gap of fewer than 4 bars between
playing bars is closed (a vocal phrase's breath, a fill) and a run of fewer than 2 bars is dropped (a tail). The first try
used the three raw states and cut the private track into 33 sections, most of them vocal phrases and level flicker.

### Sections that keep their stems (`structure::segment_with`)

The section search gets one column per stem besides the mix's bar type. An activity column is **fixed**: it has period 1
(it holds one value through a section) and costs nothing to write (the parts' rests write it, it is not a program line),
and a bar that differs costs a mismatch, as a part-bar the section's pattern does not reproduce. So a stem that changes
for a bar or two is absorbed, and one that changes for longer cuts the section. A band of the mix weighs a third of a
stem: a band carries several instruments and the master's automation, and a filter ramp crosses any threshold at some
bar (trance-138's intro opens its high band from -58 to -7 dB over 16 bars; at weight 1 that moved its boundary from 17
to 14 and added splits at 6 and 62).

Where a stem is off, its parts **rest** (the bar's pattern id becomes `rst`): a stem's bleed or tail can still form a bar
type, and a pattern recovered from it would play where the original is silent. Within a section, a part's per-bar gating
is the alternation the section search already writes (`<kick_1 rst rst ... kick_1>`): no new lines. `refit` now merges
definitions that come out identical on the parts (the view the sections were found on can tell them apart, the program
cannot).

### Loudness across sections (`dynamics`)

The sound fit's section levels (section 11) come from each section's long-term spectrum, a mean of dB over bands, and are
clamped at the deck's top (knob 1, +1.9 dB). When the loud sections need more, they all sit at the top with the quiet
ones, and the track loses its dynamics. The language has no gain above that (master level is capped at 1, there is no
part gain, velocity barely moves most voices; `low`/`mid`/`high` at 1 add about 6 dB but the render then clips: a drum
loop peaks at 1.000 against 0.627 at level 1).

`dynamics::fit` runs after the sound fit, per deck (the stems on it; both decks against the mix without stems): each
section's offset is the target's mean power over its playing bars against the render's, in dB (RMS, the way loud and
quiet passages differ). Each section's level becomes its current level plus its offset, and where the loudest would pass
the top, **every section comes down by the excess**, so they keep their loudness relative to each other. Kept only if a
render says the per-bar loudness contour (each bar's level against the target, the deck's overall offset taken out)
improves by 0.5 dB, the onset F does not fall by more than 0.01, and the per-section long-term spectrum (the sound fit's
own measure, level included, weighted by bars) gets no worse than 0.1 dB. RMS is ruled by the loudest bands, and a level
that matches it can move the rest of the spectrum away: on trance-138 as other audio, without the last guard, the stage
improved the contour 2.9 -> 1.0 dB and cost the captain's score 0.522 -> 0.513 (timbre 0.21 -> 0.18, its middle
sections 0.25 -> 0.17), undoing the sound fit's section levels where they were right. The crate's spectral correlation
is not a guard here: it is level-blind per band and fell where the levels came closer by every level measure.
`--no-dynamics` and `--no-activity` turn the two stages off.

### Results

CC0 fixtures (gir, release build):

| fixture | before (iteration 2) | after |
|---|---|---|
| `instrumentation` (new: drums and pad for 32 bars, a bass in bars 9-16 and 25-32), with its stems | one section of 32 bars (bar types alone) | sections 1-8, 9-16, 17-24, 25-32 as A B A B; no bass in A; with A's drums 6 dB down, recovered deck A levels 0.4 and 0.8 (6.0 dB apart, the original's 6.0) |
| `instrumentation`, the mix alone | one section | one section: four bands of the mix do not separate a sub-bass under a pad and drums (open) |
| first-beat | L0 sample identical | L0 sample identical (the exact path does not read activity) |
| multi-arrange | sections, order and repeats right | unchanged; as other audio one 14-bar section, 0.97 |
| trance-138 as other audio | 0.60 (crate); sections 1-8, 9-16, 17-32, 33-56, 57-64 | 0.60, the same sections; dynamics refused by the spectrum guard (contour 2.9 -> 1.0 dB but per-section spectrum 4.95 -> 5.54 dB); captain's scorer 0.522, boundary F1 0.545 |
| downbeat cuts | 12 of 12 | 12 of 12 |

Private test track (section 10; captain's `score.py`, the same inputs as iteration 2: `iter2/mix.wav` with its stems;
recovery stems split from the render by the same separator):

| | iteration 2 | iteration 3A |
|---|---|---|
| mix | 0.487 | **0.538** |
| spec / tim / rhy / harm | 0.39 / 0.34 / 0.40 / 0.83 | 0.55 / 0.39 / 0.37 / 0.84 |
| program boundary F1 (against the audio-novelty reference, 2 beats) | 0.48 | **0.595** |
| stem drums / bass / other / vocals | 0.55 / 0.53 / 0.35 / 0.37 | 0.56 / 0.58 / 0.44 / 0.37 |

The program has 22 sections in 19 definitions (iteration 2: 9 sections). The bass now plays and rests where its stem does,
the drums gate inside the long passage, and 38 part-bars rest where their stem is off. The
rhythm component fell 0.40 -> 0.37: the vocal stem still splits sections it should not (its phrases, smoothed, still
come and go every few bars), and every new section restarts its alternations.

Dynamics, ablated (`dynamics` without the spectrum guard, both decks kept): private track 0.538 -> 0.527 (timbre 0.39
-> 0.33), trance-138 0.522 -> 0.513. With the guard the stage keeps nothing on either track (private: both decks'
per-section spectrum 1.5 to 2 dB worse), and keeps the instrumentation fixture's 6 dB. So on
real audio the honest answer to the +1.9 dB ceiling is *not* to lower the quiet sections: the loudness contour gets
closer (by about half on each deck) but what each section sounds like gets further, and both scorers
here count the second more.

### Open

1. **The ceiling itself.** A deck cannot go over +1.9 dB, and the loud sections of the private track want several dB
   more drums. Lowering the rest costs more than it gains (above). What would help is gain the language does not have
   (a master or part gain above 1), or louder voices; that is a change to `beatscript`, not to this crate.
2. **Activity from the mix alone is weak.** Four fixed bands do not separate a sub-bass under a pad and drums (the
   instrumentation fixture is one section from its mix). A per-bar NMF on the mix, or a split before recovery, would.
3. **The vocal stem over-splits.** Smoothing with a 4-bar gap still leaves phrases that change the section every few
   bars; a vocal's presence could count for less than an instrument's, as a band does.
4. **A track's last, partial bar** is a section of its own.
## 13. A guard that agrees with the scorer; the other stem, the vocal carrier, the bass (iteration 3B)

Added 2026-12-03 (val run a863c2ac). Iteration 2's keep/refuse guard and the captain's scorer (`score.py`, a private
script beside the private data, generic, no GPL) disagreed by about 0.01: the guard passed `deck A: drive 0.3`, which
cost the scorer's rhythm term 0.32 -> 0.18, and refused the other stem's voices, which the scorer scored 0.35 -> 0.43.
On the scorer the other stem (0.35) and the vocals (0.37) were the worst stems, and every tonal stem was one bar for the
whole song.

### The scorer's terms in the crate (`perceptual::judge`)

The four terms, ported to Rust at 44.1 kHz with a 4096-point FFT and a hop of 1024 (the scorer's 2048 and 512 at
22.05 kHz: the same time and frequency resolution, nothing above 11025 Hz):

| term | what |
|---|---|
| `spec` | log-mel (64 Slaney bands, floored 80 dB under the original's loudest) correlation: half over the whole section, half the mean frame-by-frame correlation |
| `tim` | the long-term spectrum agreement `exp(-mean |dB| / 6)` of the two log-mel means: **level-aware** |
| `rhy` | correlation of onset envelopes in 20-200 Hz, 200 Hz-2 kHz and 2-11 kHz (`log1p(p / mean * 100)`, rectified difference), mean of the three |
| `harm` | mean frame-wise chroma cosine (a silent frame on either side counts 0); an 8192-point STFT chroma from 55 Hz to 4 kHz where the scorer uses a CQT |

`S` is their mean, each clipped to [0, 1]; the render is shifted by the lag (at most 0.5 s) that best aligns the summed
onset envelopes, as the scorer does, and the terms are averaged over the song's sections weighted by length (the scorer
uses its own novelty sections). `beatscript-round score ORIG REC` prints them for any two files.

Checked against `score.py` on iteration 2's renders and ablations (private track, mix, then stems):

| | score.py `mean_S` | `judge` S | score.py rhy | `judge` rhy |
|---|---|---|---|---|
| no sound lines | 0.446 | 0.425 | 0.27 | 0.27 |
| no deck lines | 0.513 | 0.509 | 0.31 | 0.32 |
| no drive | 0.519 | 0.516 | 0.32 | 0.33 |
| no section levels | 0.482 | 0.475 | 0.18 | 0.18 |
| iteration 2, committed | 0.487 | 0.476 | 0.40 | 0.41 |
| stem drums / bass / other / vocals | 0.553 / 0.533 / 0.350 / 0.375 | 0.570 / 0.536 / 0.352 / 0.382 | | |

The order is the same in every pair and the terms are within about 0.02 (`harm` runs 0.02 to 0.05 low: STFT against CQT
chroma). Unit test: `perceptual::judge::tests`.

### The guard (`sound::Guard`)

Every sound change (notes, voices, lengths, velocities, deck lines, section levels) is rendered with the parts concerned
and kept only if `S` against its target (the stem, or the mix) rises by 0.002. The long-term spectrum (`timbre`) still
proposes (finalists, deck settings, velocity curves); it no longer decides. Where several options are rendered (deck lines:
the whole set, without the insert, the levels alone, the EQ alone; velocities: all, then one at a time) the best `S` is
kept, not the first that passes. The voices: the long-term spectrum's choice is rendered first, then each part in turn
over its finalists, a render of the channel for each.

### Notes from the stems (`sound::fit_notes`, `timbre::{chroma, rank_chords, read_line}`)

Before the voices, per channel, each a candidate rendered and judged by the guard:

- **harmony**: each harmony pattern's chord from the stem's chroma over that pattern's bars (the 12 roots x triads, `7`,
  `m7`, `maj7`, the root weighted 1.25), in the part's octave and an octave up (`chord(c#m7, 4)`);
- **vox and bass**: each pattern's line read step by step: per step a harmonic sum over six harmonics (0.8 a harmonic) on
  an 8192-point zero-padded window, voiced where the step's energy is a tenth of the loudest tenth and its pitch stands
  out (2.5 times the mean salience); per step the commonest pitch class over the pattern's bars, then its commonest
  octave. Two writings: every voiced step, or only where a note starts;
- **lead**: left out altogether (the pursuit's lead on a dense stem can cost more than it explains).

### Note lengths (`sound::fit_len`)

`chord(c)` sounds for two steps (the tonal default `len=2`): measured, a `warm-pad` chord's level falls 40 dB within the
bar, and `len=16` holds it at the level it starts at (bar RMS 521 -> 4424 in the first eighth). A recovered pad was a
stab where the stem holds a chord. After the voices, each tonal part tries a few lengths (harmony 4, 8, 16; lead 1, 4;
vox 1, 4, 8; bass 1, 4, 8, 16), each rendered and judged. The length rides on the voice's text in `Song::inst`
(`strings len=16`), which `song::emit` writes after `inst=` as it is.

### Bar types of a tonal stem: reuse only what fits as well as the type's own

Section 10's rule let a later bar type reuse a bar already recovered if it fit "as well as on its own bars, give or take
15%". On a stem whose bars the bank explains at relative errors of 0.9 to 1.0 that passes every time: the bass, the other
stem and the vocals were each one bar for the whole song (iteration 2's program: `bass_1`, `lead_1`, `chord(b)`
everywhere). For audio that is not a render a type now reuses a bar only if it fits within 0.01 of the type's own
pursuit (no climb, one probe render); otherwise the type is recovered afresh (a climb of at most 4 rounds; a type of one bar
keeps the pursuit's bar). On a monophonic stem (bass, vocals) the spectral yardstick is still blind (two different bass
bars both fit at 0.99), so a bar is reused only if its notes agree with the line read off the type's bars
(`read_line`) on 12 of 16 steps, and that line is a start for the climb.

### Results

CC0 fixtures (gir, `--perceptual`): first-beat L0 sample identical, `same_as` true (test `first_beat_round_trips`);
multi-arrange overall 0.97 as before, judge S 0.923 -> 0.953 (hihat `drums-breakbeat`, deck A high 0.750 kept;
velocities refused); trance-138 overall 0.76 (the floor is 0.60), judge S 0.602 -> 0.716 over the sound fit:
the bass line read from the audio (0.602 -> 0.647), voices (0.658), the bass and pad lengths (`bass len=8`, `harmony len=16`: 0.700), deck EQ
(0.709), section levels (0.716). The downbeat test still finds every cut.

The cost: trance-138 took 44 minutes on gir where iteration 2 took 10 to 13, because ten of its 17 bar types now fit their
own pursuit better than a bar already recovered and are climbed afresh. The private track's recovery takes over an hour
at `--jobs 2`, niced.

Private test track, the captain's scorer (`score.py`, mix and demucs stems of the recovery against those of the original):

| | iteration 2 (committed) | 3B run 1 (no pitch test in reuse) | 3B run 2 (this commit) |
|---|---|---|---|
| mix S | 0.487 (spec 0.39, tim 0.34, rhy 0.40, harm 0.83) | 0.548 (spec 0.65, tim 0.37, rhy 0.31, harm 0.86) | **0.550** (spec 0.65, tim 0.36, rhy 0.33, harm 0.86) |
| drums | 0.553 | 0.562 | 0.563 |
| bass | 0.533 | 0.491 | 0.460 |
| other | 0.350 | 0.453 | **0.459** |
| vocals | 0.375 | 0.356 | 0.362 |

Run 2's guard numbers (stem alone, the crate's judge): bass 0.265 -> 0.285 and vocals 0.223 -> 0.293 against run 1, but
the scorer's bass stem falls: its bass lands a beat off (the scorer's lag, rhythm 0.06), so a line with more notes is
judged by onsets a beat out of place. The bass will not be right until the downbeat is (worker 3A).

What moved the other stem, in the guard's own numbers (stem alone, S): notes as recovered 0.368; chords from the chroma
0.379; the long-term spectrum's voices 0.408; a lead voice 0.436; a harmony voice 0.447; `harmony len=16` 0.485; `lead
len=4` 0.490. The mix's spectral term is most of the gain (0.39 -> 0.65): the pad now holds its chord through the bar.
Both iteration 2 and this run land a beat off the original by the scorer's lag search (one beat early, one beat late);
the downbeat is worker 3A's, whose run aligns at lag 0.

### Open (iteration 3B)

- **Vocals**: the carrier is a melodic voice playing the line read off the stem (`vox` with `lead`/`duo-lead`, `len=8`);
  it adds 0.02 to the stem alone and costs the scorer's vocal stem a little (0.375 -> 0.356). A sung line is a pitch
  contour with vibrato and glides, not 16 steps: per-step pitch keeps the notes but not the voice. Formant-matched voices
  (a `vox`-like timbre with vowel filtering) are what the bank lacks.
- **Bass**: the guard keeps the line read off the stem on trance-138 but refused it on the private track (relative errors
  near 1: the read line is right in pitch; a beat of phase decides it). With the pitch test in the reuse rule its bar types are recovered afresh (run 2: 15 bass patterns where
  run 1 had 10), but the scorer sees them a beat late. Recheck after 3A's downbeat lands.
- **Cost**: fresh climbs per type are the price of tonal variation; a cap of 2 rounds, or climbing only types that
  cover more than one bar, would halve trance-138's time.
- `harm` runs 0.02 to 0.05 under the scorer's (STFT against CQT chroma); a constant-Q chroma would remove it.

## 14. The rhythm of the tonal parts: onsets, rests and holds from the stems (iteration 4)

Added 2026-12-03 (val run ca9be4a5). After iteration 3 a tonal part's notes came from the stem (section 13), but not
its rhythm: a pursuit's bar, or a line read off the stem step by step, writes a note on every step where the stem is
voiced. The scorer's `rhy` term is the correlation of onset envelopes, and on the private track it was 0.09 for the
bass stem and 0.14 for the other stem, where the drums reached 0.55.

### What the language gives (no change to it)

A tonal part's rhythm is three things in BeatScript 2, all already there: the steps that start a note (a note or `~`),
a hold (`a2^`: a slide with no `glide=` holds the note to the next onset; the compiler sets its length to the distance to
the next note, clamped to 1..16, and the last note of the bar runs to its end), and one `len=` per part for the notes
that are not held. `chord(am)^` holds a chord the same way. (`c2~3` is an elongation: it rests; it does not hold.)

### Onsets and sustain per step (`rhythm::step_env`)

Over the stem, per 16th step on the grid (a 2048-point window, a hop of 512):

- **onset**: in the scorer's three bands (20-200 Hz, 200 Hz-2 kHz, 2-11 kHz) the rectified rise of log power, each band
  scaled by its mean rise and weighted by the square root of its share of the power; a step's onset is the largest
  within 30 ms of its start;
- **level**: the mean power from 30 Hz to 5 kHz over the last two thirds of the step, in dB.

### A plan per bar type (`rhythm::plan`)

For each pattern (a bar type of the part) over the bars it plays, and a threshold (a share of the strongest onset:
0.15, 0.3, 0.5, 0.7):

- the onset is taken against its lower quartile over the 16 steps (a pad's modulation lifts every step alike; that is
  not an onset), and a step starts a note where it reaches the share of the strongest and a floor of 0.15 of the
  part's loud onsets (the 90th percentile over all its bars);
- a pattern whose onsets are flat (the contrast under a fifth of the raw onset) is held or silent as a whole: every step
  on, if it is as loud as half the loud onset, else none;
- a note holds while the level falls by no more than 6 dB from step to step (the median over the bars) and 30 dB from
  its first step, up to the next onset; a note that holds to the next is written with `^`, the others are short, and
  the part's `len=` is the weighted median of their holds.

The pitches come from the line read off the stem (section 13) over the note's span, else from the nearest note the part
already plays; a harmony keeps its chord and is written with the new onsets and holds (`chord(am)^ ~ ~ ~ chord(am) ~`).

### The fit (`sound::fit_rhythm`), guarded

Per stem with tonal parts and no drum parts, harmony before lead, each part's four plans are written and rendered
with the channel's parts (jobs in parallel) and judged against the stem (`sound::Guard`, the scorer's terms). Then each
pattern takes the threshold that scores best on its own bars (`Guard::score_bars`, a gain of 0.005), and that mixed
choice is rendered too. The best of them that raises `S` by the guard's 0.002 is kept. The mix is judged at the end of
the fit, as before. Two cases:

- **two roles on one stem** (pad and riff on the other stem): onsets cannot be split between them, since the riff's
  notes fall between the pad's. The harmony is fitted first; a lead that the notes stage left out comes back in
  ("back in") with its own candidate rhythms, the pad holding and the riff retriggering, kept only if the render
  confirms it. A lead over a pad is written without holds (the stem's level is held by the pad, not by the lead), and its
  `len=` is left to the length fit;
- **order**: run first in a channel's fit (right after the notes), the stage moved the voices, lengths and velocities
  that follow it to another optimum, and on the private track the mix's `tim` fell. It now runs last, on the voices,
  lengths and velocities already chosen.

The guard's lag is now 4 frames (0.09 s), not the scorer's 0.5 s: the grid is known, and a rhythm a step or a beat late
must not be aligned away (`sound::GUARD_LAG`). `--no-rhythm` turns the stage off.

### A CC0 fixture: `rests-and-holds`

`fixtures/rests-and-holds.beatscript` (CC0, 124 BPM, 16 bars): a `sub-bass` with rests and held notes (5 notes a bar,
three held), a `warm-pad` holding two chords a bar, and a `bright-pluck` riff between them, over kick and eighth-note
hats. The ignored test `tests/rests_and_holds.rs` renders it with stems (drums; bass; pad and riff), recovers it as
audio that is not a render, and checks that the bass starts its notes on the original's steps (onset F at least 0.8 on
the bar it plays most) and holds a note with `^`. Result: F 1.00, steps `[0, 3, 6, 8, 14]` against the truth in the
recovered grid's frame (the grid's first downbeat lands two beats into the original's bar; the test turns the truth by
it).

Recovered with and without the stage (gir, the crate's judge):

| | `--no-rhythm` | rhythm |
|---|---|---|
| mix S | 0.599 (rhy 0.36) | **0.674** (rhy 0.66) |
| bass stem | 0.899 (rhy 0.80) | **0.929** (rhy 0.82) |
| other stem | 0.511 | 0.511 |
| drums stem | 0.961 | 0.961 |
| time (bar types and notes; sound fit) | 142 s; 119 s | 142 s; 139 s |

On the bass the uniform plans at 0.15 and 0.3 are kept (5 notes a bar, `c3^ ~ ~ e1 ~ ~ g2 ~ a2^ ~ ~ ~ ~ ~ a2^ ~`).
On the other stem every candidate was refused: the lead is left out, and the chord with the voice and length already
chosen scores better than any retriggered one. With the stage run first (an earlier version, on the fixture's first
version with offbeat hats), the riff came back in (other 0.463 -> 0.622) and the mix reached 0.826; on the private track
that order cost the mix (below), so the stage runs last.

### Cost

The rhythm stage takes seconds on the fixture (4 s bass, 9 to 17 s other) and a few minutes on the private track (about
1 minute for the bass, 2.5 for the other stem). The fresh climb's cap (section 13, 4 rounds) is now a knob,
`BEATSCRIPT_ROUND_FRESH_ROUNDS`; on trance-138 (gir):

| cap | overall | judge mix S | bar types and notes | sound fit |
|---|---|---|---|---|
| 4 (default) | 0.762 | 0.716 | 2108 s | 416 s |
| 3 | 0.769 | 0.713 | 1419 s | 499 s |
| 2 | 0.748 | 0.704 | 1253 s | 624 s |

A cap of 3 saves a third of the notes stage and holds the fixture's floor, but costs the judge 0.003; the default stays
4 (gir's load varies between runs, so the times are a guide, not a measurement). trance-138 is recovered from its mix
alone, so the rhythm stage does not run on it; its overall 0.762 and judge 0.716 are iteration 3's, unchanged by the
guard's shorter lag. On the private track the rhythm stage adds a few minutes to a recovery of about an hour at `--jobs 2`, niced
(iteration 3: a little less).

### Results on the private track (aggregates only)

The captain's scorer (`score.py`, the mix and the demucs stems of the recovery against those of the original), at its
default lag (0.5 s) and at `--max-lag 0.1`:

| | iteration 3 (merged) | run 1: the stage first | run 2: the stage last (this commit) |
|---|---|---|---|
| mix S, lag 0.5 | 0.626 (spec 0.66, tim 0.58, rhy 0.40, harm 0.87) | 0.602 (spec 0.66, tim 0.37, rhy **0.50**, harm 0.87) | 0.624 (spec 0.67, tim 0.57, rhy 0.40, harm 0.86) |
| mix S, lag 0.1 | 0.640 (rhy 0.43) | 0.602 (rhy 0.50) | 0.635 (rhy 0.42) |
| drums S (rhy) | 0.571 (0.55) | 0.565 (0.55) | 0.570 (0.55) |
| bass S (rhy) | 0.558 (0.09) | **0.575 (0.18)** | 0.548 (0.09) |
| other S (rhy) | 0.526 (0.14) | 0.518 (**0.35**) | **0.539** (0.16) |
| vocals S (rhy), lag 0.5 / 0.1 | 0.388 (0.05) / 0.384 (0.02) | 0.360 (0.04) / 0.361 (0.04) | 0.377 (0.05) / 0.383 (0.07) |

The crate's judge (stems alone, the guard's numbers): iteration 3 -> run 2, mix 0.611 -> 0.613, other 0.509 -> 0.537
(rhy 0.13 -> 0.18; the lead takes its own threshold in 13 of 16 patterns, the harmony in 2 of 7), vocals 0.267 -> 0.268;
the bass's candidates are all refused (S 0.361 -> 0.316 to 0.343), and drums and bass are as before (the scorer's bass
moves 0.010 with the demucs split of a mix whose other parts changed).

Run 1 is the case for the rhythm: with the stage first, the scorer's rhythm term rises on the mix (0.40 -> 0.50), the
bass (0.09 -> 0.18) and the other stem (0.14 -> 0.35), and the bass stem rises (0.558 -> 0.575). But the stages after it
(voices, lengths, velocities, deck and section levels) then settle on another optimum: the other stem keeps its chord
retriggered and held, refuses the length and velocity fits that iteration 3 kept, and the long-term
spectrum falls (`tim` 0.58 -> 0.37). Ablations of run 1's program (writing the lead without holds; no section levels on
deck B) did not bring `tim` back, so it is the order, not one line. Run 2 keeps `tim` but most of the rhythm is refused
once the voice and length are fitted: a held, quieter chord scores higher than a retriggered one in its voice.

### Open (iteration 4)

- **The rhythm and the sound together** (done in iteration 6, section 16): the guard is greedy, stage by stage, and the order decides. The rhythm's gain
  (run 1) and the timbre (run 2) need a joint step: after the rhythm is kept, refit the voice, length and velocity of the
  parts it changed (or try each rhythm candidate with the voice's finalists), and keep the pair only if the stem and the
  mix rise. Each candidate is judged against its stem; the mix is judged only at the end of the fit (a mix render per
  candidate costs a render of the whole song per candidate and channel).
- **Bass** (done in section 16: a pair is kept, scorer `rhy` 0.09 -> 0.18): the bass's rhythm is refused once its voice is chosen (`rhy` 0.09 on the scorer). With the stage first it
  was kept and doubled `rhy`; the joint step above is for it too.
- **Two roles on one stem**: the lead comes back in on the fixture only with the stage first; with it last the pad's
  fitted voice and length already explain the stem. Separating a pad from a riff by onsets is not possible when they
  interleave; a harmonic split (the chord's partials against the line's) is what is missing.
- **Grid on offbeat hats**: with open hats on the offbeats only, the beat tracker locked half a beat off (first downbeat
  1.691 s); the fixture now has eighth-note hats, and the test turns its truth by the recovered first downbeat (two
  beats into the original's bar).
- **A mix without stems** gets no rhythm stage (it needs a stem per tonal role).

## 15. A tempo map: bars on the source's own beats (iteration 5)

Until iteration 4 the grid was one tempo and one first downbeat for the whole track (section 10). External audio may
drift, speed up or change tempo, and a single number then puts every later bar line in the wrong place. Iteration 5
makes the grid a **tempo map**: per-beat times, a piecewise tempo curve fitted to them, and bars, downbeats and the
16 steps of each bar laid on the curve. A steady source must still come out as one tempo, and a render must still
take the exact path of rung 1.

### Per-beat times

- **A beats file** (`--beats FILE`, for `recover` and `grid`): one beat time in seconds per line. A downbeat is marked
  by a second column `1`, or by a sibling file (`X.beats.txt` -> `X.downbeats.txt`, or `FILE.downbeats`) whose times are
  matched to the nearest beat within 70 ms. The intended source is **Beat This!** (MIT), run outside the crate as the
  stems are: no model weights are vendored, and the crate has no Python.
- **Without one**, the crate's own tracker gives per-beat times: dynamic programming over the onset envelope (the
  classic Ellis tracker, tightness 100) at the period section 10's tempo estimate finds, refined to a fraction of a
  frame, each beat weighted by its onset strength.

### From beats to a map

1. **Indices.** Each beat gets an integer beat index by a lattice that follows the local period (a line through the
   last eight beats that fit): a beat more than a quarter of a beat off the lattice is an outlier and kept out of the
   fit (a tracker's half-beat flip, a stray onset), and of two beats on one index the one on the lattice (else the
   stronger) is kept. Continuity of the
   index is what lets a flip in the middle of a track leave the bars after it where they were.
2. **The bar phase** is voted over the whole track, not read off the first downbeat: a beats file's downbeats are
   counted per beat index modulo 4. When the runner-up phase is two beats away and has at least 80% of the votes (a
   tracker that marks a downbeat every two beats), the file cannot decide, and section 11's audio vote (backbeat, kick,
   harmonic and spectral change) chooses between the phases the file allows. Without a beats file the audio votes alone.
3. **The curve.** Seconds as a function of bars is fitted piecewise, with the two shapes extension F3 writes: a
   constant tempo, and a tempo linear in beats (`tempo A -> B over K bars`; its time is the closed-form integral
   `60 L/(B-A) ln(1 + (B-A)u/(A L))`). A span is split (each side at least two bars) only while the simpler model
   misses; a model is accepted when the largest |median of 16 consecutive residuals| (four bars) stays under **20 ms**,
   so jitter, a few weak beats at a fade or a passage without onsets (windows whose mean weight is under one half are
   not counted) never become a curve. Neighbouring pieces that agree are merged; then all pieces are fitted jointly on
   the exact integral (Gauss-Newton, Huber-like weights at 10 ms), each boundary is moved up to two bars either way if
   the joint error falls, and tempos are snapped to whole numbers (else two decimals) when the snap moves no bar line
   more than 10 ms, the origin refitted after.
4. **A continuous curve is preferred.** If the map has a ramp, the same pieces are fitted again with the curve held
   continuous at each ramp's ends (the ramp starts on the tempo before it and ends on the tempo after it; two
   constants may still meet with a step), the boundaries searched together, two bars either way; if that fit stays
   within the 20 ms of step 3 it is kept. Fewer numbers, and the few late beats a tracker reports near a ramp's end no
   longer bend the ramp's ends away from the tempos either side (Beat This!'s beats of the ramp fixture, on 20 ms
   frames, otherwise gave `120.23 -> 130.23 over 7 bars` and a step to 132, 1.0% off, with a smaller residual than the
   truth's).
5. **One tempo stays one tempo.** A map that never moves a bar line more than 20 ms from the best single tempo is
   that tempo, whatever its pieces: the 16-beat window catches a passage where a tracker sits a little late (on the
   private test track, Beat This!'s beats pass the 20 ms against one tempo in a single short passage, and a whole-track
   ramp too gentle to move any bar line 20 ms hid it; that ramp would have warped every bar for nothing). If the map is constant, nothing below changes: without a beats file the grid is
   exactly section 10's and section 11's (tracker tempo, voted downbeat), so no steady recovery regresses. With a
   beats file, the file decides that the tempo is one and which beat starts a bar, and the bars are laid on the crate's
   tracker's beats when the two agree (the same tempo within 0.2%, the file's first downbeat within an eighth of a beat
   of a tracker beat): the tracker's beats sit on the onsets the analysis reads, to the sample, while Beat This!
   reports beats on 20 ms frames. On the private test track the file's grid as it is (the same bars, a small fraction
   of a step from the tracker's) cost the crate's judge 0.613 -> 0.569 on the mix (drums 0.526 -> 0.456); on the tracker's beats
   the grid is iteration 4's. When the two disagree (a tracker on the off-beats), the file's grid stands. A map that
   moves is never treated as a render at one tempo.

### Analysis on a steady grid, a program on the curve

When the map moves, every channel and the mix are **warped to a steady grid** at the map's mean tempo before analysis:
step by step (a 16th of a bar), each step's audio is shifted by a whole number of frames so that its start lands on the
steady step, and neighbouring steps are joined with a raised-cosine crossfade of 96 frames that ends before the next
step's own onset. Pitch is untouched (no resampling) and every onset stays where the map says it is in its bar. Bar
types, notes, sound, sections and rhythm then run unchanged on the warped audio; the scores compare the recovery with
the original audio, not the warped one, bar by bar through both maps.

The program says the map with F3's lines (top level, before the decks):

```
tempo 120
at bar 8: tempo 120 -> 132 over 8 bars
```

and the report JSON records it (`tempo_map`: constant or not, the origin, the bars, the pieces, the F3 lines, the
source of the beats, how many, the outliers, the residual rms and the largest smoothed residual). The program is checked to
parse and its length through its map is compared with the map's (the largest bar-line difference is logged).

`beatscript render` plays a program with a tempo curve at its first tempo (section 6), so it cannot be the forward
model for one. A program whose tempo moves is rendered in process by the desktop's offline render
(`djhost::beatscript_render::arrangement_bars` played by `render_arrangement`, cut to the program's length through its
map), which follows the curve; every other program still goes through `beatscript render`, as before. No other crate
changed.

### CC0 fixtures and tests

`fixtures/tempo-ramp.beatscript` (120 for 8 bars, a ramp to 132 over 8 bars, 132 to bar 32) and
`fixtures/tempo-step.beatscript` (124, then 130 from bar 12, 24 bars) are rendered on the curve and recovered from
their mix as audio that is not a render (`tests/tempo_map.rs`):

| fixture | truth | recovered map (crate's tracker, from the mix) | worst tempo error (per beat) | worst bar line |
|---|---|---|---|---|
| tempo-ramp | 120; bar 8: 120 -> 132 over 8 bars; 32 bars | 120; bar 8: 120 -> 132 over 8 bars (3 pieces) | 0.000% | 5.7 ms |
| tempo-step | 124; bar 12: 130; 24 bars | 124; bar 12: 130 (2 pieces) | 0.000% | 1.8 ms |

The bar 0 of both is found by the audio vote on the warped mix; the residual rms of the beats about the map is 2.2 ms
and 1.5 ms. The F3 lines each writes make a program that checks and is as long as the map to the millisecond (60.34 s
and 45.38 s). Before the vote, the step's first fit (bar phase not yet known) put its pieces at 124.09 and 130.10: the
lattice was a beat off the bar lines, so the step fell inside a bar; with the phase voted, the fit is exact. On the unit
test's synthetic ramp (with jitter), the recursive split first ended the ramp a bar early (0.57% off at bar 15);
moving each boundary to where the joint error is least fixed it.

`steady_renders_have_one_tempo`: first-beat, multi-arrange, trance-138, instrumentation, rests-and-holds and
offbeat-hats come out as one tempo, with no warp, both as renders and as other audio. `first_beat_round_trips` stays
L0 sample-identical; `downbeat_after_a_cut` stays 12 of 12.

With the beats Beat This! wrote for the renders (`fixtures/beats/`, `a_beats_file_puts_the_bars_on_the_beats`):

| fixture | crate's tracker | Beat This!'s beats file |
|---|---|---|
| offbeat-hats (open hats on the off-beats only) | 124, first downbeat 246 ms off a bar line (half a beat: it tracks the hats) | 124, first downbeat 8 ms off a bar line |
| rests-and-holds (its tracker's beats right, its bars a beat off) | 124, first downbeat 486 ms off a bar line (three beats into a bar) | 124 on the tracker's beats, first downbeat on the bar line (0 ms) |
| tempo-ramp | exact, bar lines within 5.7 ms | exact (120; bar 8: 120 -> 132 over 8 bars), bar lines within 11.5 ms, residual rms 8.0 ms |
| tempo-step | exact, bar lines within 1.8 ms | exact (124; bar 12: 130), bar lines within 2.5 ms, residual rms 10.2 ms |

Beat This! reports beats on 20 ms frames, so its residuals are larger than the crate's tracker's on a render; its
gain is the bar phase (rests-and-holds) and audio like offbeat-hats, where the onsets are not on the beats.

A whole recovery of the ramp from its mix (`a_ramp_round_trips_on_its_map`, about 3 minutes on gir) writes
`tempo 120` / `at bar 8: tempo 120 -> 132 over 8 bars`, checks, and its program's bar lines are within 0.0 ms of the
map's; the judge's mix S is 0.899 (spec 0.94, tim 0.83, rhy 0.93, harm 0.90), the per-section match 0.87.

All acceptance tests on gir with this commit: `first_beat_round_trips` (L0 sample-identical), `downbeat_after_a_cut`
(12 of 12, the largest error 13 ms), `multi_arrange_sections`, `sections_follow_the_stems`,
`tonal_rhythm_follows_the_stems` (mix S 0.674, bass onset F 1.00, as in iteration 4) and the four of
`tests/tempo_map.rs`.

### Results on the private track (aggregates only)

With the captain's Beat This! beats file (`--beats`), the map comes out **constant** (one tempo, the bar phase voted
by the file's downbeats, which agree with the audio's vote), and the bars on the tracker's beats are iteration 4's grid
to the sample. The recovered program and its render are byte-identical to iteration 4's (iteration 4 merged, re-run by
the captain), so the scores are unchanged:

| | iteration 4 (merged) | iteration 5 run 1: the file's grid as it is | iteration 5 run 2 (this commit) |
|---|---|---|---|
| map | one tempo | one tempo | one tempo |
| captain's scorer, mix S, lag 0.5 / 0.1 | 0.624 / 0.635 | not scored | 0.624 / 0.635 |
| drums / bass / other S | 0.570 / 0.548 / 0.539 | not scored | 0.570 / 0.548 / 0.539 |
| vocals S, lag 0.5 / 0.1 | 0.377 / 0.383 | not scored | 0.377 / 0.383 |
| crate's judge: mix / drums / bass / other / vocals | 0.613 / 0.526 / 0.363 / 0.537 / 0.268 | 0.569 / 0.456 / 0.361 / 0.509 / 0.228 | 0.613 / 0.526 / 0.363 / 0.537 / 0.268 |

Run 1 (before the rule of step 5 that lays a constant file's bars on the tracker's beats) is what that rule is for: the
same bars a fraction of a step later cost the crate's judge 0.044 on the mix, most of it in the timbre of the drums
and the other stem (the sound fit chooses differently on a grid that sits off the onsets). Before that, a first fit
of the same file was a whole-track ramp too gentle to move a bar line 20 ms, which the rule of step 5 (a map within
20 ms of one tempo is one tempo) now refuses. A recovery takes about an hour at `--jobs 2`, niced, as iteration 4's;
the map adds seconds. The track has no drift for the map to find, so iteration 5 cannot raise its score: what it
shows is that the map costs this track nothing.

### Open (iteration 5)

- **A tempo curve inside sections.** The F3 lines are written at the top level, before the decks; a recovered song with
  sections and an arrange plays them over the whole arrangement (checked on the ramp fixture, whose recovery is one
  section). A curve that belongs to one section (a ramp in a build that repeats) is not yet written per section.
- **The warp is step-synchronous.** It moves each sixteenth by whole frames and crossfades the joins: right for
  percussive and plucked parts, audible on a held pad across a strong ramp. A phase vocoder per bar (or rendering the
  candidates on the curve instead of warping the source) is the cleaner forward model when the curve is steep.
- **Beat This! is run by hand.** `bt_beats.py` writes the files the crate reads; a recovery does not call it. Its beats
  sit on 20 ms frames, which is fine for the map (the fit averages them) but is the floor of its bar lines.
- **The length-based render grid** picks 186 bpm x 24 bars for `rests-and-holds` (onset contrast at 1.5 times the
  tempo), so that fixture is never treated as an exact render; this predates iteration 5 (the tracker's 124 then
  wins) and is left as it is.
- **A swung or rubato source** (a human player) has beats that are not on a smooth curve at all; the 20 ms rule keeps
  it at one tempo where it should perhaps follow each bar. Not tested: every fixture here is a render.

## 16. The rhythm and the sound together (iteration 6)

Added 2026-12-03 (val run 402eb4bc). Section 14 left the fit greedy, stage by stage, with the order deciding: with the
rhythm stage first, the scorer's rhythm term rose on the private track (mix 0.40 -> 0.50, bass 0.09 -> 0.18, other
0.14 -> 0.35) but the long-term spectrum fell (mix `tim` 0.58 -> 0.37); with it last, `tim` held and most rhythm
candidates were refused.

### Why `tim` fell when the rhythm came first

Section 14's ablations showed it was the order, not one line. Comparing iteration 4's two runs part by part and band by
band (each demucs stem of the recovery against the original's, in nine octave bands over the scorer's own sections, and
the two runs' logs stage by stage) shows the mechanism:

- **The mix lost its top, not its rhythm parts' levels.** Run 1's mix sits several dB further under the original than
  run 2's in the upper bands in most of the scorer's sections (in the low bands the two are alike); the mel bands the `tim` term
  averages are mostly up there, so the term collapsed in the sections where the tonal stems carry the top. Per stem,
  the other stem's upper bands moved most, then the bass stem; the drums were the same in both runs.
- **The voice finalists are pruned on the notes as they stand.** The voice stage first ranks every voice on an excerpt
  of the part's current bars and keeps three finalists. With the rhythm first, those bars were the plan's short,
  retriggered notes. On both the bass and the lead, the voice that carried the stem's top (the one run 2 kept) fell
  out of the finalists, and a duller one was kept.
- **A part written all in holds cannot be given a length.** The rhythm wrote the harmony's chords held to the next
  onset (`^`). A held note ignores `len=`, so the length fit iteration 3 kept rendered the same `S` at every length and
  could not act. The velocity stage's proposal for that louder, held chord went too far down, cost the
  spectral and chroma terms, and was refused too.

So "refit after the rhythm" is not enough by itself: the refit has to try voices pruned on the notes before the
rhythm, and the length has to be free to act. `refit_part` does both.

### The joint step (`sound::refit_part`)

The order of section 14 stays (voices, lengths and velocities, then the rhythm last), so `tim` keeps what those
stages found. Then, per tonal part (bass first, then the other stem's harmony and lead, then the vocal carrier):

1. The rhythm stage renders its candidates as before (four thresholds and the per-pattern mix), each against the stem.
2. The best two by raw `S` (within 0.03 of the part as it is; two thresholds that write the same notes count once)
   are refitted, a few renders of the channel at each turn, the best `S` kept at every turn:
   - **voice**: the voice stage's finalists, pruned on the notes *before* the rhythm (they keep the bright voices);
   - **length**: every note written short (no `^`) at each of the role's lengths (the length fit's own list), so that
     `len=` decides how long a retriggered chord sounds, against the holds as the plan writes them;
   - **velocity** (`vel_steps`): about -6, -3 and +3 dB from where the part's velocity puts it, read off the velocity
     curve the velocity stage measured. A retriggered or held part carries more or less energy than the part that
     stage leveled.
3. The best of all (the rhythm alone, or a refitted pair) is kept if it raises the stem's `S` by the guard's 0.002. A
   pair must also beat the rhythm alone.
4. **The mix decides at the end.** After the last channel, before the deck and section stages, the song with every
   kept pair is rendered whole and judged against the mix. It is compared with the same song where each such part is
   as the rhythm stage alone would have left it. The set is kept only if the mix's `S` rises by 0.002. Each channel's
   pairs alone, and each pair alone where a channel has several, are rendered too, and the best that passes is kept.
   If none passes, every pair goes back. That is one render of the whole song per option, not one per candidate.

The mix check is not a formality. On `rests-and-holds` the joint step found a harmony pair that raised the other
stem's `S` (0.515 -> 0.519) by trading its `tim` (0.28 -> 0.15) for spectral correlation, and the mix refused it
(0.669 -> 0.616, `tim` 0.40 -> 0.26). A stem's judge can pass a voice the mix, where the parts' levels meet, does not
forgive.

Cost: at most 5 + 2 x 10 renders of the channel per part, plus a few renders of the whole song at the end.
`--no-joint` turns the step off (the rhythm stage alone, as in iteration 4).

### CC0 fixtures (gir, the crate's judge, mix S)

| fixture | before (iteration 5) | after | program |
|---|---|---|---|
| `rests-and-holds` (with stems) | 0.674 | 0.674 | identical: a harmony pair kept on its stem and refused on the mix |
| `instrumentation` (with stems) | 1.000 | 1.000 | identical |
| `multi-arrange` | 0.953 | 0.953 | identical (from the mix: no rhythm stage) |
| `trance-138` | 0.716 | 0.716 | identical (from the mix) |
| `tempo-ramp` | 0.899 | 0.899 | identical (from the mix) |
| `offbeat-hats` (Beat This!'s beats) | 0.753 | 0.753 | identical (from the mix) |

The step runs only where the rhythm stage does, on a stem with tonal parts and no drums. Of the fixtures, only
`rests-and-holds` and `instrumentation` have stems. Their sound fit took 222 -> 362 s and 248 -> 339 s on a loaded gir
(about 15 load on 8 cores during the runs; the base and the new set ran side by side). On `rests-and-holds` the bass
pairs were refitted and found nothing better (the read rhythm with the bass as it is stays best, 0.936 on the stem),
and the harmony pair was refused on the mix, as above.

All tests on gir with this commit: the unit tests (52, among them the joint step's voice swap, velocity steps,
holds written short and a role's revert), `first_beat_round_trips` (L0 sample-identical), `downbeat_after_a_cut` (12 of
12), `multi_arrange_sections`, `sections_follow_the_stems`, `tonal_rhythm_follows_the_stems` (mix S 0.674, bass onset F
1.00) and the four of `tests/tempo_map.rs` (the ramp's round trip at mix S 0.899).

### Results on the private track (aggregates only)

The captain's scorer (`score.py`, the mix and the demucs stems of the recovery against those of the original), against
iteration 5 (= iteration 4 merged), with the captain's Beat This! beats file:

| | iteration 5 | iteration 6 |
|---|---|---|
| mix S, lag 0.1 | 0.635 (spec 0.68, tim 0.57, rhy 0.42, harm 0.88) | **0.641** (spec 0.66, tim 0.57, rhy **0.46**, harm 0.88) |
| mix S, lag 0.5 | 0.624 (spec 0.67, tim 0.57, rhy 0.40, harm 0.86) | 0.625 (spec 0.64, tim 0.57, rhy 0.43, harm 0.86) |
| drums S (rhy) | 0.570 (0.55) | 0.569 (0.55) |
| bass S (rhy) | 0.548 (0.09) | **0.572 (0.18)**, tim 0.73 -> 0.76 |
| other S (rhy) | 0.539 (0.16) | **0.559 (0.26)**, tim 0.53 -> 0.55 |
| vocals S, lag 0.5 / 0.1 | 0.377 / 0.383 | 0.367 / 0.375 |
| crate's judge: mix / drums / bass / other / vocals | 0.613 / 0.526 / 0.363 / 0.537 / 0.268 | 0.614 / 0.526 / 0.363 / 0.546 / 0.273 |

The rhythm and the timbre now rise together on both tonal stems. The bass keeps a rhythm (its scorer `rhy` doubles,
as in iteration 4's run 1) with a voice from its finalists and a velocity matched again. The other stem's harmony is
retriggered at the stem's onsets, written short at the longest length, in a brighter voice. The mix's `tim` holds at
0.57, where run 1 of iteration 4 had 0.37. The crate's mix judge passed the set by 0.002 (each channel's pairs alone
held it level).

The mix gains 0.006 at lag 0.1 and 0.001 at the default lag, short of the 0.02 the stop rule asks for. Its rhythm
term rises (0.42 -> 0.46) and its spectral term falls (0.68 -> 0.66). An ablation of the program decides between them:
the harmony back in its earlier voice, with the new rhythm, brings `spec` back to 0.69-0.70 and loses more rhythm
(0.42), mix 0.635-0.638. The pair as kept is the best of the three. The drums stem (spec 0.38, tim 0.42) is now the
weakest part of the mix and the step does not touch it.

Time: the private recovery took 4029 s (iteration 4's two runs: 3282 and 3339 s). The rhythm stage went from 70 / 180 / 69 s
(bass / other / vocals) to 222 / 584 / 210 s, and the whole sound fit from 1727 to 2408 s, at `--jobs 2`, niced, under
the lock. That run's build refitted two thresholds that wrote the same notes twice; the commit dedupes them. A second
run with the commit's build wrote the same program and a byte-identical render in 3999 s (sound fit 2390 s): the
dedupe barely moves the time, which is the refits' renders of the channel. Exit 1 on both is the usual "not a render"
code (only a sample-identical recovery exits 0).

### Open (iteration 6)

- **The mix's 0.02.** Both tonal stems rose about 0.02, but the mix only 0.006. What is left is mostly the drums stem
  (spectral 0.38, long-term spectrum 0.42 on the scorer), which no stage here refits, and the vocals. The next
  ranked items in the order at the top of this document (transcription candidates for the stems, drum
  transcription) aim there.
- **A stem's judge and the mix's.** A pair can raise its stem's `S` by trading `tim` for spectral correlation, and the
  mix then refuses it (`rests-and-holds`). The mix judge catches it at the end, but only a set at a time, so a refused
  set also loses its good pairs unless they are on another channel or a channel has several. A per-pair mix render
  would cost a whole-song render per kept pair; at most a handful a song.
- **Two roles on one stem** (section 14) is still open: on the private track the lead's rhythm is kept by the rhythm
  stage alone, and its refits found nothing better.
- **The voice step is a short list.** The joint step tries the voice stage's finalists only (three and the part's own).
  A voice outside them that suits the new rhythm is never rendered; widening it costs ten renders a voice and part.
