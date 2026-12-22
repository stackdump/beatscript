//! The silent no-op audit: every feature the language accepts, rendered with and without it, on the offline render and on the
//! page's engine path run natively. A harness, not a gate: the cases come from a JSON-lines file.
//!
//!     NOOP_CASES=cases.jsonl NOOP_OUT=out.jsonl cargo test --release -p beatscript-cli --test noop_audit -- --ignored --nocapture
//!
//! One case a line: `{"group": "...", "id": "...", "text": "...", "page": true}`. The first case of a group is its base: every
//! other is compared with it. tools/noop-audit/ makes the cases and reads the answers.

#![allow(dead_code)]

#[path = "../src/render.rs"]
mod render;

use std::io::Write;
use std::time::Instant;

use djengine::json::{JsonObject, JsonValue};
use render::{Events, Format, Options};

const SR: u32 = 48_000;

type Pcm = Vec<[f32; 2]>;

/// The render's PCM, its notes and the seconds it is.
fn cli_render(text: &str) -> Result<(Pcm, String), String> {
    let o = Options { sr: SR, format: Format::F32le, ..Options::default() };
    let (mut pcm, mut err) = (Vec::<u8>::new(), Vec::<u8>::new());
    {
        let mut ev = Events::new(&mut err);
        render::render_to(text, &o, &mut pcm, &mut ev, Instant::now()).map_err(|e| format!("{}: {}", e.code, e.message))?;
    }
    let x = pcm.chunks_exact(8).map(|f| [f32::from_le_bytes([f[0], f[1], f[2], f[3]]), f32::from_le_bytes([f[4], f[5], f[6], f[7]])]).collect();
    let notes = String::from_utf8_lossy(&err).lines().next().and_then(|l| JsonValue::parse(l).ok()).and_then(|j| j.get("notes").map(JsonValue::js_stringified)).unwrap_or_default();
    Ok((x, notes))
}

