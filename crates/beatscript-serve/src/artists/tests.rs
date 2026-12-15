//! The artist lane's checks: the grant (only a granted key publishes a program with a generated sample), the receipt and the
//! pin against the program's ace line, the audio step, the pages, and that the language's rule for everyone else is unchanged.

use super::*;
use ed25519_dalek::{Signer, SigningKey};
use sha2::{Digest, Sha256};

pub(crate) mod fixture {
    use super::*;

    pub fn artist_key() -> SigningKey {
        SigningKey::from_bytes(&[11u8; 32])
    }
    pub fn other_artist_key() -> SigningKey {
        SigningKey::from_bytes(&[12u8; 32])
    }
    pub fn stranger() -> SigningKey {
        SigningKey::from_bytes(&[13u8; 32])
    }
    pub fn key_hex(k: &SigningKey) -> String {
        hex::encode(k.verifying_key().as_bytes())
    }
    pub fn uid(k: &SigningKey) -> String {
        format!("ed25519:{}", key_hex(k))
    }

    pub fn config() -> Config {
        serde_json::from_value(json!({"artists": [
            {"slug": "likstatik", "name": "Likstatik", "keys": [uid(&artist_key())], "roles": ["artist"], "about": "Generated takes, made on the desktop booth."},
            {"slug": "second", "name": "Second", "keys": [uid(&other_artist_key())], "roles": ["artist"]},
        ]}))
        .unwrap()
    }

    pub fn grants() -> Grants {
        Grants::from_config(config()).unwrap()
    }

    /// A take: a small, valid WAV (silence) whose bytes depend on `n`, so each test take has its own sha256.
    pub fn wav(n: u8) -> Vec<u8> {
        let frames = 400usize;
        let data = frames * 2;
        let mut v = Vec::new();
        v.extend_from_slice(b"RIFF");
        v.extend_from_slice(&((36 + data) as u32).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&8000u32.to_le_bytes());
        v.extend_from_slice(&16000u32.to_le_bytes());
        v.extend_from_slice(&2u16.to_le_bytes());
        v.extend_from_slice(&16u16.to_le_bytes());
        v.extend_from_slice(b"data");
        v.extend_from_slice(&(data as u32).to_le_bytes());
        v.resize(44 + data, n);
        v
    }

    pub fn sha(b: &[u8]) -> String {
        hex::encode(Sha256::digest(b))
    }

    /// A program whose generated sample is the take, pinned by its sha256: a remix of the program's own section (a source
    /// every version of the language has).
    pub fn program(take_sha: &str) -> String {
        format!("#! beatscript 2\nuse restricted\ntempo 140\nkey am\nsample take from ace remix section two \"dark acid techno, 303 lines, hypnotic\" strength=0.5 seed=2088584737 pin=\"sha256:{take_sha}\"\ndeck A: kick x ~ ~ ~\nsection one 8 bars {{\n  row: clip take\n}}\nsection two 8 bars {{\n  deck A: kick x x x x\n}}\narrange one two\n")
    }

    pub fn canonical(text: &str) -> Compiled {
        compile(text).unwrap_or_else(|e| panic!("the fixture program does not compile: {e:?}"))
    }

    /// The bundle the artist signs for take `audio`: drafted by the server from the program, then completed as a client does.
    pub fn bundle(audio: &[u8], now: i64) -> Bundle {
        let a = Audio { sha256: sha(audio), bytes: audio.len() as u64, mime: "audio/wav".into(), seconds: Some(0.05) };
        let v = draft(&program(&a.sha256), a, "likstatik", "Dark t01", "9e6612e9dd24e81d", 1 << 16).unwrap();
        let mut b: Bundle = serde_json::from_value(v["bundle"].clone()).unwrap();
        b.signed_at = now;
        b.receipt.steps = Some(8);
        b.receipt.shift = Some(1.0);
        b.receipt.measured = Some(Measured { key: Some("A minor".into()), bpm: Some(143.6) });
        b.receipt.round = Some(1);
        b.receipt.take = Some(0);
        b.receipt.take_seed = Some(2088584738);
        b.note = "A cover of a dark acid program, kept at take one.".into();
        b
    }

