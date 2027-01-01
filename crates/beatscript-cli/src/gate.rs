//! `beatscript balance`: the generator's balance gate. It prints every genre at several fixed seeds on the latest generator
//! (or `--generator N`), listens to each song whole, and fails when one is outside its genre's targets (djrust's
//! `fx::master_targets`, the table `listen` warns with). A new generator version passes it before it is the default.
//!
//! The mix is judged **before** the auto master, so a weak mix cannot hide behind it; the loudness, the true peak
//! and the room between the two in a full section ([`PEAK_ROOM`]) are judged after it, as heard. It renders 115 songs, so it runs on a machine of one's own (`beatscript balance`, about a minute on 12 cores),
//! and `deploy/deploy.sh` runs it when the generator, the engine or the targets have moved. CI has the fast tests only.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use beatscript_api::generate::{generate_version, genres, GenRequest, GENERATOR_VERSION, VERSIONS};
use djengine::json::{JsonObject, JsonValue};

use crate::listen::{listen, ListenOptions};

/// The seeds every genre is made with. Fixed, so a pass is a fact about the version; 1 to 3 are the ones the targets were set
/// with, the others are not.
pub const SEEDS: [&str; 5] = ["1", "2", "3", "42", "1234"];
/// How far the finished track may be from the targets' loudness, LU.
pub const LUFS_WITHIN: f64 = 1.0;
/// The least room between a full section's loudness and its true peak, dB. The boxes' authored songs have 12 to 14;
/// generator 8 had 7 to 9 in most genres (a distortion on each deck) and was heard as too loud and cut off, at the same
/// -14 LUFS and with no sample over the ceiling, so neither of those checks sees it.
pub const PEAK_ROOM: f64 = 10.0;
/// The sections that are not full: a breakdown's held chords have no peaks to keep.
const THIN: [&str; 4] = ["intro", "buildup", "breakdown", "outro"];

/// One song judged.
#[derive(Clone, Debug)]
pub struct Verdict {
    pub genre: String,
    pub seed: String,
    /// What is outside, with its value: empty is a pass.
    pub outside: Vec<String>,
    pub report: JsonValue,
}

fn at<'a>(v: &'a JsonValue, path: &str) -> Option<&'a JsonValue> {
    path.split('/').try_fold(v, |v, k| v.get(k))
}

/// What of a `listen` answer is outside: the mix's misses, then the master's loudness and true peak.
pub fn judge(report: &JsonValue) -> Vec<String> {
    let mut out: Vec<String> = at(report, "balance/before_auto_master/outside").and_then(JsonValue::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_else(|| vec!["unmeasured".into()]);
    let n = |p: &str| at(report, p).and_then(JsonValue::as_f64);
    let t = crate::listen::balance::Genre { name: None, from: String::new() }.targets();
    match n("master/lufs") {
        Some(l) if (l - t.lufs).abs() <= LUFS_WITHIN => {}
        Some(l) => out.push(format!("loudness {l}")),
        None => out.push("silent".into()),
    }
    if let Some(p) = n("master/true_peak_db").filter(|p| *p > t.true_peak + 0.05) {
        out.push(format!("true_peak {p}"));
    }
    for s in at(report, "sections").and_then(JsonValue::as_array).into_iter().flatten() {
        let name = s.get("name").and_then(JsonValue::as_str).unwrap_or_default();
        let (Some(tp), Some(l)) = (at(s, "true_peak_db").and_then(JsonValue::as_f64), at(s, "lufs").and_then(JsonValue::as_f64)) else { continue };
        let squashed = format!("squashed:{name}");
        if !THIN.contains(&name) && tp - l < PEAK_ROOM && !out.contains(&squashed) {
            out.push(squashed);
        }
    }
    out
}

/// The songs of `version`, judged, in the order of `genres` and `seeds`.
pub fn run(version: u32, genres: &[String], seeds: &[String], jobs: usize) -> Result<Vec<Verdict>, String> {
    let songs: Vec<(&String, &String)> = genres.iter().flat_map(|g| seeds.iter().map(move |s| (g, s))).collect();
    let (next, out) = (AtomicUsize::new(0), Mutex::new(vec![None; songs.len()]));
    std::thread::scope(|sc| {
        for _ in 0..jobs.clamp(1, songs.len().max(1)) {
            sc.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some((genre, seed)) = songs.get(i) else { return };
                let req = GenRequest { genre: (*genre).clone(), seed: (*seed).clone(), ..Default::default() };
                let v = generate_version(version, &req).and_then(|g| {
                    let lo = ListenOptions { parts: false, max_bars: 512, genre: Some((*genre).clone()), ..Default::default() };
                    listen(&g.text, &lo).map_err(|e| e.message)
                });
                out.lock().expect("a listener panicked")[i] = Some(v.map(|report| Verdict { genre: (*genre).clone(), seed: (*seed).clone(), outside: judge(&report), report }).map_err(|e| format!("{genre} {seed}: {e}")));
            });
        }
    });
    out.into_inner().map_err(|e| e.to_string())?.into_iter().map(|v| v.unwrap_or_else(|| Err("a song was not judged".into()))).collect()
}