/// The page's own engine, natively: tests/section_tempo.rs `page_render`, both channels, with what the page ignored or the engine
/// refused. A `move` op is the worklet's MoveScheduler (JavaScript): not played here.
fn page_render(text: &str, want: usize) -> Result<(Pcm, String), String> {
    use beatscript_api::run::Run;
    use djengine::session::action::DeckAction;
    use djengine::session::arrangement::{ArrangeOp, Arrangement};
    use djengine::session::DeckSource;
    use djhost::deck::offline::{arrangement_conductor, stand_on_start, ArrangeRenderOptions};
    let sr = f64::from(SR);
    let arr = Arrangement::new(120.0, Default::default(), Vec::new());
    let mut cond = arrangement_conductor(&arr, &ArrangeRenderOptions { sample_rate: sr, ..Default::default() });
    let _ = stand_on_start(&mut cond, &arr, None, None);
    let mut page = render::browser::Browser::new(sr);
    let mut run = Run::new();
    if run.eval(text).get("ok").and_then(JsonValue::as_bool) != Some(true) {
        return Err("eval refused".into());
    }
    let pass = (0.025 * sr) as usize;
    let mut out = Vec::with_capacity(want);
    // engine.js ORDER: a deck's commands run in order; what follows a load on a deck that plays waits for the load to land (the
    // next bar line), and a deck that comes in or goes out while the other plays does so on the next bar line.
    let mut held: Vec<(String, String, JsonValue)> = Vec::new();
    let mut line: Option<usize> = None; // the bar line the held commands wait for, in frames
    let mut service = 0usize; // when the runtime is next serviced, in frames
    let run_one = |e: &mut djhost::deck::Engine, page: &mut render::browser::Browser, op: &str, deck: &str, c: &JsonValue| {
        let s = |k: &str| c.get(k).and_then(JsonValue::as_str).unwrap_or("").to_string();
        match op {
            "play" => {
                let _ = e.apply_arrange_op(&ArrangeOp::Deck(DeckAction::Play { deck: deck.into(), on: c.get("on").and_then(JsonValue::as_bool).unwrap_or(false) }));
            }
            _ => page.sound(e, deck, &s("role"), &s("option")),
        }
    };
    while out.len() < want {
        if line.is_some_and(|l| out.len() >= l) {
            line = None;
            for (op, deck, c) in std::mem::take(&mut held) {
                run_one(cond.engine_mut(), &mut page, &op, &deck, &c);
            }
        }
        if out.len() >= service {
            service = out.len() + pass;
            let (grid, to_line) = {
                let e = cond.engine();
                let st = |d: &str| e.deck(d).filter(|x| x.playing).and_then(|x| x.beat_state(sr));
                let playing = |d: &str| e.deck(d).is_some_and(|x| x.playing);
                match ["A", "B"].into_iter().find_map(|d| st(d).map(|s| (d, s))) {
                    Some((d, s)) => {
                        let beats = 4.0 - s.beat.rem_euclid(4.0);
                        (format!("{{\"deck\":\"{d}\",\"beat\":{},\"bpm\":{},\"playing\":{{\"A\":{},\"B\":{}}}}}", s.beat, s.bpm, playing("A"), playing("B")), Some((beats * 60.0 / s.bpm * sr).round() as usize))
                    }
                    None => ("null".into(), None),
                }
            };
            let cmds = JsonValue::parse(&run.service_str(&grid).unwrap()).unwrap();
            let mut loading: Vec<String> = Vec::new();
            for c in cmds.as_array().unwrap() {
                let s = |k: &str| c.get(k).and_then(JsonValue::as_str).unwrap_or("").to_string();
                let (op, deck) = (s("op"), s("deck"));
                let playing = cond.engine().deck(&deck).is_some_and(|x| x.playing);
                if std::env::var_os("NOOP_TRACE").is_some() {
                    eprintln!("{:.3}s grid {grid} {op} {deck} {}", out.len() as f64 / sr, if op == "load_net" { String::new() } else { c.js_stringified() });
                }
                match op.as_str() {
                    "load_net" => {
                        let _ = cond.engine_mut().apply_arrange_op(&ArrangeOp::Deck(DeckAction::Load { deck: deck.clone(), source: DeckSource::RawNets(c.get("envelope").cloned().unwrap()) }));
                        if playing {
                            loading.push(deck);
                        }
                    }
                    "play" | "sound" => {
                        let on = c.get("on").and_then(JsonValue::as_bool).unwrap_or(false);
                        let waits = to_line.is_some() && (loading.contains(&deck) || held.iter().any(|h| h.1 == deck) || (op == "play" && on != playing));
                        if waits {
                            line = line.or(to_line.map(|n| out.len() + n));
                            held.push((op, deck, c.clone()));
                        } else {
                            run_one(cond.engine_mut(), &mut page, &op, &deck, c);
                        }
                    }
                    "call" => {
                        let _ = page.call(cond.engine_mut(), &s("noun"), c.get("params").unwrap_or(&JsonValue::Null));
                    }
                    _ => {}
                }
            }
        }
        let mut n = (service - out.len()).min(want - out.len());
        if let Some(l) = line {
            n = n.min(l.saturating_sub(out.len()).max(1));
        }
        let (l, r) = cond.step_frames(n);
        let (mut l, mut r) = (l.to_vec(), r.to_vec());
        if page.wheel_used() {
            page.render_add(&mut l, &mut r);
        } else {
            page.skip(n);
        }
        out.extend(l.iter().zip(&r).map(|(a, b)| [*a, *b]));
    }
    let said = page.ignored.iter().map(|w| format!("ignored {w}")).chain(page.refused.iter().map(|w| format!("refused {w}"))).collect::<Vec<_>>().join("; ");
    Ok((out, said))
}

// --- measures

fn db(x: f64) -> f64 {
    if x <= 1e-10 {
        -200.0
    } else {
        20.0 * x.log10()
    }
}

fn rms(x: impl Iterator<Item = f64>) -> f64 {
    let (mut s, mut n) = (0.0, 0usize);
    for v in x {
        s += v * v;
        n += 1;
    }
    if n == 0 {
        0.0
    } else {
        (s / n as f64).sqrt()
    }
}

