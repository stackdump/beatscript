# Feedback: a bug, a request or anything else, from the page, the app or an assistant

Status: built 2026-12-01. Code: `crates/beatscript-serve/src/feedback.rs` (server, admin, tests in `feedback/tests.rs`),
the `feedback` and `feedback_inbox` tools in `src/mcp/tools.rs`, the page's panel in `site/web/js/feedback.js` and
`feedback-model.js` (tests: `site/test/feedback-unit.mjs`, `feedback-browser.mjs`), the Android app's Feedback row
(`beatscript-app`, network build only).

## The rule

**Signing is optional and automatic.** A person who has an identity sends feedback signed, with no extra step. A person
with none can still send it, unsigned. The record says which (`signed`, `proof`, `key_id`), the owner's list shows it, and
unsigned feedback is limited more tightly.

| `proof` | meaning | who gets it |
|---|---|---|
| `signature` | the key signed this exact text: kind, program CID, time and the text's SHA-256 (`message()`), and the server checked it | the page, when the browser holds its Ed25519 key (no prompt) |
| `session` | signed in, but nothing signed this text: the server knows the account from the cookie, an account token, an OAuth connection or a paired phone's request signature | the page of a wallet account, the MCP tool, the Android app when paired |
| `none` | no identity | stored unsigned, `signed: false`, no key id |

`signed` is true for the first two. The server never holds a key and never signs for anyone: `session` is its say-so about
who was authenticated, and the owner's list names the difference. A `sig` that does not verify is refused (`bad_signature`),
not quietly turned into an unsigned message, and a signed submission cannot be replayed.

## Routes and tools

| | |
|---|---|
| `POST /api/feedback` | `{kind: bug\|request\|other, text, cid?, page?, app_version?, client?: web\|android\|mcp\|other, sig?: {type: ed25519\|eth, address, signature, ts}}`. 201 `{ok, id, signed, proof, key_id, received, message}`. Same-site browsers and apps only (cross-site is 403). |
| `GET\|POST /api/admin/feedback` | the admin token. `GET ?status=&kind=&signed=true\|false&since=<id>&limit=` lists, `?id=` gets one; `POST {action: list\|get\|status\|delete\|purge, ...}`. |
| MCP `feedback` | submit; open to everyone; a signed-in caller's key id is attached. |
| MCP `feedback_inbox` | the owner's list, get, status, delete, purge. Exists only when an owner is named: `-feedback-owners uid,uid` (else `-beta-owners`; env `BEATSCRIPT_FEEDBACK_OWNERS`). |

The message a key signs (plain ASCII, five lines; the server rebuilds it from the fields as stored):

```
beatscript.app feedback v1
kind: bug
cid: <cid, or ->
ts: <unix seconds, within 10 minutes of the server's clock>
text-sha256: <hex sha256 of the cleaned text>
```

The cleaned text is CRLF as LF, control characters dropped (newline and tab kept), trimmed; 1 to 4000 characters.

## Storage

One JSON file per submission in `<data>/feedback/` (directory 0700, files 0600): never in `programs/`, never CC0, never
served except to the owner. The record: `id, received, kind, text, client, signed, proof, status` and, when given,
`key_id, cid, page, app_version`. **No IP address, user agent or cookie is stored.** The limiter keys on a hash of the
address with a salt that exists only in memory, so the hash is neither stored nor stable across a restart. Kept 365 days,
then erased at the next start and by `purge`. At most 5000 are kept.

## Limits

Signed: 10 an hour per key id. Unsigned: 3 an hour per hashed address and 100 a day in all. Anyone: 30 an hour per hashed address.

## Notifying the owner

The server pushes nothing (it has no channel to the owner). valoper runs `bin/beatscript-feedback check` on a timer: it reads
`/api/admin/feedback?since=<last seen>` over ssh, publishes each new one on the valoper bus and sends one notice.
`bin/beatscript-feedback list` is the terminal view.
