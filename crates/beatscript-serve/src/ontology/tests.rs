//! /ontology/: the release's integrity (the served release is the vendored one, the vendored one is what its sources
//! build, its version and provenance, its IRIs are its own, the certificate replays, the vocabulary matches the code, no
//! functional property has two values), the bitwrap map (every bitwrap term has its IRI here), the lineage terms the tree
//! documents write, the language versions, content negotiation, the routes and term pages, the MCP tools against
//! recorded answers (`fixtures/`, written by `ontology/fixtures.py`), and genre conventions read as they read bitwrap's.

use std::sync::{Arc, OnceLock};

use axum::body::Body;
use axum::http::{Request, StatusCode};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use std::collections::BTreeSet;

use super::graph::OWL;
use super::*;

fn onto() -> Arc<Ontology> {
    static O: OnceLock<Arc<Ontology>> = OnceLock::new();
    O.get_or_init(|| Arc::new(Ontology::load("https://beatscript.app").expect("load"))).clone()
}

fn hex(b: &[u8]) -> String {
    Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
}

fn lines(b: &[u8]) -> BTreeSet<String> {
    String::from_utf8_lossy(b).lines().map(str::to_string).collect()
}

fn graph_of(format: oxigraph::io::RdfFormat, b: &[u8]) -> BTreeSet<String> {
    fork::parse(format, b, None).unwrap().iter().map(fork::nt).collect()
}

/// The release: what is embedded (and so served: `routes_serve_the_release_bytes`) is the vendored release, byte for
/// byte what `ontology/build.sh` builds from the sources (`ns/*.ttl`, `generated/beatscript.ttl`), pinned by its lock and
/// its manifest.
#[test]
fn fork_integrity() {
    use oxigraph::io::{JsonLdProfileSet, RdfFormat};
    let o = onto();
    let built = fork::build_vendored().expect("the release builds from its sources");
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ontology/release");
    for (name, bytes) in FILES {
        assert_eq!(std::fs::read(dir.join(name)).unwrap(), bytes, "{name}: embedded is not the vendored file");
        assert!(built[name] == bytes, "{name}: the vendored release is not what its sources build (run ontology/build.sh)");
    }
    assert_eq!(FILES.map(|f| f.0), fork::FILE_NAMES);
    assert_eq!(LOCK, fork::lock(&built), "release.lock");
    let files = o.manifest["files"].as_object().unwrap();
    for (name, want) in files {
        assert_eq!(hex(file(name).unwrap()), want.as_str().unwrap(), "{name} differs from manifest.json");
    }
    assert_eq!(files.len() + 1, FILES.len(), "manifest lists every file but itself");
    // the manifest names every source by its digest
    let sources = o.manifest["sources"].as_object().unwrap();
    assert_eq!(sources.len(), fork::MODULES.len() + 1);
    for (name, body) in fork::MODULES {
        assert_eq!(sources[name], hex(body.as_bytes()), "{name}");
    }
    assert_eq!(sources["generated/beatscript.ttl"], hex(fork::VOCAB_TTL.as_bytes()));
    // history/ is what its lock says (a fixture only: see fork::HISTORY_NT)
    for line in fork::HISTORY_LOCK.lines().filter(|l| !l.starts_with('#') && !l.starts_with("source ")) {
        let (sum, name) = line.split_once("  ").unwrap();
        let b = match name {
            "bitwrap-0.2.0/ns.nt" => fork::HISTORY_NT,
            "bitwrap-0.2.0/manifest.json" => fork::HISTORY_MANIFEST.as_bytes(),
            "bitwrap-conventions/conventions.ttl" => fork::HISTORY_CONVENTIONS.as_bytes(),
            n => panic!("history.lock names {n}"),
        };
        assert_eq!(hex(b), sum, "history/{name} differs from history.lock");
    }

    // version 0.5.0 (the one source of the music terms: bitwrap's through 0.7.1 carried in, on pflow's lineage core), its
    // version IRI, the version before it, forked from the bitwrap 0.2.0 release
    let g = &o.graph;
    let onto_iri = format!("{}ns", fork::BASE);
    assert_eq!(o.version, "0.5.0");
    assert_eq!(g.first(&onto_iri, &format!("{OWL}versionInfo")), "0.5.0");
    assert_eq!(g.first(&onto_iri, &format!("{OWL}versionIRI")), format!("{}0.5.0", fork::BASE));
    assert_eq!(g.first(&onto_iri, &format!("{OWL}priorVersion")), format!("{}0.4.0", fork::BASE));
    assert_eq!(g.first(&onto_iri, fork::PROV_DERIVED), fork::FORKED_RELEASE);
    assert!(fork::FORKED_RELEASE.contains(&format!("-{}.", fork::FORKED_VERSION)));
    let up: Value = serde_json::from_str(fork::HISTORY_MANIFEST).unwrap();
    assert_eq!(up["version"], fork::FORKED_VERSION);
    assert_eq!(up["namespace"], fork::BITWRAP_NS);
    assert_eq!(up["pack_content_sha256"], fork::FORKED_PACK_SHA256);
    assert_eq!(o.manifest["derived_from"]["version"], fork::FORKED_VERSION);
    assert_eq!(o.manifest["derived_from"]["pack_content_sha256"], fork::FORKED_PACK_SHA256);
    assert_eq!(o.manifest["derived_from"]["carried_through"]["version"], fork::CARRIED_VERSION);
    assert_eq!(o.manifest["derived_from"]["map"]["sha256"], hex(fork::BITWRAP_MAP.as_bytes()));
    assert_eq!(o.manifest["namespace"], NS);

    // every IRI is the ontology's own, except the declared bitwrap links (the objects of prov:wasDerivedFrom)
    let fork_g = fork::parse(RdfFormat::NTriples, file("ns.nt").unwrap(), None).unwrap();
    for t in &fork_g {
        let s = t.subject.to_string();
        assert!(s.starts_with(&format!("<{}", fork::BASE)) || s.starts_with("_:"), "a subject outside the ontology's base: {t}");
        assert!(!t.predicate.as_str().starts_with(fork::BITWRAP_BASE), "a bitwrap predicate: {t}");
        if let oxigraph::model::Term::NamedNode(n) = &t.object {
            if n.as_str().starts_with(fork::BITWRAP_BASE) {
                assert_eq!(t.predicate.as_str(), fork::PROV_DERIVED, "a bitwrap IRI that is not a derivation link: {t}");
            }
        }
    }
    let have: BTreeSet<String> = fork_g.iter().map(fork::nt).collect();

    // the serializations are one graph
    for (f, fmt) in [("ns.ttl", RdfFormat::Turtle), ("ns.jsonld", RdfFormat::JsonLd { profile: JsonLdProfileSet::empty() }), ("ns.rdf", RdfFormat::RdfXml)] {
        assert_eq!(graph_of(fmt, file(f).unwrap()), have, "{f} is not ns.nt's graph");
    }

    // the certificate: about these assertions, replaying to the pack's graph, bound to it by the content digest
    let pack: Value = serde_json::from_slice(file("pack.json").unwrap()).unwrap();
    let (m, graph) = (&pack["manifest"], pack["graph"].as_str().unwrap());
    let asserted = std::str::from_utf8(file("cert/asserted.tsv").unwrap()).unwrap();
    assert_eq!(std::str::from_utf8(file("cert/asserted.sha256").unwrap()).unwrap(), format!("{}\n", hex(asserted.as_bytes())));
    assert_eq!(asserted.lines().map(|l| l.replace('\t', " ") + " .").collect::<BTreeSet<_>>(), have, "asserted.tsv is ns.nt");
    let replayed = fork::replay(asserted, std::str::from_utf8(file("cert/derivations.tsv").unwrap()).unwrap()).expect("the certificate replays");
    assert_eq!(replayed, lines(graph.as_bytes()), "the certificate concludes the pack's graph");
    let cert = &m["certificate"];
    let cfiles: std::collections::BTreeMap<String, String> = cert["files"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string())).collect();
    for (k, v) in &cfiles {
        assert_eq!(v.as_bytes(), file(&format!("cert/{k}")).unwrap(), "pack.json's {k} is cert/{k}");
    }
    let n = |k: &str| cert[k].as_u64().unwrap() as usize;
    let digest = fork::content_digest(graph, cert["format"].as_str().unwrap(), cert["profile_claimed_by_sender"].as_str().unwrap(), n("asserted"), n("derivations"), &cfiles);
    assert_eq!(m["content_sha256"], digest);
    assert_eq!(o.manifest["pack_content_sha256"], digest);
    assert_eq!(m["sha256"], hex(graph.as_bytes()));
    // the engine holds exactly the pack's triples
    assert_eq!(o.sp.len() as u64, o.manifest["pack_triples"].as_u64().unwrap());
    assert_eq!(o.sp.len(), replayed.len());

    // and the BeatScript vocabulary in it is the code's
    let errs = vocab::drift(g);
    assert!(errs.is_empty(), "{}", errs.join("\n"));
}

