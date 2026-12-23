# Audio as notation: stems and recordings on a deck

A deck can play a recording the way it plays a net. Until now a program put a recording on a deck with imperative calls:
`at bar 1: do deck file deck=A asset="sha256:…"`, `do deck mute_part deck=A role=melody solo=true`, `every 32 bars from 9: do deck
seek deck=A seconds=86.077`, and mute toggles to fake an arrangement. Those lines say *what the booth does* and when, by song bar. They
do not say *what plays in a section*, so a section made longer, repeated or moved breaks them, and the timeline cannot draw them.

This page is the design and the reference for the notation that replaces them. Four additions, all part of BeatScript 2 (no version
line of their own), all lowered to deck calls the booth already runs, so a program that uses none of them keeps its text, its CID and
its audio.

```text
#! beatscript 2
use restricted
tempo 133.47
let eden = stems "sha256:0e5f3a1c…" bpm 133.47 key dm   # 1. an audio value
cue eden.verse at 86.077s                                # 2. named places in it
cue eden.hook at 105.958s
section groove 16 bars {
  deck A: eden vocals @verse                             # 3. a deck plays it in a section
  at bar 8: deck A: eden vocals @hook                    # 4. with the stems it names
  deck B: kick x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ x ~ ~ ~
}
section break 8 bars {
  deck B: hihat x x ~ x x x ~ x
}
arrange groove break
```

## 1. An audio value: `let NAME = stems "sha256:…"`

```text
let eden = stems "sha256:<64 hex>" [bpm N] [key K] [offset Ts] [keylock] [license TAG]
let pad  = audio "sha256:<64 hex>" [bpm N] [key K] [offset Ts] [keylock] [license TAG]
```

- `stems` is a split track: the CID of a stems set's manifest (drums, bass, other, vocals), what the booth's `deck stems asset=`
  loads. `audio` is one file: a track, a bounce, a library loop, what `deck file asset=` loads.
- **Content-addressed only.** The string is `sha256:` and the 64 lower-case hex digits of the file's bytes (of the manifest, for a
  stems set). A path is an error: the program names the sound by what it is, and the booth finds it through its own asset manifest
  or refuses it by CID. Nothing here fetches a file, and no link, store or repository ever holds the bytes.
- **Rights are a sample's.** With no `license`, the value is `restricted-private`, exactly as `do deck file asset=` is today: the
  program must say `use restricted` (or `#! visibility: private`), `check` says `uses_assets` and `restricted`, it is never shared,
  made public or stored on beatscript.app, and `fork {substitute: true}` refuses it (a recording has no `else` voice). A file you may
  give away says so: `license cc0` or `license cc-by`, and the program is as open as its other assets allow.
- `bpm` is the source's own tempo, the grid its cue points in bars are counted on, and the tempo the deck loads it at. When it is
  not the program's `tempo`, the deck is set to the program's tempo (the booth's `deck tempo`), so the recording plays in time with
  the nets. `keylock` stretches it to the program's tempo and keeps its pitch (the booth's `key lock` and `key tempo` in place of
  `deck tempo`, which changes both): a 93.32 BPM vocal at 133.47 stays in A minor. `key` is said for the reader and the linked data;
  it does not transpose. `offset` is where the source's bar 0 starts, in seconds (default 0).
- **Say the `bpm`.** With none, the deck is not told the recording's tempo, and the booth assumes the master's (a 140 BPM stem loaded by
  path showed 133.47 until the master moved). `beatscript phrases` (below) prints the tempo and offset its grid found.
- It is a `let`, so its name is a name of the program like a section's or a pattern's: it cannot be a word of the language, and a
  second one of the same name is an error.

## 2. Named places: `cue NAME.PLACE at …`

```text
cue eden.verse at 86.077s          # seconds into the file
cue eden.drop  at bar 40 beat 2    # bars of the source's grid: offset + (40 + 2/4) bars at its bpm
```

This is the DJ tier's cue point (docs/dj-language.md), extended: it already named a place in a sample by bars; it now also takes
seconds, and an audio value is a source it can name. A cue point travels **with the program**, not with a deck's hot cues or a
machine's state: the same text plays the same places on any booth that has the file. Bars count from 0, like every position in
BeatScript, and need the value's `bpm` (an error says so otherwise). The canonical text writes seconds with at most three decimals.

