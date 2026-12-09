"""python3 -m unittest tools/analytics/test_analytics.py   (stdlib only)"""
import json, os, sys, tempfile, unittest, argparse
sys.path.insert(0, os.path.dirname(__file__))
import analytics as a

CID = "z" + "A" * 40
def L(method, path, status=200, ms=1, nbytes=10, ip="aa", t="2026-11-30T10:00:00Z"):
    return json.dumps({"time": t, "method": method, "path": path, "status": status, "ms": ms, "bytes": nbytes, "ip": ip})

LINES = [
    L("GET", "/", ip="a1"), L("GET", "/", 304, ip="a1"), L("GET", f"/p/{CID}", ip="a2"),
    L("GET", f"/p/{CID}/tree", ip="a2"), L("GET", "/docs/cheatsheet.md", ip="a3"),
    L("GET", f"/api/render/{CID}.…", ms=40, ip="a1"), L("GET", f"/api/render/{CID}.…/status", 404, ip="a1"),
    L("PUT", f"/api/programs/{CID}", ip="a1"), L("GET", f"/api/programs/{CID}", ip="a2"),
    L("POST", "/mcp", ms=5, ip="a4"), L("POST", "/mcp", 202, ip="a4"),
    L("POST", "/api/session/abcdefghijklmnopqrstuv/report", ms=2, ip="a1"),
    L("GET", "/api/device/events", ms=900000, ip="a1"),
    L("GET", "/wp-admin/install.php", 404, ip="bot"), L("GET", "/healthz", ip="mon"),
    L("GET", "/api/check", 500, ip="a5"), "not json",
    json.dumps({"time": "2026-11-30T23:59:00Z", "method": "-", "path": "-", "status": 0, "ms": 0, "bytes": 0, "ip": "", "note": "daily log cap reached: x"}),
]

class T(unittest.TestCase):
    def setUp(self):
        self.d = a.rollup_day(LINES, "20261130")

    def test_classes(self):
        c = self.d["classes"]
        self.assertEqual(c["home"]["requests"], 2)
        self.assertEqual(c["program_page"]["requests"], 2)
        self.assertEqual(c["render"]["requests"], 1)
        self.assertEqual(c["render_status"]["client_err"], 1)
        self.assertEqual(c["share"]["requests"], 1)
        self.assertEqual(c["program_fetch"]["requests"], 1)
        self.assertEqual(c["mcp"]["requests"], 2)
        self.assertEqual(c["health"]["requests"], 1)

    def test_counts_and_flags(self):
        self.assertEqual(self.d["malformed_lines"], 1)
        self.assertTrue(self.d["log_capped"])
        self.assertEqual(self.d["requests_excl_health"], self.d["requests"] - 1)
        self.assertEqual(self.d["page_views"], 5)  # home x2, program_page x2, docs
        self.assertEqual(self.d["page_visitors"], 3)
        self.assertEqual(self.d["status"]["500"], 1)

    def test_streams_and_sync_not_in_latency(self):
        self.assertLess(self.d["latency"]["p95_ms"], 1000)

    def test_no_hashed_ip_stored(self):
        s = json.dumps(self.d)
        for ip in ("a1", '"bot"', '"mon"'):
            self.assertNotIn(f'"{ip.strip(chr(34))}"', s)
        self.assertNotIn("a1", [k for k in self.d])  # keys are fixed field names
        self.assertNotIn(CID, s)  # ids are normalized away

    def test_404_probes_are_bucketed_not_routes(self):
        self.assertIn("/wp-admin/install.php", self.d["not_found_top"])
        self.assertFalse([k for k in self.d["routes"] if "wp-admin" in k])

    def test_rollup_query_roundtrip(self):
        with tempfile.TemporaryDirectory() as t:
            os.makedirs(f"{t}/log-rs")
            open(f"{t}/log-rs/access-20261130.jsonl", "w").write("\n".join(LINES) + "\n")
            self.assertEqual(a.main(["--data", t, "rollup"]), 0)
            self.assertTrue(os.path.exists(f"{t}/analytics/day-20261130.json"))
            ns = argparse.Namespace(data=t, all=True, frm=None, to=None, days=7)
            docs, lo, hi = a._load_range(ns)
            s = a.q_summary(docs)
            self.assertEqual(s["mcp_calls"], 2)
            self.assertEqual(s["shares"], 1)
            self.assertEqual(s["plays_renders"], 1)
            self.assertGreater(s["error_rate_5xx"], 0)
            self.assertEqual(a.q_routes(docs, 3, None)["routes"][0]["n"], 2)
            self.assertEqual(a.q_errors(docs, 5)["status_counts"]["500"], 1)

