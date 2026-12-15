# Artists: publishing generated takes on beatscript.app

Status: built (`crates/beatscript-serve/src/artists.rs`), **off unless the server grants an artist** (`-artists <file>`,
default `<data>/artists.json`). Not deployed.

A program with a generated sample (`sample NAME from ace ...`, [ext-ace.md](beatscript/ext-ace.md)) is private. It must say
`use restricted`, the share path never stores it, and its audio never leaves the booth that made it. **That rule is unchanged
for everyone.** This document describes the one exception: an *artist* the server's own config names may publish a take.
A published take is the program text, the take's audio and a receipt that says how the take was made, released under CC0.

## The grant

An artist is an allowlist entry in a JSON file on the server. It is never in this repository:

```json
{"artists": [
  {"slug": "likstatik", "name": "Likstatik", "roles": ["artist"],
   "keys": ["ed25519:<64 hex: the artist's public key>"],
   "about": "One or two plain sentences for the page.",
   "same_as": ["https://example.org/elsewhere"],
   "logo": "/path/on/the/server/logo.svg"}
]}
```

- `keys` are signing identities written the way accounts are (`ed25519:<hex>`, the same `uid` the site's sign-in gives an
  Ed25519 account). An artist's key is a plain Ed25519 key pair. The server keeps only the public half and never signs for
  anyone. The same key format and envelope sign the publisher's tracks ([TRACKS.md](TRACKS.md)).
- Only an entry whose `roles` include `artist` can publish. An entry without the role is listed nowhere.
- To grant another artist, add a key and a slug and restart the service. No UI is needed. To revoke, remove the key: that
  artist's takes stay published until their records are removed from `<tracks>/artists/`.
- A config that does not parse (a bad key, a key granted twice, a bad slug) grants no one. The lane fails closed and the
  server logs why.
- `logo` is optional. Without it, `/a/<slug>/logo.svg` is a plain black-and-white wordmark of the name.

An example is in [`deploy/artists.example.json`](../deploy/artists.example.json).

## Publishing a take

The take is the file the program's `ace` line pins (`pin="sha256:..."`). Pin the file you mean to publish: if the take is
mastered, pin the mastered file. The booth then plays exactly what the page plays.

0. **Draft** (optional; anyone may call it, and nothing is stored or signed): `POST /api/artist/draft` with
   `{"program", "audio": {"sha256", "bytes", "mime", "seconds"}, "artist", "title", "model_rev"}`. The server compiles the
   program, finds the `ace` sample the sha256 is pinned in, and answers with the unsigned bundle. The bundle holds the
   canonical text, the CID and the receipt read off the line.
1. **Sign and publish**: complete the bundle with `signed_at` (unix seconds) and anything the line cannot say: the model
   revision, what the take measured (`measured.key`, `measured.bpm`), how it was mastered (`master`), and a `note`. Then
   sign `beatscript-artist-publish-v1\n` + the bundle's exact bytes with the artist's key, and
   `POST /api/artist/publish` `{"v": 1, "key": "<hex>", "sig": "<hex>", "bundle": "<base64>"}`.
2. **The audio**: `PUT /api/artist/audio/<sha256>` with the bytes, `X-Publish-Key`, `X-Publish-Time` (unix seconds) and
   `X-Publish-Sig` over `beatscript-artist-audio-v1\n<sha256>\n<time>`. No byte is read before the signature and the bundle
   check pass. The bytes must hash to the sha256, be exactly `audio.bytes` long and begin as `audio.mime` does. They are stored
   content-addressed at `<tracks>/audio/<sha256>`, the same place and under the same caps as the publisher's tracks.

The domains differ from the publisher's (`beatscript-publish-v1`), so a signature made for one lane is no good in the other.

### What the server checks (step 1)

