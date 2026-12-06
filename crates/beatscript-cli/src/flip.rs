//! `beatscript flip`: a vocal and a style in, a program out (beatscript_api::flip, docs/beatscript/flip.md).
//!
//! ```text
//! beatscript phrases vocals.wav --name crank > crank.cues        # the phrases, as cue lines
//! beatscript flip --phrases crank.cues --key am --style trap      # the program, on stdout
//! beatscript flip --lyrics words.txt --style house --voice choir-aah   # the CC0 route: the formant voice sings each line
//! ```

use beatscript_api::flip::{flip, parse_phrases, AudioVocal, FlipRequest, LyricVocal, Vocal};

pub const USAGE: &str = "beatscript flip --style STYLE (--phrases FILE | --cid sha256:… --bpm B [--seconds S] | --lyrics FILE)
    [--key K] [--beat-key K] [--speed natural|keylock|varispeed|RATIO] [--seed S] [--name N]
    [--offset S] [--audio] [--license TAG] [--voice PRESET] [--bpm B] [--json]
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
        let mut v = match &phrases {
            Some(f) => parse_phrases(&read(f)?)?,
            None => AudioVocal { stems: true, ..AudioVocal::default() },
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
        v.seconds = seconds;
        if v.cid.is_empty() {
            return Err(format!("the vocal needs its content address: --phrases (its `# let` line) or --cid sha256:…\n{USAGE}"));
        }
        if phrases.is_none() && seconds <= 0.0 {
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
