# beatscript.app analytics (access log only)

Counts built from the access log beatscript-serve already writes and `/privacy` already discloses ("Server logs":
time, method, path, status, size, duration, a keyed IP hash; 30 days). **No new collection, no client script, no new
field.** Anything the log does not carry (referrers, user agents, sessions, funnels) is out of scope.

    python3 tools/analytics/analytics.py rollup                 # raw log -> <data>/analytics/day-YYYYMMDD.json
    python3 tools/analytics/analytics.py query summary --days 7 # also: routes, errors, days  (--from/--to/--all, --class, --limit)
    python3 tools/analytics/analytics.py compose                # /api/admin/stats (needs the admin token on the host)

On pflow.dev the data dir is `~/Workspace/btw-bitwrap-io/data`; rollups are in its `analytics/` folder (outside
`log-rs/`, so the log's 30-day pruning never touches them). A rollup is **counts only**: the hashed address is held in
memory to count distinct visitors and never written. Because of that, "visitors" is per day and a range sums the daily
figures (`visitor_days`); it does not de-duplicate a person across days.

Route classes: `home`, `editor`, `docs`, `program_page` (/p/, /c/), `embed_card`, `render` (/api/render, the plays),
`render_status`, `share` (PUT/POST /api/programs), `program_fetch` (GET /api/programs), `mcp`, `compose`,
`app_sync` (phone pairing, session reports and event streams: noisy, excluded from latency), `api_other`, `assets`,
`health`, `not_found`, `other`. Page views are GET 200/304 of home, editor, docs, program_page and embed_card.

Latency is the log's `ms` (whole milliseconds), kept as a histogram so a range still gives a true p50/p95.
Test: `python3 -m unittest discover -s tools/analytics`.
