//! `beatscript flip`: a vocal and a style in, a program out (beatscript_api::flip, docs/beatscript/flip.md).
//!
//! ```text
//! beatscript phrases vocals.wav --name crank > crank.cues        # the phrases, as cue lines
//! beatscript flip --phrases crank.cues --key am --style trap      # the program, on stdout
//! beatscript flip --wav vocals.wav --name crank --style trap     # or straight from the file: its CID, key and phrases
//! beatscript flip --lyrics words.txt --style house --voice choir-aah   # the CC0 route: the formant voice sings each line
//! ```

use beatscript_api::flip::{flip, parse_phrases, AudioVocal, FlipRequest, LyricVocal, Vocal};

pub const USAGE: &str = "beatscript flip --style STYLE (--wav FILE | --phrases FILE | --cid sha256:… --bpm B [--seconds S] | --lyrics FILE)
    [--key K] [--beat-key K] [--speed natural|keylock|varispeed|RATIO] [--seed S] [--name N]
    [--offset S] [--audio] [--license TAG] [--voice PRESET] [--bpm B] [--json]
  --wav FILE       the vocal itself (a WAV you have, never fetched): its CID (sha256 of the file), key and phrases are
                   measured here (`beatscript phrases` on it); --bpm and --offset give the grid when the beat finder misses
  --phrases FILE   what `beatscript phrases` printed for the vocal (its `# let` line names the CID, tempo and offset)
  --key K          the vocal's key as measured (am, f#m, 8A): the beat follows it
  --beat-key K     write the beat in this key instead (a clash with the vocal is warned)
  --lyrics FILE    one phrase a line, sung by BeatScript's formant voice (CC0)
  --audio          the CID is one file, not a stems set
  --license TAG    the vocal's reuse licence (cc0, cc-by); none: the program is private and says `use restricted`
  styles: trap, screwed, house, jersey, drill, phonk, footwork, dubstep";

