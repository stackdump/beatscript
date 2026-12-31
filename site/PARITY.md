# Engine vs stream: what differs, and why

beatscript.app plays a program two ways (`pickSource`, `web/js/app.js`): the **stream** is `GET /api/render/<cid>`, which
pipes `beatscript render` (`crates/beatscript-cli/src/render.rs`); the **engine** is `web/js/engine.js` +
`web/js/engine-calls.js` driving djrust's wasm facade in an AudioWorklet. On auto, a program that is **loaded** (opened,
composed) plays on the stream, and an **edit** (Cmd+Enter) plays on the engine. So the first listen of a composed track
is the stream, and the next one, after any edit, is the engine. That switch is where the difference is heard.

The harness is `site/test/parity/` (`make parity`; its README says how it works). This report is from its runs on
2026-11-19: the engine repo `b22bb96` (main) built on the ops host for the repros, then the full corpus on the build Mac with
the engine repo `val/parity-c8ae6943` (main plus the loop fix) and with the deployed wasm (`4444a54`).

**The reference is `beatscript`'s render** (Matt: the stream sounds right). Every difference below is the engine straying from the
render, ranked by how far (the mean score, under Corpus). In practice almost every difference is a control line the
engine plays and the render does not: a filter, reverb, level or EQ line, `kit=` / `sound=`, or a tempo curve. Moving
the engine toward the render for those means **dropping** them from the engine. The other way to close the gap is to
render them in `beatscript` ("Not fixed", 1-3), which changes the reference. Which way to go is Matt's call, so neither is done
here. Two differences were the render's own bug or a shared one, not the engine's: `end after SECTION` (fixed in `beatscript`)
and a silent outro in `assert.beatscript` (both sides).

## The auto master (2026-12-30, render version r9)

A program that sets no master of its own starts, on both sides, with the same call (`djlive::compile::Compiled::auto_master_call`):
the engine's own stage (`djrust::fx::master_auto`), so the page, the page's own render and the stream are mastered by the same
code with the same settings. The runtime makes the call on the page and on a phone; `beatscript render` makes it before the first
frame. What is added after the master bus is not mastered on either side: the Wheel's voice and a page's spoken samples.
`docs/beatscript/auto-master.md` has the list of paths. Since r10 (2026-12-31) a program whose only master line is a tone
(`master: tilt`) has it too, decided in the same one place.

## The master's EQ (2026-12-31)

`master: low +3db`, `mid` and `high` are a stage of the master bus (djrust `fx::master_eq`), so the live engine, the browser's render,
the server's render, the CLI and the booth's engine run the same code on the same params (`mixer {master_low, master_mid, master_high}`).
`site/test/parity/repros/40-master-eq.beatscript` holds one of each: a value, a ramp, an lfo and a hold.

## The listener's EQ (2026-12-30)

Not a difference between the two sides: it is after both. `site/web/js/listener-eq.js` sits at the page's output and
`djrust::fx::listener_eq` at the phone's, on whatever plays there (the engine, a render, the stream); no render has it.
`docs/beatscript/listener-eq.md`.

## Now (2026-11-24, render version r3): the stream plays what the engine plays

The 2026-11-19 report below took the stream as the reference and asked whether to move the engine toward it. Since then
the engine gained booth parity (moves, the Wheel, resonance), and the direction is settled the other way: **the server's
render (`beatscript render`: the stream, `listen`, the stems) plays a program's control lines as the browser's engine
plays them** (crates/beatscript-cli/RENDER.md). The page's `Dj` is a thin wasm wrapper over the very djrust `Engine` the
render steps, so the render takes the same calls: `crates/beatscript-cli/src/browser.rs` is engine-calls.js `mapCall` in
Rust (held to it op for op by `tests/browser_calls.rs`, which runs this module under node), applied through the same
`Engine` methods, and the Wheel is the page's own voice (beatscript-api `wheel`). Where both sides make the same calls the
audio is the same up to when a call lands (the page acts within a 25 ms pass, the render on the exact frame).

### Inventory: each control line, the page and the render

