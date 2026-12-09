//! The publish path's checks: the licence from the server's own stored lineage (never the bundle), cc0 only, the one key,
//! the audio step.

use super::*;
use ed25519_dalek::{Signer, SigningKey};

/// What the tests (and the route sweep in main.rs) publish with.
pub(crate) mod fixture {
    use super::*;

    pub const PROGRAM: &str = "tempo 128\nkey am\ndeck A: kick x ~ x ~\n";
    /// A leaf crossed with a third-party sample (its stored lineage makes it nfd).
    pub const PROGRAM_NFD: &str = "tempo 128\nkey am\ndeck A: kick x ~ x x\n";
    /// A leaf built on licensed third-party audio.
    pub const PROGRAM_LICENSED: &str = "tempo 128\nkey am\ndeck A: kick x x ~ x\n";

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

    fn node(id: &str, layer: &str, kind: &str) -> Node {
        Node { id: id.into(), layer: layer.into(), kind: kind.into(), label: kind.into(), private: false, variety: None, details: Default::default() }
    }

    fn edge(from: &str, to: &str, kind: &str, mw: Value) -> Edge {
        Edge { from: from.into(), to: to.into(), kind: kind.into(), made_with: mw.as_object().cloned().unwrap_or_default(), contributes: vec![] }
    }

    pub fn leaf_cid() -> String {
        djlive::compile::program_cid(PROGRAM)
    }

    /// Stands in for the server's stored lineage: what its effective-licence function says of each stored program. A
    /// program it does not hold is `unknown`, as the server's own is.
    pub fn stored_lineage() -> LicenceOf {
        let (clean, nfd, licensed) = (leaf_cid(), djlive::compile::program_cid(PROGRAM_NFD), djlive::compile::program_cid(PROGRAM_LICENSED));
        Arc::new(move |cid: &str| {
            let e = |state: &str, set_by: String, why: &str, ids: &[&str]| EffectiveRec { state: state.into(), set_by, why: why.into(), licences: ids.iter().map(|s| s.to_string()).collect() };
            if cid == clean {
                e("cc0", format!("cid:{cid}"), "every ancestor is a clean generation", &[])
            } else if cid == nfd {
                e("nfd", format!("sha256:{}", "d".repeat(64)), "a sample from a commercial record, no licence held", &[])
            } else if cid == licensed {
                e("licensed", format!("sha256:{}", "e".repeat(64)), "a sample pack bought with a licence", &["CC-BY-4.0"])
            } else {
                e("unknown", format!("cid:{cid}"), "this site does not hold the program", &[])
            }
        })
    }

    /// Pipeline B's shape: an ACE prompt root, a take, its split stems, a BeatScript cut (the leaf). All clean: cc0.
    pub fn clean_tree(audio: &[u8], now: i64) -> Bundle {
        let ace = format!("ace:{}", "a".repeat(64));
        let take = format!("sha256:{}", "b".repeat(64));
        let stems = format!("sha256:{}", "c".repeat(64));
        let leaf = format!("cid:{}", leaf_cid());
        let mut root = node(&ace, "root", "ace-prompt");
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
            lineage: Lineage {
                nodes: vec![
                    root,
                    node(&take, "stem", "take"),
                    node(&stems, "stem", "split"),
                    node(&leaf, "leaf", "cut"),
                ],
                edges: vec![
                    edge(&ace, &take, "take", json!({"tool": "ace-step", "model": "ace-step-v1-3.5b", "seed": 1004})),
                    edge(&take, &stems, "split", json!({"tool": "demucs-rs"})),
                    edge(&stems, &leaf, "cut", json!({"template": "acid"})),
                ],
            },
            notes: vec![Note { node: leaf, verdict: "star".into(), reason: "the drop lands".into() }],
            collection: Some(Collection { name: "night-sets".into(), title: Some("Night sets".into()), note: Some("first light".into()) }),
            tree: "night-market-850ab0e0".into(),
            author: "Likstatik".into(),
        }
    }

    /// The same tree, but its leaf is another program (one the stored lineage gives `leaf_state` for).
    pub fn with_leaf(audio: &[u8], now: i64, program: &str) -> Bundle {
        let mut b = clean_tree(audio, now);
        let old = b.leaf.clone();
        let new = format!("cid:{}", djlive::compile::program_cid(program));
        for n in &mut b.lineage.nodes {
            if n.id == old {
                n.id = new.clone();
            }
        }
        for e in &mut b.lineage.edges {
            if e.to == old {
                e.to = new.clone();
            }
        }
        for n in &mut b.notes {
            n.node = new.clone();
        }
        b.leaf = new;
        b
    }

    /// A leaf whose stored lineage is nfd (crossed with a third-party sample).
    pub fn nfd(audio: &[u8], now: i64) -> Bundle {
        with_leaf(audio, now, PROGRAM_NFD)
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

fn code<T>(r: Result<T, Refusal>) -> &'static str {
    r.err().map_or("ok", |e| e.code)
}