/// The release is consistent where OWL 2 RL would look first and the certificate's schema rules do not: in the
/// materialized graph no subject has two values of an owl:FunctionalProperty (two literals would be a contradiction,
/// two IRIs would make them owl:sameAs). This is why a program's BeatScript 2 CID is never a second ns:programCid of the
/// BeatScript 1 program: the BeatScript 2 program is its own individual, `prov:wasRevisionOf` the first.
#[test]
fn functional_properties_have_one_value() {
    let pack: Value = serde_json::from_slice(file("pack.json").unwrap()).unwrap();
    let triples = fork::parse(oxigraph::io::RdfFormat::NTriples, pack["graph"].as_str().unwrap().as_bytes(), None).unwrap();
    let functional: BTreeSet<String> = triples
        .iter()
        .filter(|t| t.predicate.as_str() == graph::RDF_TYPE && t.object.to_string() == format!("<{OWL}FunctionalProperty>"))
        .map(|t| t.subject.to_string())
        .collect();
    assert!(functional.len() > 30, "{}", functional.len());
    let mut values: std::collections::BTreeMap<(String, String), BTreeSet<String>> = Default::default();
    for t in &triples {
        let p = t.predicate.to_string();
        if functional.contains(&p) {
            values.entry((t.subject.to_string(), p)).or_default().insert(t.object.to_string());
        }
    }
    let clashes: Vec<String> = values.iter().filter(|(_, v)| v.len() > 1).map(|((s, p), v)| format!("{s} {p} {v:?}")).collect();
    assert!(clashes.is_empty(), "functional properties with two values:\n{}", clashes.join("\n"));
}

/// The language's versions are data, generated from djlive::version: BeatScript 2 is a revision of BeatScript 1, each
/// with its version line and what its program CIDs are the CIDs of; the language has its file extensions and media types.
#[test]
fn language_versions_are_data() {
    use djlive::version::{Version, CURRENT, LEGACY_LINE, LINE};
    let g = &onto().graph;
    let c = |s: &str| format!("{}concept/{s}", fork::BASE);
    let n = |p: &str| format!("{NS}{p}");
    let (v1, v2, lang) = (c("beatscript-1"), c("beatscript-2"), c("product-beatscript-language"));
    assert_eq!(g.of_type(&n("LanguageVersion")), [v1.clone(), v2.clone()]);
    assert_eq!(g.first(&v2, "http://www.w3.org/ns/prov#wasRevisionOf"), v1);
    assert_eq!(g.first(&v1, "http://www.w3.org/ns/prov#wasRevisionOf"), "");
    for (iri, v, line) in [(&v1, Version::V1, LEGACY_LINE), (&v2, Version::V2, LINE)] {
        assert_eq!(g.first(iri, &n("versionOf")), lang);
        assert_eq!(g.first(iri, &n("versionLine")), line);
        assert_eq!(g.first(iri, &n("programCidFormat")), v.format().to_string());
        assert_eq!(g.first(iri, &n("programCidType")), v.doc_type());
        assert_eq!(g.label(iri), format!("BeatScript {}", v.number()));
    }
    assert_eq!(g.first(&lang, &n("currentVersion")), if CURRENT == Version::V2 { v2.clone() } else { v1.clone() });
    assert_eq!(g.first(&lang, &n("fileExtension")), ".beatscript");
    assert_eq!(g.all(&lang, &n("legacyFileExtension")), [".btw"]);
    assert_eq!(g.first(&lang, &n("mediaType")), "text/beatscript");
    // what was called btw is found by that name, and says it is the name before version 2
    assert_eq!(g.label(&n("Program")), "BeatScript program");
    assert_eq!(g.all(&n("Program"), "http://www.w3.org/2004/02/skos/core#hiddenLabel"), ["btw program"]);
    assert!(g.all(&v1, "http://www.w3.org/2004/02/skos/core#altLabel").contains(&"btw".to_string()));
    assert!(g.first(&v1, "http://www.w3.org/2004/02/skos/core#historyNote").contains("before language version 2"));
    // the control noun keeps its upstream spelling, btw, and answers to beatscript too
    assert!(g.all(&c("noun-btw"), "http://www.w3.org/2004/02/skos/core#altLabel").contains(&"beatscript".to_string()));
}

