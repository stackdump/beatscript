# Vocal flips: a beat made around a vocal

A **flip** takes a vocal and builds a track around it: the beat in the vocal's key and at its tempo (or at a deliberate change of
speed), arranged around the vocal's phrases, with a move where each phrase ends. This page is the guide (how to choose the vocal,
the style, the speed, the arrangement and the effects so the flip works) and the reference for the `flip` tool, the
`beatscript flip` command and the key-follow check.

**You bring the vocal.** BeatScript never fetches, separates or stores audio. Two routes:

- **Your own stems** (a separated vocal, or a stems set), named by content address: `let vox = stems "sha256:…"`. A program that
  plays them is private unless the audio carries a reuse licence (`license cc0`, `license cc-by`). beatscript.app stores only
  CC0 and Creative Commons content, so it keeps neither the audio nor the program. The booth plays them from your library.
- **Typed lyrics** sung by BeatScript's own formant voice (`sing "…" on melody`). Everything in the track is CC0, so you can share
  it, store it and publish it like any other program.

## The loop

1. **Find the phrases.** `beatscript phrases vocals.wav --name crank` reads the vocal stem, puts it on its beat grid and prints a
   `cue` line for each phrase, with its length and what its loudness says it is (`hook`: the most repeated phrase; `quiet`: talk or
   breath; `silent`). See docs/beatscript/audio.md, "Finding the cue points". Read the list and rename or drop what you won't use.
2. **Know its key.** Measure it: the booth shows a sample deck's detected key, and `djctl key` prints it. If you only have a
   guess, check by ear against a pad in that key.
3. **Flip it.** Call the MCP `flip` tool with the phrases (the text `beatscript phrases` printed), the key and a style. You can also
   run `beatscript flip --phrases crank.cues --key am --style trap`, or in one step from the WAV you have,
   `beatscript flip --wav vocals.wav --name crank --style trap`, which measures the CID, phrases and key itself. It returns the program, its warnings and what it chose: the
   tempo, the speed, the key the vocal is heard in, and each section with its phrase and its end move.
4. **Check, listen, play.** `check` it. The key-follow warning lives in `check`. The beat side (deck B) can be measured with
   `listen`. A `stems` vocal plays in the booth: load the program there. A vocal that is one `audio` file also plays in a browser tab
   at beatscript.app, from the person's own file, which never leaves the browser (menu, your audio); `keylock` is the booth's, so
   there its pitch moves with its speed.
5. **Edit.** The program is plain BeatScript. Swap a phrase's cue, move an end move, or change `key` and the bass and the pad follow
   (they are written as degrees and numerals of the key in force).

Same request, same program: the flip is deterministic in (the vocal's content address or its words, the style, the seed).

## Choosing the vocal

- **Rap and chant flip easiest.** A rhythmic vocal carries its own groove and survives tempo changes and chops. A long sung melody
  limits you more: its notes must sit in the beat's key, and a held note shows every cent of detune after a varispeed.
- **Phrase density.** A dense verse wants a sparse beat (kick, snare, hats, a sub) and short sections. A sparse hook can carry a
  full drop. The flip gives `hook` and `chorus` phrases the full beat with rolling hats, verses the groove without the pad, and
  quiet phrases (intro talk) a breakdown.
- **Clean separation.** Listen to the stem alone before you build on it. Bleed (a snare or a synth stab left in the vocal) will
  fight the new beat. Skip phrases where bleed is loud, or cut a section's `for N bars` short of them. Choose a stem that is mostly
  vocal over one that is louder but dirtier.
- **Pick phrases from the markers.** `intro_talk` makes a good intro over a filtered beat, the hook is the drop, and the verses fill
  between. Avoid phrases that start mid-word: start on the downbeat the grid found, or move the cue by a beat.
- **Check the grid before you trust the seeks.** A cue in bars is only right if the vocal's `bpm` and `offset` are. Compare the
  deck's detected BPM with the one in `# let`, and measure on the real file at its real sample rate (a 48 kHz file read as 44.1 kHz
  drifts 8 %). Tonight a 140 BPM stem loaded by path showed 133.47 until the master moved.