    pub fn envelope(k: &SigningKey, b: &Bundle) -> Vec<u8> {
        let raw = serde_json::to_vec(b).unwrap();
        envelope_raw(k, &raw)
    }

    pub fn envelope_raw(k: &SigningKey, raw: &[u8]) -> Vec<u8> {
        let mut msg = BUNDLE_DOMAIN.to_vec();
        msg.extend_from_slice(raw);
        let sig = k.sign(&msg);
        serde_json::to_vec(&json!({"v": 1, "key": key_hex(k), "sig": hex::encode(sig.to_bytes()), "bundle": base64::engine::general_purpose::STANDARD.encode(raw)})).unwrap()
    }

    pub fn audio_headers(k: &SigningKey, sha: &str, ts: i64) -> HeaderMap {
        let sig = k.sign(format!("{AUDIO_DOMAIN}\n{sha}\n{ts}").as_bytes());
        let mut h = HeaderMap::new();
        h.insert("x-publish-key", key_hex(k).parse().unwrap());
        h.insert("x-publish-time", ts.to_string().parse().unwrap());
        h.insert("x-publish-sig", hex::encode(sig.to_bytes()).parse().unwrap());
        h
    }
}

use fixture::*;

const NOW: i64 = 1_800_000_000;
const MAX: u64 = 1 << 30;

fn store(dir: &std::path::Path) -> Artists {
    Artists::new(dir.to_path_buf(), grants(), MAX, MAX, 1 << 16, "https://beatscript.app").unwrap()
}

fn code<T>(r: Result<T, Refusal>) -> &'static str {
    r.err().map_or("ok", |e| e.code)
}

fn files(dir: &std::path::Path) -> usize {
    std::fs::read_dir(dir.join("artists")).unwrap().count() + std::fs::read_dir(dir.join("audio")).unwrap().count()
}

// ---------- the grant ----------

#[test]
fn the_grant_is_an_allowlist_of_keys_with_the_artist_role() {
    let g = grants();
    assert_eq!(g.of_key(&artist_key().verifying_key()).map(|a| a.slug.as_str()), Some("likstatik"));
    assert_eq!(g.of_uid(&uid(&artist_key())).map(|a| a.name.as_str()), Some("Likstatik"));
    assert!(g.of_key(&stranger().verifying_key()).is_none());
    // an entry without the role grants nothing and is listed nowhere
    let mut c = config();
    c.artists[1].roles.clear();
    let g = Grants::from_config(c).unwrap();
    assert!(g.of_key(&other_artist_key().verifying_key()).is_none());
    assert!(g.by_slug("second").is_none());
    // a key twice, a bad key, a bad slug: the whole config is refused (the lane stays off)
    let mut c = config();
    c.artists[1].keys = c.artists[0].keys.clone();
    assert!(Grants::from_config(c).unwrap_err().contains("twice"));
    let mut c = config();
    c.artists[0].keys = vec![format!("eip155:0x{}", "1".repeat(40))];
    assert!(Grants::from_config(c).unwrap_err().contains("ed25519"));
    let mut c = config();
    c.artists[0].slug = "Lik Statik".into();
    assert!(Grants::from_config(c).is_err());
}

#[test]
fn with_no_grant_the_lane_is_off() {
    let dir = tempfile::tempdir().unwrap();
    let a = Artists::new(dir.path().to_path_buf(), Grants::default(), MAX, MAX, 1 << 16, "https://beatscript.app").unwrap();
    let audio = wav(1);
    assert!(!a.enabled());
    assert_eq!(code(a.publish(&envelope(&artist_key(), &bundle(&audio, NOW)), NOW)), "not_found");
}

// ---------- publish ----------