## 3. A deck plays audio in a section: `deck A: eden …`

```text
deck A: eden                       # all of it, from the top of the file
deck A: eden @verse                # from a cue point
deck A: eden vocals @verse         # one stem
deck A: eden drums+bass            # several, joined with +
at bar 8: deck A: eden vocals @hook
at bar 0 for 4 bars: deck A: eden @drop
```

A deck line whose first word is an audio value's name plays that value. The meaning, which the lowering makes exact:

- **It starts where it is.** In a section, from the section's first bar (or its own `at bar N`, a bar of the section, as any line's):
  the deck seeks to the cue (the top of the file, or its `offset`, with none), takes the stems it names, and plays.
- **Every entry is a new start.** Each play of the section does it again: a section repeated, looped or lengthened starts the
  recording at its cue every time it is entered, and a longer section plays on further into the recording. Nothing counts song bars.
- **Silent where nothing says it plays.** A deck that plays audio anywhere in the program pauses at the first bar of each section
  that names no audio for it from that bar, and where a line's `for N bars` ends. So an arrangement is the arrangement of the
  recording too.
- **Outside every section** the line plays the whole song from its start, as a part line outside every section does.
- **One deck, one kind of source.** A deck that plays an audio value plays no parts in that program (an error at the part line): a
  deck holds a recording or a net. Play the nets on the other deck.
- It takes `at bar N` and `for M bars` (whole bars) and no other time word: a recording plays from where it starts until something
  else is said, so `every 16 bars:` would only be a second, hidden arrangement.

## 4. Stems as notation: `eden vocals`, `eden drums+bass`

The stems are the four of a stems set: `drums`, `bass`, `other`, `vocals`, in any order, each once. None named is all four. They
are chosen, not mixed: the named stems sound and the others are muted **in phase** (one playhead), which is the booth's
`deck stem_select`. A stem selection on an `audio` value (one file) is an error: it has no stems.

## The lowering

Every audio line becomes deck calls of the control registry, as flat lines at the line's own time, before the compiler reads the
program. The program stays the one source of truth: renders, the booth and the browser all start from the same lowering, and the
lowering is a pure function of the text.