/// A genre's line: its middle values, and what is outside in how many seeds.
fn row(genre: &str, vs: &[&Verdict]) -> String {
    let mid = |p: &str| -> Option<f64> {
        let mut x: Vec<f64> = vs.iter().filter_map(|v| at(&v.report, p).and_then(JsonValue::as_f64)).collect();
        x.sort_by(f64::total_cmp);
        x.get(x.len() / 2).copied()
    };
    let n = |x: Option<f64>| x.map_or("    -".to_string(), |x| format!("{x:5.1}"));
    let bands = ["sub", "low", "low_mid", "mid", "high_mid", "high"].map(|b| n(mid(&format!("balance/before_auto_master/bands/{b}")))).join(" ");
    let mut what: std::collections::BTreeMap<&str, usize> = Default::default();
    for o in vs.iter().flat_map(|v| &v.outside) {
        *what.entry(o.as_str()).or_default() += 1;
    }
    let words = if what.is_empty() { "ok".to_string() } else { what.iter().map(|(k, c)| format!("{k} ({c}/{})", vs.len())).collect::<Vec<_>>().join(", ") };
    format!("{genre:<10} {bands}  {} {}  {} {}  {words}", n(mid("balance/before_auto_master/bass_to_kick")), n(mid("balance/before_auto_master/largest_step/lu").map(f64::abs)), n(mid("master/lufs")), n(mid("master/true_peak_db")))
}