| line | the page (engine-calls.js -> `Dj`) | render r2 (before) | render r3 (now) |
|---|---|---|---|
| notes, voices, sections, `evolve`, swing, a `sing` in its deck's net | the nets | the nets | the nets (same) |
| deck and master `level`, EQ, mute, crossfader, `play`/`stop`, `mix`, ramps, lfos | `set_param` / `perform` / `set_crossfader` | the same calls | the same calls |
| `do mixer ... gain=` / `filter=` (the strip's knobs) | `set_param` | not played | `set_param` |
| `master:` / `deck X:` `filter lp/hp/off/open`, ramps; `resonance`, static and swept | `inserts` live op (the booth's insert filter) | the same chain (net events, ramps on sixteenths) | the same calls, ramps sampled as the runtime sends them |
| `master:` / `deck X:` `resonator` (its body, pitch, amount, decay, brightness, ramps, `off`; 2026-12) | `inserts` live op (the booth's resonator insert) | n/a | the same calls (`browser.rs` and `djhost::beatscript_render::page_ops`, held to engine-calls.js by `tests/browser_calls.rs`) |
| a note's `offset` (`against(...)` rings between the sixteenths) and the resonator voice's knobs (2026-12) | the nets (djrust `NoteExpr`) | n/a | the nets (same) |
| `reverb` (master, deck, ramps) | each deck strip's reverb wet | the booth's insert reverb (-1.6 LU on repro 05) | the strip's reverb wet (identical) |
| `master: crush` | `inserts` live op (the Master's insert crush, as the booth; until 2026-12-26 the decks' master FX crush bits) | the booth's insert crush | the same calls (`browser.rs` and `page_ops`; r3 to r6: crush bits) |
| `drive` | the FX unit's drive | the same | the same |
| `do vocoder ...` (and its ramps) | `vocoder` live op | not played | `vocoder` live op |
| `kit=`, `sound=` | `setKit` / `setRoleVoice` once the net lands | not applied (repros 27, 28) | applied after each section's load (identical) |
| the Wheel (`wheel load/key/sequence/play/pause/motor/level/sync/...`) | WheelVoice after the decks, with the page's master reverb, crush and level | not played | the same voice (beatscript-api `wheel`), a 128-frame quantum at a time |
| `move filter_exit` / `echo_out` | MoveScheduler (a port of the booth's `Moves`): from the bar line after the arming one | the control net: a bar earlier (repro 22) | the booth's `Moves`: as the page |
| `move loop_roll` / `bass_swap` / `phrase_sync do=cut` | MoveScheduler | the booth's `Moves` | the booth's `Moves` |
| `move vocoder_handoff` | the vocoder swapped on the deck's phrase line | not played | the booth's `Moves` (vocoder swap) |
| `delay`, `crush` on a deck, the filter's mix (a value, a ramp or an lfo) | ignored; `check` warns | the booth's inserts | the booth's inserts (the render plays more) |
| `macro` lines (`effects fire`/`release`) | played (djrust `live_op("effects")`, the DJ catalogue) | played (the same op) | played |
| `duck`, `do trick on kind=pump` (2026-12-29) | `trick` live op: the engine's pump, each time the line is reached; a stop lets it go at once | played (the pump) | played (the same pump) |
| `phrase_sync` that steps a seed, `freeze`, a timed or performed vocal, `deck load/sync`, `queue`, `autodj`, `td3`, other nouns | ignored | not played | not played (named in the render's notes) |
| `do trick ...` (not `td3_*`; 2026-12-22) | `trick` live op, on its `quant` | played (the same op) | played (the same op: djhost `desk_calls`) |
| `do deck seek` / `stem_level` / `pitch_range`, `do key ...` (a split track on a deck) | ignored; `check` warns | not played (the deck and its stems named: `Render::missing`) | not played (named in the notes) |
| a tempo curve or a section's own tempo | each section's net plays at its tempo; the `deck tempo` calls are ignored | the timeline at the opening tempo | the same: **a remaining gap** |

A rule of the runtime the render now keeps too: a line that fires on a bar line is the last word on what it sets, so a ramp
on the same insert that began before it ends there without its last value (the riser's `reverb 0.1 -> 0.5 over 8 bars`
reaching its end on the drop's `reverb 0.15`; without the rule the render's drop was 4 LU quieter than the page's).

### Results (gir, 2026-11-24; the module built from this branch; the harness's corpus)

Per program: bars flagged (of all), the worst bar's |dLUFS| and log-mel distance, the mean score; before (render r2, main
`ebf924b`) and now (r3). 99 is a bar heard on one side only.

| program | r2 flagged | r2 worst bar LU / mel dB | r2 score | r3 flagged | r3 worst bar LU / mel dB | r3 score |
|---|---|---|---|---|---|---|
| 05-master-reverb | 0 / 8 | 1.85 / 3.8 | 0.641 | 0 / 8 | 0.00 / 0.0 | 0 |
| 07-master-crush | 0 / 8 | 0.14 / 3.8 | 0.603 | 0 / 8 | 0.02 / 0.1 | 0.003 |
| 09-deck-reverb | 0 / 8 | 0.42 / 0.6 | 0.499 | 0 / 8 | 0.00 / 0.0 | 0 |
| 22-move-filter-exit | 3 / 8 | 7.25 / 3.1 | 0.731 | 0 / 8 | 0.02 / 0.1 | 0.004 |
| 24-reverb-ramp | 1 / 8 | 3.30 / 4.2 | 0.504 | 0 / 8 | 0.01 / 0.0 | 0.009 |
| 27-kit | 6 / 8 | 0.36 / 2.0 | 0.921 | 0 / 8 | 0.00 / 0.0 | 0 |
| 28-sound-voice | 7 / 8 | 2.89 / 3.5 | 1.996 | 0 / 8 | 0.00 / 0.0 | 0 |
| 06-master-delay, 25-delay-ramp, 08-deck-crush, 21-duck | | | 1.772, 1.274, 0.357, 0.135 | | | unchanged: the render plays them, the page does not (21-duck: the page plays it since 2026-12-29, 0.004) |
| the other repros (00-04, 10-20, 23, 26) | | | 0 to 0.085 | | | unchanged |
| acid-line | 16 / 16 | 0.03 / 0.6 | 1.488 | 0 / 16 | 0.07 / 0.5 | 0.023 |
| hand-dubstep-140-v2 | 0 / 64 | 1.13 / 2.5 | 0.212 | 0 / 64 | 0.37 / 1.2 | 0.034 |
| hand-dubstep-140-v4 (the Wheel) | 9 / 68 | 1.08 / 5.2 | 0.415 | 14 / 68 | 1.39 / 2.6 | 0.41 |
| evolve-demo | 8 / 32 | 0.03 / 0.5 | 0.529 | 8 / 32 | 0.03 / 0.5 | 0.529 |
| markers-demo | 21 / 24 | 2.61 / 5.9 | 1.732 | 21 / 24 | 2.61 / 5.4 | 1.738 |
| matrix-130 (the Wheel, `kit=`) | 78 / 80 | 99 / 28.2 | 2.616 | 78 / 80 | 99 / 28.0 | 2.605 |
| trance-138 | 64 / 64 | 4.62 / 11.1 | 2.169 | 64 / 64 | 0.10 / 9.0 | 2.167 |
| trap-expression | 16 / 16 | 0.01 / 0.6 | 1.317 | 0 / 16 | 0.00 / 0.0 | 0 |
| vocals | 11 / 32 | 1.68 / 7.7 | 0.509 | 0 / 32 | 0.04 / 1.2 | 0.086 |
| arrange-in-eight-lines | 32 / 32 | 0.31 / 3.9 | 2.068 | 31 / 32 | 0.33 / 2.7 | 1.957 |
| arrange-mutations | 127 / 132 | 4.59 / 26.9 | 2.272 | 127 / 132 | 4.59 / 26.9 | 2.272 |
| assyrian-122, commit-message-122, such-stuff-as-dreams-122, first-beat, pattern-sugar | | | 0 to 0.084 | | | unchanged |

The flag counts include the onset detector, which on a continuous part (an acid line) flags bars whose loudness and spectrum
agree to 0.01 LU and 0.4 dB; the level columns are the measure. **The test** is `site/test/parity/render-parity.sh`: the five
examples above held to 1 LU and 3 dB a bar and 0.5 LU a song, with the known gaps below held to where they are
(`render-ceilings.json`).

### What remains (none of it a control line the page plays and the render does not)

1. **The notes at a section's hand-over** (matrix-130, markers-demo's drop, trance-138, arrange-mutations, perform-moves'
   drop): the same size before and after r3, and trance-138 is 9 dB of log-mel off with every control line taken out, so
   it is not a control line. In matrix-130 and perform-moves an alternation (`<p_a p_b p_c p_d>`, `<c2 ~ e2 ~>`) plays a
   bar apart on the two sides from the second section on, and matrix-130's page outro ends a bar after the render's. The
   runtime loads a section's nets at phase 0 on its first bar as the render does (`sync_nets`), so the place to look is the
   page's net installer (`Dj::begin_install` / `install_step`) against the render's `Load` hand-over in djrust.
   **Most of it is gone since 2026-12-23**, when the page's decks began to start, stop and be counted on the bar line (deck-clock.js,
   djlive's bar count). The worst bar, before and after: matrix-130 99 LU / 28.9 dB to 1.88 / 6.7 (its outro ends with the render's),
   markers-demo 2.61 / 5.3 to 0.15 / 1.7. hand-dubstep-140-v4 is now at 0.58 / 2.5. **matrix-130 is at 0.46 / 2.9 since 2026-12-24**, inside
   the common bounds, and has none of its own any more: the rest was the render's, which held deck B back a bar where deck A came in
   over it (`Sections::fill`, beatscript-cli). trance-138, arrange-mutations and perform-moves were not measured again.
2. **Tempo curves and a section's own tempo**: fixed on both sides. The render follows the program's tempo map (2026-12-21), and the page
   plays a section's tempo from its bar line and a ramp as it goes (2026-12-23: `site/test/playback-browser.mjs`). The rows below that
   name `tempo.beatscript` were measured before both.
3. **What the render plays and the page does not**: a delay, a crush on a deck (`macro` lines play on both since 2026-11-30, `duck` since
   2026-12-29: `site/test/parity/duck.mjs` holds every beat's dip to the render's, live and in the page's own render. The levels above could not
   see it: 21-duck was at 0.135 and in bounds with no pump at all). These are the page's
   gap (engine-calls.js IGNORED), not the render's.
4. **When a call lands**: the page acts within a pass (25 ms live, 1024 frames in the harness), the render on the exact
   frame; under the insert filter's glide that is a fraction of a dB. A `duck` that ends on the line its deck goes out on, with a kick on
   that line, is let go just after the kick: what still rings on that deck goes down once more, and one extra dip can come a beat into its next
   duck (repro 39, beats 24 and 33).
5. **How hard a hit with a `vel=` range is, after a section change** (found 2026-12-29, not new): deck A alone, with no control line, is the
   same in a song's first section, and from the next one on many hits are a fraction of a dB to 1.5 dB apart on the two sides: the range is
   drawn from another place. It is not heard as such, but a snare that is just loud enough to set off a `duck` can do so on one side and not
   the other. In generated dnb, dubstep, electro, garage and synthwave tracks that is 3 to 26 beats of 160; each drop played alone (dnb, dubstep,
   electro) has none, and the house, techno and lofi tracks and the deep-house template have none.

The rest of this file is the 2026-11-19 report, kept as it was.

## The short answer

1. **With no control lines, engine and stream are sample-identical.** The notes, voices, sections, evolve and swing
   are the same code on both sides, and `00-base` matches to the sample. Everything below comes from what each side
   does with the *rest* of a program.
2. **The stream renders no control line at all.** `beatscript` says so in its own `start` event ("control lines ... are not
   rendered"). Every filter, reverb, level, EQ, crossfader, mix block, duck, trick and ramp is missing from the stream.
   It also skips **`kit=` and `sound=`**: a program that sets a kit renders byte-identical to the same program without it.
3. **The engine renders some control lines and skips the rest.** It honours filters, reverb, crush, levels, EQ,
   crossfader, mute, mix blocks, `kit=` and `sound=`. It skips tricks, freeze, vocoder, delay, resonance, crush on a
   deck, duck, moves and tempo ramps, which the stream skips too.
4. So a composed program that uses a filter or a reverb sounds different on the two sources, because the engine plays
   that line and the stream does not. In the 33 programs in the site's store, `master: filter` appears in 31, reverb
   in 26 and `kit=` in 13.
5. Two engine bugs made it worse, and both are fixed on this branch. The engine's master filter and crush were stuck
   at their end stops, and deck B could start a render quantum or more behind deck A.

## Ranked differences (by audibility), each with a minimal repro

Each repro is `site/test/parity/repros/NN-*.beatscript`: one 8-bar groove (kick, hats, clap on A; sub bass and pad on B, 128
BPM, `end at bar 8`) plus the one line shown. The numbers are per program: bars flagged (of 8), engine minus stream
integrated loudness, mean log-mel distance, and engine true peak (the stream's is +0.0 dBTP throughout). They are after
the fixes. "Before" is the engine as deployed.

| # | repro (line added to the groove) | flagged | dLUFS | mel dB | who plays it | heard as |
|---|---|---|---|---|---|---|
| 1 | `master: filter lp 300 -> 8k over 8 bars` (01) | 7/8 | -0.2 | 13.6 | engine only | the sweep is absent from the stream. **Before the fix the engine did not sweep either** (lp stuck open) |
| 2 | `master: filter hp 1k` (02) | 8/8 | -7.5 | 9.6 | engine only | thin, bass-less on the engine; full on the stream. Before: the HP sat at its end stop (5 kHz) on deck A only |
| 3 | `master: level 0.4` (13) | 8/8 | -8.0 | 7.6 | engine only | 8 dB quieter on the engine |
| 4 | `master: reverb 0.6` (05) | 8/8 | -7.3 | 7.1 | engine only (as each strip's reverb wet) | washed out and 7 dB quieter on the engine (strip wet replaces dry) |
| 5 | `mix { A level 0.5, B eq low -6 }` (26) | 8/8 | -5.1 | 3.7 | engine only | quieter, less bass on the engine |
| 6 | `crossfader 0` (12) | 8/8 | -0.6 | 5.3 | engine only | deck B gone on the engine |
| 7 | `sound=synth:wobble-lead` on the bass (28) | 7/8 | -2.2 | 2.9 | engine only | a wobble lead on the engine, the sub bass on the stream |
| 8 | `master: reverb 0 -> 0.8 over 8 bars` (24) | 5/8 | -3.7 | 4.9 | engine only | the build-up's wash is absent from the stream |
| 9 | `deck B: reverb 0.6` (09) | 7/8 | -2.7 | 1.1 | engine only | |
| 10 | `at bar 2 for 4 bars: deck B: mute` (14) | 4/8 | -1.5 | 1.7 | engine only | the bass and pad drop out on the engine only |
| 11 | `deck A: low 0` / `deck B: high 0` (11) | 5/8 | -1.7 | 0.6 | engine only | |
| 12 | `kit=drums-808` on the kick (27) | 6/8 | 0.0 | 1.7 | engine only | an 808 kick on the engine, the default kit on the stream |
| 13 | `master: crush 0.6` (07) | 0/8 | 0.0 | 5.1 | engine only | grit on the engine. Before: crushed at the maximum whatever the value |
| 14 | `deck B: level 1 -> 0 over 8 bars` (10) | 2/8 | -1.3 | 1.0 | engine only | |
| 15 | `deck B: filter lp 400` (03) | 0/8 | 0.0 | 0.8 | engine only | the pad darkens on the engine |
| — | `master: resonance 0.9` (04) | — | | | neither | dropped on both (the engine logs `inserts filter.res`). 04 also sets `master: filter lp 800`, which only the engine plays |
| — | delay (06, 25), crush on a deck (08), tricks (15-18), freeze (19), vocoder (20), duck (21), move (22), tempo ramp (23) | 0/8 | 0.0 | 0 | neither | identical, because both drop them. The desktop plays them, so they sound wrong on both |

A program in the store hits several of these at once: a filter ramp per section, a reverb in the breakdown and a kit.

### Before the fixes (engine as deployed)

- **Master filter (1, 2) and master crush (13).** `masterFx` takes a *position*, 0..1 of the slider
  (`MasterFxKey::slider_value`), but engine-calls.js sent the slider's own 0..100. Anything above 1 hit the end stop:
  low-pass always open (so `master: filter lp ...` did nothing at all), high-pass and crush always fully on. The unit is
  also per deck, so a Master target reached deck A only. **Fixed** (`13b2aa6`).
- **Deck B a quantum late.** The two `play`s of a program's first pass were posted one after the other and could land in
  different render quanta. Deck B then ran behind deck A for the whole song (21 ms in the offline render; at least one
  128-frame quantum live). The parity run caught it as nondeterminism: the same program was sample-identical to the
  stream on one run and flagged on 3 of 8 bars on the next. **Fixed** (`4c0f03e`): one pass's plays and knobs reach
  the worklet as one message.

## Corpus

**112 programs, 108 compared.** Run on the build Mac (M4 Pro) on 2026-11-19: `beatscript` and the wasm built from the engine repo
`val/parity-c8ae6943` (`89fdc3f`, main plus the loop fix), with this branch's page JS. The corpus is the 29 repros, the 8 site
examples, 42 `.beatscript` files from the engine repo (`crates/beatscript-api/tests/{corpus,extra}`, `crates/djlive/tests/fixtures`,
`docs/btw`, `examples`, `examples/beatscript`), and the 33 programs in a read-only copy of the beatscript.app store. Four are not
compared: two do not check (`extra/assets-forgot-restricted`, `examples/beatscript/ports-import`, which needs an import store) and
`beatscript` refuses two (`assets-open`: samples; `assets-restricted`: private). Some programs appear in more than one set (the
site examples are also in djrust's corpus and in the store), so the 108 rows hold about 85 distinct programs.

| set | programs | compared | no flagged bar | flagged bars | median mean score |
|---|---|---|---|---|---|
| repros | 29 | 29 | 15 | 91 / 232 | 0.73 |
| site examples | 8 | 8 | 1 | 321 / 356 | 3.10 |
| the engine repo `.beatscript` | 42 | 38 | 10 | 1345 / 1697 | 2.05 |
| store | 33 | 33 | 0 | 2291 / 2416 | 2.73 |

The **mean score** measures how far the engine strays from the render (`beatscript`, the reference). For each bar it takes the
largest measure over its threshold (loudness / 3 LU, mel / 6 dB, onsets / 15 ms, onset correlation), and it averages
that over the song: 0 means the engine matches the render, 1 means at the threshold, and 10 is a bar where only one
side sounds. Every store program strays (median score 2.73, median integrated loudness 2.1 LU quieter on the engine).

**By cause** (from the calls each program sends and the engine's `ignored` list):

| cause | programs | median / max score | what the engine does that the render does not |
|---|---|---|---|
| a tempo curve (`tempo 100 -> 128 over 8 bars`, a section's `tempo`) | 3 | 4.16 / 5.15 | **follows it**, and `beatscript` does not. `beatscript` renders `tempo.beatscript` at its first tempo all the way through: 40 bars in 96 s is 100 BPM. The engine's nets carry each section's tempo, so it speeds up through the curve, drifts off the render bar by bar and ends 18 s early (78 s). The engine's per-pass `deck tempo` call is still ignored. Wiring it to `Dj.set_tempo` was tried and reverted: the engine then followed the curve more closely and strayed further (`tempo.beatscript` 5.15 to 5.34; repro 23, a timed `at bar 2: tempo` that `beatscript` drops, 0 to 1.93) |
| `master: filter` (lp / hp, ramps) | 60 | 2.73 / 4.15 | plays the filter (15-30 dB mel in the filtered bars). A sweep that ends on `hp 4k` before a drop leaves the drop thin on the engine |
| other mix and FX lines (reverb, level, EQ, crossfader, mute, mix blocks) | 13 | 1.53 / 2.65 | plays them, mostly 3-8 LU quieter (a strip's reverb wet replaces its dry) |
| no control line but `kit=` / `sound=`, evolve, a one-quantum lag | 9 | 0.92 / 2.00 | see below |
| nothing differs | 23 | 0 / 0.84 | - |

**Most strayed, each a repro** (score, flagged bars, engine minus render integrated loudness, mean mel, then slow blocks / worst ms):

| program | score | flagged | dLUFS | mel dB | slow (n / max ms) | why |
|---|---|---|---|---|---|---|
| djrust `examples/beatscript/tempo.beatscript` | 5.15 | 40/40 | -2.6 | 19.7 | 2 / 7 | the engine follows the tempo curves and `beatscript` holds 100 BPM, so the engine ends 18 s early (silent for the render's last bars); also the master filter |
| djrust `examples/beatscript/showcase.beatscript` | 4.16 | 64/64 | -6.2 | 19.4 | 10 / 10 | a tempo curve (as `tempo.beatscript`), the master filter, and trick, delay and vocal ignored |
| djrust `beatscript-api/tests/extra/sections-end.beatscript` | 4.15 | 12/20 | +0.7 | 12.9 | 2 / 7 | **render bug**: `beatscript` ignored `end after bridge` and rendered 20 bars where the program (and the engine) stop at 12. Fixed in `beatscript` (the engine repo `677e8c7`) |
| store `z4EBG9jEr93n...` | 3.23 | 128/128 | -3.9 | 15.3 | 406 / 17 | master filter per section |
| `hand-dubstep-140-v4` (site) | 3.10 | 68/68 | -3.1 | 17.4 | 8 / 7 | master filter, wheel, moves, filter.res |
| `markers-demo` (site) | 3.19 | 24/24 | -5.0 | 17.0 | 2 / 8 | master filter and reverb |
| `acid-line` (site) | 3.18 | 16/16 | -0.9 | 19.1 | 1 / 7 | master filter (filter.res ignored on both) |
| `matrix-130` (site) | 2.73 | 78/80 | -2.5 | 11.7 | 9 / 8 | master filter, wheel |
| `trance-138` (site) | 2.55 | 64/64 | +0.1 | 4.6 | 7 / 12 | filter ramps; moves ignored |
| djrust `examples/beatscript/linked.beatscript` | 1.57 | 24/24 | -0.1 | 2.6 | 1 / 7 | no control line: "hits differ" at a constant 2.7 ms, one 128-frame quantum. A deck or net lands one quantum off |
| `evolve-demo` (site) | 0.53 | 8/32 | 0.0 | 0.3 | 2 / 8 | no control line: generations 3 and 5 (bars 13-16, 21-24) have their hits in other places (onset correlation < 0.13, same spectrum). Probably the `thin ... seed=3` draw: to investigate |
| djrust `examples/beatscript/assert.beatscript` | 0.74 | 2/32 | -0.1 | 1.3 | 1 / 7 | the render cuts to silence at the outro, and the engine plays two bars of tail. **Both** are then silent for outro bars 3-8, where deck B has a harmony: a bug on both sides |
| `first-beat` (site) | 0 | 0/8 | 0.0 | 0 | 1 / 7 | identical |

**Deployed build.** The same corpus with the module beatscript.app serves now (`PARITY_WASM_DIR`, wasm `4444a54`; this branch's page JS and
the same `beatscript`, so only the wasm differs): **89 compared, 87 score the same** as the local build. The two that differ are
`sections-end` (`beatscript`'s `end` fix landed between the runs: 4.15 to 0.76) and one store program (3.23 to 3.15). **19
programs do not check on the deployed module at all**: it predates `duck`, `mix { }`, a timed `tempo`, `assert`, `sing`,
`?` chance steps, `ports`, `scale`, and the arithmetic and shape syntax. Among them are repros 21, 23 and 26 and twelve of
djrust's examples (`tempo`, `showcase`, `mix`, `perform`, `timing`, ...). On the live site those programs cannot play on
the engine at all. `deep-house-60` timed out (30 min) on the deployed module and finished on the local build. The
deployed module also had about 20x fewer slow blocks offline (261 against 5316 on the same programs). The local module
for the corpus run was built without wasm-opt (none was installed here), so its offline slow-block counts are inflated.
The real-time runs below use a wasm-opt'd build.

### stats.slow (`?perf=1`)

Every run records the worklet's slow blocks: 3 ms or more by its `Date.now()`, with how the time split between install,
bar plays, render, tick and grid (`engine.stats.slow`). They are collected as each report comes in, because `stats.slow`
keeps only the last 200. run.mjs places each block in a bar of the render and checks it against the flagged bars and
section starts (`perf` in `report.json` and in each program's json; there is a column in RESULTS.md).

- **Offline** (all 108): 5413 slow blocks, worst 35 ms. 64% were plain render blocks (`-`, no install or landing
  that quantum). 27% were tick and grid work (`T`, `TG`, `G`). 9% were a net landing and installing (`LI`, `LIT`,
  `LITG`, `LIG`): 472 blocks, 3.7 s in all. Bars with a slow block were flagged 96% of the time, against 79% for bars
  without one. Section starts with a slow block in or just before them landed "late" (onsets off or unlike the render)
  79% of the time, against 72% without one. Offline, though, a slow block cannot drop out (the render waits for it), and
  both rates are dominated by the control-line differences above: the long store programs have the most slow blocks
  *and* the most filter lines. **No difference in the corpus is explained by a slow install.** Where the engine strays,
  the cause is a line it plays or drops (the tables above), and it strays just as much in bars with no slow block.
- **Real time**: `test/audio-perf.mjs` now places every slow block and underrun in its section and bar (and lists the parity run's
flagged bars beside them with `--parity`). Eight programs ran 60 s each in real time on the engine (wasm-opt'd local build,
Chrome's null sink): the four store programs with the most or the worst slow blocks, `deep-house-60`,
`hand-dubstep-140-v4`, `trance-138` and `markers-demo`. Over 8 minutes and 14 section changes there were **0
underruns**, 2-7 process() overruns a minute, and 48 slow blocks. 22 of those were start-up (the first net's install,
worst 11-16 ms). Of the 26 after start-up, **17 fell in the bar before a section change, every one a net landing and
installing (`LI` / `LIT`)**, 1.2-1.6 s before the section starts. That is the runtime installing the next section's nets
in its bar of notice, and its install steps sometimes take a whole block. The worst was 32 ms, eleven times the 2.9 ms
quantum budget, in the bar before store `z4EBG9jBD41n...`'s `drop2`. Here the page's buffer (base latency 0.1 s)
absorbs it, and nothing landed late: offline, the section starts that strayed did so for the control-line reasons
above. On a slower device, or with app.js's old 10 ms / 23 ms buffer (the drop-outs at every section change its comment
recalls), a 10-30 ms block in the bar before a section is where a glitch would come from. **The next thing to make
smaller is the install step's budget** (`installBudget`, KB a quantum), not the render.

## What the engine drops or approximates (inventory)

From `engine-calls.js` and from the `ignored` events and console lines captured during the runs. The stream drops
**all** of these and everything in the "honoured" list too.

**Ignored by the engine** (the page logs `BeatScript engine: ignoring <what>` once per kind, and now lists it as "not played here"):

| what the engine logs | BeatScript that triggers it |
|---|---|
| `inserts filter.res` | `master: resonance 0.7`, `deck A: resonance 0.2 -> 0.8 over 4 bars` |
| `inserts delay`, `inserts delay on A` | `master: delay 0.4`, `deck A: delay 0 -> 0.7 over 8 bars` |
| `inserts crush on A` / `on B` | `deck B: crush 0.6` (crush is honoured only on the master) |
| `inserts <param>` | `do inserts set target=Master param=filter.mix value=0.5` (anything but `filter.sweep`, `filter.res`, `reverb.mix`, `crush.mix`, `crush.bits`, `crush.rate`) |
| `inserts on Wheel` | `do inserts ... target=Wheel` |
| `trick pump` | `duck B under A.kick 6db` (a `pump` trick): **played since 2026-12-29**, and every other trick since 2026-12-22 |
| `freeze` | `freeze phrase bars=1`, `do freeze ...` |
| `vocoder` | `do vocoder set mix=0 -> 0.8 over 8 bars`, `vocoder ...` |
| `moves phrase_sync seed` | `move phrase_sync on B` with no `do=cut` (a program's deck plays its own nets, not a seed; every other move plays: engine-calls.js `MoveScheduler`) |
| `deck tempo` | `at bar 2: tempo 128 -> 150 over 4 bars`, any tempo curve (the runtime sets the deck tempo each pass) |
| `deck load`, `deck sync` | `deck B: load techno:42`, `deck A: sync` |
| `loopsets` | `load pair dnb:2602 group 2` |
| `autodj` | `swap pairs with echo_out` |
| `queue` | `queue play`, `queue jump 3` |
| `vocal` | `deck B: sing "words" on melody`, `vocal create "..."` |
| `mixer pfl` / `aux` / `headphone_*` | `do mixer deck=A pfl=true` and the like |
| the noun itself | any other `do NOUN`: `td3`, `wheel`, `effects`, `aux`, `automix`, `record`, `mashup`, `clips`, `loops`, `voice`, `kits` (`pd705`), `key detect` |

**Honoured but approximated:**

| BeatScript | in the engine | how it differs from the desktop |
|---|---|---|
| `master: filter lp/hp F` (+ ramps) | both decks' master FX units, `lp-freq` / `hp-freq` | the cutoff is mapped across; the filter is the master chain's (Tone-style LP), not the insert's sweep filter |
| `deck A: filter ...` | the strip's filter knob (2nd-order Butterworth) | cutoff clamped to the knob's range (LP 200 Hz..20 kHz, HP 20 Hz..5 kHz) |
| `master: reverb X` | each strip's reverb wet | there is no master reverb; strip wet trades dry for wet, so the engine gets quieter as the reverb rises (repro 4: -7 LU) |
| `deck A: drive X` / `master: drive X` (+ ramps) | the FX unit's drive (`perform {op: fx, param: drive}`) on that deck, on both for the master | the same engine code and the same offline render as the booth's, so the same samples (0 is off, bit for bit); the master's drive is each deck's, not one on the sum |
| `kit=` / `sound=` | `setKit` / `setRoleVoice` once the net lands | as the desktop runtime |

## `loop`

`node site/test/parity/loop.mjs` plays each case on the engine for three passes. It compares the result with `beatscript`'s
render of the same arrangement written out three times without `loop`, which is what a loop means. Each bar is
identified against reference bars (p1 = one kick, p2 = two, p3 = three, `four` = four on the floor).

| case | written out (stream) | engine | |
|---|---|---|---|
| single-section arrange, 2-bar section, a 3-bar alternation `<p1 p2 p3>` | p1 p2 p1 p2 p1 p2 | p1 p2 p1 p2 p1 p2 | same since the fix (before: p1 p2 **p3** p1 p2 **p3**) |
| single-section, 3-bar section (the alternation fits) | p1 p2 p3 ×3 | p1 p2 p3 ×3 | same |
| single-section, evaluated while another program plays | p1 p2 p1 p2 ... | p1 p2 p1 p2 ... | same since the fix |
| single-section, evaluated again in its second bar | p1 p2 p1 p2 ... | p1 p2 p1 p2 ... | same since the fix |
| two sections `arrange one two` + loop | p1 p2 four four, ×3 | the same | same: 2+ sections loop correctly |
| no sections, `end at bar 4` (reference) | p1 p2 p3 p1 | the same | same |

- **Engine, single section: fixed** (the engine repo `89fdc3f`, same branch name). When the lap turned, the runtime did
  not reload the section's net: `sync_nets` saw the same load key on the deck, so the net ran on with its own phase,
  which sounds right only when every pattern's cycle divides the section length. Now a section's first bar loads its
  nets again, once per bar line, unless the stretch is a `chain` (the later stretch of a `stack(...)` or of a section
  too long for one net: the same section going on). The same fix covers a section named twice in `arrange`. Test:
  djlive `a_section_that_starts_again_reloads_its_nets_on_its_bar_line`; `cargo test -p djlive` 1043 passed. Re-run
  with the rebuilt wasm, every case above matches its written-out render bar for bar, at 0.0 LU and under 1 dB mel. The
  bars loop.mjs still flags are "hits differ" only (onset correlation 0.33-0.45 on one- and two-kick bars, a constant
  2.7 ms = one 128-frame quantum in the first pass): the detector on near-empty bars, not a sound difference.
- **Header "section · groove bar 3/2".** Not reproduced. The runtime's `status()` wrapped correctly (`song_bar` 1, 2,
  1, 2 ...) in every case above, on both the main build and the deployed `4444a54` build, on a synthetic clock
  (`loop-status.mjs`) and in the real engine. That covered 2-, 3-, 8-, 16- and 32-bar sections, evolve, a chain of
  nets, evaluating over another program, and re-evaluating. The header prints "section · NAME" without "n/m" only when
  `song_bar` falls outside every section, so something sent a `song_bar` past `song_bars`. Next step: run the actual
  program with `node site/test/parity/loop-status.mjs that.beatscript`. It exits 1 and prints the beat where the header
  would read past the section.
- **Stream.** The stream is a finite render of one pass (`beatscript`'s note: "the song loops: the render is one pass through
  its sections"). On auto a loaded program goes to the stream, so a looping program played one pass, ended, and after
  1.5 s the page showed "The render ended." and stopped. **Fixed** on this branch (`6257fab`): `pickSource` sends a
  looping program to the engine when the engine is ready. When the stream still plays one (the engine not loaded yet,
  or stream chosen by hand), the end toast says it was one pass of a loop. Not done, and an option: let the stream
  player go back to the start when its source loops. The render is cached and seamless at the bar line, and the
  runtime's clock would need the same wrap (`StreamPlayer.mediaTime` modulo the pass).

## Fixes made (branch `val/parity-c8ae6943`, beats-bitwrap-io)

- `13b2aa6` engine-calls.js: the master filter and crush reach the sound (a position, both decks), with tests in
  `wasm-parity.mjs`.
- `4c0f03e` engine.js / engine-worklet.js: one pass's plays and knobs go as one `batch` message, so the decks start in
  the same quantum. Also adds the `engine.preparing` and `engine.resetNotes()` hooks.
- `6257fab` page: what the engine ignores is listed with the problems as "not played here", so the strip no longer
  says "No problems" over it (smoke step 3 checks it). `pickSource` moved to `source-model.js` (unit-tested), and a
  looping program goes to the engine.
- `e30d55d` the harness, `make parity`.
- the engine repo `89fdc3f` (branch `val/parity-c8ae6943`): the single-section `loop` restart (above).
- the engine repo `677e8c7`: `beatscript` honours `end at bar N` / `end after SECTION` in an arranged program (it rendered every
  section past the end; `sections-end.beatscript` streamed 20 bars where the program ends at 12).
- the harness records the worklet's slow blocks (`?perf=1`, `stats.slow`) in every run and ties them to bars, flagged
  bars and section starts; `test/audio-perf.mjs` places each real-time slow block and underrun in its section and bar.

## Not fixed (bigger than a quick fix), in order of payoff

1. **`beatscript`: render what the desktop render already renders.** djhost `beatscript_render::arrangement_report` (what `djctl btw
   render` uses) carries the mixer lines (level, EQ, crossfader, master level), `deck play/stop`, `duck`, `mix` and
   tempo curves. `beatscript`'s own lazy `Sections` carries none of them. Merging `control_events` / `mix_events` and
   `beatscript_tempo::Curve` into its event stream (they are already in beat order and public) closes rows 3, 5, 6, 10, 11 and 14
   and the tempo ramp, on both the stream and the desktop's offline render. Its test pinning `Sections` to
   `beatscript_render::arrangement` keeps them in step. (The Rust render server under way, run 877941d9, inherits whatever `beatscript` does.)
2. **Sounds in every offline render.** Neither `beatscript` nor `beatscript_render` applies `kit=` / `sound=` (`DeckIr::sounds()`, which
   only the live runtime reads). Set them right after each section's `Load` (the arrangement has `SetKit` /
   `SetRoleVoice` ops) to close rows 7 and 12.
3. **Inserts in the offline render**: filter (with resonance), reverb, delay, crush. The arrangement has no op for an
   insert. Once it does, the stream gets rows 1, 2, 4, 8, 9, 13 and 15, the most common lines in composed programs.
4. **The engine's missing effects** need djrust engine work, then a wasm rebuild. Resonance is done (2026-11-24): djrust's
   `inserts` live op puts the booth's own insert filter in `Dj`, and the page sends every filter call there (switch, sweep,
   `filter.res`), so a deck's or the master's filter and its resonance play at the booth's curves. The others: delay, tricks, freeze, vocoder, deck tempo (the moves play since the page's `MoveScheduler`). `fire_macro` / `engage` exist in the facade and
   may cover some tricks.
5. **Tempo curves.** `beatscript` renders a program at its first tempo, and the engine follows the curve (its nets carry each
   section's tempo). Toward the render would mean the engine holding one tempo, which contradicts the program text.
   Rendering `beatscript_tempo::Curve` in `beatscript` (item 1) is the fix that agrees with the language. Do not wire the engine's
   `deck tempo` call meanwhile: that was tried and made the engine stray further.
6. **The deployed module lags the language.** 19 corpus programs do not check on beatscript.app's wasm (`4444a54`), so the
   page cannot play them on the engine. Redeploying the module (from main) fixes that and ships the loop restart.
7. **The install step in the bar before a section** reaches 10-32 ms in real time (stats.slow, above). With today's
   buffer there are no drop-outs, but it is the first thing that will glitch on a slower device. Lower `installBudget`,
   or spread the next section's install over more of its bar of notice.
8. **Smaller, still engine-vs-render**: `evolve` generations 3 and 5 of `evolve-demo` (and `evolve-flat`) put their hits
   elsewhere (probably the `thin ... seed=` draw); `linked.beatscript` and one store program run a constant 128 frames (2.7 ms)
   off the render. The silent outro in `assert.beatscript` is on both sides.
9. **Until 1-3 land: on auto, play a program with control lines on the engine** (the same rule as a loop), or show
   the stream's own notes (`beatscript`'s `start` event lists them, and render.go could pass them on) beside the stream as
   "not in the stream". Today a composed program's first listen silently drops its filters and reverb.

## Caveats

- The engine render is offline, and it waits for each net's compile. A live page relies on the runtime's bar of
  notice instead, and a slow phone can land a net late. Output latency is not modelled.
- Per-deck stems are not compared. With the base sample-identical, the differences above come from strip-level and
  master-level controls, and the repros isolate each one.
- Both renders peak at about 0 dBFS (+0.0 dBTP) on the base groove. That is not a parity issue, but the master is hot.
