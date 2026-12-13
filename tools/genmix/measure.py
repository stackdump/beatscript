#!/usr/bin/env python3
"""measure.py: listen to generated programs whole-song, section by section, and write the table.

usage: measure.py --bs PATH/beatscript --corpus DIR --prefix v6 --out OUT[.json/.csv] [GENRE:SEED,...] [-j N] [--main]
       measure.py --summarize OUT.json      (recompute the summary and the CSV from the JSON's programs)

The corpus holds genlab's files (`{prefix}__{genre}__{seed}__standard__end.beatscript`). With no GENRE:SEED list it
takes the 70 programs the seeded@6 and seeded@7 calibrations use: the 23 genres x seeds 1-3, and trance 51859.

For each program it runs `beatscript listen` once on the whole song (the master: LUFS, true peak, each section's
loudness) and once per section with part renders (each part's LUFS, the clashes by band). It writes:

- OUT.json: every program, every section, every part, every clash;
- OUT.csv: one row per (program, section, part): the part's LUFS, its level against the kick (the section's kick, or the
  main section's where the section has none), whether it is buried, and the section's master loudness;
- a summary on stdout (and in OUT.json's "summary"): buried parts, clashes by band, song LUFS range, worst true peak.

--main is the quick pass the calibration iterates with: only the main section (the drop, chorus or head), listened to as a
program of its own (`arrange <main>`: the generator's sections set their whole state, and the main section is the busiest,
which is the one the engine balances each deck on, so it measures as it does in the song), and no whole-song pass.

A part is *buried* when it is more than BURIED_DB under the kick. It counts against the target where it is meant to be
heard: a pitched part (bass, harmony, melody, arp) in a section with a kick that plays its full level (verse, chorus, drop,
drop2, head); intros, builds, breakdowns and outros ride their levels on purpose, and the drums' own detail (hats, the
backbeat) is not counted. Both counts are reported.
"""
import argparse, csv, json, os, re, statistics, subprocess, sys
from concurrent.futures import ThreadPoolExecutor

GENRES = ["trance", "acid", "techno", "house", "dnb", "dubstep", "synthwave", "lofi", "jazz", "reggae", "metal", "ambient",
          "funk", "edm", "trap", "garage", "electro", "deephouse", "italo", "blues", "country", "bossa", "speedcore"]
DEFAULT = [(g, s) for g in GENRES for s in ("1", "2", "3")] + [("trance", "51859")]
BURIED_DB = 8.0
# sections that play every part at its own level (the generator's Kind::Verse / Drop / Drop2)
HEARD = {"verse", "groove", "chorus", "drop", "drop2", "head", "chorus2", "solo"}
MAIN = ["drop", "chorus", "head", "drop2", "chorus2"]
PITCHED = {"bass", "harmony", "melody", "arp"}


def listen(bs, path, section=None, budget=2000):
    args = [bs, "listen", "--file", path, "--max-bars", "512", "--budget", str(budget)]
    if section:
        args += ["--section", section]
    r = subprocess.run(args, capture_output=True, text=True)
    try:
        return json.loads(r.stdout)
    except json.JSONDecodeError:
        return {"error": (r.stderr or r.stdout)[:400]}


def sections_of(text):
    """The section names in arrange order, each once."""
    seen = []
    for name in re.findall(r"^section (\S+)", text, re.M):
        if name not in seen:
            seen.append(name)
    return seen


def main_section(text):
    names = sections_of(text)
    return next((n for n in MAIN if n in names), names[min(1, len(names) - 1)])


