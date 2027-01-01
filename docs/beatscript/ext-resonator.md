# The resonator: a physical-modelling voice and insert

A plucked string or a struck body, played as an instrument, and the same bodies as an insert that a deck's own audio rings.
All synthesis, in the public engine (stackdump/djrust `src/wave/resonator.rs` and `src/fx/insert.rs`, MIT), so the browser
(the wasm), the Android app, the booth and the server render (`beatscript listen`, `beatscript render`) play it alike.
Example `examples/beatscript/resonator-bells-and-strings.beatscript`. Tests: djrust `tests/wave_resonator.rs`,
`tests/instruments.rs` and the unit tests in `src/wave/resonator.rs` and `src/fx/insert.rs`; here
`crates/djlive/tests/rings_resonator.rs` and `crates/beatscript-cli/tests/browser_calls.rs` (the page, the render and the booth
map the insert's calls alike).

## The voice

```text
deck B: melody a3 ~ c4 e4 ~ a4 ~ g4 inst=resonator-string bright=65 structure=20 decay=1800
deck B: harmony chord(am7) ~ ~ ~ inst=resonator-bell exciter=impulse mix=5 decay=4000
deck B: bass a1 ~ ~ e1 inst=resonator-membrane decay=500 bright=30
```

| voice | the model |
|---|---|
| `resonator-string` (`resonator`) | Karplus-Strong: a delay line one period long, fed a burst, its loop damped by a one-zero lowpass and a gain set from the decay, the period's fraction by a first-order allpass (Karplus & Strong 1983; Jaffe & Smith 1983) |
| `resonator-bell` | modal: a bank of two-pole resonators at a church bell's named partials (hum, prime, tierce, quint, nominal and up) |
| `resonator-bar` | modal: the free-free bar's partials (1, 2.756, 5.404, 8.933, ...), a marimba's or a glockenspiel's |
| `resonator-membrane` | modal: the ideal circular membrane's partials (1, 1.594, 2.136, 2.296, ...), a tom's or a tabla's |

| `nylon-string` | the string with a guitar round it: a soft pulse and its echo from the bridge instead of noise, three resonances of the box (104, 212 and 430 Hz), the thud of the finger. Held |
| `upright-bass` | modal: seven harmonics, the higher the sooner gone, as a plucked double bass. Held |

**Held**: the note sounds for its `len=`, then the finger lifts (it is gone in about a fifth of a second), and the next note of the same
string stops it in a few milliseconds. The notes of a chord are strings of their own. `len=` does not change the ring, `decay=` does; with
none of it a higher note rings shorter, as a real string does. On `nylon-string` `bright=` goes from the thumb's flesh to a nail (default 80),
`structure=` moves the finger along the string (30 its place), and every note is made as loud as the next.

| param | does |
|---|---|
| `decay=1800` | the ring: ms to -60 dB (10 to 10000; default the instrument's, scaled by `len=`). High partials die sooner by `bright=` |
| `len=8` | with no `decay=`: the instrument's own ring times `len` / 2, so the default (2 steps) is the ring it has, `len=1` half of it and `len=8` four times |
| `gain=-6db` | the part's level, as on any voice |
| `glide=80` with `^` | the note sounding slides to the next in the same string or body, which rings on; a louder note tops it up |
| `pitch-drop=12` | each strike starts that many semitones high and falls onto its pitch in 50 ms |
| `bright=65` | 0 to 100: how bright the strike is and how long the high partials ring (the string's loop filter; the body's high modes) |
| `structure=20` | 0 to 100: the string's pluck place (a comb on the strike: 0 at the end, 100 the middle); a body's partials, from harmonic (0) through its own (50) to stretched (100) |
| `exciter=impulse` | what strikes it: `noise` (a burst, the default) or `impulse` (a click, cleaner and more bell-like) |
| `mix=5` | 0 to 100: how much of the dry strike is heard over the ring |

Each is one whole number for the part, carried on every note's binding under its own key (`bright`, `structure`, `mix`,
`exciter`), written only when set: a part without them compiles to what it always did. The engine reads them per note (djrust
`pflow::ResKnobs`) over the voice's own settings (`ResonatorParams`, the instrument table's). They are not reserved words
(`compile::RES_PARAMS`). On a drum part they are errors; on a voice that is not a resonator they are a warning and the part
plays as it would without them.

The strike's noise is seeded by the note and its velocity, so the same note at the same velocity is the same samples on every
host. A live key's release damps the string or body (60 dB in about 0.15 s); a sequenced note rings for its decay.

## The insert

```text
deck A: resonator bell
deck A: resonator a2 0.4
deck A: resonator e2 0.1 -> 0.6 over 8 bars
deck A: resonator decay 0.7
deck A: resonator bright 0.3
master: resonator off
```

The insert is a tuned body on a deck's strip (or each deck's, with `master:`), between the filter and the crush: whatever the
deck plays rings it. A drum loop through `resonator bell a2` turns its hits into a bell's strikes at A; a vocal through
`resonator string e2` buzzes like a sympathetic string. It is the voice's audio-source exciter: any sample, loop or stem a deck
plays can strike it.

- `resonator string|bell|bar|membrane` picks the body (`inserts set resonator.model`, the body's place in the four as 0..1).
- `resonator NOTE AMOUNT` switches it on, tunes it (a pitch with its octave, c1 to c7: `resonator.pitch`, MIDI 24..96 as 0..1)
  and sets how much is heard (`resonator.mix`, 0 to 1). The amount can ramp (`-> 0.6 over 8 bars`) or be an `lfo` as any
  control value can; a change of pitch is smoothed (a 20 ms one-pole), so it can be retuned in time without a click.
- `resonator decay X`, `resonator bright X`: the ring (0 to 1: 50 ms to 8 s) and the brightness.
- `resonator off` switches it off: it rings out and then costs nothing. Off, the chain is bit-exact as without it.
- With `for N bars` it is put back as every insert is.

Each line is `inserts` calls on the control registry; the page (`site/web/js/engine-calls.js`), the render
(`beatscript-cli` `browser.rs`) and the booth (`djhost::beatscript_render::page_ops`) send them to the engine's `inserts` live
op alike.

## Sources

Public, openly published DSP only, written from the papers and textbooks, no code copied:

- K. Karplus and A. Strong, "Digital Synthesis of Plucked-String and Drum Timbres", Computer Music Journal 7(2), 1983.
- D. A. Jaffe and J. O. Smith, "Extensions of the Karplus-Strong Plucked-String Algorithm", Computer Music Journal 7(2), 1983.
- J.-M. Adrien, "The missing link: modal synthesis", in Representations of Musical Signals, MIT Press, 1991.
- P. R. Cook, Real Sound Synthesis for Interactive Applications, A K Peters, 2002.
- T. D. Rossing, The Science of Sound, and N. H. Fletcher and T. D. Rossing, The Physics of Musical Instruments (the bar, membrane and bell partials).

The idea of a resonator voice an audio source can excite is common to many instruments; this one copies nothing from any
commercial product. Licence: this note and the example are CC0, the code MIT.