| the program says | the booth is sent, on that bar line, in this order |
|---|---|
| the deck's first audio value (once, when the program starts) | `deck stems deck=A asset="sha256:…" bpm=133.47` (or `deck file deck=A asset=…`), and `deck tempo deck=A bpm=<tempo>` when the program's tempo is not the value's (with `keylock`: `key lock deck=A on=true`, `key tempo deck=A bpm=<tempo>`) |
| `deck A: eden vocals+bass @verse` | (`deck stems …` again only when the deck's previous audio line named another value, round the loop when the song loops), `deck seek deck=A seconds=86.077`, `deck stem_select deck=A stem=vocals quant=now`, `deck stem_select deck=A stem=bass add=true quant=now`, `deck play deck=A` |
| `deck A: eden` (no stems) | as above with all four stems selected: `stem_select stem=drums`, then `bass`, `other`, `vocals` with `add=true` |
| a section that names no audio for deck A from its first bar | `deck pause deck=A` at that bar |
| `for 8 bars` on an audio line | `deck pause deck=A` where it ends (unless another of the deck's lines starts there) |

`check` lists these calls as the program's controls like any `do` line, and the **timeline report** draws each audio line as a block
on an audio lane `A.eden` (`kind: audio`, its `sample` the value's name, `params` its `stems` and `cue`), never the calls.

The offline render has no sample deck: as for any booth call, the program checks there, and `check` says the deck calls are not
played there. beatscript.app's page plays an `audio` value from the person's own file (next section), not a `stems` set.

A load where the deck's value **changes mid-song** is a warning in `check` ("deck A changes from `eden` to `crank` here: the booth
decodes …"): a decode can take longer than a bar, and a booth that has not finished decoding plays the seek and the play on the old
recording. Give the second value its own deck where you can.

## In the browser: your audio

On beatscript.app, **menu, your audio** (or a file dropped on the page) adds an audio file from the device to the page. The page reads
it, takes its SHA-256, decodes it and shows its name, its length and the `let` line to insert. A program that names that hash then
plays it, on the engine source, on the program's grid. **The file never leaves the browser**: no request carries it, its samples, its
name or its hash (`site/test/local-audio-browser.mjs` plays one and reads every request).

- **What plays:** `audio` values with `bpm`, `offset`, cues, `at bar N`, `for N bars`, rests, and the deck's mixer lines. With a `bpm`
  that is not the program's tempo the recording is sped up or slowed down, and its pitch moves with it, as `deck tempo` says.
  **Not yet:** `keylock` (the pitch moves) and `stems` sets; `check` says so at the line.
- **Where it is kept:** in this browser's own storage (IndexedDB), under its hash, until **Remove from this browser** or until the browser
  clears the site's data. A browser with no room, or a private window, plays it until the tab is closed.
- **A file that is not there:** the rest of the program plays, and a strip names the file that is needed (its name in the program and the
  start of its hash). Choose it and it comes in where it would be by then. Another file in its place is said to be another file.
- **Limits:** the decoded audio may take 256 MB on a computer (about 11 minutes of stereo) and 96 MB on a phone or tablet (about 4);
  past that the page says how much would fit.
- **Privacy:** a program that names audio with no reuse licence is private, as above. It is not shared, stored or rendered on the
  server, not sent to a paired phone, and the page's report to an assistant's session (MCP `get`) says only that a private program is
  open: no text, no hash. If the person pastes the program into a chat themselves, the hash goes with the text.

The code: `site/web/js/local-audio.js` (files), `audio-deck.js` (the clock and the starts, in the audio thread), `local-audio-model.js`
(the rules), and the engine's own sample deck in djrust (`src/wasm/audio.rs`), the one the booth uses.

## Finding the cue points: `beatscript phrases`

Picking phrases by ear in a five-minute vocal is slow. `beatscript phrases FILE.wav --name crank [--bpm 140 --downbeat 14.95]` reads a
recording (a vocal stem works best), puts it on its beat grid (the tempo and bar 1 given, or found from the signal), and prints the
cue points to paste in:

```text
# phrases of `crank`, found from its loudness on the beat grid (a suggestion: read, rename, keep what you use)
# let crank = stems "sha256:..." bpm 140 offset 14.95s
cue crank.intro_talk at bar 0   # 10 bars, quiet
cue crank.hook at bar 10   # 8 bars, the most repeated phrase (5x)
cue crank.chorus_a at bar 18   # 8 bars, repeated 2x
...
# cue crank.dip at bar 113   # 1 bars quieter (-31.2 dB)
cue crank.outro at bar 133   # 3 bars, silent
```

It is `djengine::phrases`, deterministic and model-free: the loudness of every bar and of each of its sixteenths; each bar active,
quiet (more than 12 dB under the loud level) or silent; an active stretch cut into 8-bar phrases from where it starts, carried across a
dip of up to two bars (reported as a mark of its own); phrases with matching sixteenth contours grouped, the group heard most often (at
least three times) called `hook`. Those labels come from loudness alone. They are suggestions, not facts: rename what you keep. The booth
has the better grid (Beat This!) and the decoded stems; it is the place for a `phrases` tool in its own MCP (djrust-vevr-se), using
the same function. beatscript.app never holds the audio, so its MCP has no such tool.

## What it replaces

The motivating program, "Garden of Acid", in the new notation. It is a private program on private stems, so the text here carries a
stand-in content address (no file has it) and the real program stays with its owner; `examples/beatscript/audio-stems.beatscript` is
the same shape with a CC0 license, and `crates/djlive/tests/audio_notation.rs` pins what it lowers to:

```text
#! beatscript 2
#! name: Garden of Acid
#! visibility: private
use restricted
tempo 133.47
key dm
let eden = stems "sha256:0e5f3a1c9b2d4e6f8a0b1c2d3e4f5a6b7c8d9e0f1a2b3c4d5e6f7a8b9c0d1e2f" bpm 133.47 key dm
cue eden.verse at 86.077s
cue eden.hook at 105.958s
let acid = d2 d2! ~ d3^ f2 ~ d2 c3^ d2 ~ a2! d2 ~ f2^ g2 d2
let acid2 = d2 ~ d3! d2 ~ f3^ d2 ~ a2 a2! ~ c3^ d2 ~ g2! f2^
section intro 8 bars {
  deck B: kick x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ kit=drums-v8 | hihat ~ ~ x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ x ~ | bass <acid acid2> inst=acid
  master: filter lp 600 -> 16000 over 8 bars
}
section groove 16 bars {
  deck A: eden vocals @verse
  at bar 8: deck A: eden vocals @hook
  deck B: kick x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ kit=drums-v8 | hihat ~ ~ x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ x ~ | clap ~ ~ ~ ~ x ~ ~ ~ ~ ~ ~ ~ x ~ ~ ~ | bass <acid acid2> inst=acid
}
section break 8 bars {
  deck B: hihat x x ~ x x x ~ x x x ~ x x x ~ x kit=drums-v8 | bass acid2 inst=acid
  master: filter hp 1200 -> 20 over 8 bars
}
arrange intro groove break
loop
do mixer deck=B volume=0.85
do mixer crossfader=0.5
do vocoder set modulator=deck:A carrier=synth preset=acid mix=0.7 shift=-4 on=true
do vocoder set notes=[D2, A2, D3]
```

Seven `every 32 bars from N` lines and three mute toggles are gone: the sections say where the vocals play, and a deck with no audio
in a section rests, so the vocoder (whose modulator is deck A) is quiet with it.

## Decisions and open questions

- **`cue`, not a new `mark` statement.** The DJ tier already had `cue SOURCE.NAME at bar N` for a named place in a source; markers
  are the same idea, so the one statement takes seconds too. (Open: Matt may prefer `mark`.)
- **`@verse` for "from this cue".** It reads as "at", and `@` was already a word's first character for phrasebook ids, so it adds no
  token. A cue name is lower-case letters, digits and `_`.
- **Re-seek on every section entry** rather than "carry on from where the recording was". A section's meaning does not depend on
  what played before it, which is what makes a section movable. (Open: a `~` or `continue` form for "keep playing" may be wanted.)
- **Stems are selected, not leveled.** `stem_level` stays a `do` call; per-stem gain is not notation yet.
- **Loads go when the program starts** (the deck's first value), and where the value changes. The booth decodes off its window's
  thread, so the deck must hold a seek, a stem selection and a play that arrive while its load is still decoding (djrust-vevr-se).
- **Not done:** `jump eden.verse` (a cue jump on the deck mid-line) is still refused; a library loop on the loop row is still
  `row: clip`.

## Two recordings at once (the Crank That break)

Garden of Acid's break wants vocal phrases from a second track (Crank That stems, 93.32 BPM, A minor) beside the Simpsons vocals on
deck A, trading robot (the vocoder) and dry every two bars, stretched to 133.47 with key lock. Tried live by swapping deck A's file
mid-loop, it failed: the decode took more than a bar, the seeks and plays landed on the other recording, the bar-1 reload superseded the
pending decode, and `deck file` answered "decoding" and never applied. What this notation does about it, and what it leaves to the booth:

- **Now:** `keylock` (the stretch with its pitch kept); the warning above where a deck's value changes mid-song; the advice to give each
  recording its own deck. With two decks of audio, deck B can't play the nets in the same program (one deck, one kind of source).
- **Booth, next (djrust-vevr-se):** a deck must hold a seek, a stem selection and a play that arrive while its load is decoding, and
  say so (a warning on the control socket, the app's toast) when a decode is superseded and never applies. Every audio value a program
  names can be decoded when the program loads, so a later switch is instant.
- **Open:** a third place for a recording that steals no deck. Either the loop row plays an audio value (`row: crank vocals @hook`,
  a clip slot that takes a stems set) or the vocoder's modulator names one (`vocoder <- crank vocals`, which today takes
  `deck:A` or `clip:NAME`). Both are booth work first; the notation follows the booth's verbs, as `row: clip` did.

The fixture with the Crank That break waits for that booth work. Until then, the break can be written with deck A switching between
the two values (it checks, with the warning), which is what failed live.
