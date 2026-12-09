//! The server-rendered pages: `/p/<cid>/tree` and `/p/<a>/compare/<b>`. Plain HTML that reads without JavaScript,
//! with the same JSON-LD document a processor gets embedded in the head.

use serde_json::Value;

use super::{compare_url, tree_url, Change, Edge, Node, Tree};

/// `html/template`'s escaping of text and attribute values.
pub fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '&' => o.push_str("&amp;"),
            '\'' => o.push_str("&#39;"),
            '"' => o.push_str("&#34;"),
            c => o.push(c),
        }
    }
    o
}

/// A JSON-LD document inside `<script>`: `<`, `>` and `&` escaped so nothing in it can close the script.
fn script_json(v: &Value) -> String {
    serde_json::to_string(v).unwrap().replace('<', "\\u003c").replace('>', "\\u003e").replace('&', "\\u0026")
}

/// The pages' styles, served at [`STYLESHEET`] (the site's CSP is `style-src 'self'`: no inline `<style>`).
pub const STYLE: &str = ":root{color-scheme:dark}\nbody{margin:0;background:#070b12;color:#e6ecf5;font:16px/1.5 system-ui,-apple-system,Segoe UI,sans-serif}\nmain{width:min(94vw,820px);margin:0 auto;padding:28px 0 48px}\na{color:#5eead4;text-decoration:none}a:hover{text-decoration:underline}\nh1{font-size:1.35rem;margin:0 0 4px}h2{font-size:1rem;margin:28px 0 8px;color:#8d9bb5;text-transform:uppercase;letter-spacing:.06em}\np.sub{margin:0 0 12px;color:#8d9bb5}\n.node{border:1px solid #1d2a42;border-radius:10px;padding:10px 14px;margin:6px 0;background:#0b1220}\n.node.me{border-color:#5eead4;box-shadow:0 0 0 1px #5eead4 inset}\n.node .n{font-weight:600}.node .m{color:#8d9bb5;font-size:.88rem}\n.edge{margin:2px 0 2px 18px;padding:2px 0 2px 14px;border-left:2px solid #1d2a42;color:#c9d4e6;font-size:.9rem}\n.edge ul{margin:2px 0;padding-left:18px}.edge .same{color:#a3e635}\nul.tree{list-style:none;padding-left:0;margin:0}ul.tree ul{list-style:none;padding-left:22px;margin:0}\ntable{border-collapse:collapse;width:100%;font-size:.92rem}td,th{border-bottom:1px solid #1d2a42;padding:6px 8px;text-align:left;vertical-align:top}\n.none{color:#8d9bb5}\nfooter.rights{margin:2rem auto 1.5rem;padding:0 1rem;max-width:72rem;font-size:.85rem;opacity:.8}\n";

/// Where [`STYLE`] is served.
pub const STYLESHEET: &str = "/lineage.css";

fn head(title: &str, canonical: &str, ld: &Value) -> String {
    let t = esc(title);
    let c = esc(canonical);
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{t}</title>\n<link rel=\"canonical\" href=\"{c}\">\n<link rel=\"alternate\" type=\"application/ld+json\" href=\"{c}.jsonld\">\n<meta property=\"og:title\" content=\"{t}\">\n<meta property=\"og:url\" content=\"{c}\">\n<meta property=\"og:site_name\" content=\"BeatScript\">\n<script type=\"application/ld+json\">{}</script>\n<link rel=\"stylesheet\" href=\"{STYLESHEET}\">\n</head>\n<body>\n<main>\n",
        script_json(ld)
    )
}

/// The pages' end: the footer every page has (`crate::rights`), then the document's close.
const FOOT: &str = "</main>\n<footer class=\"rights\"><a href=\"/authorship\">Authorship and rights</a> &middot; <a href=\"https://github.com/stackdump/beatscript\">source</a> &middot; Code MIT &middot; programs CC0</footer>\n</body>\n</html>\n";

fn meta_line(n: &Node) -> String {
    let mut parts = Vec::new();
    if let Some(t) = n.tempo {
        parts.push(format!("{} BPM", fmt_num(t)));
    }
    if !n.key.is_empty() {
        parts.push(format!("key {}", n.key));
    }
    parts.push(n.license.clone());
    if n.example {
        parts.push("example".into());
    }
    if !n.credits.is_empty() {
        parts.push(format!("credits: {}", n.credits.join(", ")));
    }
    if !n.created.is_empty() {
        parts.push(n.created.chars().take(10).collect());
    }
    parts.push(match n.fork_count {
        0 => "no forks".into(),
        1 => "1 fork".into(),
        k => format!("{k} forks"),
    });
    // its lineage: a cross, its variety, the curator's verdict
    if n.is_cross() {
        parts.push(format!("cross of {}", n.parents().len()));
    }
    if !n.origins.variety.is_empty() {
        parts.push(format!("variety {}", n.origins.variety));
    }
    if !n.origins.verdict.is_empty() {
        parts.push(verdict_word(&n.origins.verdict).to_string());
    }
    esc(&parts.join(" · "))
}