/// `beatscript balance [--generator N] [--genres a,b] [--seeds 1,2] [--jobs N] [--write DIR] [--json]`: exit 0 when every song
/// is inside, 1 when one is not, 2 when it could not judge.
pub fn main(args: Vec<String>) -> i32 {
    let (mut version, mut gs, mut seeds) = (GENERATOR_VERSION, genres(), SEEDS.map(String::from).to_vec());
    let mut jobs = std::thread::available_parallelism().map_or(4, |n| n.get());
    let (mut write, mut json): (Option<String>, bool) = (None, false);
    let mut it = args.into_iter().skip_while(|a| a == "balance");
    let list = |s: Option<String>| s.map(|s| s.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect::<Vec<_>>()).filter(|v| !v.is_empty());
    while let Some(a) = it.next() {
        let ok = match a.as_str() {
            "--generator" => it.next().and_then(|v| v.parse().ok()).filter(|v| VERSIONS.contains(v)).map(|v| version = v),
            "--genres" => list(it.next()).map(|v| gs = v),
            "--seeds" => list(it.next()).map(|v| seeds = v),
            "--jobs" => it.next().and_then(|v| v.parse().ok()).map(|v| jobs = v),
            "--write" => it.next().map(|v| write = Some(v)),
            "--json" => Some(json = true),
            _ => None,
        };
        if ok.is_none() {
            eprintln!("beatscript balance [--generator N] [--genres a,b] [--seeds 1,2] [--jobs N] [--write DIR (the programs and the answers)] [--json]");
            return 2;
        }
    }
    let vs = match run(version, &gs, &seeds, jobs) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("balance: {e}");
            return 2;
        }
    };
    if let Some(dir) = &write {
        for v in &vs {
            let req = GenRequest { genre: v.genre.clone(), seed: v.seed.clone(), ..Default::default() };
            let text = generate_version(version, &req).map(|g| g.text).unwrap_or_default();
            let base = std::path::Path::new(dir).join(format!("v{version}__{}__{}", v.genre, v.seed));
            let r = std::fs::create_dir_all(dir).and_then(|_| std::fs::write(base.with_extension("beatscript"), text)).and_then(|_| std::fs::write(base.with_extension("json"), v.report.js_stringified()));
            if let Err(e) = r {
                eprintln!("balance: {dir}: {e}");
                return 2;
            }
        }
    }
    let bad: Vec<&Verdict> = vs.iter().filter(|v| !v.outside.is_empty()).collect();
    if json {
        let songs = vs.iter().map(|v| {
            JsonValue::Object(JsonObject::from_pairs([
                ("genre", JsonValue::str(v.genre.clone())),
                ("seed", JsonValue::str(v.seed.clone())),
                ("outside", JsonValue::Array(v.outside.iter().cloned().map(JsonValue::str).collect())),
                ("balance", v.report.get("balance").cloned().unwrap_or(JsonValue::Null)),
            ]))
        });
        let o = JsonObject::from_pairs([("generator", JsonValue::int(i64::from(version))), ("ok", JsonValue::Bool(bad.is_empty())), ("songs", JsonValue::Array(songs.collect()))]);
        println!("{}", JsonValue::Object(o).js_stringified());
    } else {
        println!("gen@{version}, seeds {}: the mix before the auto master (dB against its own level, LU), then the master as heard", seeds.join(" "));
        println!("{:<10}   sub   low  l-mid  mid h-mid  high   b/k  step   LUFS  dBTP  outside", "genre");
        for g in &gs {
            println!("{}", row(g, &vs.iter().filter(|v| &v.genre == g).collect::<Vec<_>>()));
        }
        println!("{}", if bad.is_empty() { format!("ok: {} songs inside their targets", vs.len()) } else { format!("FAIL: {} of {} songs outside their targets", bad.len(), vs.len()) });
    }
    i32::from(!bad.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(outside: &str, lufs: f64, tp: f64) -> JsonValue {
        JsonValue::parse(&format!(r#"{{"master":{{"lufs":{lufs},"true_peak_db":{tp}}},"balance":{{"before_auto_master":{{"outside":[{outside}]}}}}}}"#)).unwrap()
    }

    #[test]
    fn a_song_passes_only_inside_every_target() {
        assert!(judge(&report("", -14.4, -1.2)).is_empty());
        assert_eq!(judge(&report(r#""tone:mid""#, -14.0, -1.0)), ["tone:mid"], "the mix is judged before the master");
        assert_eq!(judge(&report("", -16.0, -0.4)), ["loudness -16", "true_peak -0.4"]);
        let room = |name: &str, tp: f64| {
            let r = format!(r#"{{"master":{{"lufs":-14,"true_peak_db":-1}},"sections":[{{"name":"{name}","lufs":-13,"true_peak_db":{tp}}}],"balance":{{"before_auto_master":{{"outside":[]}}}}}}"#);
            judge(&JsonValue::parse(&r).unwrap())
        };
        assert_eq!(room("drop", -5.0), ["squashed:drop"], "8 dB between the loudness and the peaks");
        assert!(room("drop", -2.0).is_empty() && room("breakdown", -7.0).is_empty());
        assert_eq!(judge(&JsonValue::parse(r#"{"master":{"lufs":-14}}"#).unwrap()), ["unmeasured"], "no answer is not a pass");
    }

    #[test]
    fn every_genre_the_generator_has_has_targets() {
        for g in genres() {
            assert!(djengine::fx::master_targets::genre(&g).is_some(), "{g} has no row in djrust's fx::master_targets");
        }
    }
}
