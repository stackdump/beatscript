# Rings: `against(...)` and an arp's `on=`

Polyrhythm, step probability and arps that come round at their own lengths, modelled as rings. Example
`examples/beatscript/rings-three-against-four.beatscript`. Tests: `crates/djlive/tests/rings_resonator.rs`; djrust
`tests/wave_resonator.rs` (a note's `offset` through the engine).

## What was missing

BeatScript already had polymeter (`hihat/12`, `poly(...)`: patterns that step at one rate and drift against the bar) and
seeded chance (`x?0.3`, `choose`, `maybe`). It had no true polyrhythm: every note sat on the sixteenth grid, and three or
five even hits in a bar were snapped onto it with a warning. And an arp's notes were tied to its steps, so its tune and its
rhythm always came round together.

## The model

A ring is a cycle of places that one token goes round, a place a step, with a transition at each place that fires a hit
(the Euclidean rings beats.bitwrap.io draws, and `e(k, n)` already writes). Two things are new:

- **Rings that share a slot and nothing else.** `against(3, 4)` stacks a three-place ring and a four-place ring over one
  slot (a bar, or the slot of a group it is in). Each divides the slot into its own steps; neither waits on the other. Their
  hits fall where they fall: the 4 on sixteenths 0 4 8 12, the 3 on 0, 5⅓ and 10⅔.
- **Rings joined by a shared transition.** `arp(am7, up, on=e(3,8))` has two rings: the rhythm ring (`e(3,8)`) and the note
  ring (the four notes of the chord). Each hit of the rhythm ring fires the transition that also moves the note ring's token
  one place. So three hits a bar walk the four notes: 1 2 3, 4 1 2, 3 4 1, 2 3 4, and both rings are home after four bars.

Probability stays the program's seeded toss ("Seeded chance", `docs/beatscript/ext-chance.md`): a `?` on a ring's term decides
whether that transition's hit sounds, by the same integer hash of seed, bar, cycle, step and note. No new random source.

## Grammar

```ebnf
call  = NAME "(" [ arg { "," arg } ] ")" ;      (* against(3, 4)  against(5, e(3,8))  arp(am7, up, on=e(3,8)) *)
arg   = ... | NAME "=" ( arith | WORD | "[" pattern "]" | call ) | ... ;
```

`against` is a generator (it is in `djlive::pattern::GENERATORS`, so it is a reserved word and not a let's name). A named
argument may now be a pattern or a call (`on=[x ~ x x]`, `on=e(5,8)`); before, it was a number or a word.

## `against(p, q, ...)`

- Two to eight rings (`pattern::AGAINST_RINGS`). A ring is a count of hits, 1 to 64 (`3` is `[x x x]`), or anything that is a
  pattern: a group `[x ~ x]`, a call `e(5,8)`, a let's name.
- Each ring is evaluated as a pattern in the slot; their hits are merged in time order. Two hits at the same moment on one
  drum are one hit (as two `x` of a stacked group are).
- Every hit of an `against` is marked exact: the compiler does not snap it. Its step is the sixteenth it falls in and its
  `offset` is how far into that sixteenth, in 960ths (`compile::CROSS_DIVS`, djrust `pflow::OFFSET_DIVS`; 960 is divisible by
  3, 5, 6, 7 and 8, so the usual tuplets land on whole numbers, and a 7 is under a sample from its place at any tempo the
  language takes). A hit on the grid has offset 0 and writes no `offset` key, so `against(4, 8)` compiles to the net that
  `[x x x x], [x*8]` does.
- Each ring after the first tosses its chances with its own seed (the part's seed hashed with the ring's place), so
  `against([x?0.5 x?0.5], [x?0.5 x?0.5])` is two tosses, not one twice.
- Its period is the least common multiple of its rings' periods.
- Errors: fewer than two rings or more than eight, a count of 0 or more than 64, a word that is no ring, and any named argument.

## `arp(chord, mode[, n], on=RING)`

- The note ring is `n` places long when `n` is written, else the mode's turn of the chord (`up` and `down` its notes, `updown`
  up and back without repeating the ends). The rhythm ring is `RING`, anything `against` takes as a ring, `against(...)`
  itself included (its hits keep their places between the sixteenths).
- The note a hit plays is the note ring's place `(cycle × hits per cycle + i) mod n`, where `i` counts every hit the ring has in
  the cycle, those a chance drops included. So the dice decide what sounds and never which note: the tune is the same whatever
  they say, and `check`'s period does not move with them.
- Its period: the rhythm ring's period times `n / gcd(n, hits)` when the hits per period can be read off the text (a count, an
  `e(k, n)`, an `against` of those), else times `n`.
- `shift=` moves its notes as it does any arp's.

## What it lowers to

Nothing new in the net but one key: a hit with an offset carries `"offset": N` on its binding (`[step, note, dur, vel,
{"offset": 320}]` in the share JSON). The engine (djrust `wave::runner`) sounds such a note `N / 960` of a step after its
step, through the same strike plan a ratchet and a flam use, so the browser (wasm), the phone, the booth and the server render
all play it at that sample. A binding with no `offset` is played exactly as before; no pinned CID moves.

Hits that share a step go to sibling nets as every chord does (`hihat`, `hihat-b`): a ring's hit on step 5 at offset 320 and
another part's hit on step 5 are two transitions.

## Decisions

- **Rings, not a random number generator.** The probability is the seeded hash the language already had, applied per
  transition; the polyrhythm is rings in a slot; the arp is two rings joined by a transition. Nothing draws from a stream, so
  nothing depends on the order things are evaluated in.
- **Offsets, not a finer grid.** Moving the whole language to a 48- or 96-step bar would change every net and every CID. A
  per-note offset changes only the notes that need it.
- **`against`, not `cross` or `poly`.** `poly(...)` is already polymeter (sugar.rs) and `cross` is a phrase template's name.
- **Exports snap.** MIDI and MusicXML export (beatscript-cli) still write a hit at its step: an exported tuplet is rounded to
  the sixteenth. Open.

The idea of probability and ring polyrhythms in a music app is common (Euclidean sequencers since Toussaint's 2005 paper "The
Euclidean algorithm generates traditional musical rhythms"); this design is BeatScript's own and borrows no code or text.
Licence: this note and the example are CC0, the code MIT.
