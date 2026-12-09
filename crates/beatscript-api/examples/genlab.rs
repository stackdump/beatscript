//! genlab: measure programs, and print the seeded generator's over a grid, for comparing the generator with programs
//! written by hand (it measured seeded@4 against 84 assistant-written programs before seeded@5 was written: CHANGELOG,
//! 2026-12-05). A dev tool: nothing in the site or the CLI calls it. `call_response` compares the rhythm of a melody's
//! halves only, not their pitches.
//!
//!   cargo run --release -p beatscript-api --example genlab -- gen --version 4 --seeds 1-8 --lengths short,standard,long \
//!       [--genres techno,house] [--endings end,loop] --out DIR
//!   cargo run --release -p beatscript-api --example genlab -- stats FILE...      (one JSON object a line)
//!
//! `stats` reads each program as `check` does (the web env, so every voice and kit the site has resolves) and measures its
//! structure: sections, the arrange, the moves (sweeps, macros, mutations, evolve), and the notes bar by bar off the compiled
//! timeline (variation, fills, motifs, the bass against the kick, half time, novelty). Pure: the same files, the same lines.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use beatscript_api::generate::{self, GenRequest};
use djengine::json::{JsonObject, JsonValue};
use djlive::compile::{Compiled, Hit, PartIr};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let r = match args.first().map(String::as_str) {
        Some("gen") => gen(&args[1..]),
        Some("stats") => stats(&args[1..]),
        _ => Err("usage: genlab gen ... | genlab stats FILE...".into()),
    };
    if let Err(e) = r {
        eprintln!("genlab: {e}");
        std::process::exit(2);
    }
}

fn flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).map(String::as_str)
}

fn range(s: &str) -> Vec<String> {
    let mut v = Vec::new();
    for part in s.split(',') {
        if let Some((a, b)) = part.split_once('-') {
            if let (Ok(a), Ok(b)) = (a.parse::<u64>(), b.parse::<u64>()) {
                for n in a..=b {
                    v.push(n.to_string());
                }
                continue;
            }
        }
        v.push(part.to_string());
    }
    v
}

fn gen(args: &[String]) -> Result<(), String> {
    let version: u32 = flag(args, "--version").unwrap_or("0").parse().map_err(|_| "--version N")?;
    let version = if version == 0 { generate::GENERATOR_VERSION } else { version };
    let out = flag(args, "--out").ok_or("--out DIR")?;
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let genres: Vec<String> = match flag(args, "--genres") {
        Some(g) if g != "all" => g.split(',').map(String::from).collect(),
        _ => generate::genres(),
    };
    let seeds = range(flag(args, "--seeds").unwrap_or("1-4"));
    let lengths: Vec<String> = flag(args, "--lengths").unwrap_or("standard").split(',').map(String::from).collect();
    let endings: Vec<String> = flag(args, "--endings").unwrap_or("end").split(',').map(String::from).collect();
    let mut n = 0;
    for g in &genres {
        for s in &seeds {
            for l in &lengths {
                for e in &endings {
                    let req = GenRequest { genre: g.clone(), bpm: None, key: String::new(), length: l.clone(), seed: s.clone(), ending: if e == "end" { String::new() } else { e.clone() } };
                    match generate::generate_version(version, &req) {
                        Ok(p) => {
                            let name = format!("{out}/v{version}__{g}__{s}__{l}__{e}.beatscript");
                            std::fs::write(&name, &p.text).map_err(|e| e.to_string())?;
                            n += 1;
                        }
                        Err(err) => eprintln!("{g} {s} {l} {e}: {err}"),
                    }
                }
            }
        }
    }
    eprintln!("genlab: wrote {n} programs to {out}");
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// stats

const DRUMS: [&str; 4] = ["kick", "snare", "hihat", "clap"];

fn med(v: &mut [f64]) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = v.len();
    if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2.0
    }
}

