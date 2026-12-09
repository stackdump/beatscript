#!/usr/bin/env python3
"""beatscript.app analytics over the access log only: no new collection, nothing client-side.

Input is what beatscript-serve already writes and the privacy page already discloses (Server logs: time, method,
path, status, size, duration and a keyed hash of the IP, 30 days kept): `<data>/log-rs/access-YYYYMMDD.jsonl`.

    analytics.py rollup  [--data DIR] [--include-today] [--force]   raw log -> <data>/analytics/day-YYYYMMDD.json
    analytics.py query   summary|routes|errors|days  [range]          read the rollups (read-only)
    analytics.py purge   (--all | --from YYYYMMDD [--to YYYYMMDD]) [--dry-run]   delete reviewed rollups
    analytics.py compose [--url URL]                                  GET /api/admin/stats (the Compose counters)

Retention: a rollup never outlives the raw log it came from (RETENTION_DAYS = 30, the /privacy "Server logs"
period). Every `rollup` run deletes day-*.json older than that, and `purge` removes totals once they have been
looked at; reading (`query`) never deletes.

A rollup file holds COUNTS ONLY. The hashed address is used in memory to count distinct visitors and is never
written; a count of distinct visitors cannot be added across days (the same person is counted once a day), so a
range reports the sum of daily uniques and says so. Latency is kept as a histogram (ms -> requests) so a range
can still give an honest p50/p95. Standard library only (runs on the serving host as it is).

Range for `query`: `--days N` (the last N UTC days, default 7), or `--from YYYYMMDD [--to YYYYMMDD]`, or `--all`.
"""
from __future__ import annotations

import argparse
import datetime as dt
import json
import os
import re
import sys
import tempfile
import urllib.request

SCHEMA = 1
DEFAULT_DATA = os.path.expanduser("~/Workspace/btw-bitwrap-io/data")
DEFAULT_COMPOSE_URL = "http://127.0.0.1:18099/api/admin/stats"
ENV_FILE = os.path.expanduser("~/.env-services/btw-bitwrap")

RETENTION_DAYS = 30       # the raw access log's period on /privacy; a rollup is never kept longer
TOP_ROUTES = 150          # routes kept per day; the rest are summed into "(other)"
TOP_404 = 25              # scanner probes kept per day, by count, 120 characters each
HIST_EXACT = 1000         # latency histogram: exact milliseconds below this, 100 ms buckets above

# Classes whose requests are not "page views" and whose duration is not a response time (long-lived streams).
STREAM_RE = re.compile(r"/events$|^/api/session/[^/]+/events$")

_ID_PREFIX = re.compile(r"^(/(?:p|c|embed|card|api/programs|api/render|api/session)/)([^/]+)")
_ID_ANY = re.compile(r"(?<=/)[A-Za-z0-9_-]{22,}(?=[./]|$)")


def normalize(path: str) -> str:
    """The route a path belongs to: share/program ids and session ids become <id>; a render's packed part is kept as the
    log wrote it (`<cid>.…`)."""
    p = path.split("?", 1)[0]
    m = _ID_PREFIX.match(p)
    if m:
        seg = m.group(2)
        # `<cid>.…`, `<cid>.beatscript`, `<cid>.jsonld`: keep the extension, drop the id
        head, dot, ext = seg.partition(".")
        if len(head) >= 16:
            p = m.group(1) + "<id>" + (dot + ext if dot else "") + p[m.end():]
    return _ID_ANY.sub("<id>", p)


