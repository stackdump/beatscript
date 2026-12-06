# `ace`: generated samples (desktop booth only)

*Module `crates/djlive/src/ace.rs` (the language: modes, params, defaults, the canonical form, the checks, the request key),
`crates/djlive/src/compile.rs` (`ace_samples`, `ace_effect`). Tests: `crates/djlive/tests/ext_ace.rs`, the unit tests in
`ace.rs`. The host's half is the desktop booth's (djapp, private repo `djrust-vevr-se`, `crates/djapp/src/ace/`): the job
client, the clip cache, the scheduler and the panel. The model runs in a separate worker (ACE-Step 1.5, `djtools-vevr-se`);
neither the language nor djapp loads it. Status: branch `feat/ace` (on `feat/phonon-speech`), not merged.*

```text
#! beatscript 2
use restricted
tempo 140
key em

sample hook from ace "happy rave, male singalong" lyrics="hands up / all night" bars=8 seed=11 takes=3
sample dark from ace remix hook "darker, half-time, acid" strength=0.6 else hook

section drop 8 bars {
  row: clip hook
}
section turn 8 bars {
  row: clip dark x ~ ~ ~ x ~ ~ ~ crop=0..2 route=vocoder
}
```

A generated sample is a clip a music model makes **ahead of playback**, on the desktop booth, from a prompt (and lyrics), or
from another sample of the program. The program names it the way it names a file (`sample NAME from "sha256:..."`) and places
it with the same `row: clip` line as a file or a spoken sample (`say`, ext-say.md), so it takes the same crop, gain, fade, step
pattern and vocoder route. Nothing else is new for playing it: sections, arrange, patterns, chops and the vocoder are the ones
the language has.

## Grammar

```ebnf
sample  = "sample" NAME "from" "ace" ( mode source [ STRING ] | STRING ) { ace_param } [ "else" NAME ] ;   (* [booth] *)
mode    = "remix" | "repaint" | "retake" | "rewrite" | "lego" | "complete" | "extract" ;
source  = NAME | "section" NAME | "deck" ( "A" | "B" ) ;      (* a sample declared above, a section, what a deck holds *)
ace_param = "lyrics=" STRING | "pin=" STRING | "key=" NAME | "stem=" NAME | "swap=" ( "bar" | "phrase" )
          | ( "bars" | "seed" | "takes" | "take" | "every" | "cap" | "ask" ) "=" INT
          | "strength=" DECIMAL | "range=" INT ".." INT ;
```

| mode | made from | needs | may take |
|---|---|---|---|
| (none: make) | the prompt | prompt | lyrics, `bars=` (default 8, at most 32) |
| `remix` | a source | prompt | `strength=` (0 to 1, how much of the source is kept; default 0.5), lyrics |
| `repaint` | a source | prompt, `range=A..B` (source bars, `[A, B)`) | lyrics |
| `retake` | a source | | prompt, strength, lyrics |
| `rewrite` | a source | `lyrics=` (new words, same music) | prompt |
| `lego` | a source | prompt, `stem=` (the stem it adds) | strength, lyrics |
| `complete` | a source (a stem) | prompt | `stem=` (what the source is), strength, lyrics |
| `extract` | a source | `stem=` (the stem taken out); no prompt | |

Every mode takes `key=` (default the program's), `seed=` (default 1), `takes=` (1 to 4), `take=` (the one that plays, from
0), the scheduling params below, `pin=` and `else NAME`. The tempo is always the program's; a `make` is `bars` long at it
(at most 240 s). Stems: `vocals backing_vocals drums bass guitar keyboard percussion strings synth fx brass woodwinds`.

- **Canonical form**: the params sorted by name, `seed=` always written, the defaults `take=0 takes=1 cap=4 swap=bar` left out,
  the lyrics' lines trimmed and joined with ` / ` (`/` is the line break: a program line holds a whole verse). A program that
  writes the defaults and one that leaves them out are one program (one CID).
- `ace` and the mode words are not reserved: `ace` is the source only right after `from` and before a quoted prompt or a mode.
  Nothing else in the language changed, so **every existing program keeps its text and its CID**.
- A source is **declared above** the sample made from it (so there are no cycles). A section source is that section of this
  program as the booth renders it; a deck source is the file the deck holds when the program is evaluated, by its content
  address.

## Scheduling: made ahead, played on the grid

- **When it is asked for.** Every generated sample is asked for when the program is evaluated, before its first bar, unless it
  says `ask=N`: then at bar N of playback. Playback never waits for it.
