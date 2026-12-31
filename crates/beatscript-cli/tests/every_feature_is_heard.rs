//! Every documented feature changes the sound: in the offline render, and on the page's engine (its path run natively).
//!
//! A program is rendered with the feature and without it, both ways. The same sound twice fails: a line that checks clean and
//! does nothing is the fault this looks for (the silent no-op audit of 2026-12-22 found twelve, one of them a default pad that
//! was digital silence). A line that is not heard and says so passes: `check` warns that the browser does not play it, or the
//! render's notes say it is not in the render. What does nothing in silence is in [`KNOWN`], each with its reason, and an entry
//! that starts to be heard (or to be said) fails too: take it out. A feature with no case fails
//! [`every_documented_feature_has_a_case`], which reads the language's own tables (the ones completion and hover offer), so a new
//! parameter, macro, voice or kit brings its case with it.
//!
//! A case's name is its feature, then where it was tried in brackets: `param gain (resonator)`. To see one group's numbers:
//!     HEARD=resonator cargo test -p beatscript-cli --test every_feature_is_heard -- --nocapture
//!
//! The page here is the page's calls run on its engine, not the browser: a `move` (the worklet's scheduler, JavaScript) is only
//! rendered, and a deck that joins or stops mid-song is on the page's own clock (site/PARITY.md).

#![allow(dead_code)]

#[path = "../src/render.rs"]
mod render;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use djengine::json::JsonValue;
use render::{Events, Format, Options};

const SR: u32 = 48_000;

type Pcm = Vec<[f32; 2]>;

/// Heard: the difference is within this many dB of the program itself (a change at -88 dB is no change).
const HEARD_DB: f64 = -60.0;
/// A program that plays at all is louder than this.
const SOUNDS_DB: f64 = -70.0;