def classify(method: str, path: str, status: int) -> str:
    """Route class of one request. Order matters: the first match wins."""
    p = normalize(path)
    if p == "/healthz":
        return "health"
    if p.startswith("/mcp"):
        return "mcp"
    if p.startswith("/api/render/"):
        return "render_status" if p.endswith("/status") else "render"
    if p.startswith("/t/"):
        # the publisher's tracks: the page, and the audio (a play)
        return "track_play" if p.endswith("/audio") else "track_page"
    if p.startswith("/api/publish"):
        return "publish"
    if p.startswith("/api/programs"):
        return "share" if method in ("PUT", "POST") else "program_fetch"
    if p.startswith("/api/compose") or p.startswith("/api/admin"):
        return "compose"
    if p.startswith(("/api/session", "/api/device", "/api/pair", "/api/auth", "/api/station")):
        return "app_sync"
    if p.startswith("/api/"):
        return "api_other"
    if p in ("/p/<id>", "/c/<id>") or p.startswith(("/p/<id>.", "/c/<id>.", "/p/<id>/", "/c/<id>/")):
        return "program_page"
    if p.startswith(("/embed/", "/card/", "/oembed", "/embed.js")):
        return "embed_card"
    if p == "/":
        return "home"
    if p.startswith(("/blocks", "/studio", "/editor")):
        return "editor"
    if p == "/docs" or p.startswith(("/docs/", "/llms", "/grammar", "/schema", "/authorship", "/ontology", "/phrasebook",
                                      "/themes", "/context/", "/privacy", "/delete-account", "/radio")):
        return "docs"
    if p.startswith(("/js/", "/css/", "/wasm/", "/icons/", "/lineage.css", "/mcp.css", "/favicon", "/sw.js",
                     "/manifest", "/silence.wav", "/examples/", "/feed.json", "/sitemap", "/robots.txt",
                     "/.well-known/")):
        return "assets"
    if status == 404:
        return "not_found"
    return "other"


PAGE_CLASSES = ("home", "editor", "docs", "program_page", "embed_card", "track_page")

# A track's page or audio, by its sha256 (kept: it names a published track, not a person).
_TRACK_RE = re.compile(r"^/t/([0-9a-f]{64})(/audio)?$")


def _is_page_view(method: str, cls: str, status: int) -> bool:
    return method == "GET" and cls in PAGE_CLASSES and status in (200, 304)


