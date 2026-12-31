# beatscript.app on Rust: beatscript-serve replaces the Go btwsite server

Goal (Matt, 2026-11-19/20): beatscript.app runs entirely on Rust, for streaming performance. Playlists were
designed to live in beatscript-serve from the start. This document is the plan of record. It takes over from the survey on
beats-bitwrap-io branch `docs/rust-server-playlists` (`docs/RUST-SERVER.md` there); that survey's benchmarks and its
§10 on playlists are carried here as §9, and this document updates the inventory against Go `main` as of 2026-11-20 (f1862c4:
render r2 and `v=`, same-as/diff, parity) plus `feat/docs-html` (the rendered docs, still on its branch).

Status, 2026-12-05: **BeatScript has no LLM compose.** The model compose route (`POST /api/compose`, `POST /api/device/compose`),
its Gemini client, limits, spend cap, kill switch and fixture model, the `/api/admin/compose` and `/api/admin/stats` endpoints, and the
signed capability grant that gated compose (`caps.rs`, `/api/auth/grant`, `/.well-known/btw-capabilities.json`) are removed.
Programs come from the seeded generator (`POST /api/generate`, the wasm, the MCP `generate` tool) and from assistants over MCP.
The compose rows below are the port's history.

Status, 2026-11-20 (late): **every route group is ported (P1-P7) on branch `feat/btwserve-full`**: static, docs,
examples, render, info/site/assetlinks/instruments/context, programs, check/fmt/share/open/qr, auth, shares and
cards, pairing/devices/sessions/queue, compose/admin, MCP. `proxy::go_owned` is empty: beatscript-serve answers everything
itself, and `-fallback` is kept only as an escape hatch. The contract suite (`bench/contract-all.sh`) runs every
group against Go with beatscript-serve alone (no fallback). The browser smoke test (`site/test/smoke.mjs --server`) gives
the same result on beatscript-serve as on Go. Nothing is deployed and nginx is unchanged. The cutover kit is
`crates/beatscript-serve/deploy/` (§6).

## 1. Architecture

```
                 nginx (pflow.dev, beatscript.app + btw.bitwrap.io vhosts)
                         │  every location → upstream btw_front
                         ▼
   beatscript-serve :18098 (Rust, axum 0.8 + hyper 1 on tokio, one process)
   ├── owned routes ──► served here: render (engine in-process), static, docs, examples, [later groups]
   └── everything else ─► -fallback http://127.0.0.1:18097 ─► Go btwsite (as it is today)
                         ▲
   shared -data dir: programs/  render/  session.secret  tokens.json  devices.json  site.json  …
```

- **One crate, `crates/beatscript-serve`** in this private repo (it links `beatscript-api`, `djlive`, `djhost`, `djengine`). The
  renderer is the `beatscript` CLI's own `render.rs`, included by path, so the CLI and the server cannot drift. Before the cutover it
  should become `beatscript`'s library target (`[lib]`, `pub mod render`), a one-line change.
- **HTTP**: axum 0.8 + hyper 1 (`http1`, `title_case_headers`) on tokio. Every answer goes through one header
  layer (`site_headers`) that adds Go's security headers, CSP, `publicRead` CORS and license `Link`s, then sorts the
  headers by name as Go writes them. Answers from the Go fallback pass through unchanged.
- **Go's semantics, ported where they show on the wire**: `http.ServeContent` (`content.rs`: `If-Match`,
  `If-None-Match` → 304, `Range`/`If-Range`, multipart ranges, 416, HEAD), ServeMux's redirects (unclean path → 307
  to its clean form, `/docs` → `/docs/`), net/http's chunking rule (a body a handler writes without a length gets
  `Content-Length` up to 2048 bytes and `Transfer-Encoding: chunked` past that: `go_body`), encoding/json's
  `<>&` escaping and float formatting (`go_json`, `go_num`), `http.Error`'s text answers.
- **Render** (from `plan/rust-render-server` + `val/render-cutover-877941d9`): the engine on a pool of
  `-render-workers` threads (earliest deadline first, `sched.rs`), WAV written straight to the cache file and Opus
  encoded in-process (libopus 1.3.1 transpiled, `unsafe-libopus`, pure-Rust Ogg), singleflight on a growing
  `.rs.part` file with followers reading from byte 0, the render stops when its last follower leaves, cache hits
  served from a memory map, LRU by size, redacted access log.
- **The strangler is inside beatscript-serve** (`proxy.rs`), not in nginx. `proxy::go_owned` lists the Go mux's
  patterns that beatscript-serve does not serve yet. Everything under `/api/` that beatscript-serve does not own goes to Go, so a
  route Go adds later is never answered here as a static 404. Moving a route group to Rust is a code change plus a
  contract run, with no nginx edit. Rollback for the whole server is one line in nginx (the upstream).

Why the fallback lives in beatscript-serve rather than in per-route nginx locations: the static site is Go's catch-all
(`/`). Once static moves, which is phase 1, nginx would need an explicit location for every remaining Go route,
and a missed one would be silently answered by Rust's 404. With `-fallback`, nginx keeps one target, and the list
of Go routes lives in code next to the test that checks it. The cost is one loopback hop for unmoved routes
(sub-millisecond; SSE and render streams pass through unbuffered).

## 2. Inventory of the Go server and where each piece stands

Legend: **done** = on `feat/btwserve-phase1`, contract-tested against Go · **branch** = built in Rust on another
branch, not merged · **missing** = still Go's (reaches Go through `-fallback`) · **differs** = on purpose, see §5.

