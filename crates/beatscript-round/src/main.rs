//! beatscript-round recover <audio.wav> [--stems DIR] [--ref program.beatscript] [--out recovered.beatscript] ...

use std::path::{Path, PathBuf};

use beatscript_round::beatscript::BeatscriptCli;
use beatscript_round::recover::{analyze, recover_song, Channel, Options, Report};
use beatscript_round::wav::{self, Pcm};

const USAGE: &str = "beatscript-round: audio -> BeatScript program (docs/ROUNDTRIP.md)

usage:
  beatscript-round recover [<audio.wav>] [--stems DIR] [--beats FILE] [--ref program.beatscript] [--out recovered.beatscript]
                           [--beatscript PATH] [--jobs N] [--perceptual] [--no-sound] [--no-dynamics] [--no-activity] [--no-rhythm]
                           [--no-joint]
                           [--max-types N] [--render OUT.wav]
                           [--ab OUT.wav] [--report OUT.json] [-v]
      recover a program: tempo and downbeat, bar types, sections, BeatScript 2 out.
      --stems DIR  stems of the audio (drums.wav, bass.wav, other.wav, vocals.wav, as demucs-rs writes them):
                   each is recovered with its own roles (drums -> deck A drums; bass -> deck B bass; other -> deck B
                   harmony and melody; vocals -> deck A melody). Without <audio.wav> the mix is their sum.
      --beats FILE per-beat times of the audio (seconds, one a line; a second column 1 on a downbeat, or a sibling
                   X.downbeats.txt / FILE.downbeats of downbeat times), as Beat This! writes them: the tempo map is
                   fitted to them (section 15). Without it the crate's own tracker gives the beats.
      --ref        the original program, used only to score (same_as).
      --perceptual treat the audio as not a beatscript render even if its length fits one.
      --no-sound   for audio that is not a render, skip the sound fit (voices and kits from the whole list,
                   velocities, deck level, EQ and filter, section levels: docs/ROUNDTRIP.md section 11).
      --no-dynamics  skip the section levels that keep loud and quiet sections apart (section 12).
      --no-activity  type sections by the mix's bar types alone, not also by which stems play (section 12).
      --no-rhythm  keep the tonal parts' steps as read by pitch: no onsets, rests and holds from the stems (section 14).
      --no-joint   keep the rhythm stage's choice as it is: no refit of a part's voice, length and velocity with
                   its rhythm candidates, and no mix judge on the result (section 16).
      --render     write the recovered program's render (aligned to the first downbeat).
      --ab         write an A/B: a few bars of the input, half a second of silence, the same bars of the recovery
                   (level-matched).
      --report     write the scores as JSON.
  beatscript-round grid [<audio.wav>] [--stems DIR] [--beats FILE] [--perceptual] [--max-types N] [-v]
      no recovery, no renders: the tempo map, the grid, each channel's bar types, and the sections the types make.
  beatscript-round tempomap --beats FILE [--out TABLE]
      no audio: the tempo map of a beats file alone (its downbeats vote the bar phase), its F3 lines, and with --out
      a table of each beat's residuals about the map and about one tempo.
  beatscript-round score <original.wav> <recovered.wav> [--secs N]
      the captain's scorer's four terms (spec, tim, rhy, harm and their mean S; perceptual::judge), the two
      files aligned by their best lag (at most 0.5 s), in sections of N seconds (default 20).
  beatscript-round render <program.beatscript> <out.wav> [--beatscript PATH]
      render with beatscript, as a WAV (the forward model, for making fixtures)

Input WAVs at any rate are resampled to 44.1 kHz. Exit 0 when the recovery is sample identical to the input, or
`same_as` the reference; 1 otherwise (always 1 for audio that is not a render).";

fn main() {
    std::process::exit(match run() {
        Ok(code) => code,
        Err(e) => {
            eprintln!("beatscript-round: {e}");
            2
        }
    });
}

fn json_str(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o += "\\\"",
            '\\' => o += "\\\\",
            '\n' => o += "\\n",
            c if (c as u32) < 0x20 => o += &format!("\\u{:04x}", c as u32),
            c => o.push(c),
        }
    }
    o + "\""
}

