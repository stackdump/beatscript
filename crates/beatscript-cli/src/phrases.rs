//! `beatscript phrases FILE.wav`: the phrases of a recording as `cue` lines to paste into a program (djengine::phrases,
//! docs/beatscript/audio.md "Finding the cue points"). Reads 16-, 24- or 32-bit PCM or 32-bit float WAV (this binary has no
//! decoder: export a stem as WAV); the grid is `--bpm` and `--downbeat` when given, else found from the signal.

use djengine::beatgrid::{dsp_analyze, BeatGrid, DspOpts, GridSource};
use djengine::phrases::{bar_energies, cue_lines, segment, PhraseOpts};

/// Mono samples and the sample rate of a WAV file's bytes.
pub fn read_wav(b: &[u8]) -> Result<(Vec<f32>, f64), String> {
    if b.len() < 12 || &b[0..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return Err("not a WAV file (RIFF/WAVE)".into());
    }
    let u16le = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
    let u32le = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    let (mut fmt, mut data) = (None, None);
    let mut i = 12;
    while i + 8 <= b.len() {
        let (id, len) = (&b[i..i + 4], u32le(i + 4) as usize);
        let body = i + 8..(i + 8 + len).min(b.len());
        match id {
            b"fmt " if len >= 16 => fmt = Some((u16le(i + 8), u16le(i + 10) as usize, u32le(i + 12) as f64, u16le(i + 22) as usize)),
            b"data" => data = Some(body.clone()),
            _ => {}
        }
        i = body.end + (len & 1);
    }
    let (Some((tag, ch, sr, bits)), Some(d)) = (fmt, data) else { return Err("a WAV file needs a fmt and a data chunk".into()) };
    let float = tag == 3;
    let w = bits / 8;
    if ch == 0 || !(matches!((float, bits), (true, 32) | (false, 16 | 24 | 32))) {
        return Err(format!("WAV of {bits}-bit {} is not read here: 16/24/32-bit PCM or 32-bit float", if float { "float" } else { "PCM" }));
    }
    let frame = w * ch;
    let d = &b[d];
    let mut out = Vec::with_capacity(d.len() / frame);
    for f in d.chunks_exact(frame) {
        let mut sum = 0.0f32;
        for c in f.chunks_exact(w) {
            sum += match (float, bits) {
                (true, _) => f32::from_le_bytes([c[0], c[1], c[2], c[3]]),
                (false, 16) => i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0,
                (false, 24) => (i32::from_le_bytes([0, c[0], c[1], c[2]]) >> 8) as f32 / 8_388_608.0,
                _ => i32::from_le_bytes([c[0], c[1], c[2], c[3]]) as f32 / 2_147_483_648.0,
            };
        }
        out.push(sum / ch as f32);
    }
    Ok((out, sr))
}

/// A steady grid at `bpm` whose bar 1 is at `downbeat` seconds, over `seconds` of audio.
pub fn known_grid(bpm: f64, downbeat: f64, seconds: f64) -> BeatGrid {
    let period = 60.0 / bpm;
    let before = (downbeat / period).floor() as usize;
    let origin = downbeat - before as f64 * period;
    let n = ((seconds - origin) / period).max(0.0) as usize + 1;
    BeatGrid { source: GridSource::Known, period, beats_per_bar: 4, steady: true, confidence: 1.0, residual_ms: 0.0, beats: (0..n).map(|k| origin + k as f64 * period).collect(), first_downbeat: before }
}

