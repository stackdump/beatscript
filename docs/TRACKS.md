# Tracks: the publisher's audio on beatscript.app

Status: built (crates/beatscript-serve/src/tracks.rs), **off unless `-publisher-key` is set**. Not deployed.

Matt's decisions (2026-12-09):

- Only Matt seeds tracks and collections on beatscript.app, from his Likstatik pipeline. Everyone else gets usage:
  they listen, play, read provenance and fork BeatScript roots into their own programs, as today.
- No public audio upload, anywhere: text goes in, audio stays put.
- Licence states `cc0 < licensed < nfd = unknown`; the worst ancestor wins; an ancestor beatscript.app cannot find is
  `unknown` (nfd for sharing). Licences are checked **at share time only, on this server, from its own stored lineage,
  never from a client's claim**.
- **Publishing is cc0-only for now**: `licensed`, `nfd` and `unknown` are all refused. It is the site's one switch,
  `lineage::licence::PUBLISH_ALLOWS_LICENSED` (`tracks::PUBLISHABLE` follows it), so `licensed` can be allowed later. The Mac (`bin/track share`, djtools) refuses the same
  states first, as a courtesy; the server's refusal is the one that counts.

A program with a generated sample (`ace`) and the take it pins are published by a separate lane, for keys the server grants
the artist role: [ARTISTS.md](ARTISTS.md). It shares this lane's envelope, key format, audio store and caps, under its own
signing domains.

## The write path (one key)

Both steps verify an Ed25519 signature by the one public key in `-publisher-key` (64 hex digits) and refuse every
other key, however well it signs (`403 not_publisher`). With no key the routes answer 404.

0. The leaf is a BeatScript program (a Likstatik leaf always is: `cid:<CID>`, with its `#! root:` / `#! from:` lineage
   lines). It and its program ancestors are stored first through the site's ordinary share path
   (`PUT /api/programs/<cid>`, the same storage gate as anyone's share), so the server's lineage index holds them.
1. `POST /api/publish` with `{"v":1,"key":"<hex>","sig":"<hex>","bundle":"<base64>"}`. `sig` signs
   `beatscript-publish-v1\n` followed by the bundle's exact bytes. The bundle (JSON, `deny_unknown_fields`) holds
   the title, the leaf (`cid:<CID>`), the audio (`sha256`, `bytes`, `mime`), the lineage the page shows (every node
   from the leaf back to its roots, and the edges between them with how each step was made), the notes Matt chose to
   publish and an optional collection. **It carries no licence**: a `licence` field anywhere is refused as an unknown
   field. `signed_at` must be within 10 minutes of the server's clock.
2. `PUT /api/publish/audio/<sha256>` with the audio as the body and `X-Publish-Key`, `X-Publish-Time` and
   `X-Publish-Sig` over `beatscript-publish-audio-v1\n<sha256>\n<time>`. Accepted only for a sha256 that an accepted
   bundle names, at exactly the length it states, when the bytes hash to it and begin as its audio type does. No
   byte is read before the signature and the bundle check pass. Stored at `<data>/tracks/audio/<sha256>`.

### The licence gate

At step 1 the server asks its own effective-licence function for the leaf's CID: `Tracks::effective`, which `routes`
wires to `tracks::licence_from`, which calls `Lineage::effective_licence` (lineage/licence.rs, the site's one
implementation, from feat/licence-states). That is the worst of the leaf's own licence and every ancestor's in the
lineage this site stores; a parent it does not hold is `unknown`, and ACE input audio is an ordinary `#! from:` parent
whose `license=` says its state. Only a state in `PUBLISHABLE` (today `["cc0"]`) passes (`licence_gate`); anything else
is `422 licence_refused`, naming the state, the node that set it and why. Nothing is written on a refusal. A `Tracks`
with no lineage wired in answers `unknown` for everything (`unheld`): it fails closed.

The bundle's lineage decides nothing about the licence: it is what the page shows. It must be exactly the leaf's
ancestry (no extra nodes). Private ancestors travel as `private:<hex>` with no label, no details, no variety and
nothing on the edge into them: anything more is refused (`private_leak`). The page shows them as "private step".

## Read (anyone)

| Path | What |
|---|---|
| `/t/<sha256>` | the track page: audio, licence and why, Matt's notes, the lineage tree. BeatScript nodes link to `/p/<CID>` (replay or fork); ACE nodes show prompt, model and seed |
| `/t/<sha256>.json` | the stored record, the signed envelope in it (anyone with the key can re-verify), live fork count |
| `/t/<sha256>/audio` | the bytes (ranges, immutable caching); `X-Content-License: CC0-1.0` only for cc0 |
| `/c/<name>`, `/c/<name>.json` | a collection (album or set) with Matt's note and each track's notes; the BeatScript album text when every leaf is a program. A name that is a CID stays the program card it always was |
| `/api/tracks` | every track, newest first, with its fork count |

`/c/<name>` pages carry no site-wide CC0 header: each track states its own licence.

## Usage counts

- **Plays and page views** come from the access log the server already writes (no new collection):
  `python3 tools/analytics/analytics.py query tracks` gives per-track page views, plays (each day's distinct
  listeners of the audio, summed) and audio requests.
- **Forks** come from the programs store: `/api/tracks` and `/t/<sha256>.json` count the public programs forked from
  the track's BeatScript steps (the lineage index's `fork_count`).