def _bucket(ms: int) -> int:
    return ms if ms < HIST_EXACT else (ms // 100) * 100


def _pct(hist: dict[int, int], q: float) -> int | None:
    n = sum(hist.values())
    if not n:
        return None
    want, seen = q * n, 0
    for k in sorted(hist):
        seen += hist[k]
        if seen >= want:
            return k
    return max(hist)


def rollup_day(lines, day: str) -> dict:
    """Aggregate one day's log lines (an iterable of str) into the rollup document. Counts only."""
    n = 0
    bad = 0
    capped = False
    by_class: dict[str, dict] = {}
    by_status: dict[str, int] = {}
    routes: dict[str, dict] = {}
    nf: dict[str, int] = {}
    hist: dict[int, int] = {}
    hist_cls: dict[str, dict[int, int]] = {}
    hours = [0] * 24
    ips_all: set[str] = set()
    ips_page: set[str] = set()
    ips_cls: dict[str, set[str]] = {}
    bytes_total = 0
    # per track: page views, audio requests, and the hashed addresses that played it (held in memory, never written)
    tracks: dict[str, dict] = {}
    track_ips: dict[str, set[str]] = {}
    for raw in lines:
        raw = raw.strip()
        if not raw:
            continue
        try:
            d = json.loads(raw)
            method, path, status = d["method"], d["path"], int(d["status"])
        except (ValueError, KeyError, TypeError):
            bad += 1
            continue
        if d.get("note"):
            capped = capped or "cap reached" in d["note"]
            continue
        ms, nbytes, ip = int(d.get("ms") or 0), int(d.get("bytes") or 0), str(d.get("ip") or "")
        cls = classify(method, path, status)
        tm = _TRACK_RE.match(path.split("?", 1)[0]) if method == "GET" else None
        if tm:
            t = tracks.setdefault(tm.group(1), {"page_views": 0, "audio_requests": 0, "plays": 0})
            if tm.group(2) and status in (200, 206, 304):
                t["audio_requests"] += 1
                if ip:
                    track_ips.setdefault(tm.group(1), set()).add(ip)
            elif not tm.group(2) and status in (200, 304):
                t["page_views"] += 1
        n += 1
        bytes_total += nbytes
        c = by_class.setdefault(cls, {"requests": 0, "ok": 0, "client_err": 0, "server_err": 0, "bytes": 0})
        c["requests"] += 1
        c["bytes"] += nbytes
        if status >= 500:
            c["server_err"] += 1
        elif status >= 400:
            c["client_err"] += 1
        else:
            c["ok"] += 1
        by_status[str(status)] = by_status.get(str(status), 0) + 1
        t = str(d.get("time", ""))
        if len(t) >= 13 and t[11:13].isdigit():
            hours[int(t[11:13]) % 24] += 1
        if cls != "health" and ip:
            ips_all.add(ip)
            ips_cls.setdefault(cls, set()).add(ip)
            if _is_page_view(method, cls, status):
                ips_page.add(ip)
        if cls != "health" and not STREAM_RE.search(normalize(path)) and cls != "app_sync":
            b = _bucket(ms)
            hist[b] = hist.get(b, 0) + 1
            h = hist_cls.setdefault(cls, {})
            h[b] = h.get(b, 0) + 1
        if status == 404 and cls in ("not_found", "other"):
            key = normalize(path)[:120]
            nf[key] = nf.get(key, 0) + 1
            continue
        r = routes.setdefault(f"{method} {normalize(path)}", {"class": cls, "n": 0, "err4": 0, "err5": 0, "bytes": 0})
        r["n"] += 1
        r["bytes"] += nbytes
        if status >= 500:
            r["err5"] += 1
        elif status >= 400:
            r["err4"] += 1

    top = sorted(routes.items(), key=lambda kv: (-kv[1]["n"], kv[0]))
    kept = dict(top[:TOP_ROUTES])
    if len(top) > TOP_ROUTES:
        o = {"class": "other", "n": 0, "err4": 0, "err5": 0, "bytes": 0}
        for _, r in top[TOP_ROUTES:]:
            for k in ("n", "err4", "err5", "bytes"):
                o[k] += r[k]
        kept["(other)"] = o
    nf_top = dict(sorted(nf.items(), key=lambda kv: (-kv[1], kv[0]))[:TOP_404])

    def hdoc(h):  # JSON object keys are strings
        return {str(k): v for k, v in sorted(h.items())}

    for cls, c in by_class.items():
        c["visitors"] = len(ips_cls.get(cls, ()))
        c["p50_ms"], c["p95_ms"] = _pct(hist_cls.get(cls, {}), 0.5), _pct(hist_cls.get(cls, {}), 0.95)
    for sha, t in tracks.items():
        t["plays"] = len(track_ips.get(sha, ()))  # distinct listeners that day
    c = by_class
    return {
        "schema": SCHEMA,
        "day": day,
        "requests": n,
        "requests_excl_health": n - c.get("health", {}).get("requests", 0),
        "visitors": len(ips_all),
        "page_visitors": len(ips_page),
        "page_views": sum(by_class.get(k, {}).get("ok", 0) for k in PAGE_CLASSES),
        "bytes": bytes_total,
        "latency": {"p50_ms": _pct(hist, 0.5), "p95_ms": _pct(hist, 0.95), "hist_ms": hdoc(hist),
                    "note": "response time of non-stream requests; app_sync (long-lived /events streams) excluded"},
        "status": by_status,
        "classes": by_class,
        "routes": kept,
        "not_found_top": nf_top,
        "hours_utc": hours,
        "tracks": tracks,
        "malformed_lines": bad,
        "log_capped": capped,
    }


# ---------------------------------------------------------------- rollup

def _days_in(logdir: str) -> list[str]:
    out = []
    for f in os.listdir(logdir):
        m = re.fullmatch(r"access-(\d{8})\.jsonl", f)
        if m:
            out.append(m.group(1))
    return sorted(out)


def _atomic_write(path: str, doc: dict) -> None:
    fd, tmp = tempfile.mkstemp(dir=os.path.dirname(path), prefix=".day-", suffix=".tmp")
    with os.fdopen(fd, "w") as f:
        json.dump(doc, f, sort_keys=True, separators=(",", ":"))
        f.write("\n")
    os.chmod(tmp, 0o644)
    os.replace(tmp, path)


def _rollup_days(outdir: str) -> list[str]:
    if not os.path.isdir(outdir):
        return []
    return sorted(f[4:12] for f in os.listdir(outdir) if re.fullmatch(r"day-\d{8}\.json", f))


def prune(outdir: str, today: str, keep: int = RETENTION_DAYS) -> list[str]:
    """Delete rollups older than the raw log's retention: keeps the last `keep` UTC days including today."""
    first = (dt.datetime.strptime(today, "%Y%m%d") - dt.timedelta(days=keep - 1)).strftime("%Y%m%d")
    gone = [d for d in _rollup_days(outdir) if d < first]
    for d in gone:
        os.remove(os.path.join(outdir, f"day-{d}.json"))
    return gone


def cmd_rollup(a) -> int:
    data = os.path.expanduser(a.data)
    logdir, outdir = os.path.join(data, "log-rs"), os.path.join(data, "analytics")
    today = dt.datetime.now(dt.timezone.utc).strftime("%Y%m%d")
    pruned = prune(outdir, today)  # runs even when there is no log to roll up
    if not os.path.isdir(logdir):
        print(f"no access log directory: {logdir}", file=sys.stderr)
        return 2
    os.makedirs(outdir, exist_ok=True)
    done = []
    for day in _days_in(logdir):
        if day == today and not a.include_today:
            continue
        src = os.path.join(logdir, f"access-{day}.jsonl")
        dst = os.path.join(outdir, f"day-{day}.json")
        size = os.path.getsize(src)
        if os.path.exists(dst) and not a.force and day != today:
            try:
                old = _read(dst)
                if old.get("source_bytes") == size and not old.get("partial"):
                    continue
            except ValueError:
                pass
        with open(src, errors="replace") as f:
            doc = rollup_day(f, day)
        doc["source_bytes"] = size
        doc["partial"] = day == today
        doc["rolled_at"] = dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
        _atomic_write(dst, doc)
        done.append({"day": day, "requests": doc["requests"], "partial": doc["partial"]})
    print(json.dumps({"ok": True, "rolled": done, "pruned": pruned, "dir": outdir}, separators=(",", ":")))
    return 0


# ---------------------------------------------------------------- purge

def cmd_purge(a) -> int:
    """Remove rollups once reviewed. Needs --all or --from; --dry-run lists without deleting."""
    outdir = os.path.join(os.path.expanduser(a.data), "analytics")
    days = _rollup_days(outdir)
    if a.all:
        sel = days
    elif a.frm:
        for v in (a.frm, a.to):
            if v and not re.fullmatch(r"\d{8}", v):
                print(json.dumps({"error": "--from/--to are YYYYMMDD"}))
                return 2
        sel = [d for d in days if a.frm <= d <= (a.to or "99999999")]
    else:
        print(json.dumps({"error": "purge needs --all or --from YYYYMMDD [--to YYYYMMDD]"}))
        return 2
    if not a.dry_run:
        for d in sel:
            os.remove(os.path.join(outdir, f"day-{d}.json"))
    print(json.dumps({"ok": True, "dry_run": a.dry_run, "purged" if not a.dry_run else "would_purge": sel,
                      "remaining": [d for d in days if d not in sel] if not a.dry_run else days},
                     separators=(",", ":")))
    return 0


# ---------------------------------------------------------------- query

def _load_range(a) -> tuple[list[dict], str, str]:
    outdir = os.path.join(os.path.expanduser(a.data), "analytics")
    files = sorted(f for f in os.listdir(outdir) if re.fullmatch(r"day-\d{8}\.json", f)) if os.path.isdir(outdir) else []
    days = [f[4:12] for f in files]
    if a.all:
        lo, hi = (days[0], days[-1]) if days else ("", "")
    elif a.frm:
        lo, hi = a.frm, a.to or (days[-1] if days else a.frm)
    else:
        hi = dt.datetime.now(dt.timezone.utc).strftime("%Y%m%d")
        lo = (dt.datetime.now(dt.timezone.utc) - dt.timedelta(days=a.days - 1)).strftime("%Y%m%d")
    docs = []
    for d in days:
        if lo <= d <= hi:
            docs.append(_read(os.path.join(outdir, f"day-{d}.json")))
    return docs, lo, hi


def _read(path: str) -> dict:
    with open(path) as f:
        return json.load(f)


def _rate(a: int, b: int) -> float:
    return round(a / b, 4) if b else 0.0


def q_summary(docs: list[dict]) -> dict:
    cls: dict[str, dict] = {}
    hist: dict[int, int] = {}
    status: dict[str, int] = {}
    for d in docs:
        for k, c in d["classes"].items():
            t = cls.setdefault(k, {"requests": 0, "ok": 0, "client_err": 0, "server_err": 0, "bytes": 0, "visitor_days": 0})
            for f in ("requests", "ok", "client_err", "server_err", "bytes"):
                t[f] += c[f]
            t["visitor_days"] += c["visitors"]
        for k, v in d["latency"]["hist_ms"].items():
            hist[int(k)] = hist.get(int(k), 0) + v
        for k, v in d["status"].items():
            status[k] = status.get(k, 0) + v
    req = sum(d["requests"] for d in docs)
    nohealth = sum(d["requests_excl_health"] for d in docs)
    e4 = sum(c["client_err"] for c in cls.values())
    e5 = sum(c["server_err"] for c in cls.values())
    nf = status.get("404", 0)
    g = lambda k, f="requests": cls.get(k, {}).get(f, 0)  # noqa: E731
    return {
        "days": [d["day"] for d in docs],
        "partial_days": [d["day"] for d in docs if d.get("partial")],
        "requests": req,
        "requests_excl_health": nohealth,
        "visitor_days": sum(d["visitors"] for d in docs),
        "page_visitor_days": sum(d["page_visitors"] for d in docs),
        "visitors_note": "visitor_days is the sum of each day's distinct hashed visitors: a person seen on two days counts twice; the hash is never stored, so cross-day uniques cannot be recovered",
        "page_views": sum(d["page_views"] for d in docs),
        "views_by_class": {k: g(k, "ok") for k in PAGE_CLASSES},
        "plays_renders": g("render"),
        "plays_ok": cls.get("render", {}).get("ok", 0),
        "track_page_views": g("track_page", "ok"),
        "track_audio_requests": g("track_play", "ok"),
        "shares": g("share"),
        "program_fetches": g("program_fetch") + g("program_page"),
        "mcp_calls": g("mcp"),
        "app_sync_requests": g("app_sync"),
        "error_rate_4xx": _rate(e4, nohealth),
        "error_rate_4xx_excl_404": _rate(e4 - nf, nohealth),
        "error_rate_5xx": _rate(e5, nohealth),
        "latency_p50_ms": _pct(hist, 0.5),
        "latency_p95_ms": _pct(hist, 0.95),
        "bytes": sum(d["bytes"] for d in docs),
        "classes": cls,
        "per_day": [{"day": d["day"], "requests": d["requests_excl_health"], "visitors": d["visitors"],
                     "page_views": d["page_views"], "plays": d["classes"].get("render", {}).get("requests", 0),
                     "mcp": d["classes"].get("mcp", {}).get("requests", 0), "p95_ms": d["latency"]["p95_ms"],
                     "partial": bool(d.get("partial"))} for d in docs],
    }


def q_tracks(docs: list[dict], limit: int) -> dict:
    """Per published track (/t/<sha256>): page views, plays (each day's distinct listeners of its audio, summed) and
    audio requests (ranges included). Forks are not in the log: /api/tracks gives each track's live fork count."""
    agg: dict[str, dict] = {}
    for d in docs:
        for sha, t in d.get("tracks", {}).items():
            a = agg.setdefault(sha, {"page_views": 0, "play_listener_days": 0, "audio_requests": 0})
            a["page_views"] += t["page_views"]
            a["play_listener_days"] += t["plays"]
            a["audio_requests"] += t["audio_requests"]
    rows = sorted(agg.items(), key=lambda kv: (-kv[1]["play_listener_days"], -kv[1]["page_views"], kv[0]))[:limit]
    return {"days": [d["day"] for d in docs], "tracks": [{"sha256": k, **v} for k, v in rows],
            "note": "play_listener_days sums each day's distinct listeners; forks: GET /api/tracks (live, from the programs store)"}


def q_routes(docs: list[dict], limit: int, cls: str | None) -> dict:
    agg: dict[str, dict] = {}
    for d in docs:
        for k, r in d["routes"].items():
            if cls and r["class"] != cls:
                continue
            t = agg.setdefault(k, {"class": r["class"], "n": 0, "err4": 0, "err5": 0, "bytes": 0})
            for f in ("n", "err4", "err5", "bytes"):
                t[f] += r[f]
    top = sorted(agg.items(), key=lambda kv: (-kv[1]["n"], kv[0]))[:limit]
    return {"days": [d["day"] for d in docs], "class_filter": cls,
            "routes": [{"route": k, **v} for k, v in top],
            "note": "404 probes are not routes: see errors.not_found_top"}


def q_errors(docs: list[dict], limit: int) -> dict:
    agg: dict[str, dict] = {}
    st: dict[str, int] = {}
    nf: dict[str, int] = {}
    for d in docs:
        for k, v in d["status"].items():
            if int(k) >= 400:
                st[k] = st.get(k, 0) + v
        for k, r in d["routes"].items():
            if r["err4"] or r["err5"]:
                t = agg.setdefault(k, {"class": r["class"], "n": 0, "err4": 0, "err5": 0})
                for f in ("n", "err4", "err5"):
                    t[f] += r[f]
        for k, v in d["not_found_top"].items():
            nf[k] = nf.get(k, 0) + v
    rows = sorted(agg.items(), key=lambda kv: (-(kv[1]["err5"] * 1000 + kv[1]["err4"]), kv[0]))[:limit]
    return {"days": [d["day"] for d in docs], "status_counts": dict(sorted(st.items())),
            "routes": [{"route": k, **v, "error_rate": _rate(v["err4"] + v["err5"], v["n"])} for k, v in rows],
            "not_found_top": dict(sorted(nf.items(), key=lambda kv: (-kv[1], kv[0]))[:limit]),
            "log_capped_days": [d["day"] for d in docs if d.get("log_capped")]}


def cmd_query(a) -> int:
    docs, lo, hi = _load_range(a)
    if a.what == "days":
        out = {"available": [d["day"] for d in docs]}
    elif not docs:
        out = {"error": "no rollup for that range", "from": lo, "to": hi}
    elif a.what == "summary":
        out = q_summary(docs)
    elif a.what == "routes":
        out = q_routes(docs, a.limit, a.cls)
    elif a.what == "tracks":
        out = q_tracks(docs, a.limit)
    else:
        out = q_errors(docs, a.limit)
    out["range"] = {"from": lo, "to": hi}
    print(json.dumps(out, separators=(",", ":")))
    return 1 if "error" in out else 0


# ---------------------------------------------------------------- compose

def _admin_token() -> str:
    tok = os.environ.get("BEATSCRIPT_ADMIN_TOKEN") or os.environ.get("BTW_ADMIN_TOKEN") or ""
    if not tok and os.path.exists(ENV_FILE):
        for line in open(ENV_FILE):
            k, _, v = line.strip().partition("=")
            if k in ("BTW_ADMIN_TOKEN", "BEATSCRIPT_ADMIN_TOKEN"):
                tok = v.strip().strip("'\"")
    return tok


def cmd_compose(a) -> int:
    tok = _admin_token()
    if not tok:
        print(json.dumps({"error": "no admin token on this host"}))
        return 2
    req = urllib.request.Request(a.url, headers={"Authorization": "Bearer " + tok})
    try:
        with urllib.request.urlopen(req, timeout=8) as r:
            body = json.load(r)
    except Exception as e:  # never echo the token
        print(json.dumps({"error": f"admin stats unreachable: {type(e).__name__}"}))
        return 1
    print(json.dumps(body, separators=(",", ":")))
    return 0


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--data", default=os.environ.get("BEATSCRIPT_DATA", DEFAULT_DATA))
    sub = ap.add_subparsers(dest="cmd", required=True)
    r = sub.add_parser("rollup")
    r.add_argument("--include-today", action="store_true", help="also write today's partial day")
    r.add_argument("--force", action="store_true")
    q = sub.add_parser("query")
    q.add_argument("what", choices=["summary", "routes", "errors", "days", "tracks"])
    q.add_argument("--days", type=int, default=7)
    q.add_argument("--from", dest="frm")
    q.add_argument("--to")
    q.add_argument("--all", action="store_true")
    q.add_argument("--limit", type=int, default=25)
    q.add_argument("--class", dest="cls")
    pg = sub.add_parser("purge")
    pg.add_argument("--all", action="store_true")
    pg.add_argument("--from", dest="frm")
    pg.add_argument("--to")
    pg.add_argument("--dry-run", action="store_true")
    c = sub.add_parser("compose")
    c.add_argument("--url", default=DEFAULT_COMPOSE_URL)
    a = ap.parse_args(argv)
    return {"rollup": cmd_rollup, "query": cmd_query, "purge": cmd_purge, "compose": cmd_compose}[a.cmd](a)


if __name__ == "__main__":
    sys.exit(main())
