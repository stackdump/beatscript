//! The storage gate: beatscript.app only ever stores Creative Commons programs. Users do whatever they like on
//! their own devices; the server keeps nothing else.
//!
//! [`admit`] is the one function that decides. It re-checks the text itself (it does not trust a caller's report) and
//! admits a program only when
//!
//! - it checks, and its canonical text hashes to its CID;
//! - its licence is a Creative Commons id ([`cc_license`]: CC0-1.0, the default, or CC-BY…-x.y);
//! - its visibility is public, and its text does not say otherwise (`#! visibility:`);
//! - it names no sample or loop asset (a `sample` / `loop` line, or a `do` param the registry marks asset-bearing: `do deck
//!   file asset=`, `do loops library_load asset=`), no other material from outside the program (a file, an address, an item of a
//!   machine's library: djlive assets.rs has the rule, the control registry the list), draws on no program that does, and does not
//!   `use restricted`;
//! - it may be distributed (Matt's licence policy of Dec 9, `lineage::licence`): its effective licence state, the worst of its
//!   ancestors' (cc0 < licensed < nfd = unknown), is cc0 or licensed, and it does not say `#! distribution: none`. [`admit`]
//!   refuses what the text alone settles (the line, an audio parent recorded nfd or unknown, or with no `license=`);
//!   [`write_program`] then walks the programs it grew from in the store it writes to (one this server does not have is
//!   unknown) and refuses as `not_for_distribution` too, an io::Error of kind PermissionDenied carrying the [`Refusal`]
//!   ([`refusal_in`]). Sharing on beatscript.app is storing it publicly, so this is the share-time check, and the only one.
//!
//! Who may store is the other half: [`write_program`] and [`write_twin`] also take a [`Publisher`], the proof that the caller is
//! signed in to an account with a confirmed email (`accounts.rs`, the only code that makes one).
//!
//! An [`Admitted`] can only be made here, and [`write_program`] (the only code that writes `programs/<cid>.json`)
//! takes one, so a write path that skips the gate does not compile. It also carries what the text as sent says it
//! vendored (its `# from: <call> -> <cid>` lines, [`Admitted::based_on`]), which `write_program` keeps in `meta.based_on`:
//! the stored text is canonical and has no comments, so every write path keeps the provenance the same way. `tests/storage_gate.rs` also reads the source
//! tree and fails if anything else writes into the programs directory.
//!
//! Write paths (each calls [`admit`] and needs a [`Publisher`]; `tests/storage_gate.rs` enumerates them):
//! `PUT /api/programs/<cid>`, `PUT /api/shares/<cid>` (web and phone), `POST /api/generate`, the render route's
//! `<cid>.<packed>` store, MCP `share`, `generate`, `render` / `record` with `text`, `artifact` / `embed` with `store`. Playlists (an item must name
//! an admitted stored program or an example: [`admit_stored`]) and MCP `queue` items (held in memory, gated the same
//! way). Beta sign-ups are not programs and are not gated.
//!
//! The text as it was written: the CID is of the canonical text, which has no `#!` header lines (but the version line) and no
//! comments, so a stored file also keeps the program as `fmt` prints it ([`Admitted::formatted`]: its `#! name:` and other
//! headers, its comments and blank lines), as `formatted` beside `text`. It is checked here to be the same program (the same
//! CID) and is what a tab or a phone is sent when a stored program is loaded; `text` stays canonical, what the CID hashes.
//!
//! The rename (BeatScript 1 -> 2): a BeatScript 1 program is stored with its BeatScript 2 twin, the same program with the
//! version line first ([`write_twin`]), so every old CID has its new one in the store. The twin goes through [`admit`] and
//! [`write_program`] like any program; the old file is never rewritten.

use std::path::Path;

use serde_json::{json, Value};

use crate::accounts::Publisher;

/// What a refused program is told.
pub const CC_ONLY: &str = "beatscript.app only stores Creative Commons programs; keep this one local";

/// The licence a program gets when none is given.
pub const DEFAULT_LICENSE: &str = "CC0-1.0";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub status: u16,
    pub code: &'static str,
    pub message: String,
}

