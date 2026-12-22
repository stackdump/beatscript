#!/usr/bin/env python3
"""Which cases `beatscript check` refuses, and what it says of the ones it warns about: precheck.py CASES.jsonl BEATSCRIPT"""
import collections, json, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
cases = [json.loads(l) for l in open(sys.argv[1])]
def one(c):
    p = subprocess.run([sys.argv[2], "check"], input=c["text"], capture_output=True, text=True)
    try:
        return c, json.loads(p.stdout)
    except ValueError:
        return c, {"ok": False, "message": (p.stdout + p.stderr)[:200]}
with ThreadPoolExecutor(int(sys.argv[3]) if len(sys.argv) > 3 else 3) as ex:
    rows = list(ex.map(one, cases))
bad = collections.OrderedDict()
for c, r in rows:
    if not r.get("ok"):
        e = next((d for d in r.get("diagnostics") or [] if d.get("severity") == "error"), r)
        bad.setdefault(str(e.get("message") or e)[:230], []).append(f"{c['group']}::{c['id']}")
print(sum(map(len, bad.values())), "refused of", len(rows))
for m, ids in bad.items():
    print(f"[{len(ids)}] {m}\n      {'; '.join(ids[:4])}")