- **When it is due.** Where its `row: clip` line starts. If the clip is not ready there, the line plays its `else` sample (any
  sample of the program: a file, a spoken one, an older generated one), or **silence** with no `else`; the clip comes in at
  the next start of the line (a hit of its pattern, or the line's next bar) once it is ready.
- **Takes.** `takes=N` makes N takes (seeds `seed`, `seed+1`, ...); `take=K` plays one. The booth's panel auditions the others
  and keeps one (`pin=`).
- **Again, on the grid.** `every=N` makes it again every N bars of playback, at most `cap` times (default 4, at most 16): round
  `r` uses seeds `seed + takes·r + n`. The old take keeps playing until a new one is ready, and a new take swaps in only on a
  bar line (`swap=bar`, the default) or a phrase line (`swap=phrase`, every 8 bars).
- **No storms.** A request is identified by its key (below). Evaluating the program again, or evaluating another program with
  the same declaration, asks for nothing new: a ready clip comes from the cache, a queued one is the one already queued. The
  booth's limits are the worker's queue length, the clip's seconds (240), takes (4), regenerations (`cap`) and the cache's
  disk budget.

## What it lowers to

```text
row: clip hook gain=0.8 x ~ ~ ~   ->  ace {action: play, sample: hook, request: "<sha256>", take: 0, swap: bar,
                                           gain: 0.8, bars: [[0]], pin?, else?, else_asset?, crop?, fade?, route?}
(where the line ends)             ->  ace {action: stop, sample: hook}
```

`else_asset` is the `else` sample's content address when it is a file sample, so the booth plays it with no lookup. `ace` is
a registry noun of the desktop booth only (`djapp_ace`: list, play, stop, allow, cancel, retry, prune, audition, pick). `Compiled::ace` lists the program's generated samples, checked, with the
request each makes (mode, source, prompt, lyrics, key, tempo, length, seed, takes, strength, range, stem, every, cap, ask,
swap, pin, else), so the booth can ask for every clip before the program starts.

## Determinism

- **The request** is the SHA-256 of a canonical JSON document of everything in the text that makes the audio: mode, source
  (by name), prompt, lyrics, key, tempo, length, seed, takes, strength, range, stem (`AceClip::request_doc`). Not the sample's
  name, not where or when it plays.
- **The cache key** is the booth's: the SHA-256 of the request, the model's revision (weights and sampler pins) and the SHA-256
  of each source's audio. A model upgrade is a new key: nothing is silently replayed from another model.
- **A kept take is pinned** by the SHA-256 of its file: `pin="sha256:..."` (the booth writes it when you keep a take). A pinned
  sample is never made again; a saved program replays the exact audio on this machine, and where the file is missing the line
  says so (`ace: hook is pinned to sha256:… and that file is not on this machine`) and plays its `else`, instead of making
  something different.
- The model is not bit-exact across machines (a GPU sampler), so the clip a program means is the pinned file on the machine
  that made it.

## Desktop only, and private

- **Every host parses and checks it**: the web page, Android, the server's check and render, the MCP tools. Each says at the
  line, with line:col, ``"`ace` needs the desktop booth"`` (a warning on the `sample` line and on each `row: clip` that plays
  one) and plays nothing for it. No host but the desktop booth ever calls a worker. `check` says `needs: booth`.
- **Only Matt's own eval makes clips.** The booth makes clips for a program evaluated from its editor, its control socket or
  its MCP server; a program opened from a share link, an import, a set or a station plays its pinned and cached clips and asks
  for nothing until the person allows it (`ace allow`). A source file must be inside the booth's allowed folders. A prompt and
  lyrics are data sent to the worker as JSON, never a shell command.
- **Private by default.** Generated audio is the model's output from the person's prompt (and, for a remix, maybe someone
  else's audio), so a program with a generated sample is private: it must declare `use restricted` (or `#! visibility:
  private`), it is never shared or made public, and a remix of a restricted file inherits that restriction. Sharing a program
  never uploads its audio; the share carries the text, whose pins name files only this machine has.

## Taste calls (open)

1. `/` as the lyrics' line break inside one quoted string, rather than a multi-line block (no new lexer state; a verse per line).
2. Generated audio private by default; whether a `license cc0` on a `make` of Matt's own prompt may lift it is his call.
3. `swap=bar` as the default (rather than `phrase`).
4. `else` silent by default (rather than the previous round's take for a first `make`, which there is none of).
