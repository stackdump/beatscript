# The MCP tools

This is the reference for the tools of the BeatScript MCP server at `https://beatscript.app/mcp`: every field, format and
limit, a section a tool. The description a client shows for a tool is short and points here. How to connect and sign in is
in the [API reference](https://beatscript.app/docs/api). How data is handled is in the [privacy policy](https://beatscript.app/privacy).

## What a tool reads and writes

Each tool carries the MCP hints, and a test holds them to what the tool does (`hints_say_what_the_tools_do`).

| Tools | What they do | Hints |
|---|---|---|
| check, fmt, expand, open, listen, flip, station, genre_template, list_examples, instruments, macros, lineage | read, and store nothing | read-only |
| get, queue_list, devices, marks | read the signed-in account's tabs, queue, devices and marks | read-only |
| generate | for an account with a confirmed email address: stores the program, public, under CC0-1.0; for anyone else: the program and a link that carries it, nothing stored | writes, open world |
| render, record | given a text: store it, public, under CC0-1.0 (an account with a confirmed email address only); given a stored cid or an example: store nothing | writes, open world |
| share | for an account with a confirmed email address: stores the program, public, under a Creative Commons licence; not signed in: a link that carries the program | writes, open world |
| artifact, embed | store nothing, unless `store` is true: then as share does | writes, open world |
| eval, load, queue, stop | replace, change or stop what a browser tab or a paired device is playing | writes, destructive |
| push_private | plays a program on a paired device in place of what it plays, stored nowhere | writes, destructive |
| feedback | sends a message to the site's owner | writes, open world |

`destructive` (`destructiveHint`) marks a tool that changes what is already there: the text in an editor, what is playing, the queue. The other
writes only add. `open world` (`openWorldHint`) marks a tool whose effect is seen outside the account: a public page, or a message to a person.
## Who may store a program

Storing a program puts it at a public address. That needs a signed-in account whose email address is confirmed: sign in at
<https://beatscript.app>, open <https://beatscript.app/confirm-email>, give an address, and press Confirm on the page the emailed link opens
(it works for 30 minutes, once). The same account over OAuth or with a `btw_` token can store from then on. What a caller gets otherwise:

| caller | render, record with a text; artifact, embed with store | share | generate |
|---|---|---|---|
| not signed in | `auth_required` (HTTP 401, which starts the client's OAuth sign-in) | the self-contained link; `stored: false` | the program, its CID and `link`; `url` and `render_url` null |
| signed in, no confirmed address | `confirm_email` with `confirm_url` | `confirm_email`, with the self-contained link in `details` | the same, with `confirm_url` |
| confirmed | stored | stored | stored |

Several keys can be linked to one account there; a token or connection made with any of them acts as that account until the key is removed.

When the server cannot confirm addresses at all, storing answers `publishing_unavailable` for everyone. Programs stored before this rule stay.

generate, render, record and share also record the lyric words of a program that the call stored, for the pronunciation lexicon. A call that
stores nothing records nothing. The rest record nothing. What is kept: [the lexicon harvest](https://github.com/stackdump/beatscript/blob/main/docs/beatscript/lexicon-harvest.md).

Spoken samples (`sample NAME from say "..."`) are local only: beatscript.app and its tools make no sound for them, the rest of the
program plays, and check says so in a warning (share, render and listen in `spoken_note`). The formant voice (`deck B: sing "hands up" on melody`) plays everywhere.

## artifact

One BeatScript program as a self-contained HTML page, to publish as a claude.ai Artifact or on any page host. The html is complete as returned; an edited copy may not play, because its scripts are pinned by hash.

The page embeds the program's text and its CID, starts sound only when the person presses Play, shows the CID and the program's rights (licence, credits, forked from), and links back to the program on https://beatscript.app: `https://beatscript.app/p/<CID>` when the site has it stored, else the self-sealing share link (the program is in the link), never a `/p/<CID>` that would not answer.

Nothing is fetched from https://beatscript.app. With store true an account with a confirmed email address stores a text first, publicly and under its `#! license:` (default CC0-1.0, a Creative Commons licence only), as share does, so the page gets the `/p/<CID>` link and inline audio.

Two ways to sound, chosen by audio: "inline" (the default for a stored program that renders) carries the site's Ogg Opus render of the program in the page as a data: URI in a plain `<audio controls>`, so the page loads nothing at all (no script, no engine); it is the offline render (notes and sounds, not control lines), at most 6 MB as base64, and a longer render, a text that is not stored, or a render that does not finish falls back to engine with `audio_note` saying why. "engine" (the default for a text) plays it live with the `<beatscript-track>` player (`@stackdump/beatscript-player@0.3.0`, the same engine as the editor, loaded from cdn.jsdelivr.net at that exact version with a Subresource Integrity hash for every module it loads); the host must allow scripts from cdn.jsdelivr.net and WebAssembly ('wasm-unsafe-eval'), as a claude.ai Artifact does.

Ogg Opus does not play in older Safari; there is no AAC render.

Give exactly one of text (the program; it must pass check; not stored unless store), cid (a program stored here or an example's CID: the page carries the stored rights), example (a name from `list_examples`) or station. title names the page (default the program's `#! name:`, else its stored name). station makes a radio page instead: a station (docs/beatscript/radio.md; its program text, the CID of a station stored here, or the name of an example that is a station) played endlessly by `<beatscript-radio>` (`@stackdump/beatscript-player@0.4.0`, pinned the same way), from position n (default 0): transport, now playing, section and bar, a level meter, the playlist of the station's next tracks, a CC0 bridge loop when the next track is not ready (never dead air), and a peek drawer with the playing program's text.

The station's tracks are computed in the page by the engine (no server, nothing fetched), so the page is the station's text and its CID; sound starts only from Play. Its summary is `{title, station: {cid, name, genre, tempo, key, step, forms}, n, player, html_bytes, publish}`; audio, store and the other sources do not go with it.

Answers two text blocks: the first a JSON summary `{title, cid, canonical_bytes, stored, rights, link, short_url, audio, player, render, audio_note, store_hint, html_bytes, publish}`, the second the page (a whole HTML document). A program that uses samples or loops, names other material from outside itself, or says `use restricted`, is refused.

No sign-in, and it stores nothing, unless store; billed as a check (a render not cached yet is limited as render's are, a store as share's). Text at most 16384 bytes.

## check

Check a BeatScript program without playing it: parse, type-check and compile the text. eval, share and render check too, and refuse a program with an error whole; every error has its line and column. Warnings do not block.

Polyrhythm: `against(3, 4)` stacks rings over one slot and plays each where it falls, between the sixteenths too; `arp(am7, up, on=e(3,8))` plays a note a hit of a rhythm ring, so its notes and its rhythm come round at their own lengths.

A `control:` line is the control deck (docs/BEATSCRIPT.md "The control deck"): engine calls only (move, swap pairs, load pair, queue, crossfader, a timed tempo, duck, mix, do), beside deck A:, deck B: and master:, sequenced by sections like a deck; it checks and plays as the same line with no head.

An `arrange { }` switches it pass by pass with a line of its own: `~ control off` (a section's control-deck lines do not fire from here on), `~ control on`, `@ control off` (the next section only), `~ control freeze off` (the lines of one call), `~3 control off` (every 3rd pass); `plays[].control_off` in the answer's arrange names the calls each play holds back.

Answers `{ok, errors, warnings, diagnostics[{severity, line, col, end_col, message, expected, found, help, render, section?}], cid, canonical, version, renamed_cid, expanded_cid, tempo, key, sections, song_bars, seconds, evolve, uses_assets, restricted, docs}`, and refs and resolution for a program with references, and arrange `{passes, unbounded, plays[{section, name, pass, coda, start_bar, bars, reads, control_off}], patterns, fires}` for an `arrange { }` with mutations. docs is the text's doc comments, `[{kind, name, doc}]`: the `#` lines directly above a section, let, def or arrange (a comment, so the CID does not change); `sections[].doc` is a section's, when it has one. line and col are 1-based; help says what would fix it ("did you mean ..."); render is the same error in caret form. ok:false is an answer, not a tool error. cid and canonical are of the canonical text (comments and spacing do not change the CID). version is the language version: 2 for a text whose header has `#! beatscript 2`, 1 for a text with `#! btw 1` or no version line (BeatScript 1, the old spelling, which checks as before and keeps its old CID); `renamed_cid` is the CID of the same program in the other version (fmt upgrades a BeatScript 1 text to it). `restricted` is true for a program that says `use restricted`, names material from outside itself (a sample, a file, an address, a library item) or draws on a restricted program: the diagnostics say where, and nothing here stores, shares or renders it. outside is true when that is only because of what its lines name or draw on (it does not say `use restricted` and has no sample of its own): eval still sends it to the person's own tab or device.

A program that uses the DJ tier (Selecta, docs/BEATSCRIPT.md "The DJ tier: Selecta": `deck A: mute vocals`, `unmute bass`, `solo drums`, `loop 4 beats`, `loop off`, `jump -8 beats`, `cue tune.drop at bar 32`) gains needs: `["booth"]`: the booth plays it, and a host that is no booth says what it would not play.

A station program (radio: a `station { }` block, see the station tool) checks the tracks of its first pass of forms and its first segue, and the answer gains station `{text, cid, genre, generator, seed, step, forms, tempo, key, length, start_cid, version, tracks, segue}`. An album (`album "TITLE" by "ARTIST" { note "..."  play <cid> "a note" }`, https://beatscript.app/docs/album.md) is a set with a head, its title, artist and notes in its CID; the answer gains album `{title, artist, note, tracks[{n, cid, title, note, here, start, bars, made, license, sources, claims, public}], licenses, mixed_licenses, missing, public, private, claims}`: each track's provenance, each fact marked derived, record, claim or unknown; a track not here plays on without; an album with a track that is not a public Creative Commons program is private, and share refuses it.

With `same_as` (another program's CID or text) the answer gains `same_as` `{same, text_same, basis, why, diffs[{section, deck, start_bar, a_cid, b_cid}], only_in_a, only_in_b, renamed, song, diff}`: whether the two are the same song by their compiled nets and song-level settings, not their text.

When they are not, diff says what changed in music: diff.summary is one line per change (`tempo 124 -> 126`, `moved outro: bar 13 -> bar 5`, `drop2 bass = drop bass transposed +1`, `drop bass: 1 note changed (1:7 c3 -> d3)`), with song, arrangement (inserted, removed, moved, repeated, renamed, changed) and parts (a transform: transpose, octave, rotate, reverse, thin, fill, fast, slow; else the notes added, removed or changed at bar:step) as JSON. Use it to prove a refactor changed nothing, or to find what an edit did.

There is no compose tool: a program is written as text, its first line `#! beatscript 2`. The grammar is https://beatscript.app/docs/cheatsheet.md, `list_examples` has whole programs, and instruments has every voice a program may name.

For a sung line, a public-domain phrasebook line (`list_examples` with phrasebook true) comes with its meter, stress and phoneme escapes, so that sing `@id` on melody checks with no unknown-word warning (https://beatscript.app/docs/found-phrases.md). A voice name with a leading digit is written as it is after `=`: `inst=808-bass`. Read-only, no sign-in. Limits: the text is at most 16384 bytes; about 60 calls a minute.

References: a program can call the seeded generator (`gen@9 techno seed=42 section=drop part=bass` is the program generate prints, fitted to the program's key and tempo unless it says `bpm=` or `key=`) or borrow from seed(...), template(...) or a stored program by CID. Its cid is of the text as written (the recipe), and the answer says what the recipe makes: refs lists each reference of the program (a `gen@N` call, a seed(...), a template(...), a `<cid>.section` borrowed from a stored program): its kind, half (engine or structure), call, place (part, let, section or arrange), name, line and col, resolved (the CID it is pinned to), generator, fitted (what a gen call took from the program: key, bpm) and track; `expanded_cid` is the CID of the program with every reference written out as plain BeatScript: cid addresses the recipe, `expanded_cid` the result; the same recipe always gives the same `expanded_cid`, and a program with no references has `expanded_cid` equal to cid; resolution is the manifest: each reference once, with the CID it is pinned to and the generator and version that made it (`seeded@9`), and for a gen call the key and bpm it was generated in; a template's entry in resolution has parts: each role its reference binds, at any depth (a role of a form bound to a role is a part of that part), as `{path, role, kind, call, cid, resolves, generator, parts}`: path is where it stands (episodes/ground), kind what it was bound to (gen, stored, theme, notes or template), call the source as bound, cid the CID of what it is written out as (a program of its own: the key and tempo it plays in and the lines its binding wrote, every reference in them written out), resolves the CID its source is pinned to; the same recipe always gives the same parts and part CIDs.

With expand true, each entry of refs also carries its expansion (the BeatScript it is written out as where it stands), and each part its text. A diagnostic of severity info at each gen call says the CID it resolved to and the key and tempo it was fitted to; the expand tool writes the whole program out.

A `use SOURCE as NAME` line names a source on a line of its own (a stored program's `<cid>.drop` or `<cid>.drop.bass`, a gen call, a canned section template(passacaglia).ground, a form, theme `ode_to_joy`, phrase `@tempest_such_stuff`, `genre@1 techno.drop`; docs/BEATSCRIPT.md "Name a source: `use`"), and the name is then used as a section, a let or a phrase of the program's own (in a role, as its source): it is a reference of kind `use` in refs, a note at it says what the name is, and imports lists each `use SOURCE as NAME` line of the program: its name, what the name is (is: a section, a line, a source for a role or a phrase), from (the source, in canonical spelling), source (its kind: stored, gen, template, form, theme, phrase or genre), resolved (what it is pinned to: a CID, or the library's CID for a theme or a phrase), line and col, and what (a sentence).

## devices

List the devices paired with the token's account (djrust on Android scans the QR code that https://beatscript.app shows under Mobile; the desktop DJ app, a booth, pastes the link under it; site/PAIRING.md): id, name, kind (phone or booth), fingerprint (the code both ends showed at pairing), paired, connected (the device has its stream open now), `last_seen`, and state (what it last reported: cid, playing, section, bar).

Pairing is the grant: a device paired by an account is driven over MCP with that account's token and no other.

Pass a device's id as device to eval, load, get or stop to drive that device alone (eval and load run the same checks as for a tab; a program with errors, samples or "use restricted" is not sent). A set (a program with a set block) sent with eval to a booth arrives as a set, with the CIDs of its members: the booth fetches any it lacks from `https://beatscript.app/api/programs/<CID>`. Needs a bearer token. Read-only.

## embed

A program (or a set, or a station) embedded anywhere, from one embed config (https://beatscript.app/embed-config.schema.json, the same config the `<beatscript-track>` player and the `<beatscript-studio>` editor read): give a target and a config, and get the snippet or page for it, whether the config works there, is degraded or is unsupported, and one-sentence notes on what the target cannot do and what it does instead.

Targets: artifact, web, iframe, oembed, preview, markdown, jupyter, vscode, obsidian, audio, rss, android, json. kind is player, studio (the whole editor as an MCP server inside the page: check, fmt, expand, generate, highlight, share, open, instruments, cheatsheet run offline on the wasm engine), card or audio; source is text, cid, set or station; audio is live, render, inline or url; features and capabilities are lists.

With target artifact the answer is two text blocks, a JSON summary and the page: the page is complete as returned, and needs the summary's capabilities (mcp with the Beatscript connector's share, render, queue and queue_list, db and user, downloads, room) declared where it is published.

Kind player or audio on target artifact is the artifact tool's page: kind audio (or audio inline) carries the site's render of a stored program in the page (a render not cached yet is limited as render's are), kind player plays it with the pinned player; kind studio loads `@stackdump/beatscript-studio` from cdn.jsdelivr.net at an exact version with Subresource Integrity. markdown (a GitHub README) gets an SVG card (`https://beatscript.app/card/<CID>.svg`) and an audio link; iframe, oembed, preview, audio, rss and obsidian need a program the site stores (share it signed in, or render it); android is the self-sealing /p# link the app opens.

Give the program as text, cid or example (or in the config's source). No sign-in, and it stores nothing unless store (artifact, player or audio only); billed as a check. Text at most 16384 bytes. See https://beatscript.app/docs/embed; to build your own interface instead (the engine crates for native apps, the language service outside the studio, what is versioned), https://beatscript.app/docs/sdk.

## eval

Sends a program to a browser tab that has https://beatscript.app open, as if the person pressed Cmd+Enter in the editor: the text replaces the editor's and the change lands on the next bar, with no gap; play:true starts playback too. Needs a bearer token.

A tab must be connected. It is the page's own connection: a person opens https://beatscript.app in a browser, signed in as the same account as the token (eval reaches every live tab of that account), or, in a tab that is not signed in, presses MCP in the page's top bar, which shows the session id to pass as session. With no tab connected the answer is a `no_session` error that says this.

eval checks the program and refuses one with errors (nothing is sent; the diagnostics come back), and one that uses samples or "use restricted" (the browser has no such files). It replaces what the tab is playing. get reports what is playing afterwards, the section and bar, and any diagnostics of the page's own.

The text is formatted on the way in, as fmt does (header lines and comments kept), so the editor shows it tidy. Text is at most 16384 bytes.

## expand

Write out every seed(...) and template(...) of a BeatScript program as the plain BeatScript it stands for, to start from a generated track and edit it. `seed(genre, n[, structure])` is a track of the beats generator (genres: ambient blues bossa country dnb dubstep edm funk garage house jazz lofi metal reggae speedcore synthwave techno trance trap; structures: standard, loop, minimal, extended), and it is a value, never audio: `arrange from seed(techno, 42)` is the whole track, `section intro from seed(techno, 42)[1..8]` its first eight bars as a section, and `bass seed(techno, 42).bass[17..24]` (or `let riff = seed(techno, 42).bass[17..24]`) one part's bars as a pattern; `seed@2(genre, n)` is seeds v2, the same track with its genre's swing written (`arrange from seed@2(jazz, 7)` says swing 0.6; a bare seed(...) is seeds v1, written straight). template(name, phrase) compiles a phrase, a phrasebook id (`@tempest_such_stuff`) or any words in quotes, to a whole track, `arrange from template(deep-house, @tempest_such_stuff)` (templates: deep-house): the phrase is the vocal line, its syllables the line's length, its stress the accents and the beats, its meter the subdivision, and the arrangement is the template's own.

A `gen@N` call (`gen@9 techno seed=42 section=drop part=bass`: the seeded generator, the program generate prints, pinned by its CID) is written out by where it stands: `arrange from gen@9 ...` as the whole program (under a `# from: gen@9 ... -> <cid>` line), a part line or `section X from gen@9 ... section=drop` as that section's parts, `let bed = gen@9 ... section=drop part=bass` as a let a bar (`bed_1`, `bed_2`, ..., `bed = <bed_1 bed_2 ...>`). check, eval and share take the references as they are and play the same music (the CID is of the short text); expand gives the long text, with a `# from seed(...)` or `# from template(...)` line over each place it wrote, to edit from there.

Answers `{ok, text, canonical, cid, from_cid, refs, resolution, diagnostics}`: cid is the written-out program's, `from_cid` the one you gave; resolution is check's manifest (each reference once with its pin, and a template's nested parts, each with the CID of what it is written out as); with lineage true the text opens with `#! forked-from: <from_cid>`.

With eject "line:col" it writes out only the reference there, in place, under its `# from: <call> -> <cid>` line (a comment: the ejected text has the CID of the same notes typed by hand), and answers `{ok, text, cid, ejected: {call, kind, half, place, name, resolved, from}}`. A `use SOURCE as NAME` line is written out as the definition its source makes (section NAME from ..., `let NAME = ...`, a theme's lets in the program's key), and a name in a role or a phrase's place as its source; the answer then also has imports, each name with its source.

Read-only, no sign-in.

## flip

Flips a vocal: a whole BeatScript program with the beat in the vocal's key and at its tempo (or a deliberate change of speed), arranged around the vocal's phrases, with a move where each phrase ends. The user provides the vocal; nothing is fetched, separated or stored here.

Two routes. (1) Their own stems by content address: pass phrases (the text `beatscript phrases vocals.wav --name NAME` printed: its `# let` line gives the CID, bpm and offset, its cue lines the phrases) or vocal `{cid, stems, bpm, key, offset, license, phrases [{name, at seconds, bars, label}]}`, and key (the vocal's key as measured: am, f#m, 8A).

Without a reuse licence the program is private (`use restricted`, `#! visibility: private`): it is never shared or stored on https://beatscript.app, and it plays in the booth, where the audio is. (2) The CC0 route: lyrics (one phrase a line) sung by BeatScript's own formant voice (voice: robot, robot-choir, android, choir-aah, choir-ooh, soprano, bass-choir, talkbox); the track is CC0 and plays anywhere.

Styles: trap, screwed (chopped and screwed: 0.8x like a turntable, the pitch and the beat's key down about four semitones), house (a club edit: about 1.12x, two semitones up), jersey, drill, phonk, footwork, dubstep (half-time drop).

Choosing a vocal: rap and chant flip easiest; a vocal at 135-145 BPM (or 67-73) is trap, drill or half-time dubstep as recorded (its half or double counts as the same audio); 110-140 BPM makes a sped-up club edit (1.1-1.2x, its key moving with it); any vocal can be screwed (0.75-0.8x).

Keep the beat in the key the vocal is heard in or its relative major/minor: a fifth apart (adjacent on the Camelot wheel) still rubs under a held vocal (an A minor rap over a D minor acid line clashed: B against Bb), and check warns of it. speed: natural (as recorded), keylock (to the style's tempo, pitch kept: big jumps, sung vocals), varispeed (a turntable, snapped to whole semitones so the beat sits in the new key), or a ratio (0.8).

The arrangement: the vocal dry, one move at each phrase's end (macro delay, stutter, wash, `tape_stop`, `spin_back`, `half_time` on deck A), a build before the first hook; use the vocoder only as an occasional colour (a full robot vocoder over trap sounds bad). A sampled flip opens by resetting the booth (pitch faders, the filter insert, the vocoder, key lock) and says the vocal's bpm so cues land.

Deterministic: the same vocal (CID or words), style and seed give the same text. Answers text, bpm, `source_bpm`, `grid_bpm`, ratio, speed, `shift_semitones`, `vocal_key`, `heard_key`, key, camelot, private, sections `[{name, bars, phrase, end_move}]`, warnings and check `{ok, cid, warnings}`. Nothing is stored.

With guide true it answers the whole guide (choosing the vocal, the style, key lock or varispeed, the arrangement and effects, hygiene, licensing and worked examples): https://beatscript.app/docs/flip.md; the same guide is the MCP resource beatscript://guides/vocal-flips. Read-only, no sign-in.

## feedback

Sends the BeatScript team a message: kind (bug, request or other) and text (at most 4000 characters), with optional cid (the program it is about), page, app_version and
client. Answers `{ok, id, signed, proof, key_id, received, message}`. A signed-in caller's carries their key id; one that is not signed in is limited to 3 an hour an address.
It is stored on the site, readable only by its owner, and erased after a year. No sign-in.

## fmt

Format a BeatScript program as the editor's fmt button does, in BeatScript 2: one statement a line, one space between tokens, blocks indented two spaces, numbers, notes and chords spelled one way, and the version line `#! beatscript 2` first; the other `#!` header lines, the comments and the blank lines between blocks stay where they are.

A BeatScript 1 text (`#! btw 1`, or no version line) is upgraded: the same program under a new CID, and `from_cid` is the CID of the text as given (the old CID keeps working). Answers text (the formatted program), canonical (the same with no comments and no header lines but the version line: the CID is of that), cid, version (2), `from_cid` (only when it upgraded) and comments.

A BeatScript 2 text formats to its own CID, so use fmt to tidy a program, to upgrade one, or to compare two; eval, load, queue, share and `push_private` already format what they are given and never upgrade it. A program that does not parse answers the same diagnostics as check. Read-only, no sign-in.

## generate

Generate a whole BeatScript track from a seed, with no model: the seeded generator picks the genre's drum patterns, bass figure, chord progression (from the tonic), instruments, a four-bar hook and a song's sections from the seed, and the result is printed as readable source (named lets with every pattern written out, sections, an arrange, filter sweeps and level ramps, the chords as Roman numerals and the melodies as scale degrees, so one `key` line moves the whole song) for you to edit; generators 1 to 4 wrote e()/markov()/evolve and a def for the groove.

Same genre, bpm, key, length and seed: the same text and CID, every time; the seed and generator are in the #! header so the track can be re-derived. The program passes check. For an account with a confirmed email address it is stored as public CC0 (source generate); for anyone else nothing is stored, `url` and `render_url` are null, and `store_note` says why. Answers text, cid, name, seed, generator, stored, `link` (`https://beatscript.app/#<CID>.<packed>`, which carries the program), url and `render_url`; play it with eval or load, or edit it and check again.

The answer also has gen, the call that is this program in BeatScript (`gen@9 techno seed=42`, with the `bpm=`, `key=` and `length=` you gave: `arrange from gen@9 techno seed=42` plays it), `expanded_cid` (the same as cid: a generated program has no references), and parts, so you can pick parts without reading the text: one entry a role, `{role, section, sections, voice or kit, text, let, gen}`, where gen is the call that is just that part (`gen@9 techno seed=42 section=drop part=bass`) and let is what `let drop_bass = <gen>` writes (a let a bar).

Put a part's gen in a let or on a part line of your own program to layer it, mutate it in an arrange or cross it with another seed; there it is fitted to your program's key and tempo unless it says `key=` and `bpm=`, and check reports it in refs.

With part (a role) the answer gains that part and its let alone; length loop makes a program to repeat seamlessly (the standard song's sections without intro or outro, each once, every section setting its own filter and reverb, the arrange ending in `loop`; it has no gen call of its own, and its parts' gen calls are the standard song's); generator picks the version (1 to 9, as `gen@1` to `gen@9` name them; 3 writes BeatScript 2, 4 is 3 with the acid genre's bass on the 303, 5 writes each genre's conventions out: its drum patterns, bass figure and chords, a four-bar hook and a song's sections, 6 is 5 mixed: deck trims, the kick and the bass up and the chords under them, deck B ducked under the kick, the bass out of the kick's sub, the song near -14 LUFS with its true peak under -1 dBTP, 7 is 6 with each voice at its role's level, from a table of every voice's measured loudness, and the chords and the hook two octaves apart, 8 is 7 balanced against its genre's targets, with its genre named for the auto master, and 9, the default, is 8 without the distortion on its decks, so the drums keep their peaks); seeds (a list, or `{count, start}`, at most 16) answers a compact summary a seed instead of one program.

## genre_template

A starting BeatScript program for a genre, built from the BeatScript ontology's data for it (https://beatscript.app/ontology/, CC0, the one home of BeatScript's music terms): its tempo, key (root and scale), swing, drum kit and Euclidean kick, snare and hihat rhythms, its bass, arp and melody voices, its first chord progression (the chords, bass, arp and melody are Roman numerals, so a `key` line moves them all), and its family's standard song structure, each section with the roles the family's section profile makes active and its usual length.

Returns `{text, cid, canonical, seconds, genre{genre, label, family, tempo, tempo_range, scale, kit, voices, progressions, sections}}` (and phrase, warnings with a phrase). The text passes check (it is checked before it is returned) and carries a `#! genre:` line, so check reports its style against the genre. 

For vocals, pass phrase (a phrasebook id from `list_examples` with phrasebook true, or any words): it is sung on the melody part of each section that has one, and the answer gains phrase with its source, year, meter, stress, syllables and phoneme escapes and whether its meter fits the genre (https://beatscript.app/docs/found-phrases.md).

For a classical form, pass form (quodlibet, passacaglia, canon, rondo, fugue or theme-and-variations): the program is that form's template at the genre's tempo, built from public-domain themes, with the phrase (or the form's own) sung in it, and the answer gains form (its sections, mutation plan, themes and reference track) and expanded (the program written out to edit).

To borrow one theme instead, pass theme (an id from `list_examples` with themes true): its lets go in, moved to the genre's key, played by the part of its role. See https://beatscript.app/docs/forms.md. For a whole track made from a phrase, write `arrange from template(deep-house, "your words")` (see expand).

The plain answer also has use: each section of the genre's frozen template as a line, `use genre@1 techno.drop as drop`, that borrows it by name into a program of your own. Read-only, no sign-in.

The answer also has `expanded_cid` (the CID of the program written out: the same as cid for a program with no references) and, for a program with references (a form's template(...)), refs and resolution, as check gives them: with roles bound, the template's entry in resolution has parts, each role (at any depth: a form in a role has its own) with the CID of what it is written out as.

A form takes its sources as roles (docs/beatscript/ext-roles.md): with form and roles, each role is bound to a source (a seed of the seeded generator, a public-domain theme, notes, a stored program's part or section, another form), and the forms include cross (a quodlibet of two sources, roles a and b): two seeds that lead in turn, overlap, and morph toward each other and back.

## get

What a browser tab at https://beatscript.app is doing now, as the page last reported it: the program text and cid, playing (true/false), source (engine or stream), section (name), `section_num` of `sections_total`, bar, `bars_in_section`, phase (0-7, the light in the phrase), marks (what is firing: active lines, token flashes, ramps and timed lines, with line:col spans into the text), diagnostics (the page's own check of the text), `listen_marks` (from a paired phone: the spots marked while listening, newest first, each a program cid with its bar and beat; the marks tool lists the account's own), ts, mixer (what the listener hears: crossfader, master, and per deck its level, mute, EQ kills, filter, insert filter and vocoder; null from a page or phone too old to report it) and warnings (a playing deck that cannot be heard, and why: "deck B inaudible: the crossfader is all the way to A").

Use it after eval or load to confirm the change landed, and to see the program a user is playing and editing.

Needs a bearer token: it reads the tabs of the token's account, by default the most recently seen one. A tab that is not signed in is read by its session id (the page's MCP panel shows it), with your token. Read-only. No tab connected: a `no_session` error that says how to connect one.

## instruments

The sounds a program may name: voices (`inst=NAME`), families (a name that contains one plays that family's generic voice and check warns about it), drum kits (`kit=NAME`) and palettes.

An unknown `inst=` is a check error with the nearest names. acid (a saw) and acid-square are a 303-style voice made in the engine: an accent ! is louder and opens its filter further, accents in a row build, a slide ^ glides into the next note (60 ms, or `glide=`), `decay=` is its filter's decay. resonator-string, resonator-bell, resonator-bar and resonator-membrane are a physical-modelling voice (a plucked string, struck bodies): `decay=` is its ring, `bright=`, `structure=` and `mix=` (0 to 100) and `exciter=noise|impulse` its knobs; the control line `deck A: resonator bell` then `deck A: resonator a2 0.4` rings a deck's own audio through the same bodies.

Read-only, no sign-in, cached for five minutes.

## lineage

A stored program's family tree, from the rights each program keeps (`forked_from`): its ancestors (nearest first), its siblings (the parent's other forks) and every generation of its forks, each edge labelled with what changed in music from parent to fork (the same diff summary lines check's `same_as` gives: `tempo 124 -> 126`, `drop2 bass = drop bass transposed +1`; sameSong true when the fork only rewrote the text).

Returns the JSON-LD document `https://beatscript.app/p/<CID>/tree.jsonld` serves: program, forkCount, descendantCount, ancestors, siblings and forks as CIDs, programs (name, licence, tempo, key, credits, url, forkCount of each, and where public programs draw on it, referencedBy: how many call or borrow it, and vendoredFrom: how many vendored it, from the `# from:` lines their saves kept as `meta.based_on`), derivations (from, to, sameSong, change, and a compare URL, `https://beatscript.app/p/<A>/compare/<B>`).

Lineage, from the program's `#! root:`, `#! from:`, `#! variety:` and `#! verdict:` header lines (never in the CID), in the BeatScript ontology's lineage terms (ns: https://beatscript.app/ontology/ns#): roots (where its trees start: an ACE prompt's sha256: id, or a program's CID; the program itself when it is a root), parents (every parent, programs and audio: a cross has two or more), grown (programs cut, grafted or crossed from it, or rooted in it), kin (the rest of its trees), stems (the takes and split stems named), crosses, varieties (name, members, ns:fromFork) and material (ACE-prompt roots with their prompt, takes ns:takeOf their root, split stems ns:splitOf their take); each program is an ns:Root or ns:Leaf (and ns:Cross) with prov:wasDerivedFrom, ns:forkOf / ns:cutOf / ns:graftOf, ns:hasEdge (kind, ns:contributes), ns:inTree, ns:inVariety and ns:verdict, and each derivation says its kind.

Only public programs appear: a private one is never listed, and a chain that passes through one stops there (ancestorsCut). A person can browse the same tree at `https://beatscript.app/p/<CID>/tree`.

## list_examples

The public example programs of https://beatscript.app, all CC0-1.0: name, title, description, cid, bpm, bars, license and the url of the raw .beatscript. Pass name to get that program's full text as well.

They run from a four-line beat (first-beat) to whole tracks with sections, defs, ramps and evolve. The grammar is https://beatscript.app/docs/cheatsheet.md.

With phrasebook true (or a meter, or syllables) it also returns the public-domain phrasebook: lines first published before 1929, each with its text, source, year, meter, stress pattern, syllables and phoneme escapes, to sing by id (sing `@tempest_such_stuff` on melody); choose one for its meter, see https://beatscript.app/docs/found-phrases.md.

With themes true (or a key, a role or a composer) it also returns the public-domain theme library: melodies, basses and figures composed and published before 1929, each as BeatScript bars in a stated key with the let lines and the part that play it, its work, composer, year and the themes it morphs well with; borrow one as found material or build a form from it, see https://beatscript.app/docs/forms.md.

With imports true it also lists what a `use SOURCE as NAME` line can name: the kinds of source, each template's sections (use template(passacaglia).ground as ground) and each genre template's (`use genre@1 techno.drop as drop`), see https://beatscript.app/docs/BEATSCRIPT.md "Name a source: `use`". Read-only, no sign-in.

## listen

What a program sounds like, without the audio: it is rendered offline through the same engine as render, and the answer is a small JSON summary.

Per deck and per part (a role of a deck's line: drums, bass, ...): RMS and peak in dBFS and loudness in LUFS. `silent` lists every deck or part that has notes in the window but is not heard (under -60 LUFS), with `reason` when the mixer explains it (`master_zero`, mute, `level_0`, crossfader, `filter_closed`, `eq_killed`; `voice_missing` when the mixer lets a part through and its voice made nothing; `no_sound` otherwise) and `why` in words.

`detected` gives the tempo and key heard against the declared ones (`bpm_match` `same|half|double|two_thirds|three_halves|differs`; `key_match` same|relative|differs|unsure|undeclared).

`sections` gives each section's loudness (and `control_off` on a section an `arrange { }` switch such as `~ control off` plays with lines of its control deck held back: the calls that do not fire there), `bar_lufs` a loudness per bar, and `master.clipped_samples` counts samples over full scale. `warnings` is the short list to act on.

A part that came from a reference (a `gen@N` call, a seed(...), a template, a stored program's section) says so in `from` `{call, kind, resolved, place, generator, sections}` (`also_from` when several made it; a `use` line's also has its `name`); a gen call fitted to the program's key or tempo says so in `notes`, in check's words; and the answer gains `expanded_cid` and `resolution`, as check's (and `imports`, the names its `use` lines give).

Give exactly one of text, cid, example; optionally `section` (listen to that section only) and `bars` (at most this many bars of the window). Nothing is stored and no sign-in is needed. At most 30 new listens an hour per caller; the same program, section and bars again is answered from the cache. Programs are at most 16384 bytes; the render covers at most 96 bars from the start.

Like render, the offline engine plays the program as the browser's engine does (its control lines too: the mixer, inserts and their ramps, the vocoder, the Wheel, moves, `kit=` and `sound=`) and the `macro` lines (the DJ macro catalogue: see the macros tool); `notes` names any control line it leaves out.

A program with a macro line gains `macros`: each call in the window, `at_bar` (the bar the engine starts it on, as the time words count), and `played`, with `refused` (the engine's reason, also a warning) when it was not.

The mix, to polish it by ear: each measured part and the master have `bands` (dB in sub 20-60 Hz, low 60-250, `low_mid` 250-500, mid 500-2k, `high_mid` 2k-6k, high 6k up, on the scale of `rms_db`), `centroid_hz`, `width` (0 mono, 0.5 wide, 1 out of phase), `correlation` and `crest_db`; the master also `true_peak_db` (dBTP, 4x oversampled), `plr_db`, `short_term_max_lufs` and `lra`; each section its `bands` and `true_peak_db`.

`clashes` lists parts that carry the same band in the same bars at levels that mask each other (`{parts, band, hz, bars, overlap, gap_db, sections}`, the louder part first). `targets` (default streaming: -14 LUFS, -1 dBTP; also apple, broadcast, club, or LUFS/dBTP such as -12/-1) gives the master's `lufs_delta` and `true_peak_delta` and `met`.

`auto_master` says whether the auto master was on in what was measured (`applied`, and `why`: it is on for a program that sets no master of its own), its `version`, and the gain it gave (`gain_db` `[min, max]`, `glue_max_db`). The rest of the answer is what a listener hears, so after it. https://beatscript.app/docs/auto-master.md

`balance` holds the mix to its genre's targets (`genre`, and `genre_from`, where the name came from: the `genre` argument, `master: auto GENRE`, a `#! genre:` header or a whole-song `gen` call; with none, the broad targets): `targets`, and what was measured `before_auto_master` and `after_auto_master`: `lufs`, `bands` (dB against the mix's own RMS), `bass_to_kick` (LU), `largest_step` (the largest loudness step between neighbouring sections, LU), `width`, `sub_width` (under 120 Hz) and `outside`, the ids of what misses. A miss in the mix itself is a warning (`balance:...`) even when the auto master covers it.

`master_bus` is the master chain as the program left it (`trim_db`, comp, loudness, limit: the limiter is on at -1 dBTP unless `master: limit off`) and what it did in the window: `limiter_max_db` and `limited_share` (the frames it turned down), `comp_max_db` and `comp_mean_db` when the glue compressor ran, `loudness_gain_db` `[min, max]` when the loudness stage did; a limiter working hard is a warning.

`warnings` come in the order to fix them (not heard, clipping, clashes, balance, loudness, width), each saying the BeatScript line that fixes it, and `warning_ids` gives each a stable id.

With `compare` (the previous version: a CID or its text) the answer gains `compare`: deltas (now minus before) of the master, each part and each section, the targets before and after, and the warnings `fixed`, `introduced` and `kept`, with a one-line `summary`. On a long program listen a `section` at a time: a part past the budget of part renders is not measured (notes says so) and has no bands.

The loop (check, listen, edit, listen with compare) and which lines fix what: https://beatscript.app/docs/polish.md.

## load

Put a stored or example program into a browser tab (the same tabs and rules as eval: a tab open at https://beatscript.app, signed in as the token's account, or its session id from the page's MCP panel).

Give exactly one of: cid (a program the site stored, or an example's CID; render and share store theirs for an account with a confirmed email address), example (a name from `list_examples`), url (a share link https://beatscript.app/#CID.packed or a /c/ link; one made on an older host opens too; the link is verified, and one whose CID is not its text's is refused with `cid_mismatch`). play:true starts it.

The program is formatted on the way in, as eval's text is. Needs a bearer token. get reports what is playing afterwards.

## macros

The DJ macro catalogue a program's `macro` line names (docs/beatscript/ext-control.md): `macro riser on A over 8 bars` (or on the control deck, `control: macro cathedral on B over 2 bars`) fires one entry on the deck's bar line, the same thing the desktop's Effects window and the booth fire.

Returns the `macro@1` table, or version's: for each entry its id, label, category, family (trick, net, master, aux), transition (a one-shot), length (bars: runs `over N bars`, 1 to 64; sweep: the riser rises over them; held: held that long, then let go; own: takes no `over`), `default_bars` (when the line says no `over`) and `needs_net` (works a net deck's parts).

A bare `macro` is `macro@1` for good and its table never changes; a later catalogue is `macro@2`. A macro line plays everywhere: listen, render, a browser tab and the Android app fire the same engine call. Read-only, no sign-in.

## marks

Your drafts and marks, as the web editor (https://beatscript.app, menu, marks) and the BeatScript Android app (Menu, Marks) keep them on your account: a draft is a program you built (played or evaluated from the editor; one per title, the newest version), a mark is a spot you marked while listening (the heart, Mark this: in the car, on the phone, in a browser tab).

Each mark gives the program's cid, its title, bar and beat (1-based, as the editor's header shows them), source (render, stream, engine or radio), section when there was one; a mark made in a browser also gives at (ms since the epoch) and via (web), while a phone's mark gives an opaque ref instead and no time (no listening timeline leaves the phone), and open (the editor at that bar).

Each draft gives cid, title, genre, bpm, key, at and open. Newest first. Read-only; only Creative Commons programs the site stores are here (a private program's drafts and marks stay on its device). https://beatscript.app/docs/marks.md.

Needs a bearer token: it reads the token's account.

## open

Decode a BeatScript share link and return its canonical text, its text (the program formatted, with the `#!` header lines and comments the link carried: what to edit), its CID and whether the CID verifies against the text.

Takes either form: a self-sealing link (`https://beatscript.app/#<CID>.<packed>`, a `/c/<CID>.<packed>` link, a bare #fragment or `<CID>.<packed>`) or a CID-only link (`https://beatscript.app/p/<CID>`, `/c/<CID>`, `#<CID>`, or a bare CID; the same forms on an older host open too), which is resolved from the programs the site has stored (shared signed in, or rendered) and the examples, and answers its rights in meta.

Either way the text is recompiled and its CID recomputed: a program whose CID is not its text's is refused with `cid_mismatch`, and an unknown CID answers `not_found`. Comments and header lines carried in a link are not covered by the CID (a beats link's notes are unverified). Read-only, no sign-in.

## push_private

Sends a private program to one of the account's paired phones, end-to-end encrypted, and never stored: for what https://beatscript.app does not keep: covers, programs with local samples (`sample ... from`), `use restricted`, anything not under a Creative Commons licence.

The program is sealed for the phone's own key (X25519 from its pairing key, ChaCha20-Poly1305) and handed to the phone's live connection in memory: it is not written to disk, a database or a log (only its size and the device id are logged), no CID is registered, and if the phone is not connected nothing is sent and nothing is kept (push again when it is).

The phone opens it, checks it and plays it itself; samples resolve against files in the phone's own sample library, and any that are missing are reported back in get's diagnostics, never fetched. For a booth, set:true seals a set (send its private members first with load:true, so the booth holds them).

Give device and exactly one of text (sealed here, so the text is in this server's memory for this call, where it is formatted first, as eval's is) or sealed (an envelope you sealed yourself for the phone's `seal_key` from devices: then this server only ever sees ciphertext). Needs a bearer token; only your own paired phones.

## queue

Changes the "up next" queue on one browser tab at https://beatscript.app (the same tabs and rules as load: session, or device, else your most recently seen signed-in tab). When the playing program ends the page plays the next item, on the bar line where it can; a looping program (one that never ends) plays for the item's bars or minutes, else one full pass of its arrangement, and then advances. Needs a bearer token.

action is one of: add (items: up to 20 per call, 50 in the queue), remove (item: an item id from `queue_list`, or a CID), move (item and to: reorder; to is the index in `up_next`, 0 plays next), clear, skip (play the next item now, or with item that item). Each answers the queue as it then is, as `queue_list` does. Reading it is
`queue_list`: until 2026-12-26 that was an action list here, which now answers an error naming the tool.

The owl (https://beatscript.app/boxes/radio/) plays its queue before the station goes on, and lists it in its ? panel, where the person can clear it.

Items must already be programs: `{cid}` of a stored program (render and share store theirs for an account with a confirmed email address) or an example's CID, `{example}` by name from `list_examples`, or `{url}` a share link (verified exactly as load verifies it; a CID-only link must name a stored program). Optional per item: bars (1-1024) or minutes (0.1-120) to play, title.

The queue never composes and never calls a model. New music is queued by storing each program (render, or a signed-in share) and adding its CID.

The queue advances only while a listener is plausibly present, as the page reports it: it pauses at the next track boundary when the tab's audio is suspended, when the tab has been hidden with no key, pointer, touch or media key for 30 minutes, or after 8 tracks in a row without any interaction; the page then shows "Still listening? Press play to continue".

Only a person on the page lifts a pause: skip is refused while paused (`paused_reason` says why), and load still plays one program as it always has but does not resume the queue. Writes are limited to about 30 a minute. The queue lives with the tab's session and is gone when the tab is.

## queue_list

What is up next on one browser tab at https://beatscript.app: `{queue: {session, up_next, now_playing, position, paused_reason, listener, auto_advanced, max_auto, idle_minutes, max_items}}`. `up_next` is
the items in order, each with its id (`q1`, `q2`, ...: what queue's remove, move and skip take), CID and title; `paused_reason` is there while the queue is
paused; listener says what the next track boundary would decide now (`present`, or why not).

The same tabs and rules as load: session, or device, else your most recently seen signed-in tab. Needs a bearer token. Read-only, and it does not count
against queue's writes a minute. get answers the same list beside the program playing. No tab connected: a `no_session` error that says how to connect one.

## record

Set up a demo recording of a program: the page in record mode (full screen code, the firing markers and follow-scroll on) and the steps that turn it into a video. Give exactly one of text, cid or example (as render does: a text is checked and stored publicly as CC0-1.0, which needs an account with a confirmed email address; a stored cid or an example stores nothing).

Answers `{cid, seconds, record_url, record_url_manual_clock, audio_url, recipe}`. `record_url` opens the page in record mode and plays it for a person to screen-record; `record_url_manual_clock` opens it on a fake clock that a script steps frame by frame (`window.__btw.setTime(seconds)`; `window.__btw.frame()`), which is how site/tools/record-demo.mjs in the repo makes a perfectly synced, stutter-free MP4 (H.264, AAC, 1920x1080) plus a silent hero loop (MP4 and WebM) and a poster PNG, taking the audio from `audio_url` (the offline render of the same program).

This tool does not capture video itself: it needs a browser and ffmpeg on your side. The program must pass check. Rendering limits apply (about 30 programs an hour per client).

## render

Make a program streamable as audio. Give exactly one of text (the program), cid (a program already stored, e.g. what an earlier render or a signed-in share returned) or example (a name from `list_examples`). A text or example is checked, then stored publicly under its CID as CC0-1.0 if it is not stored yet (so it is not for anything private; programs that use samples, name other outside material or say `use restricted` are refused).

Answers `{cid, stream_url, status_url, seconds, format}`: open `stream_url` to listen (it streams the offline render as it renders; the first sound comes within about a second, so a client can play it at once), download the same URL for a file, and read `status_url` to see how far a render is. format is opus (Ogg Opus, small) or wav (16-bit stereo, plays chunk by chunk in a web page); default opus.

To take the program to a DAW: format midi (a Standard MIDI File: a track per part, drums on channel 10 with General MIDI notes, the tempo map, key and section markers) or stems (a zip of a 32-bit float WAV per part and per deck that add up to the master, plus the master, the .mid and manifest.json with the CID, tempo, key and the stored license and credits; stems-opus: the same with Ogg Opus stems; stems-dry and stems-dry-opus: dry stems, each part before its deck and the master, with the control moves they leave out in manifest.json); a stems URL answers 202 while it is being made, ask again until it is the zip.

The program must pass check.

The offline render plays the program as the browser's engine does, on the same engine code: the notes and sounds (`kit=` and `sound=` too) and the control lines (filters and resonance, reverb, levels, EQ, the crossfader, their ramps and lfos, the vocoder, the Wheel, moves, section and timed lines), and also what the page does not play yet (delay, crush on a deck, macro lines, duck); its notes name any line it leaves out.

A program with no end (no sections or end line) is cut at the server's bar limit (256 bars). Rendering is limited per address per hour and to a few at once: on busy or `rate_limited` wait `retry_after` seconds. A text needs an account with a confirmed email address; a stored cid and an example need no sign-in. About 30 programs an hour per client.

## share

Make the share links of a program. Always the self-sealing link: `https://beatscript.app/#<CID>.<base64url(deflate(formatted text))>`; the program travels inside the link with its `#!` header lines and comments, and whoever opens it gets exactly that program, verified against the CID (the canonical text's: the headers and comments are not covered by it), and can play and fork it.

Called from an account with a confirmed email address, it also stores the program on the site (public, with its rights: license, `forked_from`, credits, name; the first share's rights stay) and returns the CID-only forms: `short_url` (`https://beatscript.app/p/<CID>`) and `short_social_url` (`https://beatscript.app/c/<CID>`), `social_url` (the form to post where a link preview is wanted: it has a card image), plus `fetch_url`, a public GET that returns the canonical text and rights for a phone or an app.

A program with references (a template(...), a `gen@N` call, a seed(...), a borrowed `<cid>.section`) has `expanded_cid`, the CID of the same track with every reference written out as plain BeatScript; a share that stores the program stores that expansion beside it, as a program of its own that plays the same (or finds it already stored: first write wins, so it keeps the rights its first sharer gave), and returns `expanded_url` (`https://beatscript.app/p/<expanded_cid>`) and `expansion_license`.

An expansion that would copy another's program under other rights (only CC0 programs, or the sharer's own under the same licence, are copied), or is over the size limit, is not stored, and `expansion_note` says why. Opening a short link fetches the text, recompiles it, recomputes the CID and refuses a mismatch.

A short link to a BeatScript 1 program (`https://beatscript.app/p/<old CID>`) redirects to its BeatScript 2 upgrade (the CID check's `renamed_cid` gives, the program fmt writes) once the site stores it; the old CID's text stays at `fetch_url`. Anonymous calls get the self-sealing links and `short_url` null.

The program must pass check and must not use samples, name other outside material or say "use restricted" (a private program is never shared or stored); programs shared here are CC0 unless license says otherwise. The text is formatted on the way in, its version kept (the stored program is its canonical text, whose CID the header lines and comments do not change, and the link carries the formatted text; a `#! name:` line names the stored program).

Its `# from: <call> -> <cid>` lines (what an eject wrote out: comments, so not in the CID) are kept with it as `meta.based_on` (`["<call> -> <cid>"]`): its linked data lists each in isBasedOn as vendored, and lineage counts it (vendoredFrom); open with the CID answers them in meta. Links over about 2000 characters (chars says) may be cut by some apps; short links are not.

A stored program also embeds in other sites: `embed_url` (`https://beatscript.app/embed/<CID>`) is a player any page may frame, https://beatscript.app/embed.js gives `<beatscript-player cid="<CID>">`, and `https://beatscript.app/oembed?url=<a /p/ or /c/ link>` answers oEmbed; see https://beatscript.app/docs/embed. Who authored a program and what rights it has, in plain language: https://beatscript.app/authorship.

## station

Radio: a station is a BeatScript program that names a run of tracks with no end, and this tool answers what is at a position of one. Stations are endless and deterministic: position N of a station is always the same track (the same text, so the same CID), worked out from the station's text alone, with no clock and no store; nothing is stored here. A station program holds its `tempo`, its `key` and one block:

```beatscript
tempo 128
key am
station {
  from gen@9 techno seed=42
  next seed=~
  forms seeded passacaglia rondo fugue
}
```

from is the first track's call of the seeded generator (`gen@V GENRE seed=N`, optionally `length=short|standard|long`; the station's tempo and key are its own lines, never the call's `bpm=` or `key=`). next is the walk from one track's seed to the next: `seed=+N` counts on (each track's seed is the one before's plus N), `seed=~` draws each seed from the CID of the track before (worked out step by step, so a position past the walk's cap is refused; a `seed=+N` station has a track at any position); default `seed=+1`. forms is the forms rotation within the genre: track N plays `forms[N mod R]` of the R forms (seeded, the generator's own arrangement, or passacaglia, canon, rondo, fugue, theme-and-variations, cross), each form's first role bound to the chapter's theme seed (the first track of each pass of the rotation, so it recurs) and its second role to track N's own seed; default forms seeded.

The segue from track N to N+1 is the cross form of their two seeds: a program of its own, with its own CID.

Answers `{ok, version, station {text, cid, genre, generator, seed, step, forms, tempo, key, length, start_cid}, n, tracks[{n, seed, theme, form, phrase, text, cid, parent, station, check}], segues[{from, to, form, phrase, text, cid, check}], neighbours, retuned, locks, diagnostics}`; ok:false with error and diagnostics is an answer, not a tool error.

Each track's text is a program to check, listen to, eval, render or share; its parent is track N-1's CID. A listener does not steer a station: they turn its knobs (genre, seed, step, forms, tempo, key, length), and turning one moves them to a neighbouring station that already exists. retune sets knobs before anything else, each to a value or to "+1" / "-1" for one notch (seed by 1, tempo by 2, key a fifth round the circle in its own mode, step between +1 and `~`, forms rotated by one, length one step; a genre only by name), and retune keeps N: the answer is track N of the retuned station. locks are knobs held fixed: retuning a locked knob is refused, and neighbours (true) lists the stations one notch away along each unlocked knob, each with its text, its CID and its track at n. check (true) checks each track and segue: `{ok, expanded_cid, bars, seconds, errors}`; each program checked counts as one call of the checker. check of a station program answers station too.

Read-only, no sign-in. Stations, the walk and the knobs: https://beatscript.app/docs/radio.md.

## stop

Stop what a browser tab at https://beatscript.app is playing: the program ends and whatever its lines held (a filter, a mute) is put back. Reaches every live tab of the token's account, or one tab by session (the id the page's MCP panel shows). Needs a bearer token. No tab connected: a `no_session` error that says how to connect one.
