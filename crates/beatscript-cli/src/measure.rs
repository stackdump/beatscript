//! `beatscript measure FILE.wav...`: the numbers `listen` gives a program's master, for any stereo recording: loudness, true
//! peak, crest, the six bands, the stereo image, and the short-term loudness's range. One JSON object a file, on a line each.
//! For holding a program's render beside a reference (docs/beatscript/auto-master.md).

use djengine::json::{JsonObject, JsonValue};

use crate::listen::Meter;
use crate::mix;

/// Left, right and the sample rate of a WAV file's bytes (mono is played on both sides).
pub fn read_stereo(b: &[u8]) -> Result<(Vec<f32>, Vec<f32>, f64), String> {
    if b.len() < 12 || &b[0..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return Err("not a WAV file (RIFF/WAVE)".into());
    }
    let u16le = |i: usize| usize::from(u16::from_le_bytes([b[i], b[i + 1]]));
    let u32le = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as usize;
    let (mut fmt, mut data) = (None, None);
    let mut i = 12;
    while i + 8 <= b.len() {
        let len = u32le(i + 4);
        let end = (i + 8 + len).min(b.len());
        match &b[i..i + 4] {
            b"fmt " if len >= 16 && i + 24 <= b.len() => fmt = Some((u16le(i + 8), u16le(i + 10), u32le(i + 12) as f64, u16le(i + 22))),
            b"data" => data = Some(i + 8..end),
            _ => {}
        }
        i = end + (len & 1);
    }
    let (Some((tag, ch, sr, bits)), Some(d)) = (fmt, data) else { return Err("a WAV file needs a fmt and a data chunk".into()) };
    if !(1..=2).contains(&ch) {
        return Err(format!("{ch} channels: a mono or stereo WAV is read here"));
    }
    let one = |c: &[u8]| -> f32 {
        match bits {
            16 => f32::from(i16::from_le_bytes([c[0], c[1]])) / 32768.0,
            24 => (i32::from_le_bytes([0, c[0], c[1], c[2]]) >> 8) as f32 / 8_388_608.0,
            _ if tag == 3 => f32::from_le_bytes([c[0], c[1], c[2], c[3]]),
            _ => i32::from_le_bytes([c[0], c[1], c[2], c[3]]) as f32 / 2_147_483_648.0,
        }
    };
    if !matches!(bits, 16 | 24 | 32) {
        return Err(format!("{bits}-bit WAV: 16, 24 or 32 bits are read here"));
    }
    let w = bits / 8;
    let (mut l, mut r) = (Vec::new(), Vec::new());
    for f in b[d].chunks_exact(w * ch) {
        l.push(one(&f[..w]));
        r.push(one(&f[w * (ch - 1)..]));
    }
    Ok((l, r, sr))
}

/// The measures of a stereo signal.
pub fn measure(l: &[f32], r: &[f32], sr: f64) -> JsonObject {
    let mut m = Meter::with(sr, true, true);
    for (a, b) in l.chunks(4096).zip(r.chunks(4096)) {
        m.push(a, b);
    }
    m.finish();
    let all = 0..m.blocks.len();
    let s = m.stats(all.clone());
    let k: Vec<f64> = m.blocks.iter().map(|b| b.0).collect();
    let st = mix::short_term(&k, 30);
    let r1 = |x: Option<f64>| x.filter(|v| v.is_finite()).map_or(JsonValue::Null, |v| JsonValue::Number((v * 10.0).round() / 10.0));
    let mut o = JsonObject::new();
    o.set("seconds", r1(Some(l.len() as f64 / sr)));
    o.set("lufs", r1(s.lufs));
    o.set("rms_db", r1(s.rms_db));
    let tp = m.tp.as_ref().and_then(|t| t.over(all.clone()));
    o.set("true_peak_db", r1(tp));
    o.set("crest_db", r1(s.peak_db.zip(s.rms_db).map(|(p, r)| p - r)));
    o.set("lra", r1(mix::loudness_range(&st)));
    o.set("short_term_max_lufs", r1(st.iter().copied().reduce(f64::max)));
    m.mix_over(&[all]).json(&mut o);
    o
}

pub fn run(files: &[String]) -> Result<String, String> {
    if files.is_empty() {
        return Err("measure: one or more WAV files".into());
    }
    let mut out = Vec::new();
    for f in files {
        let b = std::fs::read(f).map_err(|e| format!("{f}: {e}"))?;
        let (l, r, sr) = read_stereo(&b).map_err(|e| format!("{f}: {e}"))?;
        let mut o = measure(&l, &r, sr);
        o.set("file", JsonValue::str(f.clone()));
        out.push(JsonValue::Object(o).js_stringified());
    }
    Ok(out.join("\n"))
}
