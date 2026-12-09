# Albums

An album is a set with a title, an artist and notes. It plays its tracks in order, and it records where each track comes from.

```text
#! beatscript 2
#! license: CC0-1.0
album "First Light" by "BeatScript examples" {
  note "Three public examples, from four lines to a whole track."
  play z4EBG9jCXhR8sXzrqXeyyqFsnSwiLFrxQ54eKDSRYLUcomN1pVB "Four lines: where everyone starts."
  play z4EBG9j5LXjJxN143goCkza24Du9EPE6RvgjzRPPvM8dmEdaRAD "One acid line and a filter that opens over sixteen bars."
  play z4EBG9j5MMozvDkT1gTck6ZKTsqXctuNA25bzD86dkhc6buYuuB "A whole trance track, said once with lets and defs."
}
```

That is `examples/beatscript/album-first-light.beatscript`: three CC0 examples of beatscript.app (first-beat, acid-line,
trance-138), pinned by CID.

- **`album "TITLE" [by "ARTIST"] { ... }`** is a `set` block with a head. Everything a set holds, an album holds: `play`
  lines (a saved program by name or CID, or a generator call), `next`, and `mix N bars with ...` between two tracks.
- **`note "..."`** as the album's first line is the album's note.
- **A string at the end of a `play` or `next` line** is that track's note. A set's tracks may carry one too.
- A track's **title** is its own name, the one it was saved under. The album does not rename it.

## What is in the CID

The title, the artist, the notes, the tracks and their order are all in the album's CID. Change any of them and you have a new
version of the album, with its own CID and date. Point it at the old one with `#! forked-from: <old CID>` and the lineage
shows the history, the way it does for any program.

This is a different call from a program's `#! name:`, which is a comment and not in the CID. A program's name labels music
whose identity is its notes. An album's words are part of the work: the selection, the order and the notes are what its
maker chose and wrote. If the notes were left out of the CID, two versions with different notes would share one CID, the
store would keep only the first, and an edit to a note would leave no dated version behind.

A `set`'s CID does not change: a set without notes prints exactly as before, and the tests pin it. An album with the
same tracks as a set is a different program from that set, because its head is in its text.

## How it plays

An album plays as its set does: one timeline, each track starting on the bar where the one before it ends. There is no gap
by default. A `mix` overlaps two tracks, as in a set. `eval` and `load` play an album in order, and `check` reports each
track's start and length.

If a track pinned by CID is **not on this host**, the album plays on without it. A warning names the track by its number
and short CID, and a `mix` beside it is left out. The CID still pins the track, so the album is the same album everywhere.
A name that matches no saved program is still an error, because check can know that one is wrong. A missing track is
still an error in a plain `set`, as it always was.

## Provenance

`check` gives an album an `album` object: its title, artist and note, its own header claims (`#! forked-from:`,
`#! license:`, `#! author:`), and for each track:

| field | what it is | how it is known |
|---|---|---|
| `cid` | the exact version | derived: it is the CID of the track's text |
| `title`, `note` | its name where it is saved, and the album's note on it | record, and the album's own text |
| `start`, `bars` | where it plays on the album's timeline | derived |
| `made` | `generator` (with its call and generator version), else `unknown` | derived; a host with a record says more |
| `license` | its licence, and `how`: `record`, `derived`, `claim` or `unknown` | the host's record; else CC0 for a generator call (derived: the seeded generator's output is CC0); else the track's own `#! license:` line |
| `sources` | samples (with the rights their lines say), spoken samples (the voice), calls, borrowed and vendored programs | derived from the track's text |
| `claims` | the track's own header lines: `name`, `author`, `license`, `forked-from`, `generator`, `visibility` | claims: said, not checked |

Each fact says how it is known. A fact is **derived** from the text, a **record** is what the host has on file (the store's
licence and visibility), and a **claim** is what a header line says about itself. Anything nothing says is `unknown`. It is
never guessed, and a licence is never assumed to be CC0 (a generator call's is derived, not assumed). An author field or a signature is a claim about who holds a key. It
is not proof of who wrote the notes.

The page and the JSON-LD of a stored album add what the store records of each track (its author, the model a composed
track names, when it was stored, what it was forked from), and from those who made it: `model` (the store recorded the
model that composed it), `mixed` (a fork of a model's program that no model composed), `person` (an author or a credit:
a claim) or `unknown`. They mark each item as a record or a claim, in the same words. In the JSON-LD the album is a
schema.org `MusicAlbum` (`byArtist`, `numTracks`, `track` as an ordered `ItemList`), and each track carries its facts
as `provenance` and, where PROV has the term, `prov:wasDerivedFrom` (forked from), `prov:wasAttributedTo` (an author:
a claim) and `prov:wasGeneratedBy` (the generator and its call); the album's own `#! forked-from:` is `prov:wasRevisionOf`.
The page's cover is each track's waveform from its render on the site, in order; a track with no render draws nothing.

### Licences

An album's `#! license:` covers the album's own text: its selection, order and notes. It never overrides a track's licence.
`check` lists every track's licence once (`licenses`), says `mixed_licenses` when there is more than one, and shows
`unknown` where a licence is not known. A mix of licences is never shown as CC0.

## Private tracks and booth masters

The server stores only Creative Commons programs. An album is **public** when every track is on the host, is a program whose
licence is known and is Creative Commons, and uses nothing restricted. Otherwise `check` says, as a note:

```text
this album is private: it plays here and on your own devices, and is not stored or shared publicly: track 4 is private
```

The reasons name tracks by number, never by title, so a private track's name never leaves the machine in a diagnostic. The
store refuses a private album with the same reasons. On beatscript.app a private track is never found, so the album there
reports that track as not here and refuses to store the album.

**A track that is not a BeatScript program** (a Booth master recorded live, or one built on third-party stems) goes in by the
CID of its bytes, with `play file <CID> "Title"`. That line is on the `feat/set-file` branch, made for the BeatScript app's
Player and not yet merged. An album that holds a file is private by the rule above: its file title is in the album text,
so the album text stays on the owner's devices. Only the BeatScript app's Player and the booth play a file. Every other
host skips it with a warning. A file's own provenance (the program CID it was rendered from, the stems it was built on)
lives in the booth's record of that file, never in a public text.

## Two other spellings (not taken)

1. **`set "TITLE" by "ARTIST" { ... }`**: no new keyword, since an album is a set. It was not taken because it reads less
   plainly, and "album" is the word for the thing.
2. **Header lines and comments**: `#! album: TITLE`, `#! artist: NAME`, the album note as a `#` comment above `set {`, and each
   track's note as a comment above its `play`. Nothing in the grammar would change, but none of it would be in the CID. An
   edited note would be the same album, and only the first version's notes would be kept. That loses the history the
   album is for.

## What other hosts need (not changed here)

- **Booth (the Android app)**: an album page already exists for its private mixtapes (JSON in `~/booth/mixtapes`). To
  read and write an album as BeatScript, it needs to print `album "..." by "..." { note ...  play <cid> "note" }` from the
  mixtape, using `play file <CID>` for masters once `feat/set-file` lands, and to read the `album` object of `check`. It
  draws the cover from the tracks' waveforms, as it does now. The text stays on the device: such an album is private.
- **The BeatScript app (Android)**: plays an album as it plays a set (djlive compiles it), and its Player plays the `file`
  tracks. It needs an album view, the same one the share page has.
- **djhost's live store** (`live_store.rs`) can implement `Snippets::license` from its saved files' `#! license:` and
  `#! visibility:` lines, so `check` on the booth reports a record and not a claim.