impl Refusal {
    fn new(status: u16, code: &'static str, message: impl Into<String>) -> Refusal {
        Refusal { status, code, message: message.into() }
    }
    fn cc(why: &str) -> Refusal {
        Refusal::new(422, "not_creative_commons", format!("{CC_ONLY} ({why})"))
    }
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Refusal {}

/// What a refused share is called: the program's effective licence is nfd or unknown, or it says `#! distribution: none`.
pub const NOT_FOR_DISTRIBUTION: &str = "not_for_distribution";

/// The [`Refusal`] an io::Error from [`write_program`] carries, when the write was refused (not failed).
pub fn refusal_in(e: &std::io::Error) -> Option<&Refusal> {
    e.get_ref().and_then(|i| i.downcast_ref::<Refusal>())
}

/// A program the gate let through. Its fields are private: only [`admit`] makes one.
#[derive(Clone, Debug)]
pub struct Admitted {
    cid: String,
    canonical: String,
    license: String,
    based_on: Vec<String>,
    formatted: Option<String>,
    lineage: Option<Value>,
}

/// The longest formatted text a file keeps beside its canonical text (twice the site's default program limit: formatting a
/// text within the limit never comes near it).
pub const MAX_FORMATTED_BYTES: usize = 32 * 1024;

impl Admitted {
    pub fn cid(&self) -> &str {
        &self.cid
    }
    pub fn canonical(&self) -> &str {
        &self.canonical
    }
    /// The licence as stored: the SPDX spelling of the CC id.
    pub fn license(&self) -> &str {
        &self.license
    }
    /// The provenance lines of the text as sent (`djlive::refs::from_lines`: each `# from: <call> -> <cid>` comment as
    /// `<call> -> <cid>`, in order, each once), what [`write_program`] keeps as `meta.based_on`. Empty for a canonical text.
    pub fn based_on(&self) -> &[String] {
        &self.based_on
    }

    /// The text as sent, formatted (`beatscript_api::format_text`: its `#!` header lines, comments and blank lines kept), when
    /// it says more than the canonical text does; checked to be the same program. What [`write_program`] keeps as `formatted`.
    pub fn formatted(&self) -> Option<&str> {
        self.formatted.as_deref()
    }

    /// What the text as sent says of where it came from: its lineage header lines (`#! root:`, `#! from:`, `#! variety:`,
    /// `#! verdict:`, djlive::tree), which the check has validated, as [`write_program`] keeps them in `meta.lineage`. None for a
    /// text with none (a canonical text has none). Never a caller's: like `based_on`, it is only ever read from the text.
    pub fn lineage(&self) -> Option<&Value> {
        self.lineage.as_ref()
    }