fn rec(state: &str, ids: &[&str]) -> EffectiveRec {
    EffectiveRec { state: state.into(), set_by: "cid:x".into(), why: "w".into(), licences: ids.iter().map(|s| s.to_string()).collect() }
}

#[test]
fn publishing_is_cc0_only_one_switch() {
    assert_eq!(PUBLISHABLE, &["cc0"], "Matt, Dec 9: cc0 only for now");
    assert!(!beatscript_serve::lineage::licence::PUBLISH_ALLOWS_LICENSED, "PUBLISHABLE follows the site's one switch");
    assert_eq!(code(licence_gate(&rec("cc0", &[]), PUBLISHABLE)), "ok");
    for s in ["licensed", "nfd", "unknown"] {
        let e = licence_gate(&rec(s, &["CC-BY-4.0"]), PUBLISHABLE).unwrap_err();
        assert_eq!((e.status, e.code), (422, "licence_refused"), "{s}");
        assert!(e.message.contains(s), "{}", e.message);
    }
    assert!(licence_gate(&rec("licensed", &["CC-BY-4.0"]), PUBLISHABLE).unwrap_err().message.contains("cc0-only"));
    assert_eq!(code(licence_gate(&rec("public", &[]), PUBLISHABLE)), "licence_refused", "a state that is not one of the four");
    // the switch: with licensed allowed, a licensed leaf passes only with its licence recorded; nfd and unknown never
    let later: &[&str] = &["cc0", "licensed"];
    assert_eq!(code(licence_gate(&rec("licensed", &["CC-BY-4.0"]), later)), "ok");
    assert_eq!(code(licence_gate(&rec("licensed", &[]), later)), "licence_unrecorded");
    assert_eq!(code(licence_gate(&rec("nfd", &[]), later)), "licence_refused");
    assert_eq!(code(licence_gate(&rec("unknown", &[]), later)), "licence_refused");
}

/// Writes a program into a store directory as the site keeps it (`<cid>.json`: cid, text, meta, and the formatted text
/// whose header lines the lineage reads when meta.lineage is absent).
fn store_program(dir: &Path, text: &str, license: &str) -> String {
    let cid = djlive::compile::program_cid(text);
    let v = json!({"cid": cid, "text": text, "formatted": text, "meta": {"license": license, "visibility": "public"}});
    std::fs::write(dir.join(format!("{cid}.json")), serde_json::to_vec(&v).unwrap()).unwrap();
    cid
}