#[test]
fn negotiation() {
    assert_eq!(negotiate("", &NS_OFFERS), Some("text/turtle"));
    assert_eq!(negotiate("*/*", &NS_OFFERS), Some("text/turtle"));
    assert_eq!(negotiate("application/ld+json", &NS_OFFERS), Some("application/ld+json"));
    assert_eq!(negotiate("text/html,application/xhtml+xml,*/*;q=0.8", &NS_OFFERS), Some("text/html"));
    assert_eq!(negotiate("application/rdf+xml;q=0.9, application/n-triples", &NS_OFFERS), Some("application/n-triples"));
    assert_eq!(negotiate("application/*", &NS_OFFERS), Some("application/ld+json"));
    assert_eq!(negotiate("image/png", &NS_OFFERS), None);
}

async fn send(req: Request<Body>) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let r = tower::ServiceExt::oneshot(router(onto()), req).await.unwrap();
    let (p, b) = r.into_parts();
    (p.status, p.headers, axum::body::to_bytes(b, 64 << 20).await.unwrap().to_vec())
}

fn get(path: &str, accept: &str) -> Request<Body> {
    Request::get(path).header("accept", accept).body(Body::empty()).unwrap()
}

#[tokio::test]
async fn routes_serve_the_release_bytes() {
    for (accept, f, ct) in [
        ("text/turtle", "ns.ttl", "text/turtle; charset=utf-8"),
        ("application/ld+json", "ns.jsonld", "application/ld+json; charset=utf-8"),
        ("application/rdf+xml", "ns.rdf", "application/rdf+xml; charset=utf-8"),
        ("application/n-triples", "ns.nt", "application/n-triples; charset=utf-8"),
    ] {
        let (s, h, b) = send(get("/ontology/ns", accept)).await;
        assert_eq!(s, 200, "{accept}");
        assert_eq!(h["content-type"], ct);
        assert_eq!(h["vary"], "Accept");
        assert_eq!(b, file(f).unwrap(), "{accept} -> {f}");
        // the ETag ontology.bitwrap.io sends: the first 8 bytes of the SHA-256, in hex
        assert_eq!(h["etag"].to_str().unwrap(), format!("\"{}\"", &hex(&b)[..16]));
    }
    let (s, h, _) = send(get("/ontology/ns", "text/html,*/*;q=0.8")).await;
    assert_eq!((s.as_u16(), h["location"].to_str().unwrap()), (303, "/ontology/"));
    assert_eq!(send(get("/ontology/ns", "image/png")).await.0, 406);
    for f in ["ns.ttl", "pack.json", "manifest.json", "cert/derivations.tsv"] {
        assert_eq!(send(get(&format!("/ontology/release/{f}"), "")).await.2, file(f).unwrap(), "{f}");
    }
    assert_eq!(send(get("/ontology/cert/scope.tsv", "")).await.2, file("cert/scope.tsv").unwrap());
    assert_eq!(send(get("/ontology/release/nope", "")).await.0, 404);
    let (s, _, b) = send(get("/ontology/release", "")).await;
    assert_eq!(s, 200);
    assert_eq!(String::from_utf8(b).unwrap(), onto().release_json());
    let (s, h, b) = send(get("/ontology/", "text/html")).await;
    assert_eq!(s, 200);
    assert_eq!(h["content-type"], "text/html; charset=utf-8");
    let page = String::from_utf8(b).unwrap();
    assert!(page.contains("https://beatscript.app/ontology/ns#") && page.contains(&onto().version));
    assert!(page.contains("The one home of BeatScript's music terms: every term of the bitwrap ontology (through 0.7.1) lives here now"));
    assert!(page.contains("href=\"/ontology/genre/\"") && page.contains("bitwrap-map.tsv"));
    assert!(!page.contains("href=\"https://ontology.bitwrap.io"), "attribution is text, not a link to follow");
    assert!(!page.contains("byte for byte") && !page.contains("rel=\"alternate\" type=\"text/turtle\" href=\"https://ontology.bitwrap.io"));
    assert!(!page.contains("style=") && !page.contains("<style"), "no inline styles: the site's CSP is style-src 'self'");
    assert_eq!(send(get("/ontology", "")).await.0, 308);
    // the version IRI is the release
    let (s, _, b) = send(get(&format!("/ontology/{}", onto().version), "text/turtle")).await;
    assert_eq!((s.as_u16(), b.as_slice()), (200, file("ns.ttl").unwrap()));
    // a term's IRI answers with its triples
    let (s, h, b) = send(get("/ontology/genre/techno", "text/turtle")).await;
    assert_eq!((s.as_u16(), h["content-type"].to_str().unwrap()), (200, "text/turtle; charset=utf-8"));
    let b = String::from_utf8(b).unwrap();
    assert!(b.lines().all(|l| l.starts_with("<https://beatscript.app/ontology/genre/techno> ")), "{b}");
    assert!(b.contains("<http://www.w3.org/ns/prov#wasDerivedFrom> <https://ontology.bitwrap.io/genre/techno> ."));
    // as JSON-LD: the same triples
    let (s, h, b) = send(get("/ontology/genre/techno", "application/ld+json")).await;
    assert_eq!((s.as_u16(), h["content-type"].to_str().unwrap()), (200, "application/ld+json; charset=utf-8"));
    assert_eq!(h["vary"], "Accept");
    let jl = graph_of(oxigraph::io::RdfFormat::JsonLd { profile: oxigraph::io::JsonLdProfileSet::empty() }, &b);
    assert_eq!(jl, graph_of(oxigraph::io::RdfFormat::NTriples, b_ttl_of("/ontology/genre/techno").await.as_bytes()));
    // a browser gets the term's page; ?format= names a representation outright
    let (s, h, b) = send(get("/ontology/genre/techno", "text/html,application/xhtml+xml,*/*;q=0.8")).await;
    assert_eq!((s.as_u16(), h["content-type"].to_str().unwrap()), (200, "text/html; charset=utf-8"));
    let page = String::from_utf8(b).unwrap();
    assert!(page.contains("<h1>techno</h1>") || page.contains("<h1>Techno</h1>"), "{page}");
    assert!(page.contains("<code>https://beatscript.app/ontology/genre/techno</code>"));
    assert!(page.contains("<link rel=\"canonical\" href=\"https://beatscript.app/ontology/genre/techno\">"));
    assert!(page.contains("href=\"/ontology/genre/techno?format=jsonld\""));
    assert!(page.contains("<td><code>https://ontology.bitwrap.io/genre/techno</code></td>"), "the derivation link is shown, as text");
    assert!(!page.contains("href=\"https://ontology.bitwrap.io"), "attribution is text, not a link to follow");
    assert!(!page.contains("style=") && !page.contains("<style"));
    let (_, h, _) = send(get("/ontology/genre/techno?format=jsonld", "text/html")).await;
    assert_eq!(h["content-type"], "application/ld+json; charset=utf-8");
    let (_, h, _) = send(get("/ontology/genre/techno?format=ttl", "text/html")).await;
    assert_eq!(h["content-type"], "text/turtle; charset=utf-8");
    // a kind's index: its terms, as a page or their triples
    let (s, _, b) = send(get("/ontology/genre/", "text/html")).await;
    assert_eq!(s, 200);
    let page = String::from_utf8(b).unwrap();
    assert!(page.contains("href=\"/ontology/genre/techno\"") && page.contains("href=\"/ontology/genre/acid\""), "the index links every genre");
    let (s, h, b) = send(get("/ontology/genre/", "text/turtle")).await;
    assert_eq!((s.as_u16(), h["content-type"].to_str().unwrap()), (200, "text/turtle; charset=utf-8"));
    let b = String::from_utf8(b).unwrap();
    assert!(b.lines().all(|l| l.starts_with("<https://beatscript.app/ontology/genre/")), "{b}");
    assert!(b.contains("<https://beatscript.app/ontology/genre/techno> "));
    assert_eq!(send(get("/ontology/lineage-nope/", "text/html")).await.0, 404);
    let (s, _, b) = send(get("/ontology/concept/", "text/html")).await;
    assert_eq!(s, 200);
    assert!(String::from_utf8(b).unwrap().contains("href=\"/ontology/concept/verdict-keep\""));
    assert_eq!(send(get("/ontology/concept/grammar-term", "application/n-triples")).await.1["content-type"], "application/n-triples; charset=utf-8");
    assert_eq!(send(get("/ontology/slot/edm-drop-2-3", "")).await.0, 200);
    assert_eq!(send(get("/ontology/genre/polka", "")).await.0, 404);
    assert_eq!(send(get("/ontology/nope/techno", "")).await.0, 404);
    assert_eq!(send(get("/ontology/cert/scope.tsv", "")).await.0, 200);
    assert_eq!(send(Request::post("/ontology/ns").body(Body::empty()).unwrap()).await.0, 405);
}

