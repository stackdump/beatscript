//! The publish path's checks: the licence worked out again from the lineage, the one key, the audio step.

use super::*;
use ed25519_dalek::{Signer, SigningKey};

/// What the tests (and the route sweep in main.rs) publish with.
pub(crate) mod fixture {
    use super::*;

    pub const PROGRAM: &str = "tempo 128\nkey am\ndeck A: kick x ~ x ~\n";

    pub fn publisher() -> SigningKey {
        SigningKey::from_bytes(&[7u8; 32])
    }
    pub fn intruder() -> SigningKey {
        SigningKey::from_bytes(&[9u8; 32])
    }
    pub fn key_hex(k: &SigningKey) -> String {
        hex::encode(k.verifying_key().as_bytes())
    }

    /// A small, valid WAV file (silence).
    pub fn wav(frames: usize) -> Vec<u8> {
        let data = frames * 2;
        let mut v = Vec::new();
        v.extend_from_slice(b"RIFF");
        v.extend_from_slice(&((36 + data) as u32).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes()); // PCM
        v.extend_from_slice(&1u16.to_le_bytes()); // mono
        v.extend_from_slice(&8000u32.to_le_bytes());
        v.extend_from_slice(&16000u32.to_le_bytes());
        v.extend_from_slice(&2u16.to_le_bytes());
        v.extend_from_slice(&16u16.to_le_bytes());
        v.extend_from_slice(b"data");
        v.extend_from_slice(&(data as u32).to_le_bytes());
        v.resize(44 + data, 0);
        v
    }

    pub fn sha(b: &[u8]) -> String {
        hex::encode(Sha256::digest(b))
    }

    fn lic(state: &str, why: &str) -> Option<Licence> {
        Some(Licence { state: state.into(), why: why.into(), ..Default::default() })
    }

    fn node(id: &str, layer: &str, kind: &str, state: &str, why: &str) -> Node {
        Node { id: id.into(), layer: layer.into(), kind: kind.into(), label: kind.into(), private: false, variety: None, licence: lic(state, why), details: Default::default() }
    }

    fn edge(from: &str, to: &str, kind: &str, mw: Value) -> Edge {
        Edge { from: from.into(), to: to.into(), kind: kind.into(), made_with: mw.as_object().cloned().unwrap_or_default(), contributes: vec![] }
    }

    pub fn leaf_cid() -> String {
        djlive::compile::program_cid(PROGRAM)
    }

    /// Pipeline B's shape: an ACE prompt root, a take, its split stems, a BeatScript cut (the leaf). All clean: cc0.
    pub fn clean_tree(audio: &[u8], now: i64) -> Bundle {
        let ace = format!("ace:{}", "a".repeat(64));
        let take = format!("sha256:{}", "b".repeat(64));
        let stems = format!("sha256:{}", "c".repeat(64));
        let leaf = format!("cid:{}", leaf_cid());
        let mut root = node(&ace, "root", "ace-prompt", "cc0", "a prompt alone, no third-party audio");
        root.details.insert("prompt".into(), json!("dusty breakbeat, warm rhodes"));
        root.details.insert("model".into(), json!("ace-step-v1-3.5b"));
        root.details.insert("seed".into(), json!(1004));
        root.details.insert("mode".into(), json!("text2music"));
        Bundle {
            v: 1,
            signed_at: now,
            title: "night market".into(),
            leaf: leaf.clone(),
            audio: Audio { sha256: sha(audio), bytes: audio.len() as u64, mime: "audio/wav".into(), seconds: Some(0.1) },
            licence: Licence { state: "cc0".into(), why: "a clean generation".into(), id: Some("CC0-1.0".into()), ..Default::default() },
            lineage: Lineage {
                nodes: vec![
                    root,
                    node(&take, "stem", "take", "cc0", "an ACE take from a prompt alone"),
                    node(&stems, "stem", "split", "cc0", "split of our own take"),
                    node(&leaf, "leaf", "cut", "cc0", "the root crossed with its own stems"),
                ],
                edges: vec![
                    edge(&ace, &take, "take", json!({"tool": "ace-step", "model": "ace-step-v1-3.5b", "seed": 1004})),
                    edge(&take, &stems, "split", json!({"tool": "demucs-rs"})),
                    edge(&stems, &leaf, "cut", json!({"template": "acid"})),
                ],
            },
            notes: vec![Note { node: leaf, verdict: "star".into(), reason: "the drop lands".into() }],
            collection: Some(Collection { name: "night-sets".into(), title: Some("Night sets".into()), note: Some("first light".into()) }),
            programs: vec![],
            tree: "night-market-850ab0e0".into(),
            author: "Likstatik".into(),
        }
    }

