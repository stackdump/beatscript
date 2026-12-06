//! Spoken samples for BeatScript: the host's half of `sample NAME from say "words"` (djlive's say.rs is the language's).
//!
//! A spoken clip is made from its text by Phonon 31M (Gradium, Apache-2.0), on the CPU, ahead of playback and never in an
//! audio callback, and kept in a cache under a key that hashes everything that makes it ([`clip_key`]): the runtime and its
//! patch, the model's revision and the SHA-256 of its weights, the voice's file, the text, the seed and every setting.
//!
//! **Deterministic per machine, not across machines** (docs/beatscript/ext-say.md, "Determinism"). With the vendored patch
//! (vendor/PATCH.md) and one thread, the same key gives bit-identical PCM run after run on one build for one CPU, but an
//! ARM and an x86_64 build give different takes of the same words, and so does the WASM runtime. So the clip a program
//! *means* is the one a pinned reference renderer makes (the server: x86_64, this crate, one thread); a clip made anywhere
//! else is a draft of it. [`Clip::pcm_sha256`] and [`Clip::arch`] say which a clip is.
//!
//! The model is not in this crate, the repo, the wasm or any app bundle. It is a directory of the pinned files ([`MODEL_FILES`],
//! the voices from djlive's table), fetched on demand, that every load checks
//! against its SHA-256 (`scripts/fetch-phonon.sh`, [`fetch_list`]). Rendering reads that directory and nothing else: no network.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use djlive::say::{Spoken, Voice, VOICES_REPO, VOICES_REVISION};
use sha2::{Digest, Sha256};

/// The model's repository and revision on Hugging Face (Apache-2.0: `LICENSE` and README there).
pub const MODEL_REPO: &str = "gradium/phonon-31m-en";
pub const MODEL_REVISION: &str = "8f7a37c94a4c58b04c8287300c53f11d2e208eae";
/// The runtime (ptts, MIT OR Apache-2.0) and the patch on it, as they go into a clip's key.
pub const RUNTIME: &str = "ptts-0.8.1+inline-decode";
/// Phonon's output rate.
pub const MODEL_RATE: u32 = 24_000;
/// The model's sampling temperature (its `generation_config.json`); fixed, in the key.
pub const TEMPERATURE: f32 = 0.3;
/// Threads the synthesis runs on: 1, because an x86_64 build gives different PCM at different thread counts.
pub const THREADS: usize = 1;

/// The files of the model directory this crate reads, with their SHA-256 at [`MODEL_REVISION`]. The LICENSE goes with them.
pub const MODEL_FILES: [(&str, &str); 4] = [
    ("model.q8.gguf", "a7d9aad2cd6dc66473f24a08bc6d2939030ef4d751ef82349361fbef3272dbae"),
    ("tokenizer.json", "691a00068fa7b989f2f3e5ae5daa2d1a5bb319f2d5360deafcfb19a8bb6e7936"), // gitleaks:allow (a public file's SHA-256)
    ("config.json", "b5d0f88353638370d94035b7d73d7d6577c0554d78f8d7ecfd40490aae39ae85"),
    ("LICENSE", "c71d239df91726fc519c6eb72d318ec65820627232b2f796219e87dcf35d0ab4"),
];
/// The environment variable that names the model directory (else `~/.cache/beatscript/phonon-31m-en`).
pub const DIR_ENV: &str = "BEATSCRIPT_PHONON_DIR";