fn verdict_word(v: &str) -> &'static str {
    match v {
        "star" => "★ starred",
        "keep" => "kept",
        "drop" => "dropped",
        _ => "",
    }
}

/// What a lineage edge says: its kind, what the parent gives, the stems, the verdict.
fn edge_words(e: &Edge) -> String {
    let mut w = match e.kind.as_str() {
        "fork" => "forked".to_string(),
        "cut" => "cut from".to_string(),
        "graft" => "grafted from".to_string(),
        "take" => "cut from a take".to_string(),
        "split" => "cut from a split stem".to_string(),
        k => k.to_string(),
    };
    if !e.contributes.is_empty() {
        w.push_str(&format!(" · gives {}", e.contributes.join(", ")));
    }
    if !e.stems.is_empty() {
        w.push_str(&format!(" · stems {}", e.stems.join(", ")));
    }
    if !e.verdict.is_empty() {
        w.push_str(&format!(" · {}", verdict_word(&e.verdict)));
    }
    w
}

/// A lineage edge (not a plain fork), with the musical change when there is one.
fn lineage_edge_html(origin: &str, e: &Edge) -> String {
    let cmp = if super::is_cid(&e.from) { format!(" <a href=\"{}\">compare</a>", esc(&compare_url(origin, &e.from, &e.to))) } else { String::new() };
    let lines = match &e.change {
        Some(c) if c.same => " <span class=\"same\">the same song</span>".to_string(),
        Some(c) => lines_html(c),
        None => String::new(),
    };
    format!("<div class=\"edge\">{}{cmp}{lines}</div>\n", esc(&edge_words(e)))
}

/// A material node (an ACE-prompt root, a take, a split stem): what it is, and its id.
fn material_html(m: &super::Material) -> String {
    let what = match (&m.ace, m.class) {
        (Some(a), _) => {
            let mut d = vec![format!("“{}”", a.prompt)];
            if !a.model.is_empty() {
                d.push(a.model.clone());
            }
            d.push(format!("mode {}", a.mode));
            if !a.seed.is_null() {
                d.push(format!("seed {}", a.seed.as_u64().map_or_else(|| a.seed.as_str().unwrap_or("").to_string(), |n| n.to_string())));
            }
            format!("ACE prompt {}", d.join(" · "))
        }
        (None, "ns:Take") => "ACE take".to_string(),
        (None, "ns:SplitStem") => "split stem".to_string(),
        _ => "stem".to_string(),
    };
    let mut meta = Vec::new();
    if !m.stems.is_empty() {
        meta.push(m.stems.join(", "));
    }
    if let Some((p, from)) = &m.grew_from {
        meta.push(format!("{} {}", if *p == "ns:takeOf" { "take of" } else { "split from" }, super::short_cid(from)));
    }
    for v in &m.verdicts {
        meta.push(verdict_word(v).to_string());
    }
    format!(
        "<div class=\"node material\"><span class=\"n\">{}</span> <span class=\"m\">{}</span><br><span class=\"m\"><code>{}</code></span></div>\n",
        esc(&what),
        esc(&meta.join(" · ")),
        esc(&super::short_cid(&m.id))
    )
}

fn fmt_num(x: f64) -> String {
    if x.fract() == 0.0 {
        format!("{}", x as i64)
    } else {
        format!("{x}")
    }
}

fn node_html(origin: &str, n: &Node, me: bool) -> String {
    let cls = if me { "node me" } else { "node" };
    let tree = if me { String::new() } else { format!(" · <a href=\"{}\">tree</a>", esc(&tree_url(origin, &n.cid))) };
    format!(
        "<div class=\"{cls}\"><a class=\"n\" href=\"{}\">{}</a> <span class=\"m\">{}</span><br><span class=\"m\"><code>{}</code> · <a href=\"/#{}\">open</a>{tree}</span></div>\n",
        esc(&format!("{origin}/p/{}", n.cid)),
        esc(&n.label()),
        meta_line(n),
        esc(&super::short_cid(&n.cid)),
        esc(&n.cid),
    )
}

