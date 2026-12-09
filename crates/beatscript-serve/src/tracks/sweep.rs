//! The route sweep: no route on the site keeps audio from anyone but the publisher's key.
//!
//! Every path the server's source names (each `"/..."` literal under `src/`, its `{params}` filled in) is sent audio
//! with POST, PUT and PATCH, as a WAV, an Ogg file, raw octets and a multipart form, through the router `main` serves
//! (`app_router`, the header layer included). Then every file under the data directory is searched for the audio's
//! marker bytes: none may hold them. The publisher's own two signed steps then store the same audio, and the search
//! finds it there and only there (so the search is known to work).

use std::path::{Path, PathBuf};

use axum::body::Body;
use axum::http::Request as HttpRequest;

use super::tests::fixture::*;
use super::*;

/// 64 bytes no program, page or log would hold by chance.
fn marker() -> Vec<u8> {
    let mut v = Vec::with_capacity(64);
    let mut x: u32 = 0x9e37_79b9;
    for _ in 0..64 {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        v.push((x >> 11) as u8);
    }
    v
}

/// A WAV whose samples carry the marker.
fn marked_wav() -> Vec<u8> {
    let mut a = wav(2000);
    let m = marker();
    a[100..164].copy_from_slice(&m);
    a[2000..2064].copy_from_slice(&m);
    a
}

fn marked_ogg() -> Vec<u8> {
    let mut a = b"OggS\0\x02".to_vec();
    a.resize(512, 0);
    a.extend_from_slice(&marker());
    a.resize(2048, 7);
    a
}

fn multipart(audio: &[u8]) -> Vec<u8> {
    let mut b = b"--sweepboundary\r\nContent-Disposition: form-data; name=\"file\"; filename=\"track.wav\"\r\nContent-Type: audio/wav\r\n\r\n".to_vec();
    b.extend_from_slice(audio);
    b.extend_from_slice(b"\r\n--sweepboundary--\r\n");
    b
}

fn files_under(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            files_under(&p, out);
        } else {
            out.push(p);
        }
    }
}

/// Every file under `dir` that holds the marker.
fn holders(dir: &Path) -> Vec<PathBuf> {
    let m = marker();
    let mut all = Vec::new();
    files_under(dir, &mut all);
    all.into_iter().filter(|p| std::fs::read(p).is_ok_and(|b| b.windows(m.len()).any(|w| w == m.as_slice()))).collect()
}