def one(job):
    bs, corpus, prefix, genre, seed, main_only = job
    path = os.path.join(corpus, f"{prefix}__{genre}__{seed}__standard__end.beatscript")
    text = open(path).read()
    if main_only:
        sec = main_section(text)
        mini = re.sub(r"^arrange .*$", f"arrange {sec}", text, flags=re.M)
        os.makedirs("/tmp/genmix", exist_ok=True)
        path = f"/tmp/genmix/{prefix}__{genre}__{seed}__{sec}.beatscript"
        open(path, "w").write(mini)
        text = mini
    inst = {}
    for m in re.finditer(r"\b(harmony|melody|arp|bass) \S+.*?\binst=(\S+)", text):
        inst.setdefault(m.group(1), set()).add(m.group(2))
    res = {"genre": genre, "seed": seed, "file": os.path.basename(path), "voices": {k: sorted(v) for k, v in inst.items()}}
    song = listen(bs, path, None, budget=0) if not main_only else {"master": {}}
    if "error" in song:
        res["error"] = song["error"]
        return res
    m = song["master"]
    res["song"] = {"lufs": m.get("lufs"), "tp": m.get("true_peak_db"), "crest": m.get("crest_db"), "clip": m.get("clipped_samples")}
    res["sections"] = []
    for name in ([sec] if main_only else sections_of(text)):
        v = listen(bs, path, None if main_only else name)
        sec = {"name": name}
        if "error" in v:
            sec["error"] = v["error"]
            res["sections"].append(sec)
            continue
        sec["lufs"] = v["master"].get("lufs")
        sec["tp"] = v["master"].get("true_peak_db")
        sec["parts"] = [{"deck": p["deck"], "part": p["part"], "lufs": p.get("lufs")} for p in v.get("parts", [])]
        sec["clashes"] = [{"parts": c["parts"], "band": c["band"], "gap_db": c.get("gap_db"), "bars": c.get("bars")} for c in v.get("clashes", [])]
        sec["silent"] = [s.get("part") or s.get("deck") for s in v.get("silent", [])] if isinstance(v.get("silent"), list) else []
        res["sections"].append(sec)
    return res


def kick_of(sec):
    for p in sec.get("parts", []):
        if p["part"] == "kick" and p["lufs"] is not None:
            return p["lufs"]
    return None


def rows_of(r):
    """(section, deck, part, lufs, ref_kick, rel, has_kick, buried, counted)."""
    secs = [s for s in r.get("sections", []) if "error" not in s]
    main_kick = None
    for name in MAIN:
        s = next((s for s in secs if s["name"] == name), None)
        if s and kick_of(s) is not None:
            main_kick = kick_of(s)
            break
    out = []
    for s in secs:
        k = kick_of(s)
        ref = k if k is not None else main_kick
        for p in s["parts"]:
            if p["part"] == "kick":
                continue
            l = p["lufs"]
            rel = None if (l is None or ref is None) else round(l - ref, 1)
            buried = rel is not None and rel < -BURIED_DB
            counted = buried and k is not None and s["name"] in HEARD and p["part"] in PITCHED
            out.append((s["name"], p["deck"], p["part"], l, ref, rel, k is not None, buried, counted))
    return out


def summary(rs):
    ok = [r for r in rs if "error" not in r]
    name = lambda r: f"{r['genre']}:{r['seed']}"
    buried_all, buried_heard = [], []
    bands = {}
    mid_hl = []
    sub_kb = []
    low_kb = []
    harm_over_kick = []
    for r in ok:
        for (sec, deck, part, l, ref, rel, hk, b, c) in rows_of(r):
            if b:
                buried_all.append(f"{name(r)} {sec} {deck}.{part} {rel:+.1f}")
            if c:
                buried_heard.append(f"{name(r)} {sec} {deck}.{part} {rel:+.1f}")
            if part == "harmony" and hk and rel is not None and rel > 0 and sec in HEARD:
                harm_over_kick.append(f"{name(r)} {sec} {rel:+.1f}")
        for s in r.get("sections", []):
            for c in s.get("clashes", []):
                bands[c["band"]] = bands.get(c["band"], 0) + 1
                ps = sorted(x.split(".", 1)[1] for x in c["parts"])
                if c["band"] == "mid" and ps in (["harmony", "melody"], ["arp", "melody"], ["arp", "harmony"]):
                    mid_hl.append(f"{name(r)} {s['name']} {'/'.join(c['parts'])}")
                if c["band"] == "sub" and "kick" in ps and "bass" in ps:
                    sub_kb.append(f"{name(r)} {s['name']} {c['band']}")
                if c["band"] == "low" and "kick" in ps and "bass" in ps:
                    low_kb.append(f"{name(r)} {s['name']} {c['band']}")
    lufs = [r["song"]["lufs"] for r in ok if r["song"].get("lufs") is not None]
    tps = [r["song"]["tp"] for r in ok if r["song"].get("tp") is not None]
    acid = []
    for r in ok:
        if r["genre"] != "acid":
            continue
        for (sec, deck, part, l, ref, rel, hk, b, c) in rows_of(r):
            if part == "melody" and sec in ("drop", "drop2"):
                acid.append({"program": name(r), "section": sec, "voice": r["voices"].get("melody"), "lufs": l, "vs_kick": rel})
    return {
        "programs": len(rs),
        "errors": [name(r) for r in rs if "error" in r],
        "buried_heard": len(buried_heard),
        "buried_all": len(buried_all),
        "clashes_by_band": dict(sorted(bands.items())),
        "mid_chord_lead_clashes": len(mid_hl),
        "kick_bass_sub_clashes": len(sub_kb),
        "kick_bass_low_clashes": len(low_kb),
        "harmony_over_kick": len(harm_over_kick),
        "song_lufs_min": min(lufs) if lufs else None,
        "song_lufs_max": max(lufs) if lufs else None,
        "song_lufs_median": statistics.median(lufs) if lufs else None,
        "songs_outside_1lu": [f"{name(r)} {r['song']['lufs']}" for r in ok if r["song"].get("lufs") is not None and abs(r["song"]["lufs"] + 14) > 1.0],
        "worst_true_peak": max(tps) if tps else None,
        "true_peak_over_-1": [f"{name(r)} {r['song']['tp']}" for r in ok if r["song"].get("tp") is not None and r["song"]["tp"] > -1.0],
        "acid_lead": acid,
        "lists": {"buried_heard": buried_heard, "buried_all": buried_all, "mid_chord_lead": mid_hl, "kick_bass_sub": sub_kb, "kick_bass_low": low_kb, "harmony_over_kick": harm_over_kick},
    }


