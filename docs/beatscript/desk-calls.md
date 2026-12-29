# Desk calls away from the booth

`do deck`, `do key` and `do trick` lines are calls on the desktop booth's control registry (docs/CONTROL.md). The booth can hold a
split track on a deck (a *reel*: its drums, bass, other and vocals), so a program can seek it, set a stem's level, keep its key
while its tempo moves, and throw tricks over it. The offline render, `beatscript render`, beatscript.app's page and the phone run
the same engine with no stems deck. They read these lines through one module, `djhost::desk_calls`, so a program written for the
booth plays everywhere, less the audio that is not there.

| line | with a net on the deck | with nothing on the deck (the reel is missing) |
|---|---|---|
| `do trick on kind=riser deck=B bars=4 amount=0.2 quant=now` | played, on the grid `quant` says (`now`, `32nd`, `16th`, `8th`, `beat`, `bar`, a number of beats; none: the trick's own) | accepted, silent |
| `do trick off kind=delay deck=A` | let go, on the same grid | accepted |
| `do deck pitch deck=A value=0` | the phone: the tempo fader. The render and the page: not played | accepted |
| `do deck pitch_range deck=A value=0.5` | the phone: the fader's travel (8, 16 or 50 %) | accepted |
| `do deck seek deck=A seconds=4` | a notice: a seek moves a deck of audio | notice |
| `do deck stem_level deck=A stem=vocals value=0` | a notice: no separate stems | notice |
| `do key lock deck=A on=true` | nothing to do: a net's pitch never moves with its tempo | accepted |
| `do key tempo deck=A bpm=140` | the phone: the deck's tempo. The render and the page: not played | notice |

**Quantize.** A trick with no `quant` waits for its own grid: a sixteenth for `stutter`, a beat for `half_time`, `double_time` and
`pump`, a bar for `riser` and `filter`, none for the rest. A line `at bar 4` is made on the bar line itself, so a riser with no
`quant` starts at bar 5; `quant=now` starts it at bar 4.

**The stems that are missing.** `missing_reels(program)` lists the decks a program seeks or sets stems on, writes no part for and
loads nothing onto, with the stems it names. A host shows `MissingReel::notice`; the render has them in `Render::missing`. A deck
that waits for a reel has no clock, so the program's time is that of the deck that plays its own parts: live on the phone, a section
with no part of the program's own (only the reel) does not go by, as any section with no part in it does not today.

A `duck` is the `pump` trick, and the page plays it too (2026-12-29), as the render, the booth and the phone do.
