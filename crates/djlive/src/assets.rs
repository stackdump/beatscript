//! Local sounds a program may use without owning the right to give them away (docs/BEATSCRIPT.md, "Restricted
//! sounds"): `sample NAME from "SRC" [license TAG] [else VOICE]`, `loop "NAME-OR-HASH" as NAME [else VOICE]` (an
//! Apple Loop) and `use restricted`; and a `do` line that sets an asset-bearing param (one the registry marks `"asset":
//! true`: `do deck file asset="sha256:..."`, `do loops library_load asset="sha256:..."`), which names a file of this
//! machine the same way ([`do_uses`]). The registry is the one list of those params: nothing here names them.
//!
//! A sample is a *name for a file*. The program holds the file's SHA-256, never its bytes and never its path
//! (the canonical text says `from "sha256:..."`), so a link, the repo or a store cannot carry the sound. Nothing
//! here fetches a file: the host (`djhost::assets`) finds it on this machine or says it is missing.
//!
//! Rights are a tier of the assets a program names, the most restrictive winning:
//!
//! | tier | assets | the program may |
//! |---|---|---|
//! | `open` | `cc0`, `cc-by` | be shared and made public as its own license says |
//! | `apple-loops` | Apple Loops | be shared (hash references; the recipient needs the loops), rendered and released; all rights reserved plus an Apple Loops credit; never CC0 or CC BY |
//! | `all-rights-reserved` | a local sample tagged so | as `apple-loops` without the credit |
//! | `private` | `restricted-private` (the default for a local file) | only be private: `use restricted` (or `#! visibility: private`) is required, and it is never shared, made public or released |
//!
//! The tier comes from the *text* (each declaration carries its tag), so it is known without the files; the files
//! are looked up only to hash them and to say what is missing.

use std::collections::BTreeMap;

use crate::ast::{Program, SampleDecl, SampleKind, StmtKind};
use crate::diag::{Diagnostic, Span};
use crate::env::Env;
use crate::parse::Parsed;

/// What the host knows about a file it found.
#[derive(Clone, Debug, PartialEq)]
pub struct AssetInfo {
    /// SHA-256 of the file's bytes, lower-case hex (64 characters).
    pub hash: String,
    /// The file's name without its extension, for messages.
    pub name: String,
    pub origin: Origin,
    pub bpm: Option<f64>,
    pub key: Option<String>,
    pub beats: Option<f64>,
    pub genre: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Origin {
    /// A file the user supplied from their own copy.
    Local,
    /// An Apple Loop of GarageBand / Logic.
    AppleLoops,
}

/// Finds files on this machine. The app's index (`djhost::assets::AssetStore`) implements it.
pub trait Assets {
    /// `SRC` of a `sample` (a path, or `sha256:HEX`), or of a `loop` (an Apple Loop's name, or its hash): the
    /// file's info, or why it is not found.
    fn resolve(&self, src: &str, kind: SampleKind) -> Result<AssetInfo, String>;
}

/// The license tag of an asset, from most open to most restricted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum AssetRights {
    Cc0,
    CcBy,
    AllRightsReserved,
    RestrictedPrivate,
}

impl AssetRights {
    pub const IDS: [&'static str; 4] = ["cc0", "cc-by", "all-rights-reserved", "restricted-private"];

    pub fn id(self) -> &'static str {
        Self::IDS[self as usize]
    }

    pub fn parse(s: &str) -> Option<AssetRights> {
        match s.to_ascii_lowercase().as_str() {
            "cc0" | "cc0-1.0" => Some(AssetRights::Cc0),
            "cc-by" | "cc-by-4.0" | "ccby" => Some(AssetRights::CcBy),
            "all-rights-reserved" | "arr" => Some(AssetRights::AllRightsReserved),
            "restricted-private" | "restricted" | "private" => Some(AssetRights::RestrictedPrivate),
            _ => None,
        }
    }
}

/// The tier a program's assets put it in (see the module's table).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tier {
    Open,
    AppleLoops,
    AllRightsReserved,
    Private,
}

impl Tier {
    pub fn id(self) -> &'static str {
        match self {
            Tier::Open => "open",
            Tier::AppleLoops => "apple-loops",
            Tier::AllRightsReserved => "all-rights-reserved",
            Tier::Private => "private",
        }
    }
}

/// The credit line an Apple Loops program carries.
pub const APPLE_CREDIT: &str = "Apple Loops © Apple Inc., used under the GarageBand / Logic license (royalty-free in your own compositions; the loops are not redistributed)";

