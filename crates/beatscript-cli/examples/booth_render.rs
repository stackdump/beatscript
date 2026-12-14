//! A program rendered the way the booth plays it (`djctl btw render`, djapp's arrangement): `beatscript_render::arrangement`
//! through the offline engine, raw f32le stereo on stdout. The master bus parity check (docs/BEATSCRIPT.md "The master bus")
//! compares it with `beatscript render` (the page's reading) and the page's engine.
//!
//!   cargo run --release -p beatscript-cli --example booth_render -- FILE [--sr 48000] [--bars N] [--pcm out.f32]
//!   cargo run --release -p beatscript-cli --example booth_render -- --meter PCM [--s16] [--sr 48000]
//!
//! Prints the render's integrated loudness (BS.1770, gated) and true peak (BS.1770 4x) as JSON. `--meter` measures raw
//! interleaved stereo PCM instead (f32le, or s16le with `--s16`): `beatscript render`'s output, say.

use std::io::Write;

use djengine::session::arrangement::Arrangement;
use djhost::beatscript_render::arrangement;
use djhost::deck::offline::{render_arrangement, ArrangeRenderOptions};

fn report(left: &[f32], right: &[f32], sr: f64) {
    let lufs = djengine::musicality::loudness::IntegratedLoudness::integrated(left, Some(right), sr);
    let tp = djengine::fx::true_peak::dbtp(left, Some(right));
    println!("{{\"lufs\":{},\"true_peak_db\":{tp:.3},\"seconds\":{:.3}}}", lufs.map_or("null".to_string(), |l| format!("{l:.3}")), left.len() as f64 / sr);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let sr: f64 = args.iter().position(|a| a == "--sr").and_then(|i| args.get(i + 1)).and_then(|s| s.parse().ok()).unwrap_or(48_000.0);
    if let Some(i) = args.iter().position(|a| a == "--meter") {
        let raw = std::fs::read(&args[i + 1]).expect("the PCM");
        let x: Vec<f32> = if args.iter().any(|a| a == "--s16") {
            raw.chunks_exact(2).map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32768.0).collect()
        } else {
            raw.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect()
        };
        let l: Vec<f32> = x.iter().step_by(2).copied().collect();
        let r: Vec<f32> = x.iter().skip(1).step_by(2).copied().collect();
        report(&l, &r, sr);
        return;
    }
    let file = args.first().filter(|a| !a.starts_with("--")).expect("usage: booth_render FILE [--sr N] [--pcm OUT]");
    let text = std::fs::read_to_string(file).expect("the program");
    // checked as `beatscript render` checks it (render.rs `check_text`): the seeded generator, the stored programs, the catalogue
    beatscript_api::generate::install();
    let mut env = djhost::beatscript_env::BeatscriptEnv::new(Some(&beatscript_api::known::Known));
    env.voices.in_nets = true;
    let checked = djlive::compile::check_with(&text, &env.env());
    let Some(c) = checked.compiled else {
        eprintln!("{}", djlive::diag::render_all(&checked.diagnostics, &text));
        std::process::exit(1);
    };
    let (j, beats) = arrangement(&c);
    // `--bars N`: render N bars (4/4) instead of the arrangement's own length (which plays an `end at bar` program past its
    // end, as the booth's deck does), so a comparison with `beatscript render` covers the same span
    let beats = args.iter().position(|a| a == "--bars").and_then(|i| args.get(i + 1)).and_then(|s| s.parse::<f64>().ok()).map_or(beats, |b| b * 4.0);
    let (arr, _) = Arrangement::from_json(&j).expect("an arrangement");
    let r = render_arrangement(&arr, ArrangeRenderOptions { sample_rate: sr, beats: Some(beats), ..Default::default() });
    for (at, why) in &r.refused {
        eprintln!("refused at beat {at}: {why}");
    }
    if let Some(i) = args.iter().position(|a| a == "--pcm") {
        let mut out = std::io::BufWriter::new(std::fs::File::create(&args[i + 1]).expect("the PCM file"));
        for (l, r) in r.audio.left.iter().zip(r.audio.right.iter()) {
            out.write_all(&l.to_le_bytes()).unwrap();
            out.write_all(&r.to_le_bytes()).unwrap();
        }
    }
    report(&r.audio.left, &r.audio.right, sr);
}
