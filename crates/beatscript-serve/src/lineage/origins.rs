//! What a stored program's lineage header lines said (djlive::tree: `#! root:`, `#! from:`, `#! variety:`, `#! verdict:`), as the
//! gate keeps it in `meta.lineage`, and the lineage terms for it (the bitwrap ontology's `ns/lineage.ttl` module, by its own
//! names, re-homed under the BeatScript ontology's namespace as ontology/README.md "Re-homing" moves every bitwrap term): the nodes `ns:Root`, `ns:Leaf`, `ns:Cross`, `ns:Take`, `ns:SplitStem`, `ns:LineageStem`, the edges
//! `ns:forkOf` `ns:cutOf` `ns:graftOf` `ns:takeOf` `ns:splitOf` `ns:rootedIn` (all `ns:grewFrom`, a `prov:wasDerivedFrom`), the
//! qualified edges (`ns:hasEdge`, `ns:ForkEdge` ...), `ns:inTree`, `ns:inVariety`, `ns:verdict`.
//!
//! How the header's kinds land on the ontology's edges: a program's edge to a parent is `ns:forkOf` (`kind=fork`), `ns:graftOf`
//! (`kind=graft`) or `ns:cutOf` (`kind=cut`, and `kind=take` / `kind=split`, which say what the audio parent is: an ACE take,
//! `ns:Take` `ns:takeOf` the program's ACE-prompt root; or a stem split from one, `ns:SplitStem` `ns:splitOf` the take `of=`
//! names). A take and a split are audio, never programs, so those two edges are between material the header describes.

use serde_json::{json, Map, Value};

/// The namespaces the lineage terms are in: the BeatScript ontology's (`crate::ontology::graph::NS`) and its concepts'. The
/// terms are the bitwrap ontology's lineage module's, re-homed as the fork re-homes every bitwrap IRI (`…/ns#Root` becomes
/// `https://beatscript.app/ontology/ns#Root`): beatscript.app serves nothing that names bitwrap.io for a reader to follow
/// (deploy/bitwrap-allowlist.tsv), and these are the IRIs the fork gives the terms when it vendors that module.
pub const NS: &str = "https://beatscript.app/ontology/ns#";
pub const CONCEPT: &str = "https://beatscript.app/ontology/concept/";
pub const PROV: &str = "http://www.w3.org/ns/prov#";

/// The context prefixes the tree documents add for the ontology's terms.
pub fn context() -> Value {
    json!({"ns": NS, "concept": CONCEPT, "prov": PROV})
}

/// An ACE-prompt root, as its header line gave it.
#[derive(Clone, Debug, PartialEq)]
pub struct AceRoot {
    pub prompt: String,
    pub model: String,
    pub mode: String,
    /// The seed as the header gave it (a number, or the digits of one past 2^53), Null for none.
    pub seed: Value,
}

/// A root a program names: a program (by CID) or an ACE prompt (by `sha256:` of the prompt, `ns:originId`).
#[derive(Clone, Debug, PartialEq)]
pub struct RootRef {
    pub id: String,
    pub ace: Option<AceRoot>,
}

/// One `#! from:` line.
#[derive(Clone, Debug, PartialEq)]
pub struct ParentRef {
    pub id: String,
    pub kind: String,
    pub contributes: Vec<String>,
    pub stems: Vec<String>,
    /// The take a split stem came from.
    pub of: String,
    pub verdict: String,
    /// Its licence record as the line gave it (`license=`: a state or an SPDX id), "" for none.
    pub license: String,
}

impl ParentRef {
    pub fn is_audio(&self) -> bool {
        self.id.starts_with("sha256:")
    }

    /// The licence record, when the line gave one that reads.
    pub fn license_record(&self) -> Option<djlive::tree::LicenseRecord> {
        Some(self.license.as_str()).filter(|l| !l.is_empty()).and_then(|l| djlive::tree::LicenseRecord::parse(l).ok())
    }
}

/// A stored program's lineage. Empty for one with none.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Origins {
    pub roots: Vec<RootRef>,
    pub parents: Vec<ParentRef>,
    pub variety: String,
    pub verdict: String,
    /// `#! distribution: none`.
    pub no_distribution: bool,
}

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or("").trim().to_string()
}

fn strs(v: &Value, k: &str, allowed: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for x in v.get(k).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
        if allowed.contains(&x) && !out.iter().any(|o| o == x) {
            out.push(x.to_string());
        }
    }
    out
}

impl Origins {
    pub fn is_empty(&self) -> bool {
        self.roots.is_empty() && self.parents.is_empty() && self.variety.is_empty() && self.verdict.is_empty() && !self.no_distribution
    }

    /// The lineage of a text's header lines (djlive::tree::read: the well-formed lines only).
    pub fn of_text(text: &str) -> Origins {
        let l = djlive::tree::read(text);
        if l.is_empty() {
            return Origins::default();
        }
        serde_json::from_str::<Value>(&l.to_json().js_stringified()).map(|v| Origins::of_meta(&v)).unwrap_or_default()
    }

