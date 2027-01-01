# Changelog


## Unreleased

### Generator 9: the drums are not flattened any more (2026-12-31)
- **Generated tracks and the Owl sounded too loud and cut off, techno and dnb most of all.** Generators 6 to 8 put a distortion on both
  decks (`master: drive 0.4`). It cut the kick's and the snare's peaks flat and pulled the hats and the clap up over them, and the auto
  master, which only looks at loudness and tone, had nothing to correct. `gen@9` has no distortion: a full section keeps 10 to 13 dB between its
  loudness and its peaks, as the boxes' own songs do, where `gen@8` kept 7 to 9 in most genres.
- Every part has a level of its own in each genre for the mix without it: the kick and the bass in front, then the snare or the clap, the hook and the chords, and
  the hats. dnb's bass is an octave lower, under its kick, and a dnb or dubstep build is no louder than the drop after it.
- The music is `gen@8`'s: the same patterns, chords, hook, voices and sections. **Versions 1 to 8 print what they printed**, so stored
  programs, links and saved stations sound as they did; what starts new (the Owl, Generate) is on 9.
- `beatscript balance` fails a song whose full section has less than 10 dB of room over its loudness (`squashed:drop`).

### A program that names outside material is restricted (2026-12-31)
- **One rule, applied to the program as it is written out**: a control line that names material from outside the program (a file, a folder, an
  address, an item of the machine's library) makes the program restricted, as a content address and a `sample` already did. `check` says so at
  the line and column, with what to write: `use restricted`. A program is also as restricted as the programs it imports, borrows from or plays in a set.
- beatscript.app does not store, share, render, record or embed a restricted program. It still plays on your own machine and goes to your own devices.
- Text, CIDs and sound are as they were. A content address without `use restricted` is still an error; the other lines are a warning.
- The list is in the control registry, and a test fails for any new text parameter that the list does not place.

### Likstatik in the top bar, and the radio is the Owl (2026-12-31)
- **A small television with its tongue out is in every top bar**: the editor, the home page, the docs, the ontology and the account pages. It opens
  Likstatik's music box, `/boxes/likstatik/`. Beside it, **music boxes** goes to the shelf; on a narrow editor bar that is the menu's first row.
  From the editor and the home page both open in a tab of their own, because a program that has not been played is not saved.
- **There is no separate radio page any more.** The owl on the shelf is the one way in, and it is called Owl. `/radio` redirects to
  `/boxes/radio/` with the query and the fragment, so old station, queue and shared links work. The Radio links on the home page and in the menu are gone.
- The language is as it was: `station`, `next`, `gen`, the MCP `station` tool, `<beatscript-radio>` and `<beatscript-box name="radio">`.
- At 360 px the examples picker gives up 10 px and generate its glyph, so that both stay in the bar beside the icon.

### Every music box leads to the others (2026-12-31)
- **A menu button at the top left of every box**, opposite the **?**, opens a panel with all the boxes, this one marked, and links to the shelf and
  to BeatScript. The music goes on while it is open. With no network it says which boxes need one. Embedded boxes do not have it.
- `/boxes/boxes.json` may be read from any site, so a box on a site of its own can show the same list.

### The Likstatik box (2026-12-31)
- **`/boxes/likstatik/`**: an old TV with its tongue out that plays episodes of twenty-odd minutes, one seed each: a cold open, a title, acts of acid,
  halftime, electro, breaks, dub and more, a tag and end credits, then the next episode by itself. The opening acid line keeps coming back changed.
  A robot speaks and sings; its voice is worked out by rules on your device, with no recording and no model, and its lines are one text file.
- The knobs are **lick** and **static**; the tongue skips to the next part and, held, starts a new episode. It has an embed page and a place in
  `<beatscript-box>` like the others.

### The owl is the whole radio (2026-12-31)
- **`/radio` and `/boxes/radio/` show the owl and nothing else.** The player that was under it, with its playlist, tuner and code drawer, is
  gone. Every old link works, with the station, the position and the queue it names.
- **Changing the genre is two taps.** The sign on the owl's chest opens every genre as a button. The choice shows at once and comes in on a
  bar line, over the bridge, with no silence; the left eye still turns through them. The list is the engine's own (`beatscript_genres`), so a
  genre the generator gains appears by itself.
- **The EQ is on the owl's right wing**, which glows while it is not flat. It is the same EQ, with the same saved setting.
- **The ? panel** has "Open in BeatScript" for what plays, a link to the station to copy, and what is queued. Adding to the queue and moving
  or removing single items is MCP's `queue` tool's; the seed, step, forms, key and length are in the station's text.
- The radio's cards say "the wise one: knows every genre".

### Boxes: a program with knobs that never ends (2026-12-31)
- **`knob cutoff = 460 in 90..3400 exp`** declares a number the program can be turned by, and `cutoff=cutoff`, `tempo 126 + song % 15` or
  `when song % 4 == 0` use it by name. Turning a knob is changing that number in the text: the program at its current settings is always a
  program, with its own CID, and there is no other state. `docs/beatscript/ext-box.md`.
- **`next lap=+1`** (or `=~`, a draw) says what comes after the last bar: the same program with that knob a step on, for ever, landing on the bar
  line. Every lap is a program with a CID.
- **The acid voice is turned while it sounds**: a knob on `cutoff=`, `res=`, `env=`, `accent=`, `drive=` or `tone=` is heard at once, not at the
  next bar line. `do acid deck=B sweep=lfo sine 16 bars depth=0.4` moves its whole filter by octaves.
- **`jam(pool, density, seed, bars, from)`**: a drawn line of sixteenths with accents, slides and octaves, a few steps redrawn every 4 bars and all of it
  every 32. It has no end: `from` says where in it to start, so a lap goes on from the one before and a phrase can be kept.
- **`open` and `crash`** in a hat part, and the kit **`drums-606`**: short and bright, the one kit with a crash of its own.
- Additive: no existing program changes its text, its CID or its sound.
- The acid box as a program is at `/boxes/acid/beatscript/`. The acid box on the shelf is the one it was.

### Two small fixes to the music boxes (2026-12-31)
- **Tropical's card reads at phone size**: its words stand lower, so the small line is on the dark water and not on the sunset.
- Acid's power switch no longer slides for people who ask for reduced motion.

### What a new listener meets is on the latest generator (2026-12-31)
- **"Insert as reference" writes the version the Generate panel previewed** (`gen@8` today). It wrote `gen@2`, another track, in which the
  section it named might not exist. The language service's completions, the hints in error messages and every call to copy out of the docs,
  the cheat sheet and `llms.txt` name the latest version too, and the studio tools' `generate` takes any version, the latest by default.
- **Play pressed while a shared link is still opening plays that link's program.** It played the first-program starter under the link's name,
  or nothing at all before the language module was there.
- A test (`default_generator`) fails when a default or an example to copy lags the generator; the old versions kept on purpose are listed in
  it, each with its reason. No stored program, station or CID changes, and a bare `gen` is still `gen@2`.

### "Write to code" for the listener's EQ (2026-12-31)
- **A key under the EQ sliders in the editor** writes them into the program as `master: low`, `mid` and `high`, as one edit that keeps every
  other byte, and sets the sliders to flat. A band that is set already is moved by the slider's dB; past 9 dB it is held there, and the page
  says so. One undo takes back the text and the sliders. `docs/beatscript/listener-eq.md`.

### `master: low`, `mid` and `high` (2026-12-31)
- **An EQ for the whole mix, in dB**: `master: low +3db`, `master: mid -2db`, `master: high 1.5db`, -9 to +9 each. The bands are the listener's EQ's,
  so a value written in a program is the slider at that value. They ramp, take an lfo and hold a plain value (`at bar 8 for 4 bars: master: low -9db`), and a
  section's own line sets them from its first bar.
- They come after the auto master, the compressor and the loudness stage, so none of them turns a written tone back, and before the limiter, so
  +9 on all three stays under the ceiling. They leave the auto master on. At 0, or not written, no sample changes; no CID moves.

### A tone leaves the auto master on (2026-12-31)
- **`master: tilt` no longer turns the auto master off.** It says how a track should sound, not how loud it is or how its peaks are held, so a
  program whose only master lines are tone is finished like any other, and its tone is heard as written, on top. `trim`, `comp`, `loudness`,
  `limit`, `tape` and `noise` are still a master of the program's own; `master: auto on` and `auto off` still decide.
- **A track with a tilt and no other master line sounds different**: its level moves toward -14 LUFS, by up to 6 dB, and its low end is mono.
  Texts and CIDs do not change. `master: tilt dark` with `master: auto off` is what it was.
- Renders are `r10`: every cached render is made again when it is next asked for.

### Music boxes (2026-12-31)
- **`/boxes/` is a shelf of six music boxes**: the radio, and Acid, Tropical, Deep, DNB and Bossa, each a small instrument that plays one genre
  without end, made in the browser. Each can be installed as an app of its own; the five play with no network once opened.
- **The radio is a box too**, at `/boxes/radio/`: an owl whose eyes are the genre and the tempo and whose beak starts it and goes to the next
  track, above the player it always had. `/radio` is the same page, and every link to it works as before.
- A **?** on each box says how to start it and what its knobs do. `site/BOXES.md`.
- **`<beatscript-box>` puts a box on any page**: `js/box.js` and one element, with its song, knobs, size or station as attributes. It frames
  `/boxes/<name>/embed`, the box alone, which any site may frame; every other page still refuses. **?** on a box has the code to copy, and
  `/boxes/embed/` shows them all.

### An EQ for the listener (2026-12-30)
- **Low, Mid and High, and Reset**, beside the auto master: in the editor's sound settings, behind the `eq` key on `/radio`, and in the Android app.
  Up to 9 dB either way, kept on the device. It is for the person listening: a program's text, its CID, its renders, downloads, stems and
  `listen` are what they were.
- It is the last thing before the speakers, with a true-peak limiter after it, so a boost does not clip and the auto master does not undo it.
  With the knobs at 0 it is not there: the sound is the same to the bit. `docs/beatscript/listener-eq.md`.

### Every track is mastered (2026-12-30)
- **A program that sets no master of its own is finished by the engine**, wherever it plays or renders: about -14 LUFS, the low end mono, true
  peaks held at -1 dBTP, by small bounded moves that leave a build and a breakdown their contrast. Texts, CIDs and MIDI do not change.
  **Existing tracks sound different**: quiet ones come up by as much as 6 dB, loud ones down.
- **`master: auto off`** plays a program as written, `master: auto techno` names the genre whose targets it aims at, `master: auto on` keeps it on
  for a program with master lines of its own. Any of `trim`, `comp`, `loudness`, `limit`, `tape`, `tilt` or `noise` on the master is a master of
  its own, and is left alone.
- **A switch for the listener**, "Auto master" by the sound controls (the editor, `/radio`, an embed): on by default, remembered by the browser.
  `<beatscript-track>` and `<beatscript-radio>` take `auto-master="off"`; `/api/render/<cid>?master=off` is the render without it.
- Stems get the same moves, so they still add up to the master; dry stems stay dry. `manifest.json` says which (`auto_master`).
- Renders are `r9`: every cached render is made again when it is next asked for. `docs/beatscript/auto-master.md`.

### Generator 8: balanced by genre (2026-12-30)
- **`gen@8` is `gen@7`'s music, balanced**: no section is more than 6 LU from the next (a breakdown's chords and lead are louder, its filter further
  open), acid's 303 is an octave lower and its hats and claps softer, trap's hats and clap are heard, and each track names its genre to the auto
  master. It is the default of **generate**; `gen@1` to `gen@7` are what they were, to the byte.

### The radio always plays the latest generator (2026-12-30)
- **`/radio`, `<beatscript-radio>` and an embed open on the newest generator**, now `gen@8`; they opened on `gen@2`, five versions behind. The
  default station plays other tracks than it did. A new version is picked up from one constant, and a test fails when the radio lags.
- The version is written into the station's text. A saved or shared station keeps its text, its CID and its tracks.
- **A station's rondo plays in every genre again**: from generator 8 on its episodes are the melody. They asked for an arp, which the
  generators since 5 do not write in ten genres (techno, house and acid among them), so that track did not compile.

### `listen` holds a mix to its genre (2026-12-30)
- **`listen` answers `balance`**: tone by band, stereo width, the jump from section to section and bass against kick, against the genre's targets,
  before and after the auto master, and `auto_master`: whether it was applied and what it did. A warning names the line that fixes it. The
  genre comes from the program or the new `genre` argument; with neither, broad targets are used and it says so. Nothing was renamed or removed.
- **`beatscript balance`** renders every genre at five seeds and fails when one is outside; `scripts/balance-gate.sh` runs it on a build host, and
  a deploy runs that when the generator or the sound changed.

### Acid on the radio (2026-12-30)
- **The radio's genre picker offers acid, electro, deep house and italo disco**, and next genre goes to them. The page had its own list of the
  generator's genres, which stopped at the first 19; a test now holds it to the generator's. The landing's, the generator panel's and
  `<beatscript-studio>`'s pickers read the same list, so they have them too.
- No station, track or CID changes. **Next genre** changes only where it now goes to one of the four, about one press in five.

### The side panel resizes, and a new token is one line (2026-12-29)
- **Drag the side panel's left edge** (or focus it and use the arrow keys, Home and End). A double-click puts it back. The browser remembers the width.
  At 760 px and under the panel is the screen's width, as before.
- **"Your token (shown once)"** stays on one line, which scrolls, and has a Copy button. It is still shown once and kept nowhere.

### The page plays `duck` (2026-12-29)
- **`duck` and `do trick on kind=pump` pump on beatscript.app** as they do in the booth and in a render: the engine's own sidechain, the same depth, release,
  deck and kick, held to the end of its section and let go on stop. It was left out and `check` warned; both are gone. Live and in the page's own render.
  Where a duck ends on the line its deck goes out on, a kick on that line can still duck what rings on (`site/PARITY.md`).