/// The render's samples, and the `notes` of its start event (what it says it does not play).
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
fn page_render(text: &str, want: usize) -> Result<Pcm, String> {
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
            "call" => {
                let _ = page.call(e, &s("noun"), c.get("params").unwrap_or(&JsonValue::Null));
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
                    // (a pump on a deck that is on its way in goes after its start: engine.js `post`)
                    "call" if s("noun") == "trick" && c.get("params").is_some_and(|p| p.get("kind").and_then(JsonValue::as_str) == Some("pump") && held.iter().any(|h| h.0 == "play" && h.2.get("on").and_then(JsonValue::as_bool) == Some(true) && p.get("deck").and_then(JsonValue::as_str) == Some(h.1.as_str()))) => {
                        let deck = c.get("params").and_then(|p| p.get("deck")).and_then(JsonValue::as_str).unwrap_or("").to_string();
                        held.push((op, deck, c.clone()));
                    }
                    "call" => {
                        let m = page.call(cond.engine_mut(), &s("noun"), c.get("params").unwrap_or(&JsonValue::Null));
                        // (the program's tempo curve is the worklet's to put on its decks, deck-clock.js: `Browser` leaves it)
                        for op in m.ops {
                            if let render::browser::Op::Tempo { deck, bpm } = op {
                                cond.engine_mut().set_tempo(&deck, bpm);
                            }
                        }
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
    Ok(out)
}

// ---- the cases ------------------------------------------------------------------------------------------------------

/// Where a case is tried.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum At {
    Render,
    Page,
}

/// A program, and what is added to it: each variant must sound unlike the base (and, `unlike_each_other`, unlike the others).
struct Group {
    base: String,
    variants: Vec<(String, String)>,
    page: bool,
    unlike_each_other: bool,
}

/// One section of `bars` bars.
fn prog(lines: &[&str], bars: u32) -> String {
    prog_at(lines, bars, 100, "am")
}

fn prog_at(lines: &[&str], bars: u32, tempo: u32, key: &str) -> String {
    let body: String = lines.iter().filter(|l| !l.is_empty()).map(|l| format!("  {l}\n")).collect();
    format!("#! beatscript 2\ntempo {tempo}\nkey {key}\nsection s {bars} bars {{\n{body}}}\narrange s\nend after s\n")
}

/// Something for every control to work on: drums on A, a bass and a pad on B.
const BED: [&str; 2] = ["deck A: kick x x x x | snare ~ x ~ x | hihat x*16", "deck B: bass a1 a1 c2 e2 inst=acid-bass | harmony [a3,c4,e4] inst=detuned-saw"];

fn bed(more: &[&str], bars: u32) -> String {
    prog_at(&[&BED[..], more].concat(), bars, 160, "am")
}

fn instruments(what: &str) -> Vec<String> {
    let j = JsonValue::parse(&beatscript_api::instruments_json()).expect("the instruments");
    let list = j.get(what).and_then(JsonValue::as_array).unwrap_or_else(|| panic!("no `{what}` in the instruments"));
    list.iter().map(|v| v.as_str().or_else(|| v.get("name").and_then(JsonValue::as_str)).expect("a name").to_string()).collect()
}

fn groups() -> Vec<Group> {
    let mut out: Vec<Group> = Vec::new();
    let mut add = |base: String, variants: Vec<(String, String)>| out.push(Group { base, variants, page: true, unlike_each_other: false });

    // the voices, by a role that has its own default; the kits, on every drum
    let melody = |x: &str| prog(&[&format!("deck B: melody a4 ~ c5 e5 {x}")], 1);
    let kit = |r: &str, x: &str| prog(&[&format!("deck A: {r} x ~ x x {x}")], 1);
    // (against a quiet hat alone: one of them is the melody's own default)
    let voice = |l: &str| prog(&["deck A: hihat x ~ x ~ vel=30", l], 1);
    let voices: Vec<(String, String)> = instruments("voices").iter().map(|v| (format!("voice {v}"), voice(&format!("deck B: melody a4 ~ c5 e5 inst={v}")))).collect();
    for role in ["kick", "snare", "hihat", "clap"] {
        // (`drums` is the default)
        add(kit(role, ""), instruments("kits").iter().filter(|k| *k != "drums").map(|k| (format!("kit {k} ({role})"), kit(role, &format!("kit={k}")))).collect());
    }
    // each default voice is heard at the tempos programs are written at (a pad at 120 was silence): against a rest
    for tempo in [90, 120, 140, 174] {
        for (role, pat) in [("bass", "a1 ~ c2 e2"), ("melody", "a4 ~ c5 e5"), ("harmony", "[a3,c4,e4] ~ [f3,a3,c4] ~"), ("arp", "a4 c5 e5 a5")] {
            let p = |l: &str| prog_at(&["deck A: hihat x ~ x ~ vel=30", l], 1, tempo, "am");
            add(p(""), vec![(format!("role {role} ({tempo})"), p(&format!("deck B: {role} {pat}")))]);
        }
    }

    // the part parameters, on a voice of each kind of the engine's
    let kinds = [("default", ""), ("plucked", "inst=acoustic-guitar"), ("sung", "inst=voice-robot"), ("acid", "inst=acid-bass"), ("resonator", "inst=resonator-string"), ("bell", "inst=resonator-bell")];
    for (kind, inst) in kinds {
        let p = |pat: &str, x: &str| prog(&[&format!("deck B: bass {pat} {inst} {x}")], 1);
        let mut on = |name: &str, pat: &str, x: &[&str]| add(p(pat, ""), x.iter().map(|x| (format!("param {name} ({kind})"), p(pat, x))).collect());
        on("vel", "a2 ~ e3 ~", &["vel=40"]);
        on("oct", "x ~ 3 ~", &["oct=4"]);
        on("len", "a2 ~ ~ ~ e3 ~ ~ ~", &["len=8"]);
        on("decay", "a2 ~ e3 ~", &["decay=60"]);
        on("pitch-drop", "a2 ~ e3 ~", &["pitch-drop=12"]);
        on("gain", "a2 ~ e3 ~", &["gain=-12db"]);
        on("swing", "x x x x x x x x x x x x x x x x", &["swing=0.8"]);
        let (s, g) = ("a2^ e3 a2 ~ c3^ g3 ~ ~", "glide=200");
        add(p(s, "glide=20"), vec![(format!("param glide ({kind})"), p(s, g))]);
        let marks = |x: &str| p(&format!("a2{x} ~ c3 ~ e3 ~ a3 ~"), "");
        add(marks(""), [("accent", "!"), ("ghost", "."), ("flam", "&"), ("ratchet", ":4")].map(|(n, m)| (format!("mark {n} ({kind})"), marks(m))).to_vec());
        // (a slide only holds without glide=)
        add(p("a2 ~ c3 ~ e3 ~ a3 ~", "glide=200"), vec![(format!("mark slide ({kind})"), p("a2^ ~ c3 ~ e3 ~ a3 ~", "glide=200"))]);
    }
    let knob = |inst: &str, x: &str| prog(&[&format!("deck B: bass a1 a1! c2 e2 inst={inst} {x}")], 1);
    add(knob("acid-bass", ""), [("cutoff", "2000"), ("res", "0"), ("env", "100"), ("accent", "0"), ("drive", "90"), ("tone", "0")].map(|(k, v)| (format!("param {k}"), knob("acid-bass", &format!("{k}={v}")))).to_vec());
    add(knob("resonator-string", ""), [("bright", "5"), ("structure", "95"), ("exciter", "impulse"), ("mix", "100")].map(|(k, v)| (format!("param {k}"), knob("resonator-string", &format!("{k}={v}")))).to_vec());
    for r in ["kick", "snare", "hihat", "clap"] {
        // (beside a bass: the deck's loudness stage takes back what a lone part's level gives)
        let p = |x: &str| prog(&[&format!("deck A: {r} x x x x x x x x x x x x x x x x {x} | bass a1 a1 a1 a1")], 1);
        add(p(""), [("vel", "40"), ("gain", "-12db"), ("swing", "0.8")].map(|(k, v)| (format!("param {k} ({r})"), p(&format!("{k}={v}")))).to_vec());
        let p = |x: &str| prog(&[&format!("deck A: {r} x{x} ~ x ~")], 1);
        add(p(""), [("accent", "!"), ("ghost", "."), ("flam", "&"), ("ratchet", ":4")].map(|(n, m)| (format!("mark {n} ({r})"), p(m))).to_vec());
    }
    let chance = |x: &str| prog(&[&format!("deck A: hihat x*16?0.5 {x}")], 2);
    add(chance("seed=1"), vec![("param seed".into(), chance("seed=2"))]);
    // inst= and kit= are the voices and kits above, once more by their own names; sound= is the same choice by role
    add(melody(""), ["inst=wobble-lead"].map(|x| ("param inst".to_string(), melody(x))).to_vec());
    add(kit("kick", ""), vec![("param kit".into(), kit("kick", "kit=drums-808")), ("param sound (kick, a kit)".into(), kit("kick", "sound=kit:drums-808"))]);
    add(melody(""), vec![("param sound (synth)".into(), melody("sound=synth:wobble-lead")), ("param sound (inst)".into(), melody("sound=inst:wobble-lead"))]);
    let chords = |x: &str| prog(&[&format!("deck B: harmony <i VI III VII> len=4 {x}")], 4);
    add(chords(""), vec![("param voice-lead".into(), chords("voice-lead")), ("param late".into(), chords("late=0..30")), ("param strum".into(), chords("strum=20")), ("param tilt".into(), chords("tilt=60"))]);

    // the calls: against the plain pattern they are given
    let m = "[a4 c5 ~ e5 g5 ~ a5 ~]";
    let b = |p: &str| prog(&[&format!("deck B: melody {p}")], 4);
    let calls = [
        ("e", "e(3,8)".to_string()), ("euclid", "euclid(5,8)".into()), ("markov", "markov(am, 0.5, 3)".into()), ("jam", "jam([1 1 3 5 7], 0.7, 3)".into()), ("comp", "comp(<am9 d13>, [x ~ 3 5])".into()), ("fit", "fit([a4 c5 e5 g5], <f7b9 ab13>)".into()), ("rich", "fit([a4 c5 e5 g5], rich(<e7b9 a#m>, 0.9))".into()), ("pick", "pick(1, x, [a4 ~ c5 ~])".into()), ("arp", "arp(am7, up, 8)".into()), ("against", "against(3, 4)".into()), ("chord", "chord(am7)".into()),
        ("maybe", format!("maybe({m}, 0.4)")), ("transpose", format!("transpose({m}, 5)")), ("octave", format!("octave({m}, 1)")), ("reverse", format!("reverse({m})")), ("rotate", format!("rotate({m}, 2)")),
        ("every", format!("every(2, {m})")), ("degrade", format!("degrade({m}, 0.5)")), ("slow", format!("slow({m}, 2)")), ("fast", format!("fast({m}, 2)")), ("humanize", format!("humanize({m}, 3, 40)")),
        ("vary", format!("vary({m}, 0.6, 7)")), ("rests", format!("rests({m})")), ("deg", "deg(1 b3 5' ~)".into()), ("choose", "choose [a4 c5 e5] weights 3 1 1".into()), ("numeral", "V7 ~ ~ ~".into()), ("alternation", "<a4 c5>".into()), ("polyphony", "[a4,c5] e5".into()),
    ];
    add(b(m), calls.iter().map(|(n, p)| (format!("call {n}"), b(p))).collect());

    // the settings, and a section's own
    let song = |head: &str, inner: &str| format!("#! beatscript 2\n{head}section s 2 bars {{\n{inner}  deck A: kick x x x x | hihat x*16\n  deck B: bass 1 ~ 3 5\n}}\narrange s\nend after s\n");
    let plain = "tempo 120\nkey am\n";
    add(song(plain, ""), vec![
        ("statement tempo".into(), song("tempo 90\nkey am\n", "")), ("statement key".into(), song("tempo 120\nkey dm\n", "")), ("statement swing".into(), song("tempo 120\nkey am\nswing 0.6\n", "")),
        ("statement key (section)".into(), song(plain, "  key dm\n")), ("statement tempo (section)".into(), song(plain, "  tempo 90\n")), ("statement tempo (ramp)".into(), song(plain, "  tempo 120 -> 80 over 2 bars\n")),
    ]);

    // the controls: on a deck and on the master, set, moved and swung
    for t in ["deck A", "master"] {
        let mut v: Vec<(String, String, &str, &str, &str, &str)> = Vec::new();
        for (a, set, from, to, centre, depth) in [
            ("filter lp", "300", "300", "8k", "2k", "1500"), ("filter hp", "3k", "30", "4k", "1k", "900"), ("delay", "0.7", "0", "0.8", "0.5", "0.4"), ("reverb", "0.8", "0", "0.8", "0.5", "0.4"), ("crush", "1", "0", "0.9", "0.5", "0.4"),
            ("drive", "0.9", "0", "0.8", "0.5", "0.4"), ("level", "0.2", "0.1", "1", "0.5", "0.4"), ("low", "0", "0", "1", "0.5", "0.4"), ("mid", "0", "0", "1", "0.5", "0.4"), ("high", "0", "0", "1", "0.5", "0.4"), ("trim", "-6db", "-6db", "+6db", "0", "6"),
            ("comp", "1", "0", "1", "0.5", "0.4"), ("tape", "1", "0", "1", "0.5", "0.4"), ("tilt", "-1", "-1", "1", "0", "0.9"), ("noise", "1", "0", "1", "0.5", "0.4"),
        ] {
            let (eq, bus) = (matches!(a, "low" | "mid" | "high"), matches!(a, "comp" | "tape" | "tilt" | "noise"));
            if t != "master" && bus {
                continue;
            }
            // (a deck's bands are knobs, the master's are dB)
            let (set, from, to, centre, depth) = if t == "master" && eq { ("9db", "-9db", "9db", "0", "8") } else { (set, from, to, centre, depth) };
            v.push((a.to_string(), format!("{t}: {a} {set}"), from, to, centre, depth));
        }
        let mut variants = Vec::new();
        for (a, set, from, to, centre, depth) in &v {
            let word = a.split(' ').next().unwrap();
            let kind = if a.contains(' ') { format!("{a}, ") } else { String::new() };
            variants.push((format!("control {word} ({kind}{t})"), bed(&[set], 2)));
            variants.push((format!("control {word} ({kind}{t}, a ramp)"), bed(&[&format!("{t}: {a} {from} -> {to} over 2 bars")], 2)));
            variants.push((format!("control {word} ({kind}{t}, an lfo)"), bed(&[&format!("{t}: {a} lfo sine 1 bar center={centre} depth={depth}")], 2)));
        }
        variants.push((format!("control resonator ({t})"), bed(&[&format!("{t}: resonator c3 0.6")], 2)));
        add(bed(&[], 2), variants);
        let f = format!("{t}: filter lp 800");
        add(bed(&[&f], 2), vec![(format!("control resonance ({t})"), bed(&[&f, &format!("{t}: resonance 0.9")], 2))]);
        let r = format!("{t}: resonator c3 0.6");
        add(bed(&[&r], 2), ["bell", "bar", "membrane", "decay 0.1", "bright 0.05", "a4 0.6"].map(|k| (format!("control resonator ({t}, {k})"), bed(&[&r, &format!("{t}: resonator {k}")], 2))).to_vec());
    }
    add(bed(&[], 4), [
        ("control loudness", "master: loudness -20lufs"), ("control auto", "master: auto off"), ("control crossfader", "crossfader 0"), ("control shift", "deck A: shift 2"), ("control duck", "duck B under A.kick 12db"), ("control mix", "mix { A level 0.3 }"), ("control mix (eq)", "mix { A eq low -12 }"),
        ("control mute", "at bar 2: deck A: mute"), ("control stop", "at bar 2: deck A: stop"), ("control mute (a part)", "at bar 2: deck A: mute kick"), ("control solo", "at bar 2: deck A: solo drums"), ("control loop", "at bar 2: deck A: loop 1 beats"),
        ("control jump", "at bar 2: deck A: jump -2 beats"), ("control load", "at bar 2: deck B: load techno:42"), ("control sync", "at bar 2: deck B: sync"), ("control swap", "at bar 2: swap pairs"), ("control queue", "at bar 2: queue next"),
        ("statement do (fx)", "do fx set param=drive value=0.9"), ("statement do (mixer)", "do mixer deck=A volume=0.2"), ("statement do (inserts)", "do inserts set target=Master param=reverb.mix value=1"), ("statement do (vocoder)", "vocoder set carrier=B modulator=A on=true mix=1"),
        ("statement do (trick)", "at bar 2 for 1 bars: trick on deck=A kind=stutter"), ("statement do (freeze)", "at bar 2: freeze phrase bars=1"), ("statement control", "control: crossfader 0"),
        ("call knob", "master: filter lp 200 + knob(1) * 400"), ("statement at", "at bar 2: master: filter lp 200"), ("statement every", "every 2 bars for 1 bars: master: filter lp 200"), ("statement on", "on next bar: master: filter lp 200"), ("statement at (a placed part)", "at bar 2: deck B: melody a4 c5 e5 a5"),
    ].map(|(n, l)| (n.to_string(), bed(&[l], 4))).to_vec());
    add(bed(&[], 2), vec![("statement do (wheel)".into(), bed(&["wheel load preset=music-box", "wheel play"], 2))]);
    add(bed(&["master: trim +12db"], 2), vec![("control limit".into(), bed(&["master: trim +12db", "master: limit -6dbtp"], 2))]);
    add(bed(&["deck A: mute"], 4), vec![("control unmute".into(), bed(&["deck A: mute", "at bar 2: deck A: unmute"], 4))]);
    add(bed(&["deck B: stop"], 4), vec![("control play".into(), bed(&["deck B: stop", "at bar 2: deck B: play"], 4))]);
    let two = |l: &str| format!("#! beatscript 2\ntempo 120\nkey am\n{l}\nsection sa 2 bars {{\n  {a}\n  {b}\n}}\nsection sb 2 bars {{\n  {a}\n  {b}\n}}\narrange sa sb\nend after sb\n", a = BED[0], b = BED[1]);
    add(two(""), vec![("statement after".into(), two("after sa: master: filter lp 200")), ("statement before".into(), two("before sb 1 bars: master: filter lp 200"))]);
    add(bed(&[], 2), vec![("statement repeat".into(), bed(&["repeat 2 every 1 bars {", "  master: filter lp 300 + $i * 900", "}"], 2))]);

    // the macros: on a deck of drums and notes, so each has something to work on (pan and shape work tonal parts)
    let full = ["deck A: kick x x x x | hihat x*16 | melody a4 c5 e5 g5 a5 g5 e5 c5 | bass a1 a1 c2 e2", BED[1]];
    let fire = |l: &str| prog_at(&[&full[..], &["at bar 1: master: filter off", l]].concat(), 3, 160, "am");
    add(fire(""), djlive::macros::V1.iter().filter(|e| e.id != "tempo-anchor" && e.id != "feel-reset").map(|e| {
        let own = matches!(e.length, djlive::macros::Length::Own);
        (format!("macro {}", e.id), fire(&format!("at bar 1: macro {} on A{}", e.id, if own { "" } else { " over 1 bars" })))
    }).collect());

    // (the anchor holds the tempo a change has left; the reset lets go of a feel)
    let anchored = |l: &str| format!("#! beatscript 2\ntempo 100\ndeck A: kick x x x x | bass a1 a1 c2 e2\nat bar 1: tempo 140\n{l}\nend at bar 5\n");
    add(anchored(""), vec![("macro tempo-anchor".into(), anchored("at bar 2: macro tempo-anchor on A over 2 bars"))]);
    add(fire("at bar 1: macro feel-ambient on A over 2 bars"), vec![("macro feel-reset".into(), fire("at bar 1: macro feel-ambient on A over 2 bars\n  at bar 2: macro feel-reset on A over 1 bars"))]);

    // the arrange mutations and the evolve rules
    let mutate = |op: &str| format!("#! beatscript 2\ntempo 120\nkey am\nlet pat = [1 3! ~ 5 ~ 8 1 ~]\nlet other = [5 ~ 5 5 ~ ~ 3 1]\nsection one 1 bars {{\n  deck B: melody pat inst=detuned-saw\n}}\nsection two 2 bars {{\n  deck B: melody pat inst=detuned-saw\n}}\narrange {{\n  one\n  {op}\n  two\n}} end\n");
    let args = |op: &str| match op {
        "rot" | "up" | "down" => " 2", "thin" | "drift" => " 0.6", "fill" | "ratchet" | "accent" => " 0.9", "euclid" => " 3", "stutter" => " 4", "swing" | "oct" | "voice" => " 1", "vel" => " -1", "morph" => " other 0.9", "xfer" | "mask" => " other", "jux" => " rev", _ => "",
    };
    let chords = |op: &str| mutate(op).replace("[1 3! ~ 5 ~ 8 1 ~]", "<chord(am7) chord(g7)>");
    let on_chords = ["spread", "voice"];
    add(mutate("# none"), djlive::mutate::operator_names().into_iter().filter(|n| !on_chords.contains(n)).map(|n| (format!("mutation {n}"), mutate(&format!("~ pat {n}{}", args(n))))).collect());
    add(chords("# none"), on_chords.iter().map(|n| (format!("mutation {n}"), chords(&format!("~ pat {n}{}", args(n))))).collect());
    let evolve = |r: &str| prog(&["deck B: melody [a4 c5 ~ e5 ~ g5 ~ ~] | bass [a1 ~ e2 ~]", "deck A: kick x ~ x ~ | hihat x*8", if r.is_empty() { "" } else { "evolve every 1 bars {" }, r, if r.is_empty() { "" } else { "}" }], 3);
    add(evolve(""), vec![("statement evolve".into(), evolve("melody: rotate 1"))]);
    add(evolve(""), beatscriptls::lang::EVOLVE_OPS.iter().map(|(n, _)| {
        let rule = match *n { "thin" => "hihat: thin 0.4".into(), "fill" => "kick: fill 0.8".into(), "rotate" | "octave" => format!("melody: {n} 1"), "transpose" => "melody: transpose 3".into(), "slow" | "fast" => format!("melody: {n} 2"), _ => format!("melody: {n}") };
        (format!("evolve {n}"), evolve(&rule))
    }).collect());

    // a knob turned is another number in the program
    let knob = |n: u32| prog(&["deck B: bass [a1 a1! c2 e2] inst=acid-bass cutoff=bite res=70"], 2).replacen("tempo", &format!("knob bite = {n} in 100..4000 exp\ntempo"), 1);
    add(knob(200), vec![("statement knob".into(), knob(3000))]);
    let swept = |l: &str| prog(&["deck B: bass [a1 a1! c2 e2] inst=acid-bass cutoff=400 res=70", l], 2);
    add(swept(""), vec![("control acid (sweep)".into(), swept("do acid deck=B sweep=2")), ("control acid (cutoff)".into(), swept("do acid deck=B cutoff=3000"))]);

    // the sung line, and each voice for it
    let sing = |l: &str| prog(&["deck A: kick x ~ x ~", "deck B: melody [a4 c5 e5 c5]", l], 2);
    let words = "deck B: sing \"lamps in the harbor\" on melody";
    add(sing(""), vec![("control sing".into(), sing(words))]);
    add(sing(words), ["robot-choir", "android", "choir-aah", "choir-ooh", "soprano", "bass-choir", "talkbox", "klatt", "klatt-robot"].map(|v| (format!("sing voice {v}"), sing(&format!("{words} voice={v}")))).to_vec());

    // what the arrangement does
    let form = |a: &str, e: &str| format!("#! beatscript 2\ntempo 120\nkey am\nsection groove 1 bars {{\n  deck A: kick x x x x\n}}\nsection wash 1 bars {{\n  deck B: melody a4 c5 e5 a5\n}}\n{a}\n{e}\n");
    add(form("arrange groove wash", ""), vec![("call stack".into(), form("arrange stack(groove, wash)", "")), ("call then".into(), form("arrange then(wash, groove)", "")), ("statement arrange".into(), form("arrange groove groove wash", "")), ("statement end".into(), form("arrange groove wash", "end after groove"))]);
    let named = "arrange main: groove wash end\narrange alt: wash groove end";
    add(form(named, ""), vec![("statement start".into(), form(named, "start alt"))]);

    out.push(Group { base: voice(""), variants: voices, page: true, unlike_each_other: true });
    // a mix move is the worklet's own scheduler on the page
    let moved = |l: &str| prog_at(&[full[0], full[1], l], 6, 160, "am");
    out.push(Group { base: moved(""), variants: ["filter_exit", "echo_out", "loop_roll", "bass_swap", "phrase_sync"].map(|k| (format!("control move ({k})"), moved(&format!("at bar 1: move {k} on A over 2 bars")))).to_vec(), page: false, unlike_each_other: false });
    out
}

// ---- what is known ------------------------------------------------------------------------------------------------------

/// A feature that checks and is not heard, where, and why. Take an entry out when it is heard.
const KNOWN: &[(&str, &[At], &str)] = &[
    ("voice acid-bass", BOTH, "`acid` is its other name (BEATSCRIPT.md, `inst=`)"),
    ("voice resonator-string", BOTH, "`resonator` is its other name (docs/beatscript/ext-resonator.md)"),
    ("voice fm-bass", BOTH, "`bass`, `fm-bass` and `drop-bass` are one voice (BEATSCRIPT.md, \"Sounds\")"),
];

const BOTH: &[At] = &[At::Render, At::Page];

/// Words of the language's tables with no case here, and why.
const NO_CASE: &[(&str, &str)] = &[
    ("call pad", "a performed input: 0 until a pad is pressed"),
    ("statement launch", "a performed input: nothing until a pad is pressed"),
    ("param route", "sends the part to a TD-3 on a cable"),
    ("statement let", "a name: what it names is heard"),
    ("statement def", "a name: what its call writes is heard"),
    ("statement section", "every case here is one"),
    ("statement import", "a stored program's names: the host's snippets"),
    ("statement use", "a name for a source (djlive tests/uses.rs)"),
    ("statement wire", "joins two defs' ports: written out before anything plays"),
    ("statement assert", "a statement about the program: it is checked, not played"),
    ("statement loop", "the song has no end: a render is as long as it is asked for"),
    ("statement next", "what comes after the last bar: a render is one lap (beatscript-api tests/run.rs)"),
    ("statement cue", "a place in a sample, the DJ tier's (`needs: booth`)"),
    ("statement row", "a sample's place, the booth's (`needs: booth`)"),
    ("statement sample", "a sound file on the host"),
    ("statement set", "a program of stored programs (beatscript-api tests/albums.rs)"),
    ("statement album", "a program of stored programs (beatscript-api tests/albums.rs)"),
    ("statement station", "a radio: it compiles to its first track (beatscript-api tests/station.rs)"),
];

// ---- the run ----------------------------------------------------------------------------------------------------------------

fn db(x: f64) -> f64 {
    if x <= 1e-10 { -200.0 } else { 20.0 * x.log10() }
}

fn rms(x: impl Iterator<Item = f64>) -> f64 {
    let (mut s, mut n) = (0.0, 0usize);
    for v in x {
        s += v * v;
        n += 1;
    }
    if n == 0 { 0.0 } else { (s / n as f64).sqrt() }
}

fn level(x: &Pcm) -> f64 {
    db(rms(x.iter().flatten().map(|v| f64::from(*v))))
}

/// How far the difference of two renders is under the louder one, in dB (0 when they are not as long as each other).
fn apart(a: &Pcm, b: &Pcm) -> f64 {
    if a.len() != b.len() {
        return 0.0;
    }
    db(rms(a.iter().zip(b).flat_map(|(p, q)| [f64::from(p[0] - q[0]), f64::from(p[1] - q[1])]))) - level(a).max(level(b))
}

/// What one program does: its render and the page's (when it is asked for), and what is said of what they do not play.
struct Played {
    render: Result<Pcm, String>,
    page: Option<Result<Pcm, String>>,
    notes: String,
    warnings: Vec<String>,
}

impl Played {
    /// Is it said that the line `with` adds to `base` does nothing there? `check`'s warnings of the browser are the page's.
    fn said(&self, base: &Played, at: At) -> bool {
        let mut new = self.warnings.iter().filter(|w| !base.warnings.contains(w));
        match at {
            At::Page => new.next().is_some(),
            At::Render => self.notes.contains("not in this render") || new.any(|w| !w.contains("the browser does not play this")),
        }
    }
}

fn play(text: &str, page: bool) -> Played {
    fn caught<T>(f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|_| Err("panicked".into()))
    }
    let (render, notes) = match caught(|| cli_render(text)) {
        Ok((x, notes)) => (Ok(x), notes),
        Err(e) => (Err(e), String::new()),
    };
    let n = render.as_ref().map_or(0, Vec::len);
    let page = page.then(|| caught(|| page_render(text, n)));
    let report = JsonValue::parse(&beatscript_api::check_json(text)).expect("the check's report");
    let warnings = report.get("diagnostics").and_then(JsonValue::as_array).map_or(Vec::new(), |d| d.iter().filter(|d| d.get("severity").and_then(JsonValue::as_str) != Some("info")).filter_map(|d| d.get("message").and_then(JsonValue::as_str).map(str::to_string)).collect());
    Played { render, page, notes, warnings }
}

