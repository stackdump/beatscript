//! The static site (`-web`, the Go server's `handleStatic`) and the public examples (`GET /api/examples`,
//! `GET /examples/<name>.beatscript`, `docs.LoadExampleSet`).
//!
//! Static, as Go serves it: GET and HEAD only (else 405 JSON with `Allow`), `/` and `/p` are `index.html`, a path
//! with a dotted segment or outside the directory is a 404 JSON, a directory is its `index.html`, `Cache-Control:
//! no-cache` and a content ETag (sha256, 12 bytes, cached by size and mtime), `http.ServeContent`'s Range and
//! If-None-Match, no Last-Modified. `/` and `/p` carry the generic share card (`card.InjectGeneric`).
//!
//! Beyond Go's, for a cold start (R8, plan item 10b):
//! - a file asked for as `?v=<its ETag>` (the 24 hex digits) is `Cache-Control: public, max-age=31536000, immutable`:
//!   that URL can only ever name these bytes. Any other `v`, or none, is `no-cache` as before.
//! - `/` and `/p` carry `<link rel="preload" … data-beatscript-wasm>` for `wasm/beatscript_bg.wasm?v=<ETag>`, so the
//!   module's 9 MB start downloading while the HTML is parsed, not after the import chain main.js → app.js → wasm.js →
//!   beatscript.js; `js/wasm.js` fetches the URL the link names (and the browser caches it for good).
//! - text (js, css, json, svg, md, …) of 1 KB or more is gzipped here for a client that takes gzip (nginx's proxy does
//!   not: no `gzip_proxied`), cached by ETag. The wasm keeps its precompressed sidecars.
//!
//! The installed app (R15, plan item 10a): `/sw.js` is served with its precache list written in ([`Static::sw_script`]):
//! the app shell ([`SHELL_DIRS`], [`SHELL_FILES`]), each file at the URL that names its bytes (`?v=<ETag>`, from the same
//! `file_tag`). One source: a changed file is a changed list, so a changed sw.js, which is how a browser hears of an update.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use axum::body::Body;
use axum::http::{header, HeaderMap, HeaderValue, Method, Response};
use bytes::Bytes;
use serde_json::{json, Value};

use crate::content;
use crate::{go_json, go_num, ApiError};

// ---------- examples ----------

#[derive(Clone, Debug)]
pub struct Example {
    pub name: String,
    pub title: String,
    pub description: String,
    pub cid: String,
    pub bpm: f64,
    pub bars: i64,
    pub license: String,
}

impl Example {
    /// `api.Example` as encoding/json writes it (field order, `omitempty` on bpm and bars).
    pub fn json(&self) -> Value {
        let mut m = serde_json::Map::new();
        m.insert("name".into(), json!(self.name));
        m.insert("title".into(), json!(self.title));
        m.insert("description".into(), json!(self.description));
        m.insert("cid".into(), json!(self.cid));
        if self.bpm != 0.0 {
            m.insert("bpm".into(), go_num(self.bpm));
        }
        if self.bars != 0 {
            m.insert("bars".into(), json!(self.bars));
        }
        m.insert("license".into(), json!(self.license));
        Value::Object(m)
    }
}

#[derive(Default)]
pub struct Examples {
    pub list: Vec<Example>,
    pub text: HashMap<String, String>,
}

impl Examples {
    /// The meta an example answers with (`api.Meta`), and the `# from:` lines its file says it vendored as `based_on` (what a
    /// save of that text would keep, gate::write_program), so every read of an example agrees with lineage, which counts them.
    pub fn meta(&self, e: &Example) -> Value {
        let mut m = json!({"license": e.license, "visibility": "public", "name": e.name, "source": "example"});
        let lines = self.based_on(&e.name);
        if !lines.is_empty() {
            m["based_on"] = json!(lines);
        }
        m
    }

    /// The `# from:` lines of the example `name`'s file (djlive refs::from_lines).
    pub fn based_on(&self, name: &str) -> Vec<String> {
        self.text.get(name).map(|t| djlive::refs::from_lines(t)).unwrap_or_default()
    }
}

fn example_name_ok(n: &str) -> bool {
    let b = n.as_bytes();
    !b.is_empty() && b.len() <= 64 && matches!(b[0], b'a'..=b'z' | b'0'..=b'9') && b.iter().all(|c| matches!(c, b'a'..=b'z' | b'0'..=b'9' | b'.' | b'_' | b'-'))
}

/// `docs.LoadExampleSet` + `server.loadExamples`: index.json order, each program checked; a missing directory is a
/// warning (no examples), anything else wrong is an error (Go refuses to start).
pub fn load_examples(dir: Option<&Path>) -> Result<(Examples, Vec<String>), String> {
    let mut set = Examples::default();
    let Some(dir) = dir else { return Ok((set, Vec::new())) };
    let raw = match std::fs::read(dir.join("index.json")) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok((set, vec![format!("no examples: examples: {e}")])),
        Err(e) => return Err(format!("examples: {e}")),
    };
    let idx: Vec<Value> = serde_json::from_slice(&raw).map_err(|e| format!("examples: index.json: {e}"))?;
    for ie in idx {
        let s = |k: &str| ie[k].as_str().unwrap_or("").to_string();
        let name = s("name");
        if !example_name_ok(&name) {
            return Err(format!("examples: index.json: {name:?} is not a usable example name"));
        }
        if set.text.contains_key(&name) {
            return Err(format!("examples: index.json: {name:?} is listed twice"));
        }
        let b = std::fs::read(dir.join(format!("{name}.beatscript"))).map_err(|e| format!("examples: {e}"))?;
        let text = String::from_utf8(b).ok().filter(|t| t.len() <= 64 << 10).ok_or(format!("examples: {name}.beatscript is not UTF-8 text under 64 KiB"))?;
        if crate::store::declares_not_public(&text) {
            return Err(format!("example {name} says it is not public (`#! visibility:`): examples are public programs"));
        }
        let rep = crate::store::check(&text);
        if rep["ok"] != true {
            return Err(format!("examples: {name} does not check"));
        }
        if rep["restricted"] == true || rep["uses_assets"] == true {
            return Err(format!("examples: {name} uses samples or `use restricted`: examples are public programs"));
        }
        let mut ex = Example {
            title: s("title"),
            description: s("description"),
            cid: rep["cid"].as_str().unwrap_or("").to_string(),
            bpm: ie["bpm"].as_f64().unwrap_or(0.0),
            bars: ie["bars"].as_i64().unwrap_or(0),
            license: s("license"),
            name: name.clone(),
        };
        if ex.title.is_empty() {
            ex.title = name.clone();
        }
        if ex.license.is_empty() {
            ex.license = "CC0-1.0".into();
        }
        if let Some(t) = rep["tempo"].as_f64().filter(|t| *t > 0.0) {
            ex.bpm = t; // the program is the truth, the index is a hint
        }
        if let Some(b) = rep["song_bars"].as_i64().filter(|b| *b > 0) {
            ex.bars = b;
        }
        set.list.push(ex);
        set.text.insert(name, text);
    }
    Ok((set, Vec::new()))
}

/// `GET /api/examples`.
pub fn examples_json(ex: &Examples) -> Response<Body> {
    let list: Vec<Value> = ex.list.iter().map(Example::json).collect();
    Response::builder()
        .header(header::CACHE_CONTROL, "no-cache")
        .header(header::CONTENT_TYPE, "application/json; charset=utf-8")
        .body(crate::go_body(go_json(&Value::Array(list)) + "\n"))
        .unwrap()
}

