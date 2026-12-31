#!/usr/bin/env python3
"""The silent no-op audit's cases: every feature the language accepts, as a base program and its variants.

    cases.py INSTRUMENTS.json > cases.jsonl

One JSON line a case: group (its first case is the base the others are compared with), id, text, page (False: not run on
the page's engine path), want: `differs` (the default), `same` (documented to change nothing) or `gain:DB` (the level
moves by that much).
"""
import json
import sys

inst = json.load(open(sys.argv[1]))
VOICES, KITS, FAMILIES = inst["voices"], inst["kits"], inst["families"]
HEAD = "#! beatscript 2\n"
OUT = []


def case(group, cid, text, want="differs", page=True):
    if group in AUDIBLE:
        text = text.replace("tempo 120\n", "tempo 90\n")
    OUT.append({"group": group, "id": cid, "text": text, "page": page, "want": want})


def prog(lines, bars=2, tempo=120, key="am", top=()):
    """One section of `bars` bars."""
    body = "".join(f"  {l}\n" for l in lines)
    return f"{HEAD}tempo {tempo}\nkey {key}\n" + "".join(f"{t}\n" for t in top) + f"section s {bars} bars {{\n{body}}}\narrange s\nend after s\n"


def flat(lines, bars=4, tempo=120, key="am"):
    """A program with no sections."""
    return f"{HEAD}tempo {tempo}\nkey {key}\n" + "".join(f"{l}\n" for l in lines) + f"end at bar {bars}\n"


def group(name, base, variants, page=True):
    case(name, "base", base, page=page)
    for v in variants:
        cid, text = v[0], v[1]
        case(name, cid, text, v[2] if len(v) > 2 else "differs", page)


# A default pad at 2 steps and 120 BPM is digital silence (report, finding 1), so its groups play at 90.
AUDIBLE = {"voice/harmony", "sound/harmony"}
TONAL = ["bass", "melody", "harmony", "arp"]
DRUM = ["kick", "snare", "hihat", "clap"]
NOTES = {"bass": "a1 ~ c2 e2", "melody": "a4 ~ c5 e5", "harmony": "[a3,c4,e4]*2 ~ [f3,a3,c4]*2 ~", "arp": "a4 c5 e5 a5"}

# --- 1. voices: every voice on every tonal role; the classes of equal PCM are the finding
for role in TONAL:
    pat = NOTES[role]
    group(f"voice/{role}", prog([f"deck B: {role} {pat}"], 1), [(f"inst={v}", prog([f"deck B: {role} {pat} inst={v}"], 1)) for v in VOICES], page=role == "melody")
for f in FAMILIES:
    pass
group("family/bass", prog(["deck B: bass a1 ~ c2 e2"], 1), [(f"inst={f}", prog([f"deck B: bass a1 ~ c2 e2 inst={f}"], 1)) for f in FAMILIES])
for role in DRUM:
    group(f"druminst/{role}", prog([f"deck A: {role} x ~ x x"], 1), [(f"inst={v}", prog([f"deck A: {role} x ~ x x inst={v}"], 1)) for v in KITS + ["sub-bass", "wobble-lead", "acid-bass", "resonator-bell", "voice-robot"]])

# --- 2. kits
for role in DRUM:
    group(f"kit/{role}", prog([f"deck A: {role} x ~ x x"], 1), [(f"kit={k}", prog([f"deck A: {role} x ~ x x kit={k}"], 1), "same" if k == "drums" else "differs") for k in KITS] + [("kit=synth:drums-808", prog([f"deck A: {role} x ~ x x kit=synth:drums-808"], 1))])
mixed = lambda a, b: prog([f"deck A: kick x ~ ~ ~ {a} | hihat ~ x ~ x {b}"], 1)
group("kit/mixed", mixed("", ""), [
    ("kick808 only", mixed("kit=drums-808", "")), ("hat808 only", mixed("", "kit=drums-808")), ("both808", mixed("kit=drums-808", "kit=drums-808")),
    ("kick808 hatcr78", mixed("kit=drums-808", "kit=drums-cr78")), ("both cr78", mixed("kit=drums-cr78", "kit=drums-cr78")), ("kick808 hatdrums", mixed("kit=drums-808", "kit=drums"))])
two = lambda a, b: f"{HEAD}tempo 120\nsection sa 2 bars {{\n  deck A: kick x x x x {a}\n}}\nsection sb 2 bars {{\n  deck A: kick x x x x {b}\n}}\narrange sa sb\nend after sb\n"
group("kit/sections", two("", ""), [("808 then none", two("kit=drums-808", "")), ("808 then drums", two("kit=drums-808", "kit=drums")), ("none then 808", two("", "kit=drums-808")), ("808 both", two("kit=drums-808", "kit=drums-808")), ("808 then cr78", two("kit=drums-808", "kit=drums-cr78"))])

# --- 3. sound=
OPTS = ["own", "synth", "synth:wobble-lead", "inst:wobble-lead", "synth:acid-bass", "inst:resonator-bell", "synth:reese", "cat:piano", "cat:strings", "cat:nosuchthing", "sf:nosuchthing", "kit:drums-808", "kit:nosuchkit"]
for role in TONAL:
    group(f"sound/{role}", prog([f"deck B: {role} {NOTES[role]}"], 1), [(f"sound={o}", prog([f"deck B: {role} {NOTES[role]} sound={o}"], 1), "same" if o == "own" else "differs") for o in OPTS])
