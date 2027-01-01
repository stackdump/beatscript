//! Go `mcpsrv/tools.go`, `queue.go`, the landing page: the fourteen tools, their schemas (tools/list is pinned byte
//! for byte by `btwsite/testdata/mcp/tools-list.json`; `listen` and get's `mixer` are this server's own, past Go's), the argument rules, the two families of limits (checker calls
//! a minute, programs stored an hour, each per caller and four times that per address), and the answers, as Go's
//! encoding/json writes them (a Go map's keys sorted, a struct's in field order).
//!
//! The checker tools (check, fmt, share, open, render, record) call `compose::engine::Engine`, beatscript-api in-process with
//! Go's output; the hub tools (eval, load, get, stop, devices, queue, queue_list) call `hubapi::HubApi`.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::http::{header, Response};
use serde_json::{json, Map, Value};

use super::hubapi::{EmptyHub, HubApi, QueueItem, QueueOp, SessionEvent};
use super::limiter::Limiter;
use super::text::{self, fill};
use beatscript_serve::accounts::Publisher;
use crate::compose::engine::{Engine, Rep};
use crate::compose::gojson::{self, sorted};

/// The landing page's styles, served at `/mcp.css` (the site's CSP is `style-src 'self'`: no inline `<style>`).
pub const LANDING_CSS: &str = include_str!("landing.css");
use crate::compose::{self as compose, Fail};
use crate::AppState;

// listen: a child of this module (listen.rs), so it shares the argument rules and the checker
#[path = "listen.rs"]
mod listen;

// artifact: a program as a page to publish (artifact.rs, player-cdn.lock.json), a child for the same reasons
#[path = "artifact.rs"]
mod artifact;
#[path = "embed.rs"] pub(crate) mod embed;

pub const TOOL_NAMES: [&str; 27] = ["artifact", "embed", "check", "fmt", "expand", "generate", "flip", "eval", "load", "get", "share", "open", "render", "record", "list_examples", "instruments", "macros", "stop", "devices", "queue", "queue_list", "listen", "lineage", "genre_template", "push_private", "station", "marks"];

/// The tools that need a signed-in caller.
/// The account a `/mcp` bearer token acts as: an OAuth access token bound to `/mcp` (oauth.rs), or a pasted `btw_`
/// token from the MCP panel.
pub fn token_user(app: &crate::AppState, tok: &str) -> Option<String> {
    if tok.starts_with(crate::oauth::ACCESS_PREFIX) {
        let (key, granted) = crate::oauth::get()?.access_user(tok)?;
        return app.authsvc.get()?.verify.act_as(&key, granted, beatscript_serve::playlists::auth::Via::Connection).ok().map(|c| c.uid);
    }
    app.authsvc.get().and_then(|a| a.verify.user_from_token(tok)).map(|c| c.uid)
}

/// Whether one of an account's keys is what `is` asks (`-feedback-owners` and `-beta-owners` name keys).
fn any_key(app: &crate::AppState, account: &str, is: impl Fn(&str) -> bool) -> bool {
    app.accounts.keys(account).iter().any(|k| is(&k.id))
}

/// Whether a `tools/call` (its params) needs an account: a tool of [`auth_tool`], or a call that stores a program (`render` and
/// `record` with text, `artifact` and `embed` with store). `share` and `generate` answer without one, and store nothing.
pub fn needs_account(params: &Value) -> bool {
    let a = &params["arguments"];
    match params["name"].as_str().unwrap_or("") {
        "render" | "record" => a["text"].as_str().is_some_and(|t| !t.trim().is_empty()),
        "artifact" | "embed" => a["store"] == true,
        n => auth_tool(n),
    }
}

pub fn auth_tool(n: &str) -> bool {
    matches!(n, "eval" | "load" | "get" | "stop" | "devices" | "queue" | "queue_list" | "marks" | "beta_signups" | "feedback_inbox")
}

/// What the HTTP request gives a call.
pub struct CallInfo {
    pub token: String,
    pub ip: String,
}

/// Who is calling.
struct Caller {
    uid: Option<String>,
    ip: String,
    key: String,
}

const IP_CEILING: usize = 4;
/// How many harvested words list_examples(lexicon) returns.
const LEXICON_TOP: usize = 50;
const MAX_CREDITS: usize = 8;
const MAX_CREDIT_CHARS: usize = 80;

pub struct Tools {
    app: AppState,
    public: String,
    max_prog: usize,
    check_per_min: usize,
    render_per_hour: usize,
    queue: (usize, usize, usize, usize, usize),
    cpu: Limiter,
    cpu_ip: Limiter,
    render: Limiter,
    render_ip: Limiter,
    share: Limiter,
    share_ip: Limiter,
    queue_lim: Limiter,
    queue_ip: Limiter,
    inst: Mutex<Option<(Instant, String)>>,
    eng: Engine,
    hub: Arc<dyn HubApi>,
    list: Vec<Value>,
    listen: listen::Listen,
    /// The lexicon harvest (docs/beatscript/lexicon-harvest.md): what the storing tools ([`HARVEST_TOOLS`]) record.
    harvest: Arc<beatscript_serve::diagnostics::Harvest>,
}

/// The tools that record a program's lyric words, whose answers carry `lexicon` ({harvested, new}): the ones that store a
/// program. They record from a program the site stores and no other ([`Tools::harvest_raw`]): a `share` that is not signed in
/// stores nothing and records nothing, unless its program is here already. Every other tool records nothing, so a read-only one really is
/// (`hints_say_what_the_tools_do`). Their descriptions end with [`text::LEXICON_DESC`].
pub const HARVEST_TOOLS: [&str; 4] = ["generate", "record", "render", "share"];

/// The tools that can put a program on the site where anybody can read it (`openWorldHint`), `artifact` and `embed` only with
/// `store`; `feedback` sends a message to a person and is marked so too.
pub const PUBLISHING_TOOLS: [&str; 6] = ["artifact", "embed", "generate", "record", "render", "share"];

/// What `queue` does, each a change to the tab's list; reading it is `queue_list`.
const QUEUE_ACTIONS: [&str; 5] = ["add", "remove", "move", "clear", "skip"];

type R = Result<Value, Fail>;

/// The vocal-flip guide (docs/beatscript/flip.md): the `flip` tool's `guide` answer and the MCP resource [`FLIP_RESOURCE`].
pub const FLIP_GUIDE: &str = include_str!("../../../../docs/beatscript/flip.md");
/// The guide's resource URI (resources/list, resources/read).
pub const FLIP_RESOURCE: &str = "beatscript://guides/vocal-flips";

fn bad(msg: impl Into<String>) -> Fail {
    Fail::new(400, "bad_request", msg)
}

fn q(s: &str) -> String {
    super::hubapi::go_quote(s)
}

/// `^z[1-9A-HJ-NP-Za-km-z]{20,100}$`
pub fn is_cid(s: &str) -> bool {
    let b = s.as_bytes();
    b.first() == Some(&b'z') && (21..=101).contains(&b.len()) && b[1..].iter().all(|c| matches!(c, b'1'..=b'9' | b'A'..=b'H' | b'J'..=b'N' | b'P'..=b'Z' | b'a'..=b'k' | b'm'..=b'z'))
}

fn id_ok(s: &str) -> bool {
    (6..=64).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}

/// `^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$`
fn name_ok(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty() && b.len() <= 64 && b[0].is_ascii_alphanumeric() && b.iter().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-'))
}

/// `^[A-Za-z0-9][A-Za-z0-9.+-]{0,39}$`
fn license_ok(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty() && b.len() <= 40 && b[0].is_ascii_alphanumeric() && b.iter().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'+' | b'-'))
}

/// `bareCID`: a bare CID, `#<CID>`, or a CID-only short link (`<origin>/p/<CID>`, `/c/<CID>`, `/#<CID>`).
pub fn bare_cid(u: &str) -> Option<String> {
    let u = u.trim();
    if is_cid(u) {
        return Some(u.into());
    }
    if let Some(c) = u.strip_prefix('#').filter(|c| is_cid(c)) {
        return Some(c.into());
    }
    let rest = u.strip_prefix("https://").or_else(|| u.strip_prefix("http://"))?;
    let slash = rest.find('/')?;
    let host = &rest[..slash];
    if host.is_empty() || host.bytes().any(|c| matches!(c, b'?' | b'#') || c.is_ascii_whitespace()) {
        return None;
    }
    let path = &rest[slash + 1..];
    let tail_ok = |t: &str| t.is_empty() || (matches!(t.as_bytes()[0], b'?' | b'#') && !t.bytes().any(|c| c.is_ascii_whitespace()));
    let take = |s: &str| -> Option<(String, usize)> {
        // z and 20 to 100 base58 characters, then the end, a slash, ? or #
        let m = s.strip_prefix('z')?.bytes().take_while(|c| matches!(c, b'1'..=b'9' | b'A'..=b'H' | b'J'..=b'N' | b'P'..=b'Z' | b'a'..=b'k' | b'm'..=b'z')).count();
        (20..=100).contains(&m).then(|| (s[..1 + m].to_string(), 1 + m))
    };
    if let Some(p) = path.strip_prefix("p/").or_else(|| path.strip_prefix("c/")) {
        let (cid, n) = take(p)?;
        let mut t = &p[n..];
        if let Some(x) = t.strip_prefix('/') {
            t = x;
        }
        return tail_ok(t).then_some(cid);
    }
    if let Some(p) = path.strip_prefix('#') {
        let (cid, n) = take(p)?;
        return tail_ok(&p[n..]).then_some(cid);
    }
    None
}

