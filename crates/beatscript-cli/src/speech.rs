//! Spoken samples in the offline render (`sample NAME from say "..."`, docs/beatscript/ext-say.md).
//!
//! Everything here happens before the first block: the clips are made (or read from the cache) by `beatscript-speech`, put at
//! the render's rate, and laid out on two mono timelines as long as the render, from the program's `speech` calls on the very
//! beats the other control lines fire on (`control_calls`): one for the clips heard as they are, one for the clips that are a
//! vocoder's modulator (`route=vocoder`). The engine gets two input strips, [`STRIP`] and [`VOX_STRIP`] (muted: the vocoder
//! taps a strip before its fader), and [`Feeds`] keeps their rings a fixed lead ahead of the engine, as djrust's own
//! `render_arrangement` feeds recorded inputs, so a clip's first sample lands on its hit's frame.
//!
//! The layout ([`timelines`]) is pure: the same program, clips and rate are the same timelines. The clips are the variable part
//! (see beatscript-speech: deterministic per machine, the server's take is the canonical one).

#![cfg_attr(not(feature = "speech"), allow(dead_code))]

use djengine::json::JsonValue;
use djlive::compile::Compiled;

/// The strips: heard, and the vocoder's modulator (`input:speech-vox`, djlive's `say::MODULATOR`).
pub const STRIP: &str = djlive::say::STRIP;
pub const VOX_STRIP: &str = djlive::say::VOX_STRIP;
/// The declick at a hit's end when the next hit (or the line's end) cuts it, and at a cropped start: 2 ms.
const DECLICK_S: f64 = 0.002;
/// The speech strips' trim, dB.
const TRIM_DB: f64 = 6.0;

/// One spoken clip at the render's rate, by its sample's name.
pub struct RateClip {
    pub name: String,
    pub pcm: Vec<f32>,
}

