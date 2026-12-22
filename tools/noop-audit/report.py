#!/usr/bin/env python3
"""Read the harness's answers: report.py CASES.jsonl OUT.jsonl. Suspects only; every one is to be re-tested by hand."""
import collections, json, sys
want = {(c["group"], c["id"]): c for c in map(json.loads, open(sys.argv[1]))}
groups = collections.OrderedDict()
for r in map(json.loads, open(sys.argv[2])):
    groups.setdefault(r["group"], []).append(r)
def said(r):
    return "; ".join(f"{d.get('severity','?')}: {d.get('message','')}"[:140] for d in (r.get("diagnostics") or []) if d.get("severity") != "info")
stat = collections.Counter()
for g, rs in groups.items():
    lines = []
    for eng in ("render", "page"):
        cls = collections.OrderedDict()
        for r in rs:
            if r.get(eng):
                cls.setdefault(r[eng]["hash"], []).append(r["id"])
        for ids in cls.values():
            if len(ids) > 1:
                lines.append(f"  {eng} identical: {', '.join(ids)}")
    for r in rs:
        stat["cases"] += 1
        w = want[(g, r["id"])]["want"]
        if not r.get("ok"):
            stat["refused"] += 1; lines.append(f"  refused {r['id']}: {said(r)}"); continue
        v = r.get("render_vs_base")
        if v and r is not rs[0]:
            if v["same"] and w == "differs": stat["render-noop"] += 1; lines.append(f"  RENDER NO-OP {r['id']}  [{said(r) or 'no warning'}]")
            elif not v["same"] and w == "same": stat["render-moved"] += 1; lines.append(f"  RENDER MOVED {r['id']} diff {v['diff_db']} dB")
            else: stat["render-fine"] += 1
        p = r.get("page_vs_base")
        if p and r is not rs[0] and p["same"] and w == "differs":
            stat["page-noop"] += 1; lines.append(f"  PAGE NO-OP {r['id']}  [{said(r) or 'no warning'}] {r['page']['said'][:120]}")
        pr = r.get("page_vs_render")
        if pr and not pr["same"] and pr["diff_db"] > -40:
            stat["page-differs"] += 1; lines.append(f"  page!=render {r['id']} diff {pr['diff_db']} dB, rms {r['render']['rms']} vs {r['page']['rms']} [{said(r) or 'no warning'}]")
        for k in ("render_error", "page_error"):
            if r.get(k) and r[k] != "not run": lines.append(f"  {k} {r['id']}: {r[k][:140]}")
    if lines: print(g); print("\n".join(lines))
print(dict(stat), file=sys.stderr)
