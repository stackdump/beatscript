# The auto master

A program that sets no master of its own is finished for you: its loudness is brought near -14 LUFS, its low end is kept in the
middle, and its peaks stay under -1 dBTP. It is on by default for every program, in every place that plays or renders one, so
one track follows another at about the same loudness.

**The program does not change.** Its text and its CID are what they were. What you hear is not: a program written before the
auto master sounds different with it, mostly in level.

## What it does

First on the master bus, before the bus's own stages ([the master bus](https://beatscript.app/docs/BEATSCRIPT.md)):

| stage | what it does | its limits |
|---|---|---|
| tone | a fixed EQ for the genre, from its [targets](#the-targets) | at most 3 dB a band. It does not listen to the track, so a track made dark on purpose stays dark. Today every genre's is flat: generator 8 makes its tracks inside the targets, so there is nothing to correct |
| low end | what is under 120 Hz is mono | the rest of the stereo image is left alone |
| glue | a light compressor | at most 1.75 dB |
| level | one slow gain toward -14 LUFS | at most 6 dB either way, rising 0.25 dB a second. It does not follow quiet passages, so a breakdown stays down and a drop stays a drop |

The limiter after it is the one the master bus always had, at -1 dBTP.

It cannot fix a mix. A bass that covers the kick is still over it, and hats that are too loud are still too loud.
[Polish a mix](https://beatscript.app/docs/polish.md) says how to find and fix those: `listen` measures the mix before the auto
master as well as after it, so a weak mix is not hidden.

## Turning it off, or setting your own

```text
master: auto techno        name the genre
master: auto off           no auto master: the mix as written
master: comp 0.5           a master of your own: the auto master stays out
master: low +3db           a tone: the auto master stays on, and the lows are 3 dB up
```

- **A program with its own master keeps it.** Any of `master: trim`, `comp`, `loudness`, `limit`, `tape` or `noise`
  counts as one. `master: level`, `filter`, `reverb`, `delay`, `crush` and `drive` are effects and do not. To have both, write
  `master: auto on` as well: your `comp` and `loudness` then replace its glue and level, and the rest stays.
- **Tone is not a master.** `master: tilt`, `low`, `mid` and `high` say how the track should sound, not how loud it is or how its peaks are held, so the auto
  master stays on. The tone is added to what the auto master does, after everything in it that listens: it is heard as it is
  written, and the auto master does not turn it back. The level it works to is the mix's before the tone, so a dark track ends
  a little under -14 LUFS, and one with its lows up ends over it.
- **It is decided once, for the whole track.** A line in one section, a ramp, an lfo or `for 4 bars:` counts as the word it is; the
  auto master never comes or goes in the middle of a track.
- **A listener can turn it off** without touching the program: the sound settings in the editor (the radio follows them), the checkbox
  on an embed, `auto-master="off"` on the npm players, `?master=off` on a render's URL, `beatscript render --no-auto-master`.
- The genre comes from the program's text only: `master: auto GENRE`. A track from generator 8 says it. Without one the tone
  stage is flat.

## Where it plays

It is one stage in the engine, started by the same call everywhere: the browser, the server's render, a phone and a render at home
play the same stage with the same settings. It uses nothing but the program: no clock, and nothing the listener does.

- **Radio.** Each track starts it afresh, so a track sounds the same whatever played before it.
- **Stems.** Normal stems go through it with the gains it gave the mix, so they still add up to the master. Dry stems do not
  have it. `manifest.json` says so in `auto_master`.
- **The DJ booth** plays a live set through its own master, so there it is off.
- **Not covered:** the Wheel voice, and spoken samples on the web page, join after the master bus, as they always did. A loud
  Wheel can take the peak a tenth of a dB over -1 dBTP.
- **A program's own `assert level` lines** compare the mix as it is written, so `beatscript test` answers what it always did.

## The targets

One table, by genre: tone in six bands, stereo width, the width of the low end, the bass over the kick, and the largest step in
loudness from one section to the next. The auto master corrects toward it, `listen` warns with it, and `beatscript balance` holds
the generator to it. It is `src/fx/master_targets.rs` in [djrust](https://github.com/stackdump/djrust).

**The targets are provisional.** They come from measurements, not from listening. Acid has a reference track set of its own; the
other genres are held to the median of their family, which says a track is unlike its family, not that the family is right.

## Before and after

The seeded generator, 23 genres, whole songs, measured with `listen`:

| | generator 7, no auto master | generator 7, auto master | generator 8, auto master |
|---|---|---|---|
| songs | 69 | 69 | 115 |
| loudness, quietest to loudest | -15.3 to -13.1 LUFS | -14.1 to -13.3 LUFS | -14.0 to -13.4 LUFS |
| highest true peak | -2.1 dBTP | -1.1 dBTP | -1.0 dBTP |
| songs outside the balance targets | in all 23 genres | the same | none |

What was outside on generator 7: acid's tone (too much between 250 Hz and 500 Hz and above 2 kHz, too little bass) and trap's
(too dark), reggae's lower middle in one song, and in every genre a step of more than 6 LU between two sections. The auto master
does not change those. Generator 8 does, in the mix.

### Generator 9: room over the loudness

Loudness, tone and true peak do not say whether a track is squashed. Generators 6 to 8 put `master: drive 0.4` on both decks, a
distortion, and every genre's full sections lost their peaks: the auto master then set a flat track to the same -14 LUFS as an open
one. Generator 9 has no drive. Each genre's drops, choruses and verses, five seeds, true peak less loudness:

| | generator 8 | generator 9 |
|---|---|---|
| techno | 8.3 dB | 11.5 dB |
| dnb | 7.4 dB | 12.3 dB |
| acid | 7.1 dB | 11.0 dB |
| funk | 8.0 dB | 12.1 dB |
| middle of the 23 genres | 8.7 dB | 12.0 dB |
| the acid, deep and dnb boxes, for comparison | 12.4 to 12.6 dB | |

`beatscript balance` now fails a song whose full section has less than 10 dB.