/// What a group's renders say: (the case, where, what was wrong) for every variant that is not heard.
fn judge(g: &Group, got: &[Played], out: &mut Vec<(String, At, String)>, warned: &mut Vec<String>, show: bool) {
    for at in [At::Render, At::Page] {
        let of = |i: usize| match at { At::Render => Some(&got[i].render), At::Page => got[i].page.as_ref() };
        let Some(base) = of(0) else { continue };
        let base = base.as_ref().unwrap_or_else(|e| panic!("a base does not play ({at:?}): {e}\n{}", g.base));
        assert!(level(base) > SOUNDS_DB, "a base is silent ({at:?}):\n{}", g.base);
        for (i, (name, text)) in g.variants.iter().enumerate() {
            let x = match of(i + 1).unwrap() {
                Ok(x) => x,
                Err(e) => { out.push((name.clone(), at, format!("does not play: {e}\n{text}"))); continue }
            };
            let d = apart(base, x);
            if show {
                println!("{name:<44} {at:?}  {:>7.1} dB, {d:>7.1} dB from without", level(x));
            }
            if level(x) <= SOUNDS_DB {
                out.push((name.clone(), at, "is silent".into()));
            } else if d <= HEARD_DB {
                if got[i + 1].said(&got[0], at) {
                    warned.push(format!("  {name} ({at:?})"));
                } else {
                    out.push((name.clone(), at, "sounds as it does without, and nothing says so".into()));
                }
            } else if g.unlike_each_other {
                if let Some(j) = (0..i).find(|j| of(j + 1).unwrap().as_ref().is_ok_and(|y| apart(x, y) <= HEARD_DB)) {
                    out.push((name.clone(), at, format!("sounds as `{}` does", g.variants[j].0)));
                }
            }
        }
    }
}