/// A route's Turtle body (N-Triples lines, sorted).
async fn b_ttl_of(path: &str) -> String {
    String::from_utf8(send(get(path, "text/turtle")).await.2).unwrap()
}

#[tokio::test]
async fn sparql_protocol() {
    let q = "SELECT ?c WHERE { ?c a <http://www.w3.org/2002/07/owl#Class> } ORDER BY ?c LIMIT 2";
    let (s, h, b) = send(Request::post("/ontology/sparql").header("content-type", "application/sparql-query").body(Body::from(q)).unwrap()).await;
    assert_eq!(s, 200);
    assert_eq!(h["content-type"], "application/sparql-results+json");
    let v: Value = serde_json::from_slice(&b).unwrap();
    assert_eq!(v["head"]["vars"], json!(["c"]));
    assert_eq!(v["results"]["bindings"].as_array().unwrap().len(), 2);
    let (s, _, b) = send(get("/ontology/sparql?query=ASK%20%7B%20%3Fs%20%3Fp%20%3Fo%20%7D", "")).await;
    assert_eq!((s.as_u16(), String::from_utf8(b).unwrap().as_str()), (200, "{\"boolean\":true,\"head\":{}}\n"));
    let (s, _, b) = send(Request::post("/ontology/sparql").header("content-type", "application/sparql-update").body(Body::from("DROP ALL")).unwrap()).await;
    assert_eq!((s.as_u16(), String::from_utf8(b).unwrap().as_str()), (400, "updates are not accepted\n"));
    let (s, _, _) = send(get("/ontology/sparql?query=DELETE%20WHERE%20%7B%3Fs%20%3Fp%20%3Fo%7D", "")).await;
    assert_eq!(s, 400);
}

async fn mcp(body: Value) -> Value {
    let (s, h, b) = send(Request::post("/ontology/mcp").header("content-type", "application/json").body(Body::from(body.to_string())).unwrap()).await;
    assert_eq!(s, 200);
    assert_eq!(h["content-type"], "application/json");
    serde_json::from_slice(&b).unwrap()
}

fn call(name: &str, args: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": name, "arguments": args}})
}