#[test]
fn a_stranger_cannot_publish_a_program_with_a_generated_sample() {
    let dir = tempfile::tempdir().unwrap();
    let a = store(dir.path());
    let audio = wav(2);
    let b = bundle(&audio, NOW);
    // a perfectly good signature by a key no grant names
    let r = a.publish(&envelope(&stranger(), &b), NOW);
    assert_eq!(code(r), "not_artist");
    // a stranger who puts the artist's key in the envelope but signs with their own
    let mut env: Value = serde_json::from_slice(&envelope(&stranger(), &b)).unwrap();
    env["key"] = json!(key_hex(&artist_key()));
    assert_eq!(code(a.publish(&serde_json::to_vec(&env).unwrap(), NOW)), "bad_signature");
    // and the audio step, before and after
    assert_eq!(code(a.audio_gate(&sha(&audio), &audio_headers(&stranger(), &sha(&audio), NOW), NOW)), "not_artist");
    assert_eq!(files(dir.path()), 0, "nothing is written for a refusal");
}

#[test]
fn an_artist_publishes_a_take_and_the_page_shows_it() {
    let dir = tempfile::tempdir().unwrap();
    let a = store(dir.path());
    let audio = wav(3);
    let b = bundle(&audio, NOW);
    let (s, v) = a.publish(&envelope(&artist_key(), &b), NOW).unwrap();
    assert_eq!(s, 201, "{v}");
    assert_eq!(v["needs_audio"], true);
    assert_eq!(v["url"], format!("https://beatscript.app/a/likstatik/{}", sha(&audio)));
    // again, the same envelope: 200, nothing new
    assert_eq!(a.publish(&envelope(&artist_key(), &b), NOW).unwrap().0, 200);
    // the audio: a granted key's signed headers, the bundle's exact bytes
    let rec = a.audio_gate(&sha(&audio), &audio_headers(&artist_key(), &sha(&audio), NOW), NOW).unwrap();
    let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
    let (s, _) = rt.block_on(a.put_audio(&rec, Some(audio.len() as u64), Body::from(audio.clone()))).unwrap();
    assert_eq!(s, 201);
    assert_eq!(std::fs::read(a.audio_path(&sha(&audio))).unwrap(), audio);
    // the artist page: the name, the logo, the take with its player, receipt, program text and lineage, and JSON-LD
    let takes = a.takes("likstatik");
    assert_eq!(takes.len(), 1);
    let artist = a.grants().by_slug("likstatik").unwrap().clone();
    let html = page::artist("https://beatscript.app", &artist, &takes);
    for want in ["<h1>Likstatik</h1>", "/a/likstatik/logo.svg", "Dark t01", &format!("/a/likstatik/{}/audio", sha(&audio)), "2088584737", "9e6612e9dd24e81d", "use restricted", "sample take from ace remix section two", "CC0 1.0", "A minor, 143.6 BPM", "needs the desktop booth to be made again"] {
        assert!(html.contains(&beatscript_serve::lineage::page::esc(want)) || html.contains(want), "the artist page lacks {want:?}");
    }
    assert!(!html.contains(" I ") && !html.contains(" my ") && !html.contains(" we "), "the copy reads in no person's voice");
    let ld_text = html.split("<script type=\"application/ld+json\">").nth(1).unwrap().split("</script>").next().unwrap();
    let ld: Value = serde_json::from_str(ld_text).unwrap();
    assert_eq!(ld["@type"], "MusicGroup");
    assert_eq!(ld["name"], "Likstatik");
    let t = &ld["track"][0];
    assert_eq!(t["@type"], "MusicRecording");
    assert_eq!(t["license"], CC0_IRI);
    assert_eq!(t["sha256"], sha(&audio));
    assert_eq!(t["isBasedOn"][0]["identifier"], b.cid);
    assert!(t["isBasedOn"][0]["text"].as_str().unwrap().contains("pin=\"sha256:"));
    assert!(t["additionalProperty"].as_array().unwrap().iter().any(|p| p["name"] == "seed" && p["value"] == "2088584737"));
    // the take's own page, and its program's address
    let tp = page::take("https://beatscript.app", &artist, &takes[0]);
    assert!(tp.contains("<h1>Dark t01</h1>") && tp.contains("the signed record"));
    assert_eq!(a.take_url_of_cid(&b.cid), Some(format!("https://beatscript.app/a/likstatik/{}", sha(&audio))));
    // the data
    let j = a.artist_json(&artist);
    assert_eq!(j["tracks"][0]["receipt"]["seed"], 2088584737u64);
    assert_eq!(j["tracks"][0]["licence"], "cc0");
}

