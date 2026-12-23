# Six takes: one track, six records

A **take** is a new record made from a track you already have: the same tune, played as something else. Six of them make a small
album. This page is the method, for a model working over MCP. It works for any program: an example, a stored program, or a text
the user pastes in.

The hard part is not writing six programs. It is keeping them from turning into one program at six tempos.

## Ask for it

Copy this, and change the first line:

```text
Expand this BeatScript track into six takes: trance-138
Follow https://beatscript.app/docs/takes.md. Name what every take keeps, then show me the plan as a table before you write
anything. Check and listen to every take, and compare all six with each other. Don't share, render or play anything until I
say so. At the end, give me each take's weakest moment and ask me what to change.
```

The track can be an example's name, a CID, a share link or the text itself.

## 1. Read the source

Get the text: `list_examples` with `name` for an example, `open` for a CID or a link. `check` it for the tempo, key, sections
and bars, and `listen` to it once for the numbers to compare with.

Then write down, in one or two lines, **what makes it itself**. It is usually one of these:

- the **hook**: a melody or a vocal line someone would hum;
- the **motif**: a short figure, often in the bass;
- the **progression**: the chords, and how long each one lasts.

Pick one or two. Every take keeps them, recognisably, and everything else may change. Note the licence too (section 6).

**Write what you keep as degrees and numerals**, once, and paste it into all six. `let h1 = 5 ~ ~ ~ 4 ~ 3 ~` and `<i VI III VII>`
follow the `key` line, so a take in another key needs no transposing by hand. Set the octave on the part (`oct=1` for a bass),
not in the notes. For a take in the relative major, add 5 to every degree and count the same chords from there
(`<vi IV I V>`).

## 2. Plan all six before writing one

Make the table first, and fill every cell. This is one plan for the `trance-138` example, whose hook is its lead melody:

| take | tempo | groove | key | bass | structure | opening | ending |
|---|---|---|---|---|---|---|---|
| Slow Tide | 76 | brushed half-time, one section only | D minor | long sub notes | the tune once a section, one layer more each time | piano alone | one last note |
| Back Room | 122 | swung house | G minor | busy FM bass | drums first, tune late, stripped middle | bare drums | the parts leave |
| Undertow | 172 | breakbeat | E minor | half-speed 808 | two long runs around a half-time gap | an arp behind a closed filter | hard stop |
| Copper Wire | 130 | broken electro | C minor | a 303 that plays the hook | one long climb | the 303 alone | the filter closes |
| Pressure Door | 140 | half-time | F minor | wobble over a sub | drop first, quiet room, bigger drop | one stab, then silence | three stabs |
| Sunny Side | 100 | backbeat | D major | straight eighths | verse and chorus | the bass riff | home chord |

Read each **column** from top to bottom. That is where sameness shows:

- **Openings**: no two alike.
- **Structures**: no two alike. If every take goes intro, build, drop, break, drop, outro, it is one arrangement six times.
- **Grooves**: at least four kinds, and only one take with a kick on every beat.
- **Bass**: a different voice and a different rhythm, not only different notes.
- **Endings**: no two alike.
- **Tempo and key** come last. They are the easiest to change and the least heard.

Vary **who carries the hook**: a lead in one take, the bass in another, the chords' top note, a bell far back in the mix.
Vary its speed (`slow(h, 2)`), its octave and how much of it is played.

Show the user the table and go on, unless they asked to approve it.

## 3. Write each take

Start each one from an empty page, not from the last take's text. Copying carries the arrangement along.

```text
#! beatscript 2
#! name: Slow Tide (trance-138, the piano take)
#! license: CC0-1.0
#! forked-from: z4EBG9j5MMozvDkT1gTck6ZKTsqXctuNA25bzD86dkhc6buYuuB
```

- **`#! name:`** says what the take is, not "take 1".
- **`#! forked-from:`** is the source's CID. It is a note in the text; the site records the link from `share`'s `forked_from`.
- **Short sections.** Mostly four or eight bars, and something changes at each one. Two minutes that move beat four that loop.
  Under 96 bars, one `listen` covers the whole take.
- **End it on purpose.** The song stops after its last section, so that section has to be the ending from your table.
- Voices come from `instruments`. Use different ones in each take.
- Section and `let` names cannot be words of the language (`low`, `stop`, `under`) or notes (`a1`, `e2`). `check` offers another.
- A deck's `level` and `filter` stay where a section left them. Set them again in the next section that needs them.

## 4. The loop, for each take