    /// The same, crossed with a third-party sample: nfd.
    pub fn nfd(audio: &[u8], now: i64) -> Bundle {
        let mut b = clean_tree(audio, now);
        let sample = format!("sha256:{}", "d".repeat(64));
        b.lineage.nodes.push(node(&sample, "stem", "sample", "nfd", "a sample from a commercial record, no licence held"));
        let leaf = b.leaf.clone();
        b.lineage.edges.push(edge(&sample, &leaf, "graft", json!({"tool": "booth"})));
        b
    }

    pub fn envelope(k: &SigningKey, b: &Bundle) -> Vec<u8> {
        let raw = serde_json::to_vec(b).unwrap();
        let mut msg = BUNDLE_DOMAIN.to_vec();
        msg.extend_from_slice(&raw);
        let sig = k.sign(&msg);
        serde_json::to_vec(&json!({"v": 1, "key": key_hex(k), "sig": hex::encode(sig.to_bytes()), "bundle": base64::engine::general_purpose::STANDARD.encode(&raw)})).unwrap()
    }

    pub fn audio_headers(k: &SigningKey, sha: &str, ts: i64) -> Vec<(String, String)> {
        let sig = k.sign(format!("{AUDIO_DOMAIN}\n{sha}\n{ts}").as_bytes());
        vec![("x-publish-key".into(), key_hex(k)), ("x-publish-time".into(), ts.to_string()), ("x-publish-sig".into(), hex::encode(sig.to_bytes()))]
    }
}

use fixture::*;

const MAX: u64 = 1 << 30;
const NOW: i64 = 1_800_000_000;

fn code(r: Result<Effective, Refusal>) -> &'static str {
    r.err().map_or("ok", |e| e.code)
}

#[test]
fn a_clean_tree_is_cc0_worked_out_from_its_lineage() {
    let a = wav(100);
    let e = check_bundle(&clean_tree(&a, NOW), MAX).unwrap();
    assert_eq!((e.state.as_str(), e.ancestors), ("cc0", 3));
}

#[test]
fn an_nfd_ancestor_is_refused_and_named() {
    let a = wav(100);
    let mut b = nfd(&a, NOW);
    let err = check_bundle(&b, MAX).unwrap_err();
    assert_eq!((err.status, err.code), (422, "licence_refused"));
    assert!(err.message.contains("nfd") && err.message.contains(&format!("sha256:{}", "d".repeat(64))), "{}", err.message);
    // the client lying about it changes nothing: the lineage decides
    b.licence.state = "cc0".into();
    assert_eq!(code(check_bundle(&b, MAX)), "licence_refused");
    b.licence.state = "nfd".into();
    assert_eq!(code(check_bundle(&b, MAX)), "licence_refused");
}