pub fn run(args: &[String]) -> Result<String, String> {
    let (mut file, mut name, mut bpm, mut downbeat, mut opts) = (None, "audio".to_string(), None, None, PhraseOpts::default());
    let mut i = 0;
    let num = |i: usize, flag: &str| -> Result<f64, String> { args.get(i + 1).and_then(|v| v.parse().ok()).ok_or(format!("{flag} takes a number")) };
    while i < args.len() {
        match args[i].as_str() {
            "--name" => {
                name = args.get(i + 1).cloned().ok_or("--name takes the audio value's name")?;
                i += 1;
            }
            "--bpm" => {
                bpm = Some(num(i, "--bpm")?);
                i += 1;
            }
            "--downbeat" => {
                downbeat = Some(num(i, "--downbeat")?);
                i += 1;
            }
            "--phrase" => {
                opts.phrase_bars = num(i, "--phrase")? as u32;
                i += 1;
            }
            a if a.starts_with("--") => return Err(format!("unknown option {a}")),
            a => file = Some(a.to_string()),
        }
        i += 1;
    }
    let file = file.ok_or("usage: beatscript phrases FILE.wav [--name NAME] [--bpm N --downbeat SECONDS] [--phrase BARS]")?;
    if !name.chars().next().is_some_and(|c| c.is_ascii_lowercase()) || !name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') {
        return Err(format!("--name `{name}`: a name is lower-case letters, digits and _"));
    }
    let bytes = std::fs::read(&file).map_err(|e| format!("{file}: {e}"))?;
    let (samples, sr) = read_wav(&bytes).map_err(|e| format!("{file}: {e}"))?;
    let seconds = samples.len() as f64 / sr;
    let grid = match bpm {
        Some(b) => known_grid(b, downbeat.unwrap_or(0.0), seconds),
        None => dsp_analyze(&samples, sr, DspOpts::default()).ok_or(format!("{file}: no beat found in it; give --bpm and --downbeat"))?,
    };
    let phrases = segment(&bar_energies(&samples, sr, &grid), &opts);
    Ok(cue_lines(&name, &grid, &phrases))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav16(samples: &[i16], sr: u32) -> Vec<u8> {
        let mut b = Vec::new();
        let data = samples.len() as u32 * 2;
        b.extend(b"RIFF");
        b.extend((36 + data).to_le_bytes());
        b.extend(b"WAVEfmt ");
        b.extend(16u32.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(sr.to_le_bytes());
        b.extend((sr * 2).to_le_bytes());
        b.extend(2u16.to_le_bytes());
        b.extend(16u16.to_le_bytes());
        b.extend(b"data");
        b.extend(data.to_le_bytes());
        for s in samples {
            b.extend(s.to_le_bytes());
        }
        b
    }

    #[test]
    fn a_wav_reads_and_a_known_grid_puts_bar_one_at_the_downbeat() {
        let (s, sr) = read_wav(&wav16(&[0, 16384, -16384, 32767], 8000)).unwrap();
        assert_eq!(sr, 8000.0);
        assert_eq!(s, vec![0.0, 0.5, -0.5, 32767.0 / 32768.0]);
        let g = known_grid(140.0, 14.95, 120.0);
        assert!((g.first_downbeat_time() - 14.95).abs() < 1e-9);
        assert!((g.time(4) - (14.95 + 4.0 * 60.0 / 140.0)).abs() < 1e-9);
        assert!(read_wav(b"not a wav").is_err());
    }

    #[test]
    fn phrases_of_a_file_are_cue_lines() {
        // 2 silent bars then 8 loud ones at 120 BPM, 8 kHz (a bar is 2 s): CC0, it is arithmetic
        let sr = 8000u32;
        let s: Vec<i16> = (0..(sr * 20)).map(|i| if i < sr * 4 { 0 } else if i % 16 < 8 { 12000 } else { -12000 }).collect();
        let dir = std::env::temp_dir().join(format!("bs-phrases-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("v.wav");
        std::fs::write(&p, wav16(&s, sr)).unwrap();
        let out = run(&[p.to_string_lossy().to_string(), "--name".into(), "crank".into(), "--bpm".into(), "120".into(), "--downbeat".into(), "0".into()]).unwrap();
        assert!(out.contains("cue crank.intro at bar 0"), "{out}");
        assert!(out.contains("cue crank.verse at bar 2"), "{out}");
        assert!(run(&[p.to_string_lossy().to_string(), "--name".into(), "Crank".into()]).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
