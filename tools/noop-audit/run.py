#!/usr/bin/env python3
"""Run the harness over the cases in shards, at low priority: run.py HARNESS_BINARY CASES.jsonl OUT.jsonl [WORKERS] [GROUP_PREFIX ...]

A group stays in one shard (its cases are compared with its first). Shards are small, so a worker takes the next when free."""
import json, os, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
binary, cases, out = sys.argv[1:4]
workers = int(sys.argv[4]) if len(sys.argv) > 4 else 2
only = sys.argv[5:]
groups = {}
for l in open(cases):
    g = json.loads(l)["group"]
    if not only or any(g.startswith(p) for p in only):
        groups.setdefault(g, []).append(l)
tmp = tempfile.mkdtemp(prefix="noop-shards-", dir=os.path.dirname(os.path.abspath(out)))
def one(n_ls):
    n, ls = n_ls
    c, o = f"{tmp}/{n}.in", f"{tmp}/{n}.out"
    open(c, "w").writelines(ls)
    p = subprocess.run(["nice", "-n", "19", binary, "--ignored", "--nocapture"], env={**os.environ, "NOOP_CASES": c, "NOOP_OUT": o}, capture_output=True, text=True, cwd=os.environ.get("NOOP_CWD"))
    got = open(o).readlines() if os.path.exists(o) else []
    if len(got) != len(ls):
        print(f"shard {n}: {len(got)} of {len(ls)} answered: {p.stderr[-300:]}", file=sys.stderr)
    return got
with ThreadPoolExecutor(workers) as ex:
    res = list(ex.map(one, enumerate(groups.values())))
with open(out, "w") as f:
    for r in res:
        f.writelines(r)
print(sum(map(len, res)), "answers of", sum(map(len, groups.values())))