#[tokio::test]
async fn mcp_protocol() {
    let r = mcp(json!({"jsonrpc": "2.0", "id": 7, "method": "initialize", "params": {"protocolVersion": "2025-06-18"}})).await;
    assert_eq!(r["result"]["serverInfo"], json!({"name": "beatscript-ontology", "version": onto().version}));
    assert_eq!(r["result"]["protocolVersion"], "2025-06-18");
    let r = mcp(json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"})).await;
    let names: Vec<&str> = r["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["sparql_query", "describe_term", "search_terms", "list_classes", "list_genres", "get_genre", "get_release"]);
    let r = mcp(call("nope", json!({}))).await;
    assert_eq!(r["error"], json!({"code": -32602, "message": "unknown tool nope"}));
    let r = mcp(call("get_genre", json!({}))).await;
    assert_eq!(r["result"]["isError"], true);
    let (s, _, _) = send(Request::post("/ontology/mcp").body(Body::from(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)).unwrap()).await;
    assert_eq!(s, 202);
    let (s, _, _) = send(get("/ontology/mcp", "text/event-stream")).await;
    assert_eq!(s, 405);
    let r = mcp(json!({"jsonrpc": "1.0", "id": 1, "method": "ping"})).await;
    assert_eq!(r["error"]["code"], -32700);
}

/// Each fixture is one tools/call recorded from a server serving this release (`ontology/fixtures.py`):
/// `{"call": {"name", "arguments"}, "text": ...}`, `text` the content text it answered (or `error` for an isError
/// answer). Up to 0.2.0 they were recorded from ontology.bitwrap.io, the Go server this port matches; from the fork
/// on, from beatscript-serve itself, so a change to an answer is a change made on purpose. Sets of rows are compared as sets
/// where the query has no ORDER BY (an engine's row order is not part of its answer).
/// The ontology's page ends with the footer every page has: one link to /authorship (beatscript_serve::rights).
#[test]
fn the_page_has_the_rights_footer() {
    assert!(super::render_page(&onto()).contains(beatscript_serve::rights::FOOTER));
}

#[tokio::test]
async fn mcp_tools_match_fixtures() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ontology/fixtures");
    let raw = std::fs::read_to_string(dir.join(format!("mcp-{}.json", onto().version))).expect("fixtures for the vendored version (ontology/fixtures.py)");
    let cases: Vec<Value> = serde_json::from_str(&raw).unwrap();
    assert!(cases.len() >= 15, "a real sample");
    for (i, c) in cases.into_iter().enumerate() {
        // one client address per call: the sample is larger than one client's rate (20 calls, then one every 3 s)
        let body = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": c["call"]}).to_string();
        let req = Request::post("/ontology/mcp").header("content-type", "application/json").header("x-real-ip", format!("198.51.100.{}", i + 1)).body(Body::from(body)).unwrap();
        let r: Value = serde_json::from_slice(&send(req).await.2).unwrap();
        assert!(r.get("result").is_some(), "{}: {r}", c["call"]);
        let res = &r["result"];
        let got = res["content"][0]["text"].as_str().unwrap_or_default();
        let label = c["call"].to_string();
        if let Some(e) = c.get("error") {
            assert_eq!(res["isError"], true, "{label}");
            assert_eq!(got, e.as_str().unwrap(), "{label}");
            continue;
        }
        assert!(res.get("isError").is_none(), "{label}: {got}");
        let want = c["text"].as_str().unwrap();
        if c.get("unordered") == Some(&json!(true)) {
            let (mut a, mut b): (Value, Value) = (serde_json::from_str(got).unwrap(), serde_json::from_str(want).unwrap());
            for v in [&mut a, &mut b] {
                if let Some(rows) = v.get_mut("rows").and_then(Value::as_array_mut) {
                    rows.sort_by_key(|x| x.to_string());
                }
                if let Some(rows) = v.get_mut("triples").and_then(Value::as_array_mut) {
                    rows.sort_by_key(|x| x.to_string());
                }
            }
            assert_eq!(a, b, "{label}");
        } else {
            assert_eq!(got, want, "{label}");
        }
    }
}

/// Genre conventions (beatscript_serve::genres) read the fork exactly as they read bitwrap 0.2.0 and its conventions
/// module: the same genres, the same conventions, the same check style warnings and templates. genres names the fork's
/// IRIs (beatscript.app/ontology/); a reader over the vendored bitwrap inputs only moves them.
#[test]
fn genres_read_as_bitwrap() {
    use beatscript_serve::genres::{self, Graph};
    struct G {
        idx: graph::Index,
        upstream: bool,
    }
    impl G {
        fn into_(&self, iri: &str) -> String {
            if self.upstream { iri.replacen(fork::BASE, fork::BITWRAP_BASE, 1) } else { iri.to_string() }
        }
        fn out(&self, v: String) -> String {
            if self.upstream { v.replacen(fork::BITWRAP_BASE, fork::BASE, 1) } else { v }
        }
    }
    impl Graph for G {
        fn all(&self, s: &str, p: &str) -> Vec<String> {
            let mut v: Vec<String> = self.idx.all(&self.into_(s), &self.into_(p)).into_iter().map(|x| self.out(x)).collect();
            v.sort();
            v
        }
        fn of_type(&self, class: &str) -> Vec<String> {
            let mut v: Vec<String> = self.idx.of_type(&self.into_(class)).into_iter().map(|x| self.out(x)).collect();
            v.sort();
            v
        }
    }
    let mut nt = fork::HISTORY_NT.to_vec();
    nt.push(b'\n');
    for t in fork::parse(oxigraph::io::RdfFormat::Turtle, fork::HISTORY_CONVENTIONS.as_bytes(), Some("c")).unwrap() {
        nt.extend_from_slice(format!("{} .\n", t).as_bytes());
    }
    let up = G { idx: graph::Index::from_nt(&nt), upstream: true };
    let fk = G { idx: genre_graph(), upstream: false };
    assert_eq!(genres::NS, format!("{}ns#", fork::BASE));
    let names = up.of_type(&format!("{}Genre", genres::NS));
    assert!(names.len() >= 19, "{names:?}");
    assert!(names.iter().all(|n| n.starts_with(fork::BASE)), "{names:?}");
    // the fork has every bitwrap genre, and beyond them exactly the generator's genres bitwrap does not have (since 0.4.0,
    // generated from its tables: vocab::generator_genres)
    let forked = fk.of_type(&format!("{}Genre", genres::NS));
    let extra: Vec<String> = forked.iter().filter(|n| !names.contains(n)).map(|n| genres::local(n).to_string()).collect();
    assert!(names.iter().all(|n| forked.contains(n)), "{forked:?}");
    let mut beyond: Vec<String> = beatscript_api::generate::genres().into_iter().filter(|id| !names.iter().any(|n| genres::local(n) == id)).collect();
    beyond.sort();
    assert_eq!(extra, beyond);
    assert!(extra.contains(&"acid".to_string()), "{extra:?}");
    let text = "#! genre: techno\ntempo 128\nkick x . x . x . x .\nbass inst=sub-bass c2 . c2 .\n";
    for iri in &names {
        let slug = genres::local(iri).to_string();
        assert_eq!(genres::Genre::load(&up, iri), genres::Genre::load(&fk, iri), "{slug}");
        assert_eq!(genres::check_style(Some(&up as &dyn Graph), text, &slug), genres::check_style(Some(&fk as &dyn Graph), text, &slug), "{slug}");
        assert_eq!(genres::template_answer(Some(&up as &dyn Graph), &slug).ok(), genres::template_answer(Some(&fk as &dyn Graph), &slug).ok(), "{slug}");
        // what a program wrote before (a bitwrap IRI) still names the genre
        let old = iri.replacen(fork::BASE, fork::BITWRAP_BASE, 1);
        assert_eq!(genres::find(&fk, &old).map(|g| g.iri), Some(iri.clone()), "{old}");
    }
    // nothing genres answers names bitwrap
    let answer = genres::template_answer(Some(&fk as &dyn Graph), "techno").unwrap().to_string();
    assert!(!answer.contains("bitwrap.io"), "{answer}");
}

/// 6672: the installed genre graph has the conventions module (bitwrap's, carried into `ns/conventions.ttl`), so trap's
/// kit is drums-808 and a trap program on the 808 kit, whose chords follow trap's 1 7 6 7, has no style warning.
#[test]
fn genre_graph_has_the_conventions_and_trap_its_808() {
    use beatscript_serve::genres::{self, Graph};
    // the conventions module is bitwrap's, re-homed, statement for statement
    let carried = fork::parse(oxigraph::io::RdfFormat::Turtle, fork::MODULES[6].1.as_bytes(), None).unwrap();
    let was = fork::parse(oxigraph::io::RdfFormat::Turtle, fork::HISTORY_CONVENTIONS.as_bytes(), None).unwrap();
    let rehomed: BTreeSet<String> = was.iter().map(|t| fork::nt(t).replace(fork::BITWRAP_BASE, fork::BASE)).collect();
    assert_eq!(fork::MODULES[6].0, "ns/conventions.ttl");
    assert_eq!(carried.iter().map(fork::nt).collect::<BTreeSet<_>>(), rehomed, "ns/conventions.ttl is not bitwrap's module re-homed");

    let g = GenreGraph(genre_graph());
    let trap = genres::find(&g, "trap").unwrap();
    assert_eq!(trap.kit.as_ref().map(|k| k.voice.as_str()), Some("drums-808"));
    assert_eq!((trap.min_bpm, trap.max_bpm), (Some(130.0), Some(170.0)));
    assert_eq!(trap.progressions, [vec![1, 7, 6, 7], vec![1, 4, 1, 7]]);
    // every kit a genre names is a BeatScript kit
    let (voices, kits) = genres::instrument_names();
    assert!(kits.contains("drums-808"), "{kits:?}");
    for x in genres::genres(&g) {
        if let Some(k) = &x.kit {
            assert!(kits.contains(&k.voice), "{}: kit {} is not a BeatScript kit", x.slug, k.voice);
        }
    }

    let style = |text: &str| genres::check_style(Some(&g as &dyn Graph), text, "trap")["warnings"].clone();
    let drums = "deck A: kick x ~ ~ ~ ~ ~ x ~ ~ ~ x ~ ~ ~ ~ ~ kit=drums-808 | snare ~ ~ ~ ~ x ~ ~ ~ ~ ~ ~ ~ x ~ ~ ~ kit=drums-808 | hihat x*16 kit=drums-808\n";
    let t = format!("tempo 140\nkey em\n{drums}deck B: harmony [e3,g3,b3] ~ ~ ~ [d3,f#3,a3] ~ ~ ~ [c3,e3,g3] ~ ~ ~ [d3,f#3,a3] ~ ~ ~\n");
    assert_eq!(style(&t), json!([]), "{t}");
    let t = format!("tempo 140\nkey em\n{drums}deck B: harmony [e3, g3, b3] ~ ~ ~ ~ ~ ~ ~ [c3, e3, g3] ~ ~ ~ ~ ~ ~ ~\n");
    assert_eq!(style(&t), json!([]), "{t}");
    // a kit trap's family does not use is still unusual (drums-lofi: lofi's; since 0.4.0 electro, an edm genre, uses cr78)
    let w = style("tempo 140\ndeck A: kick x ~ x ~ kit=drums-lofi\n");
    assert_eq!(w[0]["code"], "kit", "{w}");
    assert!(w[0]["message"].as_str().unwrap().contains("(its kit is drums-808)"), "{w}");
    // the bitwrap ontology has no hip-hop or drill genre: no warnings, a note that says so
    for name in ["hip-hop", "drill"] {
        let v = genres::check_style(Some(&g as &dyn Graph), "tempo 90\ndeck A: kick x ~ kit=drums-808\n", name);
        assert_eq!(v["warnings"], json!([]));
        assert!(v["note"].as_str().unwrap().contains("no genre"), "{v}");
    }
    // every genre's template is in style for its genre, with the conventions in
    for x in genres::genres(&g) {
        let text = genres::template(&g, &x, &voices, &kits);
        let v = genres::check_style(Some(&g as &dyn Graph), &text, &x.slug);
        assert_eq!(v["warnings"], json!([]), "{}\n{text}", x.slug);
    }
}

/// The genre templates v1 (djengine's `data/genre-templates.txt`) are what `genre_template` writes for every genre of the
/// conventions graph, frozen, so that `use genre@1 techno.drop as drop` means the same music for ever (djlive `uses.rs`). While
/// the file holds no programs `BEATSCRIPT_BLESS=1` writes them; once it does, a template written differently is a version 2 in a file
/// of its own, and this test says so rather than let v1 move.
#[test]
fn genre_templates_v1_are_frozen() {
    let g = GenreGraph(genre_graph());
    let (voices, kits) = beatscript_serve::genres::instrument_names();
    let mut body = String::new();
    // v1 froze the genres the graph had then; a genre the ontology gained later (0.4.0's acid, deephouse, electro, italo) is
    // not in it, and would be a version 2's
    let v1 = djengine::genre_templates::genres(1);
    let now = beatscript_serve::genres::genres(&g);
    assert!(v1.iter().all(|x| now.iter().any(|gn| gn.slug == *x)), "a genre of genre@1 is gone from the ontology: {v1:?}");
    for gn in now.into_iter().filter(|gn| v1.is_empty() || v1.contains(&gn.slug.as_str())) {
        body.push_str(&format!("{}{}\n", djengine::genre_templates::HEAD, gn.slug));
        body.push_str(&beatscript_serve::genres::template(&g, &gn, &voices, &kits));
        body.push('\n');
    }
    let file = djengine::genre_templates::text(1).expect("v1");
    let at = file.find(&format!("\n{}", djengine::genre_templates::HEAD)).map_or(file.len(), |i| i + 1);
    let (header, programs) = file.split_at(at);
    if programs.trim().is_empty() && std::env::var_os("BEATSCRIPT_BLESS").is_some() {
        std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/../djengine/data/genre-templates.txt"), format!("{header}{body}")).unwrap();
        return;
    }
    assert!(!programs.trim().is_empty(), "djengine/data/genre-templates.txt has no programs: BEATSCRIPT_BLESS=1 cargo test -p beatscript-serve --bin beatscript-serve genre_templates_v1_are_frozen writes them");
    assert!(programs == body, "genre_template now writes another program for a genre than genre@1 froze: keep v1 as it is and add the new ones as version 2 (djengine::genre_templates::VERSIONS), so a program that names genre@1 keeps its music");
    // and each is a program a `use` can take a section of
    for t in djengine::genre_templates::templates(1) {
        let c = djlive::compile::check(&t.text);
        assert!(c.compiled.is_some(), "{}: {:?}", t.genre, c.diagnostics.iter().map(|d| d.message.clone()).collect::<Vec<_>>());
    }
}

/// One row of `ontology/bitwrap-map.tsv`.
struct MapRow<'a> {
    source: &'a str,
    iri: &'a str,
    to: &'a str,
    kind: &'a str,
    since: &'a str,
}