for role in DRUM:
    group(f"sound/{role}", prog([f"deck A: {role} x ~ x x"], 1), [(f"sound={o}", prog([f"deck A: {role} x ~ x x sound={o}"], 1), "same" if o == "own" else "differs") for o in OPTS + ["synth:drums-808", "inst:drums-808"]])
group("sound/with-inst", prog(["deck B: melody a4 ~ c5 e5 inst=pwm-lead"], 1), [(f"sound={o}", prog([f"deck B: melody a4 ~ c5 e5 inst=pwm-lead sound={o}"], 1), "same" if o == "own" else "differs") for o in ["own", "synth", "synth:wobble-lead", "inst:resonator-bell"]])
twos = lambda a, b: f"{HEAD}tempo 120\nsection sa 2 bars {{\n  deck B: melody a4 c5 e5 a5 {a}\n}}\nsection sb 2 bars {{\n  deck B: melody a4 c5 e5 a5 {b}\n}}\narrange sa sb\nend after sb\n"
group("sound/sections", twos("", ""), [("wobble then none", twos("sound=synth:wobble-lead", "")), ("wobble then own", twos("sound=synth:wobble-lead", "sound=own")), ("none then wobble", twos("", "sound=synth:wobble-lead"))])

# --- 4. part parameters, on one voice of each engine family
ENG = {"default": "", "table": "inst=wobble-lead", "sub": "inst=sub-bass", "pluck": "inst=acoustic-guitar", "formant": "inst=voice-robot", "acid": "inst=acid-bass", "acid-square": "inst=acid-square", "resonator": "inst=resonator-string", "bell": "inst=resonator-bell"}
if "acoustic-guitar" not in VOICES:
    ENG["pluck"] = "inst=" + next(v for v in VOICES if "guitar" in v or "pluck" in v)
if "voice-robot" not in VOICES:
    ENG["formant"] = "inst=" + next(v for v in VOICES if v.startswith("voice-"))
P = {
    "vel": ["vel=40", "vel=90", "vel=127", "vel=40..120"], "oct": ["oct=0", "oct=5"], "len": ["len=1", "len=4", "len=12"],
    "decay": ["decay=60", "decay=400", "decay=3000"], "pitch-drop": ["pitch-drop=3", "pitch-drop=24"], "gain": ["gain=-12db", "gain=-6db", "gain=+6db", "gain=+12db"],
    "swing": ["swing=0.3", "swing=1"], "cutoff": ["cutoff=60", "cutoff=1500", "cutoff=9000"], "res": ["res=0", "res=100"], "env": ["env=0", "env=100"],
    "accent": ["accent=0", "accent=100"], "drive": ["drive=40", "drive=100"], "tone": ["tone=0", "tone=50"],
    "bright": ["bright=5", "bright=95"], "structure": ["structure=0", "structure=95"], "mix": ["mix=0", "mix=100"], "exciter": ["exciter=noise", "exciter=impulse"], "glide": ["glide=30", "glide=300"],
}
for e, i in ENG.items():
    for p, vals in P.items():
        pat = "x x ~ x ~ x x! ~ x x ~ ~ x! ~ x ~" if p in ("oct", "accent", "swing") else ("a2^ e3 a2 ~ c3^ g3 ~ ~" if p == "glide" else "a2 ~ e3! ~")
        group(f"param/{p}/{e}", prog([f"deck B: bass {pat} {i}"], 1), [(v, prog([f"deck B: bass {pat} {i} {v}"], 1)) for v in vals], page=e in ("default", "acid", "resonator"))
for r in DRUM:
    for p in ("vel", "len", "gain", "swing"):
        group(f"param/{p}/{r}", prog([f"deck A: {r} x x x x! x x x x x x x x x x x x"], 1), [(v, prog([f"deck A: {r} x x x x! x x x x x x x x x x x x {v}"], 1)) for v in P[p]])
# gain= beside another part, and the same thing said with vel=
bed = "kick x ~ x ~"
for r, d, pat in [("bass", "A", "a1 a1 a1 a1"), ("harmony", "A", "[a3,c4,e4] ~ ~ ~ len=4"), ("hihat", "A", "x x x x x x x x"), ("melody", "A", "a4 c5 e5 a5")]:
    group(f"gain-in-mix/{r}", prog([f"deck A: {bed} | {r} {pat}"], 2), [(v, prog([f"deck A: {bed} | {r} {pat} {v}"], 2)) for v in P["gain"]])