/// One asset a program names.
#[derive(Clone, Debug, PartialEq)]
pub struct AssetUse {
    /// The name the program gives it (`inst=NAME`).
    pub name: String,
    /// `sha256:HEX` once the file is found; what the text says until then.
    pub src: String,
    pub kind: SampleKind,
    pub rights: AssetRights,
    pub origin: Origin,
    /// The original stand-in voice: `else VOICE`.
    pub otherwise: Option<String>,
    /// Where it is declared (the `sample` line, or the `import` line it came in by).
    pub span: Span,
    /// The snippet it came from, when it is imported.
    pub via_import: Option<String>,
    /// What the host found (None: not looked up, or not found).
    pub info: Option<AssetInfo>,
    /// The asset-bearing param of a `do` line that names it (`asset`; `name` is then the call's `noun verb`), None for a
    /// `sample` / `loop` line. Its rights are `restricted-private`: the line carries no tag, and nothing says the file is open.
    pub param: Option<String>,
}

impl AssetUse {
    /// `harp (a local sample, sha256:9f2c…)`: for a sentence that names the asset.
    pub fn label(&self) -> String {
        if let Some(p) = &self.param {
            let h = self.src.strip_prefix("sha256:").map_or(self.src.clone(), |h| format!("sha256:{}…", h.chars().take(8).collect::<String>()));
            return format!("`do {} {p}=` (an audio file by its content address, {h})", self.name);
        }
        let what = match (self.kind, self.origin) {
            (SampleKind::Loop, _) => "an Apple Loop",
            (SampleKind::Stems, _) => "a stems set",
            (SampleKind::Audio, _) => "an audio file",
            (_, _) => "a local sample",
        };
        let h = self.src.strip_prefix("sha256:").map_or(self.src.clone(), |h| format!("sha256:{}…", &h[..h.len().min(8)]));
        format!("`{}` ({what}, {h})", self.name)
    }
}

/// A program's effective rights, from its assets.
#[derive(Clone, Debug, PartialEq)]
pub struct RightsReport {
    pub tier: Tier,
    /// The most restrictive tag among the assets (None: it names none).
    pub license: Option<AssetRights>,
    /// The program says it is private: `use restricted` or `#! visibility: private`.
    pub declared_private: bool,
    /// The tier needs it private.
    pub private_required: bool,
    /// One sentence per asset that sets the tier, and why.
    pub why: Vec<String>,
    /// Credit lines the program must carry (Apple Loops).
    pub credits: Vec<String>,
    pub assets: Vec<AssetUse>,
}

impl RightsReport {
    pub fn none() -> RightsReport {
        RightsReport { tier: Tier::Open, license: None, declared_private: false, private_required: false, why: Vec::new(), credits: Vec::new(), assets: Vec::new() }
    }

    /// The program is private: it says so (`use restricted`, `#! visibility: private`) or a restricted asset makes it so.
    /// What a render for anyone else refuses (`beatscript render`, a clip from a render, the check report's `restricted`).
    pub fn restricted(&self) -> bool {
        self.declared_private || self.private_required
    }

    /// The program names a sample or a loop: a render has no files, so it refuses it (`beatscript render`, a clip from a render,
    /// the check report's `uses_assets`).
    pub fn uses_assets(&self) -> bool {
        !self.assets.is_empty()
    }

    /// Why the program cannot be shared or made public, or None. Names the asset.
    pub fn refusal(&self) -> Option<String> {
        let a = self.assets.iter().find(|a| a.rights == AssetRights::RestrictedPrivate)?;
        Some(format!("it uses {}, which is restricted: a program that uses restricted assets is private and is never shared or made public{}", a.label(), a.otherwise.as_ref().map_or(String::new(), |v| format!(" (fork it with substitute=true to play `{v}` instead)"))))
    }

    /// Why the program cannot carry the license `l` (None: it can). A program is as restricted as its assets.
    pub fn license_refusal(&self, l: AssetRights) -> Option<String> {
        let min = self.license?;
        if l >= min {
            return None;
        }
        let a = self.assets.iter().find(|a| a.rights == min)?;
        Some(format!("it uses {}, which is {}: the program cannot be {}", a.label(), min.id(), l.id()))
    }