1. `check` until `ok` is true. Read the warnings too: they name lines that will not do what they say.
2. `listen`. `silent` must be empty: every part you wrote is heard.
3. Fix what the warnings name, in their order, then `check` and `listen` again with `compare` set to the **text** of the version
   before. A take that has not been shared is not stored, so its CID answers `not_found`.
4. Stop when nothing is silent, nothing clips and `targets.met` is true. A clash that is left can be a choice: say so in the
   report. Two or three rounds is normal.

[Polish a mix](https://beatscript.app/docs/polish.md) says what each number means and which line fixes it. It changes one line a
listen. Six takes cannot afford that: there are **30 new listens an hour**, about four a take with a few left for section 5. So
make one fix for each warning, on different lines, and let `compare` say which ones worked. Undo the ones that made it worse.
Set the loudness in the last round: `master: trim` up, `master: level` down. Listen to one take at a time: several listens at
once answer `busy`.

What to expect:

- `detected` hears another tempo or key. Half-time, breakbeats and swing often read as a different tempo, and a minor key as its
  relative major. That is not an error by itself.
- A higher `gain=` can move the numbers very little: on one plucked part +3 dB gave 0.4 LU, and +12 dB no more than that. `vel=`
  did more. Or take the other parts of that deck down, or move one to the other deck.
- `filter hp` can make a deck louder, because it lifts what sits near its cutoff. To clear low end, try `mix { B eq low -6 }` first.
- `notes` says some parts were "not measured on its own". Those parts are missing from the clashes, so an empty `warnings` does not
  clear them. `listen` to the busiest `section` alone if you have listens left.
- `check` warns that the browser does not play `duck`. `listen`, `render` and the app do, but someone pressing Play on the page will
  not hear it, so don't let a take depend on it.
- A drop is no louder than the build. That one is worth fixing: take the build down (`deck B: level 0.7`), not the drop up.

## 5. Compare all six

Now look for twins:

- `check` each pair with `same_as` (the other take's text, not its CID, until it is shared). It proves two takes are not the
  same song. It cannot say how alike they feel: real takes differ by twenty lines or more in `same_as.diff.summary`, and a handful
  of lines is a near-duplicate. "A variant of" there only pairs up the nearest sections, and takes that share a hook get it too.
  Read the lines under it: a part that is only "transposed", or only has a new instrument, is a copy. That is right for the hook
  you kept, and wrong for anything else.
- Put the `listen` numbers side by side: the loudness of each section (the shape of the track), the master's `bands`,
  `centroid_hz` and `lra`. Two takes with the same shape and the same balance will feel alike, whatever the tempo says.
- Read the six openings one after another, then the six endings.

There is always a closest pair. Change one of the two: its groove, its structure or who carries the hook, not its tempo. Then go
back to section 4 for that take.

## 6. Deliver, when asked

Nothing is public until the user says so. `render`, and `share` when signed in, **store the program publicly**, and `render` stores
a text as CC0. If a take has any other licence, `share` it first and `render` it by CID. When they do want the takes shared:

1. `share` each one with `name`, `license` and `forked_from` (the source's CID). Signed in, each gets a short link and a CID.
2. `queue` them (signed in, with a tab open at beatscript.app) to hear them in a row, or make them one program, an
   [album](https://beatscript.app/docs/album.md):

   ```text
   #! beatscript 2
   #! license: CC0-1.0
   album "Six Takes" by "NAME" {
     note "Six records from one tune."
     play <cid of take 1> "What this one is."
     play <cid of take 2> "What this one is."
   }
   ```

   An album names its tracks by CID, so share the takes first, then the album.

**The rights come from the source.**

| the source is | the takes |
|---|---|
| CC0 | anything goes. CC0 is the default; crediting the source is polite, not required |
| CC BY | keep `CC-BY-4.0` and name the author in `share`'s `credits` |
| another CC licence without ND | keep the same licence, and credit the author |
| any licence with ND, all rights reserved, or unknown | private. Put `#! visibility: private` in every take, and don't `share` or `render` it. The user needs the owner's permission first |

A source with samples or `use restricted` is private too.

## 7. Report honestly

The tools measure; people listen. Say that nobody has heard the takes yet, unless somebody has. Then give the user:

- the table from section 2, corrected to what was made, with each take's bars, length and LUFS;
- one line on what makes each take different;
- **each take's weakest moment**, with its bar number: the thin intro, the drop that is no louder than the build, the hook that
  gets lost;
- the two takes that are most alike;
- one question: what should change?