| check | refusal |
|---|---|
| the envelope's key is granted the artist role | `403 not_artist` (however well another key signs) |
| the signature verifies over the domain and the bundle's bytes | `401 bad_signature` |
| `signed_at` is within 10 minutes of the server's clock | `401 stale_signature` |
| `bundle.artist` is the slug the key is granted to | `403 wrong_artist` |
| `licence` is `cc0` (the site stores only Creative Commons material; CC0 only for now) | `422 licence_refused` |
| the program checks, is sent as its canonical text and is the CID it says | `422 bad_program`, `not_canonical`, `cid_mismatch` |
| it has a generated sample (otherwise share it the ordinary way) | `422 no_ace` |
| the receipt names one of its `ace` samples, and that line's `pin=` is the audio's sha256 | `422 receipt_mismatch`, `pin_mismatch` |
| the receipt's request hash, mode, source, caption and seed are the line's, and so is every param the line says (`strength`, `steps`, `shift`, `crop`, `voice`, `gate`) | `422 receipt_mismatch` |
| where the line leaves a param to the worker, the receipt's value is one the line could have said | `400 bad_receipt` |
| a source program this site holds is CC0 here (one it does not hold rests on the artist's declaration) | `422 source_licence` |
| the bundle has no field the format does not have | `400 bad_bundle` |

Nothing is written on a refusal. A newer bundle for the same take (a later `signed_at`) replaces the record. The same
envelope sent again is answered `200` and changes nothing.

## The receipt

```json
{"sample": "t01", "request": "<the line's request hash>", "mode": "remix",
 "source": {"program": "z4EB..."}, "caption": "dark acid techno, minor key, ...",
 "seed": 2088584737, "strength": 0.5, "steps": 8, "shift": 1.0, "crop": [0, 420],
 "voice": "none", "gate": "key+tempo", "model_rev": "<the worker's model revision>",
 "round": 0, "take": 0, "take_seed": 2088584737,
 "measured": {"key": "A minor", "bpm": 143.6}, "master": "<how it was mastered, if it was>"}
```

Everything in it except `model_rev`, `measured` and `master` is either said by the program's `ace` line, which the server
checks, or is the worker's default where the line says nothing. `round`, `take` and `take_seed` say which take was kept: a
gate that passes no take in a round makes another, and the kept take's seed is `seed + takes * round + take`. The server
checks that arithmetic against the line. With the program text and the receipt, anyone can run the
same call on a booth of their own.

## Reading

| Path | What |
|---|---|
| `/a/<slug>` | the artist page: name, logo, every published take with its player, receipt, program text and lineage links |
| `/a/<slug>.json`, `/a/<slug>.jsonld` | the same as data, and as JSON-LD (schema.org `MusicGroup` with its `track`s) |
| `/a/<slug>/<sha256>`, `.json` | one take, and its stored record with the signed envelope (anyone can re-verify it against the key) |
| `/a/<slug>/<sha256>/audio` | the take's bytes (ranges, immutable caching, `X-Content-License: CC0-1.0`) |
| `/a/<slug>/logo.svg` | the logo, or the wordmark |
| `/api/artists` | every artist and their takes |
| `/p/<CID>` | for a published take's program, a `303` to its take (the programs store never holds it: it says `use restricted`) |

Each take's JSON-LD is a `MusicRecording` with `byArtist`, `contentUrl`, `sha256`, `license` (CC0), `datePublished` and
`duration`. Its `isBasedOn` holds the program (`SoftwareSourceCode`, at its program IRI `https://beatscript.app/p/<CID>`, with
its text) and, when the take was made from a stored program, that program. The receipt is in `additionalProperty`.

**Playback.** The web page and phones play the take's audio, because they cannot run ACE-Step. The program's `ace` line still
checks everywhere and still says `` `ace` needs the desktop booth `` anywhere but the desktop booth: on the booth it is the
recipe to make the take again, and everywhere else the take is what plays.

## MCP

`publish_artist` is listed only where the server grants an artist. `action: "draft"` is for a caller signed in as a granted
artist (`ed25519:<hex>` account). `action: "publish"` takes the `envelope` the artist signed. Any other caller is refused
with `not_artist`, a message that says programs with a generated sample stay private. The audio is still PUT over HTTP.

## Tests

`cargo test -p beatscript-serve --bin beatscript-serve artists::` covers:

- the grant: role, duplicate keys, bad keys, no grant means the lane is off;
- a stranger's key is refused at both steps, and nothing is written;
- an artist's take is accepted, stored, listed, and its page and JSON-LD render;
- a tampered receipt (seed, caption, strength, mode, source, request, sample), a field added to the receipt, and a bundle
  changed after signing are all refused;
- audio that is not the pinned file, bytes that do not hash to it, the wrong length, another artist's key and stale headers
  are all refused;
- the source-licence gate;
- a program with a generated sample is still `restricted` to the share path's checker and does not check without
  `use restricted`;
- pinned CIDs: a program from before generated samples and the fixture program keep theirs.

The route sweep (`tracks::sweep`) sends audio to every path in the server's source, these included, and still finds it
nowhere but where a signed step put it.