fn fft(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let a = -2.0 * std::f64::consts::PI / len as f64;
        for s in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (c, d) = ((a * k as f64).cos(), (a * k as f64).sin());
                let (u, v) = (s + k, s + k + len / 2);
                let (tr, ti) = (re[v] * c - im[v] * d, re[v] * d + im[v] * c);
                re[v] = re[u] - tr;
                im[v] = im[u] - ti;
                re[u] += tr;
                im[u] += ti;
            }
        }
        len <<= 1;
    }
}

/// Mean power in octave bands from 31.5 Hz up (dB), and the spectral centroid (Hz).
fn bands(x: &Pcm) -> (Vec<f64>, f64) {
    const N: usize = 4096;
    let mut p = vec![0.0f64; N / 2];
    let mut frames = 0.0;
    for w in x.chunks_exact(N) {
        let mut re: Vec<f64> = w.iter().enumerate().map(|(i, s)| f64::from(s[0] + s[1]) * 0.5 * (0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / N as f64).cos())).collect();
        let mut im = vec![0.0; N];
        fft(&mut re, &mut im);
        for k in 1..N / 2 {
            p[k] += (re[k] * re[k] + im[k] * im[k]) / (N as f64 * N as f64);
        }
        frames += 1.0;
    }
    if frames == 0.0 {
        return (vec![], 0.0);
    }
    let hz = f64::from(SR) / N as f64;
    let mut out = vec![0.0; 10];
    let (mut num, mut den) = (0.0, 0.0);
    for (k, v) in p.iter().enumerate().skip(1) {
        let f = k as f64 * hz;
        let b = ((f / 22.3).log2().floor().max(0.0) as usize).min(9);
        out[b] += v / frames;
        num += f * v;
        den += v;
    }
    (out.into_iter().map(|v| if v <= 1e-20 { -200.0 } else { 10.0 * v.log10() }).collect(), if den > 0.0 { num / den } else { 0.0 })
}

/// Onsets, in ms: the first sample over a tenth of the peak after at least 40 ms under it.
fn onsets(x: &Pcm) -> Vec<f64> {
    let peak = x.iter().fold(0.0f32, |m, v| m.max(v[0].abs()).max(v[1].abs()));
    if peak <= 0.0 {
        return Vec::new();
    }
    let (thr, gap) = (0.1 * peak, (0.04 * f64::from(SR)) as usize);
    let (mut out, mut last) = (Vec::new(), None::<usize>);
    for (i, v) in x.iter().enumerate() {
        if v[0].abs() > thr || v[1].abs() > thr {
            if last.map_or(true, |l| i - l > gap) {
                out.push(i as f64 * 1000.0 / f64::from(SR));
            }
            last = Some(i);
        }
    }
    out
}

fn hash(x: &Pcm) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for f in x {
        for v in f {
            // (a zero is a zero, whatever its sign)
            for b in (v + 0.0).to_bits().to_le_bytes() {
                h = (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3);
            }
        }
    }
    format!("{h:016x}")
}

fn num(x: f64) -> JsonValue {
    JsonValue::Number((x * 1000.0).round() / 1000.0)
}

fn nums(v: &[f64]) -> JsonValue {
    JsonValue::Array(v.iter().map(|x| num(*x)).collect())
}

fn obj(pairs: Vec<(&str, JsonValue)>) -> JsonValue {
    JsonValue::Object(JsonObject::from_pairs(pairs))
}

/// The difference of two renders: the first sample that differs (ms) and the difference's level against the first one's (dB).
fn against(a: &Pcm, b: &Pcm) -> JsonValue {
    let first = a.iter().zip(b).position(|(p, q)| p != q);
    let d = rms(a.iter().zip(b).flat_map(|(p, q)| [f64::from(p[0] - q[0]), f64::from(p[1] - q[1])]));
    let base = rms(a.iter().flatten().map(|v| f64::from(*v)));
    obj(vec![("same", JsonValue::Bool(first.is_none() && a.len() == b.len())), ("first_ms", first.map_or(JsonValue::Null, |i| num(i as f64 * 1000.0 / f64::from(SR)))), ("diff_db", num(db(d) - db(base))), ("frames_differ", JsonValue::Bool(a.len() != b.len()))])
}

