//! The track page (`/t/<sha256>`) and the collection page (`/c/<name>`): plain HTML that reads without JavaScript, the
//! lineage page's stylesheet plus [`STYLE`], the site's CSP (`style-src 'self'`, `media-src 'self'`).

use std::collections::{HashMap, HashSet};

use serde_json::{json, Value};

use super::{CollectionRec, Edge, Node, Record, DETAIL_KEYS};

pub const STYLE: &str = "audio{width:100%;margin:12px 0}\n.lic{border:1px solid #1d2a42;border-radius:10px;padding:10px 14px;background:#0b1220}\n.lic b{color:#a3e635}\n.private{color:#8d9bb5;font-style:italic}\n.how{color:#8d9bb5;font-size:.88rem}\n.facts{margin:4px 0 0;padding:0;list-style:none;font-size:.88rem;color:#c9d4e6}\n.facts li{margin:0}\n.note{margin:6px 0;padding:8px 12px;border-left:3px solid #5eead4;background:#0b1220}\npre.album{white-space:pre-wrap;background:#0b1220;border:1px solid #1d2a42;border-radius:10px;padding:10px 14px;font-size:.85rem}\nol.tracks li{margin:10px 0}\n";

fn esc(s: &str) -> String {
    beatscript_serve::lineage::page::esc(s)
}

fn head(title: &str, canonical: &str, ld: &Value) -> String {
    let t = esc(title);
    let c = esc(canonical);
    let ld = serde_json::to_string(ld).unwrap().replace('<', "\\u003c").replace('>', "\\u003e").replace('&', "\\u0026");
    format!("<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{t}</title>\n<link rel=\"canonical\" href=\"{c}\">\n<meta property=\"og:title\" content=\"{t}\">\n<meta property=\"og:url\" content=\"{c}\">\n<meta property=\"og:site_name\" content=\"BeatScript\">\n<script type=\"application/ld+json\">{ld}</script>\n<link rel=\"stylesheet\" href=\"/lineage.css\">\n<link rel=\"stylesheet\" href=\"/tracks.css\">\n</head>\n<body>\n<main>\n")
}

const FOOT: &str = "</main>\n<footer class=\"rights\"><a href=\"/authorship\">Authorship and rights</a> &middot; <a href=\"/api/tracks\">all tracks</a> &middot; <a href=\"https://github.com/stackdump/beatscript\">source</a></footer>\n</body>\n</html>\n";

pub fn licence_words(state: &str, ids: &[String]) -> String {
    match state {
        "cc0" => "CC0 1.0: no rights reserved".to_string(),
        "licensed" => format!("licensed: {}", ids.join("; ")),
        s => s.to_string(),
    }
}