#[derive(Debug)]
pub enum Error {
    /// The model directory or a file in it is missing: scripts/fetch-phonon.sh makes it.
    Missing(PathBuf),
    /// A file is there but is not the pinned one.
    Mismatch { path: PathBuf, want: &'static str, got: String },
    Io(PathBuf, std::io::Error),
    Model(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Missing(p) => write!(f, "{} is missing (the speech model is fetched on demand: scripts/fetch-phonon.sh)", p.display()),
            Error::Mismatch { path, want, got } => write!(f, "{} is not the pinned file (sha256 {got}, want {want})", path.display()),
            Error::Io(p, e) => write!(f, "{}: {e}", p.display()),
            Error::Model(m) => write!(f, "speech model: {m}"),
        }
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

/// The model directory: `$BEATSCRIPT_PHONON_DIR`, else `~/.cache/beatscript/phonon-31m-en`.
pub fn default_dir() -> PathBuf {
    if let Some(d) = std::env::var_os(DIR_ENV).filter(|d| !d.is_empty()) {
        return PathBuf::from(d);
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    home.join(".cache/beatscript/phonon-31m-en")
}

/// Where a voice's embedding lives in the model directory.
pub fn voice_path(dir: &Path, v: &Voice) -> PathBuf {
    dir.join("voices").join(format!("{}.safetensors", v.id))
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn hex(b: &[u8]) -> String {
    let mut s = String::with_capacity(b.len() * 2);
    for x in b {
        let _ = write!(s, "{x:02x}");
    }
    s
}

fn check_file(path: &Path, want: &'static str) -> Result<()> {
    let bytes = std::fs::read(path).map_err(|e| if e.kind() == std::io::ErrorKind::NotFound { Error::Missing(path.to_path_buf()) } else { Error::Io(path.to_path_buf(), e) })?;
    let got = sha256_hex(&bytes);
    if got != want {
        return Err(Error::Mismatch { path: path.to_path_buf(), want, got });
    }
    Ok(())
}

/// The canonical description of one clip: every input that makes its PCM, one `key=value` a line. Its SHA-256 is the clip's
/// key ([`clip_key`]). A change to any line is another clip.
pub fn clip_recipe(s: &Spoken) -> String {
    let weights = MODEL_FILES[0].1;
    format!(
        "beatscript-speech 1\nruntime={RUNTIME}\nmodel={MODEL_REPO}@{MODEL_REVISION}\nweights=sha256:{weights}\nquant=q8_0\nvoices={VOICES_REPO}@{VOICES_REVISION}\nvoice={}\nvoice_sha256={}\nlang=en\ntemperature={TEMPERATURE}\nseed={}\ndecode=inline\nthreads={THREADS}\nrate={MODEL_RATE}\ntext={}\n",
        s.voice.id,
        s.voice.sha256,
        s.seed,
        s.text.replace('\n', " ")
    )
}

/// The clip's key: the SHA-256 of [`clip_recipe`], hex.
pub fn clip_key(s: &Spoken) -> String {
    sha256_hex(clip_recipe(s).as_bytes())
}

/// One spoken clip at the model's rate, and what it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    pub key: String,
    /// Mono, [`MODEL_RATE`] Hz, as the model gave it (f32).
    pub pcm: Vec<f32>,
    /// SHA-256 of the PCM's f32 little-endian bytes: two clips of one key that differ in this are two takes.
    pub pcm_sha256: String,
    /// The CPU family that made it (`aarch64`, `x86_64`): the reference renderer is x86_64.
    pub arch: String,
}

pub fn pcm_sha256(pcm: &[f32]) -> String {
    let mut h = Sha256::new();
    for x in pcm {
        h.update(x.to_le_bytes());
    }
    hex(&h.finalize())
}

/// The model, loaded once with the voices a program speaks in. Loading checks every file against its pin. Synthesis is
/// slow work (about 0.3x real time on an M4 Pro, 0.5 to 0.9x on an older x86_64): call it ahead of playback.
pub struct Speaker {
    tts: ptts::synth::Synth,
    voices: Vec<&'static str>,
}

impl Speaker {
    /// Loads the model from `dir` with `voices` (each one's file checked). The thread count is fixed at [`THREADS`] for the
    /// whole process: call this before other work that uses xn, ptts's tensor library.
    pub fn load(dir: &Path, voices: &[&'static Voice]) -> Result<Speaker> {
        if !dir.is_dir() {
            return Err(Error::Missing(dir.to_path_buf()));
        }
        for (f, sha) in MODEL_FILES {
            check_file(&dir.join(f), sha)?;
        }
        for v in voices {
            check_file(&voice_path(dir, v), v.sha256)?;
        }
        xn::set_num_threads(THREADS);
        use ptts::checkpoint::{Checkpoint, ResolveOptions};
        use ptts::synth::{DeviceKind, Quant};
        let ck = Checkpoint::resolve(dir, ResolveOptions { quant: Quant::Q80, weights: Some(MODEL_FILES[0].0) }).map_err(|e| Error::Model(e.to_string()))?;
        let mut b = ck.builder(ptts::preprocess::Lang::En).device(DeviceKind::Cpu).quant(Quant::Q80);
        let mut names = Vec::new();
        for v in voices {
            if !names.contains(&v.name) {
                b = b.add_voice(v.name, voice_path(dir, v));
                names.push(v.name);
            }
        }
        let tts = b.build().map_err(|e| Error::Model(e.to_string()))?;
        if tts.sample_rate() != MODEL_RATE {
            return Err(Error::Model(format!("the model speaks at {} Hz, not {MODEL_RATE}", tts.sample_rate())));
        }
        Ok(Speaker { tts, voices: names })
    }

    /// The clip of one spoken sample, made now.
    pub fn say(&self, s: &Spoken) -> Result<Clip> {
        if !self.voices.contains(&s.voice.name) {
            return Err(Error::Model(format!("voice `{}` was not loaded", s.voice.name)));
        }
        let opts = ptts::synth::SpeechOptions::default().voice(s.voice.name).seed(s.seed).temperature(TEMPERATURE);
        let pcm = self.tts.say_with(&s.text, &opts).map_err(|e| Error::Model(e.to_string()))?;
        Ok(Clip { key: clip_key(s), pcm_sha256: pcm_sha256(&pcm), pcm, arch: std::env::consts::ARCH.to_string() })
    }
}

/// A directory of clips by key: `<key>.wav` (32-bit float, so a clip read back is the clip written, bit for bit) and
/// `<key>.json` (the recipe, the PCM's SHA-256, the arch). A clip is written once and never changed: the reference
/// renderer's copy replaces a draft only by being put in place of the directory's file by whoever keeps the cache.
pub struct Cache {
    pub dir: PathBuf,
}

impl Cache {
    pub fn new(dir: impl Into<PathBuf>) -> Cache {
        Cache { dir: dir.into() }
    }

    /// `~/.cache/beatscript/speech`, or `$BEATSCRIPT_SPEECH_CACHE`.
    pub fn default_dir() -> PathBuf {
        if let Some(d) = std::env::var_os("BEATSCRIPT_SPEECH_CACHE").filter(|d| !d.is_empty()) {
            return PathBuf::from(d);
        }
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
        home.join(".cache/beatscript/speech")
    }

    pub fn wav_path(&self, key: &str) -> PathBuf {
        self.dir.join(format!("{key}.wav"))
    }

    /// The cached clip of `key`, if there is one and its PCM is the one its sidecar says.
    pub fn get(&self, key: &str) -> Option<Clip> {
        let side = std::fs::read_to_string(self.dir.join(format!("{key}.json"))).ok()?;
        let field = |name: &str| -> Option<String> {
            let at = side.find(&format!("\"{name}\": \""))? + name.len() + 5;
            Some(side[at..].split('"').next()?.to_string())
        };
        let (want, arch) = (field("pcm_sha256")?, field("arch")?);
        let pcm = read_wav_f32(&std::fs::read(self.wav_path(key)).ok()?)?;
        (pcm_sha256(&pcm) == want).then(|| Clip { key: key.to_string(), pcm, pcm_sha256: want, arch })
    }

    pub fn put(&self, s: &Spoken, c: &Clip) -> Result<()> {
        std::fs::create_dir_all(&self.dir).map_err(|e| Error::Io(self.dir.clone(), e))?;
        let wav = self.wav_path(&c.key);
        let tmp = wav.with_extension("wav.tmp");
        std::fs::write(&tmp, wav_f32(&c.pcm, MODEL_RATE)).map_err(|e| Error::Io(tmp.clone(), e))?;
        std::fs::rename(&tmp, &wav).map_err(|e| Error::Io(wav.clone(), e))?;
        let recipe = clip_recipe(s).replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n");
        let side = format!("{{\n  \"key\": \"{}\",\n  \"pcm_sha256\": \"{}\",\n  \"arch\": \"{}\",\n  \"samples\": {},\n  \"recipe\": \"{recipe}\"\n}}\n", c.key, c.pcm_sha256, c.arch, c.pcm.len());
        let p = self.dir.join(format!("{}.json", c.key));
        std::fs::write(&p, side).map_err(|e| Error::Io(p, e))
    }
}

/// Every spoken sample's clip, from the cache or made now (and cached). The model is loaded only if one is missing.
pub fn clips(spoken: &[Spoken], cache: &Cache, model_dir: &Path) -> Result<Vec<Clip>> {
    let mut out: Vec<Option<Clip>> = spoken.iter().map(|s| cache.get(&clip_key(s))).collect();
    if out.iter().any(Option::is_none) {
        let need: Vec<&'static Voice> = spoken.iter().zip(&out).filter(|(_, c)| c.is_none()).map(|(s, _)| s.voice).collect();
        let speaker = Speaker::load(model_dir, &need)?;
        for (s, slot) in spoken.iter().zip(out.iter_mut()) {
            if slot.is_none() {
                let c = speaker.say(s)?;
                cache.put(s, &c)?;
                *slot = Some(c);
            }
        }
    }
    Ok(out.into_iter().map(|c| c.expect("filled above")).collect())
}

/// A WAV file of 32-bit float mono PCM.
pub fn wav_f32(pcm: &[f32], rate: u32) -> Vec<u8> {
    let data = (pcm.len() * 4) as u32;
    let mut b = Vec::with_capacity(44 + data as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&3u16.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * 4).to_le_bytes());
    b.extend_from_slice(&4u16.to_le_bytes());
    b.extend_from_slice(&32u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data.to_le_bytes());
    for x in pcm {
        b.extend_from_slice(&x.to_le_bytes());
    }
    b
}

/// The PCM of a WAV [`wav_f32`] wrote (and nothing else).
pub fn read_wav_f32(b: &[u8]) -> Option<Vec<f32>> {
    if b.len() < 44 || &b[0..4] != b"RIFF" || &b[8..16] != b"WAVEfmt " || u16::from_le_bytes([b[20], b[21]]) != 3 || u16::from_le_bytes([b[22], b[23]]) != 1 || &b[36..40] != b"data" {
        return None;
    }
    let n = u32::from_le_bytes([b[40], b[41], b[42], b[43]]) as usize;
    let body = b.get(44..44 + n)?;
    Some(body.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect())
}

/// `pcm` from `from` Hz to `to` Hz: windowed-sinc (Blackman, 32 zero crossings a side, cut at the lower Nyquist), in f64,
/// sample by sample in order, so the same input is the same output on every machine that has IEEE doubles and the same
/// `sin`/`cos`... which is not every machine: the clip, not the resampled copy, is what the cache keeps.
pub fn resample(pcm: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || pcm.is_empty() {
        return pcm.to_vec();
    }
    const ZC: f64 = 32.0;
    let ratio = f64::from(to) / f64::from(from);
    let cutoff = ratio.min(1.0);
    let half = ZC / cutoff;
    let n_out = ((pcm.len() as f64) * ratio).round() as usize;
    let mut out = Vec::with_capacity(n_out);
    for i in 0..n_out {
        let t = i as f64 / ratio;
        let lo = (t - half).ceil().max(0.0) as usize;
        let hi = ((t + half).floor() as usize).min(pcm.len() - 1);
        let (mut acc, mut wsum) = (0.0f64, 0.0f64);
        for (j, &x) in pcm.iter().enumerate().take(hi + 1).skip(lo) {
            let d = j as f64 - t;
            let s = if d.abs() < 1e-12 { 1.0 } else { let a = std::f64::consts::PI * d * cutoff; a.sin() / a };
            let w = 0.42 + 0.5 * (std::f64::consts::PI * d / half).cos() + 0.08 * (2.0 * std::f64::consts::PI * d / half).cos();
            let k = s * w;
            acc += f64::from(x) * k;
            wsum += k;
        }
        out.push(if wsum.abs() > 1e-12 { (acc / wsum) as f32 } else { 0.0 });
    }
    out
}

/// What the model directory holds, as `(url, sha256, path in the directory)`: the model's files and the voices', each at its
/// pinned revision. `beatscript speech files` prints it and `scripts/fetch-phonon.sh` downloads it (curl, then a SHA-256
/// check of every file); [`Speaker::load`] checks it again.
pub fn fetch_list(voices: &[Voice]) -> Vec<(String, &'static str, String)> {
    let mut out: Vec<(String, &'static str, String)> = MODEL_FILES.iter().map(|(f, sha)| (format!("https://huggingface.co/{MODEL_REPO}/resolve/{MODEL_REVISION}/{f}"), *sha, (*f).to_string())).collect();
    for v in voices {
        out.push((format!("https://huggingface.co/{VOICES_REPO}/resolve/{VOICES_REVISION}/voices/{}.safetensors", v.id), v.sha256, format!("voices/{}.safetensors", v.id)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spoken(text: &str, voice: &str, seed: u64) -> Spoken {
        Spoken { name: "x".into(), text: text.into(), voice: djlive::say::voice(voice).unwrap(), seed }
    }

    #[test]
    fn the_key_is_every_input() {
        let a = spoken("hands up", "easton", 1);
        assert_eq!(clip_key(&a), clip_key(&a.clone()));
        assert_ne!(clip_key(&a), clip_key(&spoken("hands up", "easton", 2)));
        assert_ne!(clip_key(&a), clip_key(&spoken("hands up", "lottie", 1)));
        assert_ne!(clip_key(&a), clip_key(&spoken("hands up!", "easton", 1)));
        // the sample's name is not in it: two names for one clip are one clip
        let mut b = a.clone();
        b.name = "other".into();
        assert_eq!(clip_key(&a), clip_key(&b));
        assert!(clip_recipe(&a).contains("decode=inline\nthreads=1\n"));
    }

    #[test]
    fn a_wav_reads_back_as_written() {
        let pcm: Vec<f32> = (0..1000).map(|i| ((i as f32) * 0.01).sin() * 0.5).collect();
        assert_eq!(read_wav_f32(&wav_f32(&pcm, MODEL_RATE)).unwrap(), pcm);
    }

    #[test]
    fn the_cache_keeps_a_clip_and_refuses_a_changed_one() {
        let dir = std::env::temp_dir().join(format!("bs-speech-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let cache = Cache::new(&dir);
        let s = spoken("hands up", "easton", 1);
        let pcm = vec![0.25f32, -0.5, 0.125];
        let c = Clip { key: clip_key(&s), pcm_sha256: pcm_sha256(&pcm), pcm, arch: "test".into() };
        cache.put(&s, &c).unwrap();
        assert_eq!(cache.get(&c.key).unwrap(), c);
        std::fs::write(cache.wav_path(&c.key), wav_f32(&[0.0, 0.0, 0.0], MODEL_RATE)).unwrap();
        assert!(cache.get(&c.key).is_none(), "a clip whose PCM is not its sidecar's is not served");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn resampling_keeps_a_tone_and_the_length() {
        let pcm: Vec<f32> = (0..24_000).map(|i| (2.0 * std::f32::consts::PI * 440.0 * i as f32 / 24_000.0).sin()).collect();
        let up = resample(&pcm, 24_000, 48_000);
        assert_eq!(up.len(), 48_000);
        let mid = &up[10_000..38_000];
        let peak = mid.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!((peak - 1.0).abs() < 0.01, "peak {peak}");
        let want: Vec<f32> = (10_000..38_000).map(|i| (2.0 * std::f32::consts::PI * 440.0 * i as f32 / 48_000.0).sin()).collect();
        let err = mid.iter().zip(&want).fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
        assert!(err < 0.01, "max error {err}");
        assert_eq!(resample(&pcm, 24_000, 24_000), pcm);
    }

    /// With the model in place (`BEATSCRIPT_PHONON_DIR`): one text, voice and seed twice is one PCM.
    /// `cargo test -p beatscript-speech --release -- --ignored`
    #[test]
    #[ignore = "needs the speech model (scripts/fetch-phonon.sh)"]
    fn the_same_key_is_the_same_pcm() {
        let s = spoken("Here comes the drop.", "azgorath", 7);
        let sp = Speaker::load(&default_dir(), &[s.voice]).unwrap();
        let (a, b) = (sp.say(&s).unwrap(), sp.say(&s).unwrap());
        assert!(a.pcm.len() > MODEL_RATE as usize / 2);
        assert_eq!(a.pcm_sha256, b.pcm_sha256);
    }
}