| area | routes / behaviour (Go package) | Rust status |
|---|---|---|
| static site | `/` and `/p` (index.html with the generic card meta), every file under `-web` incl. engine wasm, `/privacy/`, `/delete-account/`, dotted segments 404, content ETag, `no-cache`, Range, 304 (server/handlers.go `handleStatic`, card `InjectGeneric`) | **done**: 86/86 cases identical |
| mux behaviour | unclean path → 307, `/docs` → `/docs/`, 405 JSON with `Allow` from the catch-all | **done** |
| docs (raw) | `/llms.txt`, `/llms-full.txt`, `/docs/BEATSCRIPT.md`, `/docs/cheatsheet.md` (file, else the engine's), `/docs/api.md` (docs/docs.go) | **done**: identical; cheat-sheet fallback is `beatscript_api::cheatsheet()` in-process (Go asks a `btwd` child, the CLI's old name) |
| docs (HTML) | `/docs/`, `/docs/cheatsheet`, `/docs/language`, `/docs/api`, `/docs/assets/docs.{css,js}` (docs/html.go, **feat/docs-html**, goldmark) | **done**: byte-identical on the three shipped documents (pulldown-cmark events written out as goldmark writes them) |
| examples | `GET /api/examples`, `/examples/<name>.beatscript` (index.json order, checked at start) | **done**: 18/18 identical |
| health | `GET /healthz` | **done** (prototype) |
| render | `GET/HEAD /api/render/<cid>[.<packed>]?format=opus\|wav&sr=&v=` (and `&master=off`: without the auto master), r2 cache names, ETag with version, 429 busy / rate limits, singleflight, 10 min wall, LRU (server/render.go) | **done**: WAV byte-identical (streamed, cached, Range, HEAD) · **differs**: Opus is its own render version `r2rs` |
| render status | `GET /api/render/<cid>/status` (URLs carry `v=`) | **done** · **differs**: the Opus URL says `v=r2rs` |
| render limits | `-render-concurrency`, `-render-ip-hour`, `-render-max-bars/-seconds`, `-render-cache-mb`, `.part` sweep | **done** (render-cutover branch, merged here); plus `-render-workers` EDF pool and `-render-admit-lag-ms` |
| site identity | `/api/info`, `/.well-known/btw-site`, `/.well-known/assetlinks.json`, `site.json` | missing (stateless; P2) |
| instruments | `GET /api/instruments` (check-ip-min limiter) | missing (`beatscript_api::instruments_json` ready; P2) |
| linked data | `/context/v1.jsonld`, `/context.jsonld`, `/context` (+ OPTIONS) (ld/) | missing (static bytes; P2) |
| programs read | `GET /api/programs/<cid>[.beatscript]` (ETag, examples first) | missing (`Store::get` exists; P2) |
| checker | `POST /api/check` incl. **same_as / diff** (`beatscript-api` `same.rs`, `diff.rs`, on main), `/api/fmt`, `/api/share`, `/api/open` (`btwd` children, 10 s, per-address budget) | missing (P3; needs the check budget, SEC-2) |
| QR | `POST /api/qr` (go-qrcode, level L) | missing (P3) |
| programs write | `PUT /api/programs/<cid>` (put-ip-hour, store-max-mb, first meta wins, link(2)) | partial: `put_canonical` for `<cid>.<packed>` renders; route missing (P3) |
| auth | `GET /api/auth/challenge`, `POST login/logout`, `GET me`, `POST/DELETE token`; cookie `btw_session` (HMAC, `session.secret`), `tokens.json` (sha256), EIP-191 + ed25519, nonces in memory (auth/) | missing (P4) · **branch**: cookie, bearer and `BtwDevice` *verification* in `feat/btwserve-playlists` |
| shares | `PUT /api/shares/<cid>` (cookie, bearer or `BtwDevice`), share-hour | **branch** `feat/btwserve-cards` (`cards.rs`): contract group `cards`, identical |
| cards | `/p/<cid>`, `/c/<cid>[.<packed>][.jsonld]`, `/card/<cid>.png`, `.square.png`, `/card/default.png`, `/card/go.js`, PNG LRU 256 MiB (card/, 2 300 lines, gg + Go Mono) | **branch** `feat/btwserve-cards`: pages, JSON-LD, headers byte-identical (the page's packed link is Go's own flate bytes, `cards/goflate.rs`) · **differs**: PNG bytes (tiny-skia + ab_glyph; perceptual, mean diff <= 0.053/255 measured, threshold 0.15) |
| pairing | `GET /pair`, `POST /api/pair`, `GET /api/pair/<id>`, `POST /api/pair/claim` (signed claims `btw-pair/1`/`/2`, single use, ±2 min), `devices.json` (server/pair.go) | **done** (P6, `src/hub.rs`, `hub/pair.rs`): contract group `hub`; the pairing QR PNG byte-identical to go-qrcode + image/png + compress/flate (`hub/qr.rs`, `cards::goflate`) |
| devices | `GET/DELETE /api/devices[/<id>]`, `POST /api/devices/<id>/push`, `GET/DELETE /api/device`, `GET /api/device/events` (SSE), `POST /api/device/report`, `/reply` | **done** (P6); `/api/device/compose` removed with compose |
| sessions | `POST /api/session`, `GET /api/session/<id>/events` (SSE), `report`, `reply`; the hub (128 MiB report budget, 40 streams per address) | **done** (P6, `hub/state.rs`): SSE framing identical; `-sse-ping-ms` (beatscript-serve) sets the 20 s ping |
| compose | `POST /api/compose` (signed in), a hosted model, repair rounds, limits, daily spend cap, kill switch, JSONL log | ported (P7), then **removed** 2026-12-05: BeatScript has no LLM compose |
| admin | `GET`/`POST /api/admin/beta`, `/api/admin/feedback` (`BEATSCRIPT_ADMIN_TOKEN`); `/api/admin/compose`, `/api/admin/stats` went with compose | **done** |
| MCP | `POST /mcp` (+ landing GET), streamable HTTP, 15 tools: compose, check (same_as), fmt, eval, load, get, share, open, render, record, list_examples, instruments, stop, devices, queue (beats-bitwrap-io **feat/mcp-up-next**, not yet on main); two limiters; `tools/list` pinned by `btwsite/testdata/mcp/tools-list.json` (mcpsrv/) | missing (P7, with the hub) |
| up-next queue | MCP `queue` (add/remove/move/clear/skip), `queue_list` and `get`'s `up_next`; page side `GET /api/session/<id>/queue`, `POST /api/session/<id>/queue/next {reason, presence}`, SSE `event: queue`; `presence` in every report. Per hub session, in memory, gone with the session. Server-decided presence rules: pause at a track boundary on `audio_suspended`, `idle_hidden` (`-queue-idle-minutes` 30), `max_auto_advance` (`-queue-max-auto` 8), `no_listener_report`; sticky until an interaction newer than the pause. Caps `-queue-max-items` 50, `-queue-max-per-add` 20, 256 KiB link text, `-queue-writes-min` 30. Never composes, renders or runs background work (server/queue.go, mcpsrv/queue.go, btwsite/DESIGN.md "Up next") | **done** (P6): `queueState` rules ported with Go's queue_test.go; MCP reaches it through `hub::mcp_api` (`mcp::hubapi::HubApi`) |
| playlists | `/api/playlists*` (new; Go has none) | **branch** `feat/btwserve-playlists` (60fb7fb), on Go's account files, read-only |
| cross-cutting | security headers + CSP, `publicRead` CORS, license headers, client IP (`X-Real-IP` behind loopback, IPv6 /64), recoverer (panic → 500 JSON) | **done**, except the recoverer: a panicking handler drops the connection in Rust (§5) |
| access log | JSONL `access-YYYYMMDD.jsonl`, HMAC'd addresses, 30 days, 100 MiB/day | **done** for Rust-served routes (render-cutover); proxied requests are logged by Go only |
| config / env | every flag also `BEATSCRIPT_<NAME>` (`BTW_<NAME>` before the rename, still read after it); `BEATSCRIPT_SESSION_SECRET`, `BEATSCRIPT_ADMIN_TOKEN`, `-public-url`, `-alt-origins`, `-legacy-hosts`, `-moved-to`, `-site-id` | same convention; beatscript-serve reads the shared env file. `-alt-origins`/`-legacy-hosts`/`-moved-to` arrive with P2/P4 |
| data dirs | `programs/`, `render/`, `log/`, `cards/`, `session.secret`, `tokens.json`, `devices.json`, `site.json` | (`spend/`, `log/compose-*.jsonl`, `cap-signing.key` are left from compose and no longer written); see §4 |
| webhooks | none: btwsite is deployed by `btwsite/deploy/deploy.sh` from its own checkout (`~/Workspace/btw-bitwrap-io`), not by the main-push webhook | beatscript-serve ships as a built binary as the CLI did (§6) |
| metrics | no metrics endpoint; the access log and the render status route are what there is | unchanged; `/healthz` is the probe |