    /// The same program, with `lines` as what it is based on: the store's own provenance for a program it writes itself (a stored
    /// expansion: each reference its recipe wrote out into it, `<call> -> <cid>`), which [`write_program`] keeps as it keeps a
    /// text's `# from:` lines. Never a caller's: a caller's `based_on` is only ever read from the text it sends.
    pub fn with_based_on(mut self, lines: Vec<String>) -> Admitted {
        self.based_on = lines;
        self
    }
}

/// The SPDX id of a Creative Commons licence, in its canonical spelling, or None. CC0-1.0 and the six CC BY
/// families at versions 1.0, 2.0, 2.5, 3.0 and 4.0 (the ports, `-IGO` and the like, are not accepted: say CC BY 4.0).
pub fn cc_license(id: &str) -> Option<String> {
    let u = id.trim().to_ascii_uppercase();
    if u == "CC0-1.0" || u == "CC0" {
        return Some("CC0-1.0".into());
    }
    let rest = u.strip_prefix("CC-BY")?;
    let (family, version) = rest.rsplit_once('-')?;
    if !matches!(family, "" | "-SA" | "-NC" | "-ND" | "-NC-SA" | "-NC-ND") {
        return None;
    }
    if !matches!(version, "1.0" | "2.0" | "2.5" | "3.0" | "4.0") {
        return None;
    }
    Some(format!("CC-BY{family}-{version}"))
}

/// `#! visibility:` with any value but `public`, in any spelling (the store's `declares_not_public`).
pub fn declares_not_public(text: &str) -> bool {
    text.split('\n').any(|l| {
        let Some(rest) = l.trim().strip_prefix("#!") else { return false };
        let squeezed: String = rest.split_whitespace().collect::<String>().to_lowercase();
        matches!(squeezed.strip_prefix("visibility:"), Some(v) if v != "public")
    })
}

/// The decision. `text` is the program as sent (it is checked here, again); `license` and `visibility` are the
/// rights asked for ("" = the defaults, CC0-1.0 and public).
pub fn admit(text: &str, license: &str, visibility: &str) -> Result<Admitted, Refusal> {
    let lic = if license.trim().is_empty() { DEFAULT_LICENSE } else { license.trim() };
    let Some(lic) = cc_license(lic) else {
        return Err(Refusal::cc(&format!("its licence is {}, not a Creative Commons licence such as CC0-1.0 or CC-BY-4.0", lic)));
    };
    let vis = visibility.trim();
    if !vis.is_empty() && !vis.eq_ignore_ascii_case("public") {
        return Err(Refusal::cc(&format!("it is {}, and only public programs are stored", vis.to_lowercase())));
    }
    if text.trim().is_empty() {
        return Err(Refusal::new(400, "bad_request", "program text is empty"));
    }
    if declares_not_public(text) {
        return Err(Refusal::new(422, "restricted", "a program that says it is not public (`#! visibility:`) is not stored on this site"));
    }
    let rep: Value = serde_json::from_str(&beatscript_api::check_json(text)).unwrap_or(Value::Null);
    // a program that names an asset or says it is private is refused as that before anything else is asked of it: check reads
    // both from the text even when the program does not check (a `do deck file asset=` line with no `use restricted` is an
    // error and an asset), so the refusal says what the server will never keep, not only that the text has errors
    if rep["restricted"] == true || rep["uses_assets"] == true {
        return Err(Refusal::new(422, "restricted", "programs that use restricted sounds, sample/loop assets or other material from outside the program are not stored on this site"));
    }
    if rep["ok"] != true {
        // a program that draws on one this site does not keep says which: store that one first (what a program needs comes before it)
        let first = rep["diagnostics"].as_array().and_then(|d| d.iter().find(|d| d["severity"] == "error")).and_then(|d| d["message"].as_str()).filter(|m| djlive::env::is_not_here(m));
        let why = first.map(|m| format!(": {m}; PUT the programs it draws on first")).unwrap_or_default();
        return Err(Refusal::new(422, "bad_request", format!("the program has {} error(s){why}", rep["errors"].as_i64().unwrap_or(0))));
    }
    // an album is stored only when every track is a public Creative Commons program this site keeps (djlive::album): its
    // reasons name tracks by number, never by title
    if rep["album"]["public"] == false {
        let why: Vec<&str> = rep["album"]["private"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
        return Err(Refusal::new(422, "private_album", format!("an album is stored only when every track is a public Creative Commons program on this site, and this one is not: {} (share those programs first, or keep the album on your own devices)", why.join("; "))));
    }
    let (Some(cid), Some(canonical)) = (rep["cid"].as_str(), rep["canonical"].as_str()) else {
        return Err(Refusal::new(502, "checker_error", "the checker failed; try again"));
    };
    if canonical.is_empty() || djlive::compile::program_cid(canonical) != cid {
        return Err(Refusal::new(502, "checker_error", "the checker failed; try again"));
    }
    // the canonical text is what is stored: it must say the same (a canonical form never adds a header, but the
    // gate does not rely on that)
    if declares_not_public(canonical) {
        return Err(Refusal::new(422, "restricted", "a program that says it is not public (`#! visibility:`) is not stored on this site"));
    }
    // the licence (share time, from what the text says: the store's half is write_program's)
    let origins = crate::lineage::origins::Origins::of_text(text);
    if let Some(why) = crate::lineage::licence::share_refusal(&crate::lineage::licence::of_text(&origins)) {
        return Err(Refusal::new(422, NOT_FOR_DISTRIBUTION, why));
    }
    let formatted = formatted_of(text, canonical, cid);
    let lineage = Some(origins).filter(|o| !o.is_empty()).map(|o| o.to_meta());
    Ok(Admitted { cid: cid.to_string(), canonical: canonical.to_string(), license: lic, based_on: djlive::refs::from_lines(text), formatted, lineage })
}

/// `text` formatted, when that is not just `canonical` and is the program `cid` (its own check says so), says nothing about
/// being private and fits [`MAX_FORMATTED_BYTES`]; else None (the canonical text is all there is to keep).
fn formatted_of(text: &str, canonical: &str, cid: &str) -> Option<String> {
    let f = beatscript_api::format_text(text)?;
    if f == canonical || f.len() > MAX_FORMATTED_BYTES || declares_not_public(&f) {
        return None;
    }
    let rep: Value = serde_json::from_str(&beatscript_api::check_json(&f)).ok()?;
    (rep["ok"] == true && rep["cid"].as_str() == Some(cid)).then_some(f)
}

/// The formatted text a stored file keeps (`formatted`), when it is the file's own program: the same CID as `cid`, by a check
/// of it. None for a file with none, or one whose formatted text is another program.
pub fn stored_formatted(file: &Value, cid: &str) -> Option<String> {
    let f = file.get("formatted")?.as_str().filter(|f| !f.is_empty() && f.len() <= MAX_FORMATTED_BYTES)?;
    if declares_not_public(f) {
        return None;
    }
    let rep: Value = serde_json::from_str(&beatscript_api::check_json(f)).ok()?;
    (rep["ok"] == true && rep["cid"].as_str() == Some(cid)).then(|| f.to_string())
}

/// A stored file's verdict: its text and meta run through [`admit`] again (what `tests/storage_gate.rs` and
/// `examples/audit_store.rs` use to list what is already stored and would not be admitted today).
pub fn audit_file(body: &[u8]) -> Result<Admitted, Refusal> {
    let v: Value = serde_json::from_slice(body).map_err(|_| Refusal::new(500, "unreadable", "the file is not JSON"))?;
    let text = v["text"].as_str().unwrap_or("");
    let a = admit(text, v["meta"]["license"].as_str().unwrap_or(""), v["meta"]["visibility"].as_str().unwrap_or(""))?;
    if v["cid"].as_str() != Some(a.cid()) {
        return Err(Refusal::new(500, "cid_mismatch", "the file's cid is not its text's"));
    }
    if v.get("formatted").is_some_and(|f| !f.is_null()) && stored_formatted(&v, a.cid()).is_none() {
        return Err(Refusal::new(500, "cid_mismatch", "the file's formatted text is not its program"));
    }
    Ok(a)
}

/// For a playlist item or a queue entry, which only points at a program: the program `cid` names must be an example
/// or a stored file the gate admits today. `read` gives a stored file's bytes.
pub fn admit_stored(cid: &str, is_example: bool, read: impl FnOnce() -> Option<Vec<u8>>) -> Result<(), Refusal> {
    if is_example {
        return Ok(());
    }
    let Some(b) = read() else {
        return Err(Refusal::new(422, "not_stored", format!("no program {cid} is stored here: share it first (signed in); {CC_ONLY}")));
    };
    audit_file(&b).map(|_| ())
}

/// Every stored file the gate would refuse today: (file name, why). Nothing is changed or deleted.
pub fn audit_dir(dir: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else { return out };
    let mut names: Vec<_> = rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".json") && !n.starts_with('.')).collect();
    names.sort();
    for n in names {
        match std::fs::read(dir.join(&n)) {
            Err(e) => out.push((n, e.to_string())),
            Ok(b) => {
                if let Err(r) = audit_file(&b) {
                    out.push((n, format!("{}: {}", r.code, r.message)));
                }
            }
        }
    }
    out
}

