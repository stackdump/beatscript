# A program as a pflow net

*Item 3.2 of pflow's roadmap ("an L2 program is a net by CID"), the lowering half. Code: `crates/djlive/src/pflow_net.rs` and
`pflow_seal.rs`; command: `beatscript net`.*

```
beatscript net --file song.beatscript          # the net, its CID, the map, what is left out: one JSON object
beatscript net --file song.beatscript --bare   # the net alone, for pflow's tools or its editor
```

The answer has the fields of pflow's `pflow_bundle_net` (`ok`, `net`, `members`, `places`, `transitions`, `arcs`, `notes`) and:

| field | what it is |
|---|---|
| `program` | the program's CID |
| `cid` | the net's CID, as pflow computes it (`sealing`: 2, the contract version) |
| `members` | the vocabulary map: each place and transition id, and what it is in the program's words, as `group/term` |
| `left_out` | what the program has that the net does not: `{what, why, lines}` |

## The encoding

One token is the song's position. It moves only when something changes: a section starts, a part comes in or drops out, a control
line starts, ends or happens. Each part, and each control line with a length, has one place, full while it plays or runs.

| in the program | in the net | in the map |
|---|---|---|
| a stretch between two changes | a place, `bar8` | `song/from bar 8`, `song/section drop` |
| everything that happens on one bar line | one transition, `to_bar8` | `song/section drop starts`, `deck A/bass comes in`, `control/line 12 (...) starts` |
| the song's end, or its loop | `to_end` into `ended`, or `again` back to the bar the loop goes to | `song/the song ends`, `song/back to bar 2` |
| a part | a place, `A_bass` | `deck A/bass plays` |
| a ramp, a `for N bars`, a move | a place, `line3` | `control/line 12 (master: filter lp 400 -> 8000 over 2 bars) is running` |
| the mute a move leaves on its deck | a place, `line3_mute`, until the next 8-bar line | `control/line 12 (...) holds the deck muted` |
| a section no arrangement plays | `to_section_outro`, waiting on a place nothing fills | `song/section outro starts` |

Why not the clock the engine's own control net has (nets.rs)? That one has a transition a sixteenth, so a 64-bar song is 1024
places before it says anything. (The 64-bar `hand-dubstep-140-v2` is 2261 places and 2218 transitions there, and 50 places, 37
transitions and 106 arcs here.) The cost that matters is not the search but the **sealing**: a net's CID names every cell of the
list of arcs by walking the list from each cell, so the time grows with at least the square of the arcs. On a plain chain (best of
several, on a laptop, 2026-12-26) pflow-xyz's Go sealer took 0.08 s for 50 arcs, 0.3 s for 100 and 1.8 s for 200, and its JavaScript one
1.6 s for 100 and 7.4 s for 200: four to six times as long for twice the arcs. A clock of 1024 sixteenths is more than 2000 arcs,
and pflow seals a net on every call. So the arcs are what is kept few: two a moment, one a change. A line in a section played
twice, or in a `repeat`, is one place, and a line that ends as it starts again changes nothing.

**What it gives up.** How long a stretch lasts is in the names and the map and is not a number of steps. How far a ramp has got is
not there: a line is running or it is not. A line on a knob an earlier line still moves does not end the earlier one, as it does
in the player. What a pad launches is not there: the song plays as written. The notes, sounds and tempo stay in the player.
`left_out` says so for each program, and names each control line it does not cover (`duck`, `mix`, `lfo`, a knob under a hand,
calls outside nets.rs's alphabet) with its line and the reason.

**What moves the CID.** The canonical program: a comment or a blank line does not. The net does not carry the program's CID, so
two programs with one structure are one net; the link back is `program`, beside it. Line numbers are in the map only.

## What pflow says

`scripts/pflow-net-answers.mjs` asks a pflow-xyz server, built from its main and run locally, for the CID (`pflow_cid`), what
never happens and where the song stops (`pflow_reachability`), and what the map's `constraints` claim (`pflow_verify`). The
answers are kept beside the nets in `crates/beatscript-api/tests/fixtures/pflow/`, and `tests/pflow_net.rs` reads them back
through the map. For `lost-outro`, whose set loops for ever, pflow's `dead_transitions` are `to_arrangement_close` and
`to_section_outro`; the map reads them as "arrangement close starts" and "section outro starts".

The verdict's wording is not here: that is the read-back of item 2.1. No ontology term is added (item 3.3).