    pub fn to_json_pairs(&self) -> Vec<(&'static str, djengine::json::JsonValue)> {
        use djengine::json::JsonValue;
        let assets: Vec<JsonValue> = self
            .assets
            .iter()
            .map(|a| {
                let mut o = djengine::json::JsonObject::new();
                o.set("name", JsonValue::str(a.name.clone()));
                o.set("src", JsonValue::str(a.src.clone()));
                o.set("kind", JsonValue::str(match a.kind {
                    SampleKind::Loop => "loop",
                    SampleKind::Stems => "stems",
                    SampleKind::Audio => "audio",
                    SampleKind::Sample => "sample",
                }));
                o.set("license", JsonValue::str(a.rights.id()));
                o.set("origin", JsonValue::str(if a.origin == Origin::AppleLoops { "apple-loops" } else { "local" }));
                o.set("else", a.otherwise.clone().map_or(JsonValue::Null, JsonValue::str));
                o.set("found", (a.info.is_some()).into());
                if let Some(i) = &a.info {
                    o.set("file", JsonValue::str(i.name.clone()));
                    if let Some(b) = i.bpm {
                        o.set("bpm", JsonValue::Number((b * 10.0).round() / 10.0));
                    }
                    if let Some(k) = &i.key {
                        o.set("key", JsonValue::str(k.clone()));
                    }
                }
                JsonValue::Object(o)
            })
            .collect();
        vec![
            ("tier", JsonValue::str(self.tier.id())),
            ("license", self.license.map_or(JsonValue::Null, |l| JsonValue::str(l.id()))),
            ("private_required", self.private_required.into()),
            ("declared_private", self.declared_private.into()),
            ("why", JsonValue::Array(self.why.iter().cloned().map(JsonValue::str).collect())),
            ("credits", JsonValue::Array(self.credits.iter().cloned().map(JsonValue::str).collect())),
            ("assets", JsonValue::Array(assets)),
        ]
    }
}

/// `#! visibility: private` on a comment line of the text.
fn header_private(parsed: &Parsed, src: &str) -> bool {
    parsed.comments.iter().any(|c| {
        let t = c.text(src);
        t.strip_prefix("#!").is_some_and(|r| {
            let r: String = r.split_whitespace().collect::<Vec<_>>().join(" ");
            r.eq_ignore_ascii_case("visibility: private")
        })
    })
}

fn decl_use(d: &SampleDecl, span: Span, via: Option<String>) -> AssetUse {
    let (rights, origin) = match d.kind {
        SampleKind::Loop => (AssetRights::AllRightsReserved, Origin::AppleLoops),
        SampleKind::Sample | SampleKind::Stems | SampleKind::Audio => (d.license.as_ref().and_then(|w| AssetRights::parse(&w.text)).unwrap_or(AssetRights::RestrictedPrivate), Origin::Local),
    };
    AssetUse { name: d.name.text.clone(), src: d.src.text.clone(), kind: d.kind, rights, origin, otherwise: d.otherwise.as_ref().map(|w| w.text.clone()), span, via_import: via, info: None, param: None }
}

/// The assets the `do` lines of `tokens` name: every param the registry marks asset-bearing ([`ParamSpec::asset`]), on a
/// `do NOUN [VERB] key=value ...` line or its sugar. Read from the tokens, so a line in a `def` or `repeat` body counts as
/// well as one in a section, and a value that is a `$param` counts too (it is filled in later, but it is still an asset).
/// No registry: nothing is known to be asset-bearing.
fn do_uses_in(tokens: &[crate::lex::Token], src: &str, env: &Env, via: Option<(&str, Span)>, out: &mut Vec<AssetUse>) {
    use crate::lex::Tok;
    let Some(reg) = env.registry else { return };
    let word = |i: usize| match tokens.get(i).map(|t| &t.tok) {
        Some(Tok::Word(w)) => Some(w.as_str()),
        _ => None,
    };
    let line_end = |from: usize| tokens[from..].iter().position(|t| matches!(t.tok, Tok::Newline | Tok::Eof | Tok::LBrace | Tok::RBrace)).map_or(tokens.len(), |n| from + n);
    let mut i = 0;
    while i < tokens.len() {
        let (noun_at, noun) = match word(i) {
            Some("do") => match word(i + 1) {
                Some(n) => (i + 1, n),
                None => {
                    i += 1;
                    continue;
                }
            },
            Some(w) => match crate::parse::sugar_noun(w) {
                Some(n) => (i, n),
                None => {
                    i += 1;
                    continue;
                }
            },
            None => {
                i += 1;
                continue;
            }
        };
        let end = line_end(noun_at);
        // the scan goes on from the word after the noun (not the line's end: a sugar word may be another word of the line, as
        // in `before record 4 bars: do deck file ...`); the noun itself is not read again, as sugar
        let next = noun_at + 1;
        let Some(spec) = reg.noun(noun) else {
            i = next;
            continue;
        };
        let verb = word(noun_at + 1).filter(|_| !matches!(tokens.get(noun_at + 2).map(|t| &t.tok), Some(Tok::Eq)));
        let call = verb.map_or_else(|| spec.name.clone(), |v| format!("{} {v}", spec.name));
        let mut k = noun_at + 1;
        while k + 1 < end {
            if let (Some(key), Some(Tok::Eq)) = (word(k), tokens.get(k + 1).map(|t| &t.tok)) {
                if spec.param(key).is_some_and(|p| p.asset) {
                    let v = tokens.get(k + 2).filter(|_| k + 2 < end);
                    let value = match v.map(|t| &t.tok) {
                        Some(Tok::Str(s) | Tok::Word(s)) => s.clone(),
                        Some(Tok::Dollar(d)) => format!("${d}"),
                        _ => v.map_or(String::new(), |t| t.span.text(src).to_string()),
                    };
                    let span = match via {
                        Some((_, at)) => at,
                        None => tokens[k].span.to(v.map_or(tokens[k + 1].span, |t| t.span)),
                    };
                    out.push(AssetUse {
                        name: call.clone(),
                        src: value,
                        kind: SampleKind::Sample,
                        rights: AssetRights::RestrictedPrivate,
                        origin: Origin::Local,
                        otherwise: None,
                        span,
                        via_import: via.map(|(cid, _)| cid.to_string()),
                        info: None,
                        param: Some(key.to_string()),
                    });
                }
            }
            k += 1;
        }
        i = next;
    }
}