#[test]
fn every_feature_is_heard() {
    let only = std::env::var("HEARD").ok();
    let mut groups = groups();
    if let Some(o) = &only {
        for g in &mut groups { g.variants.retain(|v| v.0.contains(o.as_str())); }
        groups.retain(|g| !g.variants.is_empty());
    }
    // every program is a job; a group's renders are kept only until its last is in
    let jobs: Vec<(usize, usize)> = groups.iter().enumerate().flat_map(|(g, x)| (0..=x.variants.len()).map(move |i| (g, i))).collect();
    let done: Vec<Mutex<BTreeMap<usize, Played>>> = groups.iter().map(|_| Mutex::new(BTreeMap::new())).collect();
    let (next, wrong, warned) = (AtomicUsize::new(0), Mutex::new(Vec::new()), Mutex::new(Vec::new()));
    let threads = std::thread::available_parallelism().map_or(4, usize::from).min(8);
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| while let Some(&(g, i)) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                let grp = &groups[g];
                let got = play(if i == 0 { &grp.base } else { &grp.variants[i - 1].1 }, grp.page);
                let mut d = done[g].lock().unwrap();
                d.insert(i, got);
                if d.len() == grp.variants.len() + 1 {
                    let all: Vec<Played> = std::mem::take(&mut *d).into_values().collect();
                    let (mut w, mut said) = (Vec::new(), Vec::new());
                    judge(grp, &all, &mut w, &mut said, only.is_some());
                    wrong.lock().unwrap().extend(w);
                    warned.lock().unwrap().extend(said);
                }
            });
        }
    });
    let mut wrong = wrong.into_inner().unwrap();
    wrong.sort();
    let known = |name: &str, at: At| KNOWN.iter().any(|k| k.0 == name && k.1.contains(&at));
    let new: Vec<String> = wrong.iter().filter(|w| !known(&w.0, w.1)).map(|w| format!("  {} ({:?}): {}", w.0, w.1, w.2)).collect();
    let cases: BTreeSet<&str> = groups.iter().flat_map(|g| g.variants.iter().map(|v| v.0.as_str())).collect();
    let heard: Vec<String> = KNOWN.iter().filter(|k| only.is_none() || cases.contains(k.0)).flat_map(|k| k.1.iter().map(move |at| (k, *at))).filter(|(k, at)| !wrong.iter().any(|w| w.0 == k.0 && w.1 == *at)).map(|(k, at)| format!("  {} ({at:?}), listed because: {}{}", k.0, k.2, if cases.contains(k.0) { "" } else { " (no case has this name)" })).collect();
    let mut warned = warned.into_inner().unwrap();
    warned.sort();
    println!("{} programs, {} known; not heard, and said so ({}):\n{}", jobs.len(), KNOWN.len(), warned.len(), warned.join("\n"));
    assert!(new.is_empty() && heard.is_empty(), "\nchecks, and is not heard ({}):\n{}\n\nin KNOWN, and heard now: take it out ({}):\n{}\n", new.len(), new.join("\n"), heard.len(), heard.join("\n"));
}

