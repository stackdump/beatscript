//! The artist page (`/a/<slug>`) and a take's page (`/a/<slug>/<sha256>`): plain HTML that reads without JavaScript, the
//! lineage page's stylesheet plus [`STYLE`], under the site's CSP (`style-src 'self'`, `media-src 'self'`, `img-src 'self'`).
//! Each page carries its JSON-LD (schema.org: a `MusicGroup` and its `MusicRecording`s; each take `isBasedOn` its program,
//! by the program IRI the rest of the site uses, and on the program it was made from).

use serde_json::{json, Value};

use super::{source_program, Artist, Receipt, Record, CC0_IRI};

pub const STYLE: &str = "audio{width:100%;margin:10px 0}\n.artist{display:flex;gap:18px;align-items:center;margin:0 0 18px}\n.artist img{width:96px;height:96px;border:1px solid #1d2a42;border-radius:10px;background:#fff}\n.take{border:1px solid #1d2a42;border-radius:10px;padding:12px 16px;margin:14px 0;background:#0b1220}\n.take h2{margin:0 0 4px;text-transform:none;letter-spacing:0;color:#e6ecf5;font-size:1.05rem}\ndl.receipt{display:grid;grid-template-columns:max-content 1fr;gap:2px 14px;margin:8px 0;font-size:.88rem}\ndl.receipt dt{color:#8d9bb5}dl.receipt dd{margin:0;color:#c9d4e6;overflow-wrap:anywhere}\npre.program{white-space:pre-wrap;overflow-wrap:anywhere;background:#070b12;border:1px solid #1d2a42;border-radius:8px;padding:8px 12px;font-size:.82rem}\n.how{color:#8d9bb5;font-size:.88rem}\n.lic b{color:#a3e635}\n";

fn esc(s: &str) -> String {
    beatscript_serve::lineage::page::esc(s)
}

fn head(title: &str, canonical: &str, ld: &Value) -> String {
    let t = esc(title);
    let c = esc(canonical);
    let ld = serde_json::to_string(ld).unwrap().replace('<', "\\u003c").replace('>', "\\u003e").replace('&', "\\u0026");
    format!("<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{t}</title>\n<link rel=\"canonical\" href=\"{c}\">\n<meta property=\"og:title\" content=\"{t}\">\n<meta property=\"og:url\" content=\"{c}\">\n<meta property=\"og:type\" content=\"music.song\">\n<meta property=\"og:site_name\" content=\"BeatScript\">\n<link rel=\"license\" href=\"{CC0_IRI}\">\n<script type=\"application/ld+json\">{ld}</script>\n<link rel=\"stylesheet\" href=\"/lineage.css\">\n<link rel=\"stylesheet\" href=\"/artists.css\">\n</head>\n<body>\n<main>\n")
}

const FOOT: &str = "</main>\n<footer class=\"rights\"><a href=\"/authorship\">Authorship and rights</a> &middot; <a href=\"/api/artists\">artists as data</a> &middot; <a href=\"https://github.com/stackdump/beatscript\">source</a></footer>\n</body>\n</html>\n";

/// A plain black-and-white wordmark of the name: the logo until the artist's own is configured.
pub fn wordmark(name: &str) -> String {
    let n = esc(&name.to_uppercase());
    let size = if name.chars().count() > 9 { 18 } else { 22 };
    format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 200 200\" role=\"img\" aria-label=\"{n}\"><rect width=\"200\" height=\"200\" fill=\"#000\"/><rect x=\"10\" y=\"10\" width=\"180\" height=\"180\" fill=\"none\" stroke=\"#fff\" stroke-width=\"4\"/><text x=\"100\" y=\"108\" fill=\"#fff\" font-family=\"Helvetica, Arial, sans-serif\" font-size=\"{size}\" font-weight=\"700\" letter-spacing=\"3\" text-anchor=\"middle\">{n}</text></svg>\n")
}

fn duration(s: Option<f64>) -> Option<String> {
    let s = s.filter(|s| s.is_finite() && *s > 0.0)?;
    let total = s.round() as u64;
    Some(format!("PT{}M{}S", total / 60, total % 60))
}

fn source_words(r: &Receipt) -> Option<String> {
    let s = r.source.as_ref()?.as_object()?;
    let (k, v) = s.iter().next()?;
    let v = v.as_str().unwrap_or("");
    Some(match k.as_str() {
        "program" => format!("program {v}"),
        "gen" => format!("the seeded generator: {v}"),
        "section" => format!("section {v} of the program"),
        "deck" => format!("deck {v}"),
        "sample" => format!("sample {v} of the program"),
        other => format!("{other} {v}"),
    })
}