SHA = "ab" * 32

class Tracks(unittest.TestCase):
    """A published track: its page views and plays (distinct listeners of its audio), counted by sha256."""
    LINES = [L("GET", f"/t/{SHA}", ip="l1"), L("GET", f"/t/{SHA}", 304, ip="l2"), L("GET", f"/t/{SHA}.json", ip="l1"),
             L("GET", f"/t/{SHA}/audio", 206, ip="l1"), L("GET", f"/t/{SHA}/audio", 206, ip="l1"),
             L("GET", f"/t/{SHA}/audio", ip="l2"), L("GET", f"/t/{SHA}/audio", 404, ip="l3"),
             L("POST", "/api/publish", 403, ip="x"), L("PUT", f"/api/publish/audio/{SHA}", 403, ip="x")]

    def test_track_counts(self):
        d = a.rollup_day(self.LINES, "20261209")
        self.assertEqual(d["tracks"][SHA], {"page_views": 2, "audio_requests": 3, "plays": 2})
        self.assertEqual(d["classes"]["track_page"]["requests"], 3)
        self.assertEqual(d["classes"]["track_play"]["ok"], 3)
        self.assertEqual(d["classes"]["publish"]["client_err"], 2)
        s = json.dumps(d)
        for ip in ("l1", "l2", "l3"):
            self.assertNotIn(f'"{ip}"', s)
        q = a.q_tracks([d, a.rollup_day(self.LINES[3:6], "20261210")], 10)
        self.assertEqual(q["tracks"][0], {"sha256": SHA, "page_views": 2, "play_listener_days": 4, "audio_requests": 6})


class Retention(unittest.TestCase):
    def _mk(self, days):
        t = tempfile.mkdtemp()
        os.makedirs(f"{t}/analytics")
        for d in days:
            open(f"{t}/analytics/day-{d}.json", "w").write(json.dumps({"day": d}))
        return t

    def test_prune_keeps_30_days(self):
        t = self._mk(["20261031", "20261101", "20261102", "20261201"])
        gone = a.prune(f"{t}/analytics", "20261201")  # keeps 20261102..20261201
        self.assertEqual(gone, ["20261031", "20261101"])
        self.assertEqual(a._rollup_days(f"{t}/analytics"), ["20261102", "20261201"])

    def test_rollup_prunes_even_without_log(self):
        t = self._mk(["20200101"])
        a.main(["--data", t, "rollup"])
        self.assertEqual(a._rollup_days(f"{t}/analytics"), [])

    def test_purge_range_all_dry_run_and_query_never_deletes(self):
        t = self._mk(["20261128", "20261129", "20261130"])
        self.assertEqual(a.main(["--data", t, "query", "days"]), 0)
        self.assertEqual(len(a._rollup_days(f"{t}/analytics")), 3)
        a.main(["--data", t, "purge", "--all", "--dry-run"])
        self.assertEqual(len(a._rollup_days(f"{t}/analytics")), 3)
        self.assertEqual(a.main(["--data", t, "purge"]), 2)  # no range: refused
        a.main(["--data", t, "purge", "--from", "20261129", "--to", "20261129"])
        self.assertEqual(a._rollup_days(f"{t}/analytics"), ["20261128", "20261130"])
        a.main(["--data", t, "purge", "--all"])
        self.assertEqual(a._rollup_days(f"{t}/analytics"), [])

if __name__ == "__main__":
    unittest.main()