fn bitwrap_map() -> Vec<MapRow<'static>> {
    let mut rows = Vec::new();
    for (i, l) in fork::BITWRAP_MAP.lines().filter(|l| !l.starts_with('#')).enumerate() {
        let f: Vec<&str> = l.split('\t').collect();
        assert_eq!(f.len(), 6, "bitwrap-map.tsv line {}: {l:?}", i + 1);
        if i == 0 {
            assert_eq!(f, ["source", "iri", "beatscript_iri", "kind", "since", "note"]);
            continue;
        }
        rows.push(MapRow { source: f[0], iri: f[1], to: f[2], kind: f[3], since: f[4] });
    }
    rows
}

/// The bitwrap map is whole and the release keeps to it: every bitwrap term (all of bitwrap 0.2.0's, which the fork
/// carried, and those carried in 0.5.0) has one row, every row that is not dropped names a term of this release, an
/// identical row names the same path here, and every prov:wasDerivedFrom to bitwrap names the bitwrap term mapped to its
/// subject. The counts in the map's header are its rows'.
#[test]
fn bitwrap_map_is_whole() {
    use std::collections::{BTreeMap, HashSet};
    let o = onto();
    let g = &o.graph;
    let rows = bitwrap_map();
    let mut by_iri: BTreeMap<&str, &MapRow> = BTreeMap::new();
    let mut counts: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    for r in &rows {
        assert!(by_iri.insert(r.iri, r).is_none(), "{} has two rows", r.iri);
        *counts.entry((r.source, r.kind)).or_default() += 1;
        assert!(r.to.starts_with(fork::BASE), "{}: {} is not a beatscript.app IRI", r.iri, r.to);
        match r.source {
            "bitwrap" => {
                assert!(r.iri.starts_with(fork::BITWRAP_BASE), "{}", r.iri);
                assert!(["0.2.0", "0.7.1"].contains(&r.since), "{}: since {}", r.iri, r.since);
                match r.kind {
                    "identical" => assert_eq!(r.to, r.iri.replacen(fork::BITWRAP_BASE, fork::BASE, 1), "{}", r.iri),
                    "renamed" => assert_ne!(r.to, r.iri.replacen(fork::BITWRAP_BASE, fork::BASE, 1), "{}", r.iri),
                    "merged" => {}
                    "dropped" => {}
                    k => panic!("{}: kind {k}", r.iri),
                }
            }
            "beatscript" => assert!(r.iri == r.to && r.kind == "identical" && r.since == "-", "{}", r.iri),
            s => panic!("{}: source {s}", r.iri),
        }
        if r.kind != "dropped" {
            assert!(g.has(r.to), "{} maps to {}, which this release does not describe", r.iri, r.to);
        }
    }
    // the header's counts
    let header = fork::BITWRAP_MAP.lines().find(|l| l.starts_with("# Counts: ")).unwrap();
    let bw: usize = counts.iter().filter(|((s, _), _)| *s == "bitwrap").map(|(_, n)| n).sum();
    let detail: Vec<String> = counts.iter().filter(|((s, _), _)| *s == "bitwrap").map(|((_, k), n)| format!("{k} {n}")).collect();
    let own = counts.get(&("beatscript", "identical")).copied().unwrap_or(0);
    assert_eq!(header, format!("# Counts: bitwrap {bw} ({}), beatscript {own} (identical).", detail.join(", ")));
    // every bitwrap 0.2.0 term is a row since 0.2.0
    let forked: HashSet<String> = fork::parse(oxigraph::io::RdfFormat::NTriples, fork::HISTORY_NT, None)
        .unwrap()
        .into_iter()
        .filter_map(|t| match t.subject {
            oxigraph::model::NamedOrBlankNode::NamedNode(n) => Some(n.into_string()),
            _ => None,
        })
        .collect();
    assert!(forked.len() > 1000, "{}", forked.len());
    for s in &forked {
        let r = by_iri.get(s.as_str()).unwrap_or_else(|| panic!("bitwrap 0.2.0's {s} has no row in bitwrap-map.tsv"));
        assert_eq!(r.since, "0.2.0", "{s}");
    }
    // every derivation link to bitwrap is a row's, and every term carried from 0.2.0 at the same path keeps its link
    let nt = String::from_utf8_lossy(file("ns.nt").unwrap()).to_string();
    let mut linked: HashSet<(String, String)> = HashSet::new();
    for t in fork::parse(oxigraph::io::RdfFormat::NTriples, nt.as_bytes(), None).unwrap() {
        if t.predicate.as_str() != fork::PROV_DERIVED {
            continue;
        }
        let oxigraph::model::Term::NamedNode(obj) = &t.object else { continue };
        if !obj.as_str().starts_with(fork::BITWRAP_BASE) {
            continue;
        }
        let s = match &t.subject {
            oxigraph::model::NamedOrBlankNode::NamedNode(n) => n.as_str().to_string(),
            b => panic!("a blank node derived from bitwrap: {b}"),
        };
        if obj.as_str() == fork::FORKED_RELEASE {
            assert_eq!(s, format!("{}ns", fork::BASE));
            continue;
        }
        let r = by_iri.get(obj.as_str()).unwrap_or_else(|| panic!("{s} is derived from {obj}, which bitwrap-map.tsv does not map"));
        assert_eq!(r.to, s, "{s} is derived from {obj}, which bitwrap-map.tsv maps to {}", r.to);
        linked.insert((s, obj.as_str().to_string()));
    }
    for r in rows.iter().filter(|r| r.source == "bitwrap" && r.kind == "identical" && r.since == "0.2.0") {
        assert!(linked.contains(&(r.to.to_string(), r.iri.to_string())), "no derivation link: {} prov:wasDerivedFrom {}", r.to, r.iri);
    }
}