group("seed", prog(["deck B: melody markov(am, 0.8)"], 2), [("seed=1", prog(["deck B: melody markov(am, 0.8) seed=1"], 2)), ("seed=2", prog(["deck B: melody markov(am, 0.8) seed=2"], 2))])
group("seed/chance", prog(["deck A: hihat x*16?0.5"], 2), [("seed=1", prog(["deck A: hihat x*16?0.5 seed=1"], 2)), ("seed=2", prog(["deck A: hihat x*16?0.5 seed=2"], 2))])
group("seed/plain", prog(["deck A: hihat x*16"], 2), [("seed=1", prog(["deck A: hihat x*16 seed=1"], 2))])
group("voice-lead", prog(["deck B: harmony <i VI III VII> len=4"], 4), [("on", prog(["deck B: harmony <i VI III VII> len=4 voice-lead"], 4)), ("off", prog(["deck B: harmony <i VI III VII> len=4 voice-lead=off"], 4), "same")])
group("voice-lead/arp", prog(["deck B: arp <i VI III VII>"], 4), [("on", prog(["deck B: arp <i VI III VII> voice-lead"], 4)), ("on call", prog(["deck B: arp <arp(i,up,8) arp(VI,up,8)> voice-lead"], 4))])
group("voice-lead/chordcalls", prog(["deck B: harmony <chord(am) chord(f) chord(c) chord(g)> len=4"], 4), [("on", prog(["deck B: harmony <chord(am) chord(f) chord(c) chord(g)> len=4 voice-lead"], 4))])
group("voice-lead/notes", prog(["deck B: harmony <[a3,c4,e4] [f3,a3,c4] [c4,e4,g4]> len=4"], 3), [("on", prog(["deck B: harmony <[a3,c4,e4] [f3,a3,c4] [c4,e4,g4]> len=4 voice-lead"], 3))])
for v, p in [("late", ["late=20", "late=-10..10", "late=0..30"]), ("strum", ["strum=20", "strum=-20", "strum=3..9"]), ("tilt", ["tilt=60", "tilt=-60"])]:
    group(f"param/{v}/harmony", prog(["deck B: harmony chord(am9) ~ chord(d13) ~"], 1), [(x, prog([f"deck B: harmony chord(am9) ~ chord(d13) ~ {x}"], 1)) for x in p])
group("param/late/hihat", prog(["deck A: hihat x*8"], 1), [(x, prog([f"deck A: hihat x*8 {x}"], 1)) for x in ("late=20", "late=-10..10")])
group("route", prog(["deck B: bass a1 ~ c2 e2"], 1), [("td3", prog(["deck B: bass a1 ~ c2 e2 route=td3"], 1))])
# the same knobs on a voice picked with sound=
group("param/cutoff/sound-acid", prog(["deck B: bass a1 a1! c2 e2 sound=synth:acid-bass"], 1), [(v, prog([f"deck B: bass a1 a1! c2 e2 sound=synth:acid-bass {v}"], 1)) for v in ["cutoff=2000", "res=0", "drive=90"]])

# --- 5. marks, on each engine
for e, i in ENG.items():
    b = "a2 ~ c3 ~ e3 ~ a3 ~"
    group(f"marks/{e}", prog([f"deck B: bass {b} {i}"], 1), [(n, prog([f"deck B: bass {p} {i}"], 1)) for n, p in [("accent", "a2! ~ c3 ~ e3 ~ a3 ~"), ("ghost", "a2. ~ c3 ~ e3 ~ a3 ~"), ("slide", "a2^ ~ c3 ~ e3 ~ a3 ~"), ("flam", "a2& ~ c3 ~ e3 ~ a3 ~"), ("ratchet2", "a2:2 ~ c3 ~ e3 ~ a3 ~"), ("ratchet8", "a2:8 ~ c3 ~ e3 ~ a3 ~")]], page=False)
    group(f"accent-at-full/{e}", prog([f"deck B: bass a2 ~ c3 ~ {i} vel=127"], 1), [("accent", prog([f"deck B: bass a2! ~ c3 ~ {i} vel=127"], 1))], page=False)
for r in DRUM:
    group(f"marks/{r}", prog([f"deck A: {r} x ~ x ~"], 1), [(n, prog([f"deck A: {r} {p} ~ x ~"], 1)) for n, p in [("accent", "x!"), ("ghost", "x."), ("slide", "x^"), ("flam", "x&"), ("ratchet2", "x:2"), ("ratchet8", "x:8")]])