fn report_json(rep: &Report) -> String {
    let sc = |s: &beatscript_round::perceptual::Scores| format!("{{\"match\":{:.4},\"spectral\":{:.4},\"onset_f\":{:.4},\"chroma\":{:.4}}}", s.mean(), s.spec, s.onset, s.chroma);
    let secs: Vec<String> = rep
        .sections
        .iter()
        .map(|s| format!("{{\"name\":{},\"first_bar\":{},\"end_bar\":{},\"scores\":{}}}", json_str(&s.name), s.start + 1, s.end, sc(&s.scores)))
        .collect();
    let stems: Vec<String> = rep.channel_scores.iter().map(|(n, s)| format!("{}:{}", json_str(n), sc(s))).collect();
    let judged: Vec<String> = rep.judged.iter().map(|(n, j)| format!("{}:{{\"S\":{:.4},\"spec\":{:.4},\"tim\":{:.4},\"rhy\":{:.4},\"harm\":{:.4}}}", json_str(n), j.s(), j.spec, j.tim, j.rhy, j.harm)).collect();
    let l0 = match &rep.l0 {
        Some(l) => format!("{{\"identical\":{},\"max_diff\":{},\"differing\":{}}}", l.identical(), l.max_diff, l.differing),
        None => "null".into(),
    };
    let same = match &rep.same_as {
        Some((s, d)) => format!("{{\"same\":{s},\"diff\":[{}]}}", d.iter().map(|x| json_str(x)).collect::<Vec<_>>().join(",")),
        None => "null".into(),
    };
    format!(
        "{{\"exact_render\":{},\"bpm\":{},\"tracked_bpm\":{},\"first_downbeat_s\":{:.4},\"bars\":{},\"tempo_map\":{},\"overall\":{},\"sections\":[{}],\"stems\":{{{}}},\"judge\":{{{}}},\"l0\":{},\"same_as\":{}}}\n",
        rep.exact,
        rep.bpm,
        rep.tracked_bpm.map_or("null".into(), |b| b.to_string()),
        rep.origin,
        rep.bars,
        rep.map.json(),
        sc(&rep.overall),
        secs.join(","),
        stems.join(","),
        judged.join(","),
        l0,
        same
    )
}

/// A few bars of the input, half a second of silence, the same bars of the recovery, level-matched.
fn write_ab(path: &str, audio: &Pcm, rep: &Report) -> Result<(), String> {
    let bf = 240.0 / rep.bpm * 44100.0;
    // 8 bars from the first occurrence of the section that covers the most of the track (into the next section if
    // it is shorter), so the comparison is of what the track mostly is
    let mut best: Option<(usize, usize)> = None; // (bars covered, start)
    for s in &rep.sections {
        let covered: usize = rep.sections.iter().filter(|x| x.name == s.name).map(|x| x.end - x.start).sum();
        if best.map_or(true, |b| covered > b.0) {
            best = Some((covered, s.start));
        }
    }
    let (_, start) = best.ok_or("no sections")?;
    let bars = 8.min(rep.bars.saturating_sub(start)).max(1);
    // on the tempo map where it moves (the render follows it from bar 0), else on the one tempo
    let moving = !rep.map.is_constant();
    let at = |x: usize| -> f64 { if moving { rep.map.at(x as f64) * 44100.0 } else { rep.origin * 44100.0 + x as f64 * bf } };
    let a0 = at(start).round() as usize;
    let b0 = (at(start) - if moving { rep.map.origin * 44100.0 } else { rep.origin * 44100.0 }).round() as usize;
    let n = (at(start + bars) - at(start)).round() as usize;
    let slice = |p: &Pcm, s: usize| -> Vec<i16> { (s * 2..((s + n) * 2).min(p.samples.len())).map(|i| p.samples[i]).collect() };
    let a = slice(audio, a0);
    let b = slice(&rep.render, b0);
    let rms = |v: &[i16]| (v.iter().map(|x| (*x as f64).powi(2)).sum::<f64>() / v.len().max(1) as f64).sqrt();
    let g = if rms(&b) > 0.0 { rms(&a) / rms(&b) } else { 1.0 };
    let mut out = a.clone();
    out.extend(std::iter::repeat(0).take(44100));
    out.extend(b.iter().map(|x| (*x as f64 * g).round().clamp(-32768.0, 32767.0) as i16));
    std::fs::write(path, wav::encode(&Pcm { sr: 44100, samples: out })).map_err(|e| format!("{path}: {e}"))?;
    eprintln!("A/B: bars {}-{} (input from {:.2} s), then the recovery (gain {:.2})", start + 1, start + bars, a0 as f64 / 44100.0, g);
    Ok(())
}

fn read_stems(dir: &Path) -> Result<Vec<Channel>, String> {
    let mut out = Vec::new();
    for name in ["drums", "bass", "other", "vocals"] {
        let p = dir.join(format!("{name}.wav"));
        if p.exists() {
            out.push(Channel { name: name.into(), pcm: wav::read_44k(&p)?, roles: Channel::roles_for(name) });
        }
    }
    if out.is_empty() {
        return Err(format!("{}: no drums.wav, bass.wav, other.wav or vocals.wav", dir.display()));
    }
    Ok(out)
}