/// The only write of `programs/<cid>.json`: `{"cid","text","meta"}` with the admitted licence and `public` forced
/// into `meta`, and `meta.based_on` the admitted text's provenance lines (none: no key; a caller's own is replaced, so
/// the text as sent is its only source), through a temp file and link(2) (first write wins; a race with another server
/// stores once). Ok(Some(bytes)) when this call stored it, Ok(None) when the file was already there.
///
/// A BeatScript 1 program (old clients still send the old spelling) is stored with its BeatScript 2 twin, whether this call
/// stored it or it was already there and has no twin yet ([`write_twin`]): the map from old CIDs to new stays complete. A twin
/// that cannot be stored is said on stderr and does not fail the program's own write.
pub fn write_program(by: &Publisher, dir: &Path, a: &Admitted, meta: Value, encode: impl Fn(&Value) -> String) -> std::io::Result<Option<usize>> {
    // the licence at share time: the programs it grew from, as this store has them (lineage::licence)
    if let Err(r) = share_check(dir, a, &meta) {
        return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, r));
    }
    let out = write_file(dir, a, meta, &encode)?;
    if djlive::version::of_canonical(&a.canonical) == djlive::version::Version::V1 {
        let x_meta = stored_meta(dir, &a.cid).unwrap_or(Value::Null);
        if let Err(r) = write_twin(by, dir, &a.cid, &a.canonical, &x_meta, &now_rfc3339(), &encode) {
            eprintln!("beatscript-serve: the BeatScript 2 twin of {} is not stored: {}", a.cid, r.message);
        }
    }
    Ok(out)
}

/// The store's half of the licence check: the effective state of `a` over the programs its lineage (and the meta's
/// `forked_from`, which can only add an ancestor) names, looked up in `dir` and the examples. A program already stored is not
/// asked again (first write wins: the write does nothing).
pub fn share_check(dir: &Path, a: &Admitted, meta: &Value) -> Result<(), Refusal> {
    if dir.join(format!("{}.json", a.cid)).exists() {
        return Ok(());
    }
    let origins = a.lineage.as_ref().map(crate::lineage::origins::Origins::of_meta).unwrap_or_default();
    let ff = meta["forked_from"].as_str().filter(|f| *f != a.cid).unwrap_or("");
    let e = crate::lineage::licence::effective(&origins, ff, &crate::lineage::licence::store_lookup(dir));
    match crate::lineage::licence::share_refusal(&e) {
        Some(why) => Err(Refusal::new(422, NOT_FOR_DISTRIBUTION, why)),
        None => Ok(()),
    }
}

/// What a twin's derivation is called, in its `meta.derivation` and in the lineage.
pub const RENAMED: &str = "renamed";

/// The meta of the twin of program `x_cid` whose stored meta is `x_meta`: everything `x_meta` says (its name, credits,
/// author, licence, `created`...), with `forked_from` the old CID, `derivation` [`RENAMED`], `source` `renamed` and
/// `renamed_at` the time the twin is made.
pub fn twin_meta(x_meta: &Value, x_cid: &str, renamed_at: &str) -> Value {
    let mut m = match x_meta {
        Value::Object(m) => m.clone(),
        _ => serde_json::Map::new(),
    };
    m.insert("forked_from".into(), json!(x_cid));
    m.insert("derivation".into(), json!(RENAMED));
    m.insert("source".into(), json!("renamed"));
    m.insert("renamed_at".into(), json!(renamed_at));
    Value::Object(m)
}