## 3. Contract tests: the same requests to both servers

`crates/beatscript-serve/bench/contract.py` sends each case to Go and to beatscript-serve over a raw socket and compares the
status line and the whole header block as written (order, case, values; `Date` and `Connection` ignored), plus the
body by SHA-256. A multipart boundary, which is random on both sides, is replaced before the comparison. A
difference fails the run unless it is an accepted one (§5), and an accepted difference is checked exactly. For
example, the status JSON must equal Go's once `v=r2rs` is undone, Content-Length included.

```
contract.py --go 127.0.0.1:28097 --rs 127.0.0.1:28098 --web btwsite/web --examples btwsite/examples \
            [--groups static,docs,examples,fallback,render] [--render-limit 3] [--out report.json]
```

- **static**: every file under `-web` (GET), the page routes, directories, HEAD, all methods on `/`, dot segments,
  traversal, Range / multi-range / If-None-Match / If-Range / If-Match, CORS preflight.
- **docs**: all 11 routes plus misses (`/docs`, `/docs/nope`, `/docs/assets/`), HEAD, POST, 304, CORS, Range.
- **examples**: the list, every example file, the misses and wrong methods.
- **fallback**: Go routes asked of beatscript-serve (info, instruments, check, fmt, programs, MCP, pair, card, context,
  SSE, preflights): the answer must be Go's own.
- **render**: per example, WAV at 44.1 and 48 kHz, streamed cold, then cached, then a Range and a HEAD, all
  byte-identical, plus the status JSON. Opus is reported: Go's size, beatscript-serve's size, and whether beatscript-serve's streamed
  and cached Opus are the same bytes.

`bench/parity.py` (from the render-cutover branch) is the deeper render diff: the whole store plus examples, ten
Range and conditional variants, refusals, limits (429), decoded-PCM SNR for Opus, and a `shadow` mode against the live
Go cache. Each later phase adds its group to `contract.py` and reuses the Go tests' fixtures:
`btwsite/testdata/pair/vectors{,-v2}.json` (P4/P6), `btwsite/testdata/mcp/tools-list.json` (P7, byte for byte),
`btwsite/testdata/compose/*.json` as the fake model (P7), `btwsite/testdata/cards/golden.json` (P5, perceptual).

**Result on the ops host, 2026-11-20** (Go = `origin/main` f1862c4 merged with `feat/docs-html` 9c0daeb, with `btwd` and
ffmpeg 8; beatscript-serve = this branch; same `-web`, `-examples`, `-docs`, separate data dirs):

| group | cases | identical | accepted | failed |
|---|---|---|---|---|
| static | 86 | 86 | 0 | 0 |
| docs | 63 | 63 | 0 | 0 |
| examples | 18 | 18 | 0 | 0 |
| fallback | 18 | 18 | 0 | 0 |
| render (all 8 examples, `--render-limit 8`) | 80 | 64 | 16 | 0 |
| **total** | **265** | **249** | **16** | **0** |

Every WAV case is identical: 8 programs × 2 rates × (streamed cold, cached, Range, HEAD). The 16 accepted render
cases are 8 status answers (the Opus URL says `v=r2rs`, and they are exact otherwise) and 8 Opus reports. In all eight,
beatscript-serve's streamed and cached Opus are the same bytes, and its Opus is about 20% smaller than Go's (for example
1.36 MB against 1.72 MB for the same program). The run takes about ten minutes, nearly all of it rendering.