fn run() -> Result<i32, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).ok_or(USAGE)?;
    let mut positional = Vec::new();
    let (mut reference, mut out, mut bin, mut jobs, mut verbose) = (None, None, None, None, false);
    let (mut stems, mut render_out, mut ab_out, mut report_out, mut perceptual, mut max_types) = (None, None, None, None, false, None);
    let (mut no_sound, mut no_dynamics, mut no_activity, mut no_rhythm, mut no_joint) = (false, false, false, false, false);
    let mut secs: Option<f64> = None;
    let mut beats_file: Option<String> = None;
    let mut i = 1;
    fn value(args: &[String], i: &mut usize) -> Result<String, String> {
        let flag = args[*i].clone();
        *i += 1;
        args.get(*i).cloned().ok_or(format!("{flag} needs a value"))
    }
    while i < args.len() {
        match args[i].clone().as_str() {
            "--ref" => reference = Some(value(&args, &mut i)?),
            "--out" => out = Some(value(&args, &mut i)?),
            "--beatscript" => bin = Some(value(&args, &mut i)?),
            "--jobs" => jobs = Some(value(&args, &mut i)?.parse::<usize>().map_err(|e| e.to_string())?),
            "--stems" => stems = Some(value(&args, &mut i)?),
            "--beats" => beats_file = Some(value(&args, &mut i)?),
            "--render" => render_out = Some(value(&args, &mut i)?),
            "--ab" => ab_out = Some(value(&args, &mut i)?),
            "--report" => report_out = Some(value(&args, &mut i)?),
            "--max-types" => max_types = Some(value(&args, &mut i)?.parse::<usize>().map_err(|e| e.to_string())?),
            "--secs" => secs = Some(value(&args, &mut i)?.parse::<f64>().map_err(|e| e.to_string())?),
            "--perceptual" => perceptual = true,
            "--no-sound" => no_sound = true,
            "--no-dynamics" => no_dynamics = true,
            "--no-activity" => no_activity = true,
            "--no-rhythm" => no_rhythm = true,
            "--no-joint" => no_joint = true,
            "-v" => verbose = true,
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(0);
            }
            a => positional.push(a.to_string()),
        }
        i += 1;
    }
    let beats = match &beats_file {
        Some(p) => Some(beatscript_round::tempomap::read_beats(Path::new(p))?),
        None => None,
    };
    let bin: PathBuf = bin.map(PathBuf::from).unwrap_or_else(BeatscriptCli::find_bin);
    let scratch = std::env::temp_dir().join(format!("beatscript-round-{}", std::process::id()));
    let beatscript = BeatscriptCli::new(bin, &scratch)?;
    let result = match cmd {
        "recover" => (|| {
            let channels = match &stems {
                Some(d) => Some(read_stems(Path::new(d))?),
                None => None,
            };
            let audio = match (positional.first(), &channels) {
                (Some(p), _) => wav::read_44k(p.as_ref())?,
                (None, Some(ch)) => wav::mix(&ch.iter().map(|c| &c.pcm).collect::<Vec<_>>()),
                (None, None) => return Err("recover needs an audio file or --stems".to_string()),
            };
            let channels = channels.unwrap_or_else(|| vec![Channel { name: "mix".into(), pcm: audio.clone(), roles: Channel::roles_for("mix") }]);
            let reference = match &reference {
                Some(p) => Some(std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}"))?),
                None => None,
            };
            let mut opts = Options { verbose, perceptual, sound: !no_sound, dynamics: !no_dynamics, activity: !no_activity, rhythm: !no_rhythm, joint: !no_joint, beats: beats.clone(), ..Options::default() };
            if let Some(j) = jobs {
                opts.jobs = j;
            }
            if let Some(m) = max_types {
                opts.max_types = m;
            }
            let rep = recover_song(channels, &audio, &beatscript, &opts, reference.as_deref())?;
            match &out {
                Some(p) => std::fs::write(p, &rep.text).map_err(|e| format!("{p}: {e}"))?,
                None => print!("{}", rep.text),
            }
            if let Some(p) = &render_out {
                std::fs::write(p, wav::encode(&rep.render)).map_err(|e| format!("{p}: {e}"))?;
            }
            if let Some(p) = &ab_out {
                write_ab(p, &audio, &rep)?;
            }
            if let Some(p) = &report_out {
                std::fs::write(p, report_json(&rep)).map_err(|e| format!("{p}: {e}"))?;
            }
            eprintln!("tempo map: {}", rep.map.text());
            eprintln!(
                "grid: {} bpm{}, first downbeat {:.3} s, {} bars; {}",
                rep.bpm,
                if rep.exact { " (a beatscript render)" } else { " (tracked)" },
                rep.origin,
                rep.bars,
                if rep.exact { "exact judge".to_string() } else { "perceptual judge".to_string() }
            );
            for s in &rep.sections {
                eprintln!("  {} bars {}-{}: {}", s.name, s.start + 1, s.end, s.scores.text());
            }
            eprintln!("overall: {}", rep.overall.text());
            for (n, s) in &rep.channel_scores {
                eprintln!("stem {n} alone: {}", s.text());
            }
            for (n, j) in &rep.judged {
                eprintln!("judge {n}: {}", j.text());
            }
            let mut ok = false;
            if let Some(l) = &rep.l0 {
                eprintln!(
                    "L0: {} ({} frames vs {}, max diff {}, {} samples differ, rms diff {:.3} of rms {:.1})",
                    if l.identical() { "SAMPLE IDENTICAL" } else if l.within_one_lsb() { "within 1 LSB" } else { "different" },
                    l.frames_a, l.frames_b, l.max_diff, l.differing, l.rms_diff, l.rms_ref
                );
                ok = l.identical();
            }
            if let Some((same, diff)) = &rep.same_as {
                eprintln!("L1 same_as: {same}");
                for d in diff {
                    eprintln!("  L2 {d}");
                }
                ok = ok || *same;
            }
            Ok(if ok { 0 } else { 1 })
        })(),
        "grid" => (|| {
            let channels = match &stems {
                Some(d) => Some(read_stems(Path::new(d))?),
                None => None,
            };
            let audio = match (positional.first(), &channels) {
                (Some(p), _) => wav::read_44k(p.as_ref())?,
                (None, Some(ch)) => wav::mix(&ch.iter().map(|c| &c.pcm).collect::<Vec<_>>()),
                (None, None) => return Err("grid needs an audio file or --stems".to_string()),
            };
            let channels = channels.unwrap_or_else(|| vec![Channel { name: "mix".into(), pcm: audio.clone(), roles: Channel::roles_for("mix") }]);
            let mut opts = Options { verbose, perceptual, activity: !no_activity, beats: beats.clone(), ..Options::default() };
            if let Some(m) = max_types {
                opts.max_types = m;
            }
            let an = analyze(&channels, &audio, &opts)?;
            if !verbose {
                for l in &an.log {
                    eprintln!("{l}");
                }
            }
            let seg = an.label_sections();
            let secs = an.bf / 44100.0;
            // seconds of the input: on the map where it moves (the bars were read off the warped audio)
            let at = |b: usize| -> f64 { if an.warped.is_some() { an.map.at(b as f64) } else { an.origin / 44100.0 + b as f64 * secs } };
            println!("tempo map: {}", an.map.text());
            if !an.map.is_constant() {
                println!("tempo lines: {}", an.map.lines().join(" / "));
            }
            for (i, j, d) in &seg.sections {
                println!(
                    "{} bars {}-{} ({:.2}-{:.2} s){}",
                    beatscript_round::song::section_name(*d),
                    i + 1,
                    j,
                    at(*i),
                    at(*j),
                    if an.nov.get(*i).copied().unwrap_or(0.0) > 0.0 { format!(", novelty {:.2}", an.nov[*i]) } else { String::new() }
                );
            }
            Ok(0)
        })(),
        "tempomap" => (|| {
            let b = beats.as_ref().ok_or("tempomap needs --beats FILE")?;
            let (ix, k0, m) = beatscript_round::tempomap::map_of_beats(b).ok_or("too few beats for a map")?;
            println!("tempo map: {}", m.text());
            println!("tempo lines: {}", m.lines().join(" / "));
            if let Some(o) = &out {
                std::fs::write(o, beatscript_round::tempomap::residual_table(&ix, k0, &m)).map_err(|e| format!("{o}: {e}"))?;
            }
            Ok(0)
        })(),
        "score" => (|| {
            use beatscript_round::perceptual::judge;
            let (a, b) = (positional.first().ok_or("score needs two files")?, positional.get(1).ok_or("score needs two files")?);
            let fa = judge::JFeat::of(&beatscript_round::onset::mono(&wav::read_44k(a.as_ref())?.samples));
            let fb = judge::JFeat::of(&beatscript_round::onset::mono(&wav::read_44k(b.as_ref())?.samples));
            let j = judge::judge_whole(&fa, &fb, secs.unwrap_or(20.0));
            println!("{} lag {:+.3} s", j.text(), j.lag);
            Ok(0)
        })(),
        "render" => (|| {
            let (p, o) = (positional.first().ok_or("render needs a program")?, positional.get(1).ok_or("render needs an output")?);
            let text = std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}"))?;
            let pcm = beatscript.render(&text)?;
            std::fs::write(o, wav::encode(&pcm)).map_err(|e| format!("{o}: {e}"))?;
            Ok(0)
        })(),
        _ => Err(USAGE.to_string()),
    };
    let _ = std::fs::remove_dir_all(&scratch);
    result
}