/// The assets a program's `do` lines name (its own text's, and those of the defs it imports), by the registry's
/// asset-bearing flag. A program that has any uses assets and is private, as one with a `sample` line is.
pub fn do_uses(parsed: &Parsed, src: &str, env: &Env) -> Vec<AssetUse> {
    let mut out = Vec::new();
    for imp in &parsed.imports {
        for d in &imp.defs {
            do_uses_in(&d.body, src, env, Some((&imp.cid, imp.span)), &mut out);
        }
    }
    do_uses_in(&crate::lex::lex(src).tokens, src, env, None, &mut out);
    out
}

/// The assets a parsed program names (its own declarations, and those of the snippets it imports), and whether it
/// says it is private. From the text alone: no file is looked at.
pub fn declared(parsed: &Parsed, src: &str) -> (Vec<AssetUse>, bool) {
    let mut uses = Vec::new();
    let mut restricted = header_private(parsed, src);
    for imp in &parsed.imports {
        for d in &imp.samples {
            uses.push(decl_use(d, imp.span, Some(imp.cid.clone())));
        }
    }
    for st in &parsed.program.stmts {
        match &st.kind {
            StmtKind::Sample(d) => uses.push(decl_use(d, st.span, None)),
            StmtKind::UseRestricted => restricted = true,
            _ => {}
        }
    }
    (uses, restricted)
}

/// The tier and the sentences, from the declared assets.
pub fn report(uses: Vec<AssetUse>, declared_private: bool) -> RightsReport {
    let license = uses.iter().map(|a| a.rights).max();
    let tier = match license {
        None | Some(AssetRights::Cc0 | AssetRights::CcBy) => Tier::Open,
        Some(AssetRights::AllRightsReserved) => {
            if uses.iter().filter(|a| a.rights == AssetRights::AllRightsReserved).all(|a| a.origin == Origin::AppleLoops) {
                Tier::AppleLoops
            } else {
                Tier::AllRightsReserved
            }
        }
        Some(AssetRights::RestrictedPrivate) => Tier::Private,
    };
    let mut why = Vec::new();
    for a in &uses {
        if Some(a.rights) == license && a.rights > AssetRights::CcBy {
            why.push(format!("{} is {}", a.label(), if a.origin == Origin::AppleLoops { "an Apple Loop: all rights reserved, with a credit".to_string() } else { a.rights.id().to_string() }));
        }
    }
    if why.is_empty() {
        why.push(match license {
            None => "it names no assets".to_string(),
            Some(l) => format!("its assets are {}", l.id()),
        });
    }
    let mut credits = Vec::new();
    if uses.iter().any(|a| a.origin == Origin::AppleLoops) {
        credits.push(APPLE_CREDIT.to_string());
    }
    RightsReport { tier, license, declared_private, private_required: tier == Tier::Private, why, credits, assets: uses }
}