pub fn run(args: &[String]) -> Result<String, String> {
    let mut style = String::new();
    let mut seed = String::new();
    let mut speed = String::new();
    let mut beat_key = String::new();
    let mut name = String::new();
    let mut key = String::new();
    let mut cid = String::new();
    let mut license = String::new();
    let mut voice = String::new();
    let mut phrases: Option<String> = None;
    let mut wav: Option<String> = None;
    let mut lyrics: Option<String> = None;
    let mut bpm: Option<f64> = None;
    let mut offset: Option<f64> = None;
    let mut seconds = 0.0;
    let mut audio = false;
    let mut json = false;
    let mut i = 0;
    let num = |v: &str, what: &str| v.trim_end_matches('s').parse::<f64>().map_err(|_| format!("{what} takes a number"));
    while i < args.len() {
        let a = args[i].as_str();
        let mut val = || -> Result<String, String> {
            i += 1;
            args.get(i).cloned().ok_or_else(|| format!("{a} needs a value"))
        };
        match a {
            "--style" | "-s" => style = val()?,
            "--seed" => seed = val()?,
            "--speed" => speed = val()?,
            "--beat-key" => beat_key = val()?,
            "--name" => name = val()?,
            "--key" => key = val()?,
            "--cid" => cid = val()?,
            "--license" => license = val()?,
            "--voice" => voice = val()?,
            "--phrases" => phrases = Some(val()?),
            "--wav" => wav = Some(val()?),
            "--lyrics" => lyrics = Some(val()?),
            "--bpm" => bpm = Some(num(&val()?, "--bpm")?),
            "--offset" => offset = Some(num(&val()?, "--offset")?),
            "--seconds" => seconds = num(&val()?, "--seconds")?,
            "--audio" => audio = true,
            "--json" => json = true,
            "-h" | "--help" => return Ok(USAGE.to_string()),
            other => return Err(format!("unknown option {other}\n{USAGE}")),
        }
        i += 1;
    }
    let read = |f: &str| -> Result<String, String> {
        if f == "-" {
            let mut s = String::new();
            std::io::Read::read_to_string(&mut std::io::stdin(), &mut s).map_err(|e| format!("stdin: {e}"))?;
            Ok(s)
        } else {
            std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))
        }
    };
    let vocal = if let Some(f) = lyrics {
        Vocal::Lyrics(LyricVocal { lines: read(&f)?.lines().map(str::to_string).filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#')).collect(), voice })
    } else {
        let mut v = match (&wav, &phrases) {
            (Some(_), Some(_)) => return Err("give --wav or --phrases, not both".to_string()),
            (Some(f), None) => {
                let m = measure(f, if name.is_empty() { "vox" } else { name.as_str() }, bpm, offset)?;
                if key.is_empty() {
                    key = m.1;
                }
                m.0
            }
            (None, Some(f)) => parse_phrases(&read(f)?)?,
            (None, None) => AudioVocal { stems: true, ..AudioVocal::default() },
        };
        if !cid.is_empty() {
            v.cid = cid;
        }
        if let Some(b) = bpm {
            v.bpm = b;
        }
        if let Some(o) = offset {
            v.offset = o;
        }
        if !key.is_empty() {
            v.key = key;
        }
        if !license.is_empty() {
            v.license = license;
        }
        if audio {
            v.stems = false;
        }
        if seconds > 0.0 {
            v.seconds = seconds;
        }
        if v.cid.is_empty() {
            return Err(format!("the vocal needs its content address: --phrases (its `# let` line) or --cid sha256:…\n{USAGE}"));
        }
        if phrases.is_none() && wav.is_none() && seconds <= 0.0 {
            return Err("with no --phrases, say how long the vocal is (--seconds) so it can be cut into 8-bar runs".to_string());
        }
        Vocal::Audio(v)
    };
    let req = FlipRequest { vocal, style, seed, speed, key: beat_key, name, bpm: if matches!(bpm, Some(_)) { bpm } else { None } };
    let f = flip(&req)?;
    if json {
        return Ok(f.json().js_stringified());
    }
    for w in &f.warnings {
        eprintln!("warning: {w}");
    }
    Ok(f.text)
}

/// A vocal WAV measured here: the audio value (one file: its CID is the sha256 of its bytes, as the booth names a file) with
/// its phrases (crate::phrases, the same as `beatscript phrases`), and its key (djengine::key::detect; empty when the signal is
/// not tonal enough to trust, and a note says so).
fn measure(file: &str, name: &str, bpm: Option<f64>, offset: Option<f64>) -> Result<(AudioVocal, String), String> {
    use djengine::beatgrid::{dsp_analyze, DspOpts};
    use djengine::phrases::{bar_energies, cue_lines, segment, PhraseOpts};
    let bytes = std::fs::read(file).map_err(|e| format!("{file}: {e}"))?;
    let (samples, sr) = crate::phrases::read_wav(&bytes).map_err(|e| format!("{file}: {e}"))?;
    let seconds = samples.len() as f64 / sr;
    let grid = match bpm {
        Some(b) => crate::phrases::known_grid(b, offset.unwrap_or(0.0), seconds),
        None => dsp_analyze(&samples, sr, DspOpts::default()).ok_or(format!("{file}: no beat found in it; give --bpm and --offset"))?,
    };
    let cues = cue_lines(name, &grid, &segment(&bar_energies(&samples, sr, &grid), &PhraseOpts::default()));
    let mut v = parse_phrases(&cues)?;
    v.name = name.to_string();
    v.stems = false;
    v.cid = format!("sha256:{}", djengine::cid::hex(&djengine::cid::sha256(&bytes)));
    v.seconds = seconds;
    let key = match djengine::key::detect(&samples, sr, djengine::key::Profile::Ensemble) {
        Some(d) if d.tonal => d.key.short(),
        _ => {
            eprintln!("note: {file}: too little pitch to trust a key; give --key");
            String::new()
        }
    };
    eprintln!("measured {file}: {} BPM, offset {:.3}s, key {}, {} phrases, {}", v.bpm, v.offset, if key.is_empty() { "?" } else { &key }, v.phrases.len(), v.cid);
    Ok((v, key))
}

#[cfg(test)]
mod tests {
    /// A WAV made here (CC0: arithmetic): two silent bars, then a loud A minor triad pulsing on the beat at 120 BPM.
    fn wav() -> Vec<u8> {
        let sr = 8000u32;
        let n = sr * 24;
        let s: Vec<i16> = (0..n)
            .map(|i| {
                let t = i as f64 / sr as f64;
                if t < 4.0 {
                    return 0;
                }
                let env = if (t * 2.0).fract() < 0.6 { 1.0 } else { 0.2 };
                let x: f64 = [220.0, 261.63, 329.63].iter().map(|f| (2.0 * std::f64::consts::PI * f * t).sin()).sum();
                (x / 3.0 * env * 12000.0) as i16
            })
            .collect();
        let mut b = Vec::new();
        let data = s.len() as u32 * 2;
        b.extend(b"RIFF");
        b.extend((36 + data).to_le_bytes());
        b.extend(b"WAVEfmt ");
        for v in [16u32] {
            b.extend(v.to_le_bytes());
        }
        b.extend(1u16.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(sr.to_le_bytes());
        b.extend((sr * 2).to_le_bytes());
        b.extend(2u16.to_le_bytes());
        b.extend(16u16.to_le_bytes());
        b.extend(b"data");
        b.extend(data.to_le_bytes());
        for v in s {
            b.extend(v.to_le_bytes());
        }
        b
    }

    #[test]
    fn a_wav_flips_with_its_own_cid_key_and_phrases() {
        let dir = std::env::temp_dir().join(format!("bs-flip-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("v.wav");
        let bytes = wav();
        std::fs::write(&p, &bytes).unwrap();
        let args = |more: &[&str]| -> Vec<String> { [&["--wav", p.to_str().unwrap(), "--name", "line", "--bpm", "120", "--offset", "0"][..], more].concat().iter().map(|s| s.to_string()).collect() };
        let out = super::run(&args(&["--style", "trap"])).unwrap();
        let cid = format!("sha256:{}", djengine::cid::hex(&djengine::cid::sha256(&bytes)));
        assert!(out.contains(&format!("let line = audio \"{cid}\"")), "{out}");
        assert!(out.contains("key am"), "the triad is A minor: {out}");
        assert!(out.contains("use restricted"), "no licence: private");
        assert!(out.contains("deck A: line @"), "{out}");
        let errs: Vec<String> = djlive::compile::check(&out).diagnostics.iter().filter(|d| d.is_error()).map(|d| d.message.clone()).collect();
        assert!(errs.is_empty(), "{errs:?}\n{out}");
        assert!(super::run(&args(&["--phrases", "x"])).is_err(), "--wav and --phrases together");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