## Choosing the style: tempo, key and speed

### Tempo relations

A vocal fits a style when its tempo, its half or its double lands in the style's range. Counting a 70 BPM vocal's beats in halves
makes it a 140 BPM vocal with the same audio and no speed change. The flip declares the value at that grid (`bpm 140`) and keeps
the cues in seconds, so they don't care which grid is used.

| the vocal | flips well as |
|---|---|
| 135-145 BPM, or 67-73 | **trap** (half-time 808s at 130-160), **half-time dubstep** (138-142), **drill** (138-146): as recorded |
| 110-140 BPM | a **club or house edit**: sped up about 1.1-1.2x (two semitones up is 1.12x), the key moving with it |
| any, slowed | **chopped and screwed**: 0.75-0.8x like a turntable, the pitch falling three to four semitones |
| 75-85 BPM, or 150-170 | **footwork** (155-165), key-locked |
| 120-150 BPM | **phonk** (130-150), **jersey club** (135-145, sped up) |

### Key matching on the Camelot wheel

Keep the beat in the key the vocal is **heard** in, or in its relative major or minor (the same seven notes: A minor and C major).
**A fifth apart ("adjacent", one step round the wheel) is not good enough under a held vocal.** Two records in adjacent keys mix
for a transition, but a bass line and a pad in the neighbouring key rub on the one note they don't share. Tonight an A minor rap
over a D minor 4/4 acid line clashed in key and in feel: its B against the acid line's Bb. The same vocal fit trap in A minor
("Crank Trap"). `check` now warns about exactly this case: an audio value's `key`, against the key in force where a deck plays it,
anything but the same key or its relative.

### Key lock or varispeed