/// Store the BeatScript 2 twin of the BeatScript 1 program `x_cid` (canonical text `x_canonical`, stored meta `x_meta`):
/// `djlive::version::upgrade_canonical` of its text, run through [`admit`] with its licence and written by [`write_program`]
/// with [`twin_meta`]. References to other programs in the text are left as they are (old CIDs still resolve). Ok((the
/// twin's CID, Some(bytes) when this call stored it, None when it was already there)); Err when `x_canonical` is not a
/// BeatScript 1 program with that CID, or the gate refuses the twin.
pub fn write_twin(_by: &Publisher, dir: &Path, x_cid: &str, x_canonical: &str, x_meta: &Value, renamed_at: &str, encode: impl Fn(&Value) -> String) -> Result<(String, Option<usize>), Refusal> {
    let mut y = admit_twin(x_cid, x_canonical, x_meta)?;
    if dir.join(format!("{}.json", y.cid)).exists() {
        return Ok((y.cid, None));
    }
    // the twin is the same program: what the old one vendored (its stored `based_on`, which the gate wrote from the text
    // as sent) is the twin's too, as the rest of its meta is (the canonical text it is admitted from has no `# from:` lines)
    y.based_on = x_meta["based_on"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default();
    // and so is its lineage (the header lines the old one was sent with)
    y.lineage = Some(crate::lineage::origins::Origins::of_meta(&x_meta["lineage"])).filter(|o| !o.is_empty()).map(|o| o.to_meta());
    let n = write_file(dir, &y, twin_meta(x_meta, x_cid, renamed_at), &encode).map_err(|e| Refusal::new(500, "internal", e.to_string()))?;
    Ok((y.cid, n))
}

/// The gate's verdict on the twin of a BeatScript 1 program (what [`write_twin`] stores, and what a dry run asks).
pub fn admit_twin(x_cid: &str, x_canonical: &str, x_meta: &Value) -> Result<Admitted, Refusal> {
    use djlive::version::{of_canonical, upgrade_canonical, Version};
    if of_canonical(x_canonical) != Version::V1 || djlive::compile::program_cid(x_canonical) != x_cid {
        return Err(Refusal::new(422, "not_beatscript_1", format!("{x_cid} is not a BeatScript 1 program with that text")));
    }
    let want = djlive::compile::renamed_cid(x_canonical);
    let y = admit(&upgrade_canonical(x_canonical), x_meta["license"].as_str().unwrap_or(""), "")?;
    if y.cid != want {
        return Err(Refusal::new(502, "checker_error", format!("the BeatScript 2 text of {x_cid} checks as {}, not its twin {want}", y.cid)));
    }
    Ok(y)
}

/// The `meta` of a stored file, when it reads.
fn stored_meta(dir: &Path, cid: &str) -> Option<Value> {
    let v: Value = serde_json::from_slice(&std::fs::read(dir.join(format!("{cid}.json"))).ok()?).ok()?;
    (v["cid"].as_str() == Some(cid)).then(|| v["meta"].clone())
}

/// Now, as RFC 3339 UTC with seconds.
fn now_rfc3339() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    crate::playlists::model::rfc3339(secs)
}