/// A song whose deck B is a held bass and whose kick is heard only by the pump (deck A's fader is down; the pump listens before
/// it): `duck` in two sections with one without between them, then a section deck B comes in on with a duck. `line` is the duck.
fn ducked(line: &str) -> String {
    let both = "  deck A: kick x ~ x ~\n  deck B: bass c2 len=16\n";
    let sec = |name: &str, body: &str| format!("section {name} 2 bars {{\n{body}}}\n");
    format!(
        "#! beatscript 2\ntempo 124\ndeck A: level 0\n{}{}{}{}{}arrange one gap two rest enter\nend after enter\n",
        sec("one", &format!("{both}  {line}\n")),
        sec("gap", both),
        sec("two", &format!("{both}  {line}\n")),
        sec("rest", "  deck A: kick x ~ x ~\n"),
        sec("enter", &format!("{both}  {line}\n")),
    )
}

/// How far each beat of `x` is under the same beat of `plain`, in dB: the 5 to 30 ms after it (where a pump is down) and the 350 to
/// 450 ms after it (where it is back). None: a beat where nothing plays.
fn dips(x: &Pcm, plain: &Pcm, bpm: f64) -> Vec<Option<(f64, f64)>> {
    let sr = f64::from(SR);
    let beat = 60.0 / bpm;
    let win = |p: &Pcm, k: usize, a: f64, b: f64| level(&p[((k as f64 * beat + a) * sr) as usize..((k as f64 * beat + b) * sr) as usize].to_vec());
    (0..(plain.len() as f64 / sr / beat).round() as usize)
        .map(|k| (win(plain, k, 0.35, 0.45) > SOUNDS_DB).then(|| (win(x, k, 0.005, 0.03) - win(plain, k, 0.005, 0.03), win(x, k, 0.35, 0.45) - win(plain, k, 0.35, 0.45))))
        .collect()
}