- **Varispeed** (a turntable: the deck's tempo moves its pitch) is the sound of a club edit (up) and of chopped and screwed (down).
  The key moves `12 × log2(ratio)` semitones: 1.12x is +2, 0.8x is −3.86. The flip snaps a varispeed to whole semitones so the beat
  can sit exactly in the new key. An exact ratio (`speed 0.8`) is kept as asked, and the warning gives the cents left over (0.8x is
  14 cents flat of four semitones down). The flip turns the deck's key lock off for a varispeed.
- **Key lock** (a time stretch that keeps the pitch) is for a vocal that must change tempo without changing key: a big tempo jump,
  a sung vocal, or a vocal already in the key you want. A stretch of more than about 15 % starts to smear consonants.
- **Natural**: neither. A vocal at the style's tempo (or its half or double) plays as recorded, which is always the cleanest.

## Arrangement and effects that work

- **Dry vocals, with a move at the end of each phrase.** The vocal sits dry over the beat, and the last bar of each phrase gets one
  move from the DJ catalogue (`macro ID on A`):

  | move | what it does | where it works |
  |---|---|---|
  | `delay` | a delay throw: the last words echo into the next phrase | trap, house, drill |
  | `stutter` | the last beat chopped and repeated | jersey, footwork, trap |
  | `wash` | a reverb wash that swallows the tail | screwed, house, dubstep before a drop |
  | `tape_stop` | the deck winds down (held a bar) | drill, phonk, the bar before a drop |
  | `spin_back` | the record spun back | screwed, phonk |
  | `half_time` | the bar at half speed | jersey, a breakdown |

  Each style rotates through its own list, and the seed picks where the rotation starts.
- **Build, then drop.** A four-bar build (a high-pass sweep and a `riser`) goes before the first hook. The drop opens the filter.
- **The vocoder as an occasional colour, not a coat of paint.** A full robot vocoder over trap was bad tonight. Use
  `do vocoder set modulator=deck:A … on=true` for a bar or a phrase and turn it off again. The flip never turns it on, and it turns
  it off at the start.
- **The beat steps back for the vocal.** Verses get kick, backbeat, hats and the sub, and the pad waits for the hook.

## Hygiene

- **Start clean.** A set leaves pitch faders, a filter insert, the vocoder and a key lock wherever the last program put them. Each of
  those moves the vocal off the key and tempo the program is written in. The flip opens with `do deck pitch deck=A value=0`, `deck
  pitch deck=B`, `do inserts on effect=filter on=false target=A`, `do vocoder set on=false`, `do key lock deck=A on=false` (unless it
  key-locks), and the mixer levels (deck A 0.7, deck B 0.85, crossfader 0.5).
- **Say the vocal's `bpm`.** If it's missing, the booth assumes the master's tempo and every cue in bars lands in the wrong place.
- **One deck, one source.** The vocal is on deck A and the beat is on deck B. A deck that plays audio plays no parts.
- **Measure on the real file.** Phrases measured on a resampled or trimmed copy put the cues in the wrong place on the original.

## Licensing

- **A sampled vocal stays private.** Without a reuse licence the value is `restricted-private`: the flip writes `use restricted`
  and `#! visibility: private`, and the program is never shared, made public or stored on beatscript.app. The audio never leaves
  your machine or your booth.
- **A vocal you may give away** says so (`license cc0`, `license cc-by`), and its flip is as open as that licence allows.
- **The CC0 route** is typed lyrics on the formant voice: `flip` with `lyrics` (one phrase per line) and a `voice` (`robot`,
  `robot-choir`, `android`, `choir-aah`, `choir-ooh`, `soprano`, `bass-choir`, `talkbox`). The same styles, the same arrangement and
  the same end moves apply, and the track is CC0 from end to end, so you can `share` it, store it and play it in a browser tab.
  For a line with a meter of its own, borrow a public-domain phrase (docs/beatscript/found-phrases.md).

## Worked examples

These are modelled on tonight's private booth programs. The content addresses below are stand-ins: no file has them, and no audio
is embedded or linked.

### Crank Trap: a 140 BPM rap as trap, as recorded

The vocal stem is about 136-140 BPM, in A minor. Trap's range takes it as it is, so the beat is in A minor at 140 with a sub-bass on
the root and the half-time snare. The hook is the drop, with a stutter and a delay throw at the phrase ends and a wash out.

```text
flip {vocal: {cid: "sha256:0e5f…", stems: true, bpm: 140, key: "am", offset: 14.95, phrases: [...]}, style: "trap"}
```

```text
#! beatscript 2
#! name: trap flip of crank (am)
#! generator: flip@1
#! visibility: private
use restricted
tempo 140
key am
let crank = stems "sha256:0e5f…" bpm 140 key am offset 14.95s
cue crank.hook at 21.807s
cue crank.verse at 35.521s
...
section hook 8 bars {
  deck A: crank vocals @hook
  deck B: kick kick_main kit=drums-808 | snare backbeat | hihat hats_roll vel=60..95 | bass bassline inst=sub-bass oct=0 decay=900 | harmony chords inst=dark-pad oct=3 vel=45..60
  master: filter off
  at bar 7: macro delay on A
}
```

### Crank Trap II: the same vocal, another seed

`seed` picks another progression, another hat roll, another bass figure and another starting point in the rotation of end moves.
The vocal, its phrases and its key stay the same.

### Crank That (Chopped and Screwed): slowed like a turntable

`style: "screwed"` plays the vocal at 0.8x with its key lock off. The A minor vocal is heard 3.86 semitones down, so the beat is in
F minor (the booth program used 112 against a 136 BPM stem, 0.82x, and F minor). The phrases get washes, stutters, tape stops and
spin backs, over a slow 808.

### Garden Rush: a sped-up house edit

The Garden of Acid vocal is 133.47 BPM in D minor. `style: "house"` lifts it two semitones like a club edit: 149.8 BPM, E minor, a
four-to-the-floor kick, the clap on two and four, offbeat hats. The phrases end with delay throws and washes. The acid version in D
minor with an A minor rap over it is what the key-follow warning now catches.

### The CC0 route

```text
flip {lyrics: ["lamps in the harbor glowing slow", "hold me close", "robots on the road tonight"], style: "house", voice: "choir-aah"}
```

Each line becomes a section: a quiet melody in the key on deck A, the line sung on it, and the house beat on deck B. The track is
`#! license: CC0-1.0`.

## Reference

### The `flip` tool (MCP) and `beatscript flip`

| input | what it is |
|---|---|
| `style` | `trap`, `screwed` (chopped and screwed), `house` (club edit), `jersey`, `drill`, `phonk`, `footwork`, `dubstep` (half-time drop) |
| `phrases` | the text `beatscript phrases` printed: its `# let` line gives the CID, kind, `bpm` and `offset`, and its `cue` lines the phrases |
| `vocal` | or the facts by hand: `{cid, stems, bpm, key, offset, license, phrases: [{name, at (seconds), bars, label}], seconds}` |
| `key` | the vocal's key as measured (`am`, `f#m`, `8A`). The beat follows it |
| `beat_key` | write the beat in this key instead. If it doesn't share the vocal's notes, a warning names the notes that rub |
| `speed` | `natural`, `keylock`, `varispeed`, or a ratio (`0.8`). Default: the style's own |
| `seed` | a number or a word (default 1) |
| `lyrics`, `voice`, `bpm` | the CC0 route: one phrase per line, a formant preset, a tempo |
| `guide` | `true`: answer this page |

It answers `text` (the program), `bpm`, `source_bpm`, `grid_bpm`, `ratio`, `speed`, `shift_semitones`, `vocal_key`, `heard_key`,
`key`, `camelot`, `private`, `sections` (`name`, `bars`, `phrase`, `end_move`), `warnings`, and `check` (whether the program
checks, its CID and its warnings). Nothing is stored.

`beatscript flip --phrases crank.cues --key am --style trap [--speed …] [--seed …] [--beat-key …] [--json]` prints the program
(warnings on stderr). `--wav vocals.wav --name crank` measures the vocal itself: its CID is the sha256 of the file (an
`audio` value: one file, as the booth names it), its phrases are what `beatscript phrases` would print, and its key is detected
(unless `--key` says it). Add `--bpm` and `--offset` when the beat finder misses the grid. The file is read, never sent anywhere.
`--lyrics words.txt --voice choir-aah` takes the CC0 route.

### What a flip writes

- The header: `#! generator: flip@1`, the seed, `#! genre:` (the style), and `#! visibility: private` (a sampled vocal) or
  `#! license: CC0-1.0` (lyrics). Comments then say how the vocal is played and which key the beat follows.
- `tempo`, `key`, the audio value, one `cue` per phrase (in seconds), then the beat's `let` lines: `kick_main`, `backbeat`,
  `hats`, `hats_roll`, `bassline` (degrees of the key, so it follows `key`) and `chords` (numerals).
- `section intro` (hats and the pad behind a low-pass sweep), a section per phrase (the cue and the section share a name), `build`
  before the first hook, and `outro` (a sweep down and a tape stop). Then `arrange` in that order.
- A master `level` and `drive` fitted with `listen` per style, so the beat lands near -14 LUFS with its peaks rounded (BeatScript
  has no limiter). On the CC0 route the sung deck is high-passed at 150 Hz, which leaves the low end to the bass.
- Only lines that already exist: the audio notation (docs/beatscript/audio.md), part lines, `master:` filters, level and drive, `macro` lines and
  `do` calls. Nothing new is lowered.

### Key-follow in `check`

Where a deck plays an audio value with a `key`, `check` compares it with the key in force there (the section's own `key`, or the
program's). A recording played at another tempo without `keylock` is heard transposed, `round(12 × log2(tempo / bpm))` semitones.
Anything but the same key or its relative is a warning, for example: "`crank` is in A minor (8A) and the key here is D minor (7A):
adjacent on the wheel, so its B rub against the key's Bb". The help line says which key to write.

### The booth

The booth (djapp) reaches the same function, `beatscript_api::flip::flip`, from its own MCP and its pad. It has the decoded stems
and its own phrase finder, so it can fill in `phrases`, `bpm` and `key` from the deck. beatscript.app holds no audio, so its MCP
takes the facts.