/// The program's rights from its text alone (no files looked up): for a store that must decide whether a program may
/// be public without having the sounds.
pub fn rights_of_text(text: &str, env: &Env) -> RightsReport {
    let parsed = crate::parse::parse_with(text, env);
    let (mut uses, private) = declared(&parsed, text);
    uses.extend(do_uses(&parsed, text, env));
    report(uses, private || env.private)
}

/// A parsed program's assets looked up through `env.assets`: the `src` of each own declaration becomes
/// `sha256:HEX` (so the canonical text names the file by what it is, not where it is), the license tag is spelled
/// out, and a file that is not found is an error naming it. Then the rights are checked: a restricted asset needs the
/// program to say it is private.
pub fn resolve(parsed: &mut Parsed, src: &str, env: &Env, diags: &mut Vec<Diagnostic>) -> RightsReport {
    let (mut uses, declared_private) = declared(parsed, src);
    // a saved object that is private says so as well as `use restricted` does
    let declared_private = declared_private || env.private;
    // the own declarations are the last `n` uses, in statement order
    let n_own = parsed.program.stmts.iter().filter(|s| matches!(s.kind, StmtKind::Sample(_))).count();
    let skip = uses.len() - n_own;
    let mut by_name: BTreeMap<String, Span> = BTreeMap::new();
    for u in uses.iter_mut() {
        if by_name.insert(u.name.clone(), u.span).is_some() {
            diags.push(Diagnostic::error(u.span, format!("`{}` is named twice", u.name)).help("a sample or loop has one name in a program"));
        }
        if let Some(voice) = &u.otherwise {
            if let Some(cat) = env.catalog {
                let voices = cat.voices();
                if !voices.iter().any(|v| v == voice) {
                    let near = crate::env::suggest(voice, &voices, 3);
                    let mut d = Diagnostic::error(u.span, format!("`else {voice}`: not an instrument the engine has"));
                    if !near.is_empty() {
                        d = d.help(format!("did you mean {}?", near.iter().map(|n| format!("`{n}`")).collect::<Vec<_>>().join(", ")));
                    }
                    diags.push(d);
                }
            }
        }
        let Some(host) = env.assets else { continue };
        match host.resolve(&u.src, u.kind) {
            Ok(info) => {
                u.src = format!("sha256:{}", info.hash);
                u.origin = info.origin;
                u.info = Some(info);
            }
            Err(e) => {
                let mut d = Diagnostic::error(u.span, format!("{}: {e}", u.label()));
                if let Some(v) = &u.otherwise {
                    d = d.help(format!("or fork it with substitute=true to play `{v}`, which is ours"));
                }
                diags.push(d);
            }
        }
    }
    // put the hash and the tag into the canonical text
    let mut k = skip;
    for st in &mut parsed.program.stmts {
        if let StmtKind::Sample(d) = &mut st.kind {
            let u = &uses[k];
            k += 1;
            if u.info.is_some() {
                d.src.text = u.src.clone();
            }
            if d.kind == SampleKind::Sample {
                d.license = Some(crate::ast::Word { text: u.rights.id().to_string(), span: d.license.as_ref().map_or(d.name.span, |w| w.span) });
            }
        }
    }
    // a `do` line's asset (the registry's asset-bearing params): restricted, with no file looked up and no line rewritten
    uses.extend(do_uses(parsed, src, env));
    let rep = report(uses, declared_private);
    if rep.private_required && !rep.declared_private {
        let a = rep.assets.iter().find(|a| a.rights == AssetRights::RestrictedPrivate).expect("a restricted asset set the tier");
        let msg = match &a.via_import {
            Some(cid) => format!("it imports {}, which uses {}: the program must declare `use restricted`", djengine::rights::short_cid(cid), a.label()),
            None => format!("{} is restricted: the program must declare `use restricted` (or `#! visibility: private`) and stays private", a.label()),
        };
        let help = if a.param.is_some() { "add `use restricted` at the top: a file named by its content address is private" } else { "add `use restricted` at the top; or give the sample a license (`license cc0`, `cc-by`, `all-rights-reserved`) if you may" };
        diags.push(Diagnostic::error(a.span, msg).help(help));
    }
    rep
}

/// The program's samples as `name -> else voice`.
pub fn voices(rep: &RightsReport) -> BTreeMap<String, Option<String>> {
    rep.assets.iter().map(|a| (a.name.clone(), a.otherwise.clone())).collect()
}