/// `duck` on the page is the render's: down on the same beats, as far, and back before the next; in the second section that writes it
/// as in the first (the same call twice), and let go where its section ends.
#[test]
fn a_duck_on_the_page_goes_down_where_the_render_does() {
    for line in ["duck B under A.kick 12db", "do trick on kind=pump deck=B source=A amount=0.749 div=16"] {
        let (with, without) = (ducked(line), ducked(""));
        let render = dips(&cli_render(&with).unwrap().0, &cli_render(&without).unwrap().0, 124.0);
        let n = cli_render(&with).unwrap().0.len();
        let page = dips(&page_render(&with, n).unwrap(), &page_render(&without, n).unwrap(), 124.0);
        println!("{line}\n  render {render:.1?}\n  page   {page:.1?}");
        assert_eq!(render.len(), 40, "{line}");
        for (k, (r, p)) in render.iter().zip(&page).enumerate() {
            match (r, p) {
                (Some(r), Some(p)) => assert!((r.0 - p.0).abs() < 1.0 && (r.1 - p.1).abs() < 1.0, "{line}, beat {k}: the render {r:?}, the page {p:?}"),
                (r, p) => assert_eq!(r.is_some(), p.is_some(), "{line}, beat {k}"),
            }
        }
        // (a pump starts on the beat after its line: the first kick of a section is before it)
        let down = |k: usize| page[k].is_some_and(|d| d.0 < -6.0 && d.1 > -1.0);
        assert!([2, 4, 6].iter().all(|k| down(*k)), "{line}: down on the kicks of the first section: {page:.1?}");
        if line.starts_with("duck") {
            assert!([10, 12, 14].iter().all(|k| page[*k].is_some_and(|d| d.0.abs() < 0.5)), "{line}: let go where its section ends: {page:.1?}");
        }
        assert!([18, 20, 22, 34, 36, 38].iter().all(|k| down(*k)), "{line}: and down again in the sections after: {page:.1?}");
    }
}