/// The write itself (see [`write_program`]).
fn write_file(dir: &Path, a: &Admitted, meta: Value, encode: &impl Fn(&Value) -> String) -> std::io::Result<Option<usize>> {
    let mut meta = match meta {
        Value::Object(m) => m,
        _ => serde_json::Map::new(),
    };
    meta.insert("license".into(), json!(a.license));
    meta.insert("visibility".into(), json!("public"));
    if a.based_on.is_empty() {
        if meta.contains_key("based_on") {
            meta = meta.into_iter().filter(|(k, _)| k != "based_on").collect();
        }
    } else {
        meta.insert("based_on".into(), json!(a.based_on));
    }
    // the lineage is the text's own (as based_on is): a caller's `lineage` is replaced, or dropped when the text has none
    match &a.lineage {
        Some(l) => {
            meta.insert("lineage".into(), l.clone());
        }
        None => {
            if meta.contains_key("lineage") {
                meta = meta.into_iter().filter(|(k, _)| k != "lineage").collect();
            }
        }
    }
    let mut m = serde_json::Map::new();
    m.insert("cid".into(), json!(a.cid));
    m.insert("text".into(), json!(a.canonical));
    m.insert("meta".into(), Value::Object(meta));
    if let Some(f) = &a.formatted {
        m.insert("formatted".into(), json!(f));
    }
    let body = encode(&Value::Object(m));
    let path = dir.join(format!("{}.json", a.cid));
    if path.exists() {
        return Ok(None);
    }
    std::fs::create_dir_all(dir)?;
    let mut raw = [0u8; 8];
    let _ = getrandom::fill(&mut raw);
    let tmp = dir.join(format!(".tmp-rs-{}-{}-{}", std::process::id(), hex::encode(raw), a.cid));
    let res = (|| {
        use std::os::unix::fs::PermissionsExt;
        std::fs::write(&tmp, &body)?;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o644))?;
        std::fs::hard_link(&tmp, &path)
    })();
    let _ = std::fs::remove_file(&tmp);
    match res {
        Ok(()) => Ok(Some(body.len())),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(None),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn by() -> Publisher {
        Publisher::operator()
    }

    const OK: &str = "tempo 120\ndeck A: kick x ~ x ~\n";
    pub const PRIVATE_SAMPLE: &str = "use restricted\nsample harp from \"sha256:2d711642b726b04401627ca9fbac32f5c8530fb1903cc4db02258717921a4881\" license restricted-private else bright-pluck\ntempo 120\ndeck A: kick x ~ x ~ | bass c2 ~ c2 ~ inst=harp\n";

    #[test]
    fn cc_ids() {
        for (i, o) in [("CC0-1.0", "CC0-1.0"), ("cc0", "CC0-1.0"), ("cc-by-4.0", "CC-BY-4.0"), ("CC-BY-SA-4.0", "CC-BY-SA-4.0"), ("CC-BY-NC-ND-3.0", "CC-BY-NC-ND-3.0"), ("CC-BY-2.5", "CC-BY-2.5")] {
            assert_eq!(cc_license(i).as_deref(), Some(o), "{i}");
        }
        for bad in ["all-rights-reserved", "MIT", "", "CC-BY", "CC-BY-5.0", "CC-BY-XX-4.0", "LicenseRef-x", "CC-BY-4.0-IGO", "Proprietary"] {
            assert_eq!(cc_license(bad), None, "{bad}");
        }
    }

    #[test]
    fn admits_a_plain_public_program() {
        let a = admit(OK, "", "").expect("admitted");
        assert_eq!(a.license(), "CC0-1.0");
        assert!(a.cid().starts_with('z'));
        assert_eq!(admit(OK, "cc-by-4.0", "public").unwrap().license(), "CC-BY-4.0");
    }

    #[test]
    fn refuses_what_is_not_cc() {
        let r = admit(OK, "all-rights-reserved", "").unwrap_err();
        assert_eq!((r.status, r.code), (422, "not_creative_commons"));
        assert!(r.message.starts_with(CC_ONLY), "{}", r.message);
        assert_eq!(admit(OK, "", "private").unwrap_err().code, "not_creative_commons");
        assert_eq!(admit(OK, "", "unlisted").unwrap_err().code, "not_creative_commons");
        assert_eq!(admit(&format!("#! visibility: private\n{OK}"), "", "").unwrap_err().code, "restricted");
        assert_eq!(admit(&format!("use restricted\n{OK}"), "", "").unwrap_err().code, "restricted");
        assert_eq!(admit(PRIVATE_SAMPLE, "", "").unwrap_err().code, "restricted");
        // a sample is refused even when its own tag is open: the server stores no program that names a file
        assert_eq!(admit(&PRIVATE_SAMPLE.replacen("use restricted\n", "", 1).replace("restricted-private", "cc0"), "", "").unwrap_err().code, "restricted");
        assert_eq!(admit("deck A: kick x (\n", "", "").unwrap_err().code, "bad_request");
    }

    /// A `do` param the registry marks asset-bearing names a file of the booth by its content address: the program uses
    /// assets, so it is refused as `restricted`, whether or not it says `use restricted` (without it, it is also an error).
    #[test]
    fn a_do_line_that_names_an_asset_is_refused() {
        let h = "sha256:2d711642b726b04401627ca9fbac32f5c8530fb1903cc4db02258717921a4881";
        for line in [format!("do deck file deck=A asset=\"{h}\""), format!("do loops library_load asset=\"{h}\""), format!("loops library_load asset=\"{h}\""), format!("do lane load lane=1 asset=\"{h}\"")] {
            let text = format!("tempo 120\ndeck A: kick x ~ x ~\n{line}\n");
            for t in [text.clone(), format!("use restricted\n{text}")] {
                let r = admit(&t, "", "").unwrap_err();
                assert_eq!((r.status, r.code), (422, "restricted"), "{t}: {}", r.message);
            }
        }
        // in a def's body too: the line is read from the tokens, before the def is called
        let def = format!("tempo 120\ndef cue(d) {{\n  do deck file deck=$d asset=\"{h}\"\n}}\ncue(A)\ndeck A: kick x ~ x ~\n");
        assert_eq!(admit(&def, "", "").unwrap_err().code, "restricted");
        // and a line that names a file, an address or a library item any other way (the registry's list), with no address at all
        for line in ["do deck file deck=A path=\"a.wav\"", "do track load \"abc\" deck=A", "do net stream url=\"https://example.com/a\"", "queue add abc", "do browse load index=1 to=A"] {
            let text = format!("tempo 120\ndeck A: kick x ~ x ~\n{line}\n");
            for t in [text.clone(), format!("use restricted\n{text}")] {
                let r = admit(&t, "", "").unwrap_err();
                assert_eq!((r.status, r.code), (422, "restricted"), "{t}: {}", r.message);
            }
        }
    }

    fn read(dir: &Path, cid: &str) -> Value {
        serde_json::from_slice(&std::fs::read(dir.join(format!("{cid}.json"))).unwrap()).unwrap()
    }

    #[test]
    fn a_beatscript_1_program_is_stored_with_its_twin() {
        let d = tempfile::tempdir().unwrap();
        let x = admit(OK, "cc-by-4.0", "").unwrap();
        assert_eq!(djlive::version::of_canonical(x.canonical()), djlive::version::Version::V1);
        let meta = json!({"name": "four", "author": "ed25519:aa", "credits": ["someone"], "created": "2026-11-01T00:00:00Z", "source": "share"});
        assert!(write_program(&by(), d.path(), &x, meta, |v| v.to_string()).unwrap().is_some());
        let y = djlive::compile::renamed_cid(x.canonical());
        let f = read(d.path(), &y);
        assert_eq!(f["cid"], y);
        assert_eq!(f["text"].as_str().unwrap(), djlive::version::upgrade_canonical(x.canonical()));
        assert_eq!(djlive::compile::program_cid(f["text"].as_str().unwrap()), y);
        let m = &f["meta"];
        assert_eq!((m["forked_from"].as_str(), m["derivation"].as_str(), m["source"].as_str()), (Some(x.cid()), Some(RENAMED), Some("renamed")));
        // the rest of the old program's meta, its created kept
        assert_eq!((m["name"].as_str(), m["author"].as_str(), m["license"].as_str(), m["visibility"].as_str()), (Some("four"), Some("ed25519:aa"), Some("CC-BY-4.0"), Some("public")));
        assert_eq!(m["credits"], json!(["someone"]));
        assert_eq!(m["created"], "2026-11-01T00:00:00Z");
        assert!(m["renamed_at"].as_str().is_some_and(|t| t.ends_with('Z')));
        // the old file is the old program, untouched; the twin's legacy CID is the original
        assert_eq!(read(d.path(), x.cid())["text"].as_str(), Some(x.canonical()));
        assert_eq!(djlive::compile::renamed_cid(f["text"].as_str().unwrap()), x.cid());
        assert_eq!(audit_dir(d.path()), Vec::<(String, String)>::new());
        // a BeatScript 2 program has no twin
        let v2 = admit(&format!("#! beatscript 2\n{OK}").replace("x ~ x ~", "x x x x"), "", "").unwrap();
        assert_eq!(djlive::version::of_canonical(v2.canonical()), djlive::version::Version::V2);
        write_program(&by(), d.path(), &v2, json!({}), |v| v.to_string()).unwrap();
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 3);
    }

    #[test]
    fn an_old_program_stored_before_the_rename_gets_its_twin_when_it_is_sent_again() {
        let d = tempfile::tempdir().unwrap();
        let x = admit(OK, "", "").unwrap();
        // as the store was: the old file alone
        std::fs::write(d.path().join(format!("{}.json", x.cid())), json!({"cid": x.cid(), "text": x.canonical(), "meta": {"license": "CC0-1.0", "visibility": "public", "name": "old", "created": "2026-01-01T00:00:00Z"}}).to_string()).unwrap();
        assert_eq!(write_program(&by(), d.path(), &x, json!({"name": "new"}), |v| v.to_string()).unwrap(), None, "first write wins");
        let f = read(d.path(), &djlive::compile::renamed_cid(x.canonical()));
        assert_eq!((f["meta"]["name"].as_str(), f["meta"]["created"].as_str()), (Some("old"), Some("2026-01-01T00:00:00Z")), "the twin's meta is the stored program's");
        // and again: nothing more
        assert_eq!(write_twin(&by(), d.path(), x.cid(), x.canonical(), &json!({}), "t", |v| v.to_string()).unwrap().1, None);
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 2);
    }

    #[test]
    fn a_twin_is_refused_for_what_is_not_a_beatscript_1_program() {
        let x = admit(OK, "", "").unwrap();
        let other = admit("tempo 121\ndeck A: kick x ~ x ~\n", "", "").unwrap();
        assert_eq!(admit_twin(other.cid(), x.canonical(), &json!({})).unwrap_err().code, "not_beatscript_1");
        let v2 = djlive::version::upgrade_canonical(x.canonical());
        assert_eq!(admit_twin(&djlive::compile::program_cid(&v2), &v2, &json!({})).unwrap_err().code, "not_beatscript_1");
        // the gate still decides: a licence it does not take is refused for the twin too
        assert_eq!(admit_twin(x.cid(), x.canonical(), &json!({"license": "all-rights-reserved"})).unwrap_err().code, "not_creative_commons");
    }

    /// The text as sent says what it vendored (its `# from: <call> -> <cid>` lines): the write keeps them in `meta.based_on`
    /// beside the canonical text, which has none. The text is their only source: a caller's own `based_on` is replaced.
    #[test]
    fn the_write_keeps_the_from_lines_of_the_text_as_sent() {
        let pin = "z4EBG9jBATRr9XWGL7beKXF7dm5Je1rPzaSymt6pvg12kd1nqHf";
        let line = format!("gen@2 techno seed=42 section=drop part=bass -> {pin}");
        let sent = format!("# from: {line}\n# from: no pin\n{OK}# from: {line}\n");
        let a = admit(&sent, "", "").unwrap();
        assert_eq!(a.based_on(), [line.clone()]);
        assert_eq!(a.cid(), admit(OK, "", "").unwrap().cid(), "the comments are not in the CID");
        assert!(admit(a.canonical(), "", "").unwrap().based_on().is_empty(), "the canonical text has no comments");
        let d = tempfile::tempdir().unwrap();
        let read = |cid: &str| -> Value { serde_json::from_slice(&std::fs::read(d.path().join(format!("{cid}.json"))).unwrap()).unwrap() };
        assert!(write_program(&by(), d.path(), &a, json!({"license": "", "visibility": "", "name": "kept", "based_on": ["forged -> zforged"]}), |v| v.to_string()).unwrap().is_some());
        let v = read(a.cid());
        assert_eq!(v["text"], json!(OK));
        assert_eq!(v["meta"]["based_on"], json!([line]));
        assert_eq!(v["meta"]["name"], "kept");
        // a text with no lines: no key, and a caller's is dropped
        let plain = admit("tempo 121\ndeck A: kick x ~ x ~\n", "", "").unwrap();
        write_program(&by(), d.path(), &plain, json!({"based_on": ["forged -> zforged"], "name": "plain"}), |v| v.to_string()).unwrap();
        let v = read(plain.cid());
        assert!(v["meta"].get("based_on").is_none(), "{v}");
        assert_eq!(v["meta"]["name"], "plain");
        // a BeatScript 1 text is stored with its twin, and the twin vendored what it did
        assert_eq!(djlive::version::of_canonical(a.canonical()), djlive::version::Version::V1);
        let twin = read(&djlive::compile::renamed_cid(a.canonical()));
        assert_eq!(twin["meta"]["based_on"], json!([line]), "{twin}");
        assert!(read(&djlive::compile::renamed_cid(plain.canonical()))["meta"].get("based_on").is_none());
    }

    /// Jazzy's Rave (synth), as shared from the phone: its name line, its comments, its version line.
    const NAMED: &str = "#! beatscript 2\n#! name: Jazzy's Rave (synth)\n# a jazzy rave\ntempo 140\nkey dm\n\n# the drums\ndeck A: kick e(4, 16) | hihat e(8, 16)  # four on the floor\n";

    /// The CID is of the canonical text: a program's name line and comments never change it, whichever is sent.
    #[test]
    fn the_cid_is_the_same_with_and_without_the_name_line_and_comments() {
        let bare = "#! beatscript 2\ntempo 140\nkey dm\ndeck A: kick e(4, 16) | hihat e(8, 16)\n";
        let (full, plain) = (admit(NAMED, "", "").unwrap(), admit(bare, "", "").unwrap());
        assert_eq!(full.cid(), plain.cid());
        assert_eq!(full.canonical(), plain.canonical());
        let cid = |t: &str| serde_json::from_str::<Value>(&beatscript_api::check_json(t)).unwrap()["cid"].as_str().unwrap().to_string();
        assert_eq!(cid(NAMED), cid(bare));
        assert_eq!(djlive::compile::program_cid(full.canonical()), full.cid());
        // the formatted text is kept only when it says more than the canonical text
        let f = full.formatted().expect("the named text is kept as written");
        assert!(f.contains("#! name: Jazzy's Rave (synth)") && f.contains("# the drums") && f.contains("# four on the floor"), "{f}");
        assert_eq!(cid(f), full.cid());
        assert_eq!(plain.formatted(), None, "a canonical text keeps nothing beside itself");
    }

    /// The file keeps the canonical text as `text` (what the CID hashes) and the program as written as `formatted`; a
    /// formatted text that is another program is not the file's, and the audit says so.
    #[test]
    fn a_stored_file_keeps_the_text_as_written_beside_the_canonical_text() {
        let d = tempfile::tempdir().unwrap();
        let a = admit(NAMED, "", "").unwrap();
        assert!(write_program(&by(), d.path(), &a, json!({"name": "Jazzy's Rave (synth)"}), |v| v.to_string()).unwrap().is_some());
        let path = d.path().join(format!("{}.json", a.cid()));
        let mut v: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(v["text"].as_str(), Some(a.canonical()));
        assert!(!a.canonical().contains("name:") && !a.canonical().contains("# "), "the canonical text has no name line or comments");
        assert_eq!(v["formatted"].as_str(), a.formatted());
        assert_eq!(stored_formatted(&v, a.cid()).as_deref(), a.formatted());
        assert!(audit_file(&std::fs::read(&path).unwrap()).is_ok());
        // a tampered formatted text (another program) is not read, and the file fails the audit
        v["formatted"] = json!(format!("{}deck B: snare ~ x ~ x\n", a.formatted().unwrap()));
        assert_eq!(stored_formatted(&v, a.cid()), None);
        assert!(audit_file(v.to_string().as_bytes()).is_err());
        // nor is one that says it is private
        v["formatted"] = json!(format!("#! visibility: private\n{}", a.formatted().unwrap()));
        assert_eq!(stored_formatted(&v, a.cid()), None);
        // a file written before files kept it reads as it did
        v.as_object_mut().unwrap().remove("formatted");
        assert_eq!(stored_formatted(&v, a.cid()), None);
        assert!(audit_file(v.to_string().as_bytes()).is_ok());
    }
}