/// Every path literal in the server's source, with `{params}` filled in.
fn source_paths(sha: &str, cid: &str) -> Vec<String> {
    let mut files = Vec::new();
    files_under(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
    let mut out = std::collections::BTreeSet::new();
    for f in files.iter().filter(|p| p.extension().is_some_and(|e| e == "rs")) {
        let src = std::fs::read_to_string(f).unwrap();
        for lit in src.split('"').skip(1).step_by(2) {
            let ok = lit.starts_with('/') && lit.len() <= 120 && !lit.starts_with("//") && lit.bytes().all(|b| b.is_ascii_alphanumeric() || b"/_-.{}*:@".contains(&b));
            if !ok {
                continue;
            }
            let mut p = String::new();
            let mut rest = lit;
            while let Some(i) = rest.find('{') {
                p.push_str(&rest[..i]);
                let Some(j) = rest[i..].find('}') else { break };
                let name = &rest[i + 1..i + j];
                p.push_str(if name.contains("sha") { sha } else if name.contains("cid") || name.contains("name") { cid } else { "x" });
                rest = &rest[i + j + 1..];
            }
            p.push_str(rest);
            out.insert(p.clone());
            // a prefix (`/t/`, `/api/publish/audio/`) gets the sha256 and a CID after it as well
            if p.ends_with('/') {
                out.insert(format!("{p}{sha}"));
                out.insert(format!("{p}{cid}"));
            }
        }
    }
    out.into_iter().collect()
}

async fn send(r: &Router, method: &str, path: &str, headers: &[(String, String)], body: Vec<u8>) -> (u16, Vec<u8>) {
    let mut req = HttpRequest::builder().method(method).uri(path);
    for (k, v) in headers {
        req = req.header(k.as_str(), v.as_str());
    }
    req = req.header("content-length", body.len().to_string());
    let mut req = req.body(Body::from(body)).unwrap();
    let peer: std::net::SocketAddr = "203.0.113.9:1".parse().unwrap();
    req.extensions_mut().insert(crate::Peer(peer));
    req.extensions_mut().insert(beatscript_serve::playlists::PeerAddr(peer));
    let fut = tower::ServiceExt::oneshot(r.clone(), req);
    match tokio::time::timeout(std::time::Duration::from_secs(20), fut).await {
        Ok(Ok(res)) => {
            let (parts, b) = res.into_parts();
            let b = tokio::time::timeout(std::time::Duration::from_secs(20), axum::body::to_bytes(b, 1 << 24)).await;
            (parts.status.as_u16(), b.ok().and_then(Result::ok).map(|b| b.to_vec()).unwrap_or_default())
        }
        Ok(Err(e)) => match e {},
        Err(_) => (0, b"timed out".to_vec()),
    }
}

fn h(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn no_route_keeps_audio_unless_the_publisher_signed_it() {
    let dir = tempfile::tempdir().unwrap();
    let pk = key_hex(&publisher());
    let app = crate::test_app_with(dir.path(), &["-publisher-key", &pk]);
    let (playlists, _) = crate::open_playlists(&app);
    let r = crate::app_router(&app, playlists);
    // the server's effective-licence function over its stored lineage: the stand-in (clean leaf cc0, the nfd leaf nfd)
    app.tracks.get().unwrap().set_licence_of(stored_lineage());

    let audio = marked_wav();
    let sha = sha(&audio);
    let cid = leaf_cid();
    let paths = source_paths(&sha, &cid);
    assert!(paths.len() > 100, "the sweep found only {} paths: {paths:?}", paths.len());
    for must in ["/api/publish", "/api/programs/", "/api/feedback", "/mcp", "/t/", "/c/"] {
        assert!(paths.iter().any(|p| p.starts_with(must)), "{must} is not among the swept paths");
    }

    // an intruder: a perfectly good Ed25519 key that is not the publisher's
    let now = crate::feedback::unix_now();
    let intruder_env = envelope(&intruder(), &clean_tree(&audio, now));
    let bodies: Vec<(Vec<(String, String)>, Vec<u8>)> = vec![
        (h(&[("content-type", "audio/wav")]), audio.clone()),
        (h(&[("content-type", "audio/ogg")]), marked_ogg()),
        (h(&[("content-type", "application/octet-stream")]), audio.clone()),
        (h(&[("content-type", "multipart/form-data; boundary=sweepboundary")]), multipart(&audio)),
        // the intruder's signed headers ride along on every request too
        ({
            let mut v = audio_headers(&intruder(), &sha, now);
            v.push(("content-type".into(), "audio/wav".into()));
            v
        }, audio.clone()),
    ];
    let mut accepted = Vec::new();
    for p in &paths {
        for m in ["POST", "PUT", "PATCH"] {
            for (hs, body) in &bodies {
                let (s, _) = send(&r, m, p, hs, body.clone()).await;
                if (200..300).contains(&s) {
                    accepted.push(format!("{m} {p} -> {s}"));
                }
            }
        }
        let held = holders(dir.path());
        assert!(held.is_empty(), "after sending audio to {p}, these files hold it: {held:?}");
    }
    // the intruder's bundle, and its audio for a sha256 no bundle names
    let (s, b) = send(&r, "POST", "/api/publish", &h(&[("content-type", "application/json")]), intruder_env).await;
    assert_eq!(s, 403, "{}", String::from_utf8_lossy(&b));
    let mut ih = audio_headers(&intruder(), &sha, now);
    ih.push(("content-type".into(), "audio/wav".into()));
    let (s, _) = send(&r, "PUT", &format!("/api/publish/audio/{sha}"), &ih, audio.clone()).await;
    assert_eq!(s, 403);
    // the publisher's own audio PUT, before a bundle names it: refused, nothing read
    let mut ph = audio_headers(&publisher(), &sha, now);
    ph.push(("content-type".into(), "audio/wav".into()));
    let (s, _) = send(&r, "PUT", &format!("/api/publish/audio/{sha}"), &ph, audio.clone()).await;
    assert_eq!(s, 409);
    // an nfd leaf, signed by the publisher: refused at the server too (its stored lineage, not the bundle, says nfd)
    let (s, b) = send(&r, "POST", "/api/publish", &h(&[("content-type", "application/json")]), envelope(&publisher(), &nfd(&audio, now))).await;
    assert_eq!(s, 422, "{}", String::from_utf8_lossy(&b));
    assert!(String::from_utf8_lossy(&b).contains("licence_refused"));
    assert!(holders(dir.path()).is_empty());
    // whatever a route answered 2xx to, it kept no audio (checked above); list them for the reader
    eprintln!("sweep: {} paths x 3 methods x {} bodies; 2xx answers that kept nothing: {accepted:?}", paths.len(), bodies.len());

    // the publisher: bundle, then audio. The marker is now in exactly one file, the content-addressed audio.
    let (s, b) = send(&r, "POST", "/api/publish", &h(&[("content-type", "application/json")]), envelope(&publisher(), &clean_tree(&audio, now))).await;
    assert_eq!(s, 201, "{}", String::from_utf8_lossy(&b));
    let (s, b) = send(&r, "PUT", &format!("/api/publish/audio/{sha}"), &ph, audio.clone()).await;
    assert_eq!(s, 201, "{}", String::from_utf8_lossy(&b));
    let t = app.tracks.get().unwrap();
    assert_eq!(holders(dir.path()), vec![t.audio_path(&sha)]);
    let (s, b) = send(&r, "GET", &format!("/t/{sha}/audio"), &[], vec![]).await;
    assert_eq!((s, b == audio), (200, true));
    let (s, b) = send(&r, "GET", &format!("/t/{sha}"), &[], vec![]).await;
    assert_eq!(s, 200);
    assert!(String::from_utf8_lossy(&b).contains("night market"));
    let (s, b) = send(&r, "GET", "/c/night-sets", &[], vec![]).await;
    assert_eq!(s, 200, "{}", String::from_utf8_lossy(&b));
    assert!(String::from_utf8_lossy(&b).contains(&format!("/t/{sha}")));
}