/// What changed on an edge, as the lines under it.
fn change_html(origin: &str, e: &Edge) -> String {
    let cmp = format!(" <a href=\"{}\">compare</a>", esc(&compare_url(origin, &e.from, &e.to)));
    if e.renamed {
        return format!("<div class=\"edge\"><span class=\"same\">{}</span> (a new CID, not a fork){cmp}</div>\n", esc(super::RENAMED_LABEL));
    }
    match &e.change {
        None => format!("<div class=\"edge\"><span class=\"none\">forked (what changed is not worked out yet)</span>{cmp}</div>\n"),
        Some(c) if c.same => format!("<div class=\"edge\"><span class=\"same\">the same song</span> (rewritten, not changed){cmp}</div>\n"),
        Some(c) => {
            let mut s = String::from("<div class=\"edge\">forked:");
            s.push_str(&cmp);
            s.push_str(&lines_html(c));
            s.push_str("</div>\n");
            s
        }
    }
}

fn lines_html(c: &Change) -> String {
    if c.summary.is_empty() {
        return format!("<ul><li>{}</li></ul>", esc(&c.why));
    }
    let mut s = String::from("<ul>");
    for l in c.summary.iter().take(12) {
        s.push_str(&format!("<li>{}</li>", esc(l)));
    }
    if c.summary.len() > 12 {
        s.push_str(&format!("<li class=\"none\">and {} more</li>", c.summary.len() - 12));
    }
    s.push_str("</ul>");
    s
}

/// The forks of `at` in the tree, nested.
fn forks_html(origin: &str, t: &Tree, at: &str, out: &mut String) {
    let kids: Vec<&Node> = t.forks.iter().filter(|n| n.forked_from == at).collect();
    if kids.is_empty() {
        return;
    }
    out.push_str("<ul class=\"tree\">\n");
    for k in kids {
        out.push_str("<li>");
        if let Some(e) = t.edge_to(&k.cid) {
            out.push_str(&change_html(origin, e));
        }
        out.push_str(&node_html(origin, k, false));
        forks_html(origin, t, &k.cid, out);
        out.push_str("</li>\n");
    }
    out.push_str("</ul>\n");
}

/// `/p/<cid>/tree`.
pub fn tree_page(origin: &str, t: &Tree, ld: &Value) -> String {
    let r = &t.root;
    let title = format!("{} — family tree · BeatScript", r.label());
    let mut s = head(&title, &tree_url(origin, &r.cid), ld);
    s.push_str(&format!("<h1>{}</h1>\n", esc(&r.label())));
    let fc = match r.fork_count {
        0 => "no forks yet".to_string(),
        1 => "1 fork".to_string(),
        k => format!("{k} forks"),
    };
    let desc = if t.forks.len() > r.fork_count { format!("{fc}, {} in all generations", t.forks.len()) } else { fc };
    s.push_str(&format!("<p class=\"sub\">Family tree · {} · {} · <a href=\"{}\">the program</a></p>\n", esc(&desc), plural(t.ancestors.len(), "ancestor"), esc(&format!("{origin}/p/{}", r.cid))));
    s.push_str(&renamed_note(origin, r));
    s.push_str("<h2>Lineage</h2>\n");
    if t.ancestors_cut {
        s.push_str("<p class=\"none\">Forked from a program that is not public here.</p>\n");
    } else if t.ancestors.is_empty() {
        s.push_str("<p class=\"none\">An original: it was not forked from anything.</p>\n");
    }
    for a in t.ancestors.iter().rev() {
        s.push_str(&node_html(origin, a, false));
        let child = t.edges.iter().find(|e| e.from == a.cid && (e.to == r.cid || t.ancestors.iter().any(|x| x.cid == e.to)));
        if let Some(e) = child {
            s.push_str(&change_html(origin, e));
        }
    }
    s.push_str(&node_html(origin, r, true));
    let mut f = String::new();
    forks_html(origin, t, &r.cid, &mut f);
    s.push_str(&f);
    if !t.siblings.is_empty() {
        s.push_str("<h2>Siblings</h2>\n<p class=\"sub\">Other forks of the same parent.</p>\n");
        for n in &t.siblings {
            if let Some(e) = t.edge_to(&n.cid) {
                s.push_str(&change_html(origin, e));
            }
            s.push_str(&node_html(origin, n, false));
        }
    }
    s.push_str(&lineage_html(origin, t));
    if t.truncated {
        s.push_str("<p class=\"none\">This tree is large; only part of it is shown.</p>\n");
    }
    s.push_str(&format!("<p class=\"sub\">Also as <a href=\"{}.jsonld\">JSON-LD</a>.</p>\n", esc(&tree_url(origin, &r.cid))));
    s.push_str(FOOT);
    s
}

