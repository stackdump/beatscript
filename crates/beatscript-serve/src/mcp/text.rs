//! The words a client reads (templates: `%[n]s`, `%[n]d`, filled by `fill`); testdata/tools-list.json pins them.
//!
//! A description says what the tool does, when it is the one to use, what it stores or makes public and what makes a call fail. It
//! does not tell the assistant how to behave (`descriptions_describe_and_do_not_steer`). The rest, every field and format, is in
//! docs/beatscript/mcp.md (`/docs/mcp`), a section a tool.

pub const INSTRUCTIONS: &str = r####"BeatScript: AI-assisted algorithmic composition. BeatScript is also the name of its language: small, total and deterministic, for writing whole music tracks as text. A program has one line per deck, parts joined with |, 16 steps a bar, sections and an arrange; the same canonical text always has the same CID. The current language is BeatScript 2, and its programs start with the line `#! beatscript 2`.

There is no tool that composes from a prompt: a program is text the caller writes, or a track that generate prints from a seed. The tools, by what they are for:
- Material: list_examples (example programs, the public-domain phrasebook and themes), instruments (the voices and kits a program may name), genre_template (a starting program for a genre, a classical form or a phrasebook line), generate (a track from a seed), flip (a beat around a vocal), station (radio), macros (DJ macros), lineage (a program's family tree).
- Checking: check (errors by line and column, and the CID), fmt, expand, open, listen (loudness, silent parts and clashes as numbers).
- Playing on the person's own browser tab or paired device: devices, eval, load, queue, queue_list, stop, get, marks, push_private. These need a bearer token or an OAuth sign-in, and a tab open at %[1]s or a paired device.
- Publishing: share (links), render (audio), record (a demo page), artifact (a page to publish), embed (snippets for other sites).

What becomes public: a stored program is on %[1]s, where anyone can read it, under CC0-1.0 or (share, artifact, embed) the Creative Commons licence given. Storing needs a signed-in account whose email address is confirmed (%[1]s/confirm-email). For such a caller these store: generate, share, render and record given a text, artifact and embed with store true. For anyone else generate and share answer a link that carries the program and store nothing, and the others are refused with auth_required or confirm_email. render and record of a stored cid or an example store nothing. push_private stores nothing.

Spoken samples (`sample NAME from say "..."`) are local only: %[1]s makes no sound for them, and check warns. The formant voice (`sing "..." on melody`) plays everywhere.

Documentation: the tools %[1]s/docs/mcp.md, the grammar on one page %[1]s/docs/cheatsheet.md, the whole language %[1]s/docs/BEATSCRIPT.md, vocals from the phrasebook %[1]s/docs/found-phrases.md, classical forms %[1]s/docs/forms.md, vocal flips %[1]s/docs/flip.md, polishing a mix with listen %[1]s/docs/polish.md, six records from one track %[1]s/docs/takes.md, everything %[1]s/llms.txt.
Source: https://github.com/stackdump/beatscript (MIT)."####;

pub const CHECK_DESC: &str = r####"Check a BeatScript program without playing it: parse, type-check and compile the text. Use it on a program before eval, share or render, which refuse one that has errors, and to compare two programs.

Answers ok, errors, warnings, cid, canonical, version, tempo, key, sections, song_bars, seconds, and diagnostics, each with its severity, line and col (1-based), message and help (what would fix it). ok:false is an answer, not a tool error; warnings do not block. The CID is of the canonical text, so comments and spacing do not change it. A program with gen@N calls, templates or `use` lines also gets refs, resolution and expanded_cid (what they stand for). With same_as (another program's CID or text) it says whether the two are the same song and what changed in the music.

Read-only: nothing is stored, no sign-in. The text is at most %[2]s bytes; about %[3]s calls a minute. Every field, and what check says of stations, albums and DJ programs: %[1]s/docs/mcp#check."####;

pub const EXPAND_DESC: &str = r####"Write out a program's references as the plain BeatScript they stand for: gen@N calls, seed(...), template(...), sections borrowed from a stored program and `use` lines. Use it to edit a generated track by hand. check, eval and share take the references as they are and play the same music.

Answers {ok, text, canonical, cid, from_cid, refs, resolution, diagnostics}; cid is the written-out program's and from_cid the one given. With eject "line:col" it writes out only the reference there, in place. Read-only, no sign-in. The reference kinds: https://beatscript.app/docs/mcp#expand."####;

pub const GENERATE_DESC: &str = r####"Generate a whole BeatScript track from a seed, by fixed rules and with no AI model: the genre's drum patterns, bass figure, chord progression, instruments, a hook and a song's sections, as readable source to edit. The same genre, bpm, key, length, seed and generator always give the same text and CID.

Called from an account with a confirmed email address, it stores every program it makes on the site, public and CC0-1.0, and url and render_url are its page and audio. For any other caller nothing is stored and both are null. Answers text, cid, name, seed, generator, stored, link (a link that carries the whole program), url, render_url, gen (the one-line call that is this program) and parts (one entry a role, each with its text and its own gen call, to reuse in another program). With part (a role) the answer adds that part alone; with seeds (at most 16) it gives a short summary a seed instead. The generator's versions and the parts: https://beatscript.app/docs/mcp#generate."####;

pub const FMT_DESC: &str = r####"Format a BeatScript program as the editor does: one statement a line, blocks indented, one spelling of numbers, notes and chords, with header lines, comments and blank lines kept. A BeatScript 1 text (`#! btw 1`, or no version line) is upgraded to BeatScript 2, which gives it a new CID; from_cid is then the old one, which keeps working. A BeatScript 2 text keeps its CID.

Answers text (formatted), canonical, cid, version and comments. A program that does not parse gets check's diagnostics. eval, load, queue, share and push_private format what they are given themselves. Read-only, no sign-in."####;

pub const EVAL_DESC: &str = r####"Send a program's text to a browser tab that has %[1]s open: it replaces the text in that editor and the change lands on the next bar. play:true also starts playback.

Needs a bearer token. It reaches every live tab signed in to the token's account, one tab by session (the id the page's MCP panel shows), or a paired phone or booth by device. With no tab connected the answer is a no_session error that says how to connect one. A program with errors is refused with its diagnostics and nothing is sent, and so is one that uses samples or `use restricted`. It replaces what the person has in the editor and may be hearing. The text is formatted on the way in, and is at most %[2]s bytes. get reports what the tab plays afterwards."####;

pub const LOAD_DESC: &str = r####"Put a stored program or an example into a browser tab at %[1]s, or on a paired phone or booth, replacing what the editor holds. play:true starts it. Use eval for a text that is not stored.

Give exactly one of cid (a program the site stores, or an example's), example (a name from list_examples) or url (a share link; one whose CID is not its text's is refused with cid_mismatch). The tabs and the sign-in are eval's: a bearer token, and a tab signed in to the same account or its session id. The program is formatted on the way in, with the same CID."####;

pub const GET_DESC: &str = r####"What a browser tab at %[1]s (or a paired device) is doing now, as it last reported: the program's text and cid, whether it plays, the section and bar, the page's own diagnostics, the mixer, and warnings when a deck is playing but cannot be heard, and why. listen_marks are the spots marked on a paired phone while listening. Use it after eval or load to see that a change landed, or to read the program a person is working on.

Needs a bearer token: it reads the tabs of the token's account, the most recently seen one unless session or device names another. Read-only. No tab connected: a no_session error that says how to connect one. Every field: %[1]s/docs/mcp#get."####;

pub const SHARE_DESC: &str = r####"Make the share links of a program. url in the answer is a link that carries the whole program and opens in the editor.

Called from an account with a confirmed email address, it also stores the program on %[1]s, public and under a Creative Commons licence (CC0-1.0 unless license says otherwise), with its name, credits and forked_from, and answers short_url, social_url (a page with a preview card), embed_url and fetch_url. What is stored stays readable by anyone with the link; the first share's rights stay. Called without signing in, nothing is stored and those are null. Signed in with no confirmed address, the answer is a confirm_email error whose details carry url.

The program must pass check. One that uses samples, names other outside material, says `use restricted` or is marked private is refused. The text is formatted on the way in, with the same CID; header lines and comments travel in the link. A program with references is also stored written out (expanded_url). Links, licences and embedding: %[1]s/docs/mcp#share. Rights in plain language: %[1]s/authorship."####;

pub const OPEN_DESC: &str = r####"Read the program in a BeatScript share link: its text, its canonical text, its CID, its rights when the site stores it, and whether the CID matches the text. Takes a link that carries its program (%[1]s/#<CID>.<packed> or /c/<CID>.<packed>), a short link (/p/<CID>, /c/<CID>) or a bare CID; the last two are looked up among the stored programs and the examples.

A text whose CID does not match is refused with cid_mismatch, and an unknown CID answers not_found. Comments and header lines are not covered by the CID. Read-only, no sign-in."####;

pub const RENDER_DESC: &str = r####"Render a program to audio, as a URL that streams while it renders. Give exactly one of text, cid (a stored program) or example (a name from list_examples).

A text is stored on the site first, public and CC0-1.0, which needs a signed-in account with a confirmed email address (else auth_required or confirm_email). A stored cid and an example need no sign-in and store nothing. A program that uses samples, names other outside material or says `use restricted` is refused. Answers {cid, stream_url, status_url, seconds, format}. format is opus (the default) or wav to listen to; midi, stems, stems-opus, stems-dry or stems-dry-opus for a DAW (a stems URL answers 202 until the zip is ready).

The program must pass check. One with no end is cut at the server's bar limit. About %[1]d programs an hour per client, and busy or rate_limited answers say how long to wait (retry_after). The formats and what the render plays: https://beatscript.app/docs/mcp#render."####;

pub const RECORD_DESC: &str = r####"Set up a demo recording of a program: links that open the page in record mode (full-screen code with the playing notes lit), its audio, and the recipe that turns them into a video. It captures no video itself: that takes a browser and ffmpeg on the caller's side.

Give exactly one of text, cid or example. As with render, a text is stored on the site, public and CC0-1.0, which needs a signed-in account with a confirmed email address; a stored cid and an example need no sign-in. Answers {cid, seconds, record_url, record_url_manual_clock, audio_url, recipe}; record_url plays for a person to screen-record, record_url_manual_clock is stepped frame by frame by a script. Render's limits apply (about %[1]d programs an hour per client)."####;

pub const EXAMPLES_DESC: &str = r####"The example programs of %[1]s, all CC0-1.0, from a four-line beat to whole tracks: name, title, description, cid, bpm, bars and the url of the source. With name, that program's full text too.

It also lists material to write with: phrasebook true (or a meter, or syllables) gives public-domain lines to sing by id, with their meter and phonemes; themes true (or a key, a role or a composer) gives public-domain melodies and basses as BeatScript bars. With imports true it lists what a `use SOURCE as NAME` line can name. With lexicon true it gives the pronunciations collected so far. Read-only, no sign-in. How to use them: %[1]s/docs/found-phrases.md and %[1]s/docs/forms.md."####;

pub const INSTRUMENTS_DESC: &str = r####"The sounds a program may name: voices (inst=NAME), families of voices, drum kits (kit=NAME) and palettes. An inst= that is not in this answer is a check error with the nearest names. A name that starts with a digit is written as it is: inst=808-bass. Read-only, no sign-in. The 303 voices (acid, acid-square) and the resonator voices, with their knobs: https://beatscript.app/docs/mcp#instruments."####;

pub const MACROS_DESC: &str = r####"The DJ macros a program's `macro` line can fire on a deck, such as `macro riser on A over 8 bars`: for each its id, label, category, family, transition, length, default_bars and needs_net. The table of a version never changes (macro@1 is the default). Macro lines play in listen, render, a browser tab and the Android app alike. Read-only, no sign-in. The fields: https://beatscript.app/docs/mcp#macros."####;

pub const STOP_DESC: &str = r####"Stop what a browser tab at %[1]s is playing; a filter or a mute that its lines held is put back. Reaches every live tab of the token's account, or one by session or device. Needs a bearer token. No tab connected: a no_session error that says how to connect one."####;

pub const MARKS_DESC: &str = r####"The drafts and marks on the token's account, newest first. A draft is a program built in the web editor or the Android app (one per title); a mark is a spot the person marked while listening. Use it to see what they marked to change.

A mark gives the program's cid and title, bar and beat (1-based), section, source and open (a link to the editor at that bar); one made in a browser also has its time, one made on a phone does not. A draft gives cid, title, genre, bpm, key, at and open. Only programs the site stores are here: a private program's marks stay on its device. Needs a bearer token. Read-only. %[1]s/docs/marks.md."####;

pub const DEVICES_DESC: &str = r####"The phones and DJ booths paired with the token's account: id, name, kind (phone or booth), fingerprint, paired, connected, last_seen and state (what it last reported: cid, playing, section, bar). A device's id goes in the device argument of eval, load, get, stop, queue, queue_list and push_private. Devices are paired by the person, with the code %[1]s shows under Mobile. Needs a bearer token. Read-only."####;

pub const QUEUE_DESC: &str = r####"Change the "up next" list of one browser tab at %[1]s: the page plays the next item when the current program ends. Every action changes the tab's list; queue_list reads it. Reached as load reaches a tab (session, device, else the most recently seen signed-in tab). Needs a bearer token.

action is add (items: up to %[2]d a call, %[3]d in the queue), remove, move, clear or skip (play the next item, or the named one, now). An item is {cid} of a stored program or an example, {example} by name, or {url} a share link, with optional bars or minutes to play and a title. It takes finished programs only and composes nothing.

It advances only while someone is listening: it pauses when the tab's audio is suspended, after %[4]d minutes hidden and untouched, or after %[5]d tracks with no interaction, and only a person on the page can resume it. About %[6]d writes a minute. It is gone when the tab closes. Details: %[1]s/docs/mcp#queue."####;

pub const QUEUE_LIST_DESC: &str = r####"What is up next on one browser tab at %[1]s: the queue's items in order (up_next, each with the id that queue's remove, move and skip take), now_playing, position, paused_reason when the queue is paused, and listener, whether someone is there to hear it. Reached as load reaches a tab (session, device, else the most recently seen signed-in tab).

Needs a bearer token. Read-only: the list is changed with queue. No tab connected: a no_session error that says how to connect one. Details: %[1]s/docs/mcp#queue-list."####;

/// The `expand` argument of check.
pub const EXPAND_ARG: &str = "Also give each entry of refs its expansion: the BeatScript the reference is written out as where it stands, and each of a template's parts in resolution its text (default false).";

/// Go's `fmt.Sprintf` for the verbs these templates use: `%[n]s`, `%[n]d`, `%s`, `%d` (args as strings).
pub fn fill(t: &str, args: &[&str]) -> String {
    let mut out = String::new();
    let b = t.as_bytes();
    let (mut i, mut next) = (0, 0);
    while i < b.len() {
        if b[i] == b'%' && i + 1 < b.len() {
            if b[i + 1] == b'%' {
                out.push('%');
                i += 2;
                continue;
            }
            let mut j = i + 1;
            let mut idx = None;
            if b[j] == b'[' {
                let k = t[j..].find(']').map(|k| j + k).unwrap();
                idx = Some(t[j + 1..k].parse::<usize>().unwrap() - 1);
                j = k + 1;
            }
            if matches!(b[j], b's' | b'd') {
                let n = idx.unwrap_or(next);
                out.push_str(args[n]);
                next = n + 1;
                i = j + 1;
                continue;
            }
        }
        let c = t[i..].chars().next().unwrap();
        out.push(c);
        i += c.len_utf8();
    }
    out
}

pub const PUSH_PRIVATE_DESC: &str = r####"Send a program to one of the account's own paired phones or booths, end-to-end encrypted, without storing it. It is for what %[1]s does not keep: covers, programs with local samples, `use restricted`, anything not under a Creative Commons licence.

Give device (an id from devices) and exactly one of text (encrypted here for the device, held in memory only for the call) or sealed (an envelope the caller encrypted for the device's seal_key). It plays on arrival in place of what the device is playing, unless load is true. If the device is not connected nothing is sent or kept. Samples come from the device's own library. Needs a bearer token. How it is sealed, and sets for a booth: %[1]s/docs/mcp#push-private."####;

/// The lexicon harvest (docs/beatscript/lexicon-harvest.md, which quotes it word for word), said once and appended to the
/// description of each tool in `tools::HARVEST_TOOLS`.
pub const LEXICON_DESC: &str = "Lyric words are recorded, to grow the public CC0 pronunciation lexicon: from a program this call stores publicly, each word spelled out as word=/phonemes/ and each word no lexicon knows, with its phonemes and the program's CID. Nothing is recorded when the call stores nothing, and never the program's text or anything about the caller. lexicon in the answer counts them, {harvested, new}.";

/// The `station` tool (radio, docs/beatscript/radio.md): `%[1]s` is the site's origin.
pub const STATION_DESC: &str = r####"What an endless radio station plays at a position. A station is a program with a tempo, a key and a `station { from gen@N GENRE seed=N ... next seed=~ ... forms ... }` block. Stations are endless and deterministic: position N of a station is always the same track, with its own CID, worked out from the text alone.

Answers the station, tracks from n (count of them) and the segue into each next track, every one a program to check, listen to, play or share. retune turns the station's knobs (genre, seed, step, forms, tempo, key, length) and keeps N; locks hold knobs fixed; neighbours lists the stations one notch away; check checks each track. ok:false with diagnostics is an answer, not a tool error. Read-only, nothing is stored, no sign-in. The block, the walk and the knobs: %[1]s/docs/radio.md."####;

/// The `eject` input of `expand`.
pub const EXPAND_EJECT: &str = "Optional: \"line:col\" (1-based) of one reference (a gen@N call, a seed(...), a <cid>.drop, a template(...)): eject it, writing just that one out in place under its `# from: <call> -> <cid>` line, the rest left as they are.";

/// The `roles` input of `genre_template`.
pub const GENRE_TEMPLATE_ROLES: &str = "Optional, with form (docs/beatscript/ext-roles.md): the form's roles, each bound to a source, {\"ROLE\": \"SOURCE\"}: a seed of the seeded generator (gen@8 dubstep seed=54876, gen@8 techno seed=42 section=drop part=bass), a public-domain theme id (ode_to_joy), notes in brackets, a stored program's part or section by CID, a stored set by CID (its tracks in order) or one of its tracks (<cid>.track2), another form (template(passacaglia, ground=gen@8 dubstep seed=54876)) or one section of it (template(cross).both, template(cross).both.arp: where a line goes, the notes its part plays). cross takes a and b, and one part of either alone as a.bass, a.melody, a.harmony; quodlibet a, b, ground and third; passacaglia ground and upper; canon subject and ground, and the numbers delay (beats behind, {\"delay\": \"6\"}) and interval (semitones, {\"interval\": \"7\"}); rondo refrain and episodes; fugue subject and counter; theme-and-variations theme. A seed is fitted to the form's key and tempo and stays an engine call, pinned (see resolution).";

/// The `flip` tool (docs/beatscript/flip.md): a vocal flip, and how to do one well.
pub const FLIP_DESC: &str = r####"Build a track around a vocal: a whole BeatScript program with the beat in the vocal's key and tempo (or a chosen change of speed), arranged around its phrases. By fixed rules, with no AI model. The user provides the vocal; no audio is fetched, separated or stored.

Two ways: phrases or vocal, with key, for the person's own recording named by its hash; without a reuse licence that program is marked private and plays only where the audio is. Or lyrics, one phrase a line, sung by the built-in formant voice: a CC0 program that plays anywhere. style is trap, screwed, house, jersey, drill, phonk, footwork or dubstep; speed is natural, keylock, varispeed or a ratio.

Answers text, bpm, key, camelot, private, sections, warnings (such as a beat key that rubs against the vocal) and check. The same inputs give the same text. guide true answers the guide to choosing a vocal, a style and a speed instead (%[1]s/docs/flip.md, also the resource beatscript://guides/vocal-flips). Read-only, no sign-in."####;
