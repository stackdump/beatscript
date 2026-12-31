//! The master bus's colour in the offline render (`render`, `listen`): `master: tape`, `tilt` and `noise` reach the engine's
//! bus (djrust `fx::bus_color`) through the same `master_bus` live op the page sends, the same text renders the same samples
//! every time, each knob does what it says, a section's own line overrides the program's for that section, and `listen`
//! reports the colour it heard. A program with no colour line renders as before: `render_moves.rs`'s pins hold.
//!
//! The render and listen are included by path, as in `render_inproc.rs`.

#![allow(dead_code)]

#[path = "../src/render.rs"]
mod render;

#[path = "../src/listen.rs"]
mod listen;

#[path = "../src/mix.rs"]
mod mix;

use std::time::Instant;

use djengine::json::JsonValue;
use render::{Events, Format, Options};

const SR: u32 = 22_050;

fn render(text: &str) -> Vec<u8> {
    let o = Options { sr: SR, format: Format::S16le, ..Options::default() };
    let mut pcm: Vec<u8> = Vec::new();
    let mut err: Vec<u8> = Vec::new();
    {
        let mut ev = Events::new(&mut err);
        render::render_to(text, &o, &mut pcm, &mut ev, Instant::now()).unwrap_or_else(|e| panic!("{text}: {}", e.message));
    }
    pcm
}

fn hex(b: &[u8]) -> String {
    djengine::cid::sha256(b).iter().map(|x| format!("{x:02x}")).collect()
}

/// The left channel as floats.
fn left(pcm: &[u8]) -> Vec<f64> {
    pcm.chunks_exact(4).map(|c| f64::from(i16::from_le_bytes([c[0], c[1]])) / 32768.0).collect()
}

fn rms(x: &[f64]) -> f64 {
    (x.iter().map(|v| v * v).sum::<f64>() / x.len().max(1) as f64).sqrt()
}

fn db(x: f64) -> f64 {
    20.0 * x.max(1e-12).log10()
}

/// Peak over RMS, dB.
fn crest_db(x: &[f64]) -> f64 {
    let peak = x.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    db(peak) - db(rms(x))
}

/// A one-pole highpass (the highs' share of a signal), at `hz`.
fn highs(x: &[f64], hz: f64) -> Vec<f64> {
    let k = (-2.0 * std::f64::consts::PI * hz / f64::from(SR)).exp();
    let mut lp = 0.0;
    x.iter()
        .map(|v| {
            lp = lp * k + v * (1.0 - k);
            v - lp
        })
        .collect()
}

// (the auto master off: a program with a colour line has a master of its own, so its plain twin must not get the engine's)
const BODY: &str = "#! beatscript 2\ntempo 120\nmaster: auto off\ndeck A: kick x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ | hihat ~ ~ x ~ ~ ~ x ~ ~ ~ x ~ ~ ~ x ~\ndeck B: bass a1 ~ a1 ~ c2 ~ a1 ~ e1 ~ a1 ~ g1 ~ a1 ~ inst=sub-bass | harmony <chord(am) chord(f)> inst=warm-pad\n";

fn with(lines: &str) -> String {
    format!("{BODY}{lines}end at bar 4\n")
}

#[test]
fn the_same_text_renders_the_same_samples() {
    let t = with("master: tape 0.4\nmaster: tilt dark\nmaster: noise 0.5\n");
    assert_eq!(hex(&render(&t)), hex(&render(&t)));
}

#[test]
fn colour_off_is_no_colour() {
    // every knob at its rest renders the samples of the program with no colour line
    let dry = render(&with(""));
    let off = render(&with("master: tape 0\nmaster: tilt flat\nmaster: noise off\n"));
    assert_eq!(hex(&dry), hex(&off));
}

#[test]
fn tape_rounds_the_peaks() {
    let dry = left(&render(&with("")));
    let wet = left(&render(&with("master: tape 0.8\n")));
    let (a, b) = (crest_db(&dry), crest_db(&wet));
    assert!(b < a - 1.0, "crest dry {a:.2} dB, tape {b:.2} dB");
}

#[test]
fn a_dark_tilt_takes_the_highs_down_and_a_bright_one_up() {
    let dry = left(&render(&with("")));
    let dark = left(&render(&with("master: tilt -1\n")));
    let bright = left(&render(&with("master: tilt 1\n")));
    let h = |x: &[f64]| db(rms(&highs(x, 3000.0)));
    let (d, k, b) = (h(&dry), h(&dark), h(&bright));
    assert!(k < d - 3.0 && b > d + 2.0, "highs: dry {d:.1}, dark {k:.1}, bright {b:.1} dB");
}

#[test]
fn noise_lays_a_hiss_bed_at_its_level() {
    // a program that is silent but for the hiss: its level is the knob's, -84 + 48 x noise dBFS
    let t = "#! beatscript 2\ntempo 120\ndeck A: kick ~ ~ ~ ~\nmaster: noise 0.75\nend at bar 4\n";
    let x = left(&render(t));
    let tail = &x[x.len() / 2..];
    let want = -84.0 + 48.0 * 0.75;
    // (the 500 Hz highpass and the s16 render take a little off white noise's level)
    assert!((db(rms(tail)) - want).abs() < 1.5, "hiss {:.1} dBFS, want {want}", db(rms(tail)));
}

