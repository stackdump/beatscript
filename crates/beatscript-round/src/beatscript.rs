//! The forward model: `beatscript render` as a subprocess (it is a bin crate, and this crate must not
//! change existing crates), or, for a program whose tempo moves (F3), the desktop's offline render in process (it
//! follows the curve; `beatscript render` does not); and `beatscript-api` in process for check / nets / same_as.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use djengine::json::JsonValue;

use crate::wav::{Pcm, SAMPLE_RATE};

static COUNTER: AtomicU64 = AtomicU64::new(0);

pub struct BeatscriptCli {
    bin: PathBuf,
    dir: PathBuf,
}

impl BeatscriptCli {
    /// `bin`: the beatscript binary. `dir`: scratch for program files (created if missing).
    pub fn new(bin: impl Into<PathBuf>, dir: impl Into<PathBuf>) -> Result<BeatscriptCli, String> {
        let (bin, dir) = (bin.into(), dir.into());
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        Ok(BeatscriptCli { bin, dir })
    }

    /// Where a `beatscript` is usually found: `$BEATSCRIPT_CLI`, else `target/release/beatscript` up from here, else PATH.
    pub fn find_bin() -> PathBuf {
        if let Ok(p) = std::env::var("BEATSCRIPT_CLI") {
            return p.into();
        }
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        for profile in ["release", "debug"] {
            let p = here.join("../../target").join(profile).join("beatscript");
            if p.exists() {
                return p;
            }
        }
        "beatscript".into()
    }

    /// Render a program to s16 stereo: what `beatscript render` streams, or, for a program whose tempo moves (F3), what
    /// the desktop's offline render writes (`beatscript render` runs at the program's first tempo; `djhost`'s render
    /// follows the curve, docs/beatscript/ext-tempo.md). The two are the same stream for a program whose tempo is one
    /// number (`beatscript-cli`'s test `the_stream_equals_what_djctl_btw_render_writes`).
    pub fn render(&self, text: &str) -> Result<Pcm, String> {
        if tempo_curve(text).is_some() {
            return render_curve(text);
        }
        self.render_cli(text)
    }

    /// `beatscript render`, always (a program's first tempo throughout).
    pub fn render_cli(&self, text: &str) -> Result<Pcm, String> {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let file = self.dir.join(format!("p{}-{id}.beatscript", std::process::id()));
        std::fs::write(&file, text).map_err(|e| e.to_string())?;
        let out = Command::new("nice")
            .args(["-n", "10"])
            .arg(&self.bin)
            .args(["render", "--format", "s16le", "--file"])
            .arg(&file)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("{}: {e}", self.bin.display()));
        let _ = std::fs::remove_file(&file);
        let out = out?;
        if !out.status.success() {
            return Err(format!("beatscript render failed: {}", String::from_utf8_lossy(&out.stderr).lines().last().unwrap_or("")));
        }
        let samples = out.stdout.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect();
        Ok(Pcm { sr: SAMPLE_RATE, samples })
    }
}

impl BeatscriptCli {
    /// `beatscript instruments`: (voices, kits), the names a part's `inst=` takes (a drum part's: a kit).
    pub fn instruments(&self) -> Result<(Vec<String>, Vec<String>), String> {
        let out = Command::new(&self.bin).arg("instruments").stdin(Stdio::null()).output().map_err(|e| format!("{}: {e}", self.bin.display()))?;
        if !out.status.success() {
            return Err(format!("beatscript instruments failed: {}", String::from_utf8_lossy(&out.stderr)));
        }
        let v = parse_json(String::from_utf8_lossy(&out.stdout).trim())?;
        let list = |k: &str| -> Vec<String> { v.get(k).and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default() };
        Ok((list("voices"), list("kits")))
    }
}

pub fn parse_json(s: &str) -> Result<JsonValue, String> {
    JsonValue::parse(s).map_err(|e| format!("json: {e:?}"))
}

/// `check`: ok flag and the program CID.
pub fn check(text: &str) -> Result<(bool, String), String> {
    let v = parse_json(&beatscript_api::check_json(text))?;
    let ok = v.get("ok").and_then(|x| x.as_bool()).unwrap_or(false);
    let cid = v.get("cid").and_then(|x| x.as_str()).unwrap_or("").to_string();
    Ok((ok, cid))
}

/// `check`: ok flag, the program CID, and its CID in the other language version (`renamed_cid`).
pub fn check_cids(text: &str) -> Result<(bool, String, String), String> {
    let v = parse_json(&beatscript_api::check_json(text))?;
    let ok = v.get("ok").and_then(|x| x.as_bool()).unwrap_or(false);
    let cid = v.get("cid").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let renamed = v.get("renamed_cid").and_then(|x| x.as_str()).unwrap_or("").to_string();
    Ok((ok, cid, renamed))
}