/// One `speech play` from the calls: where it starts and stops, in beats, and how it plays.
#[derive(Clone, Debug, PartialEq)]
struct Play {
    sample: String,
    from: f64,
    until: f64,
    crop: Option<(f64, f64)>,
    gain: f32,
    fade: Fade,
    bars: Vec<Vec<f64>>,
    routed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Fade {
    Off,
    Seconds(f64),
    Beats(f64),
}

fn fade_of(v: Option<&JsonValue>) -> Fade {
    match v.and_then(JsonValue::as_str) {
        Some("beat") => Fade::Beats(1.0),
        Some("bar") => Fade::Beats(4.0),
        Some(ms) if ms.ends_with("ms") => ms.trim_end_matches("ms").parse::<f64>().map_or(Fade::Off, |m| Fade::Seconds(m / 1000.0)),
        _ => Fade::Off,
    }
}

/// The program's `speech play` calls, each with the beat its `speech stop` comes on (else `end`).
fn plays(c: &Compiled, beats: f64) -> Vec<Play> {
    let calls = djhost::beatscript_render::control_calls(c, beats, &|x| x.noun == "speech");
    let mut out: Vec<Play> = Vec::new();
    for t in &calls {
        let p = &t.call.params;
        let sample = p.get("sample").and_then(JsonValue::as_str).unwrap_or("").to_string();
        match p.get("action").and_then(JsonValue::as_str) {
            Some("play") => {
                // a sample played again before it was stopped: the first stops where the second starts
                for q in out.iter_mut().filter(|q| q.sample == sample && q.until > t.beat) {
                    q.until = t.beat;
                }
                let crop = p.get("crop").and_then(JsonValue::as_array).and_then(|a| Some((a.first()?.as_f64()?, a.get(1)?.as_f64()?)));
                let bars = p
                    .get("bars")
                    .and_then(JsonValue::as_array)
                    .map(|bs| bs.iter().map(|b| b.as_array().map(|hs| hs.iter().filter_map(JsonValue::as_f64).collect()).unwrap_or_default()).collect())
                    .unwrap_or_default();
                out.push(Play {
                    sample,
                    from: t.beat,
                    until: beats,
                    crop,
                    gain: p.get("gain").and_then(JsonValue::as_f64).unwrap_or(1.0) as f32,
                    fade: fade_of(p.get("fade")),
                    bars,
                    routed: p.get("route").is_some(),
                });
            }
            Some("stop") => {
                if let Some(q) = out.iter_mut().rev().find(|q| q.sample == sample && q.from <= t.beat && q.until > t.beat) {
                    q.until = t.beat;
                }
            }
            _ => {}
        }
    }
    out
}

/// The two timelines (heard, vocoder), `frames` long at `sr`, for `c` at `bpm` with its clips at that rate. A play with no
/// pattern is one hit on its beat; with one, a hit on every hit of its pattern's bars (bar `k` after the line starts plays
/// the pattern's bar `k mod cycle`) until it stops. A hit plays the clip (its crop: source beats at the program's tempo)
/// with its gain and fade, until the clip ends, the next hit cuts it, or the line stops.
pub fn timelines(c: &Compiled, beats: f64, bpm: f64, sr: f64, frames: usize, clips: &[RateClip]) -> (Vec<f32>, Vec<f32>) {
    let (mut dry, mut vox) = (vec![0.0f32; frames], vec![0.0f32; frames]);
    let frame_of = |beat: f64| -> i64 { (beat * 60.0 / bpm * sr).round() as i64 };
    let beat_frames = 60.0 / bpm * sr;
    for p in plays(c, beats) {
        let Some(clip) = clips.iter().find(|k| k.name == p.sample) else { continue };
        let (c0, c1) = match p.crop {
            Some((a, b)) => (((a * beat_frames).round() as usize).min(clip.pcm.len()), ((b * beat_frames).round() as usize).min(clip.pcm.len())),
            None => (0, clip.pcm.len()),
        };
        if c1 <= c0 {
            continue;
        }
        let src = &clip.pcm[c0..c1];
        // the hits, in beats
        let mut hits: Vec<f64> = Vec::new();
        if p.bars.is_empty() {
            hits.push(p.from);
        } else {
            let first_bar = (p.from / 4.0 + 1e-9).floor() as i64;
            let mut k = 0usize;
            loop {
                let bar = first_bar + k as i64;
                let bar_beat = bar as f64 * 4.0;
                if bar_beat >= p.until - 1e-9 {
                    break;
                }
                for at in &p.bars[k % p.bars.len()] {
                    let b = bar_beat + at * 4.0;
                    if b + 1e-9 >= p.from && b < p.until - 1e-9 {
                        hits.push(b);
                    }
                }
                k += 1;
            }
        }
        let out = if p.routed { &mut vox } else { &mut dry };
        let stop = frame_of(p.until).max(0) as usize;
        let declick = ((DECLICK_S * sr).round() as usize).max(1);
        let fade = match p.fade {
            Fade::Off => 0,
            Fade::Seconds(s) => (s * sr).round() as usize,
            Fade::Beats(b) => (b * beat_frames).round() as usize,
        };
        for (i, h) in hits.iter().enumerate() {
            let start = frame_of(*h).max(0) as usize;
            let next = hits.get(i + 1).map_or(stop, |n| (frame_of(*n).max(0) as usize).min(stop));
            let len = src.len().min(next.saturating_sub(start)).min(frames.saturating_sub(start));
            if len == 0 {
                continue;
            }
            // cut short by the next hit or the line's end, or by its crop's end
            let cut = len < src.len() || c1 < clip.pcm.len();
            let fin = if c0 > 0 { fade.max(declick) } else { fade };
            let fout = if cut { fade.max(declick) } else { fade };
            for (j, x) in src[..len].iter().enumerate() {
                let mut g = p.gain;
                if fin > 0 && j < fin {
                    g *= j as f32 / fin as f32;
                }
                if fout > 0 && len - j <= fout {
                    g *= (len - j - 1) as f32 / fout as f32;
                }
                out[start + j] += x * g;
            }
        }
    }
    (dry, vox)
}

/// The engine's two speech strips, fed a block at a time a fixed lead ahead (the strip plays once its ring holds its target:
/// 20 ms, at least 1024 frames, djrust's input strip).
pub struct Feeds {
    /// Each strip's ring (a push that says whether there was room), its timeline, and how far it is fed.
    rings: Vec<(Box<dyn FnMut(f32) -> bool>, Vec<f32>, usize)>,
}

impl Feeds {
    /// The strips' lead, in frames.
    pub fn lead(sr: f64) -> usize {
        ((sr * 0.02) as usize).max(1024)
    }

