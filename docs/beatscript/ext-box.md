# Boxes: a program with knobs that never ends

A **box** is an ordinary BeatScript program that declares its own knobs and says what comes after its last bar. There is no `box`
word: a program with a `knob` has controls, a program with a `next` has no end, and a program with both is a box. The face and the
artwork are the host's.

The whole acid box, `examples/beatscript/box-acid.beatscript`:

```text
#! beatscript 2
# The acid box: two knobs, a song number, and no end. keep: 0 wanders, N holds the line's Nth phrase of 4 bars.
knob cutoff = 462 in 90..3420 exp
knob res = 83 in 42..93
knob song = 7 in 0..99999
knob lap = 0 in 0..9999
knob keep = 0 in 0..160000
tempo 126 + song % 15
key gm

let hats = [[~ ~ open ~]*4, [x. x x x]*4]
let roll = [~ [x. x. x. x.] [x. x. x x] [x x x! x!]]

# the 303: an endless drawn line in one of four scales, on a saw two songs in three, else a square; or one phrase of it, kept
def line(scale, notes) {
  deck B: bass transpose(jam($notes, 0.74, song, 64, lap * 64), song % 9) oct=1 inst=acid-bass cutoff=cutoff res=res env=30 accent=60 decay=120 glide=45 len=1 when song % 4 == $scale and song % 3 != 2 and keep == 0
  deck B: bass transpose(jam($notes, 0.74, song, 64, lap * 64), song % 9) oct=1 inst=acid-square cutoff=cutoff res=res env=30 accent=60 decay=120 glide=45 len=1 when song % 4 == $scale and song % 3 == 2 and keep == 0
  deck B: bass transpose(jam($notes, 0.74, song, 4, keep * 4 - 4), song % 9) oct=1 inst=acid-bass cutoff=cutoff res=res env=30 accent=60 decay=120 glide=45 len=1 when song % 4 == $scale and song % 3 != 2 and keep > 0
  deck B: bass transpose(jam($notes, 0.74, song, 4, keep * 4 - 4), song % 9) oct=1 inst=acid-square cutoff=cutoff res=res env=30 accent=60 decay=120 glide=45 len=1 when song % 4 == $scale and song % 3 == 2 and keep > 0
}

# eight bars of drums: in the last the kick may drop out and a snare may roll; a loud eight opens on a crash
def push(from, hits) {
  at bar $from for 8 bars: deck A: kick every(8, [choose [x*4 ~] weights 2 3], [x*4]) seed=song * 10 + lap kit=drums-606 | hihat $hits | clap ~ x ~ x | snare every(8, [choose [roll ~] weights 11 9], [~]) seed=song * 10 + lap
}
let loud = <[hats, crash] hats hats hats hats hats hats hats>

section lap64 64 bars {
  line(0, [1 1 1 3 4 5 7])
  line(1, deg(1 1 1 b2 3 5 6 7))
  line(2, deg(1 1 1 3 b5 5 7))
  line(3, [1 1 1 2 3 5 7])
  at bar 0 for 8 bars: deck A: kick x*4 kit=drums-606 when lap == 0
  at bar 0 for 8 bars: deck A: hihat [~ ~ open ~]*4 when lap == 0
  push(8, hats)
  push(16, loud)
  push(24, loud)
  at bar 32 for 8 bars: deck A: kick x*4 kit=drums-606 | hihat [~ ~ open ~]*4
  push(40, loud)
  push(48, hats)
  push(56, loud)
  duck B under A.kick 7db release=160ms
}
arrange lap64

do acid deck=B sweep=lfo sine 16 bars depth=0.45
do trick on kind=delay deck=B beats=0.75 feedback=0.38 amount=0.2
next lap=+1
```

## `knob NAME = N in LO..HI [exp]`

A `let` of one number that says how far it may go, and that the canonical text keeps by name.

* **Turning a knob is changing that number.** There is no other state: the program with the knob at 900 is the text with `= 900`, with
  its own CID, and it can be checked, saved, linked and rendered like any program.
* **Where a name may stand:** wherever a number may be arithmetic. `cutoff=cutoff`, `tempo 126 + song % 15`, `when song % 4 == 0`,
  `jam(p, 0.74, song, 64, lap * 64)`. Where the grammar takes only a written number (a repeat's count, a section's bars) it is an
  error that says so. What a knob drives is what the text says it drives.