fn val(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn node_title(n: &Node) -> String {
    if n.private {
        return "private step".to_string();
    }
    let mut t = if n.label.is_empty() { n.kind.clone() } else { n.label.clone() };
    if t.is_empty() {
        t = n.id.clone();
    }
    t
}

fn node_html(origin: &str, n: &Node, via: &[&Edge], leaf: &str) -> String {
    let mut o = String::new();
    let me = if n.id == leaf { " me" } else { "" };
    o.push_str(&format!("<div class=\"node{me}\">"));
    if n.private {
        o.push_str("<span class=\"private\">private step</span>");
    } else {
        o.push_str(&format!("<span class=\"n\">{}</span> <span class=\"m\">{} {}", esc(&node_title(n)), esc(&n.layer), esc(&n.kind)));
        if let Some(v) = &n.variety {
            o.push_str(&format!(", variety {}", esc(v)));
        }
        o.push_str("</span>");
        if let Some(cid) = n.id.strip_prefix("cid:") {
            o.push_str(&format!(" &middot; <a href=\"{}/p/{}\">BeatScript {}: replay or fork</a>", esc(origin), esc(cid), esc(&beatscript_serve::lineage::short_cid(cid))));
        } else if let Some(h) = n.id.strip_prefix("sha256:") {
            o.push_str(&format!(" <span class=\"m\">audio sha256:{}</span>", esc(&h[..12.min(h.len())])));
        }
        let facts: Vec<String> = DETAIL_KEYS.iter().filter_map(|k| n.details.get(*k).map(|v| format!("<li>{}: {}</li>", esc(k), esc(&val(v))))).collect();
        if !facts.is_empty() {
            o.push_str(&format!("<ul class=\"facts\">{}</ul>", facts.join("")));
        }
    }
    let state = n.licence.as_ref().map_or("unknown", |l| l.state.as_str());
    o.push_str(&format!("<div class=\"how\">own licence: {}</div>", esc(state)));
    for e in via {
        if n.private {
            continue;
        }
        let bits: Vec<String> = e.made_with.iter().map(|(k, v)| format!("{}={}", esc(k), esc(&val(v)))).collect();
        let contrib = if e.contributes.is_empty() { String::new() } else { format!(", contributes {}", esc(&e.contributes.join(","))) };
        o.push_str(&format!("<div class=\"how\">{} of {}{}{}</div>", esc(&e.kind), esc(&short_id(&e.from)), if bits.is_empty() { String::new() } else { format!(" ({})", bits.join(", ")) }, contrib));
    }
    o.push_str("</div>");
    o
}

fn short_id(id: &str) -> String {
    match id.split_once(':') {
        Some(("cid", v)) => beatscript_serve::lineage::short_cid(v),
        Some(("private", _)) => "a private step".to_string(),
        Some((k, v)) => format!("{k}:{}", &v[..8.min(v.len())]),
        None => id.to_string(),
    }
}

/// The lineage as nested lists from the roots down to the leaf (a cross is shown under each parent, its subtree once).
fn tree_html(origin: &str, r: &Record) -> String {
    let l = &r.bundle.lineage;
    let nodes: HashMap<&str, &Node> = l.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let mut kids: HashMap<&str, Vec<&Edge>> = HashMap::new();
    let mut parents: HashMap<&str, Vec<&Edge>> = HashMap::new();
    for e in &l.edges {
        kids.entry(e.from.as_str()).or_default().push(e);
        parents.entry(e.to.as_str()).or_default().push(e);
    }
    let roots: Vec<&str> = l.nodes.iter().map(|n| n.id.as_str()).filter(|n| !parents.contains_key(n)).collect();
    let mut shown = HashSet::new();
    let mut o = String::from("<ul class=\"tree\">");
    fn walk<'a>(origin: &str, id: &'a str, nodes: &HashMap<&str, &'a Node>, kids: &HashMap<&str, Vec<&'a Edge>>, parents: &HashMap<&str, Vec<&'a Edge>>, shown: &mut HashSet<&'a str>, leaf: &str, o: &mut String) {
        let Some(n) = nodes.get(id) else { return };
        let via = parents.get(id).cloned().unwrap_or_default();
        o.push_str("<li>");
        o.push_str(&node_html(origin, n, &via, leaf));
        if shown.insert(id) {
            if let Some(ks) = kids.get(id) {
                o.push_str("<ul>");
                for e in ks {
                    walk(origin, e.to.as_str(), nodes, kids, parents, shown, leaf, o);
                }
                o.push_str("</ul>");
            }
        } else {
            o.push_str("<div class=\"how\">(shown above)</div>");
        }
        o.push_str("</li>");
    }
    for root in roots {
        walk(origin, root, &nodes, &kids, &parents, &mut shown, &r.bundle.leaf, &mut o);
    }
    o.push_str("</ul>");
    o
}

pub fn track(origin: &str, r: &Record) -> String {
    let b = &r.bundle;
    let url = format!("{origin}/t/{}", r.sha256);
    let audio = format!("/t/{}/audio", r.sha256);
    let license_iri = if r.effective.state == "cc0" { Some("https://creativecommons.org/publicdomain/zero/1.0/") } else { None };
    let based_on: Vec<String> = b.lineage.nodes.iter().filter_map(|n| n.id.strip_prefix("cid:")).map(|c| format!("{origin}/p/{c}")).collect();
    let mut ld = json!({"@context": "https://schema.org", "@type": "MusicRecording", "@id": url, "name": b.title,
        "contentUrl": format!("{origin}{audio}"), "encodingFormat": b.audio.mime, "sha256": r.sha256,
        "byArtist": {"@type": "Person", "name": if b.author.is_empty() { "Likstatik" } else { &b.author }},
        "datePublished": crate::feedback::rfc3339(r.published_at), "isBasedOn": based_on});
    match license_iri {
        Some(l) => ld["license"] = json!(l),
        None => ld["license"] = json!(r.effective.licences.join("; ")),
    }
    let mut o = head(&b.title, &url, &ld);
    o.push_str(&format!("<h1>{}</h1>\n<p class=\"sub\">{} &middot; published {}</p>\n", esc(&b.title), esc(if b.author.is_empty() { "Likstatik" } else { &b.author }), esc(&crate::feedback::rfc3339(r.published_at)[..10])));
    o.push_str(&format!("<audio controls preload=\"none\" src=\"{audio}\"></audio>\n<p class=\"sub\"><a href=\"{audio}\">the audio</a> ({}, sha256 {})</p>\n", esc(&b.audio.mime), esc(&r.sha256)));
    let set_by = b.lineage.nodes.iter().find(|n| n.id == r.effective.set_by).map_or_else(|| r.effective.set_by.clone(), node_title);
    o.push_str(&format!("<h2>Licence</h2>\n<div class=\"lic\"><b>{}</b><div class=\"how\">why: {} (set by {})</div><div class=\"how\">The licence follows the tree: a track is the most restrictive of its own licence and every ancestor's.</div></div>\n",
        esc(&licence_words(&r.effective.state, &r.effective.licences)), esc(&r.effective.why), esc(&set_by)));
    if let Some(c) = &b.collection {
        o.push_str(&format!("<p class=\"sub\">in the collection <a href=\"/c/{0}\">{0}</a></p>\n", esc(&c.name)));
    }
    if !b.notes.is_empty() {
        o.push_str("<h2>Notes</h2>\n");
        for n in &b.notes {
            let on = b.lineage.nodes.iter().find(|x| x.id == n.node).map_or_else(|| n.node.clone(), node_title);
            o.push_str(&format!("<div class=\"note\"><b>{}</b> {}<div class=\"how\">on {}</div></div>\n", esc(&n.verdict), esc(&n.reason), esc(&on)));
        }
    }
    o.push_str("<h2>Lineage</h2>\n<p class=\"sub\">From the root down to this track. BeatScript steps link to their program, to replay or fork.</p>\n");
    o.push_str(&tree_html(origin, r));
    o.push_str(&format!("\n<p class=\"sub\"><a href=\"/t/{}.json\">the signed record</a></p>\n", esc(&r.sha256)));
    o.push_str(FOOT);
    o
}