/// The same program with every restricted asset swapped for its `else` voice: the `sample` / `loop` / `use
/// restricted` lines go, and `inst=NAME` becomes `inst=VOICE`. A different text, so a different CID, with nothing
/// restricted in it. Errors name an asset that has no `else`, or one that came in by an `import` (the snippet
/// must be forked first).
pub fn substitute(text: &str, env: &Env) -> Result<String, String> {
    let parsed = crate::parse::parse_with(text, env);
    if let Some(d) = parsed.diagnostics.iter().find(|d| d.is_error()) {
        return Err(format!("the program does not read: {}", d.message));
    }
    let (uses, _) = declared(&parsed, text);
    // a file a `do` line names has no stand-in voice: there is nothing to swap it for
    if let Some(u) = do_uses(&parsed, text, env).first() {
        return Err(format!("{} has no `else` voice: a file put on a deck or the row by its content address cannot be swapped for one of ours", u.label()));
    }
    if uses.is_empty() && !parsed.program.stmts.iter().any(|s| matches!(s.kind, StmtKind::UseRestricted)) {
        return Err("there is nothing to substitute: the program names no samples".into());
    }
    let mut map: BTreeMap<String, String> = BTreeMap::new();
    for u in &uses {
        if u.rights < AssetRights::AllRightsReserved {
            // an open asset is not ours to remove; it stays (and so does its line)
            continue;
        }
        if let Some(cid) = &u.via_import {
            return Err(format!("it imports {}, which uses {}: fork that snippet with substitute=true first", djengine::rights::short_cid(cid), u.label()));
        }
        let Some(v) = &u.otherwise else {
            return Err(format!("{} has no `else` voice: add `else <voice>` to its line (a voice of ours: `btw instruments` lists them)", u.label()));
        };
        map.insert(u.name.clone(), v.clone());
    }
    // edits by span, from the end
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    for st in &parsed.program.stmts {
        match &st.kind {
            StmtKind::Sample(d) if map.contains_key(&d.name.text) => edits.push((st.span.start, st.span.end, String::new())),
            StmtKind::UseRestricted => edits.push((st.span.start, st.span.end, String::new())),
            _ => {}
        }
    }
    let lexed = crate::lex::lex(text);
    // an audio placement of a swapped sample has no voice to play it: its line goes with the `sample` line (`row: clip NAME`, X2)
    for (i, t) in lexed.tokens.iter().enumerate() {
        let w = |k: usize| match lexed.tokens.get(k).map(|t| &t.tok) {
            Some(crate::lex::Tok::Word(w)) => Some(w.as_str()),
            _ => None,
        };
        if w(i) == Some("row") && matches!(lexed.tokens.get(i + 1).map(|t| &t.tok), Some(crate::lex::Tok::Colon)) && w(i + 2) == Some("clip") && w(i + 3).is_some_and(|n| map.contains_key(n)) {
            let start = text[..t.span.start].rfind('\n').map_or(0, |n| n + 1);
            let end = text[t.span.start..].find('\n').map_or(text.len(), |n| t.span.start + n);
            edits.push((start, end, String::new()));
        }
    }
    for (i, t) in lexed.tokens.iter().enumerate() {
        let crate::lex::Tok::Word(w) = &t.tok else { continue };
        let after_inst = i >= 2 && lexed.tokens[i - 1].tok == crate::lex::Tok::Eq && matches!(&lexed.tokens[i - 2].tok, crate::lex::Tok::Word(k) if k == "inst" || k == "sound");
        let (prefix, name) = match w.split_once(':') {
            Some((p @ ("inst" | "synth"), n)) => (format!("{p}:"), n),
            _ => (String::new(), w.as_str()),
        };
        let applies = if prefix.is_empty() { after_inst && !text[..t.span.start].ends_with("sample ") } else { true };
        if applies {
            if let Some(v) = map.get(name) {
                edits.push((t.span.start, t.span.end, format!("{prefix}{v}")));
            }
        }
    }
    edits.sort_by(|a, b| b.0.cmp(&a.0));
    let mut out = text.to_string();
    for (s, e, r) in edits {
        // a removed statement takes its newline with it
        let e = if r.is_empty() && out.as_bytes().get(e) == Some(&b'\n') { e + 1 } else { e };
        out.replace_range(s..e, &r);
    }
    Ok(out)
}

/// A program's `Program` has no assets: used where a `Program` is built without the rest of a parse.
pub fn has_assets(p: &Program) -> bool {
    p.stmts.iter().any(|s| matches!(s.kind, StmtKind::Sample(_) | StmtKind::UseRestricted))
}