    /// Takes the strips' feeds from the engine (made with [`STRIP`] and [`VOX_STRIP`] in its start's inputs), mutes the vocoder's
    /// strip, and fills both rings to the lead.
    pub fn start(e: &mut djhost::deck::engine::Engine, dry: Vec<f32>, vox: Vec<f32>, sr: f64) -> Feeds {
        let mut rings = Vec::new();
        for (label, mono) in [(STRIP, dry), (VOX_STRIP, vox)] {
            let Some(k) = e.input_index(label) else { continue };
            // a strip's default trim (-12 dB) and fader (0.8) are for a live microphone; a clip comes at the level the model
            // made it (about -24 dB RMS): the speech strips sit at [`TRIM_DB`] and full fader, the shout a little under the decks
            e.set_input_trim(k, TRIM_DB);
            e.set_input_volume(k, 1.0);
            if label == VOX_STRIP {
                e.set_input_mute(k, true);
            }
            if let Some((mut tx, _)) = e.take_input_feed(k) {
                let push: Box<dyn FnMut(f32) -> bool> = Box::new(move |x| tx.push(x).is_ok());
                rings.push((push, mono, 0usize));
            }
        }
        let mut f = Feeds { rings };
        f.feed(Self::lead(sr));
        f
    }

    /// `n` more frames into each ring (silence past the timeline's end).
    pub fn feed(&mut self, n: usize) {
        for (tx, mono, at) in &mut self.rings {
            for _ in 0..n {
                if !tx(mono.get(*at).copied().unwrap_or(0.0)) {
                    break;
                }
                *at += 1;
            }
        }
    }
}

/// The clips of `c`'s spoken samples at `sr`, from the cache or made now: beatscript-speech, with the model in its directory
/// (`$BEATSCRIPT_PHONON_DIR`). Done before the render's first block.
#[cfg(feature = "speech")]
pub fn clips(c: &Compiled, sr: u32) -> Result<Vec<RateClip>, String> {
    let cache = beatscript_speech::Cache::new(beatscript_speech::Cache::default_dir());
    let made = beatscript_speech::clips(&c.speech, &cache, &beatscript_speech::default_dir()).map_err(|e| e.to_string())?;
    Ok(c.speech.iter().zip(made).map(|(s, k)| RateClip { name: s.name.clone(), pcm: beatscript_speech::resample(&k.pcm, beatscript_speech::MODEL_RATE, sr) }).collect())
}

const USAGE: &str = "beatscript speech files [VOICE...]          what the model directory holds: `url sha256 path` lines (scripts/fetch-phonon.sh)
beatscript speech say TEXT [voice=V] [seed=N] OUT.wav   one spoken clip (from the cache, else made), 24 kHz float WAV
beatscript speech key TEXT [voice=V] [seed=N]          the clip's cache key and its recipe";

/// `beatscript speech ...` (only with the `speech` feature).
pub fn main(args: &[String]) -> i32 {
    #[cfg(not(feature = "speech"))]
    {
        let _ = args;
        eprintln!("beatscript speech: this build has no speech model (build beatscript-cli with `--features speech`)");
        2
    }
    #[cfg(feature = "speech")]
    match speech_main(args) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("beatscript speech: {e}\n{USAGE}");
            2
        }
    }
}

#[cfg(feature = "speech")]
fn spoken_of(args: &[String]) -> Result<djlive::say::Spoken, String> {
    let text = args.first().ok_or("no text")?;
    let params: String = args[1..].iter().filter(|a| a.contains('=')).map(|a| format!(" {a}")).collect();
    let src = format!("sample clip from say {}{params}", djlive::print::quoted(text));
    let parsed = djlive::parse::parse(&src);
    let d = parsed.program.stmts.iter().find_map(|st| if let djlive::ast::StmtKind::Say(d) = &st.kind { Some(d.clone()) } else { None });
    let mut diags = parsed.diagnostics.clone();
    let sp = d.and_then(|d| djlive::say::spoken(&d, &mut diags));
    sp.ok_or_else(|| diags.iter().map(|d| d.message.clone()).collect::<Vec<_>>().join("; "))
}