def resummarize(path):
    """Recompute OUT.json's summary (and OUT.csv) from its programs, without listening again."""
    d = json.load(open(path))
    d["summary"] = summary(d["programs"])
    write(re.sub(r"\.json$", "", path), d["version"], d["programs"], d["summary"])
    print(json.dumps({k: v for k, v in d["summary"].items() if k != "lists"}, indent=1))


def write(base, version, rs, summ):
    with open(base + ".json", "w") as f:
        json.dump({"version": version, "buried_db": BURIED_DB, "summary": summ, "programs": rs}, f, indent=1, sort_keys=True)
        f.write("\n")
    with open(base + ".csv", "w", newline="") as f:
        w = csv.writer(f, lineterminator="\n")
        w.writerow(["genre", "seed", "section", "deck", "part", "voice", "part_lufs", "kick_lufs", "vs_kick_db", "buried", "counted", "section_lufs", "section_tp", "song_lufs", "song_tp"])
        for r in rs:
            if "error" in r:
                w.writerow([r["genre"], r["seed"], "ERROR", "", "", "", "", "", "", "", "", "", "", "", ""])
                continue
            secl = {s["name"]: s for s in r["sections"]}
            for (sec, deck, part, l, ref, rel, hk, b, c) in rows_of(r):
                v = "/".join(r["voices"].get(part, [])) if part in PITCHED else ""
                w.writerow([r["genre"], r["seed"], sec, deck, part, v, l, ref, rel, int(b), int(c), secl[sec].get("lufs"), secl[sec].get("tp"), r["song"].get("lufs"), r["song"].get("tp")])


def main():
    if len(sys.argv) == 3 and sys.argv[1] == "--summarize":
        return resummarize(sys.argv[2])
    ap = argparse.ArgumentParser()
    ap.add_argument("--bs", required=True)
    ap.add_argument("--corpus", required=True)
    ap.add_argument("--prefix", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("pairs", nargs="?")
    ap.add_argument("-j", type=int, default=8)
    ap.add_argument("--main", action="store_true")
    a = ap.parse_args()
    pairs = [tuple(x.split(":")) for x in a.pairs.split(",")] if a.pairs else DEFAULT
    jobs = [(a.bs, a.corpus, a.prefix, g, s, a.main) for g, s in pairs]
    with ThreadPoolExecutor(a.j) as ex:
        rs = list(ex.map(one, jobs))
    summ = summary(rs)
    write(re.sub(r"\.(json|csv)$", "", a.out), a.prefix, rs, summ)
    s = {k: v for k, v in summ.items() if k != "lists"}
    print(json.dumps(s, indent=1))


main()