fn measure(x: &Pcm, said: &str) -> JsonValue {
    let (b, centroid) = bands(x);
    let env: Vec<f64> = x.chunks((SR / 20) as usize).map(|c| db(rms(c.iter().flatten().map(|v| f64::from(*v))))).collect();
    obj(vec![
        ("hash", JsonValue::str(hash(x))),
        ("frames", JsonValue::int(x.len() as i64)),
        ("rms", num(db(rms(x.iter().flatten().map(|v| f64::from(*v)))))),
        ("left", num(db(rms(x.iter().map(|v| f64::from(v[0])))))),
        ("right", num(db(rms(x.iter().map(|v| f64::from(v[1])))))),
        ("peak", num(db(x.iter().flatten().fold(0.0f64, |m, v| m.max(f64::from(v.abs())))))),
        ("bands", nums(&b)),
        ("centroid", num(centroid)),
        ("onsets", nums(&onsets(x))),
        ("env", nums(&env)),
        ("said", JsonValue::str(said)),
    ])
}

#[test]
#[ignore = "the audit's harness: give it NOOP_CASES and NOOP_OUT"]
fn run_cases() {
    let cases = std::fs::read_to_string(std::env::var("NOOP_CASES").expect("NOOP_CASES")).expect("the cases");
    let mut out = std::io::BufWriter::new(std::fs::File::create(std::env::var("NOOP_OUT").expect("NOOP_OUT")).expect("the answers"));
    let mut base: Option<(String, Option<Pcm>, Option<Pcm>)> = None;
    for line in cases.lines().filter(|l| !l.trim().is_empty()) {
        let c = JsonValue::parse(line).unwrap_or_else(|e| panic!("{e:?}: {line}"));
        let s = |k: &str| c.get(k).and_then(JsonValue::as_str).unwrap_or("").to_string();
        let (group, text) = (s("group"), s("text"));
        let rep = beatscript_api::check_report(&text);
        let mut row = vec![("group", JsonValue::str(group.clone())), ("id", JsonValue::str(s("id"))), ("ok", rep.get("ok").cloned().unwrap_or(JsonValue::Null)), ("diagnostics", rep.get("diagnostics").cloned().unwrap_or(JsonValue::Null)), ("nets", rep.get("nets").cloned().unwrap_or(JsonValue::Null))];
        let caught = |f: &dyn Fn() -> Result<(Pcm, String), String>| std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|_| Err("panicked".into()));
        let r = caught(&|| cli_render(&text));
        let want = r.as_ref().map(|(x, _)| x.len()).unwrap_or(0);
        let p = if c.get("page").and_then(JsonValue::as_bool) == Some(false) || want == 0 { Err("not run".into()) } else { caught(&|| page_render(&text, want)) };
        if base.as_ref().map(|b| &b.0) != Some(&group) {
            base = Some((group.clone(), r.as_ref().ok().map(|x| x.0.clone()), p.as_ref().ok().map(|x| x.0.clone())));
        }
        let (_, rb, pb) = base.as_ref().unwrap();
        match &r {
            Ok((x, said)) => {
                row.push(("render", measure(x, said)));
                if let Some(b) = rb {
                    row.push(("render_vs_base", against(b, x)));
                }
            }
            Err(e) => row.push(("render_error", JsonValue::str(e.clone()))),
        }
        match &p {
            Ok((x, said)) => {
                row.push(("page", measure(x, said)));
                if let Some(b) = pb {
                    row.push(("page_vs_base", against(b, x)));
                }
                if let Ok((rx, _)) = &r {
                    row.push(("page_vs_render", against(rx, x)));
                }
            }
            Err(e) => row.push(("page_error", JsonValue::str(e.clone()))),
        }
        writeln!(out, "{}", obj(row).js_stringified()).unwrap();
        out.flush().unwrap();
    }
}