/// The collection in BeatScript's album format, when every track's leaf is a BeatScript program; None otherwise.
pub fn album_text(col: &CollectionRec, tracks: &[Record]) -> Option<String> {
    if tracks.is_empty() || !tracks.iter().all(|r| r.bundle.leaf.starts_with("cid:")) {
        return None;
    }
    let q = |s: &str| s.replace(['"', '\n', '\r', '\\'], " ");
    let title = if col.title.is_empty() { col.name.clone() } else { col.title.clone() };
    let mut o = format!("album \"{}\" by \"Likstatik\" {{\n", q(&title));
    if !col.note.is_empty() {
        o.push_str(&format!("  note \"{}\"\n", q(&col.note)));
    }
    for r in tracks {
        o.push_str(&format!("  play {} \"{}\"\n", &r.bundle.leaf[4..], q(&r.bundle.title)));
    }
    o.push_str("}\n");
    Some(o)
}

pub fn collection(origin: &str, col: &CollectionRec, tracks: &[Record]) -> String {
    let title = if col.title.is_empty() { col.name.clone() } else { col.title.clone() };
    let url = format!("{origin}/c/{}", col.name);
    let ld = json!({"@context": "https://schema.org", "@type": "MusicPlaylist", "@id": url, "name": title, "numTracks": tracks.len(),
        "track": tracks.iter().map(|r| json!({"@type": "MusicRecording", "@id": format!("{origin}/t/{}", r.sha256), "name": r.bundle.title})).collect::<Vec<_>>()});
    let mut o = head(&title, &url, &ld);
    o.push_str(&format!("<h1>{}</h1>\n<p class=\"sub\">a collection by Likstatik &middot; {} tracks</p>\n", esc(&title), tracks.len()));
    if !col.note.is_empty() {
        o.push_str(&format!("<div class=\"note\">{}</div>\n", esc(&col.note)));
    }
    o.push_str("<ol class=\"tracks\">\n");
    for r in tracks {
        let notes: Vec<String> = r.bundle.notes.iter().map(|n| format!("<div class=\"how\">{}: {}</div>", esc(&n.verdict), esc(&n.reason))).collect();
        o.push_str(&format!("<li><a href=\"/t/{0}\">{1}</a> <span class=\"m\">{2}</span><audio controls preload=\"none\" src=\"/t/{0}/audio\"></audio>{3}</li>\n",
            esc(&r.sha256), esc(&r.bundle.title), esc(&licence_words(&r.effective.state, &r.effective.licences)), notes.join("")));
    }
    o.push_str("</ol>\n");
    if let Some(a) = album_text(col, tracks) {
        o.push_str("<h2>As a BeatScript album</h2>\n<pre class=\"album\">");
        o.push_str(&esc(&a));
        o.push_str("</pre>\n");
    }
    o.push_str(&format!("<p class=\"sub\"><a href=\"/c/{}.json\">this collection as JSON</a></p>\n", esc(&col.name)));
    o.push_str(FOOT);
    o
}