#[test]
fn unknown_is_refused_a_missing_licence_or_a_missing_parent() {
    let a = wav(100);
    let mut b = clean_tree(&a, NOW);
    b.lineage.nodes[1].licence = None; // the take records no licence: unknown
    assert_eq!(code(check_bundle(&b, MAX)), "licence_refused");
    let mut b = clean_tree(&a, NOW);
    b.lineage.nodes[1].licence.as_mut().unwrap().state = "unknown".into();
    assert_eq!(code(check_bundle(&b, MAX)), "licence_refused");
    // an edge from a parent the bundle does not describe
    let mut b = clean_tree(&a, NOW);
    b.lineage.edges.push(Edge { from: format!("sha256:{}", "e".repeat(64)), to: b.leaf.clone(), kind: "graft".into(), made_with: Default::default(), contributes: vec![] });
    assert_eq!(code(check_bundle(&b, MAX)), "licence_refused");
    // a state that is not one of the four
    let mut b = clean_tree(&a, NOW);
    b.lineage.nodes[0].licence.as_mut().unwrap().state = "public".into();
    assert_eq!(code(check_bundle(&b, MAX)), "bad_licence");
}

#[test]
fn licensed_needs_the_licence_recorded_and_the_claim_must_agree() {
    let a = wav(100);
    let mut b = clean_tree(&a, NOW);
    b.lineage.nodes[1].licence.as_mut().unwrap().state = "licensed".into();
    // the bundle still claims cc0
    assert_eq!(code(check_bundle(&b, MAX)), "licence_unrecorded");
    b.lineage.nodes[1].licence.as_mut().unwrap().id = Some("CC-BY-4.0 (sample pack, receipt 2026-12-01)".into());
    assert_eq!(code(check_bundle(&b, MAX)), "licence_mismatch");
    b.licence.state = "licensed".into();
    b.licence.id = None;
    assert_eq!(code(check_bundle(&b, MAX)), "licence_unrecorded");
    b.licence.id = Some("CC-BY-4.0".into());
    let e = check_bundle(&b, MAX).unwrap();
    assert_eq!(e.state, "licensed");
    assert_eq!(e.licences, vec!["CC-BY-4.0 (sample pack, receipt 2026-12-01)".to_string()]);
}

#[test]
fn private_ancestors_carry_nothing_but_their_licence() {
    let a = wav(100);
    let mut b = clean_tree(&a, NOW);
    // make the take private: opaque id, no label, nothing about how it was made
    let old = b.lineage.nodes[1].id.clone();
    let new = format!("private:{}", "1".repeat(16));
    for e in &mut b.lineage.edges {
        if e.from == old {
            e.from = new.clone();
        }
        if e.to == old {
            e.to = new.clone();
        }
    }
    b.lineage.nodes[1].id = new.clone();
    b.lineage.nodes[1].private = true;
    assert_eq!(code(check_bundle(&b, MAX)), "private_leak", "a label is a leak");
    b.lineage.nodes[1].label.clear();
    assert_eq!(code(check_bundle(&b, MAX)), "private_leak", "how it was made (the edge into it) is a leak");
    b.lineage.edges[0].made_with.clear();
    assert_eq!(code(check_bundle(&b, MAX)), "ok");
    // a private id on a node not marked private, or the reverse
    b.lineage.nodes[1].private = false;
    assert_eq!(code(check_bundle(&b, MAX)), "bad_lineage");
    // its licence still counts
    b.lineage.nodes[1].private = true;
    b.lineage.nodes[1].licence.as_mut().unwrap().state = "nfd".into();
    assert_eq!(code(check_bundle(&b, MAX)), "licence_refused");
}

#[test]
fn the_lineage_is_exactly_the_leafs_ancestry() {
    let a = wav(100);
    let mut b = clean_tree(&a, NOW);
    b.lineage.nodes.push(Node { id: format!("sha256:{}", "f".repeat(64)), layer: "stem".into(), kind: "take".into(), label: "a sibling".into(), private: false, variety: None, licence: None, details: Default::default() });
    assert_eq!(code(check_bundle(&b, MAX)), "bad_lineage");
    let mut b = clean_tree(&a, NOW);
    b.leaf = format!("sha256:{}", "9".repeat(64));
    assert_eq!(code(check_bundle(&b, MAX)), "bad_lineage");
    let mut b = clean_tree(&a, NOW);
    b.notes[0].node = format!("ace:{}", "0".repeat(64));
    assert_eq!(code(check_bundle(&b, MAX)), "bad_note");
    let mut b = clean_tree(&a, NOW);
    b.collection.as_mut().unwrap().name = leaf_cid();
    assert_eq!(code(check_bundle(&b, MAX)), "bad_collection", "a collection is never named like a CID");
}

