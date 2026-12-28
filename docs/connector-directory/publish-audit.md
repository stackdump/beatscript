# What can publish, before and after

Every MCP tool and HTTP route of beatscript-serve that stores something at a public address or serves something from one, read on 2026-12-28 at `37c188d`
(before) and on the branch `feat/confirmed-publish` (after). "Confirmed" is a signed-in account with a confirmed email address.

The check is a type. `gate::write_program` and `gate::write_twin`, the only writers of a program, take an `accounts::Publisher`, and only
`Accounts::publisher` makes one for a caller. `tests/storage_gate.rs` tests each row for a caller who is signed out, signed in without a confirmed address, and
confirmed.

| path | before | after |
|---|---|---|
| MCP `generate`; `POST /api/generate` | stored for anyone | stored for a confirmed caller; anyone else gets the text, CID and a self-contained link, nothing stored |
| MCP `render`, `record` with a text | stored for anyone | confirmed; else `auth_required` or `confirm_email` |
| MCP `render`, `record` of an example | the example was stored as a program | nothing is stored; open to anyone |
| MCP `render`, `record` of a stored CID | nothing stored, but lyric words recorded | nothing stored, nothing recorded; open to anyone |
| MCP `share` | stored for any signed-in key | confirmed; signed out: a self-contained link; unconfirmed: `confirm_email` with that link |
| MCP `artifact`, `embed` with `store` | stored for any signed-in key | confirmed |
| `PUT /api/programs/<cid>` | stored for anyone | confirmed |
| `PUT /api/shares/<cid>` (site, phone) | stored for any signed-in key or paired phone | confirmed |
| `GET`, `HEAD /api/render/<cid>.<packed>` (audio, MIDI, stems) | stored for anyone, by opening a link | a program already stored: anyone; else confirmed, and a cookie only from the site's own pages |
| `/c/<cid>.<packed>`, its `.jsonld`, `/card/<cid>.<packed>` | the link's program drawn as a public page and image, the image kept | not stored here: the site's general page and image, nothing of the program, nothing kept |
| a stored program's expansion and BeatScript 2 twin | written with whatever stored the program | the same proof as the program |
| playlists shared by link | any signed-in key | confirmed, to share or to add to a shared list; making a list private again and taking items off is open to its owner |
| lyric words (`diagnostics/lexicon-harvest.jsonl`) | from any program already on the site, whoever called | only from a program this call stored |
| feeds, sitemap, search index, open-data dumps | list stored programs | the same; they store nothing a caller sends |
| tracks (`/api/publish`) | the operator's key | the same |
| feedback, Android beta sign-up, drafts, marks, hub sessions, `push_private` | private | the same |
| `migrate-rename` | the operator's command line | the same; the one caller of `Publisher::operator` |

Paths left that publish without a confirmed account: none found.

Programs stored before the rule stay where they are.
