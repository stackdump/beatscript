---
name: beatscript-vocal-flips
description: Build a track around a vocal with BeatScript's MCP (beatscript.app/mcp, the booth's MCP). Use when the user wants to flip, remix or make a beat for a vocal they provide (their own stems or a separated acapella, by content address), a trap / chopped-and-screwed / house club edit / jersey / drill / phonk / footwork / half-time dubstep version of a vocal, a beat in a vocal's key, or a CC0 track sung by BeatScript's formant voice from typed lyrics. Also use when a vocal and a beat clash in key, or when choosing between key lock and varispeed.
---

# Vocal flips with BeatScript

A flip is a beat made around a vocal: in its key and tempo (or a deliberate change of speed), arranged around its phrases, with
a move at the end of each phrase. The BeatScript MCP's `flip` tool writes the program. This skill is how to drive it well. The
full guide is `flip` with `guide: true`, the MCP resource `beatscript://guides/vocal-flips`, or https://beatscript.app/docs/flip.

## Ground rules

- **The user provides the vocal.** Never fetch, rip or separate audio for them. They name their stems by content address
  (`sha256:…`) and play them in their booth, where the audio is.
- **A sampled vocal stays private.** Without a reuse licence (cc0, cc-by) the program is `use restricted` and
  `#! visibility: private`. Do not `share`, `render` or store it on beatscript.app; it will refuse anyway. Use `push_private` to
  send it to their booth or phone.
- **For a public track, take the CC0 route**: `flip` with `lyrics` (one phrase per line) and a formant `voice`.

## The loop

1. **Get the facts.** Ask for what `beatscript phrases vocals.wav --name NAME` printed (the cue lines and the `# let` line), and the
   vocal's key as the booth or `djctl key` measured it. Do not guess the key: a wrong key is the commonest bad flip.
   With a shell and the WAV, `beatscript flip --wav vocals.wav --name NAME --style trap` measures the CID, phrases and key in one
   step.
2. **Read the vocal.**
   - Rap and chant flip easiest. A sung melody needs its key matched exactly, and a varispeed shows every cent of detune.
   - Dense verses want a sparse beat. A sparse hook can carry a full drop.
   - Skip phrases with loud bleed (a snare or a synth left in the stem). Start phrases on a downbeat.
   - Check the deck's detected BPM against the `# let` line before trusting cues in bars, and measure on the real file at its real
     sample rate.
3. **Pick the style by tempo.**
   - 135-145 BPM, or half (67-73): `trap`, `drill` or `dubstep` (half-time), as recorded.
   - 110-140 BPM: `house` as a sped-up club edit (about 1.12x, two semitones up, the key moving with it), or `jersey`.
   - Any tempo: `screwed` (0.8x like a turntable, the pitch about four semitones down, the beat following).
   - Fast or slow: `footwork` (155-165, key-locked) or `phonk` (130-150).
4. **Keep the key.** The beat follows the key the vocal is heard in. Only the same key or its relative major/minor is safe. A fifth
   apart ("adjacent" on the Camelot wheel) still rubs under a held vocal: an A minor rap over D minor acid clashed (B against Bb).
   Pass `beat_key` only on purpose, and read the warning.
5. **Key lock or varispeed.** `speed: varispeed` for the club-edit and screw sound (whole semitones, so the beat stays in tune).
   `speed: keylock` for big tempo jumps and sung vocals. `natural` when the vocal already fits, which is the cleanest.
6. **Call `flip`**, then read `warnings`, `check.warnings`, `heard_key` and `sections`. Change `seed` for another beat on the same
   vocal.
7. **Shape it.** Keep the vocal dry. Put one move at each phrase end (`macro delay|stutter|wash|tape_stop|spin_back|half_time on
   A`) and a build before the first hook. Use the vocoder only as an occasional colour for a bar or a phrase, never a coat over the
   whole track: a full robot vocoder over trap sounded bad.
8. **Hygiene.** The flip opens by resetting the booth: pitch faders to zero, the filter insert off, the vocoder off, key lock off
   unless it key-locks, and the mixer levels. Keep those lines when editing.
9. **Hear it.** `check` the text. `listen` measures only the beat (no sample deck off the booth). The user plays the vocal in the
   booth: `push_private` it, or have them load it.

## Worked shapes (from real sessions)

- **Crank Trap**: a 140 BPM A minor rap, `style: trap`, natural. A sub on the root, a half-time snare, rolling hats on the hook, a
  stutter and a delay throw at the phrase ends.
- **Crank Trap II**: the same request with another `seed`.
- **Crank That (Chopped and Screwed)**: `style: screwed`. The vocal at 0.8x with key lock off, heard in F minor, so the beat is in F
  minor. Washes, stutters, tape stops and spin backs.
- **Garden Rush**: a 133.47 BPM D minor vocal, `style: house`, two semitones up to 149.8 BPM in E minor, four to the floor, delay
  throws and washes. The D minor acid version with an A minor rap over it is the clash the key warning catches.