# --- 6. generators and transforms
m = "[a4 c5 ~ e5 g5 ~ a5 ~]"
B = lambda p, bars=4, x="": prog([f"deck B: melody {p}{x}"], bars)
group("transform", B(m), [(p, B(p)) for p in [
    f"transpose({m}, 5)", f"octave({m}, 1)", f"reverse({m})", f"rotate({m}, 2)", f"every(2, {m})", f"every(2, {m}, [a4 a4 a4 a4])", f"degrade({m}, 0.5)", f"degrade({m}, 0.5, 3)", f"degrade({m}, 0.5, 4)",
    f"slow({m}, 2)", f"fast({m}, 2)", f"humanize({m}, 3)", f"humanize({m}, 3, 40)", f"humanize({m}, 4, 40)", f"maybe({m}, 0.4)", f"maybe({m}, 0.4, 9)", f"rests({m})", f"rests({m}, [a3 a3 a3 a3 a3 a3 a3 a3])",
    f"vary({m}, 0.6, 7)", f"vary({m}, 0.6, 8)", f"vary({m}, 1, 7, 2)", f"ply({m}, 2)", f"palindrome({m})", f"iter({m}, 4)", f"off({m}, 2)", f"off({m}, 2, 7)", f"poly({m}, [c4 d4 e4])", f"poly(4, {m}, [c4 d4 e4])",
    "arp(am7, up, 8)", "arp(am7, down, 8)", "arp(am7, updown, 8)", "arp(am7, up, 4)", "arp(am7, up, 8, shift=2)", "arp(am7, up, on=e(3,8))", "arp(am7, up, on=e(5,8))", "chord(am7)", "chord(am7, 5)", "chord(V7)",
    "comp(<am9 d13>, [x ~ x x])", "comp(<am9 d13>, [x ~ x x], push=4)", "comp(<am9 d13>, [1 ~ 5 7])", "comp(<am9 d13>, [1 5 5 5], land=root)", "comp(<am9 d13>, [1 5], low=e3)", f"fit({m}, <a#m7 e7b9>)", f"pick(1, {m}, [a4 a4])", f"fit({m}, rich(<a#m7 e7b9>, 0.9))",
    "markov(am, 0.5)", "markov(0.5)", "markov(am, 0.9)", "markov(am, 0.5, 3)", "markov(am, 0.5, 4)", "markov(0.5, 3, shift=2)", "e(3,8)", "e(3,8,2)", "e(5,8)", "against(3, 4)", "against(3, 5)", "choose [a4 c5 e5] weights 3 1 1", "choose [a4 c5 e5] weights 3 1 1 seed=4", "choose [a4 c5 e5] weights 1 1 9 seed=4",
    "deg(1 b3 5' ~)", "deg(1 3 5 ~)", "deg(1 #4 5, ~)", "1 3 5 8", "i ~ ~ ~", "V7 ~ ~ ~", "V7/7 ~ ~ ~", "V7/3 ~ ~ ~", "a4~3 e5", "[a4,c5] e5", "<a4 c5>", "a4*4", "a4*8", "a4*8?0.5", "a4*8?"]], page=False)
group("numeral/harmony", prog(["deck B: harmony V7 len=4"], 1), [(p, prog([f"deck B: harmony {p} len=4"], 1)) for p in ["V7/3", "V7/5", "V7/7", "V", "bVII", "ii°"]], page=False)
group("cycle", prog(["deck A: hihat x x ~ x"], 3), [(f"/{n}", prog([f"deck A: hihat/{n} x x ~ x"], 3)) for n in (12, 8, 32)] + [("/16", prog(["deck A: hihat/16 x x ~ x"], 3), "same")], page=False)

# --- 7. settings
beat = ["deck A: kick x x x x | hihat x*16", "deck B: bass a1 ~ c2 e2"]
group("setting/swing", flat(beat, 2), [(f"swing {s}", flat([f"swing {s}"] + beat, 2)) for s in ("0.2", "0.6", "1")])
group("setting/tempo", flat(beat, 2), [(f"tempo {t}", flat(beat, 2, t)) for t in (60, 90, 180)])
group("setting/key", flat(["deck B: bass x x 3 5 | harmony <i VI> len=4 | melody markov(0.6, 3)"], 2, key="am"), [(k, flat(["deck B: bass x x 3 5 | harmony <i VI> len=4 | melody markov(0.6, 3)"], 2, key=k)) for k in ("dm", "c", "a:dorian")])
group("setting/key/notes", flat(["deck B: bass a1 ~ c2 e2"], 2, key="am"), [("dm", flat(["deck B: bass a1 ~ c2 e2"], 2, key="dm"))])
group("section/key", prog(["deck B: harmony <i VI> len=4"], 2), [("dm", prog(["key dm", "deck B: harmony <i VI> len=4"], 2))])
S3 = lambda t: f"{HEAD}tempo 120\nsection a1x 2 bars {{\n  deck A: kick x x x x\n}}\nsection b1x 2 bars {{\n  {t}deck A: kick x x x x\n}}\nsection c1x 2 bars {{\n  tempo 120\n  deck A: kick x x x x\n}}\narrange a1x b1x c1x\nend after c1x\n"
group("tempo/section", S3(""), [("90", S3("tempo 90\n  ")), ("ramp", S3("tempo 120 -> 80 over 2 bars\n  ")), ("ramp exp", S3("tempo 120 -> 80 over 2 bars exp\n  ")), ("ramp log", S3("tempo 120 -> 80 over 2 bars log\n  ")), ("ramp s-curve", S3("tempo 120 -> 80 over 2 bars s-curve\n  ")), ("ramp step", S3("tempo 120 -> 80 over 2 bars step 3\n  "))])
group("tempo/timed", flat(["deck A: kick x x x x"], 6), [("at bar 2", flat(["deck A: kick x x x x", "at bar 2: tempo 90"], 6)), ("at bar 2 ramp", flat(["deck A: kick x x x x", "at bar 2: tempo 120 -> 90 over 2 bars"], 6)), ("control:", flat(["deck A: kick x x x x", "at bar 2: control: tempo 90"], 6))])