/// The lineage sections: the roots the program grows from, its parents (programs and stems), what grew from it, the rest of its
/// trees and their varieties. Nothing for a program with no lineage lines and nothing grown from it.
fn lineage_html(origin: &str, t: &Tree) -> String {
    let r = &t.root;
    let material = t.material();
    let mut s = String::new();
    let ace: Vec<&super::Material> = material.iter().filter(|m| m.class == "ns:Root").collect();
    if !ace.is_empty() || !t.roots.is_empty() || (r.is_root() && (!t.grown.is_empty() || r.fork_count > 0)) {
        s.push_str("<h2>Roots</h2>\n<p class=\"sub\">Where its trees start: an ACE prompt or a BeatScript program.</p>\n");
        if r.is_root() {
            s.push_str("<p class=\"none\">A root: this program is the mother of its tree.</p>\n");
        }
        for m in &ace {
            s.push_str(&material_html(m));
        }
        for n in &t.roots {
            s.push_str(&node_html(origin, n, false));
        }
    }
    let ins: Vec<&Edge> = t.edges_to(&r.cid).filter(|e| !e.renamed && !(e.from == r.forked_from && e.kind == "fork" && e.contributes.is_empty())).collect();
    if !ins.is_empty() {
        let title = if r.is_cross() { format!("Grew from (a cross of {})", r.parents().len()) } else { "Grew from".to_string() };
        s.push_str(&format!("<h2>{}</h2>\n", esc(&title)));
        for e in ins {
            s.push_str(&lineage_edge_html(origin, e));
            match t.all().into_iter().find(|n| n.cid == e.from) {
                Some(n) => s.push_str(&node_html(origin, n, false)),
                None => {
                    if let Some(m) = material.iter().find(|m| m.id == e.from) {
                        s.push_str(&material_html(m));
                    }
                }
            }
        }
    }
    let stems: Vec<&super::Material> = material.iter().filter(|m| m.class != "ns:Root").collect();
    if !stems.is_empty() {
        s.push_str("<h2>Stems</h2>\n<p class=\"sub\">ACE takes and the stems split from them, which leaves are cut from.</p>\n");
        for m in stems {
            s.push_str(&material_html(m));
        }
    }
    if !t.grown.is_empty() {
        s.push_str("<h2>Grown from it</h2>\n<p class=\"sub\">Programs cut, grafted or crossed from this one, or rooted in it.</p>\n");
        for n in &t.grown {
            if let Some(e) = t.edges_to(&n.cid).find(|e| e.from == r.cid) {
                s.push_str(&lineage_edge_html(origin, e));
            }
            s.push_str(&node_html(origin, n, false));
        }
    }
    if !t.kin.is_empty() {
        s.push_str("<h2>In the same tree</h2>\n");
        for n in &t.kin {
            s.push_str(&node_html(origin, n, false));
        }
    }
    let mut varieties: Vec<(String, Vec<&Node>)> = Vec::new();
    for n in t.all() {
        if n.origins.variety.is_empty() {
            continue;
        }
        match varieties.iter_mut().find(|(v, _)| *v == n.origins.variety) {
            Some((_, m)) => m.push(n),
            None => varieties.push((n.origins.variety.clone(), vec![n])),
        }
    }
    if !varieties.is_empty() {
        s.push_str("<h2>Varieties</h2>\n<p class=\"sub\">Lines of leaves from one fork.</p>\n<ul>\n");
        for (v, members) in varieties {
            let links: Vec<String> = members.iter().map(|n| format!("<a href=\"{}\">{}</a>", esc(&format!("{origin}/p/{}", n.cid)), esc(&n.label()))).collect();
            s.push_str(&format!("<li><b>{}</b>: {}</li>\n", esc(&v), links.join(", ")));
        }
        s.push_str("</ul>\n");
    }
    s
}

fn plural(n: usize, w: &str) -> String {
    match n {
        0 => format!("no {w}s"),
        1 => format!("1 {w}"),
        k => format!("{k} {w}s"),
    }
}