#[test]
fn a_take_whose_audio_is_not_here_is_not_listed() {
    let dir = tempfile::tempdir().unwrap();
    let a = store(dir.path());
    let audio = wav(4);
    let b = bundle(&audio, NOW);
    a.publish(&envelope(&artist_key(), &b), NOW).unwrap();
    assert!(a.takes("likstatik").is_empty());
    assert_eq!(a.take_url_of_cid(&b.cid), None);
}

#[test]
fn the_receipt_must_agree_with_the_ace_line() {
    let dir = tempfile::tempdir().unwrap();
    let a = store(dir.path());
    let audio = wav(5);
    let good = bundle(&audio, NOW);
    let tamper = |f: &dyn Fn(&mut Bundle)| {
        let mut b = good.clone();
        f(&mut b);
        code(a.publish(&envelope(&artist_key(), &b), NOW))
    };
    assert_eq!(tamper(&|b| b.receipt.seed = 1), "receipt_mismatch");
    assert_eq!(tamper(&|b| b.receipt.caption = Some("bright happy house".into())), "receipt_mismatch");
    assert_eq!(tamper(&|b| b.receipt.strength = Some(0.9)), "receipt_mismatch");
    assert_eq!(tamper(&|b| b.receipt.strength = None), "receipt_mismatch");
    assert_eq!(tamper(&|b| b.receipt.mode = "repaint".into()), "receipt_mismatch");
    assert_eq!(tamper(&|b| b.receipt.source = Some(json!({"program": "z4EBG9j37QBGtpgBbGG2nLFDQ3nvwq1FdePDEjcZDiSLtHVbRVy"}))), "receipt_mismatch");
    assert_eq!(tamper(&|b| b.receipt.request = "0".repeat(64)), "receipt_mismatch");
    assert_eq!(tamper(&|b| b.receipt.sample = "other".into()), "receipt_mismatch");
    // the kept take's seed follows from the line (takes=1: round 1 take 0 is seed + 1)
    assert_eq!(tamper(&|b| { b.receipt.round = Some(1); b.receipt.take_seed = Some(2088584737); }), "receipt_mismatch");
    assert_eq!(tamper(&|b| b.receipt.take = Some(1)), "receipt_mismatch");
    // what the worker used where the line says nothing: in range
    assert_eq!(tamper(&|b| b.receipt.steps = Some(0)), "bad_receipt");
    assert_eq!(tamper(&|b| b.receipt.voice = Some("choir".into())), "bad_receipt");
    assert_eq!(tamper(&|b| b.receipt.model_rev = String::new()), "bad_receipt");
    // a receipt field the format does not have is refused, not ignored
    let mut v = serde_json::to_value(&good).unwrap();
    v["receipt"]["licence"] = json!("cc0");
    assert_eq!(code(a.publish(&envelope_raw(&artist_key(), &serde_json::to_vec(&v).unwrap()), NOW)), "bad_bundle");
    // the signed bytes changed after signing: the signature no longer verifies
    let raw = serde_json::to_vec(&good).unwrap();
    let mut env: Value = serde_json::from_slice(&envelope_raw(&artist_key(), &raw)).unwrap();
    let forged = String::from_utf8(raw).unwrap().replace("2088584737", "2088584738");
    env["bundle"] = json!(base64::engine::general_purpose::STANDARD.encode(forged.as_bytes()));
    assert_eq!(code(a.publish(&serde_json::to_vec(&env).unwrap(), NOW)), "bad_signature");
    assert_eq!(files(dir.path()), 0);
    // and the untampered one passes
    assert_eq!(a.publish(&envelope(&artist_key(), &good), NOW).unwrap().0, 201);
}