# --- 8. control lines: every action on every target, on a broad bed on both decks
BED = ["deck A: kick x x x x | snare ~ x ~ x | hihat x*16", "deck B: bass a1 a1 c2 e2 inst=acid-bass | harmony [a3,c4,e4] inst=detuned-saw"]
L = lambda *ls, bars=4: prog(BED + list(ls), bars)
VALS = {
    "filter lp": ["300", "2k", "20k"], "filter hp": ["200", "3k", "20"], "delay": ["0.2", "0.7"], "reverb": ["0.2", "0.8"], "crush": ["0.3", "1"], "drive": ["0", "0.3", "0.9"], "resonance": ["0.5", "1"],
    "level": ["0.2", "0.5", "1"], "low": ["0", "1"], "mid": ["0", "1"], "high": ["0", "1"], "trim": ["-6db", "+6db"],
}
for t in ("deck A", "deck B", "master"):
    for a, vals in VALS.items():
        if t == "master" and a in ("low", "mid", "high"):
            vals = ["-9db", "9db"]
        group(f"control/{t}/{a}", L(), [(v, L(f"{t}: {a} {v}"), "same" if (a, v) == ("drive", "0") else "differs") for v in vals])
    group(f"control/{t}/filter off", L(f"{t}: filter lp 300"), [("then off", L(f"{t}: filter lp 300", f"at bar 2: {t}: filter off")), ("then open", L(f"{t}: filter lp 300", f"at bar 2: {t}: filter open"))])
    group(f"control/{t}/resonance+filter", L(f"{t}: filter lp 800"), [(v, L(f"{t}: filter lp 800", f"{t}: resonance {v}")) for v in ("0.3", "0.9")])
    group(f"control/{t}/resonator", L(), [("on", L(f"{t}: resonator c3 0.5")), ("body only", L(f"{t}: resonator bell")), ("decay only", L(f"{t}: resonator decay 0.9"))])
    R0 = f"{t}: resonator c3 0.6"
    group(f"control/{t}/resonator knobs", L(R0), [(v, L(R0, f"{t}: resonator {v}"), "same" if v == "string" else "differs") for v in ("string", "bell", "bar", "membrane", "decay 0.1", "decay 0.95", "bright 0.05", "bright 0.95", "a4 0.6")] + [("off at 2", L(R0, f"at bar 2: {t}: resonator off")), ("ramp", L(f"{t}: resonator c3 0 -> 0.9 over 4 bars"))])
for a, vals in {"comp": ["0.5", "1", "on"], "loudness": ["-20lufs", "-8lufs", "off"], "limit": ["-6dbtp", "-1dbtp", "off"], "tape": ["0.3", "1", "off"], "tilt": ["-1", "1", "dark", "bright", "flat"], "noise": ["0.3", "1", "off"], "trim": ["-12db", "+12db"]}.items():
    group(f"control/master/{a}", L(), [(v, L(f"master: {a} {v}"), "same" if v in ("off", "flat", "-1dbtp") and not (a == "limit" and v == "off") else "differs") for v in vals])
group("control/master/auto", L(), [("on is the default", L("master: auto on"), "same"), ("off", L("master: auto off")), ("its own master", L("master: comp 0.5"))])
group("control/master/limit hot", L("master: trim +12db"), [("off", L("master: trim +12db", "master: limit off")), ("-6dbtp", L("master: trim +12db", "master: limit -6dbtp"))])
group("control/crossfader", L(), [(v, L(f"crossfader {v}"), "same" if v == "0.5" else "differs") for v in ("0", "0.25", "0.5", "1")] + [("control: 0", L("control: crossfader 0")), ("ramp", L("crossfader 0 -> 1 over 4 bars"))])

# ramps, shapes and lfos on each action that takes a change
MOVES = {"filter lp": ("300", "8k"), "filter hp": ("30", "4k"), "delay": ("0", "0.8"), "reverb": ("0", "0.8"), "crush": ("0", "0.9"), "drive": ("0", "0.8"), "resonance": ("0", "0.9"), "level": ("0.1", "1"), "low": ("0", "1"), "mid": ("0", "1"), "high": ("0", "1"), "trim": ("-6db", "+6db"), "comp": ("0", "1"), "tape": ("0", "1"), "tilt": ("-1", "1"), "noise": ("0", "1")}
for t in ("deck A", "master"):
    for a, (x, y) in MOVES.items():
        if t != "master" and a in ("comp", "tape", "tilt", "noise"):
            continue
        db = t == "master" and a in ("low", "mid", "high")  # (a deck's bands are knobs, the master's are dB)
        x, y = ("-9db", "9db") if db else (x, y)
        pre = [f"{t}: filter lp 900"] if a == "resonance" else []
        ls = [("ramp", f"{t}: {a} {x} -> {y} over 4 bars"), ("ramp down", f"{t}: {a} {y} -> {x} over 4 bars"), ("exp", f"{t}: {a} {x} -> {y} over 4 bars exp"), ("log", f"{t}: {a} {x} -> {y} over 4 bars log"), ("s-curve", f"{t}: {a} {x} -> {y} over 4 bars s-curve"), ("step 4", f"{t}: {a} {x} -> {y} over 4 bars step 4")]
        c, d = {"filter lp": ("2k", "1500"), "filter hp": ("1k", "900"), "trim": ("0", "6"), "tilt": ("0", "0.9")}.get(a, ("0", "8") if db else ("0.5", "0.4"))
        ls += [(f"lfo {w}", f"{t}: {a} lfo {w} 1 bar center={c} depth={d}") for w in ("sine", "tri", "square", "saw")]
        ls += [("lfo phase", f"{t}: {a} lfo sine 1 bar center={c} depth={d} phase=0.5"), ("lfo over", f"{t}: {a} lfo sine 1 bar center={c} depth={d} over 2 bars"), ("lfo 2 bars", f"{t}: {a} lfo sine 2 bars center={c} depth={d}")]
        group(f"move/{t}/{a}", L(*pre), [(n, L(*pre, l)) for n, l in ls])