/// `/p/<a>/compare/<b>`.
pub fn compare_page(origin: &str, a: &Node, b: &Node, c: Option<&Change>, ld: &Value) -> String {
    let title = format!("{} → {} · BeatScript", a.label(), b.label());
    let mut s = head(&title, &compare_url(origin, &a.cid, &b.cid), ld);
    s.push_str(&format!("<h1>Compare</h1>\n<p class=\"sub\">What changed in music from the first program to the second. <a href=\"{}\">Swap</a></p>\n", esc(&compare_url(origin, &b.cid, &a.cid))));
    s.push_str(&node_html(origin, a, false));
    match c {
        None => s.push_str("<div class=\"edge\"><span class=\"none\">These two could not be compared.</span></div>\n"),
        Some(c) if c.text_same => s.push_str("<div class=\"edge\"><span class=\"same\">the same program</span></div>\n"),
        Some(c) if c.same => s.push_str(&format!("<div class=\"edge\"><span class=\"same\">the same song</span>: {}</div>\n", esc(&c.why))),
        Some(c) => s.push_str(&format!("<div class=\"edge\">{}</div>\n", lines_html(c))),
    }
    s.push_str(&node_html(origin, b, false));
    if let Some(song) = c.and_then(|c| c.report["diff"]["song"].as_array().cloned()).filter(|x| !x.is_empty()) {
        s.push_str("<h2>Song settings</h2>\n<table><tr><th>setting</th><th>first</th><th>second</th></tr>\n");
        for x in song {
            let show = |v: &Value| match v {
                Value::Null => "none".to_string(),
                Value::String(s) => s.clone(),
                o => o.to_string(),
            };
            s.push_str(&format!("<tr><td>{}</td><td>{}</td><td>{}</td></tr>\n", esc(x["field"].as_str().unwrap_or("")), esc(&show(&x["old"])), esc(&show(&x["new"]))));
        }
        s.push_str("</table>\n");
    }
    s.push_str(&format!("<p class=\"sub\">Also as <a href=\"{}.jsonld\">JSON-LD</a>.</p>\n", esc(&compare_url(origin, &a.cid, &b.cid))));
    s.push_str(FOOT);
    s
}

/// The page for a CID with no tree to show: unknown here, or not public. The same words for both, so a private
/// program's existence is not told.
pub fn missing_page(origin: &str) -> String {
    let ld = serde_json::json!({});
    let mut s = head("Not found · BeatScript", &format!("{origin}/"), &ld);
    s.push_str("<h1>No such program here</h1>\n<p class=\"sub\">No public program with that CID is stored on this site.</p>\n<p><a href=\"/\">Open BeatScript</a></p>\n");
    s.push_str(FOOT);
    s
}

/// What the tree page says of a program that has a twin: the BeatScript 2 one for an old program, the old CID for a new one.
fn renamed_note(origin: &str, n: &Node) -> String {
    if !n.renamed_to.is_empty() {
        return format!(
            "<p class=\"sub renamed\">This is the BeatScript 1 spelling. The same program in BeatScript 2 is <a href=\"{}\"><code>{}</code></a> (<a href=\"{}\">its tree</a>): the same music, a new CID.</p>\n",
            esc(&format!("{origin}/p/{}", n.renamed_to)),
            esc(&super::short_cid(&n.renamed_to)),
            esc(&tree_url(origin, &n.renamed_to))
        );
    }
    if !n.renamed_from.is_empty() {
        return format!("<p class=\"sub renamed\">Renamed from BeatScript 1 <code>{}</code>: the same music, a new CID. Links to the old CID still open.</p>\n", esc(&super::short_cid(&n.renamed_from)));
    }
    String::new()
}

/// A program page (`/p/<cid>`) with a line saying it has a twin, before `</main>`: for a BeatScript 1 program (`newer` true),
/// the link to the same program in BeatScript 2; for a BeatScript 2 one, the legacy CID it was renamed from.
pub fn with_renamed_line(html: &str, cid: &str, twin: &str, newer: bool) -> String {
    let line = if newer {
        format!("<p class=\"lineage renamed\">BeatScript 2: this program is <a href=\"/p/{}\"><code>{}</code></a> now, the same music under a new CID.</p>\n", esc(twin), esc(&super::short_cid(twin)))
    } else {
        format!("<p class=\"lineage renamed\">Renamed from BeatScript 1 <code>{}</code> (<a href=\"/p/{}/tree\">family tree</a>): the same music, a new CID.</p>\n", esc(&super::short_cid(twin)), esc(cid))
    };
    match html.rfind("</main>") {
        Some(at) => format!("{}{line}{}", &html[..at], &html[at..]),
        None => html.to_string(),
    }
}

/// A program page (`/p/<cid>`) with a line naming its forks and linking its family tree, before `</main>`.
pub fn with_fork_line(html: &str, cid: &str, forks: usize) -> String {
    let n = match forks {
        0 => "no forks yet".to_string(),
        1 => "1 fork".to_string(),
        k => format!("{k} forks"),
    };
    let line = format!("<p class=\"lineage\"><a href=\"/p/{}/tree\">Family tree</a> · {n}</p>\n", esc(cid));
    match html.rfind("</main>") {
        Some(at) => format!("{}{line}{}", &html[..at], &html[at..]),
        None => html.to_string(),
    }
}
