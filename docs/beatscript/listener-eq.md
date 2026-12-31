# The listener's EQ

Three knobs, Low, Mid and High, on what you hear on this device. They are yours, not the program's: turn the bass down for a small
speaker, or the highs up for a car.

**Nothing about the program changes.** Its text, its CID, every render, download and stem, and what `listen` measures are the same with
the knobs anywhere.

- **In the editor** they are in the sound settings (the gear), under the auto master. The player a new visitor sees has the same gear.
- **On the radio** they are behind the `eq` key, which is lit while the EQ is on.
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

## Where it is

It is one stage in the engine library, `src/fx/listener_eq.rs` in [djrust](https://github.com/stackdump/djrust), and it sits at the
output of each player: beside the page's sound in a browser, and before the speaker in the app. It works on the live engine, on a
render and on the server's stream alike, and over a segue.

- **Not covered:** the embeds and the npm players, the iPad app, and what the phone sends to a HEOS speaker.
- A video or audio recording made in the editor is the program's sound, without the knobs.