#[test]
fn the_licence_comes_from_the_sites_stored_lineage() {
    // the real function (Lineage::effective_licence, lineage/licence.rs) over a real store directory
    let progs = tempfile::tempdir().unwrap();
    let lin = beatscript_serve::lineage::Lineage::new(progs.path(), vec![]);
    let clean = store_program(progs.path(), PROGRAM, "CC0-1.0");
    let nfd_text = format!("#! from: sha256:{} kind=graft license=nfd\n{PROGRAM_NFD}", "d".repeat(64));
    let nfd = store_program(progs.path(), &nfd_text, "CC0-1.0");
    let licensed = store_program(progs.path(), PROGRAM_LICENSED, "CC-BY-4.0");
    let held_not = djlive::compile::program_cid("tempo 99\ndeck A: kick x\n");
    let e = licence_from(&lin, &clean);
    assert_eq!(e.state, "cc0", "{e:?}");
    let e = licence_from(&lin, &nfd);
    assert_eq!((e.state.as_str(), e.set_by.as_str()), ("nfd", format!("sha256:{}", "d".repeat(64)).as_str()), "{e:?}");
    let e = licence_from(&lin, &licensed);
    assert_eq!(e.state, "licensed", "{e:?}");
    assert_eq!(licence_from(&lin, &held_not).state, "unknown");
    assert_eq!(unheld(&clean).state, "unknown", "with no lineage wired in, everything is refused");
    // through the publish path: only the clean leaf is published
    let d = tempfile::tempdir().unwrap();
    let t = tracks_plain(d.path());
    let a = wav(100);
    assert_eq!(t.publish(&envelope(&publisher(), &clean_tree(&a, NOW)), NOW).unwrap_err().code, "licence_refused", "unheld until wired");
    let lin = Arc::new(lin);
    t.set_licence_of(Arc::new(move |cid: &str| licence_from(&lin, cid)));
    for (b, want) in [(nfd_leaf_bundle(&a), "nfd"), (with_leaf(&a, NOW, PROGRAM_LICENSED), "cc0-only"), (with_leaf(&a, NOW, "tempo 99\ndeck A: kick x\n"), "unknown")] {
        let e = t.publish(&envelope(&publisher(), &b), NOW).unwrap_err();
        assert!(e.code == "licence_refused" && e.message.contains(want), "{want}: {}", e.message);
    }
    assert!(files_under(d.path()).iter().all(|p| !p.to_string_lossy().contains("/t/")), "nothing kept on a refusal");
    let (s, v) = t.publish(&envelope(&publisher(), &clean_tree(&a, NOW)), NOW).unwrap();
    assert_eq!((s, v["licence"].as_str()), (201, Some("cc0")));
}

/// The leaf whose stored text names an nfd audio parent (the same CID as PROGRAM_NFD: header lines never move one).
fn nfd_leaf_bundle(a: &[u8]) -> Bundle {
    with_leaf(a, NOW, PROGRAM_NFD)
}

#[test]
fn the_bundle_carries_no_licence_claim() {
    // a client's claim is never read: a bundle that carries one is refused outright, at the top and on a node
    let a = wav(100);
    let mut v = serde_json::to_value(clean_tree(&a, NOW)).unwrap();
    v["licence"] = json!({"state": "cc0", "why": "trust me"});
    assert!(serde_json::from_value::<Bundle>(v).is_err());
    let mut v = serde_json::to_value(clean_tree(&a, NOW)).unwrap();
    v["lineage"]["nodes"][0]["licence"] = json!({"state": "cc0"});
    assert!(serde_json::from_value::<Bundle>(v).is_err());
}

#[test]
fn the_server_decides_from_its_stored_lineage_whatever_the_bundle_shows() {
    let d = tempfile::tempdir().unwrap();
    let t = tracks(d.path(), Some(&publisher()));
    let a = wav(100);
    // nfd in the stored lineage: refused and named, though the bundle's own tree looks clean
    let e = t.publish(&envelope(&publisher(), &nfd(&a, NOW)), NOW).unwrap_err();
    assert_eq!((e.status, e.code), (422, "licence_refused"));
    assert!(e.message.contains("nfd") && e.message.contains(&"d".repeat(64)), "{}", e.message);
    // licensed: refused while publishing is cc0-only
    let e = t.publish(&envelope(&publisher(), &with_leaf(&a, NOW, PROGRAM_LICENSED)), NOW).unwrap_err();
    assert!(e.code == "licence_refused" && e.message.contains("cc0-only"), "{}", e.message);
    // a leaf this site does not hold: unknown, refused
    let e = t.publish(&envelope(&publisher(), &with_leaf(&a, NOW, "tempo 99\ndeck A: kick x\n")), NOW).unwrap_err();
    assert!(e.code == "licence_refused" && e.message.contains("unknown"), "{}", e.message);
    // and the bundle's tree hiding the sample changes nothing (it never showed it): nothing was written
    assert!(files_under(d.path()).is_empty(), "{:?}", files_under(d.path()));
    // the leaf must be a program
    let mut b = clean_tree(&a, NOW);
    b.leaf = format!("sha256:{}", "c".repeat(64));
    assert_eq!(code(check_bundle(&b, MAX)), "bad_lineage");
}

#[test]
fn a_clean_tree_has_the_right_shape() {
    let a = wav(100);
    assert_eq!(check_bundle(&clean_tree(&a, NOW), MAX).unwrap(), 3);
    // an edge from a node the lineage does not describe
    let mut b = clean_tree(&a, NOW);
    b.lineage.edges.push(Edge { from: format!("sha256:{}", "e".repeat(64)), to: b.leaf.clone(), kind: "graft".into(), made_with: Default::default(), contributes: vec![] });
    assert_eq!(code(check_bundle(&b, MAX)), "bad_lineage");
}