/// The velocities of the hits of one part's net, in transition order (t0, t1, ...), per deck.
pub fn part_velocities(text: &str, deck: &str, part: &str) -> Result<Vec<u8>, String> {
    let v = parse_json(&beatscript_api::nets_json(text, true))?;
    let nets = v
        .get("decks")
        .and_then(|d| d.get(deck))
        .and_then(|d| d.get("envelope"))
        .and_then(|e| e.get("nets"))
        .and_then(|n| n.get(part))
        .ok_or_else(|| format!("no net {deck}/{part}"))?;
    let tr = nets.get("transitions").and_then(|t| t.as_object()).ok_or("no transitions")?;
    let mut hits: Vec<(u32, u8)> = Vec::new();
    for (k, t) in tr.iter() {
        if let Some(m) = t.get("midi") {
            let n: u32 = k.trim_start_matches('t').parse().unwrap_or(0);
            let vel = m.get("velocity").and_then(|x| x.as_f64()).unwrap_or(0.0) as u8;
            hits.push((n, vel));
        }
    }
    hits.sort();
    Ok(hits.into_iter().map(|h| h.1).collect())
}

/// The `same_as` answer for `recovered` against `original`: (same, diff summary lines).
pub fn same_as(recovered: &str, original: &str) -> Result<(bool, Vec<String>), String> {
    let v = parse_json(&beatscript_api::same_as_json(recovered, original))?;
    let same = v.get("same").and_then(|x| x.as_bool()).unwrap_or(false);
    let mut lines = Vec::new();
    if let Some(s) = v.get("diff").and_then(|d| d.get("summary")).and_then(|s| s.as_array()) {
        for l in s {
            if let Some(t) = l.as_str() {
                lines.push(t.to_string());
            }
        }
    }
    Ok((same, lines))
}

/// The program's tempo map where it moves: (the seconds from the first bar to each bar line 0..=bars, the length in
/// bars), or None for a program whose tempo is one number (or that does not check).
pub fn tempo_curve(text: &str) -> Option<(Vec<f64>, u32)> {
    let env = djhost::beatscript_env::BeatscriptEnv::new(None);
    let c = djlive::compile::check_with(text, &env.env()).compiled?;
    let map = c.tempo_map();
    if !map.drives() {
        return None;
    }
    let bars = c.length_bars()?;
    Some(((0..=bars).map(|b| map.seconds_at(b)).collect(), bars))
}

/// The program's length in seconds through its tempo map (`check`'s `length`), and its tempo at each bar line.
pub fn length(text: &str) -> Option<(f64, Vec<f64>)> {
    let env = djhost::beatscript_env::BeatscriptEnv::new(None);
    let c = djlive::compile::check_with(text, &env.env()).compiled?;
    let bars = c.length_bars()?;
    Some((c.length_seconds()?, (0..=bars).map(|b| c.tempo_map().bpm_at(b)).collect()))
}

/// The desktop's offline render (`djhost::beatscript_render::arrangement`, played by `render_arrangement`), which
/// follows a tempo curve, as s16 stereo at 44.1 kHz.
pub fn render_curve(text: &str) -> Result<Pcm, String> {
    use djengine::session::arrangement::Arrangement;
    use djhost::deck::offline::{render_arrangement, ArrangeRenderOptions};
    let env = djhost::beatscript_env::BeatscriptEnv::new(None);
    let c = djlive::compile::check_with(text, &env.env()).compiled.ok_or("the program does not check")?;
    // as long as `beatscript render` plays it (the desktop's `arrangement` plays a program with no sections 16 bars)
    let bars = djhost::beatscript_render::program_bars(&c);
    let (j, beats) = djhost::beatscript_render::arrangement_bars(&c, bars);
    let (arr, _) = Arrangement::from_json(&j).ok_or("the arrangement does not read back")?;
    let r = render_arrangement(&arr, ArrangeRenderOptions { sample_rate: SAMPLE_RATE as f64, beats: Some(beats), ..Default::default() });
    let wav = djengine::session::wav::encode_wav(&r.audio, false);
    let mut samples: Vec<i16> = wav[44..].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect();
    // the program's length through its map, to the frame (`beatscript render`'s is `bars * 240 / bpm` at one tempo)
    let frames = (c.tempo_map().seconds_at(bars) * SAMPLE_RATE as f64).round() as usize;
    samples.truncate(frames * 2);
    Ok(Pcm { sr: SAMPLE_RATE, samples })
}