#[test]
fn only_the_publishers_key_opens_an_envelope() {
    let a = wav(100);
    let b = clean_tree(&a, NOW);
    let pk = publisher().verifying_key();
    let env: Envelope = serde_json::from_slice(&envelope(&publisher(), &b)).unwrap();
    assert!(open_envelope(&pk, &env).is_ok());
    // another key that signs perfectly well
    let other: Envelope = serde_json::from_slice(&envelope(&intruder(), &b)).unwrap();
    assert_eq!(open_envelope(&pk, &other).unwrap_err().code, "not_publisher");
    // the publisher's key named, but the intruder's signature
    let mut forged = other.clone();
    forged.key = key_hex(&publisher());
    assert_eq!(open_envelope(&pk, &forged).unwrap_err().code, "bad_signature");
    // a byte of the bundle changed after signing
    let mut raw = base64::engine::general_purpose::STANDARD.decode(&env.bundle).unwrap();
    let i = raw.iter().position(|c| *c == b'n').unwrap();
    raw[i] = b'N';
    let mut tampered = env.clone();
    tampered.bundle = base64::engine::general_purpose::STANDARD.encode(&raw);
    assert_eq!(open_envelope(&pk, &tampered).unwrap_err().code, "bad_signature");
}

fn tracks(dir: &Path, key: Option<&SigningKey>) -> Tracks {
    Tracks::new(dir.to_path_buf(), key.map(|k| k.verifying_key()), 1 << 20, 1 << 22, "https://beatscript.test").unwrap()
}

fn files_under(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(files_under(&p));
        } else {
            out.push(p);
        }
    }
    out
}

fn no_program(_: &str, _: &str) -> Result<bool, String> {
    Ok(false)
}

