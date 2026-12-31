# Hands and changes: a band written as a program

What a small acoustic band needs from the language: notes that are a little early or late, chords that are strummed, chords with their
real names, one rhythm over a row of them, and a tune that suits whatever is under it. Each works alone and in any style. The program they
were made for is the bossa box, `examples/beatscript/box-bossa.beatscript`.

```text
let changes = <[c69 ~] [a7b9 ~] [dm9 ~] [g13 ~]>
let hand = <[x ~ ~ x ~ ~ x ~] [~ x ~ ~ x ~ ~ x]>
deck B: harmony comp(changes, hand, push=2, voices=3) voice-lead inst=nylon-string late=-3..7 strum=3..9 tilt=16 | bass comp(changes, [1 ~ ~ 5 5 ~ ~ 1], push=2, land=root, low=e1) inst=upright-bass len=6 late=-1..7
deck A: snare rim ~ ~ rim ~ ~ rim ~ kit=drums-brushes late=1..9 | hihat x*8 late=-2..8 | clap shaker*8
```

| | written | means |
|---|---|---|
| a hand's timing | `late=-3..7` | each step of the part 3 ms early to 7 ms late, its own by a hash |
| a strum | `strum=3..9` `tilt=16` | a chord's notes 3 to 9 ms apart, lowest first, the last 16% louder than the first |
| chord names | `c69 am11 ammaj9 g13 g7b9 g7b13 g9sus4 bdim7 cmaj9#11` | "Chord names" in BEATSCRIPT.md has all 40 |
| comping | `comp(changes, rhythm, push=2, voices=3)` | the rhythm plays the chord that sounds; two sixteenths before a change it plays the next one |
| a bass line | `comp(changes, [1 ~ ~ 5], land=root, low=e1)` | numbers are tones of the chord |
| a tune over changes | `fit(tune, changes)` | each lasting note goes to the nearest one the chord can hold |
| colour as a number | `rich(changes, 0.5)` | the row plain at 0, rich at 1 |
| a choice as a number | `pick(n, p, q, r)` | the pattern numbered `n` |
| two strings, a kit | `inst=nylon-string` `inst=upright-bass` `kit=drums-brushes` with `rim` and `shaker` | |

## Timing

`late=` is milliseconds and not a share of a step, because a hand is as late at 80 BPM as at 160. It is another thing from `swing=`, which moves
every second sixteenth by the same share, and from `vel=60..90`, which is how hard. The range is a draw with its middle likelier than its ends,
seeded by the part, the bar and the step, so a program plays the same way every time and has the CID of its text. The notes of one step
share a draw. The bound is -50 to 100 ms.

A note can only come before its place if everything else waits: the earliest hand of the whole program is held back on every net, in all its
sections, so no two parts drift. A program with no early hand is not held back. The net carries the offset on the note's binding
(`"nudge"`) and the hold on the project (`"ahead"`); neither is written when it is not set, so no older net or CID changes.

*Not chosen:* a `humanize` with a time in it (`humanize(p, seed, amount)` is a pattern transform, and velocity already); a share of a step
(`late=5%`); a separate word for early.

## Strums

`strum=` is the gap from one note to the next, not the length of the whole roll, so a chord of six takes longer than one of three. Below 0 the
top note is first. A range draws each gap. `tilt=` is how much louder the last note struck is than the first, in percent.

*Not chosen:* `strum=up strum=down` (the sign says it); a list of levels, one a finger (a chord's notes are not a fixed number).

## Chords under a rhythm

`comp` keeps the harmony and the rhythm apart. The row is a pattern, so `transpose`, `<a b>`, a let and a guard all work on it. A numeral stands
where a symbol does. The hit's own steps take marks and chances.

Which notes: `voices=3` leaves out the root, which the bass has, then a plain fifth, then notes under the top one. With `voice-lead` the hand
moves as little as it can and never holds two notes a semitone apart when another shape of the chord avoids it.

*Not chosen:* a `strum pattern` line of its own; slash rhythms (`am9 / / /`), which tie the rhythm to the row; `push` as a mark on the hit (every
hit that reaches a change is the common case, and `push=0` is the rest).

## `fit`, `rich` and `pick`

`fit` is one tune for every song: it is written on a home scale and bends to each chord as little as it can, keeping its ups and downs. A
note shorter than three sixteenths passes, unless it is outside the chord's scale. A tune in a major key fitted to a minor row comes out minor.

`rich` turns a row without changing what it does: a home chord goes 6, maj7, maj9, maj9#11, a dominant 7, 9, 13, one that leads to a minor chord
7, 7b9, 7b13. Write a chord that must stay with a name that has no ladder (`cadd9`, `g7#9`). To change the chords themselves, pick:
`pick(spice * 2, g7, [g7 c#9#11])` is the tritone's substitute from halfway.

`pick` is what makes a density knob: `let some = pick(breeze * 4, [~], x)` is a step that comes in from a quarter up, and a rhythm is written with it
once: `[x ~ some some ~ ~ x ~]`.

## The instruments

`nylon-string` and `upright-bass` are the resonator's ("The resonator" in BEATSCRIPT.md, `ext-resonator.md`), so `bright=`, `structure=` and `decay=` turn them. They are held: a
note lasts for its `len=` and stops, and the next one on the string stops it at once. `drums-brushes` is a small kit: a round kick, brushes for a snare,
a dry hat, a stick on the rim (`rim`) and a shaker (`shaker`). Its hits are notes 37 and 44, which on every other kit are what they always were, and
`check` says so.

## The bossa box

`examples/beatscript/box-bossa.beatscript` is one song of 92 bars with four knobs, and `next song=+1`. Every song is a key, a set of changes, a
rhythm, two tunes, two solos and two lead voices, each counted out of the song's number, so the program has no draw in it but the hands'.

| knob | drives |
|---|---|
| `breeze` | how many of the written steps are played: the guitar's, the drums', the thumb's fifths, the bass's leaning notes |
| `warmth` | the balance of the band (`master: low` and `high`) and the room |
| `pace` | the tempo |
| `spice` | `rich` on every row, and the substitute for the last dominant |

## Not here

* **Grips.** `voices=3 voice-lead` moves like a hand but does not know six strings, so a shape may be one no hand can hold.
* **Reharmonising by rule**: passing diminished chords and substitutes found by the program. They are written into the row where they are wanted.
* **A pan for a part.** Decks have one (`mix`), parts do not.
* **A muted trumpet.** `inst=trumpet` is an open one.