#[test]
fn the_audio_must_be_the_file_the_line_pins() {
    let dir = tempfile::tempdir().unwrap();
    let a = store(dir.path());
    let audio = wav(6);
    // the bundle says other audio than the line pins
    let mut b = bundle(&audio, NOW);
    let other = wav(7);
    b.audio.sha256 = sha(&other);
    assert_eq!(code(a.publish(&envelope(&artist_key(), &b), NOW)), "pin_mismatch");
    // the right bundle, then bytes that do not hash to it: refused, nothing kept
    let b = bundle(&audio, NOW);
    a.publish(&envelope(&artist_key(), &b), NOW).unwrap();
    let rec = a.audio_gate(&sha(&audio), &audio_headers(&artist_key(), &sha(&audio), NOW), NOW).unwrap();
    let mut wrong = audio.clone();
    let last = wrong.len() - 1;
    wrong[last] ^= 1;
    let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
    assert_eq!(code(rt.block_on(a.put_audio(&rec, Some(wrong.len() as u64), Body::from(wrong)))), "sha_mismatch");
    assert!(!a.has_audio(&sha(&audio)));
    // the wrong length is refused before a byte is read
    assert_eq!(code(rt.block_on(a.put_audio(&rec, Some(3), Body::from(audio.clone())))), "bad_length");
    // another artist cannot put the bytes of this artist's take
    assert_eq!(code(a.audio_gate(&sha(&audio), &audio_headers(&other_artist_key(), &sha(&audio), NOW), NOW)), "wrong_artist");
    // stale headers
    assert_eq!(code(a.audio_gate(&sha(&audio), &audio_headers(&artist_key(), &sha(&audio), NOW - 3600), NOW)), "stale_signature");
}

#[test]
fn the_bundle_is_the_artists_own_canonical_cc0_ace_program() {
    let dir = tempfile::tempdir().unwrap();
    let a = store(dir.path());
    let audio = wav(8);
    let good = bundle(&audio, NOW);
    let try_ = |b: &Bundle, k: &SigningKey| code(a.publish(&envelope(k, b), NOW));
    // a granted key publishes only as its own artist
    let mut b = good.clone();
    b.artist = "second".into();
    assert_eq!(try_(&b, &artist_key()), "wrong_artist");
    // CC0 only
    let mut b = good.clone();
    b.licence = "cc-by-4.0".into();
    assert_eq!(try_(&b, &artist_key()), "licence_refused");
    // canonical text only, and the CID it is
    let mut b = good.clone();
    b.program = b.program.replace("tempo 140\n", "tempo 140\n\n");
    assert_eq!(try_(&b, &artist_key()), "not_canonical");
    let mut b = good.clone();
    b.cid = djlive::compile::program_cid("tempo 120\ndeck A: kick x ~ x ~\n");
    assert_eq!(try_(&b, &artist_key()), "cid_mismatch");
    // a program with no generated sample goes the ordinary way
    let plain = canonical("#! beatscript 2\ntempo 120\ndeck A: kick x ~ x ~\n");
    let mut b = good.clone();
    b.program = plain.canonical.clone();
    b.cid = plain.cid.clone();
    assert_eq!(try_(&b, &artist_key()), "no_ace");
    // a program that does not check
    let mut b = good.clone();
    b.program = "tempo 140\ndeck A: kik x\n".into();
    assert_eq!(try_(&b, &artist_key()), "bad_program");
    // old or early signatures
    let mut b = good.clone();
    b.signed_at = NOW - 3600;
    assert_eq!(try_(&b, &artist_key()), "stale_signature");
    assert_eq!(files(dir.path()), 0);
}