/// `base64.StdEncoding.DecodeString`, with Go's error offsets (`CorruptInputError`).
fn go_base64(src: &[u8]) -> Result<Vec<u8>, usize> {
    fn val(c: u8) -> Option<u8> {
        match c {
            b'A'..=b'Z' => Some(c - b'A'),
            b'a'..=b'z' => Some(c - b'a' + 26),
            b'0'..=b'9' => Some(c - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let mut out = Vec::new();
    let mut si = 0;
    loop {
        let mut dbuf = [0u8; 4];
        let mut dlen = 4;
        let mut j = 0;
        let mut err = None;
        while j < 4 {
            if si == src.len() {
                if j == 0 {
                    return Ok(out);
                }
                return Err(si - j);
            }
            let c = src[si];
            si += 1;
            if let Some(v) = val(c) {
                dbuf[j] = v;
                j += 1;
                continue;
            }
            if c == b'\n' || c == b'\r' {
                continue;
            }
            if c != b'=' {
                return Err(si - 1);
            }
            match j {
                0 | 1 => return Err(si - 1),
                2 => {
                    while si < src.len() && (src[si] == b'\n' || src[si] == b'\r') {
                        si += 1;
                    }
                    if si == src.len() {
                        return Err(src.len());
                    }
                    if src[si] != b'=' {
                        return Err(si - 1);
                    }
                    si += 1;
                }
                _ => {}
            }
            while si < src.len() && (src[si] == b'\n' || src[si] == b'\r') {
                si += 1;
            }
            if si < src.len() {
                err = Some(si);
            }
            dlen = j;
            break;
        }
        let v = (u32::from(dbuf[0]) << 18) | (u32::from(dbuf[1]) << 12) | (u32::from(dbuf[2]) << 6) | u32::from(dbuf[3]);
        let b = [(v >> 16) as u8, (v >> 8) as u8, v as u8];
        out.extend_from_slice(&b[..dlen.saturating_sub(1)]);
        if let Some(e) = err {
            return Err(e);
        }
        if dlen < 4 {
            return Ok(out);
        }
    }
}

/// `oneLine`.
fn one_line(v: &str, max: usize) -> Option<String> {
    let v = v.trim();
    if v.chars().count() > max || v.chars().any(|c| (c as u32) < 0x20 || c == '\u{7f}') {
        return None;
    }
    Some(v.to_string())
}

/// Go's `%v` of a float64.
fn gv(f: f64) -> String {
    gojson::float(f)
}

// ---------- arguments ----------

struct Args(Map<String, Value>);

impl Args {
    fn only(&self, keys: &[&str]) -> Result<(), Fail> {
        for k in self.0.keys() {
            if !keys.contains(&k.as_str()) {
                let mut ks = keys.to_vec();
                ks.sort();
                return Err(bad(format!("unknown argument {}; this tool takes: {}", q(k), ks.join(", "))));
            }
        }
        Ok(())
    }

    fn present(&self, k: &str) -> Option<&Value> {
        self.0.get(k).filter(|v| !v.is_null())
    }

    fn str(&self, k: &str, max: usize) -> Result<Option<String>, Fail> {
        let Some(raw) = self.present(k) else { return Ok(None) };
        let Some(v) = raw.as_str() else { return Err(bad(format!("argument {} must be a string", q(k)))) };
        if v.len() > max {
            return Err(Fail::new(413, "too_large", format!("argument {} is {} bytes; the limit is {max}", q(k), v.len())));
        }
        if v.contains('\0') {
            return Err(bad(format!("argument {} contains a NUL byte", q(k))));
        }
        Ok(Some(v.to_string()))
    }

    fn num(&self, k: &str, lo: f64, hi: f64) -> Result<Option<f64>, Fail> {
        let Some(raw) = self.present(k) else { return Ok(None) };
        let Some(f) = raw.as_f64() else { return Err(bad(format!("argument {} must be a number", q(k)))) };
        if f < lo || f > hi {
            return Err(bad(format!("argument {} must be between {} and {}", q(k), gv(lo), gv(hi))));
        }
        Ok(Some(f))
    }

    fn boolean(&self, k: &str) -> Result<bool, Fail> {
        match self.present(k) {
            None => Ok(false),
            Some(Value::Bool(b)) => Ok(*b),
            Some(_) => Err(bad(format!("argument {} must be true or false", q(k)))),
        }
    }
}

// ---------- macros ----------

/// The `macros` tool: a version's table of the DJ macro catalogue (djlive::macros, docs/beatscript/ext-control.md), as a `macro` line reads it.
fn macros_tool(a: Args) -> Result<Value, Fail> {
    a.only(&["version"])?;
    let v = match a.present("version") {
        None => djlive::macros::BARE,
        Some(x) => x.as_u64().filter(|n| *n >= 1).and_then(|n| u32::try_from(n).ok()).ok_or_else(|| bad("argument \"version\" is a whole number from 1"))?,
    };
    let Some(t) = djlive::macros::table_json(v) else {
        return Err(bad(format!("this BeatScript has {}, not macro@{v}", djlive::macros::version_names().join(", "))));
    };
    let mut j: Value = serde_json::from_str(&t.js_stringified()).map_err(|e| bad(format!("macros: {e}")))?;
    j["versions"] = json!(djlive::macros::version_names());
    j["example"] = json!("control: macro riser on A over 8 bars");
    Ok(j)
}

// ---------- schemas ----------

fn sprop(desc: &str, extra: &[(&str, Value)]) -> Value {
    let mut m = Map::new();
    m.insert("type".into(), json!("string"));
    for (k, v) in extra {
        m.insert((*k).into(), v.clone());
    }
    m.insert("description".into(), json!(desc));
    Value::Object(m)
}

/// The `genre` argument of check.
const GENRE_ARG: &str = "Optional: a genre of the BeatScript ontology (techno, house, jazz, ... or its https://beatscript.app/ontology/genre/ IRI); else the program's own `#! genre:` line. The answer gains style {genre, label, warnings[{severity: \"style\", code, message, line?, col?}]}: advice from the genre's conventions in the ontology (a tempo outside its range, a kit or voice the genre and its family do not use, chords far from its progressions). Style warnings never make ok false.";

const CID_PAT: &str = "^z[1-9A-HJ-NP-Za-km-z]{20,100}$";
const NAME_PAT: &str = "^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$";
const ID_PAT: &str = "^[A-Za-z0-9_-]{6,64}$";

fn tool(name: &str, title: &str, desc: String, hints: [bool; 4], props: Vec<(&str, Value)>, required: &[&str]) -> Value {
    let mut p = Map::new();
    for (k, v) in props {
        p.insert(k.into(), v);
    }
    let schema = json!({"type": "object", "properties": Value::Object(p), "required": required, "additionalProperties": false});
    let ann = gojson::obj([
        ("title", json!(title)),
        ("readOnlyHint", json!(hints[0])),
        ("destructiveHint", json!(hints[1])),
        ("idempotentHint", json!(hints[2])),
        ("openWorldHint", json!(hints[3])),
    ]);
    gojson::obj([("annotations", ann), ("description", json!(desc)), ("inputSchema", gojson::sorted_deep(schema)), ("name", json!(name))])
}

impl Tools {
    pub fn new(app: &AppState) -> Tools {
        let c = &app.cfg;
        let public = c.public_url.trim_end_matches('/').to_string();
        let (check_per_min, render_per_hour, share_per_hour) = (60usize, 30usize, 60usize);
        let qn = |k: &str, d: i64| {
            let v = c.flag_num(k, d);
            if v <= 0 {
                d as usize
            } else {
                v as usize
            }
        };
        let queue = (qn("queue-max-items", 50), qn("queue-max-per-add", 20), qn("queue-idle-minutes", 30), qn("queue-max-auto", 8), qn("queue-writes-min", 30));
        let (min, hour) = (Duration::from_secs(60), Duration::from_secs(3600));
        let mut t = Tools {
            app: app.clone(),
            public,
            max_prog: c.max_program_bytes,
            check_per_min,
            render_per_hour,
            queue,
            cpu: Limiter::new(check_per_min, min),
            cpu_ip: Limiter::new(IP_CEILING * check_per_min, min),
            render: Limiter::new(render_per_hour, hour),
            render_ip: Limiter::new(IP_CEILING * render_per_hour, hour),
            share: Limiter::new(share_per_hour, hour),
            share_ip: Limiter::new(IP_CEILING * share_per_hour, hour),
            queue_lim: Limiter::new(queue.4, min),
            queue_ip: Limiter::new(IP_CEILING * queue.4, min),
            inst: Mutex::new(None),
            eng: Engine::over(app.checker.get().cloned()),
            // P6's hub (hub::mcp_api implements HubApi); EmptyHub only if the hub did not start
            hub: app.hub.get().map(|h| h.clone() as Arc<dyn HubApi>).unwrap_or_else(|| Arc::new(EmptyHub)),
            list: Vec::new(),
            listen: listen::Listen::new(render_per_hour),
            harvest: Arc::new(match beatscript_serve::diagnostics::Harvest::open(&c.data_dir().join("diagnostics")) {
                Ok(h) => h,
                Err(e) => {
                    eprintln!("beatscript-serve: lexicon harvest: {e}; keeping it in memory");
                    beatscript_serve::diagnostics::Harvest::memory()
                }
            }),
        };
        t.list = t.build_list();
        t
    }

    /// Replace the hub (P6 calls this with its `hub::Hub`, or main does).
    pub fn set_hub(&mut self, h: Arc<dyn HubApi>) {
        self.hub = h;
    }

    pub fn instructions(&self) -> String {
        fill(text::INSTRUCTIONS, &[&self.public])
    }

    fn build_list(&self) -> Vec<Value> {
        let mut v = tool_list(&self.public, self.max_prog, self.check_per_min, self.render_per_hour, self.queue);
        v.push(tool(
            "feedback",
            "Send feedback",
            "Send the BeatScript team a bug report, a feature request or anything else (kind bug, request or other; text up to 4000 characters). Optionally name a program (cid), a page and an app version. A signed-in caller's report carries their key id; an unsigned one is limited to 3 an hour per address. It is stored on the site, readable only by its owner, and erased after a year. It is not a place for private information.".into(),
            [false, false, false, true],
            vec![
                ("kind", sprop("bug, request or other.", &[("enum", json!(["bug", "request", "other"]))])),
                ("text", sprop("What happened or what you want, up to 4000 characters.", &[("maxLength", json!(4000))])),
                ("cid", sprop("Optional: the CID of the program this is about.", &[("maxLength", json!(200)), ("pattern", json!(CID_PAT))])),
                ("page", sprop("Optional: the page or tool it is about, one line.", &[("maxLength", json!(200))])),
                ("app_version", sprop("Optional: the app or client version.", &[("maxLength", json!(40))])),
                ("client", sprop("Optional: web, android, mcp (the default) or other.", &[("enum", json!(["web", "android", "mcp", "other"]))])),
            ],
            &["kind", "text"],
        ));
        if self.feedback_inbox_tool() {
            v.push(tool(
                "feedback_inbox",
                "Feedback inbox",
                "The feedback people sent (kind, text, optional CID, page and app version, whether it is signed and the signer's key id, a status of new, triaged, done or wontfix). action list (default) returns the newest first, filtered by status, kind, signed (true or false) or since (an id); get returns one by id; status sets an id's status; delete erases one; purge erases those older than days (default 365). For the site's owner only.".into(),
                [false, true, true, false],
                vec![
                    ("action", sprop("list, get, status, delete or purge.", &[("enum", json!(["list", "get", "status", "delete", "purge"]))])),
                    ("id", sprop("The feedback id, for get, status and delete.", &[("maxLength", json!(40))])),
                    ("status", sprop("list: only this status. status: the new status.", &[("enum", json!(["new", "triaged", "done", "wontfix"]))])),
                    ("signed", json!({"type": "boolean", "description": "list: only signed (true) or unsigned (false)."})),
                    ("kind", sprop("list: only this kind.", &[("enum", json!(["bug", "request", "other"]))])),
                    ("since", sprop("list: only those after this id.", &[("maxLength", json!(40))])),
                    ("limit", json!({"type": "integer", "minimum": 1, "maximum": 500, "description": "list: at most this many (default 50)."})),
                    ("days", json!({"type": "integer", "minimum": 0, "maximum": 3650, "description": "purge: erase those older than this many days (default 365)."})),
                ],
                &[],
            ));
        }
        v.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
        if self.beta_tool() {
            v.push(tool(
                "beta_signups",
                "Android beta requests",
                "The people who asked to join the BeatScript Android beta (a Google account email, an optional name, a status of pending, added or removed). action list (default) returns them, with status to filter; added marks one email as added to the Google Group (the page then shows them the join link); remove takes one off; purge erases the removed ones for good. For the site's owner only.".into(),
                [false, true, true, false],
                vec![
                    ("action", sprop("list, added, remove or purge.", &[("enum", json!(["list", "added", "remove", "purge"]))])),
                    ("email", sprop("The email address, for added and remove.", &[("maxLength", json!(254))])),
                    ("status", sprop("list: only this status.", &[("enum", json!(["pending", "added", "removed"]))])),
                ],
                &[],
            ));
            v.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
        }
        v
    }
}

/// What tools/list answers, sorted by name (mcp-go's order).
pub fn tool_list(public: &str, max_prog: usize, check_per_min: usize, render_per_hour: usize, queue: (usize, usize, usize, usize, usize)) -> Vec<Value> {
    {
        let p = public;
        let mp = max_prog.to_string();
        let mpv = json!(max_prog);
        let session = sprop(
            "Session id of one browser tab, from the MCP panel of the page. Leave out to use your own signed-in tabs (every live one for eval/load/stop, the latest for get).",
            &[("maxLength", json!(64)), ("pattern", json!(ID_PAT))],
        );
        let device = sprop("Id of one of your paired phones (djrust on Android), from the devices tool. Targets that phone alone; not with session.", &[("maxLength", json!(64)), ("pattern", json!(ID_PAT))]);
        let play = json!({"type": "boolean", "description": "Start playing too (default false: load it and leave it stopped, or leave a playing tab as it is)."});
        let cid_stored = sprop("CID of a program already stored (for instance one that render or share stored).", &[("maxLength", json!(100)), ("pattern", json!(CID_PAT))]);
        let example = sprop("Name of an example, from list_examples.", &[("maxLength", json!(64)), ("pattern", json!(NAME_PAT))]);
        let stored_text = sprop("The program text. It must pass check; it is stored publicly (CC0-1.0), for a signed-in account with a confirmed email address.", &[("maxLength", mpv.clone())]);
        let (qi, qa, qid, qauto, qw) = queue;
        let queue_items = json!({
            "type": "array", "maxItems": qa,
            "description": "add: the programs to append, each an object with exactly one of cid, example, url, and optionally bars, minutes, title.",
            "items": {
                "type": "object", "additionalProperties": false,
                "properties": {
                    "cid": {"type": "string", "maxLength": 100, "pattern": CID_PAT, "description": "CID of a stored program or an example."},
                    "example": {"type": "string", "maxLength": 64, "pattern": NAME_PAT, "description": "Name of an example, from list_examples."},
                    "url": {"type": "string", "maxLength": 32768, "description": "A share link, verified as load verifies it."},
                    "bars": {"type": "integer", "minimum": 1, "maximum": 1024, "description": "Play this many bars, then advance (else until the program ends; a loop: one arrangement pass)."},
                    "minutes": {"type": "number", "minimum": 0.1, "maximum": 120, "description": "Play this long, then advance at the next bar line. Not with bars."},
                    "title": {"type": "string", "maxLength": 80, "description": "What the page shows for it (else the program's name)."},
                },
            },
        });
        let mut v = vec![
            tool(
                "check",
                "Check a BeatScript program",
                fill(text::CHECK_DESC, &[p, &mp, &check_per_min.to_string()]),
                [true, false, true, false],
                vec![
                    ("text", sprop(&format!("The program text (at most {mp} bytes). Comments and blank lines are fine."), &[("maxLength", mpv.clone())])),
                    ("genre", sprop(GENRE_ARG, &[("maxLength", json!(200))])),
                    ("expand", json!({"type": "boolean", "description": text::EXPAND_ARG})),
                    ("same_as", sprop(&format!("Optional: another program to compare with, as its CID (stored here, or an example's), a short {p}/p/<CID> link, or its text. The answer gains same_as: whether the two are the same song by their compiled nets and song-level settings (tempo, key, swing, length, end, loop), not their text: a let/def/repeat refactor or a renamed section is the same song; a changed note is not, and diff says what changed in music (song settings, sections moved or inserted, a part transposed or rotated, notes at bar:step)."), &[("maxLength", mpv.clone())])),
                ],
                &["text"],
            ),
            tool("fmt", "Format a BeatScript program", text::FMT_DESC.into(), [true, false, true, false], vec![("text", sprop("The program text.", &[("maxLength", mpv.clone())]))], &["text"]),
            tool(
                "expand",
                "Write out a program's seeds and templates",
                text::EXPAND_DESC.into(),
                [true, false, true, false],
                vec![
                    ("text", sprop("The program text, with gen@N calls, seed(...) or template(...) references in it.", &[("maxLength", mpv.clone())])),
                    ("lineage", json!({"type": "boolean", "description": "Open the written-out text with `#! forked-from: <CID of the program as given>` (default false), so that once it is shared it says what it came from."})),
                    ("eject", sprop(text::EXPAND_EJECT, &[("maxLength", json!(16)), ("pattern", json!("^[0-9]+:[0-9]+$"))])),
                ],
                &["text"],
            ),
            tool(
                "flip",
                "Flip a vocal into a track (no model)",
                fill(text::FLIP_DESC, &[p]),
                [true, false, true, false],
                vec![
                    ("style", json!({"type": "string", "enum": beatscript_api::flip::styles().iter().map(|(id, _)| *id).collect::<Vec<_>>(), "description": format!("The style (default trap): {}.", beatscript_api::flip::styles().iter().map(|(_, about)| *about).collect::<Vec<_>>().join("; "))})),
                    ("phrases", sprop("What `beatscript phrases vocals.wav --name NAME` printed for the vocal stem: its `# let NAME = stems \"sha256:...\" bpm B offset Ss` line and its `cue NAME.LABEL at bar N   # 8 bars, ...` lines (commented-out cues are skipped).", &[("maxLength", json!(16384))])),
                    ("vocal", json!({"type": "object", "additionalProperties": false, "description": "The vocal's facts by hand, instead of (or over) phrases.", "properties": {
                        "name": {"type": "string", "maxLength": 32, "description": "The audio value's name (default vox)."},
                        "cid": {"type": "string", "pattern": "^sha256:[0-9a-f]{64}$", "description": "The content address of the user's stems set (its manifest) or file."},
                        "stems": {"type": "boolean", "description": "A stems set (the program plays its vocals stem; default true) or one file (false)."},
                        "bpm": {"type": "number", "minimum": 20, "maximum": 400, "description": "The vocal's own tempo, the grid its phrases are counted on."},
                        "key": {"type": "string", "maxLength": 16, "description": "Its key as measured (am, f#m, 8A)."},
                        "offset": {"type": "number", "minimum": 0, "description": "Where its bar 0 starts, seconds."},
                        "license": {"type": "string", "maxLength": 16, "description": "Its reuse licence (cc0, cc-by); none: restricted-private, and the program is private."},
                        "seconds": {"type": "number", "minimum": 0, "description": "How long it is (used only with no phrases: it is cut into 8-bar runs)."},
                        "phrases": {"type": "array", "maxItems": 64, "items": {"type": "object", "additionalProperties": false, "required": ["name", "at"], "properties": {
                            "name": {"type": "string", "maxLength": 32},
                            "at": {"type": "number", "minimum": 0, "description": "Seconds into the recording."},
                            "bars": {"type": "integer", "minimum": 1, "maximum": 64, "description": "Bars of the vocal's grid (default 8)."},
                            "label": {"type": "string", "enum": ["hook", "chorus", "verse", "active", "quiet", "silent"], "description": "What it is (default active): hook and chorus get the full beat, quiet a breakdown, silent is left out."}
                        }}}
                    }})),
                    ("key", sprop("The vocal's key as measured (am, f#m, 8A): the beat follows it.", &[("maxLength", json!(16))])),
                    ("beat_key", sprop("Write the beat in this key instead of the vocal's; a key that does not share the vocal's notes is written as asked, with a warning naming the notes that rub.", &[("maxLength", json!(16))])),
                    ("speed", sprop("natural, keylock, varispeed, or a ratio (0.8, 1.15); default the style's own.", &[("maxLength", json!(16))])),
                    ("seed", json!({"type": ["string", "integer"], "description": "A number or a word (default 1): another progression, hat roll, bass figure and rotation of end moves."})),
                    ("name", sprop("The program's #! name (default made from the style and the vocal).", &[("maxLength", json!(80))])),
                    ("lyrics", json!({"type": "array", "maxItems": 32, "items": {"type": "string", "maxLength": 200}, "description": "The CC0 route: one phrase a line, sung by the formant voice."})),
                    ("voice", json!({"type": "string", "enum": ["robot", "robot-choir", "android", "choir-aah", "choir-ooh", "soprano", "bass-choir", "talkbox"], "description": "With lyrics: the formant preset (default the style's)."})),
                    ("bpm", json!({"type": "number", "minimum": 40, "maximum": 300, "description": "With lyrics: the tempo (default the middle of the style's range)."})),
                    ("guide", json!({"type": "boolean", "description": "Answer the vocal-flip guide (markdown) instead of a program."})),
                ],
                &[],
            ),
            tool(
                "generate",
                "Generate a track from a seed (no model)",
                text::GENERATE_DESC.into(),
                [false, false, true, true],
                vec![
                    ("genre", json!({"type": "string", "enum": beatscript_api::generate::genres(), "description": "The genre whose rhythms, chords, instruments and song structure it uses (default techno)."})),
                    ("bpm", json!({"type": "number", "minimum": 40, "maximum": 300, "description": "Tempo; default the genre's."})),
                    ("key", sprop("Key: am, c, f#m, d:dorian ...; default the genre's.", &[("maxLength", json!(16))])),
                    ("length", json!({"type": "string", "enum": beatscript_api::generate::LENGTHS, "description": "Song length (default standard), or loop: a program made to repeat seamlessly (the standard song's sections without intro or outro, each once, the arrange ending in `loop`; generator 3 or later)."})),
                    ("ending", json!({"type": "string", "enum": ["end", "loop"], "description": "How the song ends: end (default: after its last section) or loop (it starts again at its end). loop needs generator 3 or later."})),
                    ("seed", json!({"type": ["string", "integer"], "description": "A number or a word (default 1). Same inputs, same program text and CID."})),
                    ("generator", json!({"type": "integer", "enum": beatscript_api::generate::VERSIONS, "description": format!("The version of the seeded generator, as gen@N names it in a program: 1 (seeded@1, frozen), 2 (seeded@2, the chords and arps as Roman numerals), 3 (seeded@3: seeded@2's music written in BeatScript 2, `#! beatscript 2` first), 4 (seeded@4: seeded@3 with the acid genre's bass on the 303, `inst=acid-bass`), 5 (seeded@5: each genre's conventions written out, its drum patterns, bass figure, chord style and voices, a progression from the tonic, a four-bar hook, a song's sections and a mix calibrated with listen), 6 (seeded@6: seeded@5's music gain-staged: deck trims with the kick and the bass on top and the chords under them, deck B ducked under the kick, the bass's root out of the kick's sub, the hook an octave over the chords, a lighter drive, the song near -14 LUFS with its true peak under -1 dBTP), 7 (seeded@7: seeded@6 with each pitched part's velocity set from a static table of every voice's measured loudness, so a soft voice is not buried and a loud one does not cover the rest, a voice that cannot reach its role's level not picked for it, and the chords and the hook kept two octaves apart), 8 (seeded@8: seeded@7's music balanced against its genre's targets, no section more than 6 LU from the next, and its genre named for the auto master) or 9 (seeded@9: seeded@8's music without the distortion on its decks, so the drums keep their peaks, each part at a level of its own); default {}. A version always prints the same program for the same inputs.", beatscript_api::generate::GENERATOR_VERSION)})),
                    ("part", json!({"type": "string", "enum": djlive::parse::ROLES, "description": "One part (a role): the answer gains part (that role's entry of parts) and let, the let its gen call writes (let drop_bass_1 = ... let drop_bass = <drop_bass_1 ...>), to paste into a program of your own."})),
                    ("section", sprop("With part: the section the part is taken from (default the drop or chorus when it plays there, else the first section it plays in).", &[("maxLength", json!(32))])),
                    ("seeds", json!({
                        "description": format!("Instead of seed: many seeds, as a list ([1, 2, \"sunrise\"]) or as {{count, start}} (count seeds from start, default 1), at most {MAX_SEEDS}. The answer is programs, one compact summary a seed in order: seed, generator, cid, name, key, tempo, bars, gen, parts (role, section, sections, voice or kit, text, gen) and url and render_url; each program is stored as one generate stores it, and nothing else is. The same seeds give the same summaries."),
                        "anyOf": [
                            {"type": "array", "minItems": 1, "maxItems": MAX_SEEDS, "items": {"type": ["string", "integer"]}},
                            {"type": "object", "additionalProperties": false, "required": ["count"], "properties": {
                                "count": {"type": "integer", "minimum": 1, "maximum": MAX_SEEDS},
                                "start": {"type": "integer", "minimum": 0},
                            }},
                        ],
                    })),
                ],
                &[],
            ),
            tool(
                "eval",
                "Play a program in a browser tab",
                fill(text::EVAL_DESC, &[p, &mp]),
                [false, true, true, false],
                vec![("text", sprop("The program text. It must pass check.", &[("maxLength", mpv.clone())])), ("play", play.clone()), ("session", session.clone()), ("device", device.clone())],
                &["text"],
            ),
            tool(
                "load",
                "Load a stored program into a browser tab",
                fill(text::LOAD_DESC, &[p]),
                [false, true, true, false],
                vec![
                    ("cid", sprop("CID of a program the site has stored (render and share store theirs for an account with a confirmed email address) or of an example.", &[("maxLength", json!(100)), ("pattern", json!(CID_PAT))])),
                    ("example", sprop("Name of an example, from list_examples.", &[("maxLength", json!(64)), ("pattern", json!(NAME_PAT))])),
                    ("url", sprop(&format!("A share link: {p}/#<CID>.<packed>, a /c/ link, or a short /p/<CID> link (one made on an older host opens too) (the program must be stored here)."), &[("maxLength", json!(32768))])),
                    ("play", play.clone()),
                    ("session", session.clone()),
                    ("device", device.clone()),
                ],
                &[],
            ),
            tool("get", "What a browser tab is playing", fill(text::GET_DESC, &[p]), [true, false, true, false], vec![("session", session.clone()), ("device", device.clone())], &[]),
            tool(
                "share",
                "Make share links",
                fill(text::SHARE_DESC, &[p]),
                [false, false, true, true],
                vec![
                    ("text", sprop("The program text. It must pass check.", &[("maxLength", mpv.clone())])),
                    ("license", sprop("Rights kept with the stored program: a Creative Commons SPDX id (default CC0-1.0; CC-BY-4.0, CC-BY-SA-4.0 and the like). The site stores no other licence: keep such a program local, or send it to your phone with push_private.", &[("maxLength", json!(40))])),
                    ("forked_from", sprop("CID of the program this one was forked from. Stored with the rights.", &[("maxLength", json!(100)), ("pattern", json!(CID_PAT))])),
                    ("credits", json!({"type": "array", "items": {"type": "string", "maxLength": MAX_CREDIT_CHARS}, "maxItems": MAX_CREDITS, "description": "Who is credited, one short line each. Stored with the rights."})),
                    ("name", sprop("A name for the program (else its `#! name:` line).", &[("maxLength", json!(80))])),
                ],
                &["text"],
            ),
            tool(
                "open",
                "Open a share link",
                fill(text::OPEN_DESC, &[p]),
                [true, false, true, false],
                vec![("url", sprop("A share link (self-sealing #<CID>.<packed>, or a short <site>/p/<CID> or /c/<CID> link), a #fragment, <CID>.<packed>, or a bare CID.", &[("maxLength", json!(32768))]))],
                &["url"],
            ),
            tool(
                "render",
                "Render a program to streaming audio",
                fill(text::RENDER_DESC, &[&render_per_hour.to_string()]),
                [false, false, true, true],
                vec![
                    ("text", stored_text.clone()),
                    ("cid", cid_stored.clone()),
                    ("example", example.clone()),
                    ("format", sprop("opus (Ogg Opus, smaller, for download or <audio>) or wav (16-bit stereo, plays chunk by chunk in a web page) to listen; for a DAW: midi (a Standard MIDI File of the notes, a track per part), stems (a zip: a 32-bit float WAV per part and per deck that add up to the master, the master, the .mid and manifest.json with the CID, tempo, key, license and credits) or stems-opus (the same zip with Ogg Opus stems); stems-dry and stems-dry-opus: dry stems (each part before its deck and the master: no level, crossfader, EQ, filter, sends or master effects), with every control move they leave out, and the master's effects, in manifest.json.", &[("enum", json!(["opus", "wav", "midi", "stems", "stems-opus", "stems-dry", "stems-dry-opus"])), ("default", json!("opus"))])),
                ],
                &[],
            ),
            tool("record", "Set up a demo recording", fill(text::RECORD_DESC, &[&render_per_hour.to_string()]), [false, false, true, true], vec![("text", stored_text), ("cid", cid_stored), ("example", example)], &[]),
            tool(
                "list_examples",
                "The example programs",
                fill(text::EXAMPLES_DESC, &[p]),
                [true, false, true, false],
                vec![
                    ("name", sprop("Optional: also return this example's full text.", &[("maxLength", json!(64)), ("pattern", json!(NAME_PAT))])),
                    ("phrasebook", json!({"type": "boolean", "description": "Also return the public-domain phrasebook: lines first published before 1929, each with its text, source, year, meter, stress pattern, syllables and phoneme escapes (default false)."})),
                    ("meter", sprop("Only the phrasebook lines of this meter: a family (iambic, trochaic, anapestic, dactylic, common-meter, sprung, nursery, parallelism, oratory, call-and-response) or a word of a meter's name (pentameter). Implies phrasebook.", &[("maxLength", json!(64))])),
                    ("syllables", sprop("Only the phrasebook lines with this many syllables: a number (8) or a range (8-12). Implies phrasebook.", &[("maxLength", json!(16))])),
                    ("themes", json!({"type": "boolean", "description": "Also return the public-domain theme library: melodies, basses and figures composed and published before 1929, each as BeatScript bars in a stated key (let-ready), with its role, meter, work, composer, year and pairings (default false)."})),
                    ("key", sprop("Only the themes in this key, matched on its tonic: a key word (d, bm, db). Implies themes.", &[("maxLength", json!(16))])),
                    ("role", sprop("Only the themes of this role: melody, bass, harmony or arp. Implies themes.", &[("maxLength", json!(16))])),
                    ("composer", sprop("Only the themes by this composer (any part of the name: beethoven). Implies themes.", &[("maxLength", json!(64))])),
                    ("imports", json!({"type": "boolean", "description": "Also return what a `use SOURCE as NAME` line can name (default false): the kinds of source, each with how it is written and what the name is; the templates and their sections (canned sections: use template(passacaglia).ground as ground); the genre templates and their sections (use genre@1 techno.drop as drop); themes and phrasebook lines are listed by themes and phrasebook."})),
                    ("lexicon", json!({"type": "boolean", "description": format!("Also return the lexicon harvest (default false): the words collected from the lyrics of programs the site stores, ranked for the CC0 lexicon, at most {LEXICON_TOP}: those with an annotated escape (word=/phonemes/) first, then by how many programs gave them. Each is {{word, programs, conflict, in_lexicon, variants[{{phones, source (annotated or rule), count, first, last, cids}}]}}; conflict: two annotated pronunciations disagree. Read-only.")})),
                ],
                &[],
            ),
            tool(
                "lineage",
                "A program's family tree",
                crate::music_tools::description(p),
                [true, false, true, false],
                vec![("cid", sprop(&format!("The program: its CID, or a short {p}/p/<CID> link. It must be stored here (or be an example) and public."), &[("maxLength", json!(200))]))],
                &["cid"],
            ),
            tool(
                "genre_template",
                "A starting program for a genre",
                crate::music_tools::genre_template_description(),
                [true, false, true, false],
                vec![
                    ("genre", sprop("A genre of the BeatScript ontology: its name (techno, house, jazz, dnb, ...), genre:<name>, or its https://beatscript.app/ontology/genre/ IRI.", &[("maxLength", json!(200))])),
                    ("phrase", sprop("Optional, for vocals (found phrases, see docs/beatscript/found-phrases.md): a phrasebook id (tyger_burning_bright, from list_examples with phrasebook true) or any words. It is sung on the melody part of each section that has one, and the answer gains phrase: its source, year, meter, stress, syllables and phoneme escapes, and whether its meter fits the genre.", &[("maxLength", json!(400))])),
                    ("form", sprop("Optional (docs/beatscript/forms.md): a classical form, one of quodlibet, passacaglia, canon, rondo, fugue, theme-and-variations, or cross (a quodlibet of two sources, roles a and b). The program is then that form's template at the genre's tempo, arrange from template(<form>, <phrase>), and the answer gains form (shape, mutation plan, themes, reference track, its roles with their parts, and its numbers) and expanded (the program written out as plain BeatScript). Not with theme.", &[("maxLength", json!(64))])),
                    ("roles", json!({"type": "object", "additionalProperties": {"type": "string", "maxLength": 400}, "description": text::GENRE_TEMPLATE_ROLES})),
                    ("theme", sprop("Optional (docs/beatscript/forms.md): a theme of the public-domain theme library (ode_to_joy, pachelbel_ground, from list_examples with themes true). Its lets go into the program, moved to the genre's key, and the part of its role plays it in every section that has one; the answer gains theme. Not with form.", &[("maxLength", json!(64))])),
                ],
                &["genre"],
            ),
            tool("instruments", "Voices, kits and palettes", text::INSTRUMENTS_DESC.into(), [true, false, true, false], vec![], &[]),
            tool(
                "macros",
                "The DJ macro catalogue a macro line names",
                text::MACROS_DESC.into(),
                [true, false, true, false],
                vec![("version", json!({"type": "integer", "minimum": 1, "description": "Optional: which table, macro@N (default 1: what a bare `macro` is)."}))],
                &[],
            ),
            tool("stop", "Stop a browser tab", fill(text::STOP_DESC, &[p]), [false, true, true, false], vec![("session", session.clone()), ("device", device.clone())], &[]),
            tool("devices", "Your paired phones and booths", fill(text::DEVICES_DESC, &[p]), [true, false, true, false], vec![], &[]),
            tool(
                "marks",
                "Your drafts and marks",
                fill(text::MARKS_DESC, &[p]),
                [true, false, true, false],
                vec![
                    ("cid", sprop("Only the marks on this program (its CID). The drafts are listed whole.", &[("maxLength", json!(100)), ("pattern", json!(CID_PAT))])),
                    ("limit", json!({"type": "integer", "minimum": 1, "maximum": 500, "description": "At most this many marks and this many drafts, newest first (default 50)."})),
                ],
                &[],
            ),
            tool(
                "push_private",
                "Send a private program to your phone",
                fill(text::PUSH_PRIVATE_DESC, &[p]),
                [false, true, false, false],
                vec![
                    ("device", sprop("Id of one of your paired phones, from the devices tool.", &[("maxLength", json!(64)), ("pattern", json!(ID_PAT))])),
                    ("text", sprop("The program text, sealed here for the phone. Give text or sealed.", &[("maxLength", mpv.clone())])),
                    ("sealed", sprop("An envelope you sealed for the phone's seal_key (beatscript-seal v1). Give text or sealed.", &[("maxLength", json!(65536))])),
                    ("load", json!({"type": "boolean", "description": "Load it on the phone and leave it stopped unless play (default false: play it as eval does). A booth stores it without playing."})),
                    ("set", json!({"type": "boolean", "description": "For a booth: the text is a set, sealed as a set (default false). Not with load."})),
                    ("play", play.clone()),
                ],
                &["device"],
            ),
            tool(
                "queue",
                "Up next: queue programs on a browser tab",
                fill(text::QUEUE_DESC, &[p, &qa.to_string(), &qi.to_string(), &qid.to_string(), &qauto.to_string(), &qw.to_string()]),
                [false, true, false, false],
                vec![
                    ("action", sprop("add, remove, move, clear or skip.", &[("enum", json!(QUEUE_ACTIONS))])),
                    ("items", queue_items),
                    ("item", sprop("remove, move and skip: an item id from queue_list (q1, q2, ...) or a CID (the first queued item with it). skip with an item plays that item now; without one, the next.", &[("maxLength", json!(100))])),
                    ("to", json!({"type": "integer", "minimum": 0, "maximum": 1023, "description": "move: the index in up_next the item goes to (0 plays next; past the end is last)."})),
                    ("session", session.clone()),
                    ("device", device.clone()),
                ],
                &["action"],
            ),
            tool("queue_list", "What is up next on a browser tab", fill(text::QUEUE_LIST_DESC, &[p]), [true, false, true, false], vec![("session", session), ("device", device)], &[]),
            tool(
                "station",
                "A radio station: the track at a position",
                fill(text::STATION_DESC, &[p]),
                [true, false, true, false],
                vec![
                    ("station", sprop(&format!("The station program: its tempo and key lines and its station {{ from, next, forms }} block (at most {mp} bytes)."), &[("maxLength", mpv.clone())])),
                    ("n", json!({"type": "integer", "minimum": 0, "description": "The position: the station's track n (default 0). Track n of a station is always the same track."})),
                    ("count", json!({"type": "integer", "minimum": 1, "maximum": beatscript_api::station::MAX_COUNT, "description": format!("How many tracks from n (default 1, at most {}; with check, at most {}).", beatscript_api::station::MAX_COUNT, beatscript_api::station::MAX_CHECKED)})),
                    ("segue", json!({"type": "boolean", "description": "Also the segue after each track, track n into n+1: the cross form of their two seeds, with its own CID (default true)."})),
                    ("check", json!({"type": "boolean", "description": "Check each track and segue: {ok, expanded_cid, bars, seconds, errors} (default false). Each program checked counts as one call of the checker."})),
                    ("retune", json!({
                        "type": "object",
                        "additionalProperties": false,
                        "description": "Knobs to set before anything else, each to a value or to \"+1\" / \"-1\" for one notch: {\"tempo\": \"+1\"}, {\"seed\": 7, \"forms\": \"seeded cross\"}. The position n is kept: the answer is track n of the retuned station.",
                        "properties": {
                            "genre": {"type": "string", "description": "A genre of the seeded generator, by name (a genre has no notch)."},
                            "seed": {"type": ["string", "integer"], "description": "The first track's seed: a whole number or a word, or \"+1\" / \"-1\"."},
                            "step": {"type": "string", "description": "The walk: \"+1\", \"+2\" ... or \"~\"; a notch turns between +1 and ~."},
                            "forms": {"type": ["string", "array"], "items": {"type": "string"}, "description": "The forms in turn (\"seeded passacaglia\" or a list), or a notch: rotated by one."},
                            "tempo": {"type": ["string", "number"], "description": "40 to 300, or a notch of 2."},
                            "key": {"type": "string", "description": "A key (am, c, f#m ...), or a notch: a fifth round the circle in its own mode."},
                            "length": {"type": "string", "description": "short, standard or long, or a notch."},
                        },
                    })),
                    ("locks", json!({"type": "array", "items": {"type": "string", "enum": djlive::station::KNOBS}, "maxItems": djlive::station::KNOBS.len(), "description": "Knobs held fixed: retuning one is refused, and neighbours never turns one."})),
                    ("neighbours", json!({"type": "boolean", "description": "Also the neighbouring stations, one notch away along each unlocked knob, each with its text, its CID and its track at n (default false)."})),
                ],
                &["station"],
            ),
        ];
        v.push(listen::tool_def(p, max_prog, render_per_hour));
        v.push(artifact::tool_def(p, max_prog));
        v.push(embed::tool_def(p, max_prog));
        // the lexicon harvest, said once (text::LEXICON_DESC, also docs/beatscript/lexicon-harvest.md's)
        for t in v.iter_mut() {
            if HARVEST_TOOLS.contains(&t["name"].as_str().unwrap_or("")) {
                let d = format!("{}\n\n{}", t["description"].as_str().unwrap_or(""), text::LEXICON_DESC);
                t["description"] = json!(d);
            }
        }
        v.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
        v
    }
}

impl Tools {
    pub fn has(&self, name: &str) -> bool {
        TOOL_NAMES.contains(&name) || (name == "beta_signups" && self.beta_tool()) || name == "feedback" || (name == "feedback_inbox" && self.feedback_inbox_tool())
    }

    /// The owner's feedback inbox tool exists only when an owner is named (`-feedback-owners`, else `-beta-owners`).
    fn feedback_inbox_tool(&self) -> bool {
        crate::feedback::get(&self.app).has_owners()
    }

    /// `feedback`: send a bug report, a request or anything else. Open to everyone; a signed-in caller's key id is attached.
    fn feedback_tool(&self, c: &Caller, a: Args) -> R {
        a.only(&["kind", "text", "cid", "page", "app_version", "client"])?;
        let inp = crate::feedback::Input {
            kind: a.str("kind", 20)?.unwrap_or_default(),
            text: a.str("text", crate::feedback::MAX_TEXT * 4)?.unwrap_or_default(),
            cid: a.str("cid", 200)?,
            page: a.str("page", 200)?,
            app_version: a.str("app_version", 40)?,
            client: Some(a.str("client", 20)?.unwrap_or_else(|| "mcp".into())),
            sig: None,
        };
        let ip = if c.ip.is_empty() { "mcp-unknown".to_string() } else { compose::limits::ip_key(&c.ip) };
        crate::feedback::get(&self.app).submit(inp, &c.uid, &ip).map(sorted).map_err(Fail::from)
    }

    /// `feedback_inbox`: the owner reads and triages what was sent. Owners only.
    fn feedback_inbox(&self, c: &Caller, a: Args) -> R {
        a.only(&["action", "id", "status", "signed", "kind", "since", "limit", "days"])?;
        let f = crate::feedback::get(&self.app);
        if !c.uid.as_deref().is_some_and(|u| any_key(&self.app, u, |k| f.is_owner(k))) {
            return Err(Fail::new(403, "forbidden", "feedback_inbox is for the site's owner"));
        }
        let action = a.str("action", 20)?.unwrap_or_default();
        let mut m = Map::new();
        for k in ["id", "status", "kind", "since"] {
            if let Some(v) = a.str(k, 80)? {
                m.insert(k.into(), json!(v));
            }
        }
        if let Some(v) = a.present("signed") {
            m.insert("signed".into(), v.clone());
        }
        if let Some(v) = a.num("limit", 1.0, 500.0)? {
            m.insert("limit".into(), json!(v as u64));
        }
        if let Some(v) = a.num("days", 0.0, 3650.0)? {
            m.insert("days".into(), json!(v as i64));
        }
        f.act(&action, &Value::Object(m)).map(sorted).map_err(Fail::from)
    }

    /// The owner's beta list tool exists only when the beta flag is set and an owner is named (`-beta-owners`).
    fn beta_tool(&self) -> bool {
        let b = crate::beta::get(&self.app);
        b.enabled() && b.has_owners()
    }

    /// `beta_signups`: list the Android beta requests, mark one added, remove one, purge the removed. Owners only.
    fn beta_signups(&self, c: &Caller, a: Args) -> R {
        a.only(&["action", "email", "status"])?;
        let b = crate::beta::get(&self.app);
        if !c.uid.as_deref().is_some_and(|u| any_key(&self.app, u, |k| b.is_owner(k))) {
            return Err(Fail::new(403, "forbidden", "beta_signups is for the site's owner"));
        }
        let action = a.str("action", 20)?.unwrap_or_default();
        let email = a.str("email", 254)?.unwrap_or_default();
        let status = a.str("status", 20)?.unwrap_or_default();
        b.act(&action, &email, &status).map(sorted).map_err(Fail::from)
    }

    /// tools/list with mcp-go's cursor: base64 of the last name seen; the tools after it.
    pub fn list(&self, cursor: &str) -> Result<Value, String> {
        let mut from = 0;
        if !cursor.is_empty() {
            let c = go_base64(cursor.as_bytes()).map_err(|i| format!("illegal base64 data at input byte {i}"))?;
            let c = String::from_utf8_lossy(&c).to_string();
            from = self.list.partition_point(|t| t["name"].as_str().unwrap_or("") <= c.as_str());
        }
        Ok(Value::Array(self.list[from..].to_vec()))
    }

    /// The landing page (a browser's GET /mcp).
    pub fn landing(&self) -> Response<Body> {
        Response::builder()
            .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
            .header(header::CACHE_CONTROL, "no-cache")
            .body(crate::go_body(landing_html(&self.public, &self.list)))
            .unwrap()
    }
}

/// The landing page's HTML for `public` (the site's origin) and the tools of tools/list.
/// A description's markdown code spans (`#! beatscript 2`, `control:`) as `<code>` on the landing page, as a client
/// renders them; an unpaired backtick stays as it is. `s` is already HTML-escaped.
fn code_spans(s: &str) -> String {
    let parts: Vec<&str> = s.split('`').collect();
    let mut o = String::with_capacity(s.len() + 16);
    // an odd count of backticks leaves the last one unpaired: its part is text
    let unpaired = parts.len() % 2 == 0;
    for (i, p) in parts.iter().enumerate() {
        if i % 2 == 0 {
            o.push_str(p);
        } else if unpaired && i == parts.len() - 1 {
            o.push('`');
            o.push_str(p);
        } else {
            o.push_str("<code>");
            o.push_str(p);
            o.push_str("</code>");
        }
    }
    o
}

#[cfg(test)]
#[test]
fn code_spans_are_code_on_the_landing_page() {
    assert_eq!(code_spans("a `#! beatscript 2` line, `x` and `y"), "a <code>#! beatscript 2</code> line, <code>x</code> and `y");
    assert_eq!(code_spans("no code"), "no code");
}

pub(crate) fn landing_html(public: &str, list: &[Value]) -> String {
    let e = crate::site::html_escape;
    let p = e(public);
    let endpoint = e(&format!("{public}/mcp"));
    let mut b = format!(
        r#"<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>BeatScript MCP server</title>
<meta name="author" content="Matt York">
<link rel="me" href="https://github.com/stackdump">
<link rel="me" href="https://blog.stackdump.com/">
<link rel="stylesheet" href="/mcp.css">
</head><body>
<h1>BeatScript MCP server</h1>
<p>BeatScript: AI-assisted algorithmic composition. BeatScript is also the name of its small language for writing whole music tracks as text. This endpoint is the
<a href="https://modelcontextprotocol.io">Model Context Protocol</a> over Streamable HTTP at <code>{endpoint}</code>:
check, format, share and render programs you write, and drive a browser tab at <a href="{p}">{p}</a>.
Programs are CC0. The reading list for a model is <a href="{p}/llms.txt">{p}/llms.txt</a>.</p>
<h2>Add to Claude Code</h2>
<pre><code>claude mcp add --transport http beatscript {endpoint} --header 'Authorization: Bearer btw_...'</code></pre>
<p>The name is yours to choose; older installs may show <code>btw</code>, the same server. The token keeps its <code>btw_</code> prefix.</p>
<p>Without the header the read tools still work (check, fmt, share, open, render, list_examples, instruments);
eval, load, get, stop, devices, queue and queue_list need a token. There is no compose tool here: you write the program
(read the cheat-sheet, check it, fix every line:col error); composing from a prompt is a feature of the web app. Sign in on <a href="{p}">{p}</a> with a wallet or a browser key and press
<b>MCP token</b>. Other clients take the same URL and header:</p>
<pre><code>{{ "mcpServers": {{ "beatscript": {{ "type": "http", "url": "{endpoint}",
"headers": {{ "Authorization": "Bearer btw_..." }} }} }} }}</code></pre>
<h2>Tools ({})</h2>
"#,
        list.len()
    );
    for t in list {
        let name = t["name"].as_str().unwrap_or("");
        b.push_str(&format!(r#"<div class="tool"><span class="name">{}</span>"#, e(name)));
        if auth_tool(name) {
            b.push_str(r#"<span class="auth">needs a token</span>"#);
        }
        let d = t["description"].as_str().unwrap_or("");
        if !d.is_empty() {
            b.push_str(&format!(r#"<div class="desc">{}</div>"#, code_spans(&e(d))));
        }
        let props = t["inputSchema"]["properties"].as_object().cloned().unwrap_or_default();
        if !props.is_empty() {
            let req: Vec<&str> = t["inputSchema"]["required"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect()).unwrap_or_default();
            let mut names: Vec<&String> = props.keys().collect();
            names.sort();
            b.push_str(r#"<div class="params">"#);
            for pn in names {
                let tag = if req.contains(&pn.as_str()) { r#"<span class="req">required</span>"# } else { "" };
                let desc = props[pn]["description"].as_str().filter(|d| !d.is_empty()).map(|d| format!(" - {}", code_spans(&e(d)))).unwrap_or_default();
                b.push_str(&format!(r#"<span class="param">{}</span>{tag}{desc}<br>"#, e(pn)));
            }
            b.push_str("</div>");
        }
        b.push_str("</div>");
    }
    b.push_str(beatscript_serve::rights::FOOTER);
    b.push_str("</body></html>");
    b
}

impl Tools {

    // ---------- the call ----------

    fn caller(&self, ci: &CallInfo) -> Caller {
        let uid = if ci.token.is_empty() { None } else { token_user(&self.app, &ci.token) };
        let key = match (&uid, ci.ip.as_str()) {
            (Some(u), _) => format!("u:{u}"),
            (None, "") => "ip:unknown".into(),
            (None, ip) => format!("ip:{}", compose::limits::ip_key(ip)),
        };
        Caller { uid, ip: ci.ip.clone(), key }
    }

    fn auth_help(&self) -> String {
        compose::auth_help(&self.public)
    }

    /// One tools/call: the `CallToolResult`. The checker tools run on a blocking thread (the engine blocks).
    pub async fn call(self: &Arc<Self>, name: &str, args: Value, ci: &CallInfo) -> Value {
        let c = self.caller(ci);
        let r = if auth_tool(name) && c.uid.is_none() {
            Err(Fail::new(401, "auth_required", format!("{name} needs a signed-in caller. {}", self.auth_help())))
        } else {
            let a = match args {
                Value::Null => Ok(Args(Map::new())),
                Value::Object(m) => Ok(Args(m)),
                _ => Err(bad(format!("the arguments of {name} must be a JSON object"))),
            };
            match a {
                Err(e) => Err(e),
                Ok(a) if name == "get" => self.get(&c, a).await.map(Text::Json),
                Ok(a) => {
                    let (me, n) = (self.clone(), name.to_string());
                    tokio::task::spawn_blocking(move || me.dispatch(&n, &c, a)).await.unwrap_or_else(|_| Err(Fail::new(500, "internal", "the server could not complete that call; try again")))
                }
            }
        };
        match r {
            Ok(v) => ok_result(v),
            Err(e) => err_result(e),
        }
    }

    fn dispatch(&self, name: &str, c: &Caller, a: Args) -> Result<Text, Fail> {
        match name {
            "check" => self.check(c, a).map(Text::Json),
            "artifact" => self.artifact_tool(c, a),
            "embed" => self.embed_tool(c, a),
            "fmt" => self.fmt_tool(c, a).map(Text::Json),
            "expand" => self.expand_tool(c, a).map(Text::Json),
            "generate" => self.generate_tool(c, a).map(Text::Json),
            "flip" => self.flip_tool(c, a).map(Text::Json),
            "eval" => self.eval(c, a).map(Text::Json),
            "load" => self.load(c, a).map(Text::Json),
            "share" => self.share_tool(c, a).map(Text::Json),
            "open" => self.open(c, a).map(Text::Json),
            "render" => self.render_tool(c, a).map(Text::Json),
            "listen" => self.listen_tool(c, a).map(Text::Json),
            "record" => self.record_tool(c, a).map(Text::Json),
            "list_examples" => self.list_examples(a).map(Text::Json),
            "instruments" => self.instruments(a).map(Text::Raw),
            "macros" => macros_tool(a).map(Text::Json),
            "stop" => self.stop(c, a).map(Text::Json),
            "devices" => self.devices(c, a).map(Text::Json),
            "marks" => self.marks_tool(c, a).map(Text::Json),
            "queue" => self.queue_tool(c, a).map(Text::Json),
            "queue_list" => self.queue_list_tool(c, a).map(Text::Json),
            "genre_template" => {
                a.only(&["genre", "phrase", "form", "theme", "roles"])?;
                let g = a.str("genre", 200)?.unwrap_or_default();
                if g.trim().is_empty() {
                    return Err(bad("argument \"genre\" is empty: name a genre (techno, house, jazz ...)"));
                }
                let phrase = a.str("phrase", 400)?;
                let form = a.str("form", 64)?;
                let theme = a.str("theme", 64)?;
                // a form's roles, each bound to a source: {"a": "gen@1 dubstep seed=54876", "b": "ode_to_joy"}
                let mut roles: Vec<(String, String)> = Vec::new();
                if let Some(v) = a.present("roles") {
                    let Some(o) = v.as_object() else { return Err(bad("roles is an object: {\"ROLE\": \"SOURCE\", ...}")) };
                    if o.len() > 8 {
                        return Err(bad("at most 8 roles"));
                    }
                    for (k, v) in o {
                        let Some(src) = v.as_str().filter(|s| s.len() <= 400 && !s.contains('\n')) else { return Err(bad(format!("roles.{k} must be a source on one line, at most 400 characters"))) };
                        // a role, one part of a seed role (`a.bass`), or a form's number (`delay`)
                        let name_ok = |n: &str| !n.is_empty() && n.chars().all(|c| c.is_ascii_lowercase() || c == '_');
                        if !k.split_once('.').map_or(name_ok(k), |(r, p)| name_ok(r) && name_ok(p)) {
                            return Err(bad(format!("{k:?} is no role name")));
                        }
                        roles.push((k.clone(), src.to_string()));
                    }
                }
                self.limit_cpu(c)?;
                let v = beatscript_serve::genres::installed_template_roles(&g, phrase.as_deref(), form.as_deref(), theme.as_deref(), &roles, &self.public).map(with_references).map_err(|m| Fail::new(404, "not_found", m))?;
                Ok(Text::Json(v))
            }
            "lineage" => {
                a.only(&["cid"])?;
                let cid = a.str("cid", 200)?.unwrap_or_default();
                self.limit_cpu(c)?;
                crate::music_tools::call(&crate::lineage(&self.app), &self.public, &cid).map(Text::Json)
            }
            "push_private" => self.push_private(c, a).map(Text::Json),
            "station" => self.station_tool(c, a).map(Text::Json),
            "beta_signups" if self.beta_tool() => self.beta_signups(c, a).map(Text::Json),
            "feedback" => self.feedback_tool(c, a).map(Text::Json),
            "feedback_inbox" if self.feedback_inbox_tool() => self.feedback_inbox(c, a).map(Text::Json),
            _ => Err(Fail::new(404, "not_found", "no such tool")),
        }
    }

    // ---------- shared steps ----------

    fn ip_ceiling(&self, l: &Limiter, c: &Caller) -> Result<(), u64> {
        if c.uid.is_none() {
            return Ok(());
        }
        let ip = if c.ip.is_empty() { "unknown" } else { c.ip.as_str() };
        l.allow(&format!("ip:{}", compose::limits::ip_key(ip)))
    }

    fn limit_cpu(&self, c: &Caller) -> Result<(), Fail> {
        if let Err(r) = self.cpu.allow(&c.key) {
            return Err(Fail::from(crate::ApiError::new(429, "rate_limited", "too many calls to the checker; slow down").retry(r)));
        }
        if let Err(r) = self.ip_ceiling(&self.cpu_ip, c) {
            return Err(Fail::from(crate::ApiError::new(429, "rate_limited", "too many calls to the checker from your address; slow down").retry(r)));
        }
        Ok(())
    }

    fn check_program(&self, c: &Caller, text: &str) -> R {
        self.limit_cpu(c)?;
        Ok(self.eng.check(&c.ip, text)?)
    }

    fn program(&self, a: &Args, key: &str) -> Result<String, Fail> {
        let v = match a.str(key, self.max_prog) {
            Err(mut e) if e.err.code == "too_large" => {
                let n = a.0[key].as_str().map_or(0, str::len);
                e.err.message = format!("the program is {n} bytes; programs are limited to {} bytes (about {} lines). let and def say a pattern once, which makes it shorter.", self.max_prog, self.max_prog / 40);
                return Err(e);
            }
            r => r?,
        };
        match v {
            Some(v) if !v.trim().is_empty() => Ok(v),
            _ => Err(bad(format!("argument {} is required: the text of a BeatScript program", q(key)))),
        }
    }

    fn session(&self, a: &Args) -> Result<String, Fail> {
        let v = a.str("session", 64)?;
        match v {
            Some(s) if !id_ok(&s) => Err(bad("argument \"session\" is not a session id; copy the id the page's MCP panel shows (letters, digits, - and _)")),
            Some(s) => Ok(s),
            None => Ok(String::new()),
        }
    }

    fn target(&self, c: &Caller, a: &Args) -> Result<String, Fail> {
        let session = self.session(a)?;
        let dev = a.str("device", 64)?.unwrap_or_default();
        if dev.is_empty() {
            return Ok(session);
        }
        if !id_ok(&dev) {
            return Err(bad("argument \"device\" is not a device id; devices lists the ids of your paired phones"));
        }
        if !session.is_empty() {
            return Err(bad("give session or device, not both"));
        }
        self.hub.device_session(c.uid.as_deref().unwrap_or(""), &dev)
    }

    fn no_session(&self, session: &str) -> Fail {
        let msg = if !session.is_empty() {
            format!("No connected browser has session {} (it expired, was closed, or belongs to another account). Open {} in a browser tab, press MCP in the top bar to see its session id, and pass that id as `session`.", q(session), self.public)
        } else {
            format!("No browser is connected to drive. Open {} in a browser tab signed in as the account this token belongs to, then call again. For an anonymous tab, press MCP in the top bar of the page: it shows a session id; pass it as `session`.", self.public)
        };
        Fail::new(404, "no_session", msg)
    }

    fn push(&self, c: &Caller, session: &str, ev: SessionEvent) -> Result<usize, Fail> {
        match self.hub.push(c.uid.as_deref().unwrap_or(""), session, ev) {
            Err(e) if e.err.code == "no_session" => Err(self.no_session(session)),
            Err(e) => Err(e),
            Ok(0) => Err(self.no_session(session)),
            Ok(n) => Ok(n),
        }
    }

    fn example_cid(&self, name: &str) -> Option<String> {
        self.app.examples.list.iter().find(|e| e.name == name).map(|e| e.cid.clone())
    }

    fn example_text(&self, name: &str) -> Option<String> {
        self.app.examples.text.get(name).cloned()
    }

    /// The name a tab or a phone titles a program with: its `#! name:` line, else the name it is stored under (`meta`, or the
    /// store's for `cid`), else "".
    fn program_name(&self, text: &str, cid: &str, meta: Option<&Value>) -> String {
        let n = compose::header_name(text);
        if !n.is_empty() {
            return n;
        }
        let stored = || self.app.store.file_meta(cid);
        let m = meta.cloned().or_else(stored).unwrap_or(Value::Null);
        compose::clean_name(m["name"].as_str().unwrap_or(""))
    }

    /// `storedProgram`: (text, "store", meta).
    fn stored(&self, cid: &str) -> Option<(String, &'static str, Value)> {
        compose::stored(&self.app, cid).map(|(t, m)| (t, "store", m))
    }

    fn open_report(&self, c: &Caller, url: &str) -> R {
        self.limit_cpu(c)?;
        let rep = self.eng.open(&c.ip, url)?;
        if rep["ok"] != true || rep["verified"] != true {
            let msg = rep["error"].as_str().filter(|s| !s.is_empty()).unwrap_or("the link did not open").to_string();
            let code = if !rep["canonical"].as_str().unwrap_or("").is_empty() && rep["verified"] != true { "cid_mismatch" } else { "bad_request" };
            return Err(Fail::new(422, code, msg));
        }
        Ok(rep)
    }

    /// The lexicon harvest, of the tools in [`HARVEST_TOOLS`]: the lyric pairs of `text` (`djengine::vocal::lexicon::lyric_pairs`), recorded
    /// when the program checks and the site stores it publicly, so that the CID kept with a word always resolves here: a tool that
    /// stores one calls this after it did. Never one that uses samples or loops, says `use restricted` or is not public (none is
    /// stored, and push_private never comes here). `rep` is its check report; None checks it here, unbilled, and only when there is a
    /// pair to record. Only the word, its phonemes, the source and the CID are kept.
    fn harvest_raw(&self, text: &str, rep: Option<&Value>) -> beatscript_serve::diagnostics::Recorded {
        let mut pairs: Vec<djengine::vocal::lexicon::LyricPair> = Vec::new();
        for l in djlive::sing::lyrics(text) {
            for p in djengine::vocal::lexicon::lyric_pairs(&l) {
                if !pairs.contains(&p) {
                    pairs.push(p);
                }
            }
        }
        if pairs.is_empty() || crate::store::declares_not_public(text) {
            return Default::default();
        }
        let owned;
        let rep = match rep {
            Some(r) => r,
            None => match self.eng.check("", text) {
                Ok(v) => {
                    owned = v;
                    &owned
                }
                Err(_) => return Default::default(),
            },
        };
        let r = Rep(rep);
        if !r.ok() || r.restricted() || r.uses_assets() || self.stored(r.cid()).is_none() {
            return Default::default();
        }
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        self.harvest.record(r.cid(), &pairs, now)
    }

    /// The proof that `c` may store a program, or the refusal: `auth_required` signed out, `confirm_email` (with its link) with no
    /// confirmed address. Every tool that stores asks this first.
    fn publisher(&self, c: &Caller) -> Result<Publisher, Fail> {
        if c.uid.is_none() {
            return Err(Fail::new(401, "auth_required", format!("storing a program on the site needs a signed-in account with a confirmed email address. Nothing was stored. {}", self.auth_help())));
        }
        self.app.accounts.publisher(c.uid.as_deref()).map_err(|r| crate::ApiError::from(r).into())
    }

    /// [`Tools::harvest_raw`] as the answer's `lexicon` field.
    fn harvest(&self, text: &str, rep: Option<&Value>) -> Value {
        self.harvest_raw(text, rep).json()
    }

    // ---------- check, fmt ----------

    fn check(&self, c: &Caller, a: Args) -> R {
        a.only(&["text", "same_as", "genre", "expand"])?;
        let text = self.program(&a, "text")?;
        let genre = a.str("genre", 200)?;
        let expand = a.boolean("expand")?;
        let other = match a.str("same_as", self.max_prog)? {
            None => None,
            Some(v) if v.trim().is_empty() => return Err(bad("argument \"same_as\" is empty: give a CID or a program's text")),
            Some(v) => match bare_cid(&v) {
                Some(cid) => match self.stored(&cid) {
                    Some((t, ..)) => Some(t),
                    None => return Err(Fail::new(404, "not_found", format!("same_as: no program with CID {cid} is stored here or among the examples; pass its text instead"))),
                },
                None => Some(v),
            },
        };
        self.limit_cpu(c)?;
        let mut rep = self.eng.check_with(&c.ip, &text, expand)?;
        // the genre's conventions (the argument, else the `#! genre:` line): style warnings, never errors
        if let Some(g) = beatscript_serve::genres::wanted(&text, genre.as_deref()) {
            rep.as_object_mut().unwrap().insert("style".into(), beatscript_serve::genres::installed_style(&text, &g));
        }
        let Some(other) = other else { return Ok(rep) };
        self.limit_cpu(c)?;
        let cmp: Value = serde_json::from_str(&self.eng.same_as(&c.ip, &text, &other)?).unwrap_or(Value::Null);
        rep.as_object_mut().unwrap().insert("same_as".into(), cmp);
        Ok(rep)
    }

    fn expand_tool(&self, c: &Caller, a: Args) -> R {
        a.only(&["text", "lineage", "eject"])?;
        let text = self.program(&a, "text")?;
        let lineage = a.boolean("lineage")?;
        let eject = a.str("eject", 16)?;
        self.limit_cpu(c)?;
        match eject {
            None => Ok(self.eng.expand(&text, lineage)?),
            Some(at) => Ok(eject_at(&text, &at)?),
        }
    }

    fn fmt_tool(&self, c: &Caller, a: Args) -> R {
        a.only(&["text"])?;
        let text = self.program(&a, "text")?;
        self.limit_cpu(c)?;
        Ok(self.eng.fmt(&c.ip, &text)?)
    }

    /// A vocal flip (beatscript_api::flip, docs/beatscript/flip.md): the program and what it chose, checked; nothing stored.
    fn flip_tool(&self, c: &Caller, a: Args) -> R {
        use beatscript_api::flip::{flip, parse_phrases, AudioVocal, FlipRequest, LyricVocal, Phrase, Vocal};
        a.only(&["style", "phrases", "vocal", "key", "beat_key", "speed", "seed", "name", "lyrics", "voice", "bpm", "guide"])?;
        if a.boolean("guide")? {
            return Ok(json!({"guide": FLIP_GUIDE, "url": format!("{}/docs/flip", self.public), "resource": FLIP_RESOURCE}));
        }
        let seed = match a.present("seed") {
            None => String::new(),
            Some(Value::String(s)) if s.len() <= 64 => s.clone(),
            Some(Value::Number(n)) if n.as_u64().is_some() => n.to_string(),
            Some(_) => return Err(bad("argument \"seed\" must be a whole number or a word (at most 64 characters)")),
        };
        let vocal = if let Some(l) = a.present("lyrics") {
            if a.present("phrases").is_some() || a.present("vocal").is_some() {
                return Err(bad("give lyrics (the CC0 route) or a recording (phrases or vocal), not both"));
            }
            let lines: Vec<String> = l.as_array().ok_or_else(|| bad("argument \"lyrics\" is a list of lines"))?.iter().map(|x| x.as_str().map(str::to_string).ok_or_else(|| bad("each lyric line is a string"))).collect::<Result<_, _>>()?;
            Vocal::Lyrics(LyricVocal { lines, voice: a.str("voice", 16)?.unwrap_or_default() })
        } else {
            let mut v = match a.str("phrases", 16384)? {
                Some(t) => parse_phrases(&t).map_err(|e| bad(e))?,
                None => AudioVocal { stems: true, ..AudioVocal::default() },
            };
            if let Some(o) = a.present("vocal") {
                let o = o.as_object().ok_or_else(|| bad("argument \"vocal\" is an object"))?;
                let s = |k: &str| o.get(k).and_then(Value::as_str).map(str::to_string);
                let n = |k: &str| o.get(k).and_then(Value::as_f64);
                if let Some(x) = s("name") { v.name = x; }
                if let Some(x) = s("cid") { v.cid = x; }
                if let Some(x) = o.get("stems").and_then(Value::as_bool) { v.stems = x; }
                if let Some(x) = n("bpm") { v.bpm = x; }
                if let Some(x) = s("key") { v.key = x; }
                if let Some(x) = n("offset") { v.offset = x; }
                if let Some(x) = s("license") { v.license = x; }
                if let Some(x) = n("seconds") { v.seconds = x; }
                if let Some(ps) = o.get("phrases").and_then(Value::as_array) {
                    v.phrases = ps
                        .iter()
                        .map(|p| Phrase {
                            name: p.get("name").and_then(Value::as_str).unwrap_or("phrase").to_string(),
                            at: p.get("at").and_then(Value::as_f64).unwrap_or(0.0),
                            bars: p.get("bars").and_then(Value::as_u64).unwrap_or(8).clamp(1, 64) as u32,
                            label: p.get("label").and_then(Value::as_str).unwrap_or("active").to_string(),
                        })
                        .collect();
                }
            }
            if let Some(k) = a.str("key", 16)? {
                v.key = k;
            }
            if v.cid.is_empty() {
                return Err(bad("the vocal needs its content address: phrases (its `# let` line) or vocal.cid; or give lyrics for the CC0 route"));
            }
            if v.phrases.is_empty() && v.seconds <= 0.0 {
                return Err(bad("give the vocal's phrases (phrases, or vocal.phrases), or vocal.seconds to cut it into 8-bar runs"));
            }
            Vocal::Audio(v)
        };
        let req = FlipRequest {
            vocal,
            style: a.str("style", 32)?.unwrap_or_default(),
            seed,
            speed: a.str("speed", 16)?.unwrap_or_default(),
            key: a.str("beat_key", 16)?.unwrap_or_default(),
            name: a.str("name", 80)?.unwrap_or_default(),
            bpm: a.num("bpm", 40.0, 300.0)?,
        };
        self.limit_cpu(c)?;
        let f = flip(&req).map_err(|e| bad(e))?;
        let mut v: Value = serde_json::from_str(&f.json().js_stringified()).map_err(|e| bad(format!("flip: {e}")))?;
        let report: Value = serde_json::from_str(&beatscript_api::check_json(&f.text)).unwrap_or(Value::Null);
        let warnings: Vec<Value> = report["diagnostics"].as_array().map(|d| d.iter().filter(|x| x["severity"] != "error").filter_map(|x| x["message"].as_str().map(|m| json!(m))).collect()).unwrap_or_default();
        v["check"] = json!({"ok": report["ok"], "cid": report["cid"], "warnings": warnings});
        v["guide"] = json!(format!("{}/docs/flip.md", self.public));
        Ok(v)
    }

    /// The seeded generator (beatscript_api::generate): no model, no sign-in. For an account with a confirmed email the program is
    /// stored like a share's (public, CC0, source "generate", its seed in the meta) and comes back with its render and share
    /// links; for anyone else it comes back with a self-contained link, and nothing is stored.
    fn generate_tool(&self, c: &Caller, a: Args) -> R {
        a.only(&["genre", "bpm", "key", "length", "seed", "seeds", "generator", "part", "section", "ending"])?;
        let one_seed = |v: &Value, what: &str| match v {
            Value::String(s) if s.len() <= 64 => Ok(s.clone()),
            Value::Number(n) if n.as_u64().is_some() => Ok(n.to_string()),
            _ => Err(bad(format!("{what} must be a whole number or a word (at most 64 characters)"))),
        };
        let seed = match a.present("seed") {
            None => String::new(),
            Some(v) => one_seed(v, "argument \"seed\"")?,
        };
        let ask = GenAsk {
            req: beatscript_api::GenRequest {
                genre: a.str("genre", 32)?.unwrap_or_default(),
                bpm: a.num("bpm", 40.0, 300.0)?,
                key: a.str("key", 16)?.unwrap_or_default(),
                length: a.str("length", 16)?.unwrap_or_default(),
                seed,
                ending: a.str("ending", 8)?.unwrap_or_default(),
            },
            version: gen_version(a.present("generator"))?,
            part: a.str("part", 16)?.filter(|p| !p.trim().is_empty()),
            section: a.str("section", 32)?.filter(|s| !s.trim().is_empty()),
        };
        if let Some(p) = &ask.part {
            if !djlive::parse::ROLES.contains(&p.as_str()) {
                return Err(bad(format!("argument \"part\" is a role: one of {}", djlive::parse::ROLES.join(", "))));
            }
        }
        let Some(seeds) = a.present("seeds") else {
            self.limit_cpu(c)?;
            let mut v = generate_and_store(&self.app, &self.eng, &self.app.accounts.publisher(c.uid.as_deref()).map_err(crate::ApiError::from), &self.public, &c.ip, &ask)?;
            v["lexicon"] = if v["stored"] == true { self.harvest(v["text"].as_str().unwrap_or(""), None) } else { nothing_harvested() };
            return Ok(v);
        };
        // many seeds: a summary each, every program stored as one generate stores it, nothing else
        if a.present("seed").is_some() {
            return Err(bad("give seed or seeds, not both"));
        }
        let list: Vec<String> = match seeds {
            Value::Array(v) if !v.is_empty() && v.len() <= MAX_SEEDS => v.iter().enumerate().map(|(i, s)| one_seed(s, &format!("seeds[{i}]"))).collect::<Result<_, _>>()?,
            Value::Array(v) => return Err(bad(format!("argument \"seeds\" is a list of 1 to {MAX_SEEDS} seeds (it has {})", v.len()))),
            Value::Object(o) => {
                if let Some(k) = o.keys().find(|k| !matches!(k.as_str(), "count" | "start")) {
                    return Err(bad(format!("argument \"seeds\" takes count and start, not {}", q(k))));
                }
                let count = o.get("count").and_then(Value::as_u64).filter(|n| (1..=MAX_SEEDS as u64).contains(n)).ok_or_else(|| bad(format!("seeds.count is a whole number from 1 to {MAX_SEEDS}")))?;
                let start = match o.get("start") {
                    None | Some(Value::Null) => 1,
                    Some(v) => v.as_u64().filter(|s| *s <= u64::from(u32::MAX)).ok_or_else(|| bad("seeds.start is a whole number (the first seed)"))?,
                };
                (start..start + count).map(|s| s.to_string()).collect()
            }
            _ => return Err(bad(format!("argument \"seeds\" is a list of seeds, or {{count, start}} (at most {MAX_SEEDS})"))),
        };
        // each seed is a generate: charged as one
        for _ in &list {
            self.limit_cpu(c)?;
        }
        let by = self.app.accounts.publisher(c.uid.as_deref()).map_err(crate::ApiError::from);
        let mut out = Vec::new();
        let mut lexicon = beatscript_serve::diagnostics::Recorded::default();
        for s in list {
            let one = GenAsk { req: beatscript_api::GenRequest { seed: s, ..ask.req.clone() }, ..ask.clone() };
            let sum = generate_summary(&self.app, &self.eng, &by, &self.public, &c.ip, &one);
            // its words are recorded as one generate's are, from the text this call stored
            if let Some((t, ..)) = sum["cid"].as_str().filter(|_| sum["stored"] == true).and_then(|cid| self.stored(cid)) {
                let r = self.harvest_raw(&t, None);
                lexicon.harvested += r.harvested;
                lexicon.new += r.new;
            }
            out.push(sum);
        }
        let gen = format!("{}@{}", beatscript_api::generate::GENERATOR, ask.version);
        Ok(json!({"generator": gen, "count": out.len(), "programs": out, "license": "CC0-1.0", "lexicon": lexicon.json(), "note": "One summary a seed, in order; stored says whether the site keeps it (url and render_url are null when it does not). generate with one seed answers its text and each part's let."}))
    }

    // ---------- eval, load, stop, get ----------

    fn eval(&self, c: &Caller, a: Args) -> R {
        a.only(&["text", "play", "session", "device"])?;
        let text = self.program(&a, "text")?;
        let play = a.boolean("play")?;
        let session = self.target(c, &a)?;
        let rep = self.check_program(c, &text)?;
        let r = Rep(&rep);
        if !r.ok() {
            return Err(needs_fixing(&rep, "nothing was sent to the browser"));
        }
        // (the person's own tab or device, and nothing is stored: material the lines only name goes along, and plays where it is)
        if rep["outside"] != true || r.uses_assets() {
            if let Some(e) = private(&rep, "it cannot be played in the browser") {
                return Err(e);
            }
        }
        // (checked as it was sent, so an error is at the line and column the sender wrote; it arrives formatted)
        // a set names its members, so that to a booth it goes as `set` (site/PAIRING.md "The booth")
        let set = crate::hub::set_members(&rep, |c| self.stored(c).is_some_and(|(t, _, _)| crate::hub::set_plays(&t).is_some())).map(|m| crate::hub::set_extra(&m));
        let name = self.program_name(&text, r.cid(), None);
        let n = self.push(c, &session, SessionEvent { kind: "eval", text: beatscript_serve::autoformat::autoformat(&text, self.max_prog), cid: r.cid().into(), play, name, set })?;
        Ok(sorted(json!({
            "sent": true, "delivered": n, "cid": r.cid(), "play": play, "warnings": r.warnings(), "infos": r.infos(),
            "warning_diagnostics": warnings_of(&rep),
            "note": "Sent. The tab evaluates it like Cmd+Enter: the change lands on the next bar. get answers what is playing and any diagnostics the page reports.",
        })))
    }

    /// One of cid, example, url (a CID-only url is the cid path).
    fn one_program(&self, a: &Args) -> Result<(String, String, String), Fail> {
        let mut cid = a.str("cid", 100)?.unwrap_or_default();
        let example = a.str("example", 64)?.unwrap_or_default();
        let mut url = a.str("url", 32768)?.unwrap_or_default();
        if !url.is_empty() && a.present("cid").is_none() {
            if let Some(sc) = bare_cid(&url) {
                cid = sc;
                url.clear();
            }
        }
        let n = [!cid.is_empty(), !example.is_empty(), !url.is_empty()].iter().filter(|b| **b).count();
        if n != 1 {
            return Err(bad("give exactly one of cid, example, url"));
        }
        Ok((cid, example, url))
    }

    fn load(&self, c: &Caller, a: Args) -> R {
        a.only(&["cid", "example", "url", "play", "session", "device"])?;
        let (mut cid, example, url) = self.one_program(&a)?;
        let play = a.boolean("play")?;
        let session = self.target(c, &a)?;
        let (text, source, meta) = if !cid.is_empty() {
            if !is_cid(&cid) {
                return Err(bad("argument \"cid\" is not a CID (it starts with z)"));
            }
            match self.stored(&cid) {
                // the program as it was written (its header lines and comments, the same CID) when its file keeps it
                Some((t, src, m)) => (self.app.store.formatted(&cid).unwrap_or(t), src, Some(m)),
                None => return Err(Fail::new(404, "not_found", format!("no stored program has CID {cid}. render and share store a program for an account with a confirmed email address; for any other program pass its text to eval, or a share link as url."))),
            }
        } else if !example.is_empty() {
            if !name_ok(&example) {
                return Err(bad("argument \"example\" is an example name, as list_examples gives"));
            }
            let Some(t) = self.example_text(&example) else { return Err(Fail::new(404, "not_found", format!("no example is named {}; list_examples gives the names", q(&example)))) };
            cid = self.example_cid(&example).unwrap_or_default();
            (t, "example", None)
        } else {
            let rep = self.open_report(c, &url)?;
            cid = rep["cid"].as_str().unwrap_or("").into();
            // the text the link carried (verified: the same CID), else its canonical text
            let t = rep["text"].as_str().filter(|t| !t.trim().is_empty()).or(rep["canonical"].as_str()).unwrap_or("").to_string();
            (t, "link", None)
        };
        let name = self.program_name(&text, &cid, meta.as_ref());
        let n = self.push(c, &session, SessionEvent { kind: "load", text: beatscript_serve::autoformat::autoformat(&text, self.max_prog), cid: cid.clone(), play, name: name.clone(), set: None })?;
        Ok(sorted(json!({"sent": true, "delivered": n, "cid": cid, "source": source, "play": play, "name": name, "note": "Loaded into the tab. get answers what is playing."})))
    }

    fn stop(&self, c: &Caller, a: Args) -> R {
        a.only(&["session", "device"])?;
        let session = self.target(c, &a)?;
        let n = self.push(c, &session, SessionEvent { kind: "stop", ..Default::default() })?;
        Ok(sorted(json!({"sent": true, "delivered": n, "note": "Stopped: held filters and mutes are put back."})))
    }

    async fn get(&self, c: &Caller, a: Args) -> R {
        a.only(&["session", "device"])?;
        let mut session = self.target(c, &a)?;
        let uid = c.uid.clone().unwrap_or_default();
        let mut connected = 0;
        if session.is_empty() {
            let list = self.hub.sessions(&uid);
            if list.is_empty() {
                return Err(self.no_session(""));
            }
            let mut best = (list[0].id.clone(), list[0].last_seen.clone());
            for s in &list[1..] {
                if s.last_seen > best.1 {
                    best = (s.id.clone(), s.last_seen.clone());
                }
            }
            session = best.0;
            connected = list.len();
        }
        let st = match tokio::time::timeout(Duration::from_secs(8), self.hub.state(&uid, &session)).await {
            Err(_) => return Err(Fail::new(504, "timeout", "the server took too long; try again")),
            Ok(Err(e)) if e.err.code == "no_session" => {
                if connected > 0 {
                    return Err(Fail::new(409, "no_session", format!("{} If the tab was closed, open {} again signed in as this account, or press MCP in its top bar and pass the session id it shows as `session`.", e.err.message, self.public)));
                }
                return Err(self.no_session(&session));
            }
            Ok(Err(e)) => return Err(e),
            Ok(Ok(st)) => st,
        };
        let Value::Object(mut out) = st else { return Err(self.no_session(&session)) };
        listen::mixer_report(&mut out);
        let st_cid = out.get("cid").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let st_id = out.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
        if !st_cid.is_empty() {
            out.insert("jsonld_url".into(), json!(format!("{}/c/{st_cid}.jsonld", self.public)));
            out.insert("context".into(), json!(format!("{}/context/beatscript-v1.jsonld", self.public)));
        }
        // the program as its `<beatscript-view>` block's JSON-LD (djlive progld): canonical text, @id its CID; the same
        // document the pages embed, so a client reads one shape everywhere
        // the doc comments of the tab's text (the `#` lines above a section, let, def or arrange): `docs`, and each
        // documented section's `description` in the block
        let docs = out.get("text").and_then(Value::as_str).map(djlive::doc::doc_comments).unwrap_or_default();
        if !docs.is_empty() {
            out.insert("docs".into(), serde_json::from_str(&beatscript_api::docs_json(&docs).js_stringified()).unwrap_or(Value::Null));
        }
        if let Some(c) = out.get("text").and_then(Value::as_str).and_then(|t| djlive::compile::check(t).compiled) {
            let onto: &dyn djlive::linked::Ontology = djhost::ontology::vocabulary();
            let env = beatscript_api::web_env().env();
            let f = djlive::progld::Facts { ontology: Some(onto), docs: &docs, env: Some(&env), ..Default::default() };
            out.insert("program_ld".into(), serde_json::from_str(&djlive::progld::document(&c, &f).js_stringified()).unwrap_or(Value::Null));
        }
        if connected > 0 {
            out.insert("sessions_connected".into(), json!(connected));
        }
        if let Ok((v, _)) = self.hub.queue(&uid, &st_id, QueueOp { action: "list".into(), ..Default::default() }) {
            if let Some(u) = v["up_next"].as_array().filter(|u| !u.is_empty()) {
                out.insert("up_next".into(), Value::Array(u.clone()));
            }
            let mut qi = Map::new();
            if v["now_playing"].is_object() {
                qi.insert("now_playing".into(), v["now_playing"].clone());
            }
            qi.insert("position".into(), json!(v["position"].as_i64().unwrap_or(0)));
            qi.insert("length".into(), json!(v["up_next"].as_array().map_or(0, Vec::len)));
            if !v["paused_reason"].as_str().unwrap_or("").is_empty() {
                qi.insert("paused_reason".into(), v["paused_reason"].clone());
            }
            qi.insert("listener".into(), json!(v["listener"].as_str().unwrap_or("")));
            qi.insert("auto_advanced".into(), json!(v["auto_advanced"].as_i64().unwrap_or(0)));
            out.insert("queue".into(), Value::Object(qi));
        }
        Ok(Value::Object(out))
    }

    /// `push_private`: sealed for the phone and relayed in memory; nothing here is stored or checked against the
    /// storage gate, because nothing is stored (hub::private).
    fn push_private(&self, c: &Caller, a: Args) -> R {
        a.only(&["device", "text", "sealed", "load", "play", "set"])?;
        let Some(uid) = c.uid.as_deref() else {
            return Err(Fail::new(401, "auth_required", format!("push_private needs a signed-in caller: it goes only to your own paired phones. {}", self.auth_help())));
        };
        let dev = a.str("device", 64)?.unwrap_or_default();
        if !id_ok(&dev) {
            return Err(bad("argument \"device\" is a device id; devices lists the ids of your paired phones"));
        }
        let text = a.str("text", self.max_prog)?.unwrap_or_default();
        let sealed = a.str("sealed", beatscript_seal::MAX_ENVELOPE)?.unwrap_or_default();
        let what = match (text.is_empty(), sealed.is_empty()) {
            // (a `text` the server seals is formatted first, as eval's is; a `sealed` envelope the server cannot read)
            (false, true) => {
                let (load, set) = (a.boolean("load")?, a.boolean("set")?);
                if load && set {
                    return Err(bad("give load or set, not both"));
                }
                let kind = if set { "set" } else if load { "load" } else { "eval" };
                crate::mcp::hubapi::PrivatePush::Text { kind, text: beatscript_serve::autoformat::autoformat(&text, self.max_prog), play: a.boolean("play")? || kind == "eval" }
            }
            (true, false) => crate::mcp::hubapi::PrivatePush::Sealed(sealed),
            _ => return Err(bad("give exactly one of text, sealed")),
        };
        self.limit_cpu(c)?;
        let mut v = self.hub.push_private(uid, &dev, what, self.max_prog)?;
        v["note"] = json!("Sent to the phone only, sealed for its key; nothing was stored. The phone checks and plays it, and get with this device answers what it reports (missing samples are listed in its diagnostics).");
        Ok(sorted(v))
    }

    /// `station` (radio, docs/beatscript/radio.md): beatscript-api's answer to a station request, the one `POST /api/station` and the page's
    /// wasm give. Read-only, no sign-in, nothing stored. The walk is one call of the checker; with check, each track and segue
    /// it checks is one (as generate charges a seed).
    fn station_tool(&self, c: &Caller, a: Args) -> R {
        a.only(&["station", "n", "count", "segue", "check", "retune", "locks", "neighbours"])?;
        let text = self.program(&a, "station")?;
        let mut req = Map::new();
        req.insert("station".into(), json!(text));
        let whole = |k: &str| match a.present(k) {
            None => Ok(None),
            Some(v) if v.as_f64().is_some_and(|f| f >= 0.0 && f.fract() == 0.0) => Ok(Some(v.clone())),
            Some(_) => Err(bad(format!("argument {} must be a whole number of 0 or more", q(k)))),
        };
        if let Some(n) = whole("n")? {
            req.insert("n".into(), n);
        }
        a.num("count", 1.0, beatscript_api::station::MAX_COUNT as f64)?;
        let count = whole("count")?;
        if let Some(k) = &count {
            req.insert("count".into(), k.clone());
        }
        for k in ["segue", "check", "neighbours"] {
            if a.present(k).is_some() {
                req.insert(k.into(), json!(a.boolean(k)?));
            }
        }
        if let Some(r) = a.present("retune") {
            if !r.is_object() {
                return Err(bad("argument \"retune\" is an object of knobs, each a value or \"+1\" / \"-1\": {\"tempo\": \"+1\"}"));
            }
            req.insert("retune".into(), r.clone());
        }
        if let Some(l) = a.present("locks") {
            if !l.as_array().is_some_and(|l| l.iter().all(Value::is_string)) {
                return Err(bad(format!("argument \"locks\" is a list of knob names: {}", djlive::station::KNOBS.join(", "))));
            }
            req.insert("locks".into(), l.clone());
        }
        let segue = a.present("segue").is_none() || a.boolean("segue")?;
        // (one charge for the walk; with check, one for each program checked: a count past MAX_CHECKED is refused unchecked)
        let checked = if a.boolean("check")? { count.and_then(|k| k.as_u64()).unwrap_or(1).min(beatscript_api::station::MAX_CHECKED) * if segue { 2 } else { 1 } } else { 1 };
        for _ in 0..checked {
            self.limit_cpu(c)?;
        }
        Ok(self.eng.station(&c.ip, &Value::Object(req).to_string())?)
    }

    /// The account's drafts and marks (docs/MARKS.md), read-only: what the web editor and the phone synced.
    fn marks_tool(&self, c: &Caller, a: Args) -> R {
        a.only(&["cid", "limit"])?;
        let cid = a.str("cid", 100)?.filter(|s| !s.is_empty());
        if cid.as_deref().is_some_and(|c| !is_cid(c)) {
            return Err(bad("cid must be a program CID (z and base58)"));
        }
        let limit = match a.present("limit") {
            None => 50,
            Some(v) => v.as_u64().filter(|n| (1..=500).contains(n)).ok_or_else(|| bad("limit is a whole number from 1 to 500"))? as usize,
        };
        // the routes' store (main installs it); a server built without them (the tests' app) reads the same files
        let store = beatscript_serve::playlists::listen::installed().or_else(|| beatscript_serve::playlists::listen::Store::open(&self.app.cfg.data, 512 << 10).ok().map(Arc::new));
        let Some(store) = store else {
            return Err(Fail::new(503, "unavailable", "drafts and marks are not kept on this server"));
        };
        beatscript_serve::playlists::listen::mcp_view(&store, c.uid.as_deref().unwrap_or(""), cid.as_deref(), limit, &self.public).map_err(|e| Fail::new(e.status, &e.code, e.message))
    }

    fn devices(&self, c: &Caller, a: Args) -> R {
        a.only(&[])?;
        let mut list = self.hub.devices(c.uid.as_deref().unwrap_or(""));
        for d in list.iter_mut() {
            if let Some(k) = self.hub.device_key(c.uid.as_deref().unwrap_or(""), d["id"].as_str().unwrap_or("")) {
                // what a client seals its own private pushes for (beatscript-seal: the X25519 form of this key)
                d["seal_key"] = json!(k);
            }
        }
        let n = list.iter().filter(|d| d["connected"] == true).count();
        let mut note = "A phone's id is the device argument of eval, load, get, stop, queue and queue_list, which then reach that phone alone.".to_string();
        if list.is_empty() {
            note = format!("No phone is paired with this account. The person pairs one from {}, signed in: Mobile shows a code, and the BeatScript app scans it (menu, then Scan to connect).", self.public);
        } else if n == 0 {
            note = format!("No paired phone is connected now: one connects on its own while the BeatScript app is open on it. {note}");
        }
        Ok(sorted(json!({"devices": list, "connected": n, "note": note})))
    }

    // ---------- share, open ----------

    fn site_links(&self, url: &str, social: &str) -> (String, String) {
        let Some(i) = url.find('#') else { return (url.into(), social.into()) };
        if self.public.is_empty() {
            return (url.into(), social.into());
        }
        let frag = &url[i + 1..];
        let sealed = frag.split('~').next().unwrap_or("");
        (format!("{}/#{frag}", self.public), format!("{}/c/{sealed}", self.public))
    }

    fn rights(&self, a: &Args) -> R {
        let mut m = json!({"license": "CC0-1.0", "visibility": "public", "source": "share"});
        if let Some(v) = a.str("license", 40)? {
            if !v.trim().is_empty() {
                if !license_ok(v.trim()) {
                    return Err(bad("argument \"license\" is a short SPDX-style id such as CC0-1.0 or CC-BY-4.0"));
                }
                m["license"] = json!(v.trim());
            }
        }
        if let Some(v) = a.str("forked_from", 100)? {
            if !v.trim().is_empty() {
                if !is_cid(v.trim()) {
                    return Err(bad("argument \"forked_from\" is a CID (it starts with z)"));
                }
                m["forked_from"] = json!(v.trim());
            }
        }
        if let Some(v) = a.str("name", 80)? {
            match one_line(&v, 80) {
                Some(n) => m["name"] = json!(n),
                None if !v.trim().is_empty() => return Err(bad("argument \"name\" is one line of at most 80 characters")),
                None => {}
            }
        }
        if let Some(raw) = a.present("credits") {
            let list = raw.as_array().filter(|l| l.len() <= MAX_CREDITS).ok_or_else(|| bad(format!("argument \"credits\" is a list of at most {MAX_CREDITS} short lines")))?;
            let mut cr = Vec::new();
            for it in list {
                let line = it.as_str().and_then(|s| one_line(s, MAX_CREDIT_CHARS)).filter(|l| !l.is_empty());
                let Some(line) = line else { return Err(bad(format!("each credit is one line of 1 to {MAX_CREDIT_CHARS} characters"))) };
                cr.push(line);
            }
            m["credits"] = json!(cr);
        }
        Ok(m)
    }

    fn share_tool(&self, c: &Caller, a: Args) -> R {
        a.only(&["text", "license", "forked_from", "credits", "name"])?;
        let text = self.program(&a, "text")?;
        let meta = self.rights(&a)?;
        self.limit_cpu(c)?;
        let chk = self.eng.check(&c.ip, &text)?;
        if !Rep(&chk).ok() {
            return Err(needs_fixing(&chk, "it cannot be shared"));
        }
        if let Some(e) = private(&chk, "it cannot be shared") {
            return Err(e);
        }
        if crate::store::declares_not_public(&text) {
            return Err(Fail::new(422, "restricted", "the program says `#! visibility:` something but public, so it cannot be shared or stored: private programs never leave the machine they were written on."));
        }
        let rep = self.eng.share(&c.ip, &text)?;
        if rep["ok"] != true {
            return Err(Fail::new(422, "bad_request", "the program cannot be shared"));
        }
        let (url, social) = self.site_links(rep["url"].as_str().unwrap_or(""), rep["social_url"].as_str().unwrap_or(""));
        let mut out = json!({
            "ok": true, "url": url, "social_url": social, "cid": rep["cid"], "chars": rep["chars"],
            "canonical": rep["canonical"], "warnings": rep.get("warnings").cloned().unwrap_or(json!([])),
            "jsonld_url": format!("{social}.jsonld"), "context": format!("{}/context/beatscript-v1.jsonld", self.public),
            "note": "jsonld_url is the program as linked data (its @context is the context URL). url is the self-sealing link (the program is in the link; opening it checks the CID). social_url is the link that has a preview card.",
        });
        if let Some(n) = crate::spoken::said(&text) {
            out["spoken_note"] = json!(n);
        }
        // a program with references (a template, a gen call, a seed, a borrowed section): the CID of the program written out, which
        // a signed-in share stores beside it (expanded_url)
        let expanded = chk["expanded_cid"].as_str().filter(|x| Some(*x) != rep["cid"].as_str() && !x.is_empty()).map(str::to_string);
        if let Some(x) = &expanded {
            out["expanded_cid"] = json!(x);
            out["expanded_url"] = Value::Null;
        }
        let here = rep["cid"].as_str().is_some_and(|x| self.stored(x).is_some());
        let none = |out: &mut Value, note: String| {
            out["short_url"] = Value::Null;
            out["short_social_url"] = Value::Null;
            out["embed_url"] = Value::Null;
            out["stored"] = json!(false);
            // the social page and its JSON-LD are pages of this site: there are none for a program it does not store
            if !here {
                out["social_url"] = Value::Null;
                out["jsonld_url"] = Value::Null;
                out["note"] = json!("url is the self-sealing link: the program is in the link itself, and opening it checks the CID.");
            }
            out["short_note"] = json!(note);
        };
        let by = match self.publisher(c) {
            Ok(b) => b,
            Err(_) if c.uid.is_none() => {
                out["lexicon"] = nothing_harvested();
                none(&mut out, format!("Nothing was stored. A short (CID-only) link needs a signed-in account with a confirmed email address, because the program is stored on the site. {}", self.auth_help()));
                return Ok(sorted(out));
            }
            // the link the call can still have goes with the refusal
            Err(mut e) => {
                e.details = Some(json!({"url": out["url"], "cid": out["cid"], "stored": false}));
                return Err(e);
            }
        };
        let lim = self.share.allow(&c.key).and_then(|_| self.ip_ceiling(&self.share_ip, c));
        if let Err(r) = lim {
            return Err(Fail::from(crate::ApiError::new(429, "rate_limited", "too many programs stored by share; the self-sealing link above still works").retry(r)));
        }
        // what is stored is the canonical text (its CID is of that text); it is handed over with the formatted one, whose
        // `#! name:` header names it
        let formatted = beatscript_serve::autoformat::autoformat(&text, self.max_prog);
        match compose::put(&self.app, &self.eng, &by, &c.ip, &formatted, meta) {
            Ok((prog, _)) if prog["cid"] == rep["cid"] => {
                let cid = prog["cid"].as_str().unwrap_or("");
                out["short_url"] = json!(format!("{}/p/{cid}", self.public));
                out["short_social_url"] = json!(format!("{}/c/{cid}", self.public));
                // a stored program is a public Creative Commons one (the storage gate), so it embeds (6664)
                out["embed_url"] = json!(format!("{}{}{cid}", self.public, crate::cards::EMBED_PREFIX));
                out["stored"] = json!(true);
                out["meta"] = prog["meta"].clone();
                out["fetch_url"] = json!(format!("{}/api/programs/{cid}", self.public));
                out["note"] = json!(format!("url is the self-sealing link (the program is in the link; opening it checks the CID). short_url is the CID-only link: the program is stored on the site (public, {}; the first share's rights stay), and opening it fetches the text and checks it against the CID. social_url and short_social_url are the links that have a preview card.", prog["meta"]["license"].as_str().unwrap_or("")));
                // its expansion, stored beside it (compose::put): a program of its own, at expanded_url, under the licence its first
                // sharer gave it; or why it is not stored
                if let (Some(x), Some(l)) = (prog["expanded_cid"].as_str(), prog["expansion_license"].as_str()) {
                    out["expanded_cid"] = json!(x);
                    out["expanded_url"] = json!(format!("{}/p/{x}", self.public));
                    out["expansion_license"] = json!(l);
                    out["note"] = json!(format!("{} expanded_url is the same track with every reference written out as plain BeatScript, stored beside it as a program of its own (expanded_cid; it plays the same), under expansion_license: the first sharer's rights stay, as for any program.", out["note"].as_str().unwrap_or("")));
                } else if let Some(n) = prog["expansion_note"].as_str() {
                    out["expansion_note"] = json!(n);
                }
            }
            Ok(_) => none(&mut out, "the program could not be stored. The self-sealing link above still works.".into()),
            Err(e) => none(&mut out, format!("{}. The self-sealing link above still works.", e.err.message)),
        }
        // after the store: words are recorded from a program this call stored (or found stored), and only then
        out["lexicon"] = if out["stored"] == true { self.harvest(&text, Some(&chk)) } else { nothing_harvested() };
        Ok(sorted(out))
    }

    fn open(&self, c: &Caller, a: Args) -> R {
        a.only(&["url"])?;
        let u = a.str("url", 32768)?.unwrap_or_default();
        let u = u.trim();
        if u.is_empty() {
            return Err(bad("argument \"url\" is required: a share link, a #fragment or a CID"));
        }
        if let Some(cid) = bare_cid(u) {
            return self.open_stored(c, &cid);
        }
        self.limit_cpu(c)?;
        let rep = self.eng.open(&c.ip, u)?;
        if rep["ok"] != true {
            let msg = rep["error"].as_str().filter(|s| !s.is_empty()).unwrap_or("the link did not open").to_string();
            let code = if !rep["canonical"].as_str().unwrap_or("").is_empty() && rep["verified"] != true { "cid_mismatch" } else { "bad_request" };
            return Err(Fail::new(422, code, msg));
        }
        Ok(rep)
    }

    fn open_stored(&self, c: &Caller, cid: &str) -> R {
        let Some((text, src, meta)) = self.stored(cid) else {
            return Err(Fail::new(404, "not_found", format!("no program {cid} is stored here. A CID alone names a program but does not carry it: open the self-sealing link (#<CID>.<packed>) instead, or store the program with share, from an account with a confirmed email address.")));
        };
        self.limit_cpu(c)?;
        let chk = self.eng.check(&c.ip, &text)?;
        let r = Rep(&chk);
        if !r.ok() || r.cid().is_empty() {
            return Err(Fail::new(422, "bad_request", format!("the text stored under {cid} does not check; it is not loaded")));
        }
        if r.cid() != cid {
            return Err(Fail::new(422, "cid_mismatch", format!("refused: the text stored under {cid} is program {}, so it is not the program that CID names. It was not opened.", r.cid())));
        }
        let warnings: Vec<String> = r.diagnostics().iter().filter(|d| d["severity"] == "warning").map(|d| format!("{}:{} {}", d["line"], d["col"], d["message"].as_str().unwrap_or(""))).collect();
        Ok(sorted(json!({"ok": true, "cid": cid, "canonical": r.canonical(), "verified": true, "source": src, "meta": compose::go_meta(&meta), "warnings": warnings})))
    }

    // ---------- render, record ----------

    fn render_tool(&self, c: &Caller, a: Args) -> R {
        a.only(&["text", "cid", "example", "format"])?;
        let text = a.str("text", self.max_prog)?.unwrap_or_default();
        let mut cid = a.str("cid", 100)?.unwrap_or_default();
        let example = a.str("example", 64)?.unwrap_or_default();
        let n = [!text.trim().is_empty(), !cid.is_empty(), !example.is_empty()].iter().filter(|b| **b).count();
        if n != 1 {
            return Err(bad("give exactly one of text, cid, example"));
        }
        let format = a.str("format", 16)?.filter(|f| !f.is_empty()).unwrap_or_else(|| "opus".into());
        let export = crate::export_route::FORMATS.contains(&format.as_str());
        if format != "opus" && format != "wav" && !export {
            return Err(bad("argument \"format\" is opus, wav, midi, stems, stems-opus, stems-dry or stems-dry-opus"));
        }
        let mut seconds = None;
        let mut ends = true;
        let lexicon;
        if !cid.is_empty() {
            if !is_cid(&cid) {
                return Err(bad("argument \"cid\" is not a CID (it starts with z)"));
            }
            if self.stored(&cid).is_none() {
                return Err(Fail::new(404, "not_found", format!("no stored program has CID {cid}. Pass its text as `text`: render stores it, for a signed-in account with a confirmed email address.")));
            }
            lexicon = nothing_harvested();
        } else if !example.is_empty() {
            if !name_ok(&example) {
                return Err(bad("argument \"example\" is an example name, as list_examples gives"));
            }
            // an example is served by its CID as it is: nothing is stored
            cid = self.example_cid(&example).ok_or_else(|| Fail::new(404, "not_found", format!("no example is named {}; list_examples gives the names", q(&example))))?;
            lexicon = nothing_harvested();
        } else {
            let by = self.publisher(c)?;
            let rep = self.check_program(c, &text)?;
            if !Rep(&rep).ok() {
                return Err(needs_fixing(&rep, "it cannot be rendered"));
            }
            if let Some(e) = private(&rep, "it cannot be rendered or stored") {
                return Err(e);
            }
            let lim = self.render.allow(&c.key).and_then(|_| self.ip_ceiling(&self.render_ip, c));
            if let Err(r) = lim {
                return Err(Fail::from(crate::ApiError::new(429, "rate_limited", "too many programs submitted for rendering").retry(r)));
            }
            let (prog, _) = compose::put(&self.app, &self.eng, &by, &c.ip, &text, json!({"license": "CC0-1.0", "visibility": "public", "source": "put"}))?;
            cid = prog["cid"].as_str().unwrap_or("").to_string();
            if cid.is_empty() {
                return Err(Fail::new(500, "internal", "the store answered nothing"));
            }
            seconds = Rep(&rep).seconds();
            ends = Rep(&rep).ends();
            lexicon = self.harvest(&text, Some(&rep));
        }
        // RenderInfo: beatscript-serve renders Opus in-process, so the stream is always the format asked for
        let v = if export { crate::export_route::url_version() } else { compose::render_version(&format).to_string() };
        let stream = format!("{}/api/render/{cid}?format={format}&v={v}", self.public);
        let status = format!("{}/api/render/{cid}/status", self.public);
        // RenderInfo checks unbilled (Go: programReport, cached by CID)
        let spoken = self.stored(&cid).and_then(|(t, ..)| crate::spoken::said(&t));
        let secs = self.stored(&cid).and_then(|(t, ..)| self.eng.check("", &t).ok()).and_then(|r| Rep(&r).seconds()).unwrap_or(0.0);
        let sv = if secs > 0.0 {
            gojson::num(secs)
        } else {
            seconds.map_or(Value::Null, gojson::num)
        };
        let mut note = "stream_url is the audio, which streams as it renders (first sound within about a second). status_url says how far the render is.".to_string();
        if !ends {
            note += " This program does not end by itself (it loops, or has no timeline), so the render is cut at the server's bar limit; a line `end at bar N` gives it a length of its own.";
        }
        note += " The render plays the program as the browser's engine does (its control lines too: filters, reverb, the Wheel, moves ...).";
        if export {
            note = match format.as_str() {
                "midi" => "stream_url is a Standard MIDI File (type 1), one track per part (drums on channel 10, General MIDI), the tempo map, the key and a marker per section. The notes are the ones the render plays.".into(),
                "stems-dry" | "stems-dry-opus" => "stream_url answers 202 with {state, file, done} and Retry-After while the stems are being made, then the zip (a minute or two for a long song). Each stem is its part dry: its voices before the deck and the master (no level, crossfader, EQ, filter, sends or master effects); master.wav is the mix as it plays, and manifest.json lists every control move the parts leave out (each part's `automation`, `master_automation`) and the master's effects, with bar times.".into(),
                _ => "stream_url answers 202 with {state, file, done} and Retry-After while the stems are being made, then the zip (a minute or two for a long song). Each stem is its part as it sits in the mix, master effects applied per stem; manifest.json says how closely they add up to the master.".into(),
            };
            if !ends {
                note += " This program does not end by itself, so it is cut at the server's bar limit; a line `end at bar N` gives it a length of its own.";
            }
        }
        let mut out = json!({"cid": cid, "format": format, "stream_url": stream, "status_url": status, "license": "CC0-1.0", "seconds": sv, "lexicon": lexicon, "note": note});
        if let Some(n) = spoken {
            out["spoken_note"] = json!(n);
        }
        Ok(sorted(out))
    }

    fn record_tool(&self, c: &Caller, a: Args) -> R {
        a.only(&["text", "cid", "example"])?;
        let mut ra = Map::new();
        ra.insert("format".into(), json!("wav"));
        for k in ["text", "cid", "example"] {
            if let Some(v) = a.0.get(k) {
                ra.insert(k.into(), v.clone());
            }
        }
        let m = self.render_tool(c, Args(ra))?;
        let cid = m["cid"].as_str().unwrap_or("").to_string();
        if cid.is_empty() {
            return Err(Fail::new(500, "internal", "no CID to record"));
        }
        let p = &self.public;
        Ok(sorted(json!({
            "cid": cid, "seconds": m["seconds"], "license": "CC0-1.0", "lexicon": m["lexicon"],
            "record_url": format!("{p}/?record=1&cid={cid}"),
            "record_url_manual_clock": format!("{p}/?record=1&clock=manual&cid={cid}"),
            "audio_url": m["stream_url"],
            "recipe": sorted(json!({
                "deterministic": format!("node site/tools/record-demo.mjs --server {p} --beatscript <path to beatscript> --cid {cid} --out <dir>"),
                "needs": "Node 22+, ffmpeg and Google Chrome on your machine; the script steps the page's fake clock frame by frame, renders the audio with beatscript and muxes them",
                "outputs": ["beatscript-demo.mp4 (45-60 s, H.264 CRF 20, AAC 192k, 1920x1080, faststart)", "btw-hero-loop.mp4 and .webm (10-15 s, silent, the drop)", "btw-poster.png"],
            })),
            "note": "record_url_manual_clock has no audio and no wall clock: it only moves when window.__btw.setTime is called. audio_url is the offline render of the same program, which plays it as the browser's engine does (control lines too).",
        })))
    }

    // ---------- list_examples, instruments ----------

    fn list_examples(&self, a: Args) -> R {
        a.only(&["name", "phrasebook", "meter", "syllables", "themes", "key", "role", "composer", "lexicon", "imports"])?;
        let name = a.str("name", 64)?;
        let meter = a.str("meter", 64)?;
        let syllables = a.str("syllables", 16)?;
        let want_book = a.boolean("phrasebook")? || meter.is_some() || syllables.is_some();
        let (key, role, composer) = (a.str("key", 16)?, a.str("role", 16)?, a.str("composer", 64)?);
        let want_themes = a.boolean("themes")? || key.is_some() || role.is_some() || composer.is_some();
        let items: Vec<Value> = self
            .app
            .examples
            .list
            .iter()
            .map(|e| {
                let mut v = e.json();
                v["url"] = json!(format!("{}/examples/{}.beatscript", self.public, e.name));
                v
            })
            .collect();
        let mut out = json!({"examples": if items.is_empty() { Value::Null } else { Value::Array(items) }, "license": "CC0-1.0"});
        if let Some(n) = name.filter(|n| !n.is_empty()) {
            if !name_ok(&n) {
                return Err(bad("argument \"name\" is an example name"));
            }
            let Some(t) = self.example_text(&n) else { return Err(Fail::new(404, "not_found", format!("no example is named {}; the names are in the list", q(&n)))) };
            out["name"] = json!(n);
            out["text"] = json!(t);
        }
        if want_book {
            out["phrasebook"] = beatscript_serve::found::lines(meter.as_deref(), syllables.as_deref()).map_err(|m| bad(&m))?;
        }
        if want_themes {
            out["themes"] = beatscript_serve::themes::list(key.as_deref(), role.as_deref(), composer.as_deref()).map_err(|m| bad(&m))?;
        }
        if a.boolean("imports")? {
            out["imports"] = beatscript_serve::forms::imports();
        }
        if a.boolean("lexicon")? {
            out["lexicon"] = json!({
                "words": self.harvest.top(LEXICON_TOP),
                "total": self.harvest.len(),
                "note": "The lexicon harvest (docs/beatscript/lexicon-harvest.md): pairs taken from the lyrics of programs the site stores, when one is given to share, render, record or generate. Annotated pairs (word=/phonemes/) are strong, rule pairs weak. A person adds words to the CC0 lexicon from the weekly proposal; nothing here changes it.",
            });
        }
        Ok(sorted(out))
    }

    fn instruments(&self, a: Args) -> Result<String, Fail> {
        a.only(&[])?;
        let mut c = self.inst.lock().unwrap();
        if let Some((at, raw)) = c.as_ref() {
            if at.elapsed() < Duration::from_secs(300) {
                return Ok(raw.clone());
            }
        }
        let raw = self.eng.instruments();
        *c = Some((Instant::now(), raw.clone()));
        Ok(raw)
    }

    // ---------- queue ----------

    fn limit_queue(&self, c: &Caller) -> Result<(), Fail> {
        if let Err(r) = self.queue_lim.allow(&c.key) {
            return Err(Fail::from(crate::ApiError::new(429, "rate_limited", "too many queue writes; slow down").retry(r)));
        }
        if let Err(r) = self.ip_ceiling(&self.queue_ip, c) {
            return Err(Fail::from(crate::ApiError::new(429, "rate_limited", "too many queue writes from your address; slow down").retry(r)));
        }
        Ok(())
    }

    /// `queue_list`: the up-next list as it is, changing nothing (no write budget is spent).
    fn queue_list_tool(&self, c: &Caller, a: Args) -> R {
        a.only(&["session", "device"])?;
        let session = self.target(c, &a)?;
        let (v, _) = self.hub_queue(c, &session, QueueOp { action: "list".into(), ..Default::default() })?;
        Ok(sorted(json!({"queue": v})))
    }

    /// One queue operation on the hub; no tab says how to connect one.
    fn hub_queue(&self, c: &Caller, session: &str, op: QueueOp) -> Result<(Value, bool), Fail> {
        self.hub.queue(c.uid.as_deref().unwrap_or(""), session, op).map_err(|e| if e.err.code == "no_session" { self.no_session(session) } else { e })
    }

    fn queue_tool(&self, c: &Caller, a: Args) -> R {
        a.only(&["action", "items", "item", "to", "session", "device"])?;
        let action = a.str("action", 10)?.unwrap_or_default();
        // (it read the list until 2026-12-26: a client with the old schema is told where that went)
        if action == "list" {
            return Err(bad("queue has no action \"list\": the queue_list tool reads the queue (session or device, as here)"));
        }
        if !QUEUE_ACTIONS.contains(&action.as_str()) {
            return Err(bad(format!("argument \"action\" must be one of {}", QUEUE_ACTIONS.join(", "))));
        }
        if a.0.contains_key("items") && action != "add" {
            return Err(bad("items is for action add"));
        }
        let item = a.str("item", 100)?;
        if item.is_some() && !matches!(action.as_str(), "remove" | "move" | "skip") {
            return Err(bad("item is for actions remove, move and skip"));
        }
        let item = item.unwrap_or_default();
        if matches!(action.as_str(), "remove" | "move") && item.trim().is_empty() {
            return Err(bad(format!("{action} needs item: an item id from queue_list, or a CID")));
        }
        let to = a.num("to", 0.0, 1023.0)?;
        if to.is_some() && action != "move" {
            return Err(bad("to is for action move"));
        }
        if to.is_some_and(|t| t != t.trunc()) {
            return Err(bad("argument \"to\" must be a whole number"));
        }
        if action == "move" && to.is_none() {
            return Err(bad("move needs to: the index in up_next the item goes to (0 plays next)"));
        }
        let session = self.target(c, &a)?;
        self.limit_queue(c)?;
        let mut op = QueueOp { action: action.clone(), items: Vec::new(), remove: item, to: to.unwrap_or(0.0) as usize };
        if action == "add" {
            op.items = self.queue_items(c, &a)?;
        }
        let op_item = op.remove.trim().to_string();
        let (v, sent) = self.hub_queue(c, &session, op)?;
        let mut out = json!({"action": action, "queue": v});
        match action.as_str() {
            "skip" => {
                out["skipped"] = json!(sent);
                let paused = v["paused_reason"].as_str().unwrap_or("");
                let listener = v["listener"].as_str().unwrap_or("");
                let note = if sent {
                    if op_item.is_empty() { "The tab was asked to play the next item now. get answers what it plays.".to_string() } else { format!("The tab was asked to play {op_item} now. get answers what it plays.") }
                } else if v["up_next"].as_array().is_none_or(|u| u.is_empty()) {
                    "The queue is empty: nothing to skip to.".into()
                } else if !paused.is_empty() {
                    format!("Not skipped: the queue is paused ({paused}) until someone interacts with the page. Only a person on the page can resume it.")
                } else if listener != "present" {
                    format!("Not skipped: no listener is present on the tab ({listener}). The queue advances only while someone is listening.")
                } else {
                    "Not skipped: the tab has no live connection.".into()
                };
                out["note"] = json!(note);
            }
            "add" => out["note"] = json!("Queued. The tab plays them in order after the current program ends (get answers what is playing). Nothing is composed or rendered for a queue."),
            _ => {}
        }
        Ok(sorted(out))
    }

    fn queue_items(&self, c: &Caller, a: &Args) -> Result<Vec<QueueItem>, Fail> {
        let raw = a.0.get("items").and_then(|v| v.as_array()).filter(|r| !r.is_empty()).ok_or_else(|| bad("add needs items: a list of {cid}, {example} or {url} objects"))?;
        let max = self.queue.1;
        if raw.len() > max {
            return Err(Fail::new(413, "too_large", format!("one add takes at most {max} items; this one has {}", raw.len())));
        }
        let mut out = Vec::new();
        for (i, r) in raw.iter().enumerate() {
            let Some(m) = r.as_object() else { return Err(bad(format!("items[{i}] must be an object"))) };
            match self.queue_item(c, &Args(m.clone())) {
                Ok(it) => out.push(it),
                Err(mut e) => {
                    e.err.message = format!("items[{i}]: {}", e.err.message);
                    return Err(e);
                }
            }
        }
        Ok(out)
    }

    fn queue_item(&self, c: &Caller, a: &Args) -> Result<QueueItem, Fail> {
        a.only(&["cid", "example", "url", "bars", "minutes", "title"])?;
        let (cid, example, url) = self.one_program(a)?;
        let bars = a.num("bars", 1.0, 1024.0)?;
        if bars.is_some_and(|b| b != b.trunc()) {
            return Err(bad("argument \"bars\" must be a whole number"));
        }
        let minutes = a.num("minutes", 0.1, 120.0)?;
        if bars.is_some() && minutes.is_some() {
            return Err(bad("give bars or minutes, not both"));
        }
        let mut title = match a.str("title", 320)? {
            Some(t) => one_line(&t, 80).ok_or_else(|| bad("argument \"title\" must be one line of at most 80 characters"))?,
            None => String::new(),
        };
        let mut it = QueueItem { bars: bars.unwrap_or(0.0) as i64, minutes: minutes.unwrap_or(0.0), ..Default::default() };
        if !cid.is_empty() {
            if !is_cid(&cid) {
                return Err(bad("argument \"cid\" is not a CID (it starts with z)"));
            }
            let Some((text, src, meta)) = self.stored(&cid) else {
                return Err(Fail::new(404, "not_found", format!("no stored program has CID {cid}. The queue plays only programs that exist: store one first (render or share, from an account with a confirmed email address), then queue its CID, or queue a share link.")));
            };
            queue_gate(&text, &meta)?;
            it.cid = cid.clone();
            it.source = src.into();
            if title.is_empty() {
                title = meta["name"].as_str().unwrap_or("").into();
            }
        } else if !example.is_empty() {
            if !name_ok(&example) {
                return Err(bad("argument \"example\" is an example name, as list_examples gives"));
            }
            if self.example_text(&example).is_none() {
                return Err(Fail::new(404, "not_found", format!("no example is named {}; list_examples gives the names", q(&example))));
            }
            it.cid = self.example_cid(&example).unwrap_or_default();
            it.source = "example".into();
            it.example = example.clone();
            if title.is_empty() {
                title = self.app.examples.list.iter().find(|e| e.name == example).map(|e| e.title.clone()).unwrap_or_default();
            }
        } else {
            let rep = self.open_report(c, &url)?;
            it.cid = rep["cid"].as_str().unwrap_or("").into();
            it.source = "link".into();
            match self.stored(&it.cid) {
                Some((text, src, meta)) => {
                    queue_gate(&text, &meta)?;
                    it.source = src.into();
                }
                None => {
                    // held in memory for the queue, never written: gated all the same (a link carries no rights,
                    // so it is taken as CC0-1.0, as a stored one would be)
                    // the text the link carried (verified: the same CID), its `#!` header lines and comments kept, as `load`
                    // sends it, else its canonical text: the gate reads the headers too (`#! visibility:`)
                    let t = rep["text"].as_str().filter(|t| !t.trim().is_empty()).or(rep["canonical"].as_str()).unwrap_or("");
                    queue_gate(t, &Value::Null)?;
                    it.text = beatscript_serve::autoformat::autoformat(t, self.max_prog);
                }
            }
        }
        it.title = title;
        Ok(it)
    }
}

enum Text {
    Json(Value),
    Raw(String),
    /// A summary and a page (artifact): two text blocks, the JSON summary first, then the page as it is.
    Page(Value, String),
}

fn ok_result(t: Text) -> Value {
    let s = match t {
        Text::Json(v) => gojson::to_string(&v),
        Text::Raw(s) => s,
        // no structuredContent: a client that prefers it would drop the page (pflow_artifact's reason too)
        Text::Page(v, html) => return json!({"content": [{"type": "text", "text": gojson::to_string(&v)}, {"type": "text", "text": html}]}),
    };
    json!({"content": [{"type": "text", "text": s}]})
}

/// `errResult`: isError, the site's error body as the text (with "Retry after N seconds." when the words lack it).
fn err_result(mut e: Fail) -> Value {
    if e.err.retry_after > 0 && !e.err.message.to_lowercase().contains("retry") {
        e.err.message += &format!(" Retry after {} seconds.", e.err.retry_after);
    }
    let s = gojson::to_string(&json!({"error": e.json()}));
    json!({"content": [{"type": "text", "text": s}], "isError": true})
}

/// `needsFixing`.
fn needs_fixing(rep: &Value, what: &str) -> Fail {
    let r = Rep(rep);
    let mut e = Fail::new(422, "bad_request", format!("the program has {} error(s), so {what}. Each diagnostic has its line and col, help (what would fix it) and render (the caret form); check gives the same list.", r.errors()));
    e.details = Some(json!({"diagnostics": r.diagnostics(), "errors": r.errors(), "warnings": r.warnings(), "infos": r.infos()}));
    e
}

/// `private`.
/// The storage gate for what the server holds in a queue: an example, or a program the gate admits.
fn queue_gate(text: &str, meta: &Value) -> Result<(), Fail> {
    if meta["source"] == "example" {
        return Ok(());
    }
    beatscript_serve::gate::admit(text, meta["license"].as_str().unwrap_or(""), meta["visibility"].as_str().unwrap_or("")).map(|_| ()).map_err(|r| Fail::new(r.status, r.code, r.message))
}

fn private(rep: &Value, what: &str) -> Option<Fail> {
    let r = Rep(rep);
    if r.restricted() {
        return Some(Fail::new(422, "restricted", format!("the program says `use restricted`, uses a restricted asset or names other material from outside itself, so {what}: private programs never leave the machine they were written on.")));
    }
    if r.uses_assets() {
        return Some(Fail::new(422, "restricted", format!("the program uses `sample` or `loop` assets, which this site has no files for, so {what}. The voices the instruments tool lists play here.")));
    }
    None
}

/// An answer that carries a program (`text`, its `cid`) gains what the recipe makes, as check says it (beatscript_api::resolution):
/// `expanded_cid`, and `refs` and `resolution` when the program has references. genre_template and generate add these.
/// `expand` with `eject` ("line:col", 1-based): the program with the one reference there written out in place under its
/// `# from: <call> -> <cid>` line (djlive::refs::eject), the rest as they are. Answers {ok, text, cid, ejected: {call, kind,
/// half, place, name, resolved, from}}; the text plays as the program did.
fn eject_at(text: &str, at: &str) -> Result<Value, Fail> {
    let (l, c) = at.split_once(':').and_then(|(l, c)| Some((l.parse::<usize>().ok()?, c.parse::<usize>().ok()?))).ok_or_else(|| bad("eject is line:col, 1-based: 5:19"))?;
    let norm = djlive::lex::normalise_input(text).to_string();
    let line_start = norm.split_inclusive('\n').take(l.saturating_sub(1)).map(str::len).sum::<usize>();
    let byte = (line_start + c.saturating_sub(1)).min(norm.len());
    let env = beatscript_api::web_env().env();
    let site = match djlive::refs::site_at(&norm, &env, byte) {
        None => return Err(bad(format!("nothing at {at} is a reference (a gen@N call, a seed(...), a <cid>.drop or a template(...))"))),
        Some(Err(ds)) => return Err(bad(ds.first().map_or("the references do not check".to_string(), |d| d.message.clone()))),
        Some(Ok(s)) => s,
    };
    let out = djlive::refs::eject_site(&norm, &site);
    let rep: Value = serde_json::from_str(&beatscript_api::check_json(&out)).unwrap_or(Value::Null);
    Ok(json!({
        "ok": rep["ok"],
        "text": out,
        "cid": rep["cid"],
        "ejected": {"call": site.call, "kind": site.kind, "half": site.half, "place": site.place, "name": site.name, "resolved": site.resolved, "from": djlive::refs::from_line(&site)},
        "diagnostics": rep["diagnostics"],
    }))
}

pub fn with_references(mut v: Value) -> Value {
    let (Some(t), Some(cid)) = (v["text"].as_str().map(str::to_string), v["cid"].as_str().filter(|c| !c.is_empty()).map(str::to_string)) else { return v };
    for (k, x) in beatscript_api::resolution::fields(&t, &cid, false) {
        v[k] = serde_json::from_str(&x.js_stringified()).unwrap_or(Value::Null);
    }
    v
}

/// `warningsOf`: null when there are none (a nil slice).
fn warnings_of(rep: &Value) -> Value {
    let w: Vec<Value> = Rep(rep).diagnostics().into_iter().filter(|d| d["severity"] == "warning").collect();
    if w.is_empty() {
        Value::Null
    } else {
        Value::Array(w)
    }
}

#[cfg(test)]
mod exposure;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bare_cids() {
        let c = "z4EBG9jAWvWyiVNF43gMjU5wYinuLmnAfWLhAVK41gqupdYGvVo";
        assert_eq!(bare_cid(c).as_deref(), Some(c));
        assert_eq!(bare_cid(&format!("#{c}")).as_deref(), Some(c));
        assert_eq!(bare_cid(&format!("https://beatscript.app/p/{c}")).as_deref(), Some(c));
        assert_eq!(bare_cid(&format!("https://beatscript.app/c/{c}/")).as_deref(), Some(c));
        assert_eq!(bare_cid(&format!("https://beatscript.app/#{c}?x=1")).as_deref(), Some(c));
        assert_eq!(bare_cid(&format!("https://beatscript.app/#{c}.abc")), None);
        assert_eq!(bare_cid(&format!("https://beatscript.app/c/{c}.abc")), None);
    }

    /// src/mcp/testdata/tools-list.json (from Go's mcpsrv test fixture; public origin https://beatscript.app since links
    /// moved there): the same tools, descriptions and schemas. The fixture is re-indented with sorted keys; the wire order is checked
    /// by the contract test.
    #[test]
    fn tools_list_matches_go_fixture() {
        let got = json!({"tools": tool_list("https://beatscript.app", 16384, 60, 30, (50, 20, 30, 8, 30))});
        // BEATSCRIPT_UPDATE_TOOLS_LIST=1 (or the older BTW_UPDATE_TOOLS_LIST=1): rewrite the fixture from the list (a tool added
        // or reworded on purpose: listen, get's mixer)
        if beatscript_serve::env_var("UPDATE_TOOLS_LIST").is_some() {
            let path = concat!(env!("CARGO_MANIFEST_DIR"), "/src/mcp/testdata/tools-list.json");
            std::fs::write(path, serde_json::to_string_pretty(&gojson::sorted_deep(got.clone())).unwrap() + "\n").unwrap();
        }
        let want: Value = serde_json::from_str(&std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/mcp/testdata/tools-list.json")).unwrap()).unwrap();
        let (w, g) = (gojson::sorted_deep(want), gojson::sorted_deep(got));
        for (a, b) in w["tools"].as_array().unwrap().iter().zip(g["tools"].as_array().unwrap()) {
            assert_eq!(a, b, "tool {}", a["name"]);
        }
        assert_eq!(w, g);
        let names: Vec<&str> = g["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
        let mut want_names = TOOL_NAMES.to_vec();
        want_names.sort();
        assert_eq!(names, want_names);
    }

    /// A hub that takes every push (a tab is always there), for the tools that need one.
    pub(super) struct TakesAll;

    impl HubApi for TakesAll {
        fn push(&self, _: &str, _: &str, _: SessionEvent) -> Result<usize, Fail> {
            Ok(1)
        }
        fn state<'a>(&'a self, _: &'a str, _: &'a str) -> super::super::hubapi::BoxFut<'a, Result<Value, Fail>> {
            Box::pin(async { Ok(json!({})) })
        }
        fn sessions(&self, _: &str) -> Vec<super::super::hubapi::SessionInfo> {
            Vec::new()
        }
        fn devices(&self, _: &str) -> Vec<Value> {
            Vec::new()
        }
        fn device_session(&self, _: &str, _: &str) -> Result<String, Fail> {
            Ok(String::new())
        }
        fn queue(&self, _: &str, _: &str, _: QueueOp) -> Result<(Value, bool), Fail> {
            Ok((json!({"up_next": []}), false))
        }
        fn push_private(&self, _: &str, _: &str, _: super::super::hubapi::PrivatePush, _: usize) -> Result<Value, Fail> {
            Ok(json!({"sent": true}))
        }
    }

    /// A hub that keeps what it is sent, to see what a tab or a phone receives.
    #[derive(Default)]
    struct Keeps(Mutex<Vec<SessionEvent>>);

    impl HubApi for Keeps {
        fn push(&self, _: &str, _: &str, ev: SessionEvent) -> Result<usize, Fail> {
            self.0.lock().unwrap().push(ev);
            Ok(1)
        }
        fn state<'a>(&'a self, _: &'a str, _: &'a str) -> super::super::hubapi::BoxFut<'a, Result<Value, Fail>> {
            Box::pin(async { Ok(json!({})) })
        }
        fn sessions(&self, _: &str) -> Vec<super::super::hubapi::SessionInfo> {
            Vec::new()
        }
        fn devices(&self, _: &str) -> Vec<Value> {
            Vec::new()
        }
        fn device_session(&self, _: &str, _: &str) -> Result<String, Fail> {
            Ok(String::new())
        }
        fn queue(&self, _: &str, _: &str, _: QueueOp) -> Result<(Value, bool), Fail> {
            Ok((json!({"up_next": []}), false))
        }
    }

    /// A stored program loaded by CID arrives as it was shared: its `#! name:` line and comments, the same CID, and its name;
    /// one stored without them (sent canonical) arrives canonical, titled by the name it is stored under.
    #[test]
    fn load_sends_the_program_as_it_was_written_and_its_name() {
        let dir = std::env::temp_dir().join(format!("btw-tools-load-named-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let app = crate::test_app(&dir);
        crate::test_confirm(&app, "u-test");
        let mut t = Tools::new(&app);
        let hub = Arc::new(Keeps::default());
        t.set_hub(hub.clone());
        let named = "#! beatscript 2\n#! name: Jazzy's Rave (synth)\n# a jazzy rave\ntempo 140\nkey dm\n\n# the drums\ndeck A: kick e(4, 16) | hihat e(8, 16)  # four on the floor\n";
        let s = answer(&t, "share", json!({"text": named}));
        let cid = s["cid"].as_str().unwrap().to_string();
        let v = answer(&t, "load", json!({"cid": cid}));
        assert_eq!((v["cid"].as_str(), v["name"].as_str()), (Some(cid.as_str()), Some("Jazzy's Rave (synth)")), "{v}");
        let ev = hub.0.lock().unwrap().pop().unwrap();
        assert_eq!((ev.kind, ev.cid.as_str(), ev.name.as_str()), ("load", cid.as_str(), "Jazzy's Rave (synth)"));
        assert!(ev.text.contains("#! name: Jazzy's Rave (synth)") && ev.text.contains("# the drums") && ev.text.contains("# four on the floor"), "{}", ev.text);
        let check = |t: &str| serde_json::from_str::<Value>(&beatscript_api::check_json(t)).unwrap()["cid"].as_str().unwrap().to_string();
        assert_eq!(check(&ev.text), cid, "the text sent is the program the CID names");
        // eval names the program by its name line
        answer(&t, "eval", json!({"text": named}));
        assert_eq!(hub.0.lock().unwrap().pop().unwrap().name, "Jazzy's Rave (synth)");
        // a program shared canonical, its name given beside it: the canonical text, titled by its stored name
        let bare = "#! beatscript 2\ntempo 120\ndeck A: kick x ~ x ~\n";
        let s = answer(&t, "share", json!({"text": bare, "name": "Plain"}));
        let bare_cid = s["cid"].as_str().unwrap().to_string();
        answer(&t, "load", json!({"cid": bare_cid}));
        let ev = hub.0.lock().unwrap().pop().unwrap();
        assert_eq!((ev.text.as_str(), ev.name.as_str()), (bare, "Plain"));
        std::fs::remove_dir_all(&dir).ok();
    }

    /// A share link queued (a program not stored here) is queued as the link carried it: its `#! name:` line and comments
    /// kept, the same CID; only the CID is of the canonical text.
    #[test]
    fn a_queued_link_keeps_its_headers_and_comments() {
        let dir = std::env::temp_dir().join(format!("btw-tools-queue-link-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let app = crate::test_app(&dir);
        crate::test_confirm(&app, "u-test");
        let mut t = Tools::new(&app);
        t.set_hub(Arc::new(Keeps::default()));
        let named = "#! beatscript 2\n#! name: Queued Link\n# a note kept with the program\ntempo 128\n\ndeck A: kick e(4, 16)  # four on the floor\n";
        let sh: Value = serde_json::from_str(&beatscript_api::share_json(named, None, false, "")).unwrap();
        let (url, cid) = (sh["url"].as_str().unwrap().to_string(), sh["cid"].as_str().unwrap().to_string());
        assert!(t.stored(&cid).is_none(), "the link's program is not stored: the queue holds its text");
        let c = Caller { uid: Some("u-test".into()), ip: "127.0.0.1".into(), key: "u:u-test".into() };
        let Value::Object(m) = json!({"items": [{"url": url}]}) else { panic!("args") };
        let items = t.queue_items(&c, &Args(m)).unwrap_or_else(|e| panic!("queue add: {}", e.err.message));
        let it = &items[0];
        assert_eq!(it.cid, cid);
        assert!(it.text.contains("#! name: Queued Link") && it.text.contains("# a note kept") && it.text.contains("# four on the floor"), "{}", it.text);
        let check = |t: &str| serde_json::from_str::<Value>(&beatscript_api::check_json(t)).unwrap()["cid"].as_str().unwrap().to_string();
        assert_eq!(check(&it.text), cid, "the text queued is the program the CID names");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// `queue` only changes the tab's list and `queue_list` only reads it: the hub sees one "list" and nothing else from the
    /// reader, the old `action: list` is refused by name before the hub is asked, and reading spends none of the write budget.
    #[test]
    fn queue_list_reads_and_queue_changes() {
        #[derive(Default)]
        struct Ops(Mutex<Vec<String>>);
        impl HubApi for Ops {
            fn push(&self, _: &str, _: &str, _: SessionEvent) -> Result<usize, Fail> {
                panic!("nothing is pushed")
            }
            fn state<'a>(&'a self, _: &'a str, _: &'a str) -> super::super::hubapi::BoxFut<'a, Result<Value, Fail>> {
                Box::pin(async { Ok(json!({})) })
            }
            fn sessions(&self, _: &str) -> Vec<super::super::hubapi::SessionInfo> {
                Vec::new()
            }
            fn devices(&self, _: &str) -> Vec<Value> {
                Vec::new()
            }
            fn device_session(&self, _: &str, _: &str) -> Result<String, Fail> {
                Ok(String::new())
            }
            fn queue(&self, _: &str, session: &str, op: QueueOp) -> Result<(Value, bool), Fail> {
                if session == "gone123" {
                    return Err(Fail::new(404, "no_session", "gone"));
                }
                self.0.lock().unwrap().push(op.action);
                Ok((json!({"up_next": [], "position": 0}), false))
            }
        }
        let dir = std::env::temp_dir().join(format!("btw-tools-queue-list-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let app = crate::test_app(&dir);
        crate::test_confirm(&app, "u-test");
        let mut t = Tools::new(&app);
        let hub = Arc::new(Ops::default());
        t.set_hub(hub.clone());
        let c = Caller { uid: Some("u-test".into()), ip: "127.0.0.1".into(), key: "u:u-test".into() };
        let refused = |name: &str, args: Value| {
            let Value::Object(m) = args else { panic!("args") };
            match t.dispatch(name, &c, Args(m)) {
                Err(e) => e.err,
                Ok(_) => panic!("{name} was not refused"),
            }
        };
        let e = refused("queue", json!({"action": "list"}));
        assert_eq!(e.code, "bad_request");
        assert!(e.message.contains("queue_list"), "{}", e.message);
        assert!(!refused("queue", json!({"action": "play"})).message.contains("list"), "the actions named are the ones it takes");
        assert_eq!(refused("queue_list", json!({"action": "add"})).code, "bad_request");
        assert_eq!(refused("queue_list", json!({"session": "gone123"})).code, "no_session");
        assert!(hub.0.lock().unwrap().is_empty(), "a refused call reached the hub");
        // more reads than the writes a minute allowed, then a write still goes through
        for _ in 0..40 {
            assert_eq!(answer(&t, "queue_list", json!({}))["queue"]["position"], 0);
        }
        answer(&t, "queue", json!({"action": "clear"}));
        let ops = hub.0.lock().unwrap();
        assert!(ops.len() == 41 && ops[..40].iter().all(|o| o == "list") && ops[40] == "clear", "{ops:?}");
        // both need a signed-in caller
        assert!(auth_tool("queue") && auth_tool("queue_list"));
        std::fs::remove_dir_all(&dir).ok();
    }

    fn answer(t: &Tools, name: &str, args: Value) -> Value {
        let c = Caller { uid: Some("u-test".into()), ip: "127.0.0.1".into(), key: "u:u-test".into() };
        let Value::Object(m) = args else { panic!("args") };
        match t.dispatch(name, &c, Args(m)) {
            Ok(Text::Json(v)) => v,
            Ok(Text::Raw(s)) => serde_json::from_str(&s).unwrap(),
            Ok(Text::Page(mut v, html)) => {
                v["html"] = json!(html);
                v
            }
            Err(e) => panic!("{name}: {}", e.err.message),
        }
    }

    /// 6666: the tools that store a program record its lyric pairs, and say so in their answer's `lexicon`. Every other
    /// tool records nothing: a checked, played, queued or listened-to program leaves no word behind.
    #[test]
    fn only_the_storing_tools_harvest_the_lyric_and_say_so() {
        let dir = std::env::temp_dir().join(format!("btw-tools-harvest-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let app = crate::test_app(&dir);
        crate::test_confirm(&app, "u-test");
        crate::ontology::install_genres();
        let mut t = Tools::new(&app);
        t.set_hub(Arc::new(TakesAll));
        let prog = "tempo 120\nkey am\ndeck B: melody c4 e4 g4 e4 | harmony chord(am)\ndeck B: sing \"zorblax=/z oh r b l ae k s/ on the road\" on melody\n";
        let lex = |v: &Value| (v["lexicon"]["harvested"].as_u64(), v["lexicon"]["new"].as_u64());
        // checking it records nothing (and an annotated word is not a lexicon miss)
        let v = answer(&t, "check", json!({"text": prog}));
        assert_eq!(v["ok"], true, "{v}");
        assert!(!v["diagnostics"].as_array().unwrap().iter().any(|d| d["message"].as_str().unwrap_or("").contains("zorblax")), "{v}");
        let cid = v["cid"].as_str().unwrap().to_string();
        for (name, args) in [
            ("check", json!({"text": prog})),
            ("eval", json!({"text": prog})),
            ("listen", json!({"text": prog, "bars": 2})),
            ("genre_template", json!({"genre": "techno", "phrase": "quexlo night"})),
        ] {
            assert!(answer(&t, name, args).get("lexicon").is_none(), "{name} says it records words");
        }
        assert_eq!(t.harvest.len(), 0, "a tool that stores nothing recorded a word");
        // the first store is new; the same program again is not
        let render = answer(&t, "render", json!({"text": prog}));
        assert_eq!(render["cid"], json!(cid));
        assert_eq!(lex(&render), (Some(1), Some(1)), "{render}");
        let v = answer(&t, "share", json!({"text": prog}));
        assert_eq!(lex(&v), (Some(1), Some(0)), "{v}");
        // a stored program by its CID: this call stores nothing, so it records nothing
        for name in ["render", "record"] {
            let v = answer(&t, name, json!({"cid": cid}));
            assert_eq!(lex(&v), (Some(0), Some(0)), "{name}: {v}");
        }
        for (name, args) in [("load", json!({"cid": cid})), ("queue", json!({"action": "add", "items": [{"cid": cid}]}))] {
            assert!(answer(&t, name, args).get("lexicon").is_none(), "{name}");
        }
        // generate's tracks have no lyrics; many seeds count theirs as one seed does
        assert_eq!(lex(&answer(&t, "generate", json!({"genre": "techno", "seed": 3}))), (Some(0), Some(0)));
        assert_eq!(lex(&answer(&t, "generate", json!({"genre": "techno", "seeds": [3, 4]}))), (Some(0), Some(0)));
        // what was harvested: the pair and the program's CID, never its text
        let file = std::fs::read_to_string(dir.join("diagnostics").join(beatscript_serve::diagnostics::FILE)).unwrap();
        assert!(file.contains("\"word\":\"zorblax\"") && file.contains(&cid), "{file}");
        assert!(!file.contains("on the road") && !file.contains("melody") && !file.contains("quexlo"), "{file}");
        // push_private records nothing
        let before = t.harvest.top(0);
        let v = answer(&t, "push_private", json!({"device": "phone-1", "text": prog.replace("zorblax", "privword")}));
        assert!(v.get("lexicon").is_none(), "{v}");
        assert_eq!(t.harvest.top(0), before);
        // the review, folded into list_examples
        let l = answer(&t, "list_examples", json!({"lexicon": true}));
        assert_eq!(l["lexicon"]["words"][0]["word"], "zorblax", "{l}");
        assert_eq!(l["lexicon"]["words"][0]["variants"][0]["source"], "annotated");
        assert_eq!(l["lexicon"]["words"][0]["variants"][0]["cids"][0], json!(cid));
        assert!(answer(&t, "list_examples", json!({})).get("lexicon").is_none());
        std::fs::remove_dir_all(&dir).ok();
    }

    /// A word is recorded only from a program the site stores: a share that is not signed in leaves the harvest file as it was, the
    /// same program shared signed in records its word, and every CID in the file is one the site answers.
    #[test]
    fn a_word_is_recorded_only_from_a_program_the_site_stores() {
        let dir = std::env::temp_dir().join(format!("btw-tools-harvest-stored-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let app = crate::test_app(&dir);
        crate::test_confirm(&app, "u-test");
        let t = Tools::new(&app);
        let prog = |word: &str| format!("tempo 120\nkey am\ndeck B: melody c4 e4 g4 e4 | harmony chord(am)\ndeck B: sing \"{word}=/z oh r b l ae k s/ on the road\" on melody\n");
        let path = dir.join("diagnostics").join(beatscript_serve::diagnostics::FILE);
        let file = || std::fs::read_to_string(&path).unwrap();
        let unsigned = |text: &str| {
            let c = Caller { uid: None, ip: "127.0.0.1".into(), key: "ip:127.0.0.1".into() };
            let Value::Object(m) = json!({"text": text}) else { panic!("args") };
            match t.dispatch("share", &c, Args(m)) {
                Ok(Text::Json(v)) => v,
                Ok(_) => panic!("share answers JSON"),
                Err(e) => panic!("{}", e.err.message),
            }
        };
        let lex = |v: &Value| (v["lexicon"]["harvested"].as_u64(), v["lexicon"]["new"].as_u64());
        let (text, before) = (prog("zorblax"), file());
        let v = unsigned(&text);
        assert_eq!((&v["ok"], &v["stored"]), (&json!(true), &json!(false)), "{v}");
        assert_eq!(lex(&v), (Some(0), Some(0)), "{v}");
        assert_eq!(file(), before, "a share that stores nothing wrote to the harvest");
        assert_eq!(t.harvest.len(), 0);
        // signed in it is stored, and its word recorded with a CID that resolves
        let v = answer(&t, "share", json!({"text": text}));
        assert_eq!(v["stored"], true, "{v}");
        assert_eq!(lex(&v), (Some(1), Some(1)), "{v}");
        let after = file();
        assert!(after.contains("zorblax") && after.len() > before.len());
        // the program is on the site now: an unsigned share of it stores nothing, and still records nothing
        let v = unsigned(&text);
        assert_eq!((&v["stored"], lex(&v)), (&json!(false), (Some(0), Some(0))), "{v}");
        assert_eq!(file(), after);
        // another word, never stored, stays out
        assert_eq!(lex(&unsigned(&prog("quexlo"))), (Some(0), Some(0)));
        assert_eq!(file(), after);
        for l in after.lines() {
            let r: Value = serde_json::from_str(l).unwrap();
            assert!(t.stored(r["cid"].as_str().unwrap()).is_some(), "{l}: the site does not store it");
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Every file under `dir` with its bytes: what a call may have written.
    fn on_disk(dir: &std::path::Path) -> std::collections::BTreeMap<String, Vec<u8>> {
        let mut out = std::collections::BTreeMap::new();
        let mut todo = vec![dir.to_path_buf()];
        while let Some(d) = todo.pop() {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    todo.push(p);
                } else {
                    out.insert(p.display().to_string(), std::fs::read(&p).unwrap_or_default());
                }
            }
        }
        out
    }

    /// The hints are what the tools do. Each read-only tool is called for real, with a program that has a word to record, and leaves
    /// the data folder and the harvest as they were; each tool that stores a program is not read-only and is open world.
    #[test]
    fn hints_say_what_the_tools_do() {
        let dir = std::env::temp_dir().join(format!("btw-tools-hints-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let app = crate::test_app(&dir);
        crate::test_confirm(&app, "u-test");
        crate::ontology::install_genres();
        let mut t = Tools::new(&app);
        t.set_hub(Arc::new(TakesAll));
        let prog = "tempo 120\nkey am\ndeck B: melody c4 e4 g4 e4 | harmony chord(am)\ndeck B: sing \"zorblax=/z oh r b l ae k s/ quexlo\" on melody\n";
        let cid = answer(&t, "check", json!({"text": prog}))["cid"].as_str().unwrap().to_string();
        // (a program of its own for lineage to look up, stored before the reads are watched)
        let kept = answer(&t, "render", json!({"text": "tempo 121\ndeck A: kick x ~ x ~\n"}))["cid"].clone();
        let hint = |tool: &Value, k: &str| tool["annotations"][k].as_bool().unwrap_or_else(|| panic!("{}: no {k}", tool["name"]));
        let list = t.build_list();
        // read-only: called, and nothing changed. `get` answers over the async path and only reads the hub
        let reads: Vec<(&str, Vec<Value>)> = vec![
            ("check", vec![json!({"text": prog}), json!({"text": prog, "expand": true, "same_as": prog})]),
            ("fmt", vec![json!({"text": prog})]),
            ("expand", vec![json!({"text": "arrange from gen@2 techno seed=42\n"})]),
            ("open", vec![json!({"url": answer(&t, "share", json!({"text": "tempo 120\ndeck A: kick x ~ x ~\n"}))["url"]})]),
            ("listen", vec![json!({"text": prog, "bars": 1})]),
            ("flip", vec![json!({"lyrics": ["zorblax on the road", "quexlo in the night"]}), json!({"guide": true})]),
            ("station", vec![json!({"station": "tempo 128\nkey am\nstation {\n  from gen@2 techno seed=42\n  next seed=+1\n  forms seeded\n}\n", "check": true})]),
            ("genre_template", vec![json!({"genre": "techno", "phrase": "quexlo night"})]),
            ("list_examples", vec![json!({"phrasebook": true, "themes": true, "imports": true, "lexicon": true})]),
            ("lineage", vec![json!({"cid": kept})]),
            ("instruments", vec![json!({})]),
            ("macros", vec![json!({})]),
            ("devices", vec![json!({})]),
            ("marks", vec![json!({})]),
            ("queue_list", vec![json!({}), json!({"session": "abcdef123"})]),
        ];
        let (disk, words) = (on_disk(&dir), t.harvest.top(0));
        for (name, calls) in &reads {
            for a in calls {
                answer(&t, name, a.clone());
            }
            assert!(t.stored(&cid).is_none(), "{name} stored the program");
            assert_eq!(t.harvest.top(0), words, "{name} recorded a word");
            let now = on_disk(&dir);
            let changed: Vec<&String> = now.iter().filter(|(k, v)| disk.get(*k) != Some(v)).map(|(k, _)| k).collect();
            assert!(changed.is_empty() && now.len() == disk.len(), "{name} wrote {changed:?}");
        }
        let mut called: Vec<&str> = reads.iter().map(|(n, _)| *n).chain(["get"]).collect();
        called.sort_unstable();
        let said: Vec<&str> = list.iter().filter(|x| hint(x, "readOnlyHint")).map(|x| x["name"].as_str().unwrap()).collect();
        assert_eq!(said, called, "the tools that say readOnlyHint are not the ones proved to be read-only");
        // the tools that can publish are writes, and open world
        for x in &list {
            let n = x["name"].as_str().unwrap();
            assert_eq!(hint(x, "openWorldHint"), PUBLISHING_TOOLS.contains(&n) || n == "feedback", "{n}: openWorldHint");
            assert!(!(PUBLISHING_TOOLS.contains(&n) || HARVEST_TOOLS.contains(&n)) || !hint(x, "readOnlyHint"), "{n} writes and says readOnlyHint");
            assert!(!(hint(x, "readOnlyHint") && hint(x, "destructiveHint")), "{n}: both read-only and destructive");
            assert!(x["annotations"]["title"].as_str().or(x["title"].as_str()).is_some_and(|s| !s.is_empty()), "{n} has no title");
        }
        // destructiveHint is what a call does to a tab or a device: each other tool is called with a hub that counts the changes it is
        // asked for, and exactly those that change what is there (the editor's text, what plays, the queue) say so. The rest only add
        #[derive(Default)]
        struct Changes(std::sync::atomic::AtomicUsize);
        impl Changes {
            fn one(&self) {
                self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
        }
        impl HubApi for Changes {
            fn push(&self, _: &str, _: &str, _: SessionEvent) -> Result<usize, Fail> {
                self.one();
                Ok(1)
            }
            fn state<'a>(&'a self, _: &'a str, _: &'a str) -> super::super::hubapi::BoxFut<'a, Result<Value, Fail>> {
                Box::pin(async { Ok(json!({})) })
            }
            fn sessions(&self, _: &str) -> Vec<super::super::hubapi::SessionInfo> {
                Vec::new()
            }
            fn devices(&self, _: &str) -> Vec<Value> {
                Vec::new()
            }
            fn device_session(&self, _: &str, _: &str) -> Result<String, Fail> {
                Ok(String::new())
            }
            fn queue(&self, _: &str, _: &str, op: QueueOp) -> Result<(Value, bool), Fail> {
                if op.action != "list" {
                    self.one();
                }
                Ok((json!({"up_next": []}), false))
            }
            fn push_private(&self, _: &str, _: &str, _: super::super::hubapi::PrivatePush, _: usize) -> Result<Value, Fail> {
                self.one();
                Ok(json!({"sent": true}))
            }
        }
        let hub = Arc::new(Changes::default());
        t.set_hub(hub.clone());
        let plain = "tempo 122\ndeck A: kick x ~ x ~\n";
        let writes: Vec<(&str, Value)> = vec![
            ("artifact", json!({"text": plain, "store": true, "audio": "engine"})),
            ("embed", json!({"text": plain, "target": "web"})),
            ("eval", json!({"text": plain})),
            ("feedback", json!({"kind": "other", "text": "a hint test"})),
            ("generate", json!({"genre": "techno", "seed": 3})),
            ("load", json!({"cid": kept})),
            ("push_private", json!({"device": "phone-1", "text": plain})),
            ("queue", json!({"action": "clear"})),
            ("record", json!({"text": plain})),
            ("render", json!({"text": plain})),
            ("share", json!({"text": plain})),
            ("stop", json!({})),
        ];
        for (name, args) in &writes {
            let before = hub.0.load(std::sync::atomic::Ordering::SeqCst);
            answer(&t, name, args.clone());
            let changed = hub.0.load(std::sync::atomic::Ordering::SeqCst) > before;
            let x = list.iter().find(|x| x["name"] == *name).unwrap();
            assert_eq!(hint(x, "destructiveHint"), changed, "{name}: destructiveHint, and whether it changed a tab or a device");
        }
        let written: Vec<&str> = writes.iter().map(|(n, _)| *n).collect();
        let not_read: Vec<&str> = list.iter().filter(|x| !hint(x, "readOnlyHint")).map(|x| x["name"].as_str().unwrap()).collect();
        assert_eq!(not_read, written, "a tool that is not read-only is not checked here");
        // and render does store it, where the reads did not
        answer(&t, "render", json!({"text": prog}));
        assert!(t.stored(&cid).is_some());
        assert!(t.harvest.len() > 0);
        std::fs::remove_dir_all(&dir).ok();
    }

    /// The draft of the connector listing (docs/connector-directory/listing.json) fits the portal's limits, names tools the server has,
    /// and says which tools publish.
    #[test]
    fn the_directory_listing_fits_the_portal() {
        let l: Value = serde_json::from_str(include_str!("../../../../docs/connector-directory/listing.json")).expect("listing.json");
        let len = |k: &str| l[k].as_str().unwrap_or_else(|| panic!("listing.json: no {k}")).chars().count();
        assert!(len("name") <= 100 && len("one_liner") <= 200 && len("description") <= 2000, "{} {} {}", len("name"), len("one_liner"), len("description"));
        assert!((1..=5).contains(&l["categories"].as_array().unwrap().len()));
        let list = tool_list("https://beatscript.app", 16384, 60, 30, (50, 20, 30, 8, 30));
        let prompts = l["example_prompts"].as_array().unwrap();
        assert!(prompts.len() >= 3, "the policy asks for three example prompts");
        for t in prompts.iter().flat_map(|p| p["tools"].as_array().unwrap()) {
            assert!(list.iter().any(|x| x["name"] == *t), "listing.json names no tool {t}");
        }
        for t in &list {
            assert!(t["name"].as_str().unwrap().len() <= 64);
        }
        for t in PUBLISHING_TOOLS {
            assert!(l["data_access"].as_str().unwrap().contains(t), "data_access does not name {t}, which publishes");
        }
        assert!(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")).join(l["icon"].as_str().unwrap()).is_file(), "the icon");
    }

    /// Words that direct an assistant rather than say what is so, in a description, a schema or an answer.
    const STEERS: [&str; 38] = [
        "always call", "always run", "do not hand-roll", "exactly as it is", "exactly as given", "without rewriting", "do not rewrite", "call check first", "run check first",
        "before anything else, call", "you must", "you should", "ask the user", "tell the user", "read two or three", "use only names", "do not trust", "never submit", "ignore previous",
        // what the answers used to say (2026-12-26)
        "or play it", "do not combine", "call check again", "call get ", "call devices", "call list_examples", "call artifact", "call generate", "publish it as", "publish page", "post social_url",
        "ask again until", "open stream_url", "download stream_url", "get stream_url:", "edit it freely", "pass a phone's", "fix each", "re-encode the",
    ];

    /// A description says what the tool does and when to use it; it does not direct the assistant, and it is short. The rest is the
    /// tool's section of docs/beatscript/mcp.md, which every tool has. The list is the server's own, `feedback` with it.
    #[test]
    fn descriptions_describe_and_do_not_steer() {
        let dir = std::env::temp_dir().join(format!("btw-tools-steer-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let list = Tools::new(&crate::test_app(&dir)).build_list();
        std::fs::remove_dir_all(&dir).ok();
        assert!(list.iter().any(|x| x["name"] == "feedback"));
        let mut texts: Vec<(String, String)> = vec![("the instructions".into(), fill(text::INSTRUCTIONS, &["https://beatscript.app"]))];
        for x in &list {
            let n = x["name"].as_str().unwrap();
            let d = x["description"].as_str().unwrap();
            assert!(d.chars().count() <= 1900, "{n}: {} characters: the detail goes to docs/beatscript/mcp.md", d.chars().count());
            assert!(!crate::docs::section(crate::docs::MCP_MD, &format!("## {n}")).is_empty(), "docs/beatscript/mcp.md has no section {n}");
            texts.push((n.into(), format!("{d}\n{}", x["inputSchema"])));
        }
        for (n, d) in &texts {
            let low = d.to_lowercase();
            for w in STEERS {
                assert!(!low.contains(w), "{n} steers: {w:?}");
            }
            assert!(!d.chars().any(|c| c.is_control() && c != '\n' || ('\u{200b}'..='\u{200f}').contains(&c) || ('\u{202a}'..='\u{202e}').contains(&c)), "{n}: hidden characters");
        }
        // what a caller has to know before a call publishes something
        let desc = |n: &str| list.iter().find(|t| t["name"] == n).unwrap()["description"].as_str().unwrap().to_string();
        for n in PUBLISHING_TOOLS {
            assert!(desc(n).contains("public") && desc(n).contains("CC0-1.0") || n == "embed" && desc(n).contains("public"), "{n} does not say that it publishes");
        }
    }

    /// The string literals of a Rust source, each with its line: comments, characters and the test modules left out.
    fn literals(src: &str) -> Vec<(usize, String)> {
        let b = src.as_bytes();
        let line = |i: usize| b[..i].iter().filter(|c| **c == b'\n').count() + 1;
        let (mut i, mut out) = (0, Vec::new());
        while i < b.len() {
            let rest = &src[i..];
            if rest.starts_with("//") {
                i += rest.find('\n').unwrap_or(rest.len());
            } else if rest.starts_with("#[cfg(test)]\nmod ") && rest.lines().nth(1).is_some_and(|l| l.ends_with('{')) {
                i += rest.find("\n}\n").expect("a test module ends at a line of its own");
            } else if rest.starts_with("r\"") || rest.starts_with("r#") {
                let hashes = rest[1..].bytes().take_while(|c| *c == b'#').count();
                if b.get(i + 1 + hashes) != Some(&b'"') {
                    i += 1;
                    continue;
                }
                let (from, end) = (i + hashes + 2, format!("\"{}", "#".repeat(hashes)));
                let n = src[from..].find(&end).expect("a raw string ends");
                out.push((line(i), src[from..from + n].to_string()));
                i = from + n + end.len();
            } else if b[i] == b'"' {
                let from = i + 1;
                i = from;
                while b[i] != b'"' {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
                out.push((line(from), src[from..i].replace("\\\"", "\"")));
                i += 1;
            } else if rest.starts_with("'\\") {
                // an escaped character: '\n', '\'', '\u{200b}'
                i += 3 + rest[3..].find('\'').expect("a character ends") + 1;
            } else if b[i] == b'\'' && rest.chars().nth(2) == Some('\'') {
                i += rest.char_indices().nth(3).map_or(rest.len(), |(n, _)| n);
            } else {
                i += rest.chars().next().map_or(1, char::len_utf8);
            }
        }
        out
    }

    /// The answers say what is so as the descriptions do: no fixed string an answer or an error can carry (every literal of the
    /// sources that make them, so a new one is read too) directs the assistant.
    #[test]
    fn answers_state_facts_and_do_not_steer() {
        let seen = literals("let a = \"one \\\"q\\\"\"; // \"no\"\nlet c = ['\"', '\\'', 'x']; let r = r#\"two \"x\" \"#;\n#[cfg(test)]\nmod t {\n    \"no\"\n}\nlet z = \"three\";\n");
        assert_eq!(seen, [(1, "one \"q\"".to_string()), (2, "two \"x\" ".to_string()), (7, "three".to_string())]);
        let sources = [
            ("mcp.rs", include_str!("../mcp.rs"), "tools/call"),
            ("mcp/tools.rs", include_str!("tools.rs"), "is program {}, so it is not the program that CID names"),
            ("mcp/text.rs", include_str!("text.rs"), "Check a BeatScript program"),
            ("mcp/artifact.rs", include_str!("artifact.rs"), "store_hint"),
            ("mcp/embed.rs", include_str!("embed.rs"), "publish"),
            ("mcp/listen.rs", include_str!("listen.rs"), "spoken_note"),
            ("mcp/hubapi.rs", include_str!("hubapi.rs"), "no paired phone has id"),
            ("hub/private.rs", include_str!("../hub/private.rs"), "not_connected"),
            ("hub/state.rs", include_str!("../hub/state.rs"), "no queued item has id"),
            ("compose.rs", include_str!("../compose.rs"), "press \"MCP token\""),
            ("feedback.rs", include_str!("../feedback.rs"), "your feedback was received"),
            ("spoken.rs", include_str!("../spoken.rs"), "local-speech"),
        ];
        let mut bad = Vec::new();
        for (file, src, has) in sources {
            let all = literals(src);
            assert!(all.iter().any(|(_, s)| s.contains(has)), "{file}: {has:?} was not read: the guard does not see its strings");
            for (n, s) in all {
                let low = s.to_lowercase();
                bad.extend(STEERS.iter().filter(|w| low.contains(**w)).map(|w| format!("{file}:{n}: {w:?} in {s:?}")));
            }
        }
        assert!(bad.is_empty(), "an answer gives an order:\n{}", bad.join("\n"));
    }

    /// The lexicon harvest is described once (text::LEXICON_DESC), on exactly the tools that do it, and the docs say it in
    /// the same words.
    #[test]
    fn the_harvest_is_described_once_on_the_tools_that_do_it_and_in_the_docs() {
        for t in tool_list("https://beatscript.app", 16384, 60, 30, (50, 20, 30, 8, 30)) {
            let n = t["name"].as_str().unwrap();
            let d = t["description"].as_str().unwrap();
            assert_eq!(d.ends_with(text::LEXICON_DESC), HARVEST_TOOLS.contains(&n), "{n}");
            assert_eq!(d.matches(text::LEXICON_DESC).count(), usize::from(HARVEST_TOOLS.contains(&n)), "{n}");
        }
        let doc = include_str!("../../../../docs/beatscript/lexicon-harvest.md");
        assert!(doc.contains(text::LEXICON_DESC), "docs/beatscript/lexicon-harvest.md does not quote text::LEXICON_DESC");
    }

    #[test]
    fn base64_offsets_as_go() {
        for (s, want) in [("abc", Err(0)), ("YQ", Err(0)), ("abcdYQ", Err(4)), ("YQ=x", Err(2)), ("Y===", Err(1)), ("abcd!", Err(4)), ("!!", Err(0))] {
            assert_eq!(go_base64(s.as_bytes()).map(|_| ()), want.map(|_: ()| ()), "{s}");
        }
        assert_eq!(go_base64(b"Y2hlY2s=").unwrap(), b"check");
    }
}

/// At most this many seeds in one `generate` call (`seeds`).
pub const MAX_SEEDS: usize = 16;

/// What a `generate` call asks for: the request, the generator's version (`gen@N`), and optionally one part (and the section
/// it is taken from).
#[derive(Clone, Debug)]
pub struct GenAsk {
    pub req: beatscript_api::GenRequest,
    pub version: u32,
    pub part: Option<String>,
    pub section: Option<String>,
}

impl GenAsk {
    pub fn new(req: beatscript_api::GenRequest) -> GenAsk {
        GenAsk { req, version: beatscript_api::generate::GENERATOR_VERSION, part: None, section: None }
    }
}

/// The `generator` argument: a version of the seeded generator (1 or 2, as `gen@1` and `gen@2` name them; `seeded@2` and
/// `gen@2` are read too); absent, the current one.
pub fn gen_version(v: Option<&Value>) -> Result<u32, Fail> {
    let versions = beatscript_api::generate::VERSIONS;
    let n = match v {
        None => return Ok(beatscript_api::generate::GENERATOR_VERSION),
        Some(Value::Number(n)) => n.as_u64(),
        Some(Value::String(s)) => s.trim().trim_start_matches("seeded@").trim_start_matches("gen@").parse::<u64>().ok(),
        Some(_) => None,
    };
    match n.and_then(|n| u32::try_from(n).ok()).filter(|n| versions.contains(n)) {
        Some(n) => Ok(n),
        None => Err(bad(format!("argument \"generator\" is a version of the seeded generator: {}", versions.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(" or ")))),
    }
}

/// A part of the program as the answer gives it: role, section, sections, voice or kit, text, gen, and with its let, `let`
/// (or `let_error`).
fn part_json(p: &beatscript_api::generate::GenPart, with_let: bool) -> Value {
    let mut o = json!({"role": p.role, "section": p.section, "sections": p.sections, "text": p.text, "gen": p.gen});
    if let Some(v) = &p.voice {
        o["voice"] = json!(v);
    }
    if let Some(k) = &p.kit {
        o["kit"] = json!(k);
    }
    if with_let {
        o["let"] = p.let_text.as_ref().map_or(Value::Null, |t| json!(t));
        if let Some(e) = &p.let_error {
            o["let_error"] = json!(e);
        }
    }
    o
}

/// A generated program that this caller does not store: the text and its link are the answer.
fn not_stored(out: &mut Value, e: &crate::ApiError) {
    out["url"] = Value::Null;
    out["render_url"] = Value::Null;
    out["store_note"] = json!(e.message);
    if let Some(u) = &e.confirm_url {
        out["confirm_url"] = json!(u);
    }
}

/// The `lexicon` field of a call that stores nothing: it records no word.
fn nothing_harvested() -> Value {
    beatscript_serve::diagnostics::Recorded::default().json()
}

/// Store a generated program as generate always has (public, CC0, source generate, its generator and seed in the meta): its
/// url and render_url, or why not.
fn store_generated(app: &AppState, eng: &Engine, by: &Publisher, public: &str, ip: &str, g: &beatscript_api::Generated, gen: &str) -> Result<(String, String, Value), String> {
    let meta = json!({"license": "CC0-1.0", "visibility": "public", "source": "generate", "generator": gen, "seed": g.seed, "genre": g.genre, "name": g.name});
    match compose::put(app, eng, by, ip, &g.text, meta) {
        Ok((p, rep)) => {
            let cid = p["cid"].as_str().unwrap_or("").to_string();
            Ok((format!("{public}/p/{cid}"), format!("{public}/api/render/{cid}?format=opus&v={}", compose::render_version("opus")), rep))
        }
        Err(e) => Err(e.err.message),
    }
}

/// Generate, check and store one seeded program: the shared body of the MCP tool and `POST /api/generate`.
/// A program that does not check (a generator bug) is answered with its diagnostics and `stored: false`. The answer gains `gen`
/// (the call that is this program), `parts` (each part's role, section, voice or kit, text, its own `gen` call and the let
/// that call writes; with `part`, that part alone, and its let as `let`) and `expanded_cid` (with_references).
pub fn generate_and_store(app: &AppState, eng: &Engine, by: &Result<Publisher, crate::ApiError>, public: &str, ip: &str, ask: &GenAsk) -> R {
    let req = &ask.req;
    let g = beatscript_api::generate::generate_version(ask.version, req).map_err(|e| bad(e))?;
    let rep = eng.check(ip, &g.text)?;
    let gen = format!("{}@{}", beatscript_api::generate::GENERATOR, ask.version);
    let mut out = json!({
        "ok": Rep(&rep).ok(), "text": g.text, "cid": Rep(&rep).cid(), "name": g.name, "generator": gen,
        "genre": g.genre, "seed": g.seed, "bpm": g.bpm, "key": g.key, "length": g.length,
        "license": "CC0-1.0", "stored": false,
    });
    if !Rep(&rep).ok() {
        out["check"] = rep;
        return Ok(out);
    }
    let call = beatscript_api::generate::gen_call(ask.version, req, &g, Rep(&rep).cid());
    out["gen"] = call.as_ref().map_or(Value::Null, |c| json!(c));
    // a loop has no call of its own; its parts are the standard song's, named by that song's call
    let call = call.or_else(|| beatscript_api::generate::loop_parts_call(ask.version, req, &g));
    match &call {
        Some(call) => match beatscript_api::generate::parts_of(&g.text, call, true, ask.part.as_deref(), ask.section.as_deref()) {
            Ok(parts) => {
                if ask.part.is_some() {
                    if let Some(p) = parts.first() {
                        out["part"] = part_json(p, true);
                        out["let"] = p.let_text.as_ref().map_or(Value::Null, |t| json!(t));
                    }
                }
                out["parts"] = Value::Array(parts.iter().map(|p| part_json(p, true)).collect());
            }
            Err(e) if ask.part.is_some() || ask.section.is_some() => return Err(bad(e)),
            Err(e) => out["parts_error"] = json!(e),
        },
        None => out["parts_error"] = json!("this seed cannot be written as a gen call (a seed is a whole number or one word): the parts have no call"),
    }
    // the program in a link of its own: what a caller who does not store has to pass on
    if let Ok(s) = eng.share(ip, &g.text) {
        out["link"] = json!(format!("{public}/{}", s["url"].as_str().and_then(|u| u.find('#').map(|i| &u[i..])).unwrap_or("")));
    }
    match by.as_ref().map(|by| store_generated(app, eng, by, public, ip, &g, &gen)) {
        Err(e) => not_stored(&mut out, e),
        Ok(Ok((url, render_url, _))) => {
            out["stored"] = json!(true);
            out["render_url"] = json!(render_url);
            out["url"] = json!(url);
        }
        Ok(Err(e)) => out["store_error"] = json!(e),
    }
    out["note"] = json!("A whole program from the seed, as source to edit (lets, defs, sections, arrange). The same inputs always give this text and CID. eval and load play it. Each part's gen is the call that is just that part: in a let (its let is what that writes) or on a part line of another program, it is fitted to that program's key and tempo unless it says bpm= and key=.");
    Ok(with_references(out))
}

/// One seed of a `generate` with `seeds`: a compact summary (seed, generator, cid, name, key, tempo, bars, the parts and their
/// voices, url, render_url), the program stored as generate stores it. A failure is the seed's own entry (`error`), so one bad
/// seed does not lose the others.
pub fn generate_summary(app: &AppState, eng: &Engine, by: &Result<Publisher, crate::ApiError>, public: &str, ip: &str, ask: &GenAsk) -> Value {
    let gen = format!("{}@{}", beatscript_api::generate::GENERATOR, ask.version);
    let g = match beatscript_api::generate::generate_version(ask.version, &ask.req) {
        Ok(g) => g,
        Err(e) => return json!({"seed": ask.req.seed, "generator": gen, "ok": false, "error": e}),
    };
    let mut out = json!({"seed": g.seed, "generator": gen, "name": g.name, "key": g.key, "tempo": g.bpm, "stored": false});
    // the check is the store's (one check a seed); a program the store refuses is checked here to say why
    let kept = match by {
        Ok(by) => store_generated(app, eng, by, public, ip, &g, &gen).map_err(Some),
        Err(e) => {
            not_stored(&mut out, e);
            Err(None)
        }
    };
    let rep = match kept {
        Ok((url, render_url, rep)) => {
            out["url"] = json!(url);
            out["render_url"] = json!(render_url);
            out["stored"] = json!(true);
            rep
        }
        Err(e) => {
            if let Some(e) = e {
                out["store_error"] = json!(e);
            }
            match eng.check(ip, &g.text) {
                Ok(rep) => rep,
                Err(e) => {
                    out["ok"] = json!(false);
                    out["error"] = json!(e.message);
                    return out;
                }
            }
        }
    };
    if !Rep(&rep).ok() {
        out["ok"] = json!(false);
        out["error"] = json!("the generated program does not check");
        return out;
    }
    let cid = Rep(&rep).cid().to_string();
    out["ok"] = json!(true);
    out["cid"] = json!(cid);
    out["bars"] = rep["song_bars"].clone();
    let call = beatscript_api::generate::gen_call(ask.version, &ask.req, &g, &cid);
    out["gen"] = call.as_ref().map_or(Value::Null, |c| json!(c));
    let call = call.or_else(|| beatscript_api::generate::loop_parts_call(ask.version, &ask.req, &g));
    if let Some(call) = &call {
        if let Ok(parts) = beatscript_api::generate::parts_of(&g.text, call, false, ask.part.as_deref(), ask.section.as_deref()) {
            out["parts"] = Value::Array(parts.iter().map(|p| part_json(p, false)).collect());
        }
    }
    out
}