    /// `meta.lineage` read back, every value checked again (a file is data: an id that is no CID or sha256, a kind or verdict
    /// not in the vocabulary, an ACE root whose id is not its prompt's, is dropped).
    pub fn of_meta(v: &Value) -> Origins {
        if !v.is_object() {
            return Origins::default();
        }
        let mut o = Origins::default();
        for r in v.get("roots").and_then(Value::as_array).into_iter().flatten() {
            let id = s(r, "id");
            let root = match s(r, "origin").as_str() {
                "beatscript" if super::is_cid(&id) => RootRef { id, ace: None },
                "aceprompt" => {
                    let seed = match r.get("seed") {
                        Some(Value::Number(n)) => n.as_u64(),
                        Some(Value::String(d)) => d.parse().ok(),
                        _ => None,
                    };
                    let a = djlive::tree::AcePrompt { prompt: s(r, "prompt"), model: Some(s(r, "model")).filter(|m| !m.is_empty()), mode: s(r, "mode"), seed };
                    if a.prompt.is_empty() || a.mode.is_empty() || a.id() != id {
                        continue;
                    }
                    RootRef { id, ace: Some(AceRoot { prompt: a.prompt, model: a.model.unwrap_or_default(), mode: a.mode, seed: r.get("seed").cloned().unwrap_or(Value::Null) }) }
                }
                _ => continue,
            };
            if !o.roots.iter().any(|x| x.id == root.id) {
                o.roots.push(root);
            }
        }
        for p in v.get("from").and_then(Value::as_array).into_iter().flatten() {
            let id = s(p, "id");
            let kind = s(p, "kind");
            if !(super::is_cid(&id) || djlive::tree::is_sha256(&id)) || !djlive::tree::KINDS.contains(&kind.as_str()) || o.parents.iter().any(|x| x.id == id) {
                continue;
            }
            let of = s(p, "of");
            let verdict = s(p, "verdict");
            let license = s(p, "license");
            o.parents.push(ParentRef {
                id,
                kind,
                contributes: strs(p, "contributes", &djlive::tree::CONTRIBUTES),
                stems: strs(p, "stems", &djlive::ace::STEMS),
                of: if djlive::tree::is_sha256(&of) { of } else { String::new() },
                verdict: if djlive::tree::VERDICTS.contains(&verdict.as_str()) { verdict } else { String::new() },
                license: if djlive::tree::LicenseRecord::parse(&license).is_ok() { license } else { String::new() },
            });
        }
        let variety = s(v, "variety");
        if !variety.is_empty() && variety.chars().count() <= djlive::tree::MAX_VARIETY && !variety.chars().any(char::is_control) {
            o.variety = variety;
        }
        let verdict = s(v, "verdict");
        if djlive::tree::VERDICTS.contains(&verdict.as_str()) {
            o.verdict = verdict;
        }
        o.no_distribution = s(v, "distribution") == "none";
        o
    }

    /// As `meta.lineage` keeps it (the shape djlive::tree's `to_json` gives).
    pub fn to_meta(&self) -> Value {
        let roots: Vec<Value> = self
            .roots
            .iter()
            .map(|r| match &r.ace {
                None => json!({"origin": "beatscript", "id": r.id}),
                Some(a) => {
                    let mut m = json!({"origin": "aceprompt", "id": r.id, "prompt": a.prompt, "mode": a.mode});
                    if !a.model.is_empty() {
                        m["model"] = json!(a.model);
                    }
                    if !a.seed.is_null() {
                        m["seed"] = a.seed.clone();
                    }
                    m
                }
            })
            .collect();
        let from: Vec<Value> = self
            .parents
            .iter()
            .map(|p| {
                let mut m = json!({"id": p.id, "kind": p.kind, "contributes": p.contributes});
                if !p.stems.is_empty() {
                    m["stems"] = json!(p.stems);
                }
                if !p.of.is_empty() {
                    m["of"] = json!(p.of);
                }
                if !p.verdict.is_empty() {
                    m["verdict"] = json!(p.verdict);
                }
                if !p.license.is_empty() {
                    m["license"] = json!(p.license);
                }
                m
            })
            .collect();
        let mut m = json!({"roots": roots, "from": from, "cross": self.parents.len() >= 2});
        if !self.variety.is_empty() {
            m["variety"] = json!(self.variety);
        }
        if !self.verdict.is_empty() {
            m["verdict"] = json!(self.verdict);
        }
        if self.no_distribution {
            m["distribution"] = json!("none");
        }
        m
    }

    /// The first ACE-prompt root: where the program's takes grew (`ns:takeOf`).
    pub fn ace_root(&self) -> Option<&RootRef> {
        self.roots.iter().find(|r| r.ace.is_some())
    }
}