## 4. Data compatibility: same files, no migration

Both processes run with the same `-data` and the same env file. Nothing is migrated, and rollback never has to
convert anything.

- `programs/<cid>.json`: read by both, in Go's shape. beatscript-serve writes one
  only for a signed-in account with a confirmed email address ([EMAIL-CONFIRMATION.md](EMAIL-CONFIRMATION.md)), with link(2) so a race stores
  once. First meta wins in both.
- `render/`: shared. WAV is `<cid>.<sr>.r2.wav` + `.meta` in both (same bytes, so either serves the other's file).
  beatscript-serve's Opus is `<cid>.<sr>.r2rs.opus`. Go's start-up sweep (`(?:r\d+\.)?`) neither counts nor deletes those, and
  beatscript-serve does not count Go's `r2.opus`. Parts are `*.rs.part` (Rust) and `*.part` (Go). Go deletes every `.part`
  at start, which can fail a Rust render in flight (it is retried). That stops when Go no longer renders. Two LRUs
  over the shared WAV files means the smaller cap wins. Accepted while both render.
- `log/`: **give beatscript-serve its own directory during the split** (`-log-dir data/log-rs`). Both write
  `access-YYYYMMDD.jsonl` with buffered appends, and two processes appending to one file can interleave lines.
  Proxied requests are logged by Go only, so nothing is counted twice.
- `session.secret`, `tokens.json`, `devices.json`, `site.json`: read-only for beatscript-serve until the group that writes them
  moves (P4/P6). They are re-read on size/mtime change (the playlists branch already does this).
- `cards/`, `spend/`, `compose.off`: Go's until P5/P7, then the same files.
- `playlists/`: beatscript-serve's alone (new).

## 5. Accepted differences (each is checked by the contract test, not waived)

1. **Opus bytes.** Go pipes 44.1 kHz PCM through ffmpeg (resample to 48 kHz, system libopus). beatscript-serve renders at
   48 kHz and encodes with libopus 1.3.1 in-process. The two cannot be byte-identical, so beatscript-serve's Opus is its own
   render version `r2rs`: its own file name, its own ETag (`"<cid>-<sr>-r2rs-opus"`), and `v=r2rs` in the status URL.
   No (CID, format, version) ever has two byte streams. beatscript-serve's Opus is deterministic (fixed Ogg serial from the
   CID; streamed == cached == a second render). An `If-Range` carrying a Go Opus ETag fails safe to a full answer.
   At the render cutover, set `RENDER_VERSION` in `site/web/js/api.js` and `api.RenderVersion` to a value that
   distinguishes Opus (or give the page a per-format version), so browser-cached Go Opus at `?v=r2` is not mixed with
   Rust Opus under one URL. If byte-identical Opus with Go were ever required, the only route is ffmpeg as a child
   again, which this plan rejects.
2. **Panics.** Go's recoverer answers 500 JSON. A panic in an axum handler drops the connection. Render jobs already
   catch engine panics (41b7286). Add `tower_http::catch_panic` with Go's body before P3.
3. **Access-log address.** beatscript-serve hashes the client (`X-Real-IP`), where Go hashes the TCP peer (always 127.0.0.1
   behind nginx), and it never logs a packed program.
4. **The HTML docs renderer** is proven byte-identical on the three documents the site serves, not on arbitrary
   markdown. A doc that uses a construct the writer has not met (footnotes, task lists, raw HTML inside a list item)
   may differ, and the docs group of the contract test is the gate for every docs change.

## 6. Cutover and rollback

The kit was `crates/btwserve/deploy/` (since replaced by `deploy/deploy.sh`); every step is one command of `deploy/cutover.sh` run on the ops host (it acts on
pflow.dev over ssh). The first plan used port 18098, but that port is taken on pflow.dev (open-ontologies, behind
ontology.pflow.xyz), so beatscript-serve listens on **127.0.0.1:18099**. That port was checked free on pflow.dev and is
claimed by no console manifest.

1. Build: `BEATSCRIPT_PKG=beatscript-serve scripts/build-linux.sh` (cross-compiled with cargo-zigbuild for glibc 2.39 on the build host, Mac or Linux, no docker) → `dist/beatscript-serve-linux-x86_64`. Run on
   the ops host it builds on the Mac over ssh and copies the binary back: the ops host only orchestrates.
2. `cutover.sh preflight`: read-only checks (port, binary, env file, both /healthz, `nginx -t`).
3. `cutover.sh install`: copies the binary to `btwsite/bin/btwserve`, adds the `btw-rust` entry to `~/services`
   (backup first; the command runs under a `systemd-run --user --scope` with MemoryHigh 1.5G / MemoryMax 2G, using the
   same env file as Go through `~/.env-services/btw-rust` → `btw-bitwrap`), starts it and checks `/healthz` on :18099.
   `deploy/btw-rust.service` is the systemd user unit alternative (use one or the other). `deploy/console-app-btw-rust.yaml`
   is the draft console manifest.
4. `cutover.sh prep-nginx` (one time, no traffic change): writes `/etc/nginx/conf.d/btw-front.conf`
   (`upstream btw_front { server 127.0.0.1:18097; keepalive 16; }`) and makes every `proxy_pass http://127.0.0.1:18097;`
   in `beatscript.app` and `btw.bitwrap.io` into `proxy_pass http://btw_front;`. Each location keeps its own settings.
   It runs `nginx -t` and restores the vhosts if that fails, then reloads and commits in the private sites-available repo.
5. `cutover.sh flip`: the upstream goes to `127.0.0.1:18099`, then `nginx -t` and a reload. It refuses if beatscript-serve is
   not healthy.
6. **Rollback: `cutover.sh rollback`**. The upstream goes back to :18097, then `nginx -t`, a reload, and
   `~/services restart btw-bitwrap`, so Go re-reads `tokens.json` and `devices.json` (it reads them only at start)
   after beatscript-serve wrote them.