/// The receipt as (label, value) rows, in the order the line is read.
pub fn receipt_rows(r: &Receipt) -> Vec<(&'static str, String)> {
    let mut o: Vec<(&'static str, String)> = vec![("mode", r.mode.clone())];
    if let Some(s) = source_words(r) {
        o.push(("source", s));
    }
    if let Some(c) = &r.caption {
        o.push(("caption", c.clone()));
    }
    o.push(("seed", r.seed.to_string()));
    if r.round.is_some() || r.take.is_some() || r.take_seed.is_some() {
        let mut k = format!("round {}, take {}", r.round.unwrap_or(0), r.take.unwrap_or(0));
        if let Some(s) = r.take_seed {
            k.push_str(&format!(", seed {s}"));
        }
        o.push(("kept", k));
    }
    if let Some(v) = r.strength {
        o.push(("strength", v.to_string()));
    }
    if let Some(v) = r.steps {
        o.push(("steps", v.to_string()));
    }
    if let Some(v) = r.shift {
        o.push(("shift", v.to_string()));
    }
    if let Some([a, b]) = r.crop {
        o.push(("crop", format!("beats {a}..{b}")));
    }
    if let Some(v) = &r.voice {
        o.push(("voice", if v == "none" { "none (instrumental)".into() } else { v.clone() }));
    }
    if let Some(v) = &r.gate {
        o.push(("gate", v.clone()));
    }
    o.push(("model revision", r.model_rev.clone()));
    if let Some(m) = &r.measured {
        let mut bits = Vec::new();
        if let Some(k) = &m.key {
            bits.push(k.clone());
        }
        if let Some(b) = m.bpm {
            bits.push(format!("{b} BPM"));
        }
        if !bits.is_empty() {
            o.push(("measured", bits.join(", ")));
        }
    }
    if let Some(m) = &r.master {
        o.push(("mastered", m.clone()));
    }
    o.push(("request", r.request.clone()));
    o
}

fn take_ld(origin: &str, a: &Artist, r: &Record) -> Value {
    let b = &r.bundle;
    let url = format!("{origin}/a/{}/{}", a.slug, r.sha256);
    let mut based_on = vec![json!({"@type": "SoftwareSourceCode", "@id": format!("{}{}", djlive::progld::IRI_PREFIX, b.cid), "identifier": b.cid, "programmingLanguage": "BeatScript", "text": b.program, "license": CC0_IRI})];
    if let Some(src) = source_program(&b.receipt) {
        based_on.push(json!({"@id": format!("{}{src}", djlive::progld::IRI_PREFIX), "url": format!("{origin}/p/{src}")}));
    }
    let props: Vec<Value> = receipt_rows(&b.receipt).into_iter().map(|(k, v)| json!({"@type": "PropertyValue", "name": k, "value": v})).collect();
    let mut ld = json!({"@type": "MusicRecording", "@id": url, "url": url, "name": b.title,
        "byArtist": {"@type": "MusicGroup", "@id": format!("{origin}/a/{}", a.slug), "name": a.name},
        "contentUrl": format!("{origin}/a/{}/{}/audio", a.slug, r.sha256), "encodingFormat": b.audio.mime, "sha256": r.sha256,
        "license": CC0_IRI, "datePublished": crate::feedback::rfc3339(r.published_at), "isBasedOn": based_on,
        "additionalProperty": props});
    if let Some(d) = duration(b.audio.seconds) {
        ld["duration"] = json!(d);
    }
    if !b.note.is_empty() {
        ld["description"] = json!(b.note);
    }
    ld
}

pub fn artist_ld(origin: &str, a: &Artist, takes: &[Record]) -> Value {
    let url = format!("{origin}/a/{}", a.slug);
    let mut ld = json!({"@context": "https://schema.org", "@type": "MusicGroup", "@id": url, "url": url, "name": a.name,
        "logo": format!("{url}/logo.svg"), "image": format!("{url}/logo.svg"),
        "track": takes.iter().map(|r| take_ld(origin, a, r)).collect::<Vec<_>>()});
    if !a.about.is_empty() {
        ld["description"] = json!(a.about);
    }
    if !a.same_as.is_empty() {
        ld["sameAs"] = json!(a.same_as);
    }
    ld
}

fn take_html(origin: &str, a: &Artist, r: &Record, own_page: bool) -> String {
    let b = &r.bundle;
    let page = format!("/a/{}/{}", a.slug, r.sha256);
    let audio = format!("{page}/audio");
    let mut o = String::from("<article class=\"take\">");
    if own_page {
        o.push_str(&format!("<p class=\"sub\">by <a href=\"/a/{}\">{}</a> &middot; published {}</p>", esc(&a.slug), esc(&a.name), esc(&crate::feedback::rfc3339(r.published_at)[..10])));
    } else {
        o.push_str(&format!("<h2><a href=\"{page}\">{}</a></h2><p class=\"sub\">published {}</p>", esc(&b.title), esc(&crate::feedback::rfc3339(r.published_at)[..10])));
    }
    o.push_str(&format!("<audio controls preload=\"none\" src=\"{audio}\"></audio>"));
    if !b.note.is_empty() {
        o.push_str(&format!("<p>{}</p>", esc(&b.note)));
    }
    o.push_str(&format!("<p class=\"lic\"><b>CC0 1.0</b>: no rights reserved. <span class=\"how\"><a href=\"{audio}\">the audio</a> ({}, sha256 {})</span></p>", esc(&b.audio.mime), esc(&r.sha256[..16])));
    o.push_str("<p class=\"how\">Made with ACE-Step on the desktop booth. The take is what plays here: the program's generated sample needs the desktop booth to be made again, and the receipt below is everything it was made with, so anyone can run it again on a booth of their own.</p>");
    o.push_str("<dl class=\"receipt\">");
    for (k, v) in receipt_rows(&b.receipt) {
        o.push_str(&format!("<dt>{}</dt><dd>{}</dd>", esc(k), esc(&v)));
    }
    o.push_str("</dl>");
    let mut links = vec![format!("program {}", esc(&beatscript_serve::lineage::short_cid(&b.cid)))];
    if let Some(src) = source_program(&b.receipt) {
        links.push(format!("made from <a href=\"{0}/p/{1}\">program {2}</a> (<a href=\"{0}/p/{1}/tree\">its lineage</a>)", esc(origin), esc(src), esc(&beatscript_serve::lineage::short_cid(src))));
    }
    if own_page {
        links.push(format!("<a href=\"{page}.json\">the signed record</a>"));
    }
    o.push_str(&format!("<p class=\"how\">{}</p>", links.join(" &middot; ")));
    o.push_str(&format!("<details{}><summary>The program</summary><pre class=\"program\">{}</pre></details>", if own_page { " open" } else { "" }, esc(&b.program)));
    o.push_str("</article>\n");
    o
}

pub fn artist(origin: &str, a: &Artist, takes: &[Record]) -> String {
    let url = format!("{origin}/a/{}", a.slug);
    let mut o = head(&a.name, &url, &artist_ld(origin, a, takes));
    o.push_str(&format!("<div class=\"artist\"><img src=\"/a/{0}/logo.svg\" alt=\"{1} logo\" width=\"96\" height=\"96\"><div><h1>{1}</h1><p class=\"sub\">{2} published {3}</p></div></div>\n",
        esc(&a.slug), esc(&a.name), takes.len(), if takes.len() == 1 { "track" } else { "tracks" }));
    if !a.about.is_empty() {
        o.push_str(&format!("<p>{}</p>\n", esc(&a.about)));
    }
    if takes.is_empty() {
        o.push_str("<p class=\"sub\">Nothing published yet.</p>\n");
    }
    for r in takes {
        o.push_str(&take_html(origin, a, r, false));
    }
    o.push_str(&format!("<p class=\"sub\"><a href=\"/a/{0}.json\">this page as data</a> &middot; <a href=\"/a/{0}.jsonld\">as JSON-LD</a></p>\n", esc(&a.slug)));
    o.push_str(FOOT);
    o
}

pub fn take(origin: &str, a: &Artist, r: &Record) -> String {
    let url = format!("{origin}/a/{}/{}", a.slug, r.sha256);
    let mut ld = take_ld(origin, a, r);
    ld["@context"] = json!("https://schema.org");
    let mut o = head(&format!("{} by {}", r.bundle.title, a.name), &url, &ld);
    o.push_str(&format!("<h1>{}</h1>\n", esc(&r.bundle.title)));
    o.push_str(&take_html(origin, a, r, true));
    o.push_str(FOOT);
    o
}