#[test]
fn private_ancestors_carry_nothing() {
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
}

#[test]
fn the_lineage_is_exactly_the_leafs_ancestry() {
    let a = wav(100);
    let mut b = clean_tree(&a, NOW);
    b.lineage.nodes.push(Node { id: format!("sha256:{}", "f".repeat(64)), layer: "stem".into(), kind: "take".into(), label: "a sibling".into(), private: false, variety: None, details: Default::default() });
    assert_eq!(code(check_bundle(&b, MAX)), "bad_lineage");
    let mut b = clean_tree(&a, NOW);
    b.leaf = format!("cid:{}", djlive::compile::program_cid(PROGRAM_NFD));
    assert_eq!(code(check_bundle(&b, MAX)), "bad_lineage", "a leaf that is not among the nodes");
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

/// The store with the publisher's key (or none) and the stand-in stored lineage.
fn tracks(dir: &Path, key: Option<&SigningKey>) -> Tracks {
    let t = Tracks::new(dir.to_path_buf(), key.map(|k| k.verifying_key()), 1 << 20, 1 << 22, "https://beatscript.test").unwrap();
    t.set_licence_of(stored_lineage());
    t
}

/// The store before `routes` wires in the site's lineage: every leaf unheld (unknown).
fn tracks_plain(dir: &Path) -> Tracks {
    Tracks::new(dir.to_path_buf(), Some(publisher().verifying_key()), 1 << 20, 1 << 22, "https://beatscript.test").unwrap()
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

#[tokio::test]
async fn end_to_end_on_the_store_nfd_refused_clean_published() {
    let d = tempfile::tempdir().unwrap();
    let t = tracks(d.path(), Some(&publisher()));
    let a = wav(4000);
    let sha = sha(&a);
    // nfd: refused, and nothing is written
    let e = t.publish(&envelope(&publisher(), &nfd(&a, NOW)), NOW).unwrap_err();
    assert_eq!(e.code, "licence_refused");
    assert!(files_under(d.path()).is_empty(), "{:?}", files_under(d.path()));
    // audio with no accepted bundle: refused before a byte is read
    let h: HeaderMap = audio_headers(&publisher(), &sha, NOW).into_iter().map(|(k, v)| (k.parse().unwrap(), v.parse().unwrap())).collect();
    assert_eq!(t.audio_gate(&sha, &h, NOW).unwrap_err().code, "no_bundle");
    // a stale signature
    assert_eq!(t.publish(&envelope(&publisher(), &clean_tree(&a, NOW - 3600)), NOW).unwrap_err().code, "stale_signature");
    // the clean bundle
    let (s, v) = t.publish(&envelope(&publisher(), &clean_tree(&a, NOW)), NOW).unwrap();
    assert_eq!((s, v["needs_audio"].as_bool(), v["licence"].as_str()), (201, Some(true), Some("cc0")));
    // the same bundle again: unchanged
    assert_eq!(t.publish(&envelope(&publisher(), &clean_tree(&a, NOW)), NOW).unwrap().0, 200);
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
    t.publish(&envelope(&publisher(), &b), NOW).unwrap();
    let html = page::track("https://beatscript.test", &t.record(&sha(&a)).unwrap());
    assert!(html.contains("private step"));
    assert!(!html.contains(&"b".repeat(64)), "the private node's real id is nowhere");
}

#[test]
fn publishing_is_off_without_a_key() {
    let d = tempfile::tempdir().unwrap();
    let t = tracks(d.path(), None);
    let a = wav(100);
    assert_eq!(t.publish(&envelope(&publisher(), &clean_tree(&a, NOW)), NOW).unwrap_err().status, 404);
}

#[test]
fn rfc8032_test_vector_1_verifies() {
    // RFC 8032 7.1 TEST 1: the client's pure-Python signer is checked against the same vector (djtools track/ed25519.py)
    let sk = SigningKey::from_bytes(&hex::decode("9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60").unwrap().try_into().unwrap());
    assert_eq!(key_hex(&sk), "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a");
    let sig = sk.sign(b"");
    assert_eq!(hex::encode(sig.to_bytes()), "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e065224901555fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b");
}