#[test]
fn a_source_the_site_holds_as_not_cc0_is_refused() {
    let src = "z4EBG9j37QBGtpgBbGG2nLFDQ3nvwq1FdePDEjcZDiSLtHVbRVy";
    let held: LicenceOf = Arc::new(move |cid: &str| match cid {
        c if c == src => "nfd".into(),
        "z4EBG9jcc0cc0cc0cc0cc0cc0cc0cc0cc0cc0cc0cc0cc0cc0cc0" => "cc0".into(),
        _ => "unknown".into(),
    });
    let r = |s: Option<Value>| Receipt { source: s, ..Receipt::default() };
    assert_eq!(code(source_gate(&r(Some(json!({"program": src}))), &held)), "source_licence");
    assert_eq!(source_gate(&r(Some(json!({"program": "z4EBG9jcc0cc0cc0cc0cc0cc0cc0cc0cc0cc0cc0cc0cc0cc0cc0"}))), &held).unwrap(), "cc0");
    assert_eq!(source_gate(&r(Some(json!({"program": "z4EBG9jNotHeldNotHeldNotHeldNotHeldNotHeld"}))), &held).unwrap(), "unheld");
    assert_eq!(source_gate(&r(Some(json!({"section": "two"}))), &held).unwrap(), "none");
    assert_eq!(source_gate(&r(None), &held).unwrap(), "none");
    // through publish: a take of the program's own section records none
    let dir = tempfile::tempdir().unwrap();
    let a = store(dir.path());
    a.set_licence_of(held);
    let audio = wav(9);
    assert_eq!(a.publish(&envelope(&artist_key(), &bundle(&audio, NOW)), NOW).unwrap().0, 201);
    assert_eq!(a.record(&sha(&audio)).unwrap().source_licence, "none");
}

// ---------- the rule for everyone else ----------

#[test]
fn a_generated_sample_still_makes_a_program_private_and_unstorable() {
    let audio = wav(10);
    let text = program(&sha(&audio));
    // the share path's own checker: restricted, so the storage gate refuses it, as before
    let rep = crate::store::check(&text);
    assert_eq!(rep["ok"], true, "{rep}");
    assert_eq!(rep["restricted"], true);
    // without `use restricted` it does not check at all
    let rep = crate::store::check(&text.replace("use restricted\n", ""));
    assert_eq!(rep["ok"], false);
    assert!(rep.to_string().contains("use restricted"));
}

#[test]
fn programs_keep_their_cids() {
    // a program from before generated samples, and one with one: the CIDs the language gave them before this lane
    let old = "tempo 128\nkey am\ndeck A: kick x ~ x ~\n";
    assert_eq!(djlive::compile::program_cid(old), PINNED_OLD_CID);
    let c = canonical(&program(&"0".repeat(64)));
    assert_eq!(c.cid, PINNED_ACE_CID, "the fixture ace program's CID moved");
    assert_eq!(djlive::compile::program_cid(&c.canonical), c.cid);
}

/// `tempo 128\nkey am\ndeck A: kick x ~ x ~\n` (BeatScript 1).
const PINNED_OLD_CID: &str = "z4EBG9j3uDc9zsz4cc554ZT6RsKSfDmr5rF16A8MLNvULvev1ei";
/// [`fixture::program`] with the take pinned at sha256:000…0.
const PINNED_ACE_CID: &str = "z4EBG9jGieigM65yBaVgz8XKmMWhK4a8z7WsSz8AH7c7cNVcUpe";

// ---------- draft ----------

#[test]
fn draft_reads_the_receipt_off_the_line() {
    let audio = wav(11);
    let a = Audio { sha256: sha(&audio), bytes: audio.len() as u64, mime: "audio/wav".into(), seconds: None };
    let v = draft(&program(&a.sha256), a.clone(), "likstatik", "t", "rev1", 1 << 16).unwrap();
    let r = &v["bundle"]["receipt"];
    assert_eq!(r["sample"], "take");
    assert_eq!(r["mode"], "remix");
    assert_eq!(r["seed"], 2088584737u64);
    assert_eq!(r["strength"], 0.5);
    assert_eq!(r["caption"], "dark acid techno, 303 lines, hypnotic");
    assert_eq!(r["source"], json!({"section": "two"}));
    assert_eq!(r["request"].as_str().unwrap().len(), 64);
    assert_eq!(v["bundle"]["licence"], "cc0");
    // a take no line pins
    let other = Audio { sha256: "f".repeat(64), ..a };
    assert_eq!(code(draft(&program(&sha(&audio)), other, "likstatik", "t", "rev1", 1 << 16)), "pin_mismatch");
}