Go stays installed and running, idle (no traffic), for rollback. Both servers use the same `data/`, so there is
nothing to migrate either way. beatscript-serve's access log is `data/log-rs`. Watch for a day: `/healthz`, 5xx in
`data/log-rs`, render status, compose spend.

## 7. Next phases (proposed order)

Each phase moves one group into beatscript-serve's owned set (`proxy::go_owned` loses its paths), adds its contract group,
and ships with no nginx change.

1. **P2, read-only public routes**: `/api/info`, `/.well-known/btw-site`, `/.well-known/assetlinks.json`,
   `/api/instruments`, `GET /api/programs/<cid>[.beatscript]`, `/context*`. Stateless, in-process, cheap. They bring
   `site.json` and the `-alt-origins` / `-legacy-hosts` / `-moved-to` flags.
2. **Merge `feat/btwserve-playlists`** here (additive: `/api/playlists*` added to the owned set ahead of the
   `/api/` fallback). It is the first Rust-only route.
3. **P3, the checker and store writes**: `POST /api/check` (with `same_as` / diff), `/api/fmt`, `/api/share`,
   `/api/open`, `/api/qr`, `PUT /api/programs/<cid>`. First the untrusted-check budget (SEC-2: a step/time budget in
   `djlive::compile::check_with`, or a `beatscript` child for link text until then) and the per-address checker budget.
   Removes a fork+exec per request, the biggest latency of these routes today.
4. **P4, auth**: challenge + login together (in-memory nonces), logout, me, tokens. Port the SEC-1 tests first.
   beatscript-serve then owns `session.secret` and `tokens.json` writes.
5. **P5, shares and cards**: `PUT /api/shares`, `/p/<cid>`, `/c/*`, `/card/*` (tiny-skia + ab_glyph + Go Mono,
   perceptual parity against `btwsite/testdata/cards/golden.json`).
