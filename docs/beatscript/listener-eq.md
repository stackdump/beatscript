# The listener's EQ

Three knobs, Low, Mid and High, on what you hear on this device. They are yours, not the program's: turn the bass down for a small
speaker, or the highs up for a car.

**Nothing about the program changes.** Its text, its CID, every render, download and stem, and what `listen` measures are the same with
the knobs anywhere.

- **In the editor** they are in the sound settings (the gear), under the auto master. The player a new visitor sees has the same gear.
- **On the radio** they are behind the owl's right wing, marked `eq`, which glows while the EQ is on.
- **In the Android app** they are in the menu, under Sound.

Each goes 9 dB up or down. Reset puts all three at 0. The setting is kept on the device: one for the site in this browser, one for the
app on this phone.

## What it does

| knob | what it is |
|---|---|
| Low | a shelf under 250 Hz |
| Mid | a wide bell at 1 kHz |
| High | a shelf over 4 kHz |

They are the same three bands as a deck's own `low`, `mid` and `high` in a program, and the same filters, in the same dB, as
`master: low +3db`, `mid` and `high` write for the whole mix ([the master bus](https://beatscript.app/docs/BEATSCRIPT.md)).

The order is: the program and its master, then the [auto master](https://beatscript.app/docs/beatscript/auto-master.md), then these
knobs, then a limiter that holds true peaks at -1 dBTP. So a boost cannot clip, and the auto master, which comes first, does not hear
the knobs and does not undo them. A big boost on a loud track makes the limiter work: it gets denser rather than much louder.

**At 0 there is no EQ at all.** The sound is the same samples as without one. Turning a knob fades the stage in over about 20 ms and
glides to the new gain, so there is no gap and no click, and starting a track is not delayed.

## Write to code

In the editor, the **Write to code** key under the sliders puts the setting in the program, for everyone who plays it, and sets the
sliders to flat. Low +3 and High -2 become

```text
master: low 3db
master: high -2db
```

- **It edits the text, it does not rewrite it.** Comments, headers, spacing and every other line stay. New lines go under the last
  `master:` line, or under the settings at the top.
- **A band the program sets already is moved by the slider's dB**, everywhere it is set: `low 2db` and a slider at +3 make `low 5db`; a
  ramp is moved at both ends, an lfo at its center. A sum past 9 dB is held at 9, and the page says so.
- **What it cannot reach it says**: a value made inside a `def`, a `repeat` or an import stays as written. When a held line (`for 2 bars`)
  ends, its band goes to 0 dB.
- **You should not hear the press.** The live engine has the new program on the next bar, a render or a stream at the next Play, and
  until then the page goes on adding the EQ. The two are not the same samples. Written, the EQ is before the program's own limiter; on
  the sliders it is after the page's volume, which leaves it room. A few dB on a mastered track come out within about half a dB; all
  three at +9 on a loud one come out about 2 dB quieter written, because its limiter holds the boost.
- **Pressed while the live engine plays a program that moves that band itself**, the band can differ until the line comes round again: a
  ramp starts over on the next bar, and an `at bar` or a section's line that has gone by does not play twice, so the band sits at the
  slider's dB alone until then. Stop and Play has it as written.
- **One undo takes it back**: the text is what it was, and the sliders have the setting again. Redo writes it again.
- It is off while the sliders are flat and while the program has errors. The radio has no such key: there is no text to write into.

## Where it is

It is one stage in the engine library, `src/fx/listener_eq.rs` in [djrust](https://github.com/stackdump/djrust), and it sits at the
output of each player: beside the page's sound in a browser, and before the speaker in the app. It works on the live engine, on a
render and on the server's stream alike, and over a segue.

- **Not covered:** the embeds and the npm players, the iPad app, and what the phone sends to a HEOS speaker.
- A video or audio recording made in the editor is the program's sound, without the knobs.