#[tokio::test]
async fn end_to_end_on_the_store_nfd_refused_clean_published() {
    let d = tempfile::tempdir().unwrap();
    let t = tracks(d.path(), Some(&publisher()));
    let a = wav(4000);
    let sha = sha(&a);
    // nfd: refused, and nothing is written
    let e = t.publish(&envelope(&publisher(), &nfd(&a, NOW)), NOW, &no_program).unwrap_err();
    assert_eq!(e.code, "licence_refused");
    assert!(files_under(d.path()).is_empty(), "{:?}", files_under(d.path()));
    // audio with no accepted bundle: refused before a byte is read
    let h: HeaderMap = audio_headers(&publisher(), &sha, NOW).into_iter().map(|(k, v)| (k.parse().unwrap(), v.parse().unwrap())).collect();
    assert_eq!(t.audio_gate(&sha, &h, NOW).unwrap_err().code, "no_bundle");
    // a stale signature
    assert_eq!(t.publish(&envelope(&publisher(), &clean_tree(&a, NOW - 3600)), NOW, &no_program).unwrap_err().code, "stale_signature");
    // the clean bundle
    let (s, v) = t.publish(&envelope(&publisher(), &clean_tree(&a, NOW)), NOW, &no_program).unwrap();
    assert_eq!((s, v["needs_audio"].as_bool(), v["licence"].as_str()), (201, Some(true), Some("cc0")));
    // the same bundle again: unchanged
    assert_eq!(t.publish(&envelope(&publisher(), &clean_tree(&a, NOW)), NOW, &no_program).unwrap().0, 200);
    // the intruder's audio headers, even for a sha256 an accepted bundle names
    let hi: HeaderMap = audio_headers(&intruder(), &sha, NOW).into_iter().map(|(k, v)| (k.parse().unwrap(), v.parse().unwrap())).collect();
    assert_eq!(t.audio_gate(&sha, &hi, NOW).unwrap_err().code, "not_publisher");
    let rec = t.audio_gate(&sha, &h, NOW).unwrap();
    // other bytes under this sha256: refused, nothing kept
    let mut other = a.clone();
    other[100] = 1;
    assert_eq!(t.put_audio(&rec, Some(other.len() as u64), Body::from(other)).await.unwrap_err().code, "sha_mismatch");
    // not audio at all, at the right length
    let junk = vec![b'x'; a.len()];
    assert_eq!(t.put_audio(&rec, Some(junk.len() as u64), Body::from(junk)).await.unwrap_err().code, "bad_audio");
    assert_eq!(t.put_audio(&rec, Some(10), Body::from(a.clone())).await.unwrap_err().code, "bad_length");
    assert!(!t.has_audio(&sha));
    // the real bytes
    let (s, _) = t.put_audio(&rec, Some(a.len() as u64), Body::from(a.clone())).await.unwrap();
    assert_eq!(s, 201);
    assert_eq!(std::fs::read(t.audio_path(&sha)).unwrap(), a);
    let audio_files: Vec<PathBuf> = files_under(d.path()).into_iter().filter(|p| std::fs::read(p).is_ok_and(|b| looks_like_audio(&b))).collect();
    assert_eq!(audio_files, vec![t.audio_path(&sha)]);
    // the page and the collection
    let r = t.record(&sha).unwrap();
    let html = page::track("https://beatscript.test", &r);
    assert!(html.contains("<audio controls preload=\"none\" src=\"/t/"), "{html}");
    assert!(html.contains("dusty breakbeat, warm rhodes") && html.contains("ace-step-v1-3.5b") && html.contains("1004"), "the ACE root shows prompt, model and seed");
    assert!(html.contains(&format!("/p/{}", leaf_cid())), "a BeatScript node links to /p/<CID>");
    assert!(html.contains("CC0 1.0") && html.contains("the drop lands"));
    let col = t.collection("night-sets").unwrap();
    assert_eq!(col.tracks, vec![sha.clone()]);
    let album = page::album_text(&col, &[r]).unwrap();
    assert!(album.starts_with("album \"Night sets\" by \"Likstatik\" {") && album.contains(&format!("play {} \"night market\"", leaf_cid())), "{album}");
}

#[tokio::test]
async fn a_private_step_is_shown_as_one() {
    let d = tempfile::tempdir().unwrap();
    let t = tracks(d.path(), Some(&publisher()));
    let a = wav(100);
    let mut b = clean_tree(&a, NOW);
    let old = b.lineage.nodes[1].id.clone();
    let new = format!("private:{}", "1".repeat(16));
    for e in &mut b.lineage.edges {
        if e.from == old {
            e.from = new.clone();
        }
        if e.to == old {
            e.to = new.clone();
            e.made_with.clear();
        }
    }
    let n = &mut b.lineage.nodes[1];
    (n.id, n.private, n.label) = (new, true, String::new());
    t.publish(&envelope(&publisher(), &b), NOW, &no_program).unwrap();
    let html = page::track("https://beatscript.test", &t.record(&sha(&a)).unwrap());
    assert!(html.contains("private step"));
    assert!(!html.contains(&"b".repeat(64)), "the private node's real id is nowhere");
}

#[test]
fn publishing_is_off_without_a_key() {
    let d = tempfile::tempdir().unwrap();
    let t = tracks(d.path(), None);
    let a = wav(100);
    assert_eq!(t.publish(&envelope(&publisher(), &clean_tree(&a, NOW)), NOW, &no_program).unwrap_err().status, 404);
}

#[test]
fn rfc8032_test_vector_1_verifies() {
    // RFC 8032 7.1 TEST 1: the client's pure-Python signer is checked against the same vector (djtools track/ed25519.py)
    let sk = SigningKey::from_bytes(&hex::decode("9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60").unwrap().try_into().unwrap());
    assert_eq!(key_hex(&sk), "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a");
    let sig = sk.sign(b"");
    assert_eq!(hex::encode(sig.to_bytes()), "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e065224901555fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b");
}