#[test]
fn a_section_overrides_the_programs_colour_for_itself() {
    // the program is dark; the second section is bright for itself: its highs are up against the first's
    let t = "#! beatscript 2\ntempo 120\nmaster: tilt -0.8\nsection one 2 bars {\n  deck A: hihat x x x x x x x x x x x x x x x x\n}\nsection two 2 bars {\n  deck A: hihat x x x x x x x x x x x x x x x x\n  master: tilt 0.8\n}\narrange one two\n";
    let x = left(&render(t));
    let bar = (4.0 * 60.0 / 120.0 * f64::from(SR)) as usize;
    let h = highs(&x, 3000.0);
    let (a, b) = (db(rms(&h[bar / 2..2 * bar])), db(rms(&h[2 * bar + bar / 2..4 * bar])));
    assert!(b > a + 6.0, "section a highs {a:.1} dB, section b {b:.1} dB");
}

#[test]
fn listen_reports_the_colour_it_heard() {
    let t = "#! beatscript 2\ntempo 120\nmaster: reverb 0.3\nmaster: tape 0.25\nmaster: tilt -0.2\nsection one 2 bars {\n  deck A: kick x ~ x ~ | hihat ~ x ~ x\n}\nsection two 2 bars {\n  deck A: kick x x x x | hihat x x x x\n  master: tilt -0.6\n  master: noise 0.3\n}\narrange one two\n";
    let lo = listen::ListenOptions { budget_seconds: 0.0, ..listen::ListenOptions::default() };
    let v = listen::listen(t, &lo).unwrap_or_else(|e| panic!("{}", e.message));
    let c = v.get("master_bus").and_then(|b| b.get("colour")).unwrap_or_else(|| panic!("no colour in {}", v.js_stringified()));
    let range = |k: &str| -> (f64, f64) {
        let a = c.get(k).and_then(JsonValue::as_array).unwrap_or_else(|| panic!("no {k} in {}", c.js_stringified()));
        (a[0].as_f64().unwrap(), a[1].as_f64().unwrap())
    };
    assert_eq!(range("tape"), (0.25, 0.25));
    assert_eq!(range("tilt"), (-0.6, -0.2));
    assert_eq!(range("reverb"), (0.3, 0.3));
    assert_eq!(range("noise").1, 0.3);
    // and the settings as the program left them
    let bus = v.get("master_bus").unwrap();
    assert_eq!(bus.get("tilt").and_then(JsonValue::as_f64), Some(-0.6));
}

/// The master's EQ in a render is the engine's three filters on the mix as it was, which are the listener's: the render with the
/// lines is the render without them, put through the stage. With the auto master on too, which does not hear it.
#[test]
fn the_masters_eq_is_its_filters_on_the_finished_mix() {
    use djengine::fx::master_eq::MasterEq;
    for auto in ["off", "on"] {
        let text = |l: &str| with(&format!("master: limit off\n{l}")).replace("auto off", &format!("auto {auto}"));
        let flat = render(&text(""));
        assert!(flat == render(&text("master: low 0db\nmaster: mid 0db\nmaster: high 0db\n")), "flat changes no sample");
        let dry = left(&flat);
        let mut want: Vec<f32> = dry.iter().map(|v| *v as f32).collect();
        let mut eq = MasterEq::new(f64::from(SR));
        eq.set([-6.0, 3.0, -4.0]);
        eq.process(&mut want, &mut dry.iter().map(|v| *v as f32).collect::<Vec<f32>>());
        let got = left(&render(&text("master: low -6db\nmaster: mid 3db\nmaster: high -4db\n")));
        // (from a fifth of a second in: the program's first lines land with nothing to glide from, the filter here glides)
        let from = SR as usize / 5;
        let off: Vec<f64> = got[from..].iter().zip(&want[from..]).map(|(a, b)| a - f64::from(*b)).collect();
        assert!(db(rms(&off)) < db(rms(&got)) - 55.0, "auto {auto}: {:.1} dB off a mix at {:.1}", db(rms(&off)), db(rms(&got)));
        assert!(db(rms(&got.iter().zip(&dry).map(|(a, b)| a - b).collect::<Vec<_>>())) > db(rms(&got)) - 20.0, "it is heard");
    }
}

/// Everything up, on a loud mix, with the auto master and without: under the ceiling.
#[test]
fn every_band_at_nine_stays_under_the_ceiling() {
    let up = "master: low 9db\nmaster: mid 9db\nmaster: high 9db\n";
    for (auto, own, ceiling) in [("on", "", -1.0), ("off", "", -1.0), ("off", "master: trim 12db\n", -1.0), ("on", "master: limit -3dbtp\n", -3.0)] {
        let lo = listen::ListenOptions { budget_seconds: 0.0, ..listen::ListenOptions::default() };
        let v = listen::listen(&with(&format!("{up}{own}")).replace("auto off", &format!("auto {auto}")), &lo).unwrap_or_else(|e| panic!("{}", e.message));
        let tp = v.get("master").and_then(|m| m.get("true_peak_db")).and_then(JsonValue::as_f64).unwrap();
        assert!(tp <= ceiling, "auto {auto}, {own:?}: {tp} dBTP");
        let c = v.get("master_bus").and_then(|b| b.get("colour")).unwrap();
        assert_eq!(c.get("low").map(JsonValue::canonical_js).as_deref(), Some("[9,9]"));
    }
}