fn r3(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

/// One bar of one part: its hits as (step, note), sorted.
type BarSig = Vec<(u8, u8)>;

fn bar_of(p: &PartIr, j: usize) -> BarSig {
    if p.cycles.is_empty() {
        return Vec::new();
    }
    let c: &Vec<Hit> = &p.cycles[j % p.cycles.len()];
    let mut v: Vec<(u8, u8)> = c.iter().map(|h| (h.step, h.note)).collect();
    v.sort();
    v
}

struct Bar {
    seg: usize,
    /// bar index inside its section (its first stretch and the chains that continue it)
    idx: usize,
    sec_bars: usize,
    name: String,
    parts: BTreeMap<String, BarSig>,
}

fn timeline(c: &Compiled) -> Vec<Bar> {
    let mut bars = Vec::new();
    let mut sec_start = 0usize;
    let mut sec_len: Vec<usize> = Vec::new();
    // section lengths including their chains
    let mut cur = 0usize;
    for s in &c.segments {
        if !s.chain {
            sec_len.push(0);
        }
        if let Some(l) = sec_len.last_mut() {
            *l += s.bars as usize;
        }
    }
    let mut si = 0usize;
    for (k, s) in c.segments.iter().enumerate() {
        if !s.chain {
            if k > 0 {
                si += 1;
            }
            sec_start = bars.len();
            cur = 0;
        }
        let _ = sec_start;
        for j in 0..s.bars as usize {
            let mut parts = BTreeMap::new();
            for (d, ir) in &s.decks {
                for p in &ir.parts {
                    let sig = bar_of(p, j);
                    if !sig.is_empty() {
                        parts.insert(format!("{d:?}.{}", p.role), sig);
                    }
                }
            }
            bars.push(Bar { seg: si, idx: cur, sec_bars: sec_len.get(si).copied().unwrap_or(0), name: s.name.clone(), parts });
            cur += 1;
        }
    }
    if bars.is_empty() {
        // a flat program: its first nets, a bar each for as long as they take to come round (at most 64)
        let period = c.decks.values().map(|d| d.period).max().unwrap_or(1).clamp(1, 64);
        for j in 0..period {
            let mut parts = BTreeMap::new();
            for (d, ir) in &c.decks {
                for p in &ir.parts {
                    let sig = bar_of(p, j);
                    if !sig.is_empty() {
                        parts.insert(format!("{d:?}.{}", p.role), sig);
                    }
                }
            }
            bars.push(Bar { seg: 0, idx: j, sec_bars: period, name: "main".into(), parts });
        }
    }
    bars
}

fn role_of(k: &str) -> &str {
    k.split('.').nth(1).unwrap_or(k)
}

/// The canonical text's lines, each with the section it is in ("" outside), and def bodies by name.
struct Lines {
    top: Vec<String>,
    sections: Vec<(String, Vec<String>)>,
    defs: HashMap<String, Vec<String>>,
    arrange: Vec<String>,
}

fn split_lines(text: &str) -> Lines {
    let mut l = Lines { top: Vec::new(), sections: Vec::new(), defs: HashMap::new(), arrange: Vec::new() };
    let mut depth = 0i32;
    let mut in_sec: Option<usize> = None;
    let mut in_def: Option<String> = None;
    let mut in_arr = false;
    for raw in text.lines() {
        let t = raw.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let opens = t.matches('{').count() as i32;
        let closes = t.matches('}').count() as i32;
        if depth == 0 {
            if let Some(rest) = t.strip_prefix("section ") {
                if t.ends_with('{') {
                    let name = rest.split_whitespace().next().unwrap_or("").to_string();
                    l.sections.push((name, Vec::new()));
                    in_sec = Some(l.sections.len() - 1);
                }
            } else if let Some(rest) = t.strip_prefix("def ") {
                let name = rest.split('(').next().unwrap_or("").trim().to_string();
                if t.ends_with('{') {
                    in_def = Some(name.clone());
                }
                l.defs.entry(name).or_default();
            } else if t.starts_with("arrange") {
                l.arrange.push(t.to_string());
                if t.ends_with('{') {
                    in_arr = true;
                }
            } else {
                l.top.push(t.to_string());
            }
        } else if let Some(i) = in_sec {
            if !(depth == 1 && t == "}") {
                l.sections[i].1.push(t.to_string());
            }
        } else if let Some(d) = &in_def {
            if !(depth == 1 && t.starts_with('}')) {
                l.defs.get_mut(d).unwrap().push(t.to_string());
            }
        } else if in_arr {
            l.arrange.push(t.to_string());
        }
        depth += opens - closes;
        if depth <= 0 {
            depth = 0;
            in_sec = None;
            in_def = None;
            in_arr = false;
        }
    }
    l
}

/// A section's lines with every def it calls written in (one level of nesting is enough for what is counted).
fn with_defs(lines: &[String], defs: &HashMap<String, Vec<String>>) -> Vec<String> {
    let mut v = Vec::new();
    for t in lines {
        v.push(t.clone());
        let head = t.split('(').next().unwrap_or("");
        let head = head.rsplit(':').next().unwrap_or(head).trim();
        if let Some(body) = defs.get(head) {
            if t.contains('(') {
                for b in body {
                    v.push(b.clone());
                    let h2 = b.split('(').next().unwrap_or("").trim();
                    if let Some(b2) = defs.get(h2) {
                        v.extend(b2.iter().cloned());
                    }
                }
            }
        }
    }
    v
}

#[derive(Default)]
struct Moves {
    sweeps: usize,
    filter_sweeps: usize,
    macros: usize,
    macro_names: BTreeSet<String>,
    dos: usize,
    duck: usize,
    mix: usize,
    sing: usize,
    tempo_ramps: usize,
    evolve: usize,
    fx_static: usize,
    before_after: usize,
    lfo: usize,
}

fn moves_of(lines: &[String]) -> Moves {
    let mut m = Moves::default();
    for t in lines {
        let body = t.as_str();
        if body.contains("->") && body.contains(" over ") {
            m.sweeps += 1;
            if body.contains("filter") {
                m.filter_sweeps += 1;
            }
            if body.contains("tempo") {
                m.tempo_ramps += 1;
            }
        }
        if body.contains(" lfo ") {
            m.lfo += 1;
        }
        if let Some(i) = body.find("macro ") {
            let rest = &body[i + 6..];
            if let Some(name) = rest.split_whitespace().next() {
                m.macros += 1;
                m.macro_names.insert(name.to_string());
            }
        }
        let after_head = body.rsplit(": ").next().unwrap_or(body);
        if after_head.starts_with("do ") || ["trick ", "freeze ", "vocoder ", "vocal ", "wheel "].iter().any(|s| after_head.starts_with(s)) {
            m.dos += 1;
        }
        if body.starts_with("duck ") || body.contains(": duck ") {
            m.duck += 1;
        }
        if body.starts_with("mix {") || body.contains(": mix {") || body.starts_with("mix{") {
            m.mix += 1;
        }
        if body.contains("sing ") {
            m.sing += 1;
        }
        if body.starts_with("evolve ") {
            m.evolve += 1;
        }
        if (body.starts_with("master:") || body.starts_with("deck A:") && !body.contains('|') && !DRUMS.iter().any(|d| body.contains(&format!(" {d} "))) || body.starts_with("deck B:") && body.contains("filter"))
            && !body.contains("->")
            && ["filter", "reverb", "delay", "crush", "drive", "level", "resonance"].iter().any(|w| body.contains(w))
        {
            m.fx_static += 1;
        }
        if body.starts_with("before ") || body.starts_with("after ") || body.starts_with("every ") || body.starts_with("at bar ") || body.starts_with("on ") {
            m.before_after += 1;
        }
    }
    m
}

fn stats(files: &[String]) -> Result<(), String> {
    generate::install();
    let env = beatscript_api::web_env().env();
    for f in files {
        let text = std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))?;
        let chk = djlive::compile::check_with(&text, &env);
        let mut o = JsonObject::new();
        o.set("file", JsonValue::str(f.clone()));
        let Some(c) = chk.compiled else {
            let first = chk.diagnostics.iter().find(|d| d.is_error()).map(|d| d.message.clone()).unwrap_or_default();
            o.set("ok", JsonValue::Bool(false));
            o.set("error", JsonValue::str(first));
            println!("{}", JsonValue::Object(o).js_stringified());
            continue;
        };
        o.set("ok", JsonValue::Bool(true));
        o.set("cid", JsonValue::str(c.cid.clone()));
        let num = |o: &mut JsonObject, k: &str, v: f64| o.set(k, JsonValue::Number(r3(v)));
        let header = |k: &str| text.lines().find_map(|l| l.strip_prefix(&format!("#! {k}: ")).map(|s| s.trim().to_string()));
        o.set("genre", JsonValue::str(header("genre").unwrap_or_default()));
        o.set("generator", JsonValue::str(header("generator").unwrap_or_default()));
        num(&mut o, "tempo", c.tempo.unwrap_or(0.0));
        let canon = &c.text;
        let code_lines = canon.lines().filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#')).count();
        num(&mut o, "lines", code_lines as f64);
        num(&mut o, "lets", canon.lines().filter(|l| l.starts_with("let ")).count() as f64);
        num(&mut o, "defs", canon.lines().filter(|l| l.starts_with("def ")).count() as f64);
        num(&mut o, "comments", text.lines().filter(|l| l.trim_start().starts_with("# ")).count() as f64);
        o.set("key_declared", JsonValue::Bool(c.key.is_some()));
        num(&mut o, "key_mode", c.key.map(|k| k.mode as f64).unwrap_or(-1.0));
        o.set("looped", JsonValue::Bool(c.looped));

        // ---- sections and the arrange
        let heads: Vec<&djlive::compile::Segment> = c.segments.iter().filter(|s| !s.chain).collect();
        let names: Vec<String> = heads.iter().map(|s| s.name.clone()).collect();
        let uniq: BTreeSet<&String> = names.iter().collect();
        num(&mut o, "sections_unique", uniq.len() as f64);
        num(&mut o, "arrange_len", names.len() as f64);
        let total_bars: u32 = c.segments.iter().map(|s| s.bars).sum();
        num(&mut o, "total_bars", total_bars as f64);
        let mut sec_bars: Vec<f64> = Vec::new();
        {
            let mut cur: Option<f64> = None;
            for s in &c.segments {
                if !s.chain {
                    if let Some(b) = cur.take() {
                        sec_bars.push(b);
                    }
                    cur = Some(0.0);
                }
                if let Some(b) = cur.as_mut() {
                    *b += s.bars as f64;
                }
            }
            if let Some(b) = cur {
                sec_bars.push(b);
            }
        }
        let distinct_len: BTreeSet<u64> = sec_bars.iter().map(|b| *b as u64).collect();
        num(&mut o, "section_bars_median", med(&mut sec_bars.clone()));
        num(&mut o, "section_lengths_distinct", distinct_len.len() as f64);
        num(&mut o, "arrange_repeat_ratio", if uniq.is_empty() { 0.0 } else { names.len() as f64 / uniq.len() as f64 });
        num(&mut o, "evolve_generations", c.lineage.len() as f64);
        let sec_keys: BTreeSet<String> = c.section_keys.values().map(|k| format!("{}:{}", k.tonic, k.mode)).collect();
        num(&mut o, "section_key_changes", sec_keys.len().saturating_sub(1) as f64);
        let has = |w: &str| names.iter().any(|n| n.contains(w));
        o.set("has_breakdown", JsonValue::Bool(has("break") || has("bridge")));
        o.set("has_build", JsonValue::Bool(has("build") || has("riser") || has("pre")));
        o.set("has_drop", JsonValue::Bool(has("drop") || has("chorus") || has("peak")));

        // ---- the text's moves
        let ls = split_lines(canon);
        let mut all: Vec<String> = with_defs(&ls.top, &ls.defs);
        let mut sec_with_sweep = 0usize;
        let mut sec_with_move = 0usize;
        for (_, body) in &ls.sections {
            let b = with_defs(body, &ls.defs);
            let m = moves_of(&b);
            if m.sweeps > 0 || m.lfo > 0 {
                sec_with_sweep += 1;
            }
            if m.sweeps + m.macros + m.dos + m.lfo + m.before_after + m.evolve > 0 {
                sec_with_move += 1;
            }
            all.extend(b);
        }
        let m = moves_of(&all);
        num(&mut o, "sweeps", m.sweeps as f64);
        num(&mut o, "filter_sweeps", m.filter_sweeps as f64);
        num(&mut o, "tempo_ramps", m.tempo_ramps as f64);
        num(&mut o, "lfos", m.lfo as f64);
        num(&mut o, "macros", m.macros as f64);
        num(&mut o, "macro_kinds", m.macro_names.len() as f64);
        o.set("macro_names", JsonValue::Array(m.macro_names.iter().map(|s| JsonValue::str(s.clone())).collect()));
        num(&mut o, "do_lines", m.dos as f64);
        num(&mut o, "duck", m.duck as f64);
        num(&mut o, "mix_blocks", m.mix as f64);
        num(&mut o, "sing", m.sing as f64);
        num(&mut o, "evolve_blocks", m.evolve as f64);
        num(&mut o, "fx_static", m.fx_static as f64);
        num(&mut o, "timed_lines", m.before_after as f64);
        let ns = ls.sections.len().max(1) as f64;
        num(&mut o, "sections_with_sweep", sec_with_sweep as f64 / ns);
        num(&mut o, "sections_with_move", sec_with_move as f64 / ns);
        let mut_persist = ls.arrange.iter().filter(|l| l.starts_with('~')).count();
        let mut_once = ls.arrange.iter().filter(|l| l.starts_with('@')).count();
        num(&mut o, "mutations_persistent", mut_persist as f64);
        num(&mut o, "mutations_oneshot", mut_once as f64);
        let transforms = ["degrade(", "every(", "humanize(", "rotate(", "maybe(", "off(", "ply(", "palindrome(", "iter(", "transpose(", "octave(", "reverse(", "choose ", "?"];
        let tcount: usize = canon.lines().filter(|l| !l.starts_with('#')).map(|l| transforms.iter().filter(|t| l.contains(*t)).count()).sum();
        num(&mut o, "pattern_transforms", tcount as f64);
        num(&mut o, "markov_calls", canon.matches("markov(").count() as f64);
        num(&mut o, "euclid_calls", canon.matches("e(").count() as f64);
        let body: String = canon.lines().filter(|l| !l.starts_with('#')).collect::<Vec<_>>().join("\n");
        num(&mut o, "accents", body.matches('!').count() as f64);
        num(&mut o, "slides", body.matches('^').count() as f64);
        o.set("template", JsonValue::Bool(canon.contains("template(") || canon.contains("use phrase") || canon.contains("use theme")));

        // ---- the notes, bar by bar
        let bars = timeline(&c);
        let nb = bars.len().max(1) as f64;
        let decks: BTreeSet<String> = bars.iter().flat_map(|b| b.parts.keys().map(|k| k.split('.').next().unwrap_or("").to_string())).collect();
        let roles: BTreeSet<String> = bars.iter().flat_map(|b| b.parts.keys().cloned()).collect();
        num(&mut o, "decks", decks.len() as f64);
        num(&mut o, "parts", roles.len() as f64);
        let max_parts_bar = bars.iter().map(|b| b.parts.len()).max().unwrap_or(0);
        num(&mut o, "max_parts_at_once", max_parts_bar as f64);
        let mut insts: BTreeSet<String> = BTreeSet::new();
        for s in &c.segments {
            for ir in s.decks.values() {
                for p in &ir.parts {
                    if let Some(i) = p.instrument.clone().or(p.kit.clone()) {
                        insts.insert(i);
                    }
                }
            }
        }
        num(&mut o, "voices", insts.len() as f64);

        // energy: parts sounding and hits a bar, per section (first stretch + chains), normalised by the song's max
        let mut sec_energy: Vec<f64> = Vec::new();
        let mut sec_names: Vec<String> = Vec::new();
        {
            let mut cur: Option<(usize, f64, f64)> = None;
            for b in &bars {
                let e = b.parts.len() as f64 + 0.05 * b.parts.values().map(|v| v.len() as f64).sum::<f64>();
                match &mut cur {
                    Some((s, sum, n)) if *s == b.seg => {
                        *sum += e;
                        *n += 1.0;
                    }
                    _ => {
                        if let Some((_, sum, n)) = cur.take() {
                            sec_energy.push(sum / n);
                        }
                        sec_names.push(b.name.clone());
                        cur = Some((b.seg, e, 1.0));
                    }
                }
            }
            if let Some((_, sum, n)) = cur {
                sec_energy.push(sum / n);
            }
        }
        let emax = sec_energy.iter().cloned().fold(0.0, f64::max).max(1e-9);
        let en: Vec<f64> = sec_energy.iter().map(|e| e / emax).collect();
        let emin = en.iter().cloned().fold(1.0, f64::min);
        num(&mut o, "energy_range", 1.0 - emin);
        let mut ups = 0;
        let mut downs = 0;
        for w in en.windows(2) {
            if w[1] > w[0] + 0.08 {
                ups += 1;
            }
            if w[1] < w[0] - 0.08 {
                downs += 1;
            }
        }
        num(&mut o, "energy_rises", ups as f64);
        num(&mut o, "energy_falls", downs as f64);
        // peak (local max at 1.0-ish) count: tension and release cycles
        let peaks = (0..en.len()).filter(|&i| en[i] > 0.85 && (i == 0 || en[i - 1] < en[i] - 0.05) && (i + 1 == en.len() || en[i + 1] <= en[i])).count();
        num(&mut o, "energy_peaks", peaks as f64);
        o.set("energy_curve", JsonValue::Array(en.iter().map(|e| JsonValue::Number(r3(*e))).collect()));

        // variation: a part's bar differs from its bar before (both sounding), over every part
        let mut changes = 0.0;
        let mut pairs = 0.0;
        let mut distinct_per_part: Vec<f64> = Vec::new();
        for r in &roles {
            let mut seen: BTreeSet<&BarSig> = BTreeSet::new();
            let mut prev: Option<&BarSig> = None;
            let mut playing = 0.0;
            for b in &bars {
                if let Some(s) = b.parts.get(r) {
                    if let Some(p) = prev {
                        pairs += 1.0;
                        if p != s {
                            changes += 1.0;
                        }
                    }
                    seen.insert(s);
                    prev = Some(s);
                    playing += 1.0;
                } else {
                    prev = None;
                }
            }
            if playing > 0.0 {
                distinct_per_part.push(seen.len() as f64 / playing);
            }
        }
        num(&mut o, "bar_change_rate", if pairs > 0.0 { changes / pairs } else { 0.0 });
        num(&mut o, "distinct_bar_ratio", med(&mut distinct_per_part));

        // fills: a phrase-end bar (the 4th of every 4 in a section, and a section's last) whose drums differ from the
        // section's most common drum bar
        let mut fill_slots = 0.0;
        let mut fills = 0.0;
        {
            let mut by_seg: BTreeMap<usize, Vec<&Bar>> = BTreeMap::new();
            for b in &bars {
                by_seg.entry(b.seg).or_default().push(b);
            }
            for (_, bs) in by_seg {
                let drum_sig = |b: &Bar| -> Vec<(String, BarSig)> { b.parts.iter().filter(|(k, _)| DRUMS.contains(&role_of(k))).map(|(k, v)| (k.clone(), v.clone())).collect() };
                let mut counts: HashMap<Vec<(String, BarSig)>, usize> = HashMap::new();
                for b in &bs {
                    *counts.entry(drum_sig(b)).or_default() += 1;
                }
                let Some((common, _)) = counts.iter().max_by_key(|(k, n)| (**n, k.len())).map(|(k, n)| (k.clone(), *n)) else { continue };
                if common.is_empty() {
                    continue;
                }
                for b in &bs {
                    let end = b.idx % 4 == 3 || b.idx + 1 == b.sec_bars;
                    if end && b.idx > 0 {
                        fill_slots += 1.0;
                        if drum_sig(b) != common {
                            fills += 1.0;
                        }
                    }
                }
            }
        }
        num(&mut o, "fill_rate", if fill_slots > 0.0 { fills / fill_slots } else { 0.0 });

        // motifs: melody (and arp) bars, transposed repeats and rhythm-kept variations, the share of rests
        let mut mel_bars = 0.0;
        let mut transposed = 0.0;
        let mut rhythm_kept = 0.0;
        let mut rest_half = 0.0;
        let mut mel_distinct: BTreeSet<BarSig> = BTreeSet::new();
        let mut contours: Vec<Vec<i32>> = Vec::new();
        let mut rhythms: Vec<Vec<u8>> = Vec::new();
        let mut exact: Vec<BarSig> = Vec::new();
        for b in &bars {
            for (k, s) in &b.parts {
                if role_of(k) != "melody" {
                    continue;
                }
                mel_bars += 1.0;
                mel_distinct.insert(s.clone());
                let rh: Vec<u8> = s.iter().map(|x| x.0).collect();
                let notes: Vec<i32> = s.iter().map(|x| x.1 as i32).collect();
                let iv: Vec<i32> = notes.windows(2).map(|w| w[1] - w[0]).collect();
                if !exact.contains(s) {
                    if notes.len() > 1 && contours.iter().zip(rhythms.iter()).any(|(c, r)| *c == iv && *r == rh) {
                        transposed += 1.0;
                    } else if rhythms.contains(&rh) {
                        rhythm_kept += 1.0;
                    }
                }
                contours.push(iv);
                rhythms.push(rh.clone());
                exact.push(s.clone());
                if s.iter().all(|x| x.0 < 8) || s.iter().all(|x| x.0 >= 8) {
                    rest_half += 1.0;
                }
            }
        }
        num(&mut o, "melody_bars", mel_bars / nb);
        num(&mut o, "melody_distinct", mel_distinct.len() as f64);
        num(&mut o, "motif_transposed", if mel_bars > 0.0 { transposed / mel_bars } else { 0.0 });
        num(&mut o, "motif_rhythm_kept", if mel_bars > 0.0 { rhythm_kept / mel_bars } else { 0.0 });
        num(&mut o, "melody_half_rest", if mel_bars > 0.0 { rest_half / mel_bars } else { 0.0 });
        // call and response: melody phrases of two bars whose bars share a first half and differ in the second
        let mut cr = 0.0;
        let mut cr_n = 0.0;
        for w in bars.windows(2) {
            if let (Some(a), Some(b)) = (w[0].parts.iter().find(|(k, _)| role_of(k) == "melody"), w[1].parts.iter().find(|(k, _)| role_of(k) == "melody")) {
                cr_n += 1.0;
                let fa: Vec<_> = a.1.iter().filter(|x| x.0 < 8).collect();
                let fb: Vec<_> = b.1.iter().filter(|x| x.0 < 8).collect();
                let sa: Vec<_> = a.1.iter().filter(|x| x.0 >= 8).collect();
                let sb: Vec<_> = b.1.iter().filter(|x| x.0 >= 8).collect();
                let ra: Vec<u8> = fa.iter().map(|x| x.0).collect();
                let rb: Vec<u8> = fb.iter().map(|x| x.0).collect();
                if !fa.is_empty() && ra == rb && sa != sb {
                    cr += 1.0;
                }
            }
        }
        num(&mut o, "call_response", if cr_n > 0.0 { cr / cr_n } else { 0.0 });

        // the bass against the kick: kick steps with a bass onset on them, bass onsets on a kick step
        let mut kick_n = 0.0;
        let mut kick_with_bass = 0.0;
        let mut bass_n = 0.0;
        let mut bass_on_kick = 0.0;
        let mut halftime_bars = 0.0;
        let mut drum_bars = 0.0;
        for b in &bars {
            let kick: BTreeSet<u8> = b.parts.iter().filter(|(k, _)| role_of(k) == "kick").flat_map(|(_, v)| v.iter().map(|x| x.0)).collect();
            let bass: BTreeSet<u8> = b.parts.iter().filter(|(k, _)| role_of(k) == "bass").flat_map(|(_, v)| v.iter().map(|x| x.0)).collect();
            let snare: BTreeSet<u8> = b.parts.iter().filter(|(k, _)| matches!(role_of(k), "snare" | "clap")).flat_map(|(_, v)| v.iter().map(|x| x.0)).collect();
            if !kick.is_empty() && !bass.is_empty() {
                kick_n += kick.len() as f64;
                kick_with_bass += kick.intersection(&bass).count() as f64;
                bass_n += bass.len() as f64;
                bass_on_kick += bass.intersection(&kick).count() as f64;
            }
            if !kick.is_empty() || !snare.is_empty() {
                drum_bars += 1.0;
                // half time: the backbeat on beat 3 alone (step 8), and no snare on 2 and 4
                if snare.contains(&8) && !snare.contains(&4) && !snare.contains(&12) {
                    halftime_bars += 1.0;
                }
            }
        }
        num(&mut o, "kick_bass_coincide", if kick_n > 0.0 { kick_with_bass / kick_n } else { 0.0 });
        num(&mut o, "bass_on_kick", if bass_n > 0.0 { bass_on_kick / bass_n } else { 0.0 });
        num(&mut o, "halftime_share", if drum_bars > 0.0 { halftime_bars / drum_bars } else { 0.0 });

        // novelty: bars whose whole content (every part) has not been heard before; and the first-half/second-half share
        let mut seen_full: BTreeSet<Vec<(String, BarSig)>> = BTreeSet::new();
        let mut novel = 0.0;
        let mut novel_late = 0.0;
        for (i, b) in bars.iter().enumerate() {
            let sig: Vec<(String, BarSig)> = b.parts.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
            if seen_full.insert(sig) {
                novel += 1.0;
                if i * 2 >= bars.len() {
                    novel_late += 1.0;
                }
            }
        }
        num(&mut o, "novelty", novel / nb);
        num(&mut o, "novelty_late", if novel > 0.0 { novel_late / novel } else { 0.0 });
        num(&mut o, "warnings_check", c.warnings.iter().filter(|d| d.severity == djlive::diag::Severity::Warning).count() as f64);

        println!("{}", JsonValue::Object(o).js_stringified());
    }
    Ok(())
}