/// The pump lets go when it is told to, now: what the page sends for each deck a program ducked when it is stopped (engine.js
/// `resetLive`). A kick on every beat, and the off on the second bar's line: down before it, not after.
#[test]
fn a_pump_told_to_stop_lets_go_on_the_page_as_in_the_render() {
    let song = |lines: &str| format!("#! beatscript 2\ntempo 124\ndeck A: level 0\nsection s 3 bars {{\n  deck A: kick x x x x\n  deck B: bass c2 len=16\n}}\narrange s\nend after s\n{lines}");
    let with = song("at bar 0: do trick on kind=pump deck=B source=A amount=0.749 div=16\nat bar 1: do trick off kind=pump deck=B quant=now\n");
    let without = song("");
    let (render, plain) = (cli_render(&with).unwrap().0, cli_render(&without).unwrap().0);
    let n = render.len();
    for (at, d) in [("render", dips(&render, &plain, 124.0)), ("page", dips(&page_render(&with, n).unwrap(), &page_render(&without, n).unwrap(), 124.0))] {
        println!("{at} {d:.1?}");
        assert!([2, 3].iter().all(|k| d[*k].is_some_and(|x| x.0 < -6.0)), "{at}: down while it is on: {d:.1?}");
        // (the page acts within a pass of the line, so the kick on the line itself may still be ducked)
        assert!((5..12).all(|k| d[k].is_some_and(|x| x.0.abs() < 0.5 && x.1.abs() < 0.5)), "{at}: let go: {d:.1?}");
    }
}