// ---------- the full call (program source, crop, steps, shift, voice, gate) ----------

/// The full call: a remix of a stored program (the public example CID), with every param the line can say.
fn full_call(take_sha: &str) -> String {
    format!("#! beatscript 2\nuse restricted\ntempo 140\nkey am\nsample dark from ace remix program z4EBG9j37QBGtpgBbGG2nLFDQ3nvwq1FdePDEjcZDiSLtHVbRVy \"dark acid techno, minor key, 303 acid lines, four-to-the-floor, driving, hypnotic, 140 bpm, A minor\" crop=0..420 gate=key+tempo seed=2088584737 shift=1 steps=8 strength=0.5 voice=none pin=\"sha256:{take_sha}\"\nsection cover 105 bars {{\n  row: clip dark\n}}\narrange cover\n")
}

#[test]
fn the_full_call_is_read_off_the_line_and_held_to_it() {
    let dir = tempfile::tempdir().unwrap();
    let a = store(dir.path());
    let audio = wav(13);
    let au = Audio { sha256: sha(&audio), bytes: audio.len() as u64, mime: "audio/wav".into(), seconds: Some(180.0) };
    let v = draft(&full_call(&au.sha256), au, "likstatik", "Dark cover", "9e6612e9dd24e81d", 1 << 16).unwrap();
    let r = &v["bundle"]["receipt"];
    assert_eq!(r["source"], json!({"program": "z4EBG9j37QBGtpgBbGG2nLFDQ3nvwq1FdePDEjcZDiSLtHVbRVy"}));
    assert_eq!(r["crop"], json!([0, 420]));
    assert_eq!(r["steps"], 8);
    assert_eq!(r["shift"], 1.0);
    assert_eq!(r["voice"], "none");
    assert_eq!(r["gate"], "key+tempo");
    let mut good: Bundle = serde_json::from_value(v["bundle"].clone()).unwrap();
    good.signed_at = NOW;
    good.receipt.round = Some(0);
    good.receipt.take = Some(0);
    good.receipt.take_seed = Some(2088584737);
    // a source the site does not hold rests on the artist's declaration
    let (s, ans) = a.publish(&envelope(&artist_key(), &good), NOW).unwrap();
    assert_eq!(s, 201, "{ans}");
    let tamper = |f: &dyn Fn(&mut Bundle)| {
        let mut b = good.clone();
        b.signed_at = NOW + 1;
        f(&mut b);
        code(a.publish(&envelope(&artist_key(), &b), NOW))
    };
    assert_eq!(tamper(&|b| b.receipt.crop = Some([0, 400])), "receipt_mismatch");
    assert_eq!(tamper(&|b| b.receipt.steps = Some(50)), "receipt_mismatch");
    assert_eq!(tamper(&|b| b.receipt.shift = Some(3.0)), "receipt_mismatch");
    assert_eq!(tamper(&|b| b.receipt.voice = Some("female".into())), "receipt_mismatch");
    assert_eq!(tamper(&|b| b.receipt.gate = Some("key".into())), "receipt_mismatch");
    assert_eq!(tamper(&|b| b.receipt.gate = None), "receipt_mismatch");
    assert_eq!(tamper(&|b| b.receipt.source = Some(json!({"section": "cover"}))), "receipt_mismatch");
    // the program still says `use restricted` and the share path still refuses to store it
    let rep = crate::store::check(&full_call(&sha(&audio)));
    assert_eq!(rep["restricted"], true, "{rep}");
}