/// The edge property of a program's parent edge of `kind` (`ns:forkOf`, `ns:cutOf`, `ns:graftOf`; a take or a split stem is cut).
pub fn edge_property(kind: &str) -> &'static str {
    match kind {
        "fork" => "ns:forkOf",
        "graft" => "ns:graftOf",
        _ => "ns:cutOf",
    }
}

/// The qualified edge's class for a program's parent edge of `kind`.
pub fn edge_class(kind: &str) -> &'static str {
    match kind {
        "fork" => "ns:ForkEdge",
        "graft" => "ns:GraftEdge",
        _ => "ns:CutEdge",
    }
}

/// `concept:contribution-<c>`, `concept:verdict-<v>` as `{"@id": …}`.
pub fn concept(prefix: &str, v: &str) -> Value {
    json!({"@id": format!("concept:{prefix}-{v}")})
}

/// A variety's IRI, made from its name within its tree (`ns:inVariety`): the tree page's URL and `#variety-<slug>`.
pub fn variety_iri(tree: &str, name: &str) -> String {
    let mut slug = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            slug.push(c);
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
    }
    let slug = slug.trim_end_matches('-');
    let slug = if slug.is_empty() { "unnamed".to_string() } else { url_escape(slug) };
    format!("{tree}#variety-{slug}")
}

fn url_escape(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b == b'-' {
            o.push(b as char);
        } else {
            o.push_str(&format!("%{b:02X}"));
        }
    }
    o
}

/// A material node (audio the tree's programs name, or an ACE-prompt root) as JSON-LD.
#[derive(Clone, Debug, PartialEq)]
pub struct Material {
    pub id: String,
    /// `ns:Root` (an ACE-prompt root), `ns:Take`, `ns:SplitStem` or `ns:LineageStem`.
    pub class: &'static str,
    /// What it grew from: (`ns:takeOf` | `ns:splitOf`, the id).
    pub grew_from: Option<(&'static str, String)>,
    pub ace: Option<AceRoot>,
    pub stems: Vec<String>,
    /// The verdicts the programs that use it gave it, each once.
    pub verdicts: Vec<String>,
    /// The tree it is in (an ACE root's own id, or the ACE root of the program that names it).
    pub in_tree: String,
}

impl Material {
    pub fn json_ld(&self) -> Value {
        let mut m = Map::new();
        m.insert("@id".into(), json!(self.id));
        let label = match self.class {
            "ns:Root" => "ACE prompt",
            "ns:Take" => "take",
            "ns:SplitStem" => "split stem",
            _ => "stem",
        };
        m.insert("@type".into(), json!(["ns:LineageNode", self.class]));
        let name = match (&self.ace, self.stems.is_empty()) {
            (Some(a), _) => format!("ACE prompt: {}", a.prompt.chars().take(80).collect::<String>()),
            (None, false) => format!("{label} ({})", self.stems.join(", ")),
            (None, true) => label.to_string(),
        };
        m.insert("name".into(), json!(name));
        if !self.in_tree.is_empty() {
            m.insert("ns:inTree".into(), json!({"@id": self.in_tree}));
        }
        if let Some(a) = &self.ace {
            m.insert("ns:originKind".into(), concept("origin", "aceprompt"));
            m.insert("ns:originId".into(), json!(self.id));
            let mut p = json!({"@type": "ns:AcePrompt", "ns:promptText": a.prompt, "ns:aceMode": a.mode, "ns:promptSha256": self.id.trim_start_matches("sha256:")});
            if !a.model.is_empty() {
                p["ns:aceModel"] = json!(a.model);
            }
            if !a.seed.is_null() {
                p["ns:aceSeed"] = a.seed.clone();
            }
            m.insert("ns:rootedIn".into(), p);
            let mut edge = json!({"@type": ["ns:RootEdge", "ns:LineageEdge", "prov:Derivation"], "ns:madeWith": {"@id": "concept:maker-ace-step"}, "ns:contributes": [concept("contribution", "prompt")]});
            if !a.model.is_empty() {
                edge["ns:makerModel"] = json!(a.model);
            }
            m.insert("ns:hasEdge".into(), json!([edge]));
        }
        if let Some((prop, from)) = &self.grew_from {
            m.insert((*prop).into(), json!({"@id": from}));
            m.insert("prov:wasDerivedFrom".into(), json!([{"@id": from}]));
            let class = if *prop == "ns:takeOf" { "ns:TakeEdge" } else { "ns:SplitEdge" };
            let mut edge = json!({"@type": [class, "ns:LineageEdge", "prov:Derivation"], "ns:fromNode": {"@id": from}});
            if *prop == "ns:takeOf" {
                edge["ns:madeWith"] = json!({"@id": "concept:maker-ace-step"});
            }
            m.insert("ns:hasEdge".into(), json!([edge]));
        }
        if !self.stems.is_empty() {
            m.insert("stems".into(), json!(self.stems));
        }
        if !self.verdicts.is_empty() {
            m.insert("ns:verdict".into(), Value::Array(self.verdicts.iter().map(|v| concept("verdict", v)).collect()));
        }
        Value::Object(m)
    }
}