/// The language's tables, each word with a case (or a line in [`NO_CASE`]).
#[test]
fn every_documented_feature_has_a_case() {
    use beatscriptls::lang;
    let have: BTreeSet<String> = groups().iter().flat_map(|g| g.variants.iter().map(|v| v.0.split(" (").next().unwrap().to_string())).collect();
    let mut want: BTreeSet<String> = BTreeSet::new();
    want.extend(lang::PART_PARAMS.iter().map(|p| format!("param {}", p.0)));
    want.extend(lang::CALLS.iter().map(|c| format!("call {}", c.name)));
    want.extend(lang::EVOLVE_OPS.iter().map(|e| format!("evolve {}", e.0)));
    want.extend(djlive::mutate::operator_names().into_iter().map(|n| format!("mutation {n}")));
    want.extend(djlive::macros::VERSIONS.iter().flat_map(|v| v.iter()).map(|m| format!("macro {}", m.id)));
    want.extend(lang::STATEMENTS.iter().map(|s| format!("statement {}", s.0)));
    want.extend(lang::words_of("program").into_iter().filter(|w| !lang::action_doc(w).is_empty()).map(|w| format!("control {w}")));
    want.extend(instruments("voices").iter().map(|v| format!("voice {v}")));
    want.extend(instruments("kits").iter().filter(|k| *k != "drums").map(|k| format!("kit {k}")));
    let quiet: BTreeSet<String> = NO_CASE.iter().map(|n| n.0.to_string()).collect();
    let missing: Vec<&String> = want.iter().filter(|w| !have.contains(*w) && !quiet.contains(*w)).collect();
    assert!(missing.is_empty(), "documented, and no case here says it is heard: {missing:#?}");
    let stale: Vec<&String> = quiet.iter().filter(|q| have.contains(*q) || !want.contains(*q)).collect();
    assert!(stale.is_empty(), "in NO_CASE, and has a case or is no word of the language: {stale:#?}");
}