/// The tree documents (`/p/<cid>/tree.jsonld`, `src/lineage`) write only terms this release describes: every `ns:` and
/// `concept:` name in the lineage code, and the concepts its header values become (verdicts, contributions).
#[test]
fn lineage_terms_are_in_the_release() {
    let o = onto();
    let g = &o.graph;
    assert_eq!(beatscript_serve::lineage::origins::NS, NS);
    assert_eq!(beatscript_serve::lineage::origins::CONCEPT, format!("{}concept/", fork::BASE));
    let src = [include_str!("../lineage/mod.rs"), include_str!("../lineage/origins.rs"), include_str!("../lineage/page.rs"), include_str!("../lineage/routes.rs")];
    let re = regex::Regex::new(r#""(ns|concept):([A-Za-z][A-Za-z0-9-]*)""#).unwrap();
    let mut names: BTreeSet<String> = BTreeSet::new();
    for s in src {
        for c in re.captures_iter(s) {
            names.insert(match &c[1] {
                "ns" => format!("{NS}{}", &c[2]),
                _ => format!("{}concept/{}", fork::BASE, &c[2]),
            });
        }
    }
    for v in djlive::tree::VERDICTS {
        names.insert(format!("{}concept/verdict-{v}", fork::BASE));
    }
    for c in djlive::tree::CONTRIBUTES {
        names.insert(format!("{}concept/contribution-{c}", fork::BASE));
    }
    assert!(names.len() > 30, "{names:?}");
    let missing: Vec<&String> = names.iter().filter(|n| !g.has(n)).collect();
    assert!(missing.is_empty(), "the tree documents write terms the release does not describe: {missing:?}");
    // and the lineage terms sit on pflow's lineage core
    let pflow = "https://ontology.pflow.xyz/ns#";
    assert!(g.all(&format!("{NS}LineageNode"), "http://www.w3.org/2000/01/rdf-schema#subClassOf").contains(&format!("{pflow}LineageNode")));
    assert!(g.all(&format!("{NS}grewFrom"), "http://www.w3.org/2000/01/rdf-schema#subPropertyOf").contains(&format!("{pflow}grewFrom")));
    assert!(g.all(&format!("{}concept/lineage-license-nfd", fork::BASE), "http://www.w3.org/2004/02/skos/core#exactMatch").contains(&format!("{pflow}licenseNfd")));
}

/// Every program CID the release states is the CID BeatScript pins for that program's text
/// (`crates/beatscript-api/tests/cid-pins.json`, which beatscript-api's tests hold to the checker): the ontology records
/// CIDs, it never moves one. A program with no text has no CID, and says why (bitwrap 0.7.1's corrections).
#[test]
fn program_cids_are_the_pinned_ones() {
    let pins: Value = serde_json::from_str(include_str!("../../../beatscript-api/tests/cid-pins.json")).unwrap();
    let o = onto();
    let g = &o.graph;
    let programs = g.of_type(&format!("{NS}Program"));
    assert!(programs.len() >= 5, "{programs:?}");
    let mut with_cid = 0;
    for p in &programs {
        let name = p.rsplit('/').next().unwrap();
        let cids = g.all(p, &format!("{NS}programCid"));
        match cids.as_slice() {
            [cid] => {
                let pin = &pins[format!("crates/djlive/tests/fixtures/{name}.beatscript")]["cid"];
                assert_eq!(pin.as_str(), Some(cid.as_str()), "{p}: its ns:programCid is not the pinned CID of its text");
                with_cid += 1;
            }
            [] => assert!(!g.first(p, "http://www.w3.org/2004/02/skos/core#editorialNote").is_empty(), "{p}: no CID and no note saying why"),
            _ => panic!("{p}: two CIDs"),
        }
    }
    assert_eq!(with_cid, 3);
}