/// `GET /examples/{name}`: `<name>.beatscript`, the file as written.
/// `<name>.btw`, the suffix before the rename, answers the same bytes. text/plain (a browser shows it), unless `Accept`
/// asks for text/beatscript.
pub fn example_file(ex: &Examples, raw: &str, headers: &HeaderMap) -> Response<Body> {
    let name = percent_decode(raw);
    match crate::content::strip_program_suffix(&name).and_then(|n| ex.text.get(n)) {
        Some(t) => Response::builder()
            .header(header::CACHE_CONTROL, "no-cache")
            .header(header::CONTENT_TYPE, crate::content::program_text_type(headers))
            .header(header::VARY, "Accept")
            .body(crate::go_body(t.clone()))
            .unwrap(),
        None => ApiError::new(404, "not_found", format!("no example named {}", go_quote(&name))).response(),
    }
}

/// Go's `%q` for the strings a URL path can carry (printable text as is, `"` and `\` escaped, the rest `\x..`/`\u....`).
pub fn go_quote(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\t' => o.push_str("\\t"),
            '\r' => o.push_str("\\r"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => o.push_str(&format!("\\x{:02x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// A URL path as Go's `URL.Path` holds it: percent-escapes decoded (an invalid escape is left as it is).
pub fn percent_decode(p: &str) -> String {
    let b = p.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(h), Some(l)) = ((b[i + 1] as char).to_digit(16), (b[i + 2] as char).to_digit(16)) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

// ---------- the generic share card (card.GenericMetaAt / InjectGeneric) ----------

const GENERIC_TITLE: &str = "BeatScript: write a whole track as text";
const GENERIC_DESC: &str = "AI-assisted algorithmic composition";
const CARD_META_MARKER: &str = "<!-- beatscript:card-meta -->";

/// Go's `html.EscapeString`.
pub fn html_escape(s: &str) -> String {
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

pub fn generic_meta_at(origin: &str, path: &str) -> String {
    let origin = origin.trim_end_matches('/');
    let path = if path.is_empty() { "/" } else { path };
    let e = html_escape;
    let img = format!("{origin}/card/default.png");
    let url = format!("{origin}{path}");
    let mut b = String::new();
    let mut w = |s: String| {
        b.push_str(&s);
        b.push('\n');
    };
    w(format!(r#"<meta name="description" content="{}">"#, e(GENERIC_DESC)));
    w(format!(r#"<link rel="canonical" href="{}">"#, e(&url)));
    w(r#"<meta property="og:type" content="website">"#.into());
    w(r#"<meta property="og:site_name" content="BeatScript">"#.into());
    w(format!(r#"<meta property="og:title" content="{}">"#, e(GENERIC_TITLE)));
    w(format!(r#"<meta property="og:description" content="{}">"#, e(GENERIC_DESC)));
    w(format!(r#"<meta property="og:url" content="{}">"#, e(&url)));
    w(format!(r#"<meta property="og:image" content="{}">"#, e(&img)));
    w(format!(r#"<meta property="og:image:secure_url" content="{}">"#, e(&img)));
    w(r#"<meta property="og:image:type" content="image/png">"#.into());
    w(r#"<meta property="og:image:width" content="1200">"#.into());
    w(r#"<meta property="og:image:height" content="630">"#.into());
    w(format!(r#"<meta property="og:image:alt" content="{}">"#, e("BeatScript: a few lines of code on a dark stage, over a strip of song sections")));
    w(r#"<meta name="twitter:card" content="summary_large_image">"#.into());
    w(format!(r#"<meta name="twitter:title" content="{}">"#, e(GENERIC_TITLE)));
    w(format!(r#"<meta name="twitter:description" content="{}">"#, e(GENERIC_DESC)));
    w(format!(r#"<meta name="twitter:image" content="{}">"#, e(&img)));
    w(format!(r#"<script type="application/ld+json">{}</script>"#, site_ld(origin)));
    b
}

/// The site as linked data (schema.org WebSite and SoftwareApplication): free to use, the code MIT at
/// [`beatscript_serve::rights::SOURCE_URL`], the programs CC0 (each program's own JSON-LD says so). A data block, never run.
pub fn site_ld(origin: &str) -> String {
    let home = format!("{origin}/");
    let app = serde_json::json!({
        "@type": "SoftwareApplication", "@id": format!("{origin}/#app"), "name": "BeatScript", "url": home,
        "applicationCategory": "MultimediaApplication", "operatingSystem": "Web, Android",
        "isAccessibleForFree": true, "codeRepository": beatscript_serve::rights::SOURCE_URL, "license": "https://opensource.org/licenses/MIT",
        "offers": {"@type": "Offer", "price": "0", "priceCurrency": "USD"},
    });
    let site = serde_json::json!({
        "@type": "WebSite", "@id": format!("{origin}/#site"), "name": "BeatScript", "url": home, "description": GENERIC_DESC,
        "isAccessibleForFree": true, "codeRepository": beatscript_serve::rights::SOURCE_URL, "license": "https://opensource.org/licenses/MIT",
        "about": {"@id": format!("{origin}/#app")}, "usageInfo": beatscript_serve::rights::url(origin),
    });
    // (no field holds markup; a `</` would still be escaped, so nothing can close the script early)
    serde_json::json!({"@context": "https://schema.org", "@graph": [site, app]}).to_string().replace("</", "<\\/")
}

pub fn inject_generic(doc: &[u8], origin: &str, path: &str) -> Vec<u8> {
    let frag = generic_meta_at(origin, path);
    let find = |needle: &[u8]| doc.windows(needle.len()).position(|w| w == needle);
    if let Some(i) = find(CARD_META_MARKER.as_bytes()) {
        return [&doc[..i], frag.as_bytes(), &doc[i + CARD_META_MARKER.len()..]].concat();
    }
    if find(br#"property="og:image""#).is_some() {
        return doc.to_vec();
    }
    if let Some(i) = find(b"</head>") {
        return [&doc[..i], frag.as_bytes(), &doc[i..]].concat();
    }
    doc.to_vec()
}

// ---------- static ----------

pub struct Static {
    root: Option<PathBuf>,
    public_url: String,
    /// The card meta goes into `/` and `/p` (Go does it once the card service is wired, which the deployed server is).
    inject: bool,
    etags: Mutex<HashMap<PathBuf, (u64, SystemTime, String)>>,
    /// Gzipped text files, by path, for the ETag they were made from.
    gz: Mutex<HashMap<PathBuf, (String, Bytes)>>,
}

/// What a versioned URL (`?v=<ETag>`) is cached for: a year, never revalidated.
pub const CACHE_PINNED: &str = "public, max-age=31536000, immutable";

/// The wasm module the page preloads (`index.html`'s `data-beatscript-wasm` link), under the site's root.
pub const WASM_PATH: &str = "wasm/beatscript_bg.wasm";

/// The service worker (R15), served with its precache list in place of [`SW_MARKER`].
pub const SW_PATH: &str = "sw.js";

/// What sw.js says where the list goes: `const ASSETS = /*beatscript:assets*/null;`. The marker and the `null` are replaced
/// together, so the file served by anything else is a worker that keeps nothing.
pub const SW_MARKER: &str = "/*beatscript:assets*/null";

/// The app shell's directories under the root: every file directly in them is precached (no subdirectories, no dotfiles).
pub const SHELL_DIRS: &[&str] = &["js", "css", "icons"];

/// The app shell's single files under the root, precached when they are there (the wasm is built, never committed).
/// index.html is listed so that a change to the page alone is a changed worker too (the worker serves `/` from its cache).
/// The Blocks view's workspace (js/blocks.js): its wasm package when it is built, and the stand-in the page falls back to.
pub const SHELL_FILES: &[&str] = &[
    "favicon.svg",
    "index.html",
    "manifest.webmanifest",
    "wasm/beatscript.js",
    WASM_PATH,
    "blocks/pkg/beatscript_blocks.js",
    "blocks/pkg/beatscript_blocks_bg.wasm",
    "blocks/stub/beatscript_blocks.js",
];

/// Text this small goes as it is.
const GZIP_MIN: usize = 1024;

/// Is a file of this extension text worth gzipping (the wasm has its own sidecars; media is compressed already)?
fn gzippable(ext: &str) -> bool {
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "js" | "mjs" | "css" | "json" | "svg" | "md" | "txt" | "html" | "htm" | "webmanifest" | "map" | "beatscript" | "btw" | "ttl" | "jsonld" | "xml"
    )
}

/// The value of `v` in a query string.
fn version_of(query: Option<&str>) -> Option<&str> {
    query?.split('&').find_map(|kv| kv.strip_prefix("v="))
}

/// The music boxes (site/BOXES.md), each with an embed page.
const BOXES: &[&str] = &["radio", "acid", "tropical", "deep", "dnb", "bossa", "likstatik"];

/// `/boxes/<name>/embed`, exactly: the box alone, which any site may frame (js/box.js, `<beatscript-box>`). Its name, or None.
fn box_embed(path: &str) -> Option<&'static str> {
    let name = path.strip_prefix("/boxes/")?.strip_suffix("/embed")?;
    BOXES.iter().copied().find(|b| *b == name)
}

/// A box's own page as its embed page: the root element says `class="embed"` (boxes/shell/shell.css then shows the box alone,
/// boxes/shell/embed.js and js/station.js leave out what is not for another site's page), and the lines that make the page an
/// installable app are gone. None when the page is not one this can mark: it is then not served to be framed.
fn embed_page(page: &[u8]) -> Option<Vec<u8>> {
    const ROOT: &str = "<html lang=\"en\">";
    let page = std::str::from_utf8(page).ok()?;
    if page.matches(ROOT).count() != 1 {
        return None;
    }
    let app = |l: &str| ["<link rel=\"manifest\"", "<link rel=\"apple-touch-icon\"", "<meta name=\"mobile-web-app-", "<meta name=\"apple-mobile-web-app-"].iter().any(|s| l.starts_with(s));
    let kept: String = page.split_inclusive('\n').filter(|l| !app(l)).collect();
    Some(kept.replace(ROOT, "<html lang=\"en\" class=\"embed\">").into_bytes())
}

/// `path.Clean`.
pub fn clean(p: &str) -> String {
    let rooted = p.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for seg in p.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                if parts.last().is_some_and(|l| *l != "..") {
                    parts.pop();
                } else if !rooted {
                    parts.push("..");
                }
            }
            s => parts.push(s),
        }
    }
    let j = parts.join("/");
    if rooted {
        format!("/{j}")
    } else if j.is_empty() {
        ".".into()
    } else {
        j
    }
}

pub fn method_not_allowed(m: &Method) -> Response<Body> {
    let mut r = ApiError::new(405, "method_not_allowed", format!("{m} is not allowed here")).response();
    r.headers_mut().insert(header::ALLOW, HeaderValue::from_static("GET, HEAD"));
    r
}

pub fn not_found() -> Response<Body> {
    ApiError::new(404, "not_found", "not found").response()
}

impl Static {
    pub fn new(root: Option<PathBuf>, public_url: &str, inject: bool) -> Static {
        let root = root.map(|r| std::fs::canonicalize(&r).unwrap_or(r));
        Static { root, public_url: public_url.to_string(), inject, etags: Mutex::new(HashMap::new()), gz: Mutex::new(HashMap::new()) }
    }

    /// The ETag of the file at `full`, read only when its size or mtime changed since it was last tagged.
    fn file_tag(&self, full: &Path) -> Option<String> {
        let md = std::fs::metadata(full).ok().filter(|m| m.is_file())?;
        let mtime = md.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        if let Some((s, m, t)) = self.etags.lock().unwrap().get(full) {
            if *s == md.len() && *m == mtime {
                return Some(t.clone());
            }
        }
        let data = std::fs::read(full).ok()?;
        Some(self.etag(full, md.len(), mtime, &data))
    }

    /// The `<link rel="preload">` of the wasm, at the URL that names its bytes (`?v=<ETag>`); None without one.
    pub fn wasm_preload(&self) -> Option<String> {
        let full = self.root.as_ref()?.join(WASM_PATH);
        let tag = self.file_tag(&full)?;
        let v = tag.trim_matches('"');
        Some(format!("<link rel=\"preload\" href=\"/{WASM_PATH}?v={v}\" as=\"fetch\" type=\"application/wasm\" crossorigin data-beatscript-wasm>"))
    }

    /// `data` (`full`, tagged `tag`) gzipped, made once per tag.
    fn gzipped(&self, full: &Path, tag: &str, data: &[u8]) -> Bytes {
        if let Some((t, b)) = self.gz.lock().unwrap().get(full) {
            if t == tag {
                return b.clone();
            }
        }
        let b = Bytes::from(beatscript_serve::opendata::gzip(data));
        self.gz.lock().unwrap().insert(full.to_path_buf(), (tag.to_string(), b.clone()));
        b
    }

    /// The app shell the service worker precaches: (`/<path>`, its ETag's hex), sorted by path. The same `file_tag` that
    /// makes `?v=` URLs immutable, so every entry's `<path>?v=<hex>` is a URL that is cached for good.
    pub fn shell_assets(&self) -> Vec<(String, String)> {
        let Some(root) = self.root.as_ref() else { return Vec::new() };
        let mut rel: Vec<String> = Vec::new();
        for d in SHELL_DIRS {
            let Ok(rd) = std::fs::read_dir(root.join(d)) else { continue };
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') || !e.file_type().is_ok_and(|t| t.is_file()) {
                    continue;
                }
                rel.push(format!("{d}/{name}"));
            }
        }
        rel.extend(SHELL_FILES.iter().map(|f| f.to_string()));
        rel.sort();
        rel.dedup();
        rel.into_iter()
            .filter_map(|r| {
                let tag = self.file_tag(&root.join(&r))?;
                Some((format!("/{r}"), tag.trim_matches('"').to_string()))
            })
            .collect()
    }

    /// sw.js (`data`, as on disk) with its precache list in place of [`SW_MARKER`]: `{"version", "files": [{"path", "v"}]}`,
    /// the version a hash of the list. Without the marker, the file as it is.
    pub fn sw_script(&self, data: &[u8]) -> Vec<u8> {
        let src = String::from_utf8_lossy(data);
        if !src.contains(SW_MARKER) {
            return data.to_vec();
        }
        let files: Vec<Value> = self.shell_assets().into_iter().map(|(path, v)| json!({ "path": path, "v": v })).collect();
        let list = serde_json::to_string(&files).unwrap_or_else(|_| "[]".into());
        let version = content::sha_hex(list.as_bytes(), 8);
        let assets = format!("{{\"version\":\"{version}\",\"files\":{list}}}");
        src.replacen(SW_MARKER, &assets, 1).into_bytes()
    }

    fn etag(&self, full: &Path, size: u64, mtime: SystemTime, data: &[u8]) -> String {
        if let Some((s, m, t)) = self.etags.lock().unwrap().get(full) {
            if *s == size && *m == mtime {
                return t.clone();
            }
        }
        let t = format!("\"{}\"", content::sha_hex(data, 12));
        self.etags.lock().unwrap().insert(full.to_path_buf(), (size, mtime, t.clone()));
        t
    }

    /// `handleStatic`. `raw_path` is the request's path as sent (percent-escaped).
    pub fn serve(&self, method: &Method, raw_path: &str, headers: &HeaderMap) -> Response<Body> {
        self.serve_with(method, raw_path, headers, None)
    }

    /// [`serve`](Static::serve), with `view` (a program's `<beatscript-view>` block, djlive `progld`) put at the end of
    /// the body of `/` and `/p`: the editor loads it. The head, and its card meta, are as they always are.
    pub fn serve_with(&self, method: &Method, raw_path: &str, headers: &HeaderMap, view: Option<&str>) -> Response<Body> {
        self.serve_full(method, raw_path, None, headers, view)
    }

    /// [`serve_with`](Static::serve_with), with the request's query (`v`: the ETag a versioned URL names).
    pub fn serve_full(&self, method: &Method, raw_path: &str, query: Option<&str>, headers: &HeaderMap, view: Option<&str>) -> Response<Body> {
        if method != Method::GET && method != Method::HEAD {
            return method_not_allowed(method);
        }
        let url_path = percent_decode(raw_path);
        let mut p = clean(&format!("/{url_path}"));
        if p == "/" || p == "/p" {
            p = "/index.html".into();
        }
        // the owl's page is kept in radio/ (site/BOXES.md); /radio itself redirects to its box (main.rs `mux_redirect`)
        if p == "/boxes/radio" {
            p = "/radio".into();
        }
        // a box's page is also its embed page, marked as one and with the policy that lets other sites frame it
        let framed = box_embed(raw_path);
        if let Some(name) = framed {
            p = if name == "radio" { "/radio".into() } else { format!("/boxes/{name}") };
        }
        // (the speech model's files are never the static site's, however the path is written: main.rs `handle_speech` decides)
        if p.split('/').any(|s| s.starts_with('.')) || p == "/speech" || p.starts_with("/speech/") {
            return not_found();
        }
        let Some(root) = &self.root else { return not_found() };
        let mut full = root.join(p.trim_start_matches('/'));
        let mut md = std::fs::metadata(&full);
        if md.as_ref().is_ok_and(|m| m.is_dir()) {
            full = full.join("index.html");
            md = std::fs::metadata(&full);
        }
        let Ok(md) = md else { return not_found() };
        // the directory check is on the joined name, as Go's (a symlink inside -web may point anywhere, as there)
        if md.is_dir() || !full.starts_with(root) || full == *root {
            return not_found();
        }
        let Ok(data) = std::fs::read(&full) else { return not_found() };
        let mtime = md.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        // the service worker carries the shell's list (R15): its bytes, and so its tag, change with any file in the shell
        let sw = p == format!("/{SW_PATH}");
        let (data, tag) = if framed.is_some() {
            let Some(out) = embed_page(&data) else { return not_found() };
            let tag = format!("\"{}\"", content::sha_hex(&out, 12));
            (Bytes::from(out), tag)
        } else if sw {
            let out = self.sw_script(&data);
            let tag = format!("\"{}\"", content::sha_hex(&out, 12));
            (Bytes::from(out), tag)
        } else {
            let data = Bytes::from(data);
            let tag = self.etag(&full, md.len(), mtime, &data);
            (data, tag)
        };
        let mut h = HeaderMap::new();
        if framed.is_some() {
            h.insert("content-security-policy", HeaderValue::from_str(&crate::cards::FRAME_CSP).unwrap());
            h.insert("x-robots-tag", HeaderValue::from_static("noindex"));
        }
        // a URL that names these bytes (`?v=<ETag>`) never changes what it answers
        let pinned = !sw && version_of(query).is_some_and(|v| v == tag.trim_matches('"'));
        h.insert(header::CACHE_CONTROL, HeaderValue::from_static(if pinned { CACHE_PINNED } else { "no-cache" }));
        let ext = full.extension().and_then(|e| e.to_str()).unwrap_or("");
        let ct = content::type_by_ext(ext);
        let req = content::Req { method, headers };
        if self.inject && p == "/index.html" && url_path != "/index.html" {
            let path = if url_path.trim_end_matches('/') == "/p" { "/p" } else { "/" };
            let mut out = inject_generic(&data, &self.public_url, path);
            if let Some(link) = self.wasm_preload() {
                if let Some(at) = out.windows(7).position(|w| w == b"</head>") {
                    out.splice(at..at, format!("{link}\n").into_bytes());
                }
            }
            if let Some(v) = view {
                let at = out.windows(7).rposition(|w| w == b"</body>").unwrap_or(out.len());
                out.splice(at..at, format!("{v}\n").into_bytes());
            }
            let out = Bytes::from(out);
            h.insert(header::CONTENT_TYPE, HeaderValue::from_static(ct.unwrap_or("text/html; charset=utf-8")));
            h.insert(header::ETAG, HeaderValue::from_str(&format!("\"{}\"", content::sha_hex(&out, 12))).unwrap());
            let n = out.len() as u64;
            return content::serve(h, &req, n, Some(out));
        }
        h.insert(header::CONTENT_TYPE, HeaderValue::from_static(ct.unwrap_or_else(|| content::sniff(&data))));
        let ae = headers.get(header::ACCEPT_ENCODING).and_then(|v| v.to_str().ok()).unwrap_or("");
        // the embed page is not the file on disk: no sidecar is its, and its gzipped copy is kept beside the page's own
        let (sidecar, gz_key) = if framed.is_some() { (Sidecar::None, full.with_extension("embed.html")) } else { (precompressed(&full, mtime, ae), full.clone()) };
        match sidecar {
            Sidecar::Use(enc, sfull, smd, sdata) => {
                // the whole encoded file, always: a byte range of compressed bytes is no use to a browser
                h.insert(header::VARY, HeaderValue::from_static("Accept-Encoding"));
                h.insert(header::CONTENT_ENCODING, HeaderValue::from_static(enc));
                let smtime = smd.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                let stag = self.etag(&sfull, smd.len(), smtime, &sdata);
                h.insert(header::ETAG, HeaderValue::from_str(&stag).unwrap());
                let mut rh = headers.clone();
                rh.remove(header::RANGE);
                let sreq = content::Req { method, headers: &rh };
                let n = sdata.len() as u64;
                return content::serve(h, &sreq, n, Some(Bytes::from(sdata)));
            }
            Sidecar::Refused => {
                h.insert(header::VARY, HeaderValue::from_static("Accept-Encoding"));
            }
            Sidecar::None if gzippable(ext) && data.len() >= GZIP_MIN => {
                h.insert(header::VARY, HeaderValue::from_static("Accept-Encoding"));
                if accepts(ae, "gzip") {
                    // the whole encoded file (as a sidecar is): its own ETag, the plain one's with -gz
                    let gz = self.gzipped(&gz_key, &tag, &data);
                    h.insert(header::CONTENT_ENCODING, HeaderValue::from_static("gzip"));
                    h.insert(header::ETAG, HeaderValue::from_str(&format!("{}-gz\"", tag.trim_end_matches('"'))).unwrap());
                    let mut rh = headers.clone();
                    rh.remove(header::RANGE);
                    let greq = content::Req { method, headers: &rh };
                    let n = gz.len() as u64;
                    return content::serve(h, &greq, n, Some(gz));
                }
            }
            Sidecar::None => {}
        }
        h.insert(header::ETAG, HeaderValue::from_str(&tag).unwrap());
        let n = data.len() as u64;
        content::serve(h, &req, n, Some(data))
    }
}

enum Sidecar {
    /// encoding, sidecar path, its metadata, its bytes
    Use(&'static str, PathBuf, std::fs::Metadata, Vec<u8>),
    /// a current sidecar exists but the client takes none of them (the response still varies)
    Refused,
    None,
}

/// Does `Accept-Encoding` take `enc`? Listed by name with no `q=0` (Go's `precompressed`: no `*`, no q ordering).
fn accepts(accept_encoding: &str, enc: &str) -> bool {
    for part in accept_encoding.split(',') {
        let (name, params) = part.trim().split_once(';').unwrap_or((part.trim(), ""));
        if name.trim().eq_ignore_ascii_case(enc) {
            let q: String = params.trim().chars().filter(|c| *c != ' ').collect();
            return !matches!(q.as_str(), "q=0" | "q=0.0" | "q=0.00" | "q=0.000");
        }
    }
    false
}

/// Go's `precompressed`: for a `.wasm`, `<file>.br` then `<file>.gz`, no older than the file, that the client
/// accepts. Only .wasm is precompressed (deploy.sh artifacts writes the sidecars); nginx gzips the rest.
fn precompressed(full: &Path, mtime: SystemTime, accept_encoding: &str) -> Sidecar {
    if full.extension().and_then(|e| e.to_str()) != Some("wasm") {
        return Sidecar::None;
    }
    let mut seen = false;
    for (enc, ext) in [("br", "br"), ("gzip", "gz")] {
        let mut s = full.as_os_str().to_owned();
        s.push(".");
        s.push(ext);
        let sfull = PathBuf::from(s);
        let Ok(smd) = std::fs::metadata(&sfull) else { continue };
        if smd.is_dir() || smd.modified().unwrap_or(SystemTime::UNIX_EPOCH) < mtime {
            continue;
        }
        seen = true;
        if !accepts(accept_encoding, enc) {
            continue;
        }
        let Ok(sdata) = std::fs::read(&sfull) else { continue };
        return Sidecar::Use(enc, sfull, smd, sdata);
    }
    if seen { Sidecar::Refused } else { Sidecar::None }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `/examples/<name>.beatscript` and `/examples/<name>.btw` (its name before the rename) are the same file: text/plain
    /// for a browser, text/beatscript when Accept asks for it.
    #[test]
    fn an_example_answers_under_both_suffixes() {
        let text = "tempo 120\ndeck A: kick x ~ x ~\n".to_string();
        let ex = Examples { list: Vec::new(), text: [("techno".to_string(), text.clone())].into() };
        let body = |r: Response<Body>| {
            let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
            rt.block_on(axum::body::to_bytes(r.into_body(), 1 << 20)).unwrap()
        };
        let mut types = Vec::new();
        for (name, accept) in [("techno.beatscript", ""), ("techno.btw", ""), ("techno.beatscript", "text/beatscript"), ("techno.btw", "text/x-beatscript")] {
            let mut h = HeaderMap::new();
            if !accept.is_empty() {
                h.insert(header::ACCEPT, accept.parse().unwrap());
            }
            let r = example_file(&ex, name, &h);
            assert_eq!(r.status(), 200, "{name}");
            types.push(r.headers()[header::CONTENT_TYPE].to_str().unwrap().to_string());
            assert_eq!(body(r), text.as_bytes(), "{name}");
        }
        assert_eq!(types, ["text/plain; charset=utf-8", "text/plain; charset=utf-8", "text/beatscript; charset=utf-8", "text/beatscript; charset=utf-8"]);
        assert_eq!(example_file(&ex, "techno.txt", &HeaderMap::new()).status(), 404);
    }

    /// An example's meta carries its file's own `# from:` lines as `based_on` (lineage counts them), and nothing for one with none.
    #[test]
    fn an_examples_meta_says_what_its_file_vendored() {
        let pin = "z4EBG9jBATRr9XWGL7beKXF7dm5Je1rPzaSymt6pvg12kd1nqHf";
        let e = |name: &str| Example { name: name.into(), title: String::new(), description: String::new(), cid: String::new(), bpm: 0.0, bars: 0, license: "CC0-1.0".into() };
        let mut ex = Examples::default();
        ex.text.insert("vend".into(), format!("#! name: vend\n# from {pin}.drop\n# from: no pin\ntempo 120\ndeck A: kick x ~ x ~\n"));
        ex.text.insert("plain".into(), "# a note\ntempo 120\ndeck A: kick x ~ x ~\n".into());
        assert_eq!(ex.meta(&e("vend")), json!({"license": "CC0-1.0", "visibility": "public", "name": "vend", "source": "example", "based_on": [format!("{pin}.drop -> {pin}")]}));
        assert_eq!(ex.meta(&e("plain")), json!({"license": "CC0-1.0", "visibility": "public", "name": "plain", "source": "example"}));
    }

    #[test]
    fn clean_is_go_path_clean() {
        for (a, b) in [("/", "/"), ("//a//b/", "/a/b"), ("/a/../../b", "/b"), ("/a/./b/.", "/a/b"), ("/..", "/"), ("/p/", "/p")] {
            assert_eq!(clean(a), b, "{a}");
        }
    }

    /// The music boxes (site/BOXES.md): the address without the slash goes to the one with it, query kept, and /radio goes to
    /// the owl, query kept, while its box's own files stay in their folder.
    #[test]
    fn the_boxes_have_a_slash_and_radio_goes_to_the_owl() {
        let to = |path: &str, q: Option<&str>| crate::mux_redirect(&Method::GET, path, q).map(|r| (r.status().as_u16(), r.headers()[header::LOCATION].to_str().unwrap().to_string()));
        assert_eq!(to("/boxes", None), Some((307, "/boxes/".into())));
        assert_eq!(to("/boxes/acid", None), Some((307, "/boxes/acid/".into())));
        assert_eq!(to("/boxes/radio", Some("s=abc&n=7")), Some((307, "/boxes/radio/?s=abc&n=7".into())));
        for p in ["/radio", "/radio/"] {
            assert_eq!(to(p, Some("s=abc&n=7")), Some((307, "/boxes/radio/?s=abc&n=7".into())), "{p}");
            assert_eq!(to(p, None), Some((307, "/boxes/radio/".into())), "{p}");
        }
        for p in ["/boxes/", "/boxes/acid/", "/boxes/boxes.json", "/boxes/sw.js", "/boxes/acid/box.js", "/radio/index.html", "/docs/radio"] {
            assert_eq!(to(p, None), None, "{p}");
        }
        let dir = tempfile::tempdir().unwrap();
        for (f, text) in [("radio/index.html", "the radio"), ("boxes/radio/sw.js", "its worker"), ("boxes/acid/index.html", "acid")] {
            let at = dir.path().join(f);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, text).unwrap();
        }
        let st = Static::new(Some(dir.path().to_path_buf()), "https://beatscript.app", false);
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        for (path, want) in [("/boxes/radio/", "the radio"), ("/boxes/radio/sw.js", "its worker"), ("/boxes/acid/", "acid")] {
            let r = st.serve_full(&Method::GET, path, Some("n=7"), &HeaderMap::new(), None);
            assert_eq!(r.status().as_u16(), 200, "{path}");
            assert_eq!(rt.block_on(axum::body::to_bytes(r.into_body(), 1 << 20)).unwrap(), want.as_bytes(), "{path}");
        }
    }

    /// A box's embed page is its own page, marked and without the app's lines, and only the exact address is one.
    #[test]
    fn a_box_embeds_at_one_address_and_only_there_with_the_framing_policy() {
        let dir = tempfile::tempdir().unwrap();
        let page = |b: &str| format!("<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<link rel=\"manifest\" href=\"/m\">\n<meta name=\"mobile-web-app-capable\" content=\"yes\">\n<meta name=\"apple-mobile-web-app-title\" content=\"X\">\n<link rel=\"apple-touch-icon\" href=\"/i\">\n<title>{b}</title>\n{}</head>\n", " ".repeat(GZIP_MIN));
        for (f, text) in [("radio/index.html", page("radio")), ("boxes/acid/index.html", page("acid")), ("boxes/deep/index.html", "<html>no mark".into()), ("boxes/embed/index.html", page("docs"))] {
            let at = dir.path().join(f);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, text).unwrap();
        }
        let st = Static::new(Some(dir.path().to_path_buf()), "https://beatscript.app", false);
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let get = |path: &str| {
            let r = st.serve_full(&Method::GET, path, Some("seed=abc"), &HeaderMap::new(), None);
            let (code, csp) = (r.status().as_u16(), r.headers().get("content-security-policy").map(|v| v.to_str().unwrap().to_string()));
            (code, csp, String::from_utf8(rt.block_on(axum::body::to_bytes(r.into_body(), 1 << 20)).unwrap().to_vec()).unwrap())
        };
        for b in ["radio", "acid"] {
            let (code, csp, html) = get(&format!("/boxes/{b}/embed"));
            assert_eq!(code, 200, "{b}");
            assert!(csp.unwrap().ends_with("frame-ancestors *"), "{b}");
            assert!(html.contains("<html lang=\"en\" class=\"embed\">") && html.contains(&format!("<title>{b}</title>")), "{html}");
            assert!(!html.contains("manifest") && !html.contains("web-app") && !html.contains("apple"), "{html}");
        }
        // a page without the mark's place is not served to be framed
        assert_eq!(get("/boxes/deep/embed").0, 404);
        for p in ["/boxes/acid/embed/", "/boxes/embed/embed", "/boxes/shell/embed", "/boxes/nope/embed", "/boxes/acid/embed/x", "/boxes//acid/embed", "/radio/embed"] {
            let (code, csp, _) = get(p);
            assert_eq!((code, csp), (404, None), "{p}");
        }
        for p in ["/boxes/acid/", "/boxes/radio/", "/radio", "/boxes/embed/"] {
            let (code, csp, html) = get(p);
            assert_eq!((code, csp), (200, None), "{p}");
            assert!(!html.contains("class=\"embed\"") && html.contains("manifest"), "{p}");
        }
        // gzipped, each address keeps its own bytes
        let mut gz = HeaderMap::new();
        gz.insert(header::ACCEPT_ENCODING, HeaderValue::from_static("gzip"));
        let tag = |p: &str| st.serve_full(&Method::GET, p, None, &gz, None).headers()[header::ETAG].to_str().unwrap().to_string();
        assert_ne!(tag("/boxes/acid/"), tag("/boxes/acid/embed"));
        assert_eq!(tag("/boxes/acid/embed"), tag("/boxes/acid/embed"));
    }

    /// Go's TestStaticPrecompressedWasm.
    #[test]
    fn static_precompressed_wasm() {
        use std::time::Duration;
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("wasm")).unwrap();
        std::fs::create_dir_all(dir.path().join("js")).unwrap();
        let plain = dir.path().join("wasm/beatscript_bg.wasm");
        let raw = b"\0asm-PLAIN-WASM-BYTES".to_vec();
        std::fs::write(&plain, &raw).unwrap();
        std::fs::write(dir.path().join("wasm/beatscript_bg.wasm.br"), b"BR-BYTES").unwrap();
        std::fs::write(dir.path().join("wasm/beatscript_bg.wasm.gz"), b"GZ-BYTES").unwrap();
        std::fs::write(dir.path().join("js/app.js"), b"console.log(1)").unwrap();
        let st = Static::new(Some(dir.path().to_path_buf()), "https://x.test", false);
        let get = |path: &str, hs: &[(&str, &str)]| {
            let mut h = HeaderMap::new();
            for (k, v) in hs {
                h.insert(header::HeaderName::from_bytes(k.as_bytes()).unwrap(), HeaderValue::from_str(v).unwrap());
            }
            let r = st.serve(&Method::GET, path, &h);
            let status = r.status().as_u16();
            let hd = r.headers().clone();
            let body = tokio::runtime::Builder::new_current_thread().build().unwrap().block_on(axum::body::to_bytes(r.into_body(), usize::MAX)).unwrap();
            (status, hd, body.to_vec())
        };
        let g = |h: &HeaderMap, n: header::HeaderName| h.get(n).map(|v| v.to_str().unwrap().to_string()).unwrap_or_default();
        for (ae, enc, body) in [
            ("br, gzip", "br", b"BR-BYTES".to_vec()),
            ("gzip, deflate, br;q=0", "gzip", b"GZ-BYTES".to_vec()),
            ("gzip;q=0.5", "gzip", b"GZ-BYTES".to_vec()),
            ("identity", "", raw.clone()),
        ] {
            let (s, h, b) = get("/wasm/beatscript_bg.wasm", &[("accept-encoding", ae)]);
            assert_eq!(s, 200, "{ae}");
            assert_eq!(g(&h, header::CONTENT_ENCODING), enc, "{ae}");
            assert_eq!(b, body, "{ae}");
            assert_eq!(g(&h, header::CONTENT_TYPE), "application/wasm", "{ae}");
            assert_eq!(g(&h, header::VARY), "Accept-Encoding", "{ae}");
        }
        let (_, hb, _) = get("/wasm/beatscript_bg.wasm", &[("accept-encoding", "br")]);
        let (_, hp, _) = get("/wasm/beatscript_bg.wasm", &[("accept-encoding", "identity")]);
        let etag = g(&hb, header::ETAG);
        assert!(!etag.is_empty() && etag != g(&hp, header::ETAG));
        assert_eq!(etag, format!("\"{}\"", content::sha_hex(b"BR-BYTES", 12)));
        assert_eq!(g(&hb, header::CONTENT_LENGTH), "8");
        let (s, _, b) = get("/wasm/beatscript_bg.wasm", &[("accept-encoding", "br"), ("range", "bytes=0-1")]);
        assert_eq!((s, b), (200, b"BR-BYTES".to_vec()), "range of the encoded file");
        let (s, _, _) = get("/wasm/beatscript_bg.wasm", &[("accept-encoding", "br"), ("if-none-match", &etag)]);
        assert_eq!(s, 304, "conditional br");
        // a stale sidecar (older than the wasm) is ignored, and nothing varies
        let old = SystemTime::now() - Duration::from_secs(3600);
        for e in ["br", "gz"] {
            let f = std::fs::File::options().write(true).open(dir.path().join(format!("wasm/beatscript_bg.wasm.{e}"))).unwrap();
            f.set_modified(old).unwrap();
        }
        let (_, h, b) = get("/wasm/beatscript_bg.wasm", &[("accept-encoding", "br, gzip")]);
        assert_eq!(g(&h, header::CONTENT_ENCODING), "");
        assert_eq!(b, raw);
        // js is never looked up for sidecars
        std::fs::write(dir.path().join("js/app.js.gz"), b"GZ").unwrap();
        let (_, h, _) = get("/js/app.js", &[("accept-encoding", "gzip")]);
        assert_eq!(g(&h, header::CONTENT_ENCODING), "");
    }

    /// R15: `/sw.js` lists the app shell at the URLs that name its bytes, the same `file_tag` that pins `?v=` URLs: every
    /// listed URL is served immutable, the list is exactly the shell on disk, and a changed file is a changed worker.
    #[test]
    fn sw_script_lists_the_versioned_shell() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        for sub in ["js", "css", "icons", "wasm", "docs"] {
            std::fs::create_dir_all(d.join(sub)).unwrap();
        }
        std::fs::write(d.join("js/app.js"), "export const a = 1;\n").unwrap();
        std::fs::write(d.join("js/.hidden.js"), "no").unwrap();
        std::fs::create_dir_all(d.join("js/sub")).unwrap();
        std::fs::write(d.join("js/sub/deep.js"), "no").unwrap();
        std::fs::write(d.join("css/beatscript.css"), "body{}").unwrap();
        std::fs::write(d.join("icons/icon-192.png"), b"\x89PNG-icon").unwrap();
        std::fs::write(d.join("favicon.svg"), "<svg/>").unwrap();
        std::fs::write(d.join("manifest.webmanifest"), "{}").unwrap();
        std::fs::write(d.join(WASM_PATH), b"\0asm-M").unwrap();
        std::fs::write(d.join("wasm/beatscript.js"), "export default 1;").unwrap();
        std::fs::write(d.join("docs/page.html"), "not the shell").unwrap();
        std::fs::write(d.join("index.html"), "<html><head></head><body></body></html>").unwrap();
        let sw_src = "'use strict';\nconst ASSETS = /*beatscript:assets*/null;\nself.x = ASSETS;\n";
        std::fs::write(d.join(SW_PATH), sw_src).unwrap();
        let st = Static::new(Some(d.to_path_buf()), "https://x.test", true);
        let get = |path: &str, query: Option<&str>| {
            let r = st.serve_full(&Method::GET, path, query, &HeaderMap::new(), None);
            let status = r.status().as_u16();
            let hd = r.headers().clone();
            let body = tokio::runtime::Builder::new_current_thread().build().unwrap().block_on(axum::body::to_bytes(r.into_body(), usize::MAX)).unwrap();
            (status, hd, body.to_vec())
        };
        let g = |h: &HeaderMap, n: header::HeaderName| h.get(n).map(|v| v.to_str().unwrap().to_string()).unwrap_or_default();
        let assets_of = |body: &[u8]| -> Value {
            let s = String::from_utf8(body.to_vec()).unwrap();
            let at = s.find("const ASSETS = ").unwrap() + "const ASSETS = ".len();
            let end = at + s[at..].find(";\n").unwrap();
            serde_json::from_str(&s[at..end]).unwrap()
        };
        let (s, h, body) = get("/sw.js", None);
        assert_eq!(s, 200);
        assert_eq!(g(&h, header::CACHE_CONTROL), "no-cache");
        assert!(g(&h, header::CONTENT_TYPE).starts_with("text/javascript"), "{h:?}");
        let a = assets_of(&body);
        let files: Vec<(String, String)> = a["files"].as_array().unwrap().iter().map(|f| (f["path"].as_str().unwrap().to_string(), f["v"].as_str().unwrap().to_string())).collect();
        let paths: Vec<&str> = files.iter().map(|(p, _)| p.as_str()).collect();
        // exactly the shell: the directories' own files and the single files, no dotfile, no subdirectory, no docs
        assert_eq!(paths, ["/css/beatscript.css", "/favicon.svg", "/icons/icon-192.png", "/index.html", "/js/app.js", "/manifest.webmanifest", "/wasm/beatscript.js", "/wasm/beatscript_bg.wasm"]);
        // each v is the file's own tag, and its versioned URL is the immutable one (one source: file_tag)
        for (p, v) in &files {
            let bytes = std::fs::read(d.join(p.trim_start_matches('/'))).unwrap();
            assert_eq!(v, &content::sha_hex(&bytes, 12), "{p}");
            let (s, h, b) = get(p, Some(&format!("v={v}")));
            assert_eq!((s, g(&h, header::CACHE_CONTROL)), (200, CACHE_PINNED.to_string()), "{p}");
            assert_eq!(b, bytes, "{p}");
        }
        // the page preloads the wasm at the URL the worker precached
        let (_, _, page) = get("/", None);
        let wasm_v = &files.iter().find(|(p, _)| p == "/wasm/beatscript_bg.wasm").unwrap().1;
        assert!(String::from_utf8(page).unwrap().contains(&format!("/wasm/beatscript_bg.wasm?v={wasm_v}")));
        // a changed file in the shell is a changed list, version and worker; the worker is never pinned
        let v1 = a["version"].as_str().unwrap().to_string();
        let t1 = g(&h, header::ETAG);
        std::fs::write(d.join("js/app.js"), "export const a = 2;\n").unwrap();
        let (_, h2, body2) = get("/sw.js", None);
        let a2 = assets_of(&body2);
        assert_ne!(a2["version"].as_str().unwrap(), v1);
        assert_ne!(g(&h2, header::ETAG), t1);
        let (_, h3, _) = get("/sw.js", Some(&format!("v={}", g(&h2, header::ETAG).trim_matches('"'))));
        assert_eq!(g(&h3, header::CACHE_CONTROL), "no-cache");
        // so does a change to the page alone
        let (_, h4, _) = get("/sw.js", None);
        std::fs::write(d.join("index.html"), "<html><head><title>new</title></head><body></body></html>").unwrap();
        let (_, h5, _) = get("/sw.js", None);
        assert_ne!(g(&h4, header::ETAG), g(&h5, header::ETAG));
        // a worker without the marker is served as it is
        std::fs::write(d.join(SW_PATH), "self.y = 1;\n").unwrap();
        let (_, _, plain) = get("/sw.js", None);
        assert_eq!(plain, b"self.y = 1;\n");
    }

    /// The real site's worker: every file in the shell directories of site/web is in the list, at its own tag.
    #[test]
    fn sw_script_on_the_real_site_lists_every_shell_file() {
        let web = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../site/web");
        let st = Static::new(Some(web.clone()), "https://beatscript.app", true);
        let src = std::fs::read(web.join(SW_PATH)).unwrap();
        assert_eq!(String::from_utf8_lossy(&src).matches(SW_MARKER).count(), 1, "sw.js must carry the marker once");
        let listed: HashMap<String, String> = st.shell_assets().into_iter().collect();
        let mut want = 0;
        for d in SHELL_DIRS {
            for e in std::fs::read_dir(web.join(d)).unwrap().flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') || !e.file_type().unwrap().is_file() {
                    continue;
                }
                want += 1;
                let bytes = std::fs::read(e.path()).unwrap();
                assert_eq!(listed.get(&format!("/{d}/{name}")), Some(&content::sha_hex(&bytes, 12)), "{d}/{name}");
            }
        }
        for f in SHELL_FILES {
            if web.join(f).is_file() {
                want += 1;
                assert!(listed.contains_key(&format!("/{f}")), "{f}");
            }
        }
        assert_eq!(listed.len(), want);
        for need in ["/manifest.webmanifest", "/js/pwa.js", "/js/app.js", "/css/beatscript.css", "/icons/apple-touch-icon.png", "/index.html"] {
            assert!(listed.contains_key(need), "{need}");
        }
        let out = String::from_utf8(st.sw_script(&src)).unwrap();
        assert!(!out.contains(SW_MARKER));
        assert!(out.contains("\"/js/pwa.js\""));
    }

    /// R8's cold start: a versioned URL is immutable, `/` preloads the wasm at its versioned URL, text is gzipped.
    #[test]
    fn static_versioned_preloaded_and_gzipped() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("wasm")).unwrap();
        std::fs::create_dir_all(dir.path().join("js")).unwrap();
        std::fs::write(dir.path().join(WASM_PATH), b"\0asm-THE-MODULE").unwrap();
        let js = "export const x = 1;\n".repeat(200);
        std::fs::write(dir.path().join("js/app.js"), &js).unwrap();
        std::fs::write(dir.path().join("index.html"), "<html><head>\n<!-- beatscript:card-meta -->\n</head><body></body></html>").unwrap();
        let st = Static::new(Some(dir.path().to_path_buf()), "https://x.test", true);
        let get = |path: &str, query: Option<&str>, hs: &[(&str, &str)]| {
            let mut h = HeaderMap::new();
            for (k, v) in hs {
                h.insert(header::HeaderName::from_bytes(k.as_bytes()).unwrap(), HeaderValue::from_str(v).unwrap());
            }
            let r = st.serve_full(&Method::GET, path, query, &h, None);
            let status = r.status().as_u16();
            let hd = r.headers().clone();
            let body = tokio::runtime::Builder::new_current_thread().build().unwrap().block_on(axum::body::to_bytes(r.into_body(), usize::MAX)).unwrap();
            (status, hd, body.to_vec())
        };
        let g = |h: &HeaderMap, n: header::HeaderName| h.get(n).map(|v| v.to_str().unwrap().to_string()).unwrap_or_default();
        let tag = format!("{}", content::sha_hex(b"\0asm-THE-MODULE", 12));
        // the page preloads the wasm at the URL that names its bytes, before </head>
        for page in ["/", "/p"] {
            let (s, _, b) = get(page, None, &[]);
            let b = String::from_utf8(b).unwrap();
            assert_eq!(s, 200);
            let link = format!("<link rel=\"preload\" href=\"/wasm/beatscript_bg.wasm?v={tag}\" as=\"fetch\" type=\"application/wasm\" crossorigin data-beatscript-wasm>");
            let at = b.find(&link).unwrap_or_else(|| panic!("{page}: {b}"));
            assert!(at < b.find("</head>").unwrap());
        }
        // that URL is cached for good; the plain one, or a stale v, revalidates
        let (s, h, b) = get("/wasm/beatscript_bg.wasm", Some(&format!("v={tag}")), &[]);
        assert_eq!((s, g(&h, header::CACHE_CONTROL).as_str(), b.as_slice()), (200, CACHE_PINNED, &b"\0asm-THE-MODULE"[..]));
        for q in [None, Some("v=000000000000000000000000"), Some("x=1")] {
            let (_, h, _) = get("/wasm/beatscript_bg.wasm", q, &[]);
            assert_eq!(g(&h, header::CACHE_CONTROL), "no-cache", "{q:?}");
        }
        // a new module is a new tag: the old URL is no longer pinned
        std::fs::write(dir.path().join(WASM_PATH), b"\0asm-THE-NEXT-MODULE").unwrap();
        let (_, h, _) = get("/wasm/beatscript_bg.wasm", Some(&format!("v={tag}")), &[]);
        assert_eq!(g(&h, header::CACHE_CONTROL), "no-cache");
        // text: gzipped for a client that takes it, with its own ETag, conditional; plain otherwise
        let (s, h, b) = get("/js/app.js", None, &[("accept-encoding", "gzip, br")]);
        assert_eq!((s, g(&h, header::CONTENT_ENCODING).as_str(), g(&h, header::VARY).as_str()), (200, "gzip", "Accept-Encoding"));
        assert!(b.len() < js.len() / 4, "{} of {}", b.len(), js.len());
        assert_eq!(&b[..3], &[0x1f, 0x8b, 8]);
        let back = miniz_oxide::inflate::decompress_to_vec(&b[10..b.len() - 8]).unwrap();
        assert_eq!(back, js.as_bytes());
        let etag = g(&h, header::ETAG);
        assert!(etag.ends_with("-gz\""), "{etag}");
        let (s, _, _) = get("/js/app.js", None, &[("accept-encoding", "gzip"), ("if-none-match", &etag)]);
        assert_eq!(s, 304);
        let (_, h, b) = get("/js/app.js", None, &[("accept-encoding", "identity")]);
        assert_eq!((g(&h, header::CONTENT_ENCODING).as_str(), g(&h, header::VARY).as_str(), b.len()), ("", "Accept-Encoding", js.len()));
    }

    #[test]
    fn decode() {
        assert_eq!(percent_decode("/a%20b/%zz%2"), "/a b/%zz%2");
    }

    #[test]
    fn inject() {
        let d = b"<html><head><!-- beatscript:card-meta --></head></html>";
        let o = String::from_utf8(inject_generic(d, "https://x.test/", "/p")).unwrap();
        assert!(o.contains(r#"<link rel="canonical" href="https://x.test/p">"#));
        assert!(!o.contains("beatscript:card-meta"));
        // the site's linked data: free, its code (MIT) at the repository
        let at = o.find(r#"<script type="application/ld+json">"#).expect("no site JSON-LD");
        let json = &o[at + 35..at + o[at..].find("</script>").unwrap()];
        let v: serde_json::Value = serde_json::from_str(json).unwrap();
        for n in v["@graph"].as_array().unwrap() {
            assert_eq!(n["codeRepository"], "https://github.com/stackdump/beatscript", "{n}");
            assert_eq!(n["license"], "https://opensource.org/licenses/MIT");
            assert_eq!(n["isAccessibleForFree"], true);
        }
        assert_eq!(v["@graph"][1]["@type"], "SoftwareApplication");
    }

    #[test]
    fn the_editor_page_carries_a_program_block_at_the_end_of_its_body() {
        let dir = tempfile::tempdir().unwrap();
        let index = "<!doctype html><html><head><title>BeatScript</title>\n<!-- beatscript:card-meta -->\n</head><body><main>editor</main></body></html>\n";
        std::fs::write(dir.path().join("index.html"), index).unwrap();
        let st = Static::new(Some(dir.path().to_path_buf()), "https://beatscript.app", true);
        let body = |r: Response<Body>| String::from_utf8(tokio::runtime::Builder::new_current_thread().build().unwrap().block_on(axum::body::to_bytes(r.into_body(), usize::MAX)).unwrap().to_vec()).unwrap();
        let h = HeaderMap::new();
        let plain = body(st.serve(&Method::GET, "/", &h));
        let view = "<beatscript-view data-editor data-ui=\"bar\"><script type=\"application/ld+json\">{}</script></beatscript-view>";
        let with = body(st.serve_with(&Method::GET, "/", &h, Some(view)));
        assert!(with.contains(&format!("<main>editor</main>{view}\n</body>")), "{with}");
        // the head, card meta and all, is the page's as it always is
        let head = |s: &str| s[..s.find("</head>").unwrap()].to_string();
        assert_eq!(head(&with), head(&plain));
        assert!(head(&plain).contains("og:title") && head(&plain).contains("twitter:card"));
        assert_eq!(with.replace(&format!("{view}\n"), ""), plain);
        assert_eq!(body(st.serve_with(&Method::GET, "/", &h, None)), plain);
    }
}