- A trick is played every time its line is reached. The same one twice (two sections, a loop's next lap) was sent once.

### The editor's problems list says a thing once (2026-12-29)
- **The same finding at the same place is one row** with how often it is there and in which sections ("2 times, in sections night and spot"), and is
  counted once. A track from a template had one row for every section the template wrote the line in.
- **"did you mean" is only for a suggestion** the page can put there. Advice and lines to copy say "help:". The Apply buttons are as they were.
- `check` answers `section` on a diagnostic that is at one place more than once.

### Several keys on one account (2026-12-28)
- **Link a second key** at `/confirm-email` or in the editor's Account panel: the first key shows a QR code or link (`/link-key`, 10 minutes, one use), the
  other key signs in there and agrees to what will move, and the first approves. Playlists, drafts and marks become one account's. A shared email address
  links nothing.
- **Name and remove keys.** Removing one ends its sessions, MCP tokens, connected apps and paired phones at once. The last key cannot be removed.
- **An account with one key says so**: losing the key loses the account, and an email address does not bring it back.
- The limit of ten per email address counts keys, over every account with that address.
- **For whoever runs a server**: nothing to migrate. `beatscript-serve unlink-accounts` is the way back to a server from before this
  (`docs/EMAIL-CONFIRMATION.md`).

### Storing a program needs an account with a confirmed email address (2026-12-28)
- **Nothing is stored at, or served from, a public address for a caller without one**: MCP, plain HTTP, the website and the Android app's routes alike
  (`docs/connector-directory/publish-audit.md`). `render` and `record` of a text, `artifact` and `embed` with `store`, `PUT /api/programs/<cid>`,
  `PUT /api/shares/<cid>` and `/api/render/<cid>.<packed>` of a program that is not stored answer `auth_required` (401) or `confirm_email` (403).
  Programs already stored stay, and anyone can open and render them.
- **`generate` answers everyone and stores for a confirmed account.** For anyone else `stored` is false, `url` and `render_url` are null, and `link` carries the program.
- **`share`** signed out gives its self-contained link only: `social_url` is null, because a link's own text is no longer drawn as a page or a card
  (`/c/<cid>.<packed>` answers the site's general page, with the link into the editor).
- **Lyric words** are recorded only from a program the call stored.
- **An email address on the account**, confirmed by a link (30 minutes, once) and a button at `/confirm-email`. No password, no sign-in and no recovery by email.
  Addresses are encrypted at rest. An account can be deleted there or in the editor's Account panel.
- **The email is sent by Resend** (or a mail command). A failed send is said on the page, and at most 80 go out in a day.
- **For whoever runs a server**: without `BEATSCRIPT_EMAIL_KEYS`, `BEATSCRIPT_EMAIL_MAC_KEY`, `BEATSCRIPT_RESEND_API_KEY` and `BEATSCRIPT_MAIL_FROM`, publishing is closed for everyone
  (`docs/EMAIL-CONFIRMATION.md`).

### `808-bass` and `subdrop` have sounds of their own, and a tempo anchor holds in the browser (2026-12-27)
- **`808-bass`** and **`subdrop`** played `sub-bass`'s sine to the sample. `808-bass` now starts with a punch that falls onto a long, slightly
  driven note; `subdrop` falls two octaves onto its note. `sub-bass` is as it was. `fm-bass` and `drop-bass` are documented as other names for `bass`.
- **`macro tempo-anchor` holds for the bars it says on the page and the phone's engine**: the program's tempo, sent again on each bar line, took the
  deck back after one bar at most. **When it lets go the deck is at the program's tempo now**, in the render too: after a ramp it went back to the
  tempo it had when the anchor was fired, and stayed there.
- No syntax, canonical text, net or CID changes. **A program with one of these sounds different from before** (matrix-130 is the only example), so the render
  version moves to `r8` / `r8rs`.
- Tests: `every_feature_is_heard` plays a program's tempo on the page's engine, and three names are off its list of what is not heard. djrust: tests/silent_noops.rs,
  tests/deck_live.rs.

### `master: crush` is the Master's insert crush on the site too (2026-12-26)
- **The page, `beatscript render`, `listen`, the exports and the desktop's arrangement render** played `master: crush` on each deck's master FX unit (fewer
  bits, no dry/wet). They play it now as `docs/BEATSCRIPT.md` says and the booth does: the insert crush on the Master, `crush.mix` its amount
  (djrust `live_op("inserts", ..)`, as `master: filter`). `do inserts set target=Master param=crush.bits` (and `crush.rate`) is played on the page as
  well. A `crush` on a deck is as it was: the render plays it, the page does not and `check` says so.
- The Wheel, which the page adds after the engine's master, has the same crush on its own strip. A stop puts the crush back.
- No syntax, canonical text, net or CID changes. **A program with `master: crush` sounds different from before** (no example, phrasebook line or
  genre template has one), so the render version moves to `r7` / `r7rs`.
- Tests: crates/beatscript-cli/tests/master_crush.rs holds the render to the booth's loudness within 0.1 LU at crush 0.6 and 1.

### Blocks knows December's words, and CI runs its tests (2026-12-26)
- **Blocks draws the newer lines as blocks.** `deck A: trim 2.5db` (on every generated track), `comp`, `loudness`, `limit`, `tape`, `noise`,
  `tilt`, `resonator`, a deck playing an audio value, `row: clip` and `cue` were grey text. `gain=`, `swing=`, `tone=`, `bright=`, `structure=`,
  `exciter=` and `mix=` on a part are params, not steps of its pattern. Text and CIDs do not change.
- **CI runs `beatscript-blocks`.** Its tests were in no job, so six had failed on main while the checks were green.

### A program's structure as a pflow net (2026-12-26)
- **`beatscript net`** (the CLI only) lowers a program to a small net in the pflow editor's JSON-LD: sections, arrangement, parts and the control
  lines the engine's control net covers. It answers with the net's CID as pflow computes it, a map from each part of the net to the program's
  sections, decks, parts, lines and bars, and a list of what is left out (`docs/design/PFLOW-NET.md`). `--bare` prints the net alone. No
  existing CID, the player, the site, the MCP tools or the grammar change.

### Ready for a connector directory: local speech, honest hints, short descriptions (2026-12-23)
- **Spoken samples are local only.** beatscript.app no longer loads, serves or fetches the speech model: `sample NAME from say "..."`
  makes no sound there, the page and `check` say so and point to the formant voice (`sing`), and the rest of the program plays. No
  grammar, canonical text or CID changes. On your own machine: the CLI's `speech` feature as before, or `beatscript-serve
  -local-speech`, off by default and refused unless the server is localhost only (docs/beatscript/ext-say.md).
- **The lexicon harvest runs only on `share`, `render`, `record` and `generate`.** `check`, `listen` and `genre_template` record
  nothing, as their read-only hint says, and neither do `eval`, `load` and `queue`; their answers have no `lexicon` field any more.
- **Hints**: the tools that can publish (generate, render, record, share, artifact, embed) and feedback say `openWorldHint`. A test
  calls every read-only tool and checks that nothing was written.
- **Tool descriptions are short and neutral.** Every field, format and limit moved to a new page, `/docs/mcp`, a section a tool.
- **`queue_list` reads the up-next list; `queue` only changes it** (add, remove, move, clear, skip). An old `queue` call with `action: list`
  answers `bad_request` naming `queue_list`. The studio's page tool calls the new one, and a studio Artifact declares it; a page already published
  with studio 0.2.0 gets that error for `list` until the package is published again.
- **Tool answers state facts.** Notes, hints and errors no longer tell an assistant what to do ("do not rewrite it", "call get to see"); they say what
  the page, the link or the error is. The same facts are there. A test reads every fixed string an answer can carry, and `feedback` with the rest.
- **`push_private` and `stop` say `destructiveHint`**: one plays in place of what the device plays, the other ends it. A client may ask before
  either. A test calls every tool that writes and holds the hint to whether a tab or a device was changed.
- **Lyric words come only from programs the site stores.** A `share` that is not signed in stores nothing, and now records nothing, unless its program
  is on the site already; `lexicon` in its answer is then `{harvested: 0, new: 0}`. `generate` with `seeds` counts and records as with one seed.
  Every CID kept with a new word is one the site answers. Words recorded before stay as they are.
- The privacy policy says what the harvest keeps and what drafts and marks are.
- `docs/connector-directory/`: a draft listing. Nothing has been submitted.

## v0.2.0 (2026-12-24)

### A shared program unfurls as itself, not as the home page (2026-12-24)
- `/c/<cid>` and `/c/<cid>.<packed>` gave the `/#<cid>.<packed>` link as `canonical` and `og:url`. A crawler drops the fragment, so LinkedIn
  read `/` and showed the site's card. Both tags now name the page's own address. A person is still sent to `/#`, and the short link's page
  (`/p/<cid>`) was right already. No syntax, canonical text, net or CID changes.

### Deck A coming in over deck B no longer holds deck B back a bar in a render (2026-12-24)
- **`beatscript render`, `listen`, the exports and the server's renders**: where a section brings deck A in while deck B plays on, deck B
  played the section before for a bar more, and its own from its second bar, to the end of the section. Deck B coming in over deck A
  was right, and so were the page (2026-12-23, below), the desktop's render and the booth: the render agrees with them now.
- Cause: the render takes the sections' moves one at a time and stops at the first that is not due. Deck A's start (on the bar line)
  was put before deck B's load (half a bar ahead of it), so the load waited for the line it should have been ready for.
- No syntax, canonical text, net or CID changes. **A program with such a section sounds different from before** (7 of the repo's 162
  that render, matrix-130 and rag-rondo among them), so the render version moves to `r6` / `r6rs`.
- Tests: crates/beatscript-cli/tests/section_grid.rs (`a_deck_that_comes_in_does_not_hold_the_other_back`, `the_sections_moves_are_in_order`:
  the test that pinned the order to the desktop's sorted both first).
  site/test/parity/render-parity.sh: matrix-130's page and render go from 1.88 LU / 6.7 dB apart in the worst bar to 0.46 / 2.9, so its own
  bounds are gone from render-ceilings.json.

### Six takes: one track made into six records over the MCP (2026-12-23)
- A guide at **/docs/takes** (docs/beatscript/takes.md): take one track you may use, and write six different records from it with
  `check`, `same_as`, `listen` and `compare`. Listed in the docs index, llms.txt, the sitemap and the MCP instructions. Docs only.

### Your audio: a file of your own plays in the browser, and stays there (2026-12-22)
- **menu, your audio** (or a drop on the page) adds an audio file from the device. The page takes its SHA-256, decodes it, and shows its
  name, its length and the `let NAME = audio "sha256:…"` line to insert. A program that names it plays it on its grid: `bpm`, `offset`,
  cues, `at bar`, `for N bars`, rests and mixer lines (docs/beatscript/audio.md, "In the browser"). No new syntax.
- The file never leaves the browser: it is kept in IndexedDB under its hash, with a remove button. No request carries it, its samples,
  its name or its hash; site/test/local-audio-browser.mjs reads every request to say so.
- A file that is missing is named, and the rest of the program plays. Decoded audio is capped (256 MB; 96 MB on a phone or tablet).
- `check` no longer says that `deck file` and `deck seek` are not played in the browser; `stems` and `keylock` it still does.
- **A program that names audio is private in the page even while it does not check.** "Play this on the phone" sent any text to the paired
  phone, a private one too; it refuses one that names audio.
- No syntax, canonical text, net or CID changes, and a program with no recording takes the path it took.
- djrust: sample decks in the web module (`src/wasm/audio.rs`).
- With the bar line work below there is one clock: `DeckClock` cuts the quantum for the nets and the recordings alike, so a net comes in on
  a recording's line, and a recording on a line where the tempo changes, to the sample. The recordings' own reading of a net's last step and
  their own guard for Play right after Stop are gone. An edit that puts a recording on a deck that played a net starts it (the
  net's stop, which came after, used to stop it), and a net that comes in while the recording rests waits for the program's bar line.

### beatscript.app: decks, sections and tempos land on the bar line, and Play right after Stop plays (2026-12-23)
The page's engine (the editor's live source, the page's own render, the radio, the player and the embeds). No syntax, canonical text,
net or CID changes, and the server's render is as it was. **A program sounds different on the page where one of these was heard.**
Measured in Chrome and in WebKit, on what comes out (site/test/playback-browser.mjs), before and after:
- **A second deck comes in on the line**: it was a 16th early (122 ms at 120 BPM), now within about 1 ms. In the last step before a section
  the engine's counter is already the next net's 0, and the page read it as the bar line.
- **A deck that goes out stops on the line**: it played a bar of the next section, now none.
- **Deck A coming in over deck B** no longer holds the song back: each time the deck that keeps the count changed, the program ran a
  bar behind its decks from there on (djlive runtime: the bar line they changed on was not counted). Hosts other than the page get this too.
- **A section's own tempo starts with it**: it started up to a bar early (going from 120 to 60 BPM the bar before it played at 60
  too, so the section began 1.9 s late), now within about 1 ms. **A tempo ramp is played**: the page stayed at its first tempo; now within 8 ms at the end of 100 to 140.
- **Play right after Stop**: silent in 6 of 24 tries in Chrome, now in none. The new program was shown the audio thread's last report
  of the old one, took its decks for started and never started them.
- **The page and the server's render agree better**: matrix-130's worst bar was 99 LU apart and is 1.9, markers-demo's 2.6 and is 0.15
  (site/test/parity/render-ceilings.json is held to the new numbers).
- **Stop in an embed stops**: the button said Play again and the decks played on. Now silent (site/test/embed-play.mjs).
- For hosts of the runtime: `LiveHost::stop_on_next_bar` and `landing_tempo` (both do nothing by default), and in `BeatscriptRun`'s commands
  `{"op":"stop_next","deck"}` and a `tempo` on `load_net`. The engine's `deck tempo` call is honoured on the page.
- New: site/web/js/deck-clock.js (carried by the player package). Tests: site/test/unit.mjs, site/test/playback-browser.mjs (Chrome, WebKit),
  crates/djlive/tests/bar_line_host.rs, crates/beatscript-cli/tests/section_tempo.rs `the_page_engine_plays_the_grid_the_render_does` (was ignored).

### The booth's desk calls on every surface (2026-12-22)
Lines written for the desktop booth's decks are read in one place (`djhost::desk_calls`) for the offline render, `beatscript
render`, the page and the phone. No syntax, canonical text, net or CID changes. docs/beatscript/desk-calls.md.
- **`do trick on|off|toggle|knob` is played** by the render, the server and the page (stutter, delay, wash, verb_freeze, tape_stop,
  spin_back, half_time, double_time, filter, riser), on the grid `quant=` says, as the booth and the phone play it. It was left
  out of all three (the page said so in its console, the render in its notes). **A program with such a line sounds different
  from before**, so the render version moves to `r5` / `r5rs`. A `duck` line is as it was: the render plays it, the page does not.
- **A split track that is not here** (`do deck seek`, `do deck stem_level`, `do key tempo` on a deck the program writes no part
  for): `missing_reels` names the deck and the stems, for a host to say; the program's own parts play.
- `Render::beside` no longer lists a line the arrangement carries (a trick, the master bus, a `duck`, a `mix`).
- Tests: crates/djhost/tests/desk_calls.rs, crates/beatscript-cli/tests/browser_calls.rs, site/test/unit.mjs.

### Render version r4: every stored render is made again (2026-12-22)
The server keeps a finished render by its CID and the render version, and the sound of many programs has changed (the next
entries, and `kit=`), so the version moves: `r3` / `r3rs` to `r4` / `r4rs`, in the file names, the ETags and the page's URLs. A
program is rendered again the first time it is asked for. Files of `r3` stay on disk and are not served.

### `check` says when a deck names two kits (2026-12-22)
- A deck has one drum kit, and the last one named is heard on all its drum parts. `check` now warns at each `kit=` (line:col) of a
  deck that is not the one heard, and names the one that is. Nothing else changes: the same programs check, with the same sound
  and the same CIDs. BEATSCRIPT.md ("Sounds") and the editor's hover said "a drum part's kit"; they say it is the deck's.
- A form's own `kit=`s are not said where a program only refers to it (`arrange from template(canon, ...)`); written out, they are.
- The `canon` form and four pinned example programs (canon-of-fate, full-fathom-five, rag-rondo, such-stuff-as-dreams-122-reference)
  name two kits on deck A. They are as they were (another `kit=` is another CID); each example's comments say which kit is heard.
- Tests: crates/djlive/tests/kit_conflict.rs, template.rs; crates/beatscript-cli/tests/silent_noops.rs.

### Nothing a program writes is ignored without a word (2026-12-22)
An audit rendered every parameter, voice and control line against the same program without it, and found twelve places where a
line that checked clean changed nothing. What the engine can play is heard now; what it cannot is a warning at its line and
column. No syntax, canonical text, net or CID changes, and every program that checked still checks. **Some programs sound
different from before**: the ones that use what is listed under "Heard now".

Heard now (djrust `fix/silent-noops`):
- **Short notes on slow pads.** A note's envelope is the difference of two decays, its own and the voice's attack, so where the
  two met it was silence: `warm-pad` at 120 BPM with the default `len=2`, or with `decay=200`. A note's decay follows its length and
  the tempo, so a pad could vanish at one tempo and not the next. The envelope now peaks at a sixth of the level or more (what
  a decay 1.6 times the attack reaches). A note at or above that is the sample it was: every pad note of 8 steps or longer,
  and of 4 steps up to 120 BPM.
- **Resonator voices** take `gain=`, `len=` (the ring, when no `decay=` is written), `glide=` with `^`, and `pitch-drop=`.
- **`glide=` and `pitch-drop=`** bend plucked, kalimba and sung voices too.
- **Claps**: `drums-808`, `drums-breakbeat`, `drums-cr78`, `drums-v8` and `drums-lofi` have a clap each, and `drums-lofi` its own snare and
  hats. `kit=drums` is the kit it was.
- **`inst=airhorn`, `booj`, `metallic` and `noise-hit`** are voices of their own; they all played one plain saw.

Said now, by `check`:
- a tonal `inst=` or `sound=synth:NAME` / `inst:NAME` on a drum part; `sound=kit:NAME` on a tonal part, or with a kit the engine does not have;
  `sound=cat:...` and `sf:...` anywhere (BeatScript plays no sampled sounds);
- `inst=unbound`, which was listed and is not a voice (it is no longer listed);
- `wheel load` of an instrument the Wheel does not have, which the render's notes say too;
- on the page: a `duck`, and an `lfo` on a `delay` or a deck's `crush`, which only the render and the app play. A constant or a ramp
  there was already warned about.

Tests: crates/beatscript-cli/tests/silent_noops.rs; djrust tests/silent_noops.rs.

The audit is a test now, crates/beatscript-cli/tests/every_feature_is_heard.rs: about 600 short programs, each documented
parameter, macro, voice, kit and control line with and without, in the render and on the page's engine. A line that changes
nothing and is not said fails it, and so does a documented word with no case. What still does nothing is listed there with why.

### `kit=` is heard (2026-12-22)
- **The bug** (found by the daily loop, 2026-12-21): `kit=drums`, `kit=drums-808` and `kit=drums-cr78` rendered byte-identical
  audio. A part's `kit=` reaches the engine as `setKit NAME`, and the engine looked for an installed *sampled* kit of that name.
  Every kit BeatScript names is a synth kit, so it found none and played the default one, in the CLI render and in any host
  that sends the same op (the page's `mapSound` does).
- **Now** djrust plays the synth kit a deck's kit pick names (djrust `fix/synth-kit`: `synth_kit_pick` in `wave/runner.rs`). The op,
  the nets, the canonical text and every CID are as they were. **A program with a `kit=` other than `drums` sounds different
  from before**: it plays the kit it names. One with `kit=drums`, or none, renders as before.
- A kit is the deck's, as `setKit` always was: when a deck's parts name different kits, the last part's is the one heard.
- `check` no longer warns that `jux` on a part with `kit=drums-808` plays a sampled voice in the middle: it is a synth kit.
- Tests: crates/beatscript-cli/tests/kit_render.rs; section_tempo.rs `the_page_engine_plays_the_kit_the_render_does` (the page's
  engine, natively, sample for sample against the render); crates/djlive/tests/jux.rs; djrust tests/synth_kit_pick.rs.

### beatscript.app: Play makes no clock on the page's thread; the tempo shown stopped is the program's (2026-12-21)
- **The clock is made in a Worker.** Pressing Play on the stream or a render built the program's Timeline (a full check of the
  program) on the page's thread to take its clock: 4.2 s on examples/beatscript/deep-house-60.beatscript in Chromium, a
  frozen page while the sound started. Now `clock-worker.js` checks the text as the Timeline does (the programs the page was
  told included) after each check that passes, and hands back the clock's own data (`BeatscriptClock.data()`,
  `beatscript.clock/1`: the tempo events, the song's length, whether it loops, the sections), which the page rebuilds with
  `BeatscriptClock.from_data` (djlive `view::Clock::from_data`), every answer the same to the bit, without a check. A Timeline
  the page already drew lends its clock. The sound starts at once: a stream whose clock is not here yet plays with no grid
  (never a tempo of the page's own) and gets its song position when the clock comes (its first grid is bar 0, then where the
  music is, so the runtime counts the bars to it); a render brings its clock (the render Worker checked the program, and its
  result carries `clockData`). After that the playheads are the engine's clock (`clock.runBar(mediaTime)`), as before. The
  engine's time line and the queue's "N minutes" take the same clock when it comes. A page with no Worker builds it as
  before, once idle. The timeline view's JSON is unchanged, byte for byte.
- **The tempo shown stopped is the loaded program's.** After another program was loaded while stopped (in the Timeline or
  anywhere), the transport kept the last tempo that played. It now shows the loaded program's one tempo, the engine's
  (`BeatscriptClock.tempo()`, the view's `tempo`), and nothing for a program whose tempo moves; playing, the runtime's.
- **The beats in a bar are the engine's.** A chip's title (`bar 9 beat 3`) counts the beat in
  `beatscript_beats_per_bar()` (djlive `runtime::BEATS_PER_BAR`), not a 4 of the page's own.
- **The problems strip clears the notch** (`safe-area-inset-left/right`), as the top bar, the header and the transport do.
- **The player package builds again**: `site/player/build.mjs` carries `speech-voices.js`, which the worklet imports.
- Not changed: Play still checks the text on the page's thread (`runCheckNow`, 4.2 s on deep-house-60) and the runtime's
  first `eval` and `service` run there too, as before this release; and the Timeline view still builds its Timeline on the
  page's thread when it draws a program.
- Tests: crates/djlive/tests/view.rs (a clock's data rebuilds the same clock for every example, curve and loop), crates/djweb
  (`BeatscriptClock.from_data`, `tempo()`, `beatscript_beats_per_bar`), site/test/unit.mjs (the clock Worker, `ClockSource`, a
  stream's late clock, a render's clock from its data, the transport's tempo, the queue's minutes on a late clock, the beat
  count, the notch on the problems strip), site/test/timeline-browser.mjs (stopped, the tempo is the loaded program's; in Code
  view Play builds no Timeline and the render's playhead is the engine clock's bar).

### beatscript.app: one clock, the engine's; the phone's header, the notch and a finger's targets (2026-12-21)
- **The engine's clock (`BeatscriptClock`).** `BeatscriptTimeline.clock()` hands out the program's clock (djlive `view::Clock`):
  its tempo map both ways, the runtime's count round a song that loops, the grid's beat and tempo at a second, the bars a play of
  so many seconds takes and the status words at a second. The stream's grid is on it (it took the first tempo: on
  examples/beatscript/tempo.beatscript the playhead and the header fell behind the music), and so are the render's grid, length,
  cut and progress, the position line, the engine's time line, a seek, the queue's minutes and the radio's elapsed time.
  `render-model.js` keeps no tempo arithmetic: `programClock`, `constantSeconds`, `clockSeconds`, `clockBeat`, `clockBar`,
  `clockBpm`, `barsIn` and `barsFor` are gone, and `renderPlan(report, limits, clock)` and `statusAt(seconds, plan)` take the
  engine's clock (`clockOf`), never a guess at a tempo: a page without the clock does not render, its stream gives no grid and
  its time line no time. The `./render-model` export of @stackdump/beatscript-player changes with it. The JS and the wasm ship
  together.
- **A phone on its side**: in the Timeline the header is one row again (two rows were 77 of 390 px, and 6 of 8 lanes showed).
- **The corner** says the song's bars on one line and its time on the ruler's row under them, both whole: it was cut to an
  ellipsis on a phone and for a long song on a desktop, with the rest only in a tooltip a finger cannot open.
- **The notch at every width**: the top bar, the header and the transport pad for `safe-area-inset-left/right` (and the
  transport for the bottom) at every width, not only under 480 px: a phone on its side is wider than that.
- **A finger's targets**: under a coarse pointer Play, the sound settings and their sources, the level, feedback, the decks'
  caret and the logo's link are 44 px.
- Tests: crates/djlive/tests/view.rs (the clock both ways, round a loop, against every example's check and view),
  crates/djweb (`BeatscriptClock` is the engine's, bit for bit), site/test/unit.mjs (the plan needs the clock, the stream's and
  the render's grid on two tempos and round a loop, the queue's minutes, the facade's clock, the notch in the sheet),
  site/test/timeline-browser.mjs (the header's one row and every lane at 844 x 390, the targets, the corner whole).

### beatscript.app on the tempo map: the render, its clock, the header and a seek; a tap says what it does (2026-12-21)
- **One clock, the engine's tempo map.** Every place the page turns bars into seconds or back reads
  `BeatscriptTimeline`'s tempo map (its `clock()`, above): a browser render's length, frames, cut at 600 s and
  progress, the clock it gives the runtime (so the header's bar and section and the follow view), the card's position line, a
  seek, the engine's time line, the queue's "N minutes" and the radio's plan and position. They all took the program's first
  tempo: on examples/beatscript/tempo.beatscript a render was 96 s of a 77.96 s song, and a tap on bar 13, 25 or 37 read bar 11,
  20 or 29 in the header (paused, bar 31 read bar 24). Now the render is 77.96 s and the header reads the bar tapped, playing and
  paused. A song at one tempo is timed as before, frame for frame. The in-browser engine still
  plays a ramp at its start tempo (`deck tempo` is not in it), so a ramp's audio and the map differ by up to a bar there.
- **A seek lands in its bar.** At 140 the start of bar 41 is 159.99999999999997 beats, and a seek there read bar 40 and the
  section before; a bar's first sample is now that bar, and a seek goes a millisecond in. Paused, the playhead and the header go
  to the tapped bar at once and stay.
- **The engine answers the Timeline.** The section under the playhead, where the playhead is drawn and the bar a tap lands on are
  `BeatscriptTimeline`'s (one per text, kept by the page for the editor's program and the one playing: `app.programTimeline`), the
  drawing goes as far as the view's `extent` and the corner says its `seconds`. `playheadBar` and `sectionAt` are gone from
  timeline-model.js. A chip that fires within a bar is drawn at its fraction, a tick on each beat it lands on.
- **A refused text clears the lanes**: never another program's lanes under this one's name. The note is in words ("This code
  doesn't check yet...", "Fetching the programs this one uses...", "The Timeline can't draw this program yet."), with the engine's
  line:col in its tooltip.
- **A tap that cannot seek says why**, in the strip under the header, with a button: "Seeking a bar needs the Render source."
  [Use render], "Press Play: a tap then seeks the render." [Play], and the rest (timeline-model.js `seekHint`). A render holds at
  most 256 bars and 600 s: the bars after it are shaded and a tap there is refused ("The render stops at bar 256"), where it
  went to the end of the audio; bars drawn after the song's end are shaded too. A tap under the last lane does nothing; the ruler
  and the section strip still seek. After a seek the bar and section it went to show for a moment ("bar 21 · breakdown"), and a
  mouse shows the bar and section under it.
- **Follow (L) is the Timeline's too**: off, the lanes stay where they were put.
- **Touch and small screens.** The lanes are `touch-action: manipulation` (two quick taps do not zoom) and do not select text,
  call out or flash grey under a finger; the Timeline pads for the notch (`safe-area-inset-left/right`); a screen on its side
  shorter than 500 px (a phone in landscape) keeps the full labels over 22 px lanes; under a coarse pointer the header's
  Code | Blocks | Timeline, Follow and Hide are 44 px tall (an iPad on its side had them 23 px).
- Tests: site/test/unit.mjs (the clock both ways, a plan and its cut on a tempo map, the frames, the position line, the render's
  clock in RenderPlayer, the queue's minutes, the hint's words; with the module: `BeatscriptTimeline`'s answers, tempo.beatscript's
  plan against its check and a seek to every bar of it, every example's plan against its check, the drawing to the `extent`) and
  site/test/timeline-browser.mjs (the hint and Use render, a paused seek and the header, under the last lane, tempo.beatscript
  playing and paused, a `use <cid>` program, a refused text cleared, the short layout, 44 px targets). No program's text, CID,
  nets or audio change, nor the view's bytes.

### The timeline view: the song's length apart from how far to draw, its seconds and tempo, `every` finer than a bar, and the page's stored programs (2026-12-21)
- **Two lengths** (`beatscript.timeline-view/1`: never released, so its number stays). `song_bars` is now the song's length as
  `check` says it, and `null` for a program that plays on (it was the 16-bar drawing window there). The new `extent` is how many
  bars to draw: the song (or that window), and further where a block or a chip is placed past it. A chip at bar 10 of a 4-bar
  song, or a delay held `for 20 bars` from bar 2, was drawn off the end; now the drawing holds them, and the song is still 4
  bars. A program that plays on is drawn at least 16 bars (it was as far as its furthest line, so `at bar 5 for 2 bars` drew 7).
- **Seconds and tempo.** The new `seconds` is `check`'s (one rule, `Compiled::report_seconds`, which `check`'s report now calls
  too; its bytes do not move), so a corner can say the length from the bytes it draws. `tempo` is the one tempo the song plays
  at (it was the first `tempo`, even where a section changed it), and the new `tempo_changes` says when it moves, so a booth whose
  track has one grid can refuse such a program.
- **`every` finer than a bar** repeats by its own step: `every 2 beats` every half bar, `every 1/16 bar` every sixteenth (at most
  64 marks), where the view rounded the step up to a whole bar. `check`'s report keeps its whole-bar `every`. A ramp's chip lasts
  its `over` (`filter lp 400 -> 6k over 8 bars` is 8 bars long) where the line has no `for`.
- **The ruler** goes on doubling past 64 bars (128, 256 ... up to 2^31), so a very long song on a narrow strip has its labels at
  least 32 px apart, and few of them. The steps up to 64 are as they were.
- **What the view resolves.** `beatscript_timeline_view` and `beatscript_bar_seconds` resolve an `import` or a `use` of a stored
  program from the programs the page knows, as its `check` does, so `borrowed-by-name` draws once the page has the program it
  borrows. The booth knows none, so there such a program has no view. `beatscript_api::view::view` is the booth's call: it
  installs the seeded generator as the page's does, so a `gen@` program draws the same bytes in both; `view_known` is the page's.
- **`BeatscriptTimeline`** (new in the module): one check of a text, and what the page asks of it while it plays: `json()`,
  `section_at(bar)`, `playhead(bar)` (a song held to its length, a program that plays on round its drawing), `snap_bar(bar)` and
  `bar_seconds(bar)`, so the page works none of it out.
- The view still checks a text that is not canonical twice (the text, then its canonical text). A check of the text as written
  labels blocks as it spells them (`e(4,16)`, `x?`), and about a quarter of the CC0 programs would draw other labels than their
  canonical text's; crates/djlive/tests/view.rs pins it.
- Tests: crates/djlive/tests/view.rs (the goldens re-blessed for the new keys and the ramps' lengths, and two new: timing,
  follow; the raw and canonical text of every CC0 program give one view; extent, tempo, seconds, sub-bar `every`, ramps, the
  ruler for any length, section index, playhead and snap), crates/beatscript-api/tests/view.rs (the view's length and seconds
  are check's for every example; the page's and the booth's calls draw one view, a `gen@` one too; a stored program the page
  knows), djweb (the class, and the exports equal the booth's call). No program's text, CID, nets or audio change.

### beatscript.app's Timeline draws the engine's view, and a tap seeks a render (2026-12-21)
- **The Timeline draws `beatscript_timeline_view(text)`** (djlive::view, docs/BEATSCRIPT.md "The timeline view"), the bytes the
  booth embeds, in place of the check's report worked over in JS. `js/timeline-model.js` no longer reads the program's text: lane
  labels, how far to draw and the plays-on window, 0-bar blocks, `every N` chips and which samples are private (a regex over the
  text, before) are the engine's. It keeps the page's own geometry (a bar's width, the ruler's bars, the playhead from the
  runtime's status, following it, a still tap, the phone's layout). The ruler labels every `beatscript_ruler_step(px)` bars (1, 2,
  4 ..., at least 32 px apart; it was every 4, 8 or 16). A block's label is now the program's canonical spelling, since the view
  is built from the canonical text (`db1` reads `c#1`, `x?` reads `x?0.5`, `e(5,8)` reads `e(5, 8)`). A block's tooltip no longer
  names its line (the view has no spans), and a spoken sample's clip (say-phonon-140) is no longer drawn as private. A program
  that imports another, or uses a stored one, draws as its check resolves it (the entry above). A text that does not check, or
  that the view cannot draw, clears the lanes and says why (the first entry above).
- **A still tap on the lanes seeks**, as the booth's Timeline does, while a render of the drawn program plays (the Render
  source): to the start of the tapped bar (`beatscript_snap_bar`), at the second the new `beatscript_bar_seconds(text, bar)`
  gives through the program's tempo; forward, the runtime counts on to it; back, a fresh run catches up. A swipe scrolls the
  lanes, a tap on a label does nothing, and on the engine or the stream a tap says what would seek (the first entry above): the
  runtime cannot start from a bar yet (that is the debugger design's virtual program clock, docs/design/BEATSCRIPT-DEBUGGER.md §4.2).
- Tests: site/test/unit.mjs (the drawing of a view; the geometry; the module's view equals the engine's goldens byte for byte;
  every example's view against its check; bar seconds against the check's length) and site/test/timeline-browser.mjs (the
  view's bytes and sha256, the ruler's step, a tap that seeks forward and back on a render, a swipe and a label that do not, no
  seek on the engine). No program's text, CID, nets or audio change.

### `beatscript render` follows the tempo: a section's `tempo 60`, a ramp, an `at bar N: tempo` (2026-12-21)
- **The bug** (found 2026-12-20): the CLI render clocked the whole song at the program's first tempo. A section's `tempo 60` did
  slow the engine (its nets carry the tempo), but every beat the CLI placed in time (the render's length, `--from-bar`, each
  section's load, the control lines, the moves' clock) was a frame at the first tempo. So after a slower section the next one
  loaded early and the song was cut at `bars x 240 / first tempo`: 4 bars at 120 + 4 at 60 + 4 at 120 (32 s) rendered 24 s,
  its second section cut to 2 of its 4 bars and its third loaded at 16 s. `check`'s `seconds` made the same mistake (24).
- **Now** the render plays the tempo curve the desktop's render (`djhost::beatscript_render::arrangement`) plays: djhost's
  staircase of tempo-fader moves (`beatscript_tempo::Curve`), each section's nets made at the tempo the curve gives them,
  every event tagged with the tempo it falls in, and every beat placed on the staircase's clock
  (`offline_moves::Clock::of_steps`). The repro is 32 s with every kick on its section's grid, a ramp is as long as the tempo
  map to the frame, and the CLI's lazy arrangement of a tempo-changing program equals djhost's, event for event
  (crates/beatscript-cli/tests/section_tempo.rs; the old pin in render_inproc.rs no longer excuses a tempo curve). `check`'s
  `seconds` go through the tempo map (32). `listen`'s window and `export`'s length follow the same clock.
- **djhost too:** a section whose tempo is more than the fader's ±50 % from the one before its bar line (60, then 120) was
  held at the edge (the repro's third section played at 90). Its nets are now made at the tempo nearest the one before the
  line from which the fader reaches the whole section (80 there), and the fader is set again a millisecond after the net
  lands, so it lands on its bar line. A program the fader already reached gets the same arrangement as before.
- A program whose tempo is one number renders **byte for byte as before** (md5 of the s16le stream, main against the branch:
  acid-303, render-controls, perform-moves, macros, mix, shapes, deep-house-60). No program text, canonical form or CID changes.

### The mix bus's colour: `master: tape`, `tilt`, `noise`, a standing character (2026-12-17)
- **Three master lines**, all optional, for the "smear" an ACE cover or a tape machine puts on a mix, standing for the whole
  program (or a section), not fired on a bar: `master: tape 0.3` (a soft saturation with unity small-signal gain: harmonics,
  transients rounded, no louder; `off`), `master: tilt -0.3` (a tilt around 800 Hz, -1 dark to 1 bright, up to 4 dB a side,
  and below 0 a gentle lowpass; `dark` = -0.5, `bright` = 0.5, `flat` = 0) and `master: noise 0.2` (a hiss bed at
  -84 + 48 x noise dBFS, the same hiss on every player; `off`). With `master: reverb` (verb) and `master: comp` (glue) they
  are the five lines of a character (BEATSCRIPT.md, "Colour: a standing mix character"). Each ramps, takes an lfo, holds
  (`for N bars`, put back at 0), and a section's own line overrides the program's for that section.
- **Engine:** djrust's new `fx::bus_color` (djrust feat/mix-bus), first on the master bus, before the trim. The lines compile
  to `mixer {master_tape | master_tone | master_noise}`, sent as the same `master_bus` live op the bus's other lines are:
  engine-calls.js `mapCall` (the page), `browser.rs` (the render, `listen`) and djhost `beatscript_render` (the booth's
  arrangement). At 0 a stage changes no sample: **a program with no colour line renders as before, byte for byte** (the
  render pins hold), and its text and CID are what they were.
- `check` holds each value to its range and says the nearest; `tape`, `tilt` and `noise` are words only on a `master:` line
  (free names elsewhere). `listen`'s `master_bus` gains `colour`: the least and greatest `reverb`, `tape`, `tilt` and
  `noise` heard. Grammar, LSP hover and completion, highlighting, the registry's `mixer` noun, cheat sheet (the Control
  table), BEATSCRIPT.md. Parity repros 35-38.
- **The word is `tilt`** (Matt, 2026-12-19): the run that built it called it `master: tone`; it is `tilt` so it is not the
  acid voice's `tone=`, which is another knob. The `mixer` key stays `master_tone` and djrust's bus op `tone`, so the page,
  the render and the booth map it as before.
- **Not added:** a width (chorus/detune) knob, which on the sum would smear the kick and bass too, and a sidechain
  "breath" on the bus compressor, which `duck` already does.

### `deck A: shift N`: a deck displaced in its section, carried across the bar lines (2026-12-17)
- **What was missing.** A cover that held a half-beat push for whole sections (static-floor GAPS.md, gap 4) could only be
  written as `~ * rot 2`: `rot` turns each bar inside itself (a pre-echo from the bar's own end at every section start),
  moves only `let` patterns (not inline ones) and, as a glob, turns chord cycles too.
- **Now** `deck A: shift 2` (or `shift -1`; -15 to 15 sixteenth steps, `+` optional) plays every part of the deck in its
  section that many steps later: inline and `let` patterns, drums, bass, chords, chance parts, `jux` twins and the song's own
  parts there. The deck's cycle is one ring of `period * 16` steps turned by N, so a hit on step 15 lands on step 1 of the
  next bar and a `<a b>` cycle keeps its bar order; the section's first bar opens with the tail of the cycle, what the loop
  played just before. Outside every section it is every section's (a section's own replaces it). A compile-time turn of the
  nets: no engine change, no new call. Programs without `shift` keep their text and CID (every program under examples/ and
  site/ that `check` accepts was compared, base against branch). `shift` stays a free name everywhere but after `deck X:`.
- Docs: BEATSCRIPT.md "Deck shift", the targets and Control tables, the grammar (`headed`); the cheat sheet shows the line.
  Tests: crates/djlive/tests/deck_shift.rs, and `a_shifted_deck_plays_two_sixteenths_late` in beatscript-cli's section_grid.

### `vary(p, depth, seed)`: a line that writes a new bar every bar over a fixed skeleton (2026-12-17)
- **Why.** Basslines transcribed from played covers follow a rhythm template and the chord roots and write a new bar
  every bar: the best 1- to 8-bar cycle of lets still misses 5 to 9 notes a bar. Writing them note for note is 32 lets a
  section.
- **Now** `vary(p, depth)` / `vary(p, depth, seed)` / `vary(p, depth, seed, bars)` is a pattern transform. The skeleton of
  `p` (accented steps, slides, the steps on the beat) stays as written; in each bar, each other note is re-picked with the
  chance `depth` (0 to 1) among the notes of the key within a fifth (never itself), steps and the triad on the skeleton
  note before it first, and a re-picked note moves a sixteenth with the chance 1/4 into an empty step that is not a beat.
  The part comes round after `bars` bars (default 8, 1 to 64; with `p`'s own alternations, their lcm). Every choice is a
  hash of (seed, bar, step, note): the same text, the same notes, the same CID. `depth` 0 is `p`. On a drum part it is an
  error that points at `degrade` and `maybe`. `vary` is now a word a `let` cannot take (no program in the repo did).
- **Decided** (Matt, 2026-12-19): `vary` changes the pitch only (the 1/4 chance of moving a re-picked note a sixteenth is
  gone: timing is `deck A: shift N`'s), and it re-picks toward the section's numeral chord when the section has one (its
  first tonal part with a Roman numeral, `harmony` first, read as a harmony part reads it, the chord sounding at that step;
  that chord's tones may leave the key), else the key's triad on the skeleton note before, in the key, as built. `vary`
  stays a reserved word and its seed optional.
- **Where:** djlive `vary.rs` (and `pattern::TRANSFORMS`, its period), `answer::dice` (a `vary` with no seed is dice),
  the language server's signature and argument names, the card lexer, the Blocks parameter names, BEATSCRIPT.md
  ("Pattern transforms") and so the cheat sheet, and the ontology's generated vocabulary. Programs that do not use it keep
  their CIDs. Tests: crates/djlive/tests/vary.rs.

### `tone=` on the acid voice: a round, dark bass that still takes `!` and `^` (2026-12-17)
- **Why.** The Static Floor covers turned the root's open 303 into a closed, round bass (harmonics 2.0 to 2.8 times f0, brighter
  section by section), which `acid` at its lowest `cutoff=` still overshoots (3.0 to 3.9) and `sub-bass` matches but plays with
  no accents or slides.
- **Now** `inst=acid tone=10 cutoff=200`: a sixth acid knob, the oscillator from a sine (0) to the saw or square (100, the
  default), mixed between; on every note's binding as `"tone"` only when set. One knob of a voice that has the marks, rather
  than the acid knobs on every bass voice: no other voice changes, the knob steps per section like `cutoff=`, and the saw at
  100 is the voice to the sample. Not a reserved word. Programs without it keep their text and CID (`cid_pins`).

### `swing=` on a part: swing per part, and so per section (2026-12-17)
- **Why.** The Static Floor covers swing their hats and not their clap, by an amount that changes from section to section
  (+0.05 to +0.10 of a sixteenth); `swing` was only a setting of the whole program, on every deck.
- **Now** `deck A: hihat drophat swing=0.2 | clap clap2`: the part's odd sixteenths sound `s / 2` of a sixteenth late (the
  program's `swing` scale), on top of the program's. The net carries `"late"` (hundredths of a sixteenth) on those notes'
  bindings only when set, and the engine (djrust `NoteExpr::late`) holds each back that long. A section's lines carry their
  own `swing=`, which is the per-section swing; a `swing` statement inside a `section { }` is not added (see the run's notes).
  Programs without it keep their text and CID (`cid_pins`).

### `gain=` on a part: a level per part inside a deck (2026-12-17)
- **Why.** The Static Floor covers (val run b1428b42) hold their pad 12 to 18 dB further up against the mix than `vel=127` lets a
  `warm-pad` reach, and `level`/`trim` act on a whole deck, so a pad sharing a deck with the drums could not be brought up alone.
- **Now** `deck A: harmony chords inst=warm-pad gain=+8db`: whole dB, -24 to 24, on top of the velocities. Each note's binding says
  `"gain"` only when set and not 0, and the engine (djrust `NoteExpr::gain_db`) scales the voice's amplitude, not what the
  velocity opens. A part parameter and not a `mix { A.harmony +8db }` block: the level sits by the voice and the velocities it
  moves, a section's line says its own, and no new way to name a part is needed. `gain` is not reserved: `let gain = ...` still
  names a value. Programs without it keep their text and CID (`cid_pins`).

### Sections keep their first bar on a threaded engine (2026-12-18)
- **Fix: on the booth (and any engine that relocates on a worker), every section after the first played a bar short** when a
  part set a `kit=`/`sound=`: the retarget reached the deck after the section went in at the bar line but before its first
  step, and djrust b35d918 put it in at once from the next bar line, skipping the section's first bar (five 4-bar sections
  rendered 4, 3, 3, 3, 3 bars by `djapp render-btw`). The deterministic renders (`beatscript render`, the site's render
  route) were not affected. Pin: djrust ac5be51 (a retarget prepared from another tick waits for the bar line; test
  `bar_line_swap.rs` `a_song_carried_on_from_the_next_bar_waits_for_it_even_before_the_first_step`). No program's CID changes.

### Sections land on the bar line (2026-12-18)
- **Fix: each section after the first started a sixteenth later than the one before** (five 4-bar sections of `four` read
  +0, +1, +2, +3, +4 sixteenths, in the CLI render and the booth's alike). djrust's hand-over at a bar line now plays the
  bar's last step and starts the next section on the bar line, and a `kit=`/`sound=` retarget of a waiting section keeps it
  there (djrust `WaveOptions::bar_line_swap`, on in `WaveOptions::extended()`; the Swift-parity goldens keep it off). Pin:
  djrust b35d918. Test: beatscript-cli `section_grid` (every kick within 5 ms of the grid). No program's CID changes.

### Rings and the resonator: polyrhythm, step probability on rings, arps on a ring, a physical-modelling voice and insert (2026-12-17)
- **`against(p, q, ...)`**: rings stacked over one slot, each dividing it into its own steps (`against(3, 4)`, `against(5,
  e(3,8))`), their hits played where they fall: a hit between the sixteenths carries its place in the step on its binding
  (`offset`, 960ths) and the engine (djrust `NoteExpr::offset`, through the ratchet/flam strike plan) sounds it there. True
  polyrhythm; hits on the grid carry nothing, so no pinned CID moves. A `?` on a ring's term is the seeded toss as ever.
- **`arp(chord, mode[, n], on=RING)`**: the notes are a ring of their own, one a hit of the rhythm ring, so the tune and
  the rhythm come round at their own lengths (four notes on `e(3,8)`: every four bars); a hit a chance drops still moves
  the notes. A named argument may now be a pattern or a call.
- **The resonator voice** (`inst=resonator-string`, `-bell`, `-bar`, `-membrane`; djrust `wave::resonator`: Karplus-Strong
  and modal synthesis) with part knobs `bright=`, `structure=`, `mix=`, `exciter=noise|impulse` and `decay=`; a warning on any
  other voice. **The resonator insert**: `deck A: resonator bell`, `deck A: resonator a2 0.4` (ramps and lfos),
  `resonator decay|bright X`, `resonator off`, as `inserts` calls the page, the render and the booth map alike.
- Grammar, docs (BEATSCRIPT.md, `ext-rings.md`, `ext-resonator.md`), beatscriptls, highlighting, the ontology (polyrhythm,
  polymeter, step probability, ring arpeggio, resonator, Karplus-Strong, modal synthesis, the resonator insert), the
  instruments note, PARITY.md, two examples. Tests: djlive `rings_resonator`, beatscript-cli `browser_calls`; djrust
  `wave_resonator`, `instruments` and the resonator's unit tests.

### The editor on a phone: the header row fits, the code does not wrap, Format is in the menu (2026-12-17)
- **What was wrong** (Matt's Android Chrome, 412 px, the keyboard up). The header's second row held the playing section's name, its
  phrase dots, the Code | Blocks | Timeline tabs, Follow and the close (back to the player) on one line: the name was cut to
  "brea...", and at 412 px the close button (✕, `#btn-hide-code`) was drawn past the right edge, under the row's `overflow: hidden`.
  In the code view the text soft-wrapped, so a 16-step pattern left one `~` on a row of its own and the `#! forked-from` CID broke in
  two; and the floating `{ } fmt` button sat over the first rows of the text.
- **Now** under 860 px the header is two rows: the section, its dots and the state have a row of their own (nothing cut), and the
  tabs, Follow and the close have the next, each 44 px, all on screen at 360 to 860 px (the wrapped row also fixes a tablet at 768 px
  while a track plays, where the close was off screen and the page scrolled sideways). Under 760 px the code does not wrap: the text
  is `white-space: pre`, the code layer is as wide as its longest line and the editor scrolls sideways under the sticky gutter, the
  caret kept on screen (`editor.js` `_size`, `_revealCaret`); under 430 px the code is 12 px with a 54 px gutter, so a 16-step
  pattern line (47 columns) fits a 412 px screen whole, columns in line. Under 760 px Format is the menu's first entry in the code
  view (`#btn-fmt-m`, 44 px; not shown in Blocks, Timeline or the player) instead of a button over the text. Desktop is unchanged.
- The close button Matt took for Radio is `#btn-hide-code`; Radio (`#lnk-radio`) is in the menu and the player's own button, as before.
- Tests: `mobile.mjs` (the corner button is gone on a phone, Format is in the menu; the code does not wrap; the header's five controls
  are on screen, 44 px, the section's name whole above them), `unit.mjs` (the menu's ids), `caret-check.mjs` (typing at the end of a
  long line keeps the caret on screen). `layout-shots.mjs` takes the before/after pictures (the Code, Blocks and Timeline views at
  any widths, playing, with the keyboard's height).

### The booth's arrangement render hears the master's filter, resonance, reverb and drive (2026-12-15)
- **What was wrong.** `djhost::beatscript_render::arrangement` (what `render_arrangement` plays: the booth_render example,
  `beatscript test`'s level asserts, beatscript-round's offline render, an arrangement exported to the desktop) had no op for
  an insert or the FX unit, so `master: filter ...`, `master: resonance`, `master: reverb`, `master: drive` and a deck's
  filter, delay, reverb or crush were silent in it (named in `NotInRender`, not heard). A seeded@7 song lost its sweeps and
  reverb and read 0.9 to 3.1 LU hotter than beatscript.app, hard on the -1 dBTP limiter.
- **Now** those lines are in the arrangement as the very engine ops the page sends for them (`beatscript_render::page_ops`,
  engine-calls.js `mapCall` and `browser.rs` line for line: the `inserts` live op for the filter's switch, sweep and
  resonance, each deck's `reverbWet` for a reverb's mix, `masterFx crush-bits` for the master's crush, the FX unit's `fx
  drive`; what the page ignores, the booth's way, the insert on the strip's chain), on the beats `beatscript render` plays
  them, a knob not sent again at the value it has. They are marked `via: btw.page`; the desktop's `render` / `render_with`
  (clips, renders with the control net) skips them, since its net already plays those lines. `beatscript render` (the
  site's path) is unchanged, byte for byte.
- **Measured** (gir, djrust 0d89222, 48 kHz, the ten seeded@7 standard songs from val run 1a53a6a0): the booth's render is
  within 0.12 LU of `beatscript render` on all ten (was 0.9 to 3.1 LU hot), true peak within 0.53 dB (was pinned at -1.05
  dBTP). Tests: `the_booths_render_hears_the_masters_filter_and_reverb_and_measures_as_the_site` (render_inproc, fails
  before: the render with the lines was the render without them, -12.04 vs the site's -16.36 LUFS),
  `inserts_and_the_fx_unit_are_the_same_ops_on_the_page_and_in_the_arrangement` (browser_calls), and djhost's
  `the_masters_filter_reverb_and_drive_are_in_the_arrangement`, `the_page_ops_of_an_insert_the_page_ignores_are_the_booths`.

### The master bus: `master: trim`, `comp`, `loudness`, `limit`; the limiter on at -1 dBTP everywhere (2026-12-14)
- **Four master lines**, all optional: `master: trim +2db` (a clean gain, -12 to +12 dB, ramped without zipper noise),
  `master: comp 0.5` (a glue compressor, 0 to 1, `on` = 0.5, `off`: about 2:1, slow attack, automatic release, a few dB at
  most), `master: loudness -14lufs` (a slow BS.1770 short-term leveler toward a target, -30 to -6 LUFS, or `off`) and
  `master: limit -1dbtp` (a lookahead true-peak limiter, -12 to 0 dBTP, or `off`). The trim and the compressor ramp; every
  one holds (`for N bars`) and is put back at rest. New units `lufs` and `dbtp`; a dB value may be written with a `+`.
  `comp`, `loudness` and `limit` are words only on a `master:` line (still free names elsewhere).
- **Defaults: the limiter is on at -1 dBTP for every program on every player; the loudness stage is off unless a program
  asks.** The engine is djrust's new master bus (`fx::master_bus`, docs/MASTER-BUS.md in djrust), after the post chain and
  before the master level, in the one render path the browser's wasm, the offline render (`render`, `listen`, the farm), the
  booth's arrangement render and the FFI share. The lines compile to `mixer {master_trim | master_comp | master_loudness |
  master_limit}`, which every player sends as the engine's `master_bus` live op (engine-calls.js `mapCall`, the render's
  `browser.rs`, djhost `beatscript_render`); the registry's `mixer` noun takes the four keys. The page puts the bus back at
  rest when a program stops.
- **`listen`** gains `master_bus` (the settings, the limiter's deepest reduction and the share of frames it limited, the
  compressor's reduction, the loudness stage's gain range) and a `limiter:hard` warning. Its loudness fixes know the
  limiter: a quiet master with no true-peak room is told the `master: trim +Ndb` (or `master: loudness`) that gets there,
  where it used to say BeatScript had no limiter. Its true peak is now read with BS.1770-4's own FIR (djrust
  `fx::true_peak`, the one the limiter holds its ceiling with): the shorter FIR it had read up to 0.6 dB over on bright
  programs at listen's 22.05 kHz, so a limited master showed -0.4 dBTP where the audio is at -1.05.
- **Measured** (gir, djrust 0d89222): the page (wasm in headless Chrome) and `render` agree within 0.05 LU on the five master
  repros (site/test/parity/repros/30-34) and the site examples hold their level gate; the booth's arrangement render
  (`cargo run -p beatscript-cli --example booth_render`) equals `render` to 0.00 LU on the repros. Over the 70-program
  seeded@7 corpus `listen` reads a true peak of -1.9 dBTP or under (the limiter idle); with `master: trim +6db` added, all 70
  at -1.0 dBTP (the limiter taking 3.4 dB at the median, 5.1 at most).
- Grammar (`action`), check, fmt, LSP hover and completion, highlighting, BEATSCRIPT.md ("The master bus"), the polish
  guide and the cheat sheet. Programs with no master line keep their CIDs, and seeded@1-7 print what they printed: the
  generator emits no master line.

### seeded@7: each voice at its role's level, the chords two octaves under the hook; the default (2026-12-13)
- **A static table of voice loudness**: `beatscript voice-levels --write` measures every (role, voice) the seeded generator can
  pick with `listen` on a fixed reference program (alone on its deck, at the role's working velocity, half of it, and an
  octave off) and writes `crates/beatscript-api/src/voice_levels.rs`, plain numbers. Nothing renders when a program is
  generated. `--check` (and a `beatscript-cli` test) measures again and fails past 0.75 dB, saying how to regenerate.
- **seeded@7** (`gen@7`, the default) is seeded@6's program with each chord, comp, hook and arp part's velocities moved by the
  decibels between its role's target and its voice's tabled level at the octave it sounds, over how far a velocity moves that
  voice, on a half-decibel grid. A voice that cannot reach its role's level at velocity 127 is not cast in it (the muted
  pluck as a hook: acid seed 1's lead now sits 6 dB under the kick in the mix, where seeded@6's sat 21 dB under). The chords
  sit two octaves under the hook: the hook goes up an octave when its voice keeps its level there, else the chords come down.
- Measured whole-song over 70 programs (`docs/genmix/`, `tools/genmix/`): parts buried more than 8 dB under the kick where they
  are meant to be heard 22 -> 6; chord/hook/arp clashes in the mid band 186 -> 119; kick/bass sub clashes 0 -> 0; worst true
  peak -2.4 -> -2.0 dBTP. Bass/chord clashes in the low band rose (66 -> 116), and ambient's three songs land at -15.2 to
  -15.4 LUFS (seeded@6: -14.7 to -14.8).
- seeded@1-6 print what they printed (9,614 programs compared byte for byte); gen@7 pins added.

### Licence states on lineage; sharing refuses nfd and unknown, publishing is cc0-only (2026-12-09)
- **`license=`** on a `#! from:` lineage line records a parent's licence: `cc0`, `licensed`, `nfd` (not for distribution),
  `unknown`, or the SPDX id it is licensed under (`CC-BY-4.0`; `CC0-1.0` is cc0). ACE input audio is recorded the same way. An
  audio parent with no `license=` is unknown. **`#! distribution: none`** says a program is not for distribution. The states rank
  cc0 < licensed < nfd = unknown, and the worst ancestor wins. `check` reports the text's view as `license`; an unknown ancestor
  is an info note and nfd without the line a warning, never an error (private work plays as it did).
- **Share time, on the server**: the storage gate works out a program's effective licence from the lineage beatscript.app itself
  stored (a program parent it does not have is unknown) and refuses nfd, unknown and `#! distribution: none` with
  `422 not_for_distribution` and a message that names why. The page keeps such a program in the page (engine only).
- **Publishing is cc0-only**: the sitemap, feeds and dump list a program only when its effective licence is cc0, licensed
  included in what is held back; one switch (`lineage::licence::PUBLISH_ALLOWS_LICENSED`) would change that.
  `Lineage::effective_licence(cid)` gives the state, the node that set it, why, and the licence ids of licensed ancestors.
- Header lines only: no CID, pin or golden moves (`cid_pins.rs` writes every state, an SPDX id and the distribution line into
  every pinned program).

### An explicit key that is the genre's own makes the same program (2026-12-09)
- **`generate` with `key=` the key a program prints** now makes that same program. A genre whose home key is pentatonic or
  blues (ambient) prints it as the seven-note key it comes from (`key c`), and asking for `key=c` lost the five-note hook, so
  a program made again from its own `key` line (the phone's next seed) came out with a different melody. Only seeded@5 with
  that explicit key changes; every pinned CID, golden and stored program is unchanged.

### A mark set apart from its step is said at the mark (2026-12-08)
- **`a1! ^`, `a1 !`, `a1 ?0.3`** (a step's slide, accent or chance with a space before it, at the start of a pattern or after a
  rest too) is now an error at the mark that says how to glue it: "`^` must touch the step before it: write `a1!^`". Before, it
  was "expected a pattern term" or "expected the end of the line".
- **No cascade from a mutated `let`**: when an `arrange { }` mutates a `let` whose pattern does not read, `check` reported only
  "`acid` is not a `let` pattern" at the arrange line, and the real mistake was never said. Now the pattern's own error is said
  at it, and a mutation of it says nothing more. Found by the Qwen bench (run a881e297). Programs that check are unchanged: same
  canonical text, same CIDs.

### djrust pin: a103726, wallet credentials on beatscript.app (2026-12-08)
- The djrust and djrust-wallet pin moves from 86667b3 to a103726. Between them, djrust's README changed and
  djrust-wallet moved its credentials from bitwrap.io to beatscript.app as a clean break: EIP-712 domain
  `beatscript.app` version 2, context `https://beatscript.app/ns/credentials/v1`, cryptosuite
  `beatscript-eip712-jcs-2026`, schemas `beatscript-*.v1`. Credentials signed under bitwrap.io no longer verify.
  Nothing here signs or verifies a credential: djhost's set recordings use the wallet's key functions only (EIP-191
  `personal_sign`), which did not change. The engine is unchanged.

### Vocal flips: a beat made around a vocal you provide (2026-12-06)
- **`flip`** (MCP tool, `beatscript flip`, `beatscript_api::flip`): a vocal and a style in, a whole program out, with the beat in the
  vocal's key and at its tempo, arranged around its phrases, and a move at the end of each phrase (`macro delay`, `stutter`, `wash`,
  `tape_stop`, `spin_back`, `half_time`). There are eight styles: trap, screwed (chopped and screwed), house (a club edit), jersey,
  drill, phonk, footwork and dubstep (a half-time drop). A vocal is counted on a half- or double-time grid when that fits the style
  as recorded. `speed` is natural, keylock, varispeed (a turntable, snapped to whole semitones so the beat follows the new key: a
  club edit lifts two) or a ratio (0.8 for a screw, with the key shift and the cents left over said). The output is
  deterministic in the vocal's CID, the style and the seed. It writes only existing lines: the audio notation, part lines,
  `master:` filters, `macro` and `do`.
- **The user provides the vocal**, by content address. Nothing is fetched, separated or stored. A sampled flip is private
  (`use restricted`) and opens by resetting the booth: the pitch faders, the filter insert, the vocoder and the key lock. It
  reads the phrases from what `beatscript phrases` prints. **The CC0 route** sings typed lyrics on the formant voice in the same
  styles.
- **Key-follow in `check`**: where a deck plays an audio value with a `key`, a key in force that does not share its notes (anything
  but the same key or its relative, after a varispeed's shift) is a warning that names the notes that rub and the key to write.
  An A minor vocal over D minor is "adjacent" on the wheel and still rubs: B against Bb.
- **The guide** (docs/beatscript/flip.md, `/docs/flip`) covers choosing the vocal and the style, the Camelot wheel, key lock or
  varispeed, the arrangement and effects, hygiene, licensing and worked examples. It is the `flip` tool's `guide` answer and the
  MCP's first resource (`beatscript://guides/vocal-flips`, `resources/list` and `resources/read`). A Claude skill with the same
  guidance is docs/skills/beatscript-vocal-flips/SKILL.md.

### djrust pin: 72c878e, the wallet without invites (2026-12-06)
- The djrust and djrust-wallet pin moves from 22433d7 to 72c878e. The only change between them is djrust-wallet's
  `invites` module going away (invites were removed from every BeatScript surface the same day); nothing here called it.
  The engine is unchanged.

### beatscript.app: a press is answered while the server starts the render, a quieter phone bar, examples named with a capital (2026-12-05)
- **Play shows Stop and `loading` from the press.** The real server takes a moment to its first byte; the hero and the
  transport waited for it before showing anything, and a second press then aborted the stream with an error toast ("cannot
  reach the server (signal is aborted without reason)"). Now a press is a play under way (`App.isStarting`: still wanted, its
  sound not here yet) from the click: both buttons show Stop and the status says `loading` (`transportStatus`'s `starting`,
  with `stream · rendering…` or `starting…` as its detail). Stop while it waits stops at once and quietly: every stop bumps
  `App.playSeq`, and a play that started before it lets go after its store, its stream's start or its render without a sound
  or an error.
- **The newest press wins.** Another one (or a genre pick, or Generate & play) pressed while Play's stream is starting stops
  that one and plays the new track: `play()` no longer drops a press that comes while an earlier one unwinds, it waits for it
  and then plays, and `generateAndPlay` gives way (`superseded`, nothing put in the editor) when a stop or a newer play came
  while the module or the server was on its way. The hero stays busy until its track plays; meanwhile Another one and the
  genre picker (and the generate drawer's Generate & play and dice) take no second press and say so with `aria-disabled`,
  never `disabled`, which dropped a keyboard user's focus to the page.
- **The hero's genre picker generates on a pick that is made.** A closed `<select>` fires `change` on every arrow key in
  Chrome on Windows and Linux, so each key generated (and stopped) a track. A mouse or touch pick still generates at once; a
  run of keys generates once, 400 ms after the last key, or at once on Enter or when the focus leaves the picker. While its
  track is on its way the picker keeps the focus (aria-disabled, its keys and clicks do nothing).
- **The focus goes to what shows.** See the code with Blocks or the Timeline as the saved view left the focus on the hidden
  player; it now goes to that view's tab (the editor for Code, as before). The page's skip link says **Skip to the player** and
  goes to the hero's Play while the hero is on, and **Skip to the editor** otherwise; it focuses its target without following
  its `#fragment`, which the page read as a program link (a `Refused` banner, and the hero hidden).
- fit.js no longer toggles the top bar's `has-more` class, whose rule went with the always-shown menu button (`tight` stays).
- **A phone's bar shows no problems indicator when there is nothing to list.** At 412 px a playing track showed two green dots
  side by side: the status's and the problems indicator's (no count at 0 problems). The indicator is now gone with no problems
  and no notes; with notes only (the generator's, the check's) it is a faint ⓘ in place of the dot; with problems the dot and
  `1 problem` / `N problems` as before. It still opens the list, and from the landing's player it opens the code view with the
  list. A wide page is unchanged (its strip above the bar). `mobile.mjs` checks all three.
- **The examples picker names each example with a capital first letter**, as the landing and the Android picker do: `Trance
  138, radio edit` (it showed the index's `trance 138, radio edit` under a hero that said it capitalised), `The Assyrian, 122`.
  `examples-model.js exampleLabel`, unit-tested in `landing-unit.mjs`; `site/examples/index.json` keeps its titles, and the
  picker's empty choice stays the lower-case toolbar label `examples`.
- **`site/test/newcomer-slow-browser.mjs`** (listed in `site/test/smoke.md`) runs those presses as a new visitor at 1440 x 900
  against a mock that holds each render's first byte 1.5 s (`mock-server.mjs --render-delay <ms>` or `MOCK_RENDER_DELAY_MS`,
  0 by default, so nothing else changes): the hero's Play shows Stop and `loading` within 200 ms and before any sound; a second
  press stops it with no error toast and no sound after; Play plays; Play then Another one 300 ms later ends with the generated
  track playing and no error toast; three Down keys on the focused genre picker make one generation, in the genre picked last,
  with the focus still on the picker (where this Chrome's Down opens the list, as on macOS, the page sends Windows' and Linux'
  keydown and change events); the skip link and See the code with Blocks saved put the focus on what shows.

### beatscript.app: a browser test for the newcomer path (2026-12-05)
- **`site/test/newcomer-browser.mjs`** walks a new visitor's first minute on `/`, at 1440 x 900 and at 412 x 915 (touch), on the
  mock server: the hero names `Trance 138, radio edit` and `Trance · 138 BPM` with the editor hidden; the top bar has the
  examples picker, generate, share and the menu, and no compose, mcp or export button (on a phone generate and share are the
  menu's first group, as fit.js moves them); the hero's Play sounds within 3 s, shows Stop, and the transport says `playing`;
  Another one plays a generated track within 3 s and the hero's line becomes `Trance · seed N · B BPM`; See the code shows
  Code | Blocks | Timeline; a reload opens on the code; hide code brings the hero back. Sound is the page's AnalyserNode reading
  an RMS over 0.003 after the press's pointerdown (as landing-shots.mjs). It prints the press-to-sound times, the time from
  navigation start to the hero's Play on screen and to a press playing at once, and a one-line summary; `--shots DIR` also saves
  the path's screens (landing, playing, menu, generate, code view, share, sound settings, a generated track playing). Listed in
  `site/test/smoke.md`; CI runs no browser tests.
- **The generate drawer holds still while a track starts.** `Playing: Techno, seed 42` was cleared when the program changed
  and written again only once the sound had started, so everything under it (Advanced: the seed's -1/+1, Insert as reference)
  dropped by a line, under a pointer on its way there; generate-browser.mjs's Insert as reference click missed about one run in
  three. The line is now written in the same turn as the program.

### beatscript.app: the status says playing, the source behind a gear, drawers that lead with their action, Blocks without the header (2026-12-05)
- **Start here: a page for a person's first five minutes.** `/docs/start-here` (and its markdown, `/docs/start-here.md`,
  from `docs/beatscript/start-here.md`) says how to hear a track (Play), change one number (See the code, the curated track's
  `tempo 138` to 150, Ctrl+Enter or ⌘+Enter, the change on the next bar; a mistake shows under the code and the track plays
  on) and where to go next (Another one, Radio, generate, the examples' Tracks and Learn the language, the cheat sheet, the
  language reference). It is the docs index's first card, ahead of the cheat sheet, whose page now has one line under its
  title pointing to it (the cheat sheet's markdown, the compact grammar a model reads, is unchanged); in the index's JSON-LD,
  llms.txt and the sitemap; the menu's **start here** link now lands on it. A test holds the page to the curated track's own
  tempo line and the editor's own labels, and to plain words. The Android app's Start here says the same with its controls.
- **Radio tracks have names; the plumbing is under details.** A station track on `/radio` is titled by its genre and the
  name the generator gives its seed, `Techno · Solar Colimit` (it was `techno radio #7 · fugue`), and a segue by the track
  it leads into, `Techno · segue into Iron Tide`. The station answer (`POST /api/station`, the wasm's `beatscript_station`,
  the MCP `station` tool) gives each track that `name` (`beatscript_api::station::track_name`, the generator's own
  `generate_track_name`, the name `generate` answers for the same seed); a page whose module predates it says
  `Techno · track 7`. The render and from columns, each row's form, the station's seed, step and forms, and the box that
  adds a CID, a share link or an example to the queue are behind the playlist's **details**, closed when the page opens. A
  program that does not play, or a peek edit that does not apply, now names its error, never a note (the editor's rule,
  `errors.js` `severityKind`: only errors and warnings are problems). `genreLabel` moved to `station-model.js` (the landing
  re-exports it). `playlist-model.js` `trackTitle`, `segueTitle`, `trackForm` are unit-tested; the player package's
  `<beatscript-radio>` keeps its own titles.
- **The drawers lead with their action; the rest is under Details.** Each of share, open, export, mobile and MCP shows its plain
  action first and keeps everything else in a closed **Details** toggle (`Panels.more`, a `<details class="more">` that a
  re-render under an open panel keeps as it was left). **Share this track**: Copy link (focused, and the link is still copied
  when it opens), the QR code and the line on rights; under Details the self-sealing link and its length, the link for posts,
  the short link, the family tree and "also carry my comments". A program too long for a QR code gets **Make a short link**
  beside the message, and the QR messages say it in plain words, with no character counts (`js/qr-model.js`). **Open a link**:
  paste a link; that a bare CID works and how the link is checked are under Details. **Export**: Download MIDI and Download
  stems, a line on what each is and that the track is saved publicly (CC0); the Opus and dry stems and the CID note are under
  Details. **Mobile**: Connect your phone (it was Show a pairing code) shows the code with one line on where to scan it; how
  pairing works, the booth's link and every phone's key fingerprint are under Details (the device rows no longer show a
  fingerprint). **MCP** (still the menu's *for developers* item): Connect to Claude first, this tab's session id under Details.
- **The status says playing; the source is behind a gear.** The transport's status is one word for anyone: `playing`,
  `loading` (with a render's progress where the bar has room: `loading 42%`), `stopped`, and `paused`, `ended`, `error`,
  `offline`, `no sound` where they apply; a dot beside it is green while it sounds. What the sound is doing in detail (`stream ·
  8.3 s ahead`, `render · rendering 42% · bar 7/16`, `engine · live: edits land on the next bar`) is the status's title and the
  last line of the sound settings. The engine / stream / render buttons left the bar for those settings: a gear beside the
  status opens them over the bar, with **auto** first and chosen by default (the remembered `sourcePref`), a line on what the
  choice does, and what plays now; a click elsewhere or Esc closes them. The buttons are a choice of one (the chosen one again
  changes nothing; auto goes back). The render's pause, seek and loop stay in the bar while a render plays. On a phone the gear
  sits beside the caret (the caret's sheet holds the level), the settings span the screen with 44 px buttons, and the bar's gaps
  are 6 px with no spacer, so it stays one row at 412 with the heart and a problem count. The dropdown copy of the choice
  (`#t-source-sel`) and its collapse step (`fit-source`) are gone. `js/source-model.js` `transportStatus` and `sourceNote` (pure,
  unit-tested) decide the words.
- **The code view's header fits a phone.** At 412 px wide **hide code** ran off the right edge (the layout probe's P1 on
  `span#h-sec` at 360 and 412). On a phone it is its glyph (✕, `aria-label` "Hide code", the title unchanged); the header's empty
  state takes no gap and the view switch sits right; at 360 the gaps are 6 px, the switch's buttons a little narrower and the
  section's ▸ is not drawn. The idle header says `stopped`, not `not playing` (as the Android app's does).
- **Blocks: the `#!` header lines are not blocks, and a call's values are named.** The workspace draws the header as a hat on
  top of the first stack; the page takes the hat and its lines out of the display list (`blocks-mobile-model.js`
  `withoutHeader`, as the Android app's `BlocksList.withoutHeader`), so the canvas starts at the program and the phone's list
  has no header rows. The lines stay in the text and the CID, and the code view shows them. The start camera moves down by
  what the hat took, so there is no empty band; a press where the hat was pans (`onHiddenHeader`); a statement still drops
  above the first one. In the phone's list a call's values are chips with their parameter's name over the value
  (`degrade(hats, 0.4, 527)` shows `hats`, `drop 0.4`, `seed 527`; a pattern argument has no name), from the language's
  signatures in `js/blocks-params.js` (the same table and tokenizer as the Android app's `BlocksParams`; a strip the workspace
  split another way gets no names rather than wrong ones). On the canvas the name is the field editor's label and a line over
  its hint, and the pointer's title over the value. `rowsOf` takes `headers: true` for the old rows.

### beatscript.app: a short top bar, one generate drawer, notes that are not problems (2026-12-05)
- **Notes are not problems.** A diagnostic of severity info, note, hint or style (the generator's notices, such as
  `e(4,16): the ontology's kick rhythm of ...`) is listed in its own colour, with a quiet dotted line in the editor and no gutter
  mark; it never makes the dot red and is not counted. Only errors and warnings are problems. The transport's count on a phone is
  hidden at 0 and says `1 problem`, `3 problems` otherwise (a generated track showed a red `3`); the strip adds `· 3 notes`.
  `js/errors.js` `severityKind`, `countKinds` and `problemBadge` (pure, unit-tested) decide it, and the play's jump to the first
  error and a report settled while an import is fetched (`js/closure.js`) count the same way.
- **One generate drawer, Generate & play in front.** In view: Genre, Length, a dice and one big **Generate & play**, which writes
  a whole track into the editor and plays it, with a fresh random seed on every press unless the seed was typed or stepped since
  the last one (`seedToUse`); the dice rolls a new seed and plays it too. Then one line says what plays: `Playing: Techno, seed 42`.
  The rest is under **Advanced**, a closed `<details>` that stays as it was left: the seed with -1/+1 (and [ ], or Up/Down in the
  seed box), BPM and key (empty: the genre's, sent only when given, so a request without them is the one every earlier request
  made), the ending, the structure, the CID and Insert as reference. The seed is no longer remembered between visits (each visit
  starts on a random one); genre, length and ending still are, and the genre with nothing remembered is the landing's, trance.
  The drawer's genre follows the program playing, so a track the landing's genre picker or Another one makes is the drawer's
  genre too (`followGenre`: a genre picked in the drawer stays until the program's genre changes), and both generate through one
  helper, `generate.js` `generateAndPlay`. Fixed on the way: a generation still on its way no longer clears a seed typed after its
  press.
- **A short top bar; compose is generate.** The bar shows the examples picker, **generate**, **share** and **menu** (☰), which
  is always there now. The menu holds the rest in groups: open, export, marks; sign in (or the account), mobile, android beta
  (when the server offers it); docs: **start here** (`/docs/start-here`) and **cheat sheet** (`/docs/cheatsheet`, still
  `#lnk-docs`), grammar; radio; and **mcp** under *for developers*. On a narrow bar generate and share move into the menu's first
  group too, share first (`js/fit.js`: `TOOL_PRIORITY` is the bar's two tools only; `countToDrop` takes a menu button that is
  always there). The compose button and panel are gone: its genre, BPM, key, length and seed are the generate drawer's (BPM and
  key under Advanced), so the mode tabs are generate and radio (`js/modes-model.js`). The browser tests reach a tool in the
  menu as a person does: `cdp.mjs` `click` opens the menu first.
- **The store notice is one line.** The first program the server keeps for streaming says `Saved publicly (CC0) so the link
  works.` with a **learn more** link to `/authorship` (a new tab; the toast stays 9 s), in place of a paragraph about CIDs,
  `# from:` lines and private programs. It is said once per visitor, not once per page load (the `storeNoted` preference,
  `beatscript.storeNoted`); an example is still the server's own and says nothing. A toast takes a link now (`app.toast`'s
  fourth argument).

### beatscript.app: a player first for a new visitor (2026-12-05)
- **The landing.** A visitor on `/` with nothing to open (no `#link`, `?cid=`, `?example=` or share target, not record or stage
  mode) who has never chosen the code view sees a player in the stage in place of the editor: one big Play (the transport's play
  and stop, kept in step, busy while the sound is on its way), the track's name and genre line (`Trance 138, radio edit`,
  `Trance · 138 BPM`; a generated track's genre, `seed N` and BPM), where the song is while it plays, **Another one** (the seeded
  generator, a random seed, the picked genre, the standard length, playing from its first bar), a genre picker that does the same
  in the genre it is set to, **Radio: pick a genre, press play** (a link to /radio) and **See the code**. The header row is hidden
  while it shows. `js/landing.js` is the DOM; `js/landing-model.js` (when it shows, what it says, the generator's request) is pure.
- **See the code** shows the editor with Code | Blocks | Timeline and is remembered (the `codeSeen` preference,
  `beatscript.codeSeen`); **hide code** in the code view's header goes back to the player and forgets it. Links, shared programs,
  an assistant's `eval` or `load`, and opening a draft or a mark go straight to the code view without remembering it, as does a
  Learn example picked from the examples menu. `?view=code` (or `blocks`, `timeline`) opens on the code too.
- **The curated track is in the page.** `trance-138-radio-edit` is embedded (`js/landing-track.js`), so Play needs only the
  language module, not `/api/examples`; it replaces the first example whose name said dubstep, matrix or trance. A unit test holds
  it byte for byte to `site/examples/trance-138-radio-edit.beatscript`, which checks with no errors and no warnings.
- **The examples picker in two groups**: **Tracks** (the trance, matrix, dubstep, such-stuff-as-dreams and assyrian tracks) and
  **Learn the language** (first-beat to markers-demo); an example neither list names is a lesson (`js/examples-model.js`, pure).
- Tests: `site/test/landing-unit.mjs` (in the CI unit run) and `site/test/landing-shots.mjs` (desktop 1440 x 900 and phone
  412 x 915: the player, Play to the first sound, Another one, a genre pick, See the code and hide code, no overflow).
  `site/test/cdp.mjs` gives every other browser test a returning visitor (`codeSeen` set before any page script);
  `launch({ newcomer: true })` leaves it unset.

### The seeded generator's version 5: each genre's conventions, written out (2026-12-05)
- **`seeded@5` is the default** (`gen@5`, MCP `generate`, `POST /api/generate`, the compose and generate panels). It was written
  to read and sound like the programs assistants write with check and listen, after measuring where `seeded@4` differed from
  them. It writes each genre's own patterns out: the drums as plain step patterns with one fill bar in eight, a bass figure
  that leaves the kick its beat (a house offbeat, a dnb roller, a one drop's skank), chords from a bank of the genre's
  progressions that starts on the tonic (a 12-bar blues, ii-V-I in jazz and bossa, I-IV vamps in funk), held pads and
  comping stabs with `voice-lead=on`, a four-bar hook built as a motif, its sequence on the next chord and an answer that
  comes home, a song's sections (intro, groove or verse, build, drop or chorus, breakdown or bridge, outro) with filter
  sweeps and level ramps between them, and a master level and `master: drive` fitted to each genre with listen, so a song
  lands near -14 LUFS with its true peak under -1 dBTP.
- Its progressions are the genre's conventional ones and sit close to the ontology's (no `check` style note on any of 23 genres
  x 30 seeds): techno is written in a minor key by default (C minor, i VII: the table's C major turned the ontology's 1 7
  into a diminished vii°), drum and bass leaves out i iv VII III (and its chords sit an octave higher, out of the snare's
  low band), and jazz's dorian vamp is a turnaround (i7 viø7 iiø7 V7).
- `check`'s genre style note reads a seventh chord, or a chord from outside the key (minor's major V), by its root in any
  voicing (the note the others stack in thirds from: C E G A is A minor seventh), where it read the lowest note: a voice-led
  `<i7 VII7 VImaj7 VII7>` is 1 7 6 7 again, not 1 2 3 2.
- What it no longer writes: `markov` leads, `def` grooves, `evolve` blocks with semitone transposes, rotated progressions,
  euclid patterns for every drum, two-step pad stabs, and a bass on every kick.
- Measured on 552 programs (23 genres, seeds 1 to 6, every length) against 84 assistant-written programs: `check` warnings 3
  to 0 a program (the assistants': 0), bass notes on the kick 50% to 30% (26%), fill bars 62% to 30%, bars that change from
  the bar before 66% to 52% (39%), new material in the second half 20% to 38% (40%), a standard song 112 bars to 88 (72).
- listen over 138 standard songs (every genre, seeds 1 to 6): warnings a song 2.19 to 0.18 (the assistants': 2.13), no
  clipping and two true peaks over -1 dBTP in the 138 (seeded@4 clipped in most genres), the loudness median -14.3 LUFS,
  sections that differ in loudness as the assistants' do (5.6 LU from the quietest to the loudest; theirs 5.4, seeded@4's
  3.9). No genre warns more than it did under seeded@4; ambient stays quiet (about -17 LUFS).
- **Every version stays callable**: `gen@1` to `gen@4` print what they always printed, so a stored program, a seed's CID and a
  radio station built on them do not move.

### The seeded generator's `loop` length (2026-12-05)
- **`length=loop`**: a program made to repeat seamlessly. It is the standard song for the same genre and seed (the same material
  and section bodies) with its intro and outro left out, each section once in the blueprint's order so the last flows back into
  the first, every section setting its own filter and reverb so the pass after the wrap sounds as the first, main sections 16
  bars and the others 8, and the arrange ending in `loop` (`#! length: loop`). Deterministic per seed, like every length; the
  other lengths print what they always printed, so no CID moves.
- Offered by the generate and compose panels (Length: loop; the Ending select shows loop and is off), `POST /api/generate`, MCP
  `generate` (the `length` enum) and the page's in-browser tools. A `gen@N` call has no loop length: a loop's parts are the
  standard song's, so MCP generate names them with the standard song's call and `gen` is null.

### beatscript.app: no LLM compose (2026-12-05)
- **BeatScript never asks a language model for a program.** Programs come from the seeded generator (the compose and generate
  panels, `POST /api/generate`, the MCP `generate` tool) and from assistants over MCP (`eval`, `load`, `queue`, `share`,
  `push_private`).
- Removed: `POST /api/compose` and `POST /api/device/compose`, the Gemini client, prompt, repair loop and recorded-fixture model,
  the compose limits, daily spend cap, kill switch and JSONL log, `/api/admin/compose` and `/api/admin/stats`, and the signed
  capability grant that gated compose (`caps.rs`, `GET /api/auth/grant`, `/.well-known/btw-capabilities.json` and
  `beatscript-capabilities.json`, the `caps`/`grant` fields of the device hello and the OAuth token answer). `ureq` is no longer a
  dependency. `/api/info` has no `compose` or `model` field.
- The page's **compose** panel is the seeded generator (genre, BPM, key, length, seed: no sign-in, no prompt). Its model mode, model
  labels and the fork/compose-from-here wording are gone; stored tracks keep the `composed_by` they were stored with.
- `/privacy` names no third-party model: the site sends nothing written on it to a language model, and the old Compose request log
  (no longer written) is kept until deleted. The API reference documents `POST /api/generate` in place of Compose.
- **The embedded studio asks no model either.** `@stackdump/beatscript-studio`'s source drops its compose and repair tools and
  their panel, and the embed config (`embed-config.js`, its schema, `embed.rs`, `docs/beatscript/embed.md`) drops the `compose`
  feature and the `sample` and `dictation` capabilities, so a config naming them is now refused. The pinned npm studio package
  still carries them until it is republished. BeatScript supports MCP use only: the assistant is the client's own.

### beatscript.app/radio: the genre first, and the playing track written out (2026-12-05)
- **Genre picker at the top of the player.** `GENRE techno ▾` is the player's first row, with the genre's lock and **next genre**
  beside it: on a phone it comes before the playlist. A pick retunes at once (no Tune press), keeps the position and bridges the
  change. Next genre is picked from the station's CID and N (`station-model.js` `nextGenre` / `genreBar`, pure and unit-tested).
- The playlist's "scan" + "genre ▾" pair, which read as "scan genre", is gone: the button is **scan nearby** (a notch along an
  unlocked knob, never the genre) and the genre's lock moved beside the picker. The tuner's note says the genre changes on a pick.
- **show expanded** in the peek: the playing program written out, each reference under its `# from:` line, by the language
  service's eject (`expansion-model.js` `ejectAll`; the same edit as the editor's Eject). show short goes back; apply and keep work
  on either. `site/test/radio-genre.mjs` (390, 412 and 1280 px) and `site/test/radio-peek-expand.mjs` check them in Chrome;
  `site/test/player-shots.mjs` adds `player-peek-expanded-mobile.png`.

### beatscript.app: the view switch is one segmented control (2026-12-05)
- Code, Blocks and Timeline in the header are the same width (the widest label's), height, padding, font and corners: Timeline was
  wider than the other two. On a phone the buttons' padding and the phrase dots shrink so Follow stays on screen at 412 px; at 360 px
  and under the phrase dots give way. `site/test/timeline-browser.mjs` checks the three match and writes
  `site/test/shots/view-switch-{desktop,phone}.png`.

### beatscript.app: a read-only Timeline view (2026-12-05)
- **Timeline** joins Code and Blocks in the header's view switch: the program as sections, one lane per deck part, audio row and
  control line, and their blocks and chips, drawn from the checker's `timeline` report (the wasm's check, as `/api/check` gives it).
  A playhead follows the running program and the section under it is lit. It is **read-only** (docs/TIMELINE.md §8.8: the editor is
  the desktop's): no drag, resize, split, mute, solo or bake, and no draft / apply bar; the text and its CID never change. A private
  asset's block is a dashed placeholder, `name · private`, never a waveform; parts are pattern placeholders (their text).
- Phones lay it out for landscape; held upright they get a compact fallback with a **Rotate for timeline** hint, and an installed app
  or a fullscreen page asks for landscape (`screen.orientation.lock`, a refusal ignored). Desktop is unchanged. `?view=timeline` opens it.
- On a phone, the header's "section 1/4 ·" gives way while a section plays (its name stays), so the view switch and Follow fit.
- `js/timeline-model.js` (pure, unit-tested) and `js/timeline.js`; `site/test/timeline-browser.mjs` checks it in Chrome and writes
  `site/test/shots/timeline-*.png`. The look matches the iPad's and the Android app's Timeline.

### Timeline extensions: placed parts, audio placements, part mute, and a `timeline` report (2026-12-03)
Three additions to BeatScript 2 and one derived report, for the djrust booth's timeline mode (docs/TIMELINE.md in djrust-vevr-se). No
existing program changes: every CID, canonical text and render is as it was (the CID pins, the goldens and the corpus are unchanged).
- **X1, placed parts.** A part line takes `at bar N [for M bars]:` inside a section: `at bar 8 for 8 bars: deck B: bass acid_a inst=acid`.
  Whole bars of the section; lowered by cutting the section at the placement edges into stretches of one section (as a stack's stretches
  are), so an `<a b>` keeps its phase and `song_bars`, `sections` and `plays` do not move. Errors name the most that fits; two parts of one
  role that overlap warn (the later plays); a section that plays alone only.
- **X2, audio placements.** `row: clip NAME [crop=A..B] [gain=G] [fade=F] [route=vocoder[:N]]` plays a declared `sample` / `loop` on the loop
  row (the program names audio by content address only). New registry verbs `clips play asset=` and `clips stop asset=`; the line lowers to
  `loops library_load`, `clips crop`, `quantize`, `gain`, `fade`, the vocoder's modulator and `clips play`, and is put back by its `for`.
  A clip name is accepted where `vocoder modulator=clip:` takes an id. A `substitute` fork drops the swapped sample's `row: clip` lines.
- **X3, part mute.** `deck A: mute|unmute|solo ROLE` takes a part's role as well as a stem; it lowers to the new registry verb
  `deck mute_part deck= role= on= solo=`.
- **`check` gains `timeline`** (`lanes`, `blocks`, `chips`, each with its line/col/span), derived and not part of the CID.
- The registry snapshot is re-blessed (`clips play`/`stop`, `deck mute_part`); the browser and the offline render do not play the audio row
  or a part mute, and `check` says so.

### Blocks on a phone, and a way out of a zoom that is not an X
- **A phone gets its own Blocks view** (600 px and under): the program as a vertical, full-width list (one statement per row, nested rows
  indented, patterns as a strip of cells, no sideways panning), a bottom sheet to edit the opened piece (swipe down, tap outside or Done
  to close; the header has the `Program › part` breadcrumb), **+ add** for the palette as a sheet (`insert_template`), a row menu
  (add below, duplicate, copy, delete), Style in the header, the sounding row lit and followed, a landing blink on new rows, all four looks.
  The grammar, the snapping and the CID are the workspace's. `docs/blocks-mobile.md`. Wider pages keep the canvas.
- **No more X.** The trash's ✕ was also the way out of a zoom; the trash is a bin and no longer a way out. The way out is a back control
  top left (`← all blocks` or the parent's name), Escape, a click or tap on empty canvas, a pinch out, and the breadcrumb.
- **The breadcrumb remembers.** After going up, the deeper crumbs stay, dimmed, and a click goes back down; ‹ and › step back and forward
  through the views visited (`Alt+←`/`Alt+→`, `[`/`]`, a swipe on the phone's sheet header). View state only: never the text, undo or the CID.
  Crate: `focus_back`, `focus_forward`, `focus_up`, `set_trash`, `insert_template`, `palette_templates`; `Crumb.ahead`, `DisplayList.can_back/can_forward`.
- The top bar's mode tabs (generate, compose, radio) are one group with one active state; a tap leaves no tab looking active, a page restored
  by the back button shows none (`site/test/topbar-modes.mjs`).

### Blocks looks: toy bricks, retro arcade, modern, classic, and a piece that lands (2026-12-01)

- The Blocks view has four looks and a **Style** button (top right; bottom left on a phone) to choose one, remembered per
  browser (`beatscript.blocksTheme`). **Toy bricks is the default** until it is chosen otherwise (a taste call); Classic is the
  look Blocks shipped with, unchanged. Sounds are a switch in the same menu, off until switched on.
- The core of the three new looks is the landing of a falling-block matching game: a piece that is dropped, snapped, inserted,
  or placed or changed by an eval drops a little, squashes against the stage, settles and blinks; a piece the playhead reaches
  does the same, gentler. Each look tunes it (bricks hard, arcade fast and neon, modern soft and springy).
- Phone: touch gets press and long-press feedback instead of hover; the arcade's pixel letters are used only where they are
  big enough to read; no blur, a cap on sparks, frames only while something moves; the picker is under the thumb.
  `prefers-reduced-motion` keeps only a brief fade. The layout, snapping and CID are the crate's and do not change in any look.
- `js/blocks-theme.js` (the numbers and maths, unit-tested), `js/blocks-skin.js` (the painting), `docs/blocks-looks.md`.
  `?blocks-theme=a|b|c|classic` picks a look for one load.

### DJ macros play everywhere: the page and the phone fire the booth's call (2026-11-30)

- A `macro` line (`macro riser on A over 4 bars`, the filter sweep, stutter, pump, tape stop, every entry of the DJ
  catalogue) now plays on beatscript.app and in the Android app as it does in `render` and `listen` (project-datum 6816).
  One implementation: djrust `Engine::fire_effect` / `release_effect` (the `effects` live op, djrust 99fc26f). The render
  calls it through djhost `fx_view::fire`; the page's `mapCall` sends `live_op("effects", ..)` to the worklet (never
  deduped, so a looped macro fires every pass, and let go when the program stops); the phone has an `effects` noun.
- Why the page skipped them: `mapCall` named them "not played here" (the engine facade had no op for a macro line), and
  `Dj::tick` did not service engagements as the booth's `Rig::tick` does, so an effect engaged for N bars never ended in
  the browser (djrust bee061a). `check` no longer warns that the browser does not play a macro line. The pin is djrust
  22433d7 (its engine is Send again, which the Android app needs).
- Tests: crates/beatscript-cli/tests/macro_parity.rs (the render: each macro heard on its bars, nothing before the first)
  and site/test/parity/macros.mjs (headless Chrome, the real wasm: the page's engine within 0 dB / 0 LU of the render on
  every macro's bars, and the sung line heard on both), on repros/29-macros-sing.beatscript.

### Drafts and marks on your account: the web editor and the Android app share them (2026-11-29)

- The listening prototyper's library (project-datum 6813, roadmap 6814): **drafts** (the programs you built, one per
  title, newest first) and **marks** (the heart, Mark this: a program's CID with the bar and beat that sounded) are kept
  by the signed-in account, owner-scoped and private like the playlists: `GET|POST /api/marks`, `DELETE /api/marks/{id}`,
  the same for `/api/drafts`, and `POST /api/marks/sync` (push, then pull since a cursor; idempotent by
  `(cid, bar, beat, at)` for a mark and `(cid, at)` for a draft; removals remembered so an offline device learns of them).
  Only programs the storage gate admits are kept (a private or sealed program's are skipped and stay on the device);
  nothing carries program text. Contract: docs/MARKS.md; the page: /docs/marks.
- The MCP `marks` tool (signed in, read-only) lists them with their CIDs and an `open` link at the bar.
- The pairing report's listening marks are `listen_marks`, so `marks` keeps one meaning (the runtime's: what is firing).
  A report from Android 0.3.48, which sent them as an array under `marks`, is read the same way; `get` describes both.
- The ontology has ns:Draft, ns:Mark, ns:draftOf, ns:marksProgram, ns:atBar, ns:atBeat, ns:markedVia and
  concept:listening-library.
- beatscript.app: the menu's **marks** view (Drafts and Marks, the app's names), a heart beside the transport while
  something plays, and `/?cid=<cid>#bar=<bar>` opens the editor at a mark.

### The registry's `deck stinger` (2026-11-28)

- `control: do deck stinger deck=A hit=2` fires one of a deck's four curated stingers (the window's Hit 1 to 4): `hit` is
  required. The booth's activity tail writes it for a stinger pad (stackdump/djrust-vevr-se, the coverage ratchet's batch R11),
  and the vocoder as its `vocoder set` line; the monitor ops (PFL, the cue mix, the phones level) have no line by design.

### The DJ tier, Selecta: stems, loops, beat jumps and cue points (2026-11-28)

- `deck A: mute vocals`, `unmute bass`, `solo drums`: one of a deck's four stems (drums, bass, vocals the melody, other
  harmony and arp), a `deck role` call for each of its roles; `solo` mutes the other three. `deck A: loop 4 beats` and
  `loop off` (the registry's `deck loop op=beats` / `op=exit`), `deck A: jump -8 beats` and `jump 16 bars` (`deck jump`).
  `cue tune.drop at bar 32 beat 2` names a place in a sample; `jump tune.drop` checks the cue and is refused with what to
  write instead until a sample has a beat grid (taste call 5). `for` puts a stem and a loop back. Taste calls 1, 2 and 6 to 8
  of docs/dj-language.md (project-datum 6722), the coverage ratchet's batch R10.
- The productions say `[booth]` in grammar.ebnf; check answers `needs: ["booth"]` of a program that uses one, and its
  JSON-LD says `needs` too (a new `needs` term in /schema.jsonld). No other report, and no CID, changes: the words are free
  names still (`let solo = ...`, `section jump`). The ontology has concept:selecta, dj-stem, slip-loop, beat-jump and
  cue-point; BEATSCRIPT.md "The DJ tier: Selecta", the check tool's description.

### Asset-bearing `do` params: a file or loop by its content address, and the store refuses them (2026-11-28)

- The control registry has `deck file asset=` and `loops library_load asset=`: a file on a deck, or a loop on the row, by
  the SHA-256 of its bytes (`sha256:<hex>`, quoted), found through the machine's asset manifest. This is how a booth's
  activity tail names audio that is not a program; a tail never holds a path.
- Such a param is marked `"asset": true` beside its `type` in the noun's schema (`describe`, the MCP tools and the web
  snapshot carry it; `djlive::env::ParamSpec::asset`). `check` reads that flag from the registry: a `do` line that sets one
  (in a section, a `def` or `repeat` body, or its sugar) is a `restricted-private` asset, so the report says `uses_assets`
  and `restricted`, and without `use restricted` it is an error at the param. Before, check did not count it, and
  beatscript.app could have stored a program that names a private file.
- beatscript.app's storage gate (and `PUT /api/programs`) now refuses a program that uses assets or is private as
  `restricted` before it asks whether the program checks, so a `do ... asset=` line with no `use restricted` is refused as
  `restricted`, not as `bad_request`.
### The installed app: a manifest, a service worker and a share target (R15, 2026-11-28)

- beatscript.app installs as an app (`/manifest.webmanifest`: name BeatScript, standalone, icons drawn from the site's
  own glyph by `site/scripts/pwa-icons.mjs`). Nothing asks you to install it; installing is the browser's own menu.
- `/sw.js` precaches the app shell, so the installed app opens, edits and plays with no network. beatscript-serve writes
  the precache list into it as it serves it, from the same ETags that make `?v=` URLs immutable, so there is one list
  and a changed file is an update. The worker never keeps anything signed-in, private, paired, sealed, `/p/<cid>`,
  `/.well-known/` or the docs: those always come from the server.
- A new version waits until nothing plays, then offers Reload or Later. Shares into the app (Android) open a link, a CID
  or a program's text; a launch into a running app reuses its window; `/p` links stay the Android app's
  (`handle_links: not-preferred`). Storage is kept (`storage.persist()`) once installed or signed in. Offline, a notice
  says what still works.
- Not yet the front door: `docs/real-device-gate.md` is the check (iPad mini Safari, a mid-range Android Chrome, a
  desktop) that must pass first. The CSP is unchanged.

### Build your own: `/docs/sdk`, the supported surfaces and how each is pinned (2026-11-28)

- A new page, [Build your own](https://beatscript.app/docs/sdk) (docs/beatscript/sdk.md): the language and its CIDs, the
  embed config, the npm player and studio (exact version and SRI), the MCP server and HTTP API, the ontology release and
  the engine crates as a git dependency pinned by rev; MIT code, CC0 programs and output by default; the engine crates and
  the UniFFI crate for native builders; check, fmt, expand and highlight outside the studio. The docs index, llms.txt, the
  sitemap and the embed tool's description link it; the ontology has `ns:SoftwareDevelopmentKit` and
  `concept:product-beatscript-sdk`.

### History as a source: `history roll` and `history slip` (2026-11-28)

- The control registry's `history` noun has `roll` (`on`, `beats`: a history loop held while pressed, on the beat, down to
  1/16 beat) and `slip` (`on`: a jog release or the end of a loop or roll rejoins live instead of playing on from where it
  was), on any strip's history (djrust 04729b9). docs/CONTROL.md lists them.

### The stage view: `?view=stage`, a program on a projector or a second screen (2026-11-28)

- `https://beatscript.app/?view=stage&cid=<CID>` (or `&example=`, or a share link's `#...`) shows the program full screen,
  read-only, in large high-contrast type (whole pixels from the window's width), with the firing markers and the follow-scroll
  on, playing at once. A full-screen toggle (a header button and F; Esc leaves full screen and never stops the music; where
  the element cannot go full screen, as on an iPhone, the stage fills the window and says Share, then Add to Home Screen), the
  play button and the "enable sound" banner. Nothing edits: no toolbar, problems, completion, scrubbing or panels (G is off).
- A `set { }` shows its tracklist line in the header: `2/5  now <track>  ·  next <track>`, `mix 2→3  <track> → <track>`
  during a mix, `last` on the last track (`site/web/js/stage-model.js`, from the set's text and the sections check names).
- The system's light theme (a white ground, dark ink, lamps lit out of white) and `prefers-contrast: more` are honoured.
- It is record mode's page with a person in front of it (one mode, two entry points). `?record=1`, the demo-video renderer's
  page, is unchanged: `site/test/stage-browser.mjs --base-ref <ref>` renders its frames from both trees and they are the same bytes.
- The type scale, lamp colours and tracklist line are the visual language the booth's projector window shares
  (`/docs/api#stage-view`); llms.txt names the view, and the ontology has `concept:stage-view`.
### The booth as a paired device: kind `booth` on btw-pair/2, a set pushed whole, the program resolver (2026-11-28)

- A device claims as `kind: booth` (btw-pair/2 only; the signed claim text gains a `kind: booth` line, phone claims and
  their vectors are unchanged; `site/testdata/pair/vectors-v2-booth.json`). Device views, `hello` and the pair state carry
  the kind; booths count toward the 8 devices a user may pair.
- Push and MCP `eval` / `load` / `push_private` take a set: `type: set` to a booth sends the set's text and CID with its
  members (the CIDs its play lines name, in order), checked against the site's store first. A set to a phone is 422
  `not_a_booth`; a program with no set block is 422 `not_a_set`. A private set is sealed, and the server keeps nothing.
- The resolver is the existing `GET /api/programs/<cid>` (CC, public programs only, as the storage gate admits them): it
  now sends `Link: </p/<cid>.jsonld>; rel="describedby"`, and `hello` and `/.well-known/btw-site` name it as `programs`.
- The contract is site/PAIRING.md, "The booth: a paired device of kind booth".

### The booth's jog gesture as a record: `deck scratch`, `seek from_seconds`, `nudge duration` (2026-11-27)

- The control registry's `deck` noun has `scratch` (`seconds`: the platter's net turn, `beats`, `strokes`, `duration`,
  `position`): the record of a jog gesture as djrust's activity tail finalizes it, one line per gesture instead of a
  comment per tick (`do deck scratch deck=A position=32.5 beats=1 seconds=0.5 strokes=3 duration=0.91`). It is a record of
  the gesture, not sample-exact audio: a replay turns the platter by its net travel.
- `seek` takes `from_seconds` (where the playhead was) and `nudge` a `duration`, both for the record. docs/CONTROL.md's
  `deck` rows list them.

### Android App Links: the server embeds the statement, all four Play fingerprints, on every host (2026-11-26)

- `/.well-known/assetlinks.json` is served from the binary (`crates/beatscript-serve/src/public/assetlinks.json`, the one
  list of fingerprints in the repo): 200, `application/json`, no redirect, whatever Host. It was a host file with one
  fingerprint, and Play Console reported "Domain ownership not verified" on all three domains. `-assetlinks-file` stays
  as an explicit override; production leaves it unset.
- nginx: `btw.bitwrap.io` no longer 301s `/.well-known/assetlinks.json` and `beats.bitwrap.io` no longer 404s it
  (`site/deploy/nginx/assetlinks.snippet.conf`; `site/deploy/deploy.sh nginx-assetlinks`, `verify-assetlinks`).

### `listen` hears the mix: polish it by ear, with `compare` (2026-11-24)

- `listen` (the MCP tool and `beatscript listen`) measures the mix: each measured part and the master have `bands` (dB in
  sub, low, low_mid, mid, high_mid, high), `centroid_hz`, `width`, `correlation` and `crest_db`; the master also
  `true_peak_db` (4x oversampled), `plr_db`, `short_term_max_lufs` and `lra` (EBU Tech 3342); each section its `bands` and
  `true_peak_db`. The summary's version is `listen/2`.
- `clashes`: parts that carry the same band in the same bars at levels that mask each other, bar by bar (a duck that takes
  a bass out of the kick's way clears one even at the same levels). Two drums sharing a band are a kit, not a clash.
- `targets` (default streaming: -14 LUFS, -1 dBTP; also apple, broadcast, club, or `LUFS/dBTP`): the master's deltas and
  `met`.
- `warnings` come in the order to fix them (not heard, clipping, clashes, balance, loudness, width) and each names the
  BeatScript line that fixes it (`master: level 0.84`, `duck B under A.kick 6db`, `mix { B eq low -6 }`, `vel=`); each has a
  stable id in `warning_ids`.
- `compare` (the previous version, by CID or text; `--compare FILE` on the command line): deltas of the master, each part and
  each section, the targets before and after, and the warnings fixed, introduced and kept, with a one-line summary.
- A new page, [Polish a mix](https://beatscript.app/docs/polish): the loop, the targets, the order of fixes and the lines that
  make them, and what the language cannot do yet (no pan or width on a strip, no limiter, EQ per deck only), which is in
  docs/ROADMAP.md. llms.txt, the MCP instructions and the listen tool's description link it.

### The radio in any page: `<beatscript-radio>`, and the artifact tool's `station` (2026-11-23)

- `@stackdump/beatscript-player` 0.4.0 has `<beatscript-radio>` beside `<beatscript-track>`: a station and its player, its
  tracks and segues computed in the page by the engine's station answer (no server, nothing fetched, nothing stored). It
  plays on the `/radio` page's models (the play order, now `station-model.js` `playOrder`, the handoff and its CC0 bridges,
  the playlist's formatting, the presence pause) with a transport, now playing, section and bar, a level meter, the playlist
  of the station's next tracks and a peek drawer. Attributes: `station` (text or CID), `cid`, the seven knobs, `locks`, `n`,
  `segues`, `autoplay` (off by default), `compact`, `theme`, `site`.
- No gap at a track change: the next item is primed on an engine of its own (nets installed, decks held) and let go half a
  beat before the outgoing item's last bar line, or at once on Next, the outgoing engine fading out under it. The bridge
  covers a next item that is not ready. `site/test/player-radio.mjs` measures the element's output in headless Chrome.
- The MCP `artifact` tool takes `station` (a station's text, a stored station's CID or the name of an example that is one) and `n`,
  and answers a radio page: `<beatscript-radio>` from jsDelivr, pinned to 0.4.0 with an integrity hash on every module.
- The player instantiates the engine asynchronously: the wasm is over 8 MB, and Chrome refuses a synchronous
  instantiation of a module that size on the page's thread (`<beatscript-track>` built from today's engine did not load).
- `handoff-model.js` lets go of a next item that was prepared and then passed over (the order changed), instead of keeping
  its compiled run.
### `up` and `down` keep the key on markov and arp lines (2026-11-24)

- In an `arrange { }`, `up n` / `down n` on a let of `markov(...)` or `arp(...)` now move the notes it picks by `n` degrees
  of the key's scale, written on the call as `shift=n` (`markov(0.3, 1303)` up 2 is `markov(0.3, 1303, shift=2)`; in
  A minor `arp(am, up, 8)` up 1 plays b d f). Before, they did nothing and `check` warned. A `shift=` that comes back to 0
  is taken off, and the operators reach a generator `oct` already wrapped in `octave(...)`. Other lines move as before.
- `markov` and `arp` take `shift=n` (-21 to 21) written by hand too. A note off the scale (an arp chord's raised seventh)
  snaps down to a scale tone first, as the arrange pitch operators do with notes. Taste call: the alternative was a
  semitone transpose that keeps the key's name; scale degrees keep every note in the key instead.
- The implicit seed of a part with no chance leaves `shift=` out, so an unseeded `markov(...)` plays the same tune, moved.
- `oct` on a generator already played some octaves on adds to them (`octave(markov(...), 2)`) instead of doing nothing.

### Arrange mutations and evolve work where they are written (2026-11-23)

- A mutation that takes a pattern down to one step (`decay` or `thin` of a one-`[...]` let, `half` of `x ~`) no longer
  breaks the section that reads it: its generation is written `[~]`, a pattern, not a one-value let (which is put in place
  of its name before the lowering's lets exist, so the name stayed a word: "`acid@1` is not a step"). This was the error
  behind lets that read other lets, sections with a `sing` line, and `half` / `decay`.
- A let written as one `[...]` is its steps: every operator works inside the brackets. A `<...>` cycle of bars is worked a
  bar at a time (`rot 3`, `accent 0.3`, `ratchet` reach the bars instead of doing nothing or doubling the whole cycle).
- `ratchet` on a sixteenth strikes inside the step (`x:2`) instead of `x*2`, which snapped and lost hits; a coarser step
  still doubles on the grid (`x*2`).
- Roman numerals move by scale degrees (`<i i iv v>` up 2 is `<III III VI VII>` in A minor), and a let of `markov(...)` /
  `arp(...)` is pitched (`oct n` plays it `n` octaves on; the other pitch operators say they leave it): neither is called a
  drum pattern any more.
- `evolve` takes `fill p seed=s`, `slow n` and `fast n`; a mutation operator it does not take is an error that says it is an
  `arrange { }` operator.

### The radio page is a player (2026-11-23)

- `/radio` plays as a player: a transport (previous, play/pause, next, stop), an LED readout (title, elapsed/total, section
  and bar, tempo and key), a level meter and the decks' roles lit as they fire, in a beveled dark chrome. The tuner and the
  station's program fold away under it.
- A playlist: the tab's "up next" queue, then the station's upcoming tracks, numbered, with title, genre, BPM, duration and
  each row's render status (none, queued, rendering, ready with the Opus link, failed) and where it plays from (render or
  live). Rows are added by CID, share link or example name, removed, reordered (drag, the arrow keys with Alt, or the
  buttons) and played by double-click or Enter. The header names the station's family and has more like this, scan and locks.
- "Play from": auto (the default: a row's render when it is ready, else live), render, live. Render statuses are asked for
  sparingly; a render is started only for the next row and only while someone is listening.
- Never dead air: the next item is fetched and compiled while one plays; when it is late or fails a bridge loop (CC0, the
  outgoing tempo and key) is hot-reloaded on the bar grid until it is ready. The order is documented in
  docs/beatscript/radio.md.
- Peek: the playing program in a drawer; an edit applies on the next bar, "back to station" puts it back.
- The queue: `POST /api/session/<id>/queue` (the page's add, remove, move, clear), `queue/next` takes `item` (and the reason
  `pick`), and the MCP `queue` tool has `move` (`item`, `to`) and `skip` to an `item`. The editor's "Up next" strip links to
  the player.

### The ontology knows every genre the generator knows (ontology 0.4.0, 2026-11-23)

- The BeatScript ontology has the generator's own genres, acid, deephouse, electro and italo, generated from djrust's genre
  tables (tempo, scale, root, groove, family, drum rhythms and variants, chord progressions, the voices and kits the generator
  picks per role), each `ns:followsRulesOf` the beats genre whose musicality rules it follows, with a usual tempo range.
  `#! genre: acid` resolves, and `check` gives acid real style advice instead of "the BeatScript ontology has no genre".
- The genres are structural: `ontology/build.sh` reads the generator's genre table, and the drift test
  (`ontology_matches_beatscript_serve`) fails when the generator and the ontology disagree on the set of genres or a genre's
  tempo, root, scale, family, groove, drum rhythms or progressions. It also holds the instrument roles to `djlive::parse::ROLES`
  and the part parameters (new `ns:PartParameter` terms) to `djlive::parse::PARAMS`.
- Each voice family says its generic sound (`ns:familyWave`: soft, sine, saw, bell or square), from the engine's tonal voice.
- The MCP fixtures are re-recorded as `mcp-0.4.0.json` (with `get_genre acid`); the header snapshot has 277 terms.

### The acid voice by its own name, and its knobs

- `inst=acid-bass` is the 303-style acid voice (`acid` is the same voice and stays; `acid-square` its square). `instruments`
  lists it, and `check` says nothing about it.
- Its knobs are tonal part params: `cutoff=` (Hz, 20 to 12000), `res=`, `env=`, `accent=` and `drive=` (0 to 100 each),
  carried on each note's binding only when set, so no existing net or CID moves. `drive=` is new to the voice (the
  filter's saturation; 0, the default, is the voice as it was). They are not reserved words. On a drum part they are
  errors; on another voice, a warning. docs/beatscript/ext-acid.md.
- The seeded generator's `gen@4` (now the default) is `gen@3` with the acid genre's bass on `inst=acid-bass`; `gen@1` to
  `gen@3` print what they always printed.

## v0.1.0 (2026-11-22): the first public release, and BeatScript 2

The first release of stackdump/beatscript as the single upstream of BeatScript and beatscript.app.

### The language is BeatScript, and BeatScript 2 is a new language version

The language was called btw. It is now BeatScript everywhere: the crates and binaries (`beatscript-api`,
`beatscript-cli` with the `beatscript` binary, `beatscriptls`, `beatscript-round`, `beatscript-seal`,
`beatscript-serve`), the docs (`docs/BEATSCRIPT.md`), the file extension (`.beatscript`; `.btw` is still read),
the MIME type (`text/beatscript`), the editors (VS Code language id `beatscript`, grammar `source.beatscript`), the
language server's methods (`beatscript/expand`, ...; the old `btw/*` methods still answer) and the beatscript.app
service.

- A program says its version on its first line: `#! beatscript 2`. Its canonical text keeps that line, and its CID is
  of `{"format":2,"text":<canonical text>,"type":"beatscript"}`, so the same music has a new CID in BeatScript 2.
- A text with `#! btw 1`, or with no version line, is BeatScript 1 (the old spelling). It is read, canonicalized and
  CID'd exactly as before: every old program, share link and CID keeps working.
- `fmt` (the editor's, the MCP tool's, `beatscript fmt`) upgrades a text to BeatScript 2. Nothing upgrades a program
  silently: the server's autoformat keeps the version it is given.
- `check` reports a program's `version` and `renamed_cid` (its CID in the other version). A program and its upgrade
  play exactly the same: the same nets, the same mutation dice, the same control net.
- The store keeps both CIDs: the BeatScript 2 twin of a stored program says it `isBasedOn` the old one with derivation
  `renamed`, and `/p/<old-cid>` redirects to `/p/<new-cid>`.
- The JSON-LD context is `beatscript-context-v1.jsonld`; the old context stays served, unchanged, at
  `/context/v1.jsonld`.
- The seeded generator's `gen@3` writes BeatScript 2; `gen@1` and `gen@2` print what they always printed.

### What else this release holds (2026-11-22)

- **Independence.** beatscript.app builds and deploys from this repo alone (`deploy/deploy.sh`, live checks, CI).
  Code is MIT; BeatScript programs and all content (lexicon, phrasebooks, themes, ontology, fixtures, docs) are
  CC0-1.0.
- **gen@N references.** A program can name a part of a seeded generator's program (`gen@3 techno seed=42
  section=drop part=bass`) and the reference resolves the same way forever; `check` reports a program's references.
- **The control deck.** `control:` holds the engine calls that take no target.
- **Forms, roles and cross.** Classical forms with roles, and `cross`, which composes a transition between two
  programs as a program of its own.
- **Radio, phase 1.** Endless, deterministic stations: position N of a station is always the same track, retuning
  keeps the position, and each segue is a `cross` with its own CID. `/radio`, the MCP `station` tool and
  `POST /api/station`.
- **The player and the artifact.** `@stackdump/beatscript-player` 0.1.0 and 0.2.0 (render-then-play mode), and the
  MCP `artifact` tool, which makes a program a page to publish with the pinned player or inline audio.
- **Embeds.** One configurable embed system: `<beatscript-player>` and `<beatscript-track>`, the embed config
  (`embed-config.schema.json`), `@stackdump/beatscript-studio`, README cards (`/card/<CID>.svg`), and clients for
  Jupyter and VS Code.
- **The seeded generator** on its own toolbar button in the editor, with no model and no sign-in.
- **Share links keep comments.** A link packs the formatted program (header, comments and blank lines), and its CID
  is still the canonical text's; links are made on beatscript.app.
- **OAuth.** MCP clients connect to beatscript.app with OAuth and capability grants.