# --- 9. time words
F = "master: filter lp 200"
group("time", prog(BED, 20), [(n, prog(BED + [l], 20)) for n, l in [
    ("none", F), ("at bar 4", f"at bar 4: {F}"), ("at bar 4 beat 2", f"at bar 4 beat 2: {F}"), ("at bar 4 for 2", f"at bar 4 for 2 bars: {F}"), ("at bar 4 for 2 beats", f"at bar 4 for 2 beats: {F}"), ("every 4 for 1", f"every 4 bars for 1 bars: {F}"),
    ("every 4 from 2 for 1", f"every 4 bars from 2 for 1 bars: {F}"), ("every 2 beats for 1 beats", f"every 2 beats for 1 beats: {F}"), ("on phrase for 2", f"on phrase for 2 bars: {F}"), ("on next bar", f"on next bar: {F}"), ("on next phrase", f"on next phrase: {F}"), ("on next phrase 16", f"on next phrase 16: {F}"), ("for 4", f"for 4 bars: {F}")]])
AB = lambda l: f"{HEAD}tempo 120\nkey am\n{l}\nsection sa 4 bars {{\n  {BED[0]}\n  {BED[1]}\n}}\nsection sb 4 bars {{\n  {BED[0]}\n  {BED[1]}\n}}\narrange sa sb\nend after sb\n"
group("time/sections", AB("# none"), [("after sa", AB(f"after sa: {F}")), ("before sb 2 bars", AB(f"before sb 2 bars: {F}")), ("before sb 2 beats", AB(f"before sb 2 beats: {F}")), ("top level", AB(F)), ("before sb for 1", AB(f"before sb 2 bars for 1 bars: {F}"))])
for n, l in [("filter", "master: filter lp 300"), ("reverb", "master: reverb 0.6"), ("delay", "deck A: delay 0.6"), ("crush", "master: crush 0.6"), ("crush deck", "deck A: crush 0.6"), ("drive", "deck A: drive 0.6"), ("mute", "deck A: mute"), ("resonance", "master: resonance 0.8"), ("trim", "deck A: trim -6db"), ("mtrim", "master: trim -12db"), ("comp", "master: comp 1"), ("tape", "master: tape 1"), ("tilt", "master: tilt dark"), ("noise", "master: noise 1"), ("mlow", "master: low 9db"), ("limit", "master: limit -12dbtp"), ("loudness", "master: loudness -30lufs"), ("resonator", "deck A: resonator c3 0.6"), ("mute kick", "deck A: mute kick"), ("solo kick", "deck A: solo kick"), ("mute drums", "deck A: mute drums"), ("solo bass", "deck B: solo bass"), ("stop", "deck A: stop"), ("loop", "deck A: loop 1 beats"), ("duck", "duck B under A.kick 12db"), ("mix", "mix { A level 0.2 }")]:
    group(f"hold/{n}", prog(BED, 8), [("held to end", prog(BED + [f"at bar 2: {l}"], 8)), ("for 2", prog(BED + [f"at bar 2 for 2 bars: {l}"], 8))])

# --- 10. macros and moves
MACROS = "riser tape_stop spin_back verb_freeze cut double-drop filter filter-res build-crush phaser-drone delay wash cathedral stutter pump beat-repeat half_time double_time tempo-anchor drop breakdown octave-up octave-down pitch-bend ping-pong auto-pan mono hard-left hard-right tighten loosen pulse feel-chill feel-drive feel-ambient feel-euphoric feel-build feel-wind-down feel-reset".split()
OWN = ("cut", "double-drop")
for d in ("A", "B"):
    group(f"macro/{d}", prog(BED, 6), [(i, prog(BED + [f"at bar 1: macro {i} on {d}" + ("" if i in OWN else " over 2 bars")], 6)) for i in MACROS])
