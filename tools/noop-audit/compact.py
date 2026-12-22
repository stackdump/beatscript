#!/usr/bin/env python3
"""compact.py CASES OUT noops|page|measure [group prefix ...]: one line a group."""
import collections, json, sys
want={(c["group"],c["id"]):c for c in map(json.loads,open(sys.argv[1]))}
mode=sys.argv[3]; pre=sys.argv[4:]
G=collections.OrderedDict()
for r in map(json.loads,open(sys.argv[2])):
    if not pre or any(r["group"].startswith(p) for p in pre): G.setdefault(r["group"],[]).append(r)
warn=lambda r:[d["message"] for d in r.get("diagnostics") or [] if d.get("severity") in("warning","error")]
for g,rs in G.items():
    b=rs[0]
    if mode=="noops":
        q=[r["id"] for r in rs[1:] if r.get("render_vs_base",{}).get("same") and want[g,r["id"]]["want"]=="differs" and not warn(r)]
        m=[r["id"] for r in rs[1:] if r.get("render") and not r["render_vs_base"]["same"] and want[g,r["id"]]["want"]=="same"]
        cl=collections.OrderedDict()
        for r in rs[1:]:
            if r.get("render") and not r["render_vs_base"]["same"]: cl.setdefault(r["render"]["hash"],[]).append(r["id"])
        cl=[" = ".join(v) for v in cl.values() if len(v)>1]
        e=[f"{r['id']}: {r['render_error']}" for r in rs if r.get("render_error")]
        w=sum(1 for r in rs[1:] if r.get("render_vs_base",{}).get("same") and warn(r))
        near=[f"{r['id']}({r['render_vs_base']['diff_db']})" for r in rs[1:] if r.get("render") and not r["render_vs_base"]["same"] and r["render_vs_base"]["diff_db"]<-45]
        if q or m or cl or e or near: print(g,*(f"\n   {k}: {'; '.join(v)[:700]}" for k,v in(("NOOP",q),("MOVED",m),("ALIKE",cl),("ERR",e),("NEAR",near)) if v),f"\n   (warned no-ops: {w})" if w else "")
    elif mode=="page":
        ln=[]
        for r in rs:
            pr=r.get("page_vs_render")
            if pr and not pr["same"] and pr["diff_db"]>-40: ln.append(f"{r['id']} [{pr['diff_db']:.0f}dB{' W' if warn(r) else ''}{' said:'+r['page']['said'][:70] if r['page']['said'] else ''}]")
        n=[r["id"] for r in rs[1:] if r.get("page_vs_base",{}).get("same") and not r["render_vs_base"]["same"]]
        if ln or n: print(g,f"({len(ln)}/{len(rs)})","; ".join(ln)[:900],("\n   PAGE-ONLY NOOP: "+"; ".join(n)[:500]) if n else "")
    else:
        print(g)
        for r in rs:
            if r.get("render"):
                x,y=r["render"],b["render"]
                print(f"   {r['id'][:46]:46} rms {x['rms']-y['rms']:+6.1f} pk {x['peak']:6.1f} L-R {x['left']-x['right']:+5.1f} cen {x['centroid']:6.0f} on {len(x['onsets']):3} bands",*(f"{p-q:+.0f}" for p,q in zip(x["bands"],y["bands"])),"W" if warn(r) else "")
