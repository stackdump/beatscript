# Boxes: a program with knobs that never ends

A **box** is an ordinary BeatScript program that declares its own knobs and says what comes after its last bar. There is no `box`
word: a program with a `knob` has controls, a program with a `next` has no end, and a program with both is a box. The face and the
artwork are the host's.

```text
#! beatscript 2
knob cutoff = 460 in 90..3400 exp
knob song = 7 in 0..999999
knob lap = 0 in 0..9999
tempo 126 + song % 15
key em
deck B: bass riff([1 1 1 3 4 5 7], 0.74, song * 100 + lap) inst=acid-bass cutoff=cutoff res=83
section groove 64 bars { deck A: kick x ~ x ~ }
next lap=+1
```

## `knob NAME = N in LO..HI [exp]`

A `let` of one number that says how far it may go, and that the canonical text keeps by name.

* **Turning a knob is changing that number.** There is no other state: the program with the knob at 900 is the text with `= 900`, with
  its own CID, and it can be checked, saved, linked and rendered like any program.
* **Where a name may stand:** wherever a number may be arithmetic. `cutoff=cutoff`, `tempo 126 + song % 15`, `when song % 4 == 0`,
  `riff(p, 0.74, song * 100 + lap)`. Where the grammar takes only a written number (a repeat's count, a section's bars) it is an
  error that says so. What a knob drives is what the text says it drives.
* **When it is heard.** A turn is an edit, so it lands on the next bar line, as every edit does. What the engine can move inside a
  bar it moves at once (the acid voice's `cutoff=`, `res=`, `env=`), and the bar line then changes nothing.
* `exp` is how the dial travels (equal turns, equal ratios); it does not change a value. `LO` must be over 0.
* It is not `knob(3)`. That one reads a controller while the program plays and is in no text; this one *is* text.

## `next NAME=+N`, `next NAME=~`

After the last bar comes the same program with that knob stepped: `+N` counts on (round to `LO` past `HI`), `~` draws the next value
from a hash of this one. The words are a station's. Lap n is a function of the text and n, so every lap is a program with a CID, and
nothing about it depends on a clock or a listener. It lands on the bar line, as `loop` does.

## Gaps against the acid box, by likely audible effect

| | acid.vevr.se | BeatScript today | here |
|---|---|---|---|
| 1 | the 303 plays every bar and the filter never rests | generated acid leaves the bass out of whole sections and never moves its filter | `sweep` on a deck |
| 2 | a new line of accents, slides and octaves; a few steps change every 4 bars, all of it every 32 | `vary` changes pitches only; nothing draws accents or slides | `riff(...)` |
| 3 | knobs heard at once | an edit waits for the bar line | the live move in the engine |
| 4 | short, bright noise drums, an open hat, a crash | no open hat or crash can be written; kits are longer and darker | `open`, `crash`, `kit=606` |
| 5 | nothing over the 303 but drums | generated acid adds a pad, a lead, reverb and `drive 0.4` on the master | written, not generated |
| 6 | never stops, never repeats | `loop` repeats exactly | `next` |
| 7 | dotted-eighth echo on the 303 | `do trick on kind=delay` | nothing new |