group("macro/none", prog(BED, 6), [(i, prog(BED + [f"at bar 1: macro {i} on A"], 6)) for i in MACROS])
MV = ["filter_exit", "echo_out", "loop_roll", "bass_swap", "phrase_sync", "vocoder_handoff"]
group("move/kinds", prog(BED, 12), [(f"{k}", prog(BED + [f"at bar 1: move {k} on A over 2 bars"], 12)) for k in MV] + [("bass_swap on B", prog(BED + ["at bar 1: move bass_swap on B over 2 bars"], 12))], page=False)
group("booth", prog(BED, 6), [(l, prog(BED + [f"at bar 2: {l}"], 6)) for l in ["swap pairs", "swap pairs with echo_out", "load pair dnb:2602", "queue next", "queue jump 2", "deck B: load techno:42", "deck B: sync"]])
group("dj", prog(BED, 6), [(l, prog(BED + [f"at bar 2: {l}"], 6)) for l in ["deck A: mute", "deck A: stop", "deck A: mute drums", "deck A: solo drums", "deck B: solo bass", "deck B: solo other", "deck B: mute bass", "deck B: mute other", "deck B: mute vocals", "deck A: mute kick", "deck A: mute hihat", "deck A: solo kick", "deck A: solo snare", "deck B: mute harmony", "deck A: loop 1 beats", "deck A: loop 4 beats", "deck A: loop 1/2 beats", "deck A: jump -2 beats", "deck A: jump 1 bars"]])
group("dj/undo", prog(BED + ["deck A: mute", "deck B: stop"], 6), [("unmute", prog(BED + ["deck A: mute", "deck B: stop", "at bar 2: deck A: unmute"], 6)), ("play", prog(BED + ["deck A: mute", "deck B: stop", "at bar 2: deck B: play"], 6))])
group("dj/undo role", prog(BED + ["deck A: mute drums"], 6), [("unmute drums", prog(BED + ["deck A: mute drums", "at bar 2: deck A: unmute drums"], 6)), ("unmute kick", prog(BED + ["deck A: mute drums", "at bar 2: deck A: unmute kick"], 6))])

# --- 11. duck and mix
group("duck", prog(BED), [(l, prog(BED + [l])) for l in ["duck B under A.kick 3db", "duck B under A.kick 12db", "duck B under A.kick 24db", "duck B under A.kick 12db release=60ms", "duck B under A.kick 12db release=500ms", "duck B under A.kick 12db attack=2ms", "duck B under A.kick 12db attack=60ms", "duck A under B.bass 12db"]])
group("mix", prog(BED), [(l, prog(BED + [f"mix {{ {l} }}"])) for l in ["A level 0.3", "B level 0.3", "A eq low -12", "A eq low 6", "A eq mid -12", "A eq mid 6", "A eq high -12", "A eq high 6", "A eq low -24", "master level 0.4"]])

# --- 12. do: inserts, vocoder, fx, tricks, freeze, wheel, effects
INS = {"filter.sweep": None, "filter.res": "filter.sweep=0.3", "filter.mix": "filter.sweep=0.3", "crush.bits": "crush.mix=1", "crush.rate": "crush.mix=1", "crush.mix": None, "delay.time": "delay.mix=0.6", "delay.feedback": "delay.mix=0.6", "delay.tone": "delay.mix=0.6", "delay.spread": "delay.mix=0.6", "delay.mix": None, "reverb.size": "reverb.mix=0.6", "reverb.tone": "reverb.mix=0.6", "reverb.mix": None}
for t in ("A", "Master"):
    for p, pre in INS.items():
        eff = p.split(".")[0]
        base = [f"do inserts on target={t} effect={eff}"]
        if pre:
            k, v = pre.split("=")
            base.append(f"do inserts set target={t} param={k} value={v}")
        group(f"do/inserts/{t}/{p}", L(*base), [(v, L(*base, f"do inserts set target={t} param={p} value={v}")) for v in ("0.1", "0.9")])
group("do/vocoder", L(), [(l, L(l)) for l in ["vocoder set carrier=B modulator=A on=true mix=1", "vocoder set carrier=B modulator=A on=true mix=0.3", "vocoder set carrier=B modulator=A on=true mix=1 insert=true", "vocoder set carrier=synth modulator=A on=true mix=1", "vocoder set carrier=B modulator=A on=true mix=1 bands=8", "vocoder set carrier=B modulator=A on=true mix=1 bands=32"]])
TR = "stutter pump filter delay wash riser half_time double_time tape_stop spin_back verb_freeze".split()
group("do/trick", L(), [(k, L(f"at bar 1 for 2 bars: trick on deck=A kind={k}")) for k in TR])
group("do/freeze", L(), [("phrase", L("at bar 1: freeze phrase bars=1")), ("on", L("at bar 1 for 1 bars: freeze on"))])
group("do/fx", L(), [(p, L(f"do fx set param={p} value=0.9")) for p in ("drive", "reverb", "delay", "crush", "flanger", "phaser", "chorus", "width")])
group("do/mixer", L(), [("filter 0.2", L("do mixer deck=A filter=0.2")), ("gain 0.2", L("do mixer deck=A gain=0.2")), ("volume 0.2", L("do mixer deck=A volume=0.2"))])
group("do/effects", L(), [("fire", L("at bar 1: do effects fire target=A id=octave-up bars=2"))])
group("wheel", L(), [(n, L(*ls)) for n, ls in [("play", ["wheel load preset=b3", "wheel play"]), ("play key", ["wheel key root=C transpose=2", "wheel play"]), ("seq", ['wheel sequence notes="C E G B"', "wheel play"]), ("play only", ["wheel play"]), ("level", ["wheel play", "wheel level db=-12"]), ("motor", ["wheel play", "wheel motor on=true speed=8"])]])