6. **P6 + P7 together, the hub**: sessions (with the up-next queue and its presence rules), pairing, devices (SSE), then MCP (`rmcp`, `tools/list` byte for byte)
   and admin (the compose module's store and beta/feedback routes; the model compose it once held is gone). They share the in-memory hub, so
   they move in one release.
7. **P8, retire Go** (in progress 2026-11-22: beats-bitwrap-io branch `retire-go-server` removes the Go server and
   its deploy steps; on pflow.dev `deploy.sh retire-go` stops `btw-bitwrap` and drops its `~/services` entry, and
   `cutover.sh rollback` then refuses): `-fallback` is removed, `btw-bitwrap` stops, and then delete `cmd/btwsite`,
   `internal/btwsite/**` (about 15 500 lines plus tests) and the Go-only testdata harnesses in beats-bitwrap-io. `btwd`
   is no longer deployed (its code lives on in beatscript-serve), and so go `btwsite/deploy/deploy.sh`'s btwd/ffmpeg steps
   and the ffmpeg dependency on pflow.dev for btwsite. `btwsite/web`, the examples and the testdata fixtures stay
   public in beats-bitwrap-io. The console manifest `site/deploy/console-app-btw-bitwrap.yaml` is replaced by a
   `btw-rust` one.

8. **P9, x402 paid compose** (dropped 2026-12-05 with LLM compose; kept as a record of the proposal). Anyone can buy access to
   build a track with an HTTP 402 / x402 payment (the public x402 spec) instead of signing in or holding a `compose`
   capability grant. `/api/compose` (and an MCP generate/compose path, if any) answers 402 with x402 payment
   requirements: price, asset, network, `payTo`. The client retries with an `X-PAYMENT` header, and the server
   verifies it (or uses a facilitator) before calling the model. A paid build lets the buyer choose the track's
   license (an SPDX id from an allowed list), stored with the program's rights instead of the CC0-1.0 default.

   Decided: the price is about $0.10 per build, and the build is guaranteed valid. The buyer pays for a program that
   passes `check`. The server retries the model and runs the deterministic fixer until it gets a valid file, and
   settles the payment only after that. If it cannot produce a valid program it does not settle, so the buyer is not
   charged. Failed attempts are still kept and stored, as always, but are not billed.

   Open questions:
   - Whether a non-CC0 paid track is still public-stored or private by default.
   - Which networks and assets are accepted, and whether to use a facilitator or verify directly.
   - Refunds or idempotency on a retried `X-PAYMENT`, and per-payer rate limits.
   - How it interacts with the signed capability grant (`btwserve-oauth` is building it now): a payment can mint a
     short-lived single-build grant.

Efficiency work that is independent of the order (from the earlier survey, §9 there): system libopus behind a
feature (SIMD), one render feeding both formats, pre-render on store, Range on a growing file, engine profiling.

## 8. Related branches (merge order)

- `plan/rust-render-server` (41b7286) ⊂ `val/render-cutover-877941d9` (38a600f, parity.py, EDF pool, zero-copy hits,
  redacted log; its run ended unfinished, and its worktree still holds an uncommitted README edit and, in
  beats-bitwrap-io, uncommitted deploy drafts: `btwsite/deploy/RENDER-CUTOVER.md`, `btw-rust.service`, nginx
  upstream) ⊂ **`feat/btwserve-phase1`** (this work, with `origin/main` merged: render-levels r2, same-as/diff,
  parity).
- `feat/btwserve-playlists` (60fb7fb) branches from 41b7286: merge it into `feat/btwserve-phase1` after this lands
  (expect conflicts only in `main.rs`'s router and config).
- beats-bitwrap-io: `feat/docs-html` is what beatscript-serve's `/docs/*` HTML matches. `feat/btw-pattern-sugar` touches the
  language, not the server: regenerate `BEATSCRIPT.md` (then `BTW.md`) / the cheat-sheet and re-run the docs group when it lands.

## 9. From the beats-bitwrap-io survey: benchmark and playlists

Carried over on 2026-11-30 from beats-bitwrap-io branch `docs/rust-server-playlists` (`docs/RUST-SERVER.md`, its §8
and §10), so the only copy no longer sits on an unmerged branch of a retired server. The text is as written on
2026-11-19/20: `btwserve` is today's `beatscript-serve` (`crates/beatscript-serve/`, playlists in
`crates/beatscript-serve/src/playlists/`), and paths under `crates/btwserve/` or in djrust-vevr-se are where the
code lived before it moved to this repository. Statements about what is deployed or not applied are as of then.

### 9.1 Benchmark (render route, cold, one request at a time)

Full tables and method: `crates/btwserve/README.md` in djrust-vevr-se. In short, Opus (the default format):

| where | program | TTFB Go → Rust | total Go → Rust | CPU Go → Rust | peak RSS Go → Rust |
|---|---|---|---|---|---|
| valoper, i7-4790 (median of 3) | dubstep 116.6 s | 486 → **219 ms** | 8.20 → 8.96 s | 9.9 → 10.6 s | 168 → **111 MB** |
| | trance 111.3 s | 696 → **457 ms** | 12.04 → 11.58 s | 13.1 → 13.2 s | 196 → **148 MB** |
| pflow.dev, live Go route (n = 1 each, ±20% box noise) | trance ×2 | 841/850 → 781/782 ms | 17.5/16.5 → 18.3/19.4 s | 20.6/19.3 → 21.4/22.8 s | 191 → **137 MB** |
| | dubstep ×2 | 507/482 → 351/412 ms | 12.6/12.6 → 14.6/16.8 s | 15.5/15.9 → 17.5/18.5 s | 165 → **100 MB** |

WAV is a wash on time and CPU: the bytes are the same, and the engine is the cost. In-process Opus brings the
first byte 7–55% sooner and uses 25–40% less memory, with no children. On the 2-vCPU host it costs ~4–16% more
CPU and up to ~30% more wall time. The first prototype encoded on the engine thread and was ~20% slower in total.
Moving the encoder to its own thread brought it level on the 8-thread box.

### 9.2 Playlists (`/api/playlists/*`): a new route that started in Rust

Playlists are a new feature, not a port: the Go server has no such route, so it is built in btwserve first
(`crates/btwserve/src/playlists/`, branch `feat/btwserve-playlists` of djrust-vevr-se) and the Go server is not
changed. A user composes a run of tracks on the phone and opens them on the desktop or the web, or the other way
round. **These routes are live only once nginx sends `/api/playlists/` to btwserve** (the block is below). Until then
the Go server answers 404 there, and the page keeps every playlist in the browser and says so.

#### Data model

```text
Playlist { id: "pl_<16 base64url>", owner: <account uid>, name: 1..80 chars, items: [Item], created, updated (RFC 3339 UTC),
           visibility: private | link | public, share_token?: 22 base64url (128 bits), version: 32 hex }
Item     { id: 8..40 base64url, cid: <program CID>, title?: ≤120, added_at, note?: ≤500 }
```

- An item names a program by **CID** and never copies its text. The program is the public CC0
  `<data>/programs/<cid>.json` the Go server stores; a client opens it with `GET /api/programs/<cid>`. A client puts a
  program in the store before adding it to a list (the page does `PUT /api/programs/<cid>`, which needs an account with a confirmed email
  address, as sharing the list does). A private program
  (`#! visibility: private`, restricted sounds, assets) is never sent, so it cannot go into a list.
- **Order matters, and the same CID may appear more than once**, so each item has its own `id`. Move and remove name
  the item, and the merge matches on it. A client may choose the ids, so a list made offline keeps its item ids on the
  server.
- `version` = the first 128 bits of sha256 over the canonical JSON of `{id, name, visibility, share, items}`: the
  content, not the timestamps. Two copies with the same version are the same list. It is the `ETag`.
- `visibility`: `private` (the default; no link works), `link` (the share token opens it read-only), `public` (the
  same as `link` today; reserved for a listing that does not exist).

#### Auth: the Go server's account, verified in Rust

No second account system. btwserve checks the same three credentials the Go server accepts, **against the Go
server's own files** in the shared `-data` directory. btwserve issues nothing:

| credential | issued by Go | btwserve reads | check |
|---|---|---|---|
| cookie `btw_session` | `POST /api/auth/login` (a signed challenge) | `BTW_SESSION_SECRET` (env, as Go), else `<data>/session.secret` (hex, 0600) | `b64url(payload).b64url(HMAC-SHA256(key, "btw-session-v1\n" ‖ payload))`, payload `{"u","e"}`, `e` not passed, `u` a valid uid |
| `Authorization: Bearer btw_…` | `POST /api/auth/token` | `<data>/tokens.json` | `hex(sha256(token))` is a record's `hash` |
| `Authorization: BtwDevice <device>.<ts>.<sig>` | `POST /api/pair/claim` (the phone's QR pairing) | `<data>/devices.json` (public keys), `<data>/site.json` | Ed25519 over the `btw-pair/2 request` text (site id), else `btw-pair/1` under each accepted host; ts within ±2 min; each signature used once |

What is shared, and how:

- **The cookie key is a shared secret, read-only for btwserve.** The Go server makes `session.secret` on its first
  start. btwserve never makes one. Without it (and without `BTW_SESSION_SECRET`) every playlist route answers
  `503 unavailable`, so a misconfigured btwserve cannot sign everybody out by making a key of its own. Both
  processes run with the same `-data` directory and the same env file (`~/.env-services/btw-bitwrap`), so a
  `BTW_SESSION_SECRET` set there reaches both. Rotating the key signs everybody out of both at once.
- **tokens.json and devices.json are shared state, read-only for btwserve.** They are re-read when their size or
  mtime changes (Go replaces them by rename), so a token revoked on Go, or a phone unpaired, is refused by btwserve
  on its next request. A cookie cannot be revoked in Go either: it is good until its `e` (7 days).
- **Nothing secret is logged.** btwserve logs no request headers, cookies, tokens or bodies. Account files are named
  by a hash of the uid. The share-link lookup's path holds the token, so its nginx block turns the access log off.
- Accepted hosts (Go's `acceptedHosts()`): the `-public-url` host, `-alt-origins`, `-legacy-hosts` (empty
  since 2026-12-05: beatscript.app is the only host, so a phone paired under the site's retired host pairs again).
- Ed25519 is checked with `verify_strict` (it refuses small-order keys and non-canonical signatures). Go's
  `ed25519.Verify` is more lenient. An honest phone's signature passes both.
- Parity with Go is pinned by tests, not by reading: a cookie minted by Go's `makeCookieValue` checks in Rust byte for
  byte, `btwsite/testdata/pair/vectors{,-v2}.json` verify in Rust, and `crates/btwserve/bench/playlists_go_session.py`
  runs both servers on one data dir. It signs in on Go, then uses the cookie and a minted token on btwserve, revokes
  the token on Go, and expects 401 from btwserve. It passed on 2026-11-19.

#### Same-origin and CSRF (as Go's `crossSite`, the 2026-10-09 audit conventions)

- Every route except the share link refuses a request a browser started from another site: an `Origin` that is not
  the request's own host or one of the accepted hosts (`null` included), or, with no Origin,
  `Sec-Fetch-Site: cross-site|same-site` → `403 cross_site`. curl, the phone and the desktop app send neither and pass.
- A write with a body must be `Content-Type: application/json` (415 otherwise). A cross-site form cannot send that
  without a CORS preflight, and btwserve answers no preflight for these routes.
- No CORS on account routes. The share link answers `Access-Control-Allow-Origin: *` without credentials (the cookie is
  never read there) and `Referrer-Policy: no-referrer`.
- Every answer is `Cache-Control: no-store`, `Vary: Cookie, Authorization`, with the site's security headers (CSP,
  nosniff, `X-Frame-Options: DENY`, HSTS) from btwserve's shared header layer.
- btwserve binds `127.0.0.1:18098`. It needs no ufw rule (pflow.dev host ops, 2026-10-09: app ports are loopback-only,
  behind nginx).

#### Endpoints (JSON; errors are Go's `{"error":{"code","message","retry_after"?}}`)

| method and path | body | answer |
|---|---|---|
| `GET /api/playlists` | | `{account, playlists:[Playlist + count, share_url?], limits}` |
| `POST /api/playlists` | `{name, items?, visibility?}` | 201, the playlist, `Location`, `ETag` |
| `GET /api/playlists/{id}` | | the playlist; `If-None-Match` → 304 |
| `PUT /api/playlists/{id}` | `{name, items, visibility?}` (the whole list: what sync sends) | the playlist |
| `PATCH /api/playlists/{id}` | `{name?, visibility?}` | the playlist |
| `DELETE /api/playlists/{id}` | | `{deleted: id}` |
| `POST /api/playlists/{id}/items` | `{cid, title?, note?, id?, position?}` | the playlist |
| `DELETE /api/playlists/{id}/items/{item}` | | the playlist |
| `POST /api/playlists/{id}/items/{item}/move` | `{to: index}` | the playlist |
| `POST /api/playlists/{id}/share` | `{rotate?: true}` | the playlist, `visibility: link`, `share_token`, `share_url` |
| `DELETE /api/playlists/{id}/share` | | the playlist, `visibility: private`, no token |
| `GET /api/playlists/p/{token}` | | `{name, count, items:[{cid, title?}]}`: read-only, anonymous |

- **Optimistic concurrency.** Every write takes `If-Match: "<version>"` (or `*`). It is optional, and the web page
  and the apps always send it. A stale one is `409 conflict`, with the server's copy as `playlist` and its `ETag`.
- **Ownership.** One account's playlists are one file, and every lookup is inside the caller's file. Another
  account's id is `404 not_found`, the same answer as an id that never existed.
- **The share link** shows the list's name and its items' CIDs and titles. It never shows the owner, the account's
  other lists, notes, item ids or the playlist id. A token is 128 random bits. "New link" (`rotate`) ends the old one,
  and "stop sharing" ends it. The page's link is `https://beatscript.app/#playlist=<token>`: the token is in the
  fragment, so it is not sent with the page request.
- **Limits** (flags, per account unless said): 100 playlists (`-playlists-max`), 500 items each
  (`-playlists-max-items`), 512 KiB account file (`-playlists-account-kb`; 413 `too_large`), 256 MiB over every
  account (`-playlists-total-mb`; 507 `storage_full`), 60 writes/min (`-playlists-writes-min`), 300 requests/min
  (`-playlists-requests-min`, and twice that per address), 120 link lookups/min per address
  (`-playlists-resolve-min`). Over a rate is 429 with `Retry-After`. Request bodies are capped at the account-file size.

#### Storage: one JSON file per account

`<data>/playlists/<hex(sha256("btw-playlists-v1\n" ‖ uid))[:32]>.json` (0600), written to a temp file, fsynced, renamed,
directory fsynced. Why not SQLite:

- Every operation is "read or replace one account's playlists", which is one small file (≤ 512 KiB).
- The Go server keeps its state the same way (`tokens.json`, `devices.json`, `programs/*.json`), so both servers'
  data is backed up, inspected and restored alike.
- Deleting an account's playlists (`/delete-account`) is deleting one file.
- No C dependency: rusqlite bundles SQLite's C, and btwserve builds without a C toolchain.

What a database would add is concurrency across processes and queries across accounts, and neither is needed. Only
btwserve writes these files. Writes for one account are serialised by a per-account lock. The one cross-account
lookup (share token → playlist) is an in-memory index rebuilt from the files at start. A file that does not parse
is reported and left alone, never overwritten.

Back up `<data>/playlists/` with the rest of `-data`. The privacy page and `/delete-account` will need a line about
playlists (today they cover programs, tokens and devices).

#### The client contract (web, Android, desktop)

The web page implements it in `btwsite/web/js/playlists-store.js` (the store and the sync) and `playlists.js` (the
panel), on branch `feat/playlists`. The Android app (beatscript-app, `se.vevr.djandroid`) and the desktop app follow
the same rules:

1. **Offline first.** Keep the lists locally. Every edit is local first and sent later. A list made signed out has no
   owner. The first account that signs in on that device adopts it and sends it (`POST` with its items and the item
   ids made locally).
2. **Sync** on sign-in, when the app comes to the foreground, and about a second after a local edit:
   `GET /api/playlists`. Then, per local list:
   - deleted here → `DELETE`;
   - never sent → `POST`;
   - changed since its base (the server copy it last matched) → three-way merge with the server's copy, then
     `PUT … If-Match: "<server version>"`. On 409, merge again with the copy in the answer (up to 3 times);
   - unchanged → take the server's copy.
   A list the server no longer has is dropped, unless it changed locally (then it is sent again as a new list). Server
   lists the device does not have are added. Any network or 5xx failure changes nothing locally. A 404 on
   `GET /api/playlists` means "this server has no playlists": stay local and do not ask again until restart.
3. **The merge is by item id**, against the base. A removal on either side wins. An addition on either side is kept:
   one added locally goes after the item before it locally, and one added on the server goes before the item after it
   there (so one appended there stays last). A title or note changed locally wins only if it changed locally, and the
   name likewise. The order is the server's, unless only the local side reordered. Reference implementation and
   cases: `mergeItems` in `playlists-store.js` and `btwsite/test/playlists.mjs`.
4. **Playing** a list means fetching each `GET /api/programs/<cid>` and recomputing the CID from the text before
   playing (as for short links). When a track ends, go to the next one.
5. **Auth on the phone is the pairing.** Sign every request as for `PUT /api/shares`: `Authorization: BtwDevice
   <device>.<ts>.<sig>` over the `btw-pair/2 request` text, with the body's SHA-256 (PAIRING.md "What is signed"). The
   list belongs to the account that paired the phone. Nothing new is stored on the phone. A `410 unpaired` means
   forget the pairing, as today. The desktop app uses a bearer token from the page's "MCP token" button, or the
   phone's pairing, until it has a sign-in of its own.
6. A shared link is `https://<site>/#playlist=<token>`. Any client reads it with `GET /api/playlists/p/<token>` (no
   credentials) and may offer "save a copy" (a new local list).

Where it hooks into beatscript-app (on gir, `~/Workspace/beatscript-app`, d00c7df): the signed transport is
`app/src/network/java/se/vevr/djandroid/btw/BtwPairingImpl.kt`, `signed(method, o, h, d, s, path, body)`
and `http(...)`, which `shareShort()` (`PUT /api/shares`) and `composeProgram()` already use. A `BtwPlaylists`
interface in `app/src/main/.../btw/` gets a network-flavour implementation over those two functions and an
offline-flavour stub, in the same way as `BtwPairing`. Local programs are `ProgramStore.kt`, and local lists would
be a sibling store. The phone's origin is `https://beatscript.app`, the only host.

#### nginx (pflow.dev; not applied)

Add to the `beatscript.app` server block (`site/deploy/nginx/beatscript.app.conf`), beside `location /api/render/`. Prefix matching
picks the longest prefix, so they win over `location /api/` wherever they are placed:

```nginx
    # Playlists: btwserve (Rust) on :18098. Rollback: delete these two blocks (the Go server answers 404,
    # and the page keeps playlists in the browser).
    location /api/playlists/p/ {
        access_log off;                       # the path is a share token
        limit_req zone=api burst=30 nodelay;
        proxy_pass http://127.0.0.1:18098;
        proxy_http_version 1.1;
        proxy_set_header Connection "";
        proxy_set_header Host $host;
        proxy_set_header X-Real-IP $remote_addr;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
        proxy_read_timeout 30s;
    }
    location /api/playlists {
        limit_req zone=api burst=30 nodelay;
        client_max_body_size 512k;            # a whole list on PUT (the server caps it at the account-file size)
        proxy_pass http://127.0.0.1:18098;
        proxy_http_version 1.1;
        proxy_set_header Connection "";
        proxy_set_header Host $host;
        proxy_set_header X-Real-IP $remote_addr;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
        proxy_read_timeout 30s;
    }
```

`location /api/playlists` (no trailing slash) also matches the bare `/api/playlists` list route. Check with
`sudo nginx -t`, then `sudo systemctl reload nginx`. The sites-available tree is a private git repo: commit it there.

#### Deploy steps (recommended order; none done)

1. Land `feat/btwserve-playlists` (djrust-vevr-se) onto `plan/rust-render-server`, and `docs/rust-server-playlists`
   onto `plan/rust-server`. Land `feat/playlists` (beats-bitwrap-io) into `fix/compose-current`, or main, after the
   page review. The page change is safe to ship first: without the nginx block it stays local and asks the server
   once per page load.
2. Build btwserve as P1 item 3 of the survey's §4 says (the `btwd` docker build's `-p btwserve` twin) and copy it to pflow.dev.
3. Run it as service `btw-rust` (P1 item 4): the same env file as `btw-bitwrap` (so `BTW_SESSION_SECRET`, if set, is
   the same), `-data ./data` (the Go server's), `-public-url https://beatscript.app`, `-legacy-hosts btw.bitwrap.io`.
   Check: `curl -s 127.0.0.1:18098/api/playlists` is a 401 JSON (not 503: 503 means it cannot see the session key).
4. Add the two nginx blocks to both vhosts, `nginx -t`, reload.
5. Smoke on the live site: sign in, make a list, add a track, reload (it syncs back), share, open the link in a
   private window, then `curl -H 'Origin: https://evil.example' -X POST https://beatscript.app/api/playlists` → 403.
6. Then the phone and desktop clients, against the contract above.