#[cfg(feature = "speech")]
fn speech_main(args: &[String]) -> Result<(), String> {
    match args.first().map(String::as_str) {
        Some("files") => {
            let voices: Vec<djlive::say::Voice> = if args.len() > 1 {
                args[1..].iter().map(|n| djlive::say::voice(n).copied().ok_or(format!("no voice `{n}`"))).collect::<Result<_, _>>()?
            } else {
                djlive::say::VOICES.to_vec()
            };
            for (url, sha, path) in beatscript_speech::fetch_list(&voices) {
                println!("{url} {sha} {path}");
            }
            Ok(())
        }
        Some("key") => {
            let s = spoken_of(&args[1..])?;
            println!("{}", beatscript_speech::clip_key(&s));
            print!("{}", beatscript_speech::clip_recipe(&s));
            Ok(())
        }
        Some("say") => {
            let out = args.last().filter(|a| a.ends_with(".wav") && args.len() > 2).ok_or("the last argument is the WAV to write")?;
            let s = spoken_of(&args[1..args.len() - 1])?;
            let cache = beatscript_speech::Cache::new(beatscript_speech::Cache::default_dir());
            let t = std::time::Instant::now();
            let clip = beatscript_speech::clips(std::slice::from_ref(&s), &cache, &beatscript_speech::default_dir()).map_err(|e| e.to_string())?.remove(0);
            std::fs::write(out, beatscript_speech::wav_f32(&clip.pcm, beatscript_speech::MODEL_RATE)).map_err(|e| format!("{out}: {e}"))?;
            eprintln!("{} {} samples ({:.2} s) pcm sha256 {} arch {} in {:.2} s", clip.key, clip.pcm.len(), clip.pcm.len() as f64 / f64::from(beatscript_speech::MODEL_RATE), clip.pcm_sha256, clip.arch, t.elapsed().as_secs_f64());
            Ok(())
        }
        _ => Err("what to do?".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRC: &str = "#! beatscript 2\ntempo 120\nsample hey from say \"hey\"\ndeck A: kick x ~ ~ ~\nsection one 2 bars {\n  row: clip hey x ~ ~ ~ x ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ crop=0..1 gain=0.5\n}\nsection two 1 bars {\n  row: clip hey route=vocoder\n}\narrange one two\n";

    fn compiled(src: &str) -> Compiled {
        super::super::check_text(src).unwrap_or_else(|e| panic!("{}", e.message))
    }

    #[test]
    fn hits_land_on_their_frames_and_a_routed_clip_goes_to_the_vocoder() {
        let c = compiled(SRC);
        // 120 bpm at 1000 Hz: a beat is 500 frames, a bar 2000; the clip is 3 beats of ones
        let clip = RateClip { name: "hey".into(), pcm: vec![1.0; 1500] };
        let (dry, vox) = timelines(&c, 12.0, 120.0, 1000.0, 6000, &[clip]);
        // section a: hits on beats 0, 1 (cropped to 1 beat = 500 frames, gain 0.5), then 4, 5
        assert!((dry[0] - 0.5).abs() < 1e-6, "a crop from the clip's start needs no fade in");
        assert!(dry[499] < 0.01, "a crop's end is declicked");
        assert!((dry[250] - 0.5).abs() < 1e-6);
        assert!((dry[750] - 0.5).abs() < 1e-6);
        assert_eq!(dry[1250], 0.0, "beat 2.5 is past the crop");
        assert!((dry[2250] - 0.5).abs() < 1e-6, "bar 2 plays the pattern again");
        // section b (beat 8 on): the whole clip on the vocoder's strip, none heard
        assert_eq!(dry[4250], 0.0);
        assert!((vox[4250] - 1.0).abs() < 1e-6);
        assert_eq!(vox[1000], 0.0);
    }
}