## Tests

`cargo test -p beatscript-serve --bin beatscript-serve tracks::` (on the Mac or in CI: this test binary needs more
memory than gir has).

- `tracks::tests`: cc0-only and the one switch (licensed, nfd, unknown refused; with licensed allowed it still needs its
  licence recorded); the stored lineage decides (an nfd, a licensed and an unheld leaf refused, nothing written);
  a bundle carrying a licence claim is refused; the real `Lineage::effective_licence` over a store directory gives cc0,
  nfd (an audio parent's `license=nfd`), licensed (a CC-BY program) and unknown (not held), and only cc0 publishes;
  private-step leaks, exact ancestry, the one key (another key, a forged key field, a changed byte), stale signatures,
  the audio step (wrong bytes, not audio, wrong length), the RFC 8032 test vector.
- `tracks::sweep`: every path literal in the server's source, its parameters filled in, gets POST, PUT and PATCH with
  audio bodies (WAV, Ogg, octets, multipart, and with an intruder's signed headers) through the router `main`
  serves. No file under the data directory may then hold the audio. The publisher's two signed steps then store it,
  and it is found in exactly one file: `tracks/audio/<sha256>`.

## Storage and cost

Audio lives on pflow.dev's disk next to the rest of the site data (`<data>/tracks/`). On 2026-12-09 the root volume
had 33 GB free of 77 GB (the site's data is about 1 GB, mostly the render cache). Caps: `-tracks-max-file-mb 200`,
`-tracks-max-mb 10240` (10 GB, then `507 tracks_full`). A five-minute track is about 5-10 MB as Ogg/MP3 and about
50 MB as 16-bit WAV, so 10 GB holds roughly 1,000-2,000 compressed tracks or 200 WAVs.

Cost: **nothing new**: the disk and bandwidth are already paid for. Growing the EBS volume later (gp3, about
$0.08/GB-month, e.g. +50 GB is about $4/month) or moving audio to object storage (S3 about $0.023/GB-month plus about
$0.09/GB egress) are options for Matt; neither is needed now.

## Deploying (Matt's call; not done)

- Generate the key on the Mac (`bin/track share --keygen`, djtools) and pass its public half as
  `-publisher-key <hex>` (or leave it unset: publishing stays off).
  On pflow.dev put it in the service's env file as `BEATSCRIPT_PUBLISHER_KEY=<hex>`
  (`~/.env-services/beatscript`, a link to `btw-bitwrap`), not on the command line: `deploy/deploy.sh` rewrites the
  `~/services` CMD from a fixed template on every deploy, so an added flag would be dropped by the next one. The caps
  read the same way (`BEATSCRIPT_TRACKS_MAX_FILE_MB`, `BEATSCRIPT_TRACKS_MAX_MB`, `BEATSCRIPT_TRACKS` for the
  directory); unset, they are 200, 10240 and `<data>/tracks`.
- nginx: the beatscript.app vhost sets `client_max_body_size 64k` server-wide, so two locations need their own
  limit, and nothing else changes:
  - `location = /api/publish`: `1m`, the server's own bundle cap (`MAX_BUNDLE`). A bundle with a long lineage passes
    64 KB, and nginx would answer 413 before the server saw it.
  - `location /api/publish/audio/`: `200m` (`-tracks-max-file-mb`), with `proxy_request_buffering off` so the body
    streams to the server (which reads no byte before the signature check) instead of spooling to nginx's temp
    files, and send/read timeouts long enough for a slow upload.
