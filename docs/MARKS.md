# Drafts and marks: the listening prototyper's library, on the account

Design lens: project-datum `principle:beatscript-listening-prototyper`. Build a few **drafts**, listen to them for a
long stretch (phone, car, a browser tab), and **mark** the spots to change. The web editor and the Android app keep
the same library, and the account carries it between them (Web and Android are a pair). The phone's own store is
described in beatscript-app `docs/marks.md`.

- A **draft** is a program you built: played or evaluated from the editor. One draft per program title (the newest
  version); an untitled program is one draft per CID. At most 40, newest first.
- A **mark** is one spot you marked while listening (the heart, "Mark this"): a program CID and a position in it. At
  most 500, newest first. Opening a mark opens its program in the editor at that bar.

Ontology: `bs:Draft`, `bs:Mark` (beatscript.app/ontology/). JSON-LD: the views carry `@type` `bs:Draft` / `bs:Mark`.

## Rules

- **Only Creative Commons programs reach the server.** A draft or a mark is stored only when its CID names an example
  or a program the server already stores and its storage gate admits (the same check as a playlist item). Anything
  else comes back in `skipped` (code `not_stored`, `license`, ...) and stays on the device. A private or sealed program
  is never stored, so its drafts and marks never leave the device. Marks and drafts carry CIDs, positions and the
  program's own title only, never program text.
- **The account's own, private.** Every route is for the signed-in account (the site cookie, a `btw_` token, or a
  paired phone's signed request, exactly as `/api/playlists`). Nothing is shared or listed publicly.
- **No timeline leaves the phone.** A phone sends a mark as `{cid, bar, beat, ref, section?}` only: no wall time, no
  `via`, no title, no source. `ref` is an opaque name the phone makes of its own record (a salted hash), so a sync is
  idempotent without saying when or where anything was marked. The time and the controller stay on the phone. The
  pairing report's `listen_marks` carries `{cid, bar, beat, section?}`.
- **Idempotent.** A mark is named by `(cid, bar, beat, ref)` from a phone, `(cid, bar, beat, at)` from the web;
  sending it again changes nothing. A draft is named by
  `(cid, at)`; a newer draft of the same title (or, untitled, the same CID) replaces the older one, an older one is
  ignored, whatever order they arrive in.
- **Offline first.** Each device's own store is its source of truth. Sync pushes what the device has and pulls what
  changed since its cursor; nothing waits on the network.

## Fields

A mark:

| field     | type   | |
|-----------|--------|-|
| `id`      | string | the server's: `mk_` + 16 hex of sha256(`beatscript-mark-v2\n<cid>\n<bar>\n<beat*100 rounded>\n<ref>`), or with `-v1` and `<at>` for a mark with no `ref` |
| `cid`     | string | the program's CID |
| `title`   | string | its `#! name:`, else empty (optional, at most 120 characters) |
| `bar`     | int    | 1-based bar, as the header shows it (1 up to 100000) |
| `beat`    | number | 1-based beat in the bar, to a hundredth (1.0 up to 4.99) |
| `ref`     | string | a phone's mark: its opaque name, 16 to 64 lowercase hex (then `at` and `via` are absent) |
| `at`      | int    | a web mark: wall time of the mark, ms since the Unix epoch |
| `source`  | string | what sounded: `render`, `stream`, `engine` or `radio` (default `engine`) |
| `via`     | string | a web mark: who asked: `car`, `phone`, `watch`, `web` or `other` |
| `section` | string | the arrangement section that played (optional, at most 80 characters) |

A draft:

| field   | type   | |
|---------|--------|-|
| `id`    | string | `dr_` + 16 hex of sha256(`beatscript-draft-v1\n<cid>\n<at>`) |
| `cid`   | string | the program's CID |
| `title` | string | its `#! name:`, else `untitled <short cid>` (at most 120 characters) |
| `genre` | string | optional |
| `bpm`   | number | optional |
| `key`   | string | optional |
| `at`    | int    | wall time of the build, ms since the Unix epoch |