# --- 13. sing
SB = ["deck A: kick x ~ x ~", "deck B: melody [a4 c5 e5 c5]"]
SING = lambda l: prog(SB + [f"deck B: {l}"], 4)
group("sing", prog(SB, 4), [(l, SING(l)) for l in ['sing "lamps in the harbor" on melody'] + [f'sing "lamps in the harbor" on melody voice={v}' for v in "robot robot-choir android choir-aah choir-ooh soprano bass-choir talkbox klatt klatt-robot alto tenor baritone bass".split()] + ['sing "lamps in the harbor" on melody bars=2', 'sing "lamps in the harbor" on melody key=dm', 'sing "/l ae m p s/ _ h aa r b er/" on melody', "sing @hands_up on melody"]])
group("sing/timed", prog(SB, 4), [("at bar 2", prog(SB + ['at bar 2: deck B: sing "lamps in the harbor" on melody'], 4)), ("no target", prog(SB + ['sing "lamps in the harbor" on melody'], 4)), ("do vocal", prog(SB + ['vocal create "robots on the road" bars=2'], 4))])

# --- 14. structure: arrange mutations, evolve, shift, stack and then, placed parts, guards, ends
MUT = lambda op, pat="[1 3! ~ 5 ~ 8 1 ~]", more="": f"{HEAD}tempo 120\nkey am\nlet pat = {pat}\nlet other = [5 ~ 5 5 ~ ~ 3 1]\n{more}section one 2 bars {{\n  deck B: melody pat inst=detuned-saw\n}}\nsection two 2 bars {{\n  deck B: melody pat inst=detuned-saw\n}}\narrange {{\n  one\n  {op}\n  two\n}} end\n"
OPS = "rot 2|rev|swap|mirror|shuffle|thin 0.5|fill 0.9|euclid 3|half|double|stutter 4|ratchet 0.9|swing 1|up 2|down 2|oct 1|invert|drift 0.9|vel 2|vel -1|accent 0.9|morph other 0.9|xfer other|mask other|grow|decay|jux rev|spread|voice 1".split("|")
group("mutation", MUT("# none"), [(o, MUT(f"~ pat {o}")) for o in OPS], page=False)
group("mutation/chords", MUT("# none", "<chord(am7) chord(g7)>"), [(o, MUT(f"~ pat {o}", "<chord(am7) chord(g7)>")) for o in ("up 1", "oct 1", "voice 1", "spread", "invert")], page=False)
group("mutation/@", MUT("# none"), [("@", MUT("@ pat rev")), ("~2", MUT("~2 pat rev"))], page=False)
group("mutation/loop", MUT("~ pat rot 1"), [("loop 2", MUT("~ pat rot 1").replace("} end", "} loop 2 then end"))], page=False)
EV = lambda r: prog(["deck B: melody [a4 c5 ~ e5 ~ g5 ~ ~] | bass [a1 ~ e2 ~]", "deck A: kick x ~ x ~ | hihat x*8"] + (["evolve every 1 bars {", f"  {r}", "}"] if r else []), 4)
group("evolve", EV(""), [(r, EV(r)) for r in ["melody: rotate 1", "melody: reverse", "melody: transpose 3", "melody: transpose <0 5 7>", "melody: octave 1", "melody: invert", "hihat: thin 0.4", "hihat: thin 0.4 seed=3", "kick: fill 0.8", "kick: fill 0.8 seed=3", "melody: slow 2", "melody: fast 2", "deck A: rotate 1", "bass: invert when gen % 2 == 1", "melody: rotate 1\n  stop when gen == 1", "melody: rotate 1\n  for 2 gens"]])
group("shift", L(), [(f"shift {n}", L(f"deck A: shift {n}")) for n in ("2", "-1", "15")] + [("shift 0", L("deck A: shift 0"), "same")])
group("placed", prog([BED[0]], 4), [("at bar 1 for 2", prog([BED[0], "at bar 1 for 2 bars: deck B: bass a1 a1 c2 e2"], 4)), ("at bar 2", prog([BED[0], "at bar 2: deck B: bass a1 a1 c2 e2"], 4))])
group("guard", L(), [("false", L("master: filter lp 200 when 1 == 2"), "same"), ("true", L("master: filter lp 200 when 1 == 1")), ("knob", L("master: filter lp 200 + knob(1) * 400"))])
group("repeat", L(), [("repeat 4 every 1", L("repeat 4 every 1 bars {", "  master: filter lp 300 + $i * 900", "}"))])
C = lambda a, e="": f"{HEAD}tempo 120\nkey am\nsection groove 2 bars {{\n  deck A: kick x x x x\n}}\nsection wash 2 bars {{\n  deck B: harmony [a3,c4,e4] len=4\n}}\narrange {a}\n{e}\n"
group("compose", C("groove wash"), [("stack", C("stack(groove, wash)")), ("then", C("then(groove, wash)"), "same"), ("silence", C("groove silence wash"), "same"), ("twice", C("groove groove wash")), ("end after groove", C("groove wash", "end after groove"))])
group("arrange/named", f"{C('main: groove wash end')}arrange alt: wash groove end\n", [("start alt", f"{C('main: groove wash end')}arrange alt: wash groove end\nstart alt\n")])

# --- 15. swing, jux and what the engine's own groove does with them
group("jux", MUT("~ pat rot 0"), [("jux rev", MUT("~ pat jux rev"))])

json.dump
for c in OUT:
    print(json.dumps(c))
print(f"{len(OUT)} cases, {len({c['group'] for c in OUT})} groups", file=sys.stderr)
