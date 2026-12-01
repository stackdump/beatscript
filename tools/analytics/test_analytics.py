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

if __name__ == "__main__":
    unittest.main()