* **When it is heard.** A turn is an edit, so it lands on the next bar line, as every edit does. What the engine can move inside a
  bar it moves at once (the acid voice's `cutoff=`, `res=`, `env=`), and the bar line then changes nothing.
* `exp` is how the dial travels (equal turns, equal ratios); it does not change a value. `LO` must be over 0.
* It is not `knob(3)`. That one reads a controller while the program plays and is in no text; this one *is* text.

## `next NAME=+N`, `next NAME=~`

After the last bar comes the same program with that knob stepped: `+N` counts on (round to `LO` past `HI`), `~` draws the next value
from a hash of this one. The words are a station's. Lap n is a function of the text and n, so every lap is a program with a CID, and
nothing about it depends on a clock or a listener. It lands on the bar line, as `loop` does.

## A lap is one section

A section has its own clock: a pattern starts from its first bar every time the section plays. A line that should run on for 64 bars
while the drums come and go under it is therefore one 64-bar section, with the drums placed over it (`at bar 8 for 8 bars: deck A: ...`),
not eight sections of eight. A `duck` in the section is keyed by a kick placed anywhere later in it.

## Notes a 303 needs told

`len=1`. A tonal part's notes are two steps long, which on the acid voice leaves no gap between sixteenths: every note runs into the
next. With `len=1` the gate falls before the next step, and only a `^` runs on.

## `do acid`

`do acid deck=B sweep=S` moves the filter of every acid voice on the deck by S octaves (-4 to 4) from where its notes put it, and takes a
ramp or an lfo as any `do` line. It stays until another line sets it. `do acid deck=B cutoff=900 res=80` turns the voice's own knobs for
the notes from there on; in a box write the knob in the part instead, so the text says what is heard.

## `jam(pool, density, seed, bars, from)`

A line of sixteenths drawn from `pool`, with accents, slides and octaves. A few steps are redrawn every 4 bars and all of it every 32. The
line has no end; `bars` (default 32) is how much of it is written out and `from` (default 0) the bar of it to start at. So a lap that starts
at `lap * 64` goes on where the last one stopped, and `jam(p, 0.74, song, 4, keep * 4 - 4)` holds one phrase of it for as long as wanted.

## `open` and `crash`

Two more words for a drum step, beside `x`: the open hat and a crash cymbal, with the marks a hit takes (`open!`, `crash.`). They are
notes of the kit, so they go in any drum part. `drums-606` (short, bright, noise over a fast falling kick) is the one kit with a crash of
its own; another plays its open hat there and `check` warns. A `let open` or `let crash` still means what it says.

## Gaps against the acid box, by likely audible effect

| | the acid box | BeatScript before | here |
|---|---|---|---|
| 1 | the 303 plays every bar, each note let go before the next, and the filter never rests | generated acid leaves the bass out of whole sections, holds every note two steps and never moves its filter | `len=1`; `do acid sweep=` with an lfo or a ramp |
| 2 | a new line of accents, slides and octaves; a few steps change every 4 bars, all of it every 32 | `vary` changes pitches only; nothing draws accents or slides | `jam(...)` |
| 3 | knobs heard at once | an edit waits for the bar line | the live move in the engine |
| 4 | short, bright noise drums, an open hat, a crash | no open hat or crash can be written; kits are longer and darker | `open`, `crash`, `kit=drums-606` |
| 5 | nothing over the 303 but drums | generated acid adds a pad, a lead, reverb and `drive 0.4` on the master | written, not generated |
| 6 | never stops, never repeats | `loop` repeats exactly | `next` |
| 7 | dotted-eighth echo on the 303 | `do trick on kind=delay` | nothing new |

## The face

`https://beatscript.app/boxes/acid/beatscript/` (`site/web/boxes/acid/beatscript/`) is a page for this program: two dials, a tongue to press and sixteen lights, on the editor's own engine. It holds no
state but the program's text. The dials edit `cutoff` and `res`, a tap edits `song`, a hold edits `keep`, and "Open this in BeatScript"
is a link that carries the text. `node examples/boxes/acid/build.mjs WASM_DIR OUT_DIR` writes it as a folder that plays with no internet
once it has been opened.