The server adds `seq` (when it last changed, the cursor's unit) to each record it answers.

## Routes

All JSON, `Cache-Control: no-store`, errors as `/api/playlists`: `{"error":{"code","message","retry_after"?}}`.

```text
GET    /api/marks[?cid=<cid>]        {account, marks:[…newest first], cursor}
POST   /api/marks                    {marks:[mark…]}           -> {stored, marks:[stored…], skipped:[…], cursor}
DELETE /api/marks/{id}               -> {deleted, cursor}
GET    /api/drafts                   {account, drafts:[…newest first], cursor}
POST   /api/drafts                   {drafts:[draft…]}         -> {stored, drafts:[stored…], skipped:[…], cursor}
DELETE /api/drafts/{id}              -> {deleted, cursor}
POST   /api/marks/sync               the two-way sync, below
```

`skipped` is `[{cid, code, message}]`: a refusal of one item, never of the request, so one record can never stop a
device's sync. An item that does not read as a record (a missing field, a bar of 0, a time before 2020) is skipped
with code `bad_item` (and the item itself, to tell which); a label (title, section, genre, key) is never a reason:
it is made one line and cut to its length. Only a body that is not a sync at all is a 400.

Marking a public program the site does not store yet stores it first (from the editor: the same as streaming it, CC0,
with a note saying so), because a mark is deliberate; a draft never stores its program.

### `POST /api/marks/sync`

One round trip for a device: push its new marks and drafts and its removals, pull everything that changed since its
cursor.

```json
{
  "since": "41",
  "marks": [ {"cid": "z…", "bar": 33, "beat": 3.25, "ref": "3f9c…(32 hex)", "section": "drop"} ],
  "drafts": [ {"cid": "z…", "title": "night drive", "at": 1795980000000} ],
  "removed": {
    "marks":  [ {"cid": "z…", "bar": 9, "beat": 1.0, "ref": "3f9c…"} ],
    "drafts": [ {"cid": "z…", "at": 1795960000000} ]
  }
}
```

Every key is optional (`{}` is a pull of everything). A removal names a record by its fields, or by `{"id": "mk_…"}`.
The answer:

```json
{
  "account": "ed25519:…",
  "cursor": "57",
  "reset": false,
  "marks": [ …marks added or changed after `since`, newest first ],
  "drafts": [ …drafts added or changed after `since`, newest first ],
  "removed": { "marks": [ {"id","cid","bar","beat","ref" or "at"} ], "drafts": [ {"id","cid","at"} ] },
  "skipped": [ {"cid": "z…", "code": "not_stored", "message": "…"} ]
}
```

- The pushes are applied first, so the answer includes the device's own new records, and the account's copy of every
  record sent: a draft older than the account's version of its title answers with that version (apply them
  idempotently).
- The answer names its `account`. A device's library belongs to the account it syncs with: signed in as another, it
  starts over (what reached the first account goes from the device; what never left the device joins the new one).
- `cursor` is opaque (a decimal string today). Keep it and send it back as `since` next time. A missing, malformed or
  future `since` is a full listing.
- `reset: true`: the server no longer remembers removals as far back as `since`, so `marks` and `drafts` are the whole
  library. Replace the synced part of the local copy with them (records that were never accepted, the skipped and the
  private ones, stay).
- Removals are remembered (the last 1000), so a device that was offline learns of them.
- Marks are listed newest first in the order they reached the account (a phone's mark has no time). Older clients
  that sent `at` and `via` are still read; their marks keep both.

## The editor at a mark

Opening a mark loads its program (from the device's own copy, else `GET /api/programs/<cid>`) and puts the caret on
the lines that sound at that bar. The web page takes it as `/?cid=<cid>#bar=<bar>`; the phone's Marks page does the
same in its editor (`BeatscriptModel.openMark`).

## MCP

The `marks` tool (signed in, read-only) lists the account's marks and drafts with their program CIDs, newest first,
so an assistant composing with you can see what you marked: `{marks:[…], drafts:[…]}`; `cid` narrows the marks to one
program, `limit` caps each list (default 50).

## Storage

`<data>/listen/<key>.json`, one file per account, written atomically as `<data>/playlists/` is (the same key: the
account's hash, so the name does not say whose it is). Deleting an account's library is deleting that file.

## The pairing report's `listen_marks`

A paired phone's `POST /api/device/report` (the site's SessionState, which `get` reads) carries its newest 20 public
marks as `listen_marks`, each `{cid, bar, beat, section?}` (Android 0.3.50+; 0.3.48 and 0.3.49 sent the whole local
record). `marks` in that report is the runtime's (what is firing: active lines, flashes, ramps), as a
web page reports it, so the listening marks have a name of their own. A report from Android 0.3.48, which sent them as
an array under `marks`, is read the same way: an array there is moved to `listen_marks`. A private report keeps
neither.
