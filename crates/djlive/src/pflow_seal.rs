//! The CID pflow gives a net: `CIDv1(dag-json, sha2-256, base58btc)` over the URDNA2015 N-Quads of the net's JSON-LD
//! with its top-level `@id` taken off, under pflow's **sealing contract version 2** (the one pflow.xyz serves).
//!
//! This is a port of go-pflow's `composite/cid.go` (MIT, github.com/pflow-xyz/go-pflow), itself the small port of
//! pflow-xyz's `internal/seal`: one `@context` (`https://pflow.xyz/schema`) and the one document shape a net has, not a
//! general JSON-LD processor. It is here so that a program's net can be named with nothing but what this crate has
//! (the engine's sha-256 and base58): no new dependency. `tests/pflow_seal.rs` holds it to CIDs that pflow-xyz's own
//! sealer computed.
//!
//! This is **not** the CID of a program, a deck net or a control net ([`djengine::cid::share_cid`]): those hash the
//! canonical JSON text. Same envelope, different preimage.
//!
//! Two differences from the Go port, neither of which moves a CID:
//! - the walk along a list of look-alike cells extends one table of names in place where there is a single order to try,
//!   instead of copying it at every step (the copy makes a net of a few hundred arcs take minutes);
//! - what a general processor would read differently (a nested `@id`, a key with a colon, an array that is not one of the
//!   context's lists) is refused by name, as there.

use std::collections::{BTreeMap, HashMap};

use djengine::cid;
use djengine::json::{JsonObject, JsonValue};

/// The `@context` of every net this seals.
pub const CONTEXT: &str = "https://pflow.xyz/schema";
/// The sealing contract implemented here.
pub const SEAL_VERSION: u32 = 2;

const VOCAB: &str = "https://pflow.xyz/schema#";
/// A null a list keeps (contract version 2: a null before a value; trailing ones are dropped).
const NULL_IRI: &str = "https://pflow.xyz/schema#null";
const LISTS: [&str; 6] = ["arcs", "token", "weight", "capacity", "initial", "parents"];
const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
const XSD: &str = "http://www.w3.org/2001/XMLSchema#";

/// One RDF term. A blank node is its number, in the order the document made them.
#[derive(Clone, Debug, PartialEq)]
enum Term {
    Iri(String),
    Blank(usize),
    /// A literal as it is written in N-Quads, quotes and datatype included.
    Literal(String),
}

struct Quad {
    s: usize,
    p: String,
    o: Term,
}

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out
}

fn sha(s: &str) -> String {
    cid::hex(&cid::sha256(s.as_bytes()))
}

/// `%1.15E` with the mantissa's trailing zeros dropped (one digit is kept): the xsd:double json-gold and jsonld.js write.
fn double(f: f64) -> String {
    let s = format!("{f:.15E}");
    let (m, e) = s.split_once('E').unwrap_or((&s, "0"));
    let mut m = m.trim_end_matches('0').to_string();
    if m.ends_with('.') {
        m.push('0');
    }
    format!("{m}E{e}")
}

// ---- the document as quads

#[derive(Default)]
struct Expander {
    quads: Vec<Quad>,
    blanks: usize,
}

impl Expander {
    fn fresh(&mut self) -> usize {
        self.blanks += 1;
        self.blanks - 1
    }

    fn quad(&mut self, s: usize, p: String, o: Term) {
        self.quads.push(Quad { s, p, o });
    }

    fn value(&mut self, v: &JsonValue) -> Result<Term, String> {
        Ok(match v {
            JsonValue::Object(o) => {
                let n = self.fresh();
                self.object(n, o, false)?;
                Term::Blank(n)
            }
            JsonValue::Bool(b) => Term::Literal(format!("\"{b}\"^^<{XSD}boolean>")),
            JsonValue::Number(f) if f.fract() == 0.0 && f.abs() < 9.223_372_036_854_775e18 => Term::Literal(format!("\"{}\"^^<{XSD}integer>", *f as i64)),
            JsonValue::Number(f) => Term::Literal(format!("\"{}\"^^<{XSD}double>", double(*f))),
            JsonValue::String(s) => Term::Literal(format!("\"{}\"", escape(s))),
            JsonValue::Array(_) => return Err("an array where a value is wanted".into()),
            JsonValue::Null => return Err("a null where a value is wanted".into()),
        })
    }

    fn list(&mut self, items: &[JsonValue]) -> Result<Term, String> {
        // trailing nulls go, the others are kept as an IRI of their own
        let n = items.iter().rposition(|x| !matches!(x, JsonValue::Null)).map_or(0, |i| i + 1);
        if n == 0 {
            return Ok(Term::Iri(format!("{RDF}nil")));
        }
        let first = self.blanks;
        self.blanks += n;
        for (i, item) in items[..n].iter().enumerate() {
            let o = if matches!(item, JsonValue::Null) { Term::Iri(NULL_IRI.into()) } else { self.value(item)? };
            self.quad(first + i, format!("{RDF}first"), o);
            let rest = if i + 1 < n { Term::Blank(first + i + 1) } else { Term::Iri(format!("{RDF}nil")) };
            self.quad(first + i, format!("{RDF}rest"), rest);
        }
        Ok(Term::Blank(first))
    }

    fn object(&mut self, subject: usize, o: &JsonObject, top: bool) -> Result<(), String> {
        for (k, v) in o.iter() {
            if matches!(v, JsonValue::Null) {
                continue; // JSON-LD drops a null value
            }
            match k {
                "@id" | "@context" if top => continue,
                "@version" => continue,
                "@type" => {
                    let t = v.as_str().filter(|t| !t.is_empty() && !t.contains(':')).ok_or("an @type that is not a plain name")?;
                    self.quad(subject, format!("{RDF}type"), Term::Iri(format!("{VOCAB}{t}")));
                    continue;
                }
                _ if k.is_empty() || k.starts_with('@') || k.contains(':') => return Err(format!("the key {k:?}, which JSON-LD reads as something else")),
                _ => {}
            }
            let term = if LISTS.contains(&k) {
                match v {
                    JsonValue::Array(a) => self.list(a)?,
                    one => self.list(std::slice::from_ref(one))?,
                }
            } else {
                self.value(v).map_err(|e| format!("{k:?}: {e}"))?
            };
            self.quad(subject, format!("{VOCAB}{k}"), term);
        }
        Ok(())
    }
}

// ---- the canonical names of the blank nodes (URDNA2015)

/// Names handed out in order, first come first served: `prefix0`, `prefix1` ...
#[derive(Clone, Default)]
struct Issuer {
    prefix: &'static str,
    order: Vec<usize>,
    ids: HashMap<usize, usize>,
}

impl Issuer {
    fn new(prefix: &'static str) -> Issuer {
        Issuer { prefix, ..Issuer::default() }
    }
    fn get(&self, n: usize) -> Option<String> {
        self.ids.get(&n).map(|i| format!("_:{}{i}", self.prefix))
    }
    fn issue(&mut self, n: usize) -> String {
        let next = self.order.len();
        let i = *self.ids.entry(n).or_insert(next);
        if i == next {
            self.order.push(n);
        }
        format!("_:{}{i}", self.prefix)
    }
}

struct Canon<'a> {
    quads: &'a [Quad],
    /// The quads each blank node is in.
    of: Vec<Vec<usize>>,
    /// Each blank node's hash by its own quads alone.
    first: Vec<String>,
    names: Issuer,
}

/// Every order of a short list, or an error for a net so symmetric that there are too many.
fn orders(v: &[usize]) -> Result<Vec<Vec<usize>>, String> {
    if v.len() > 8 {
        return Err(format!("{} parts of the net look exactly alike: too many orders to try", v.len()));
    }
    if v.len() < 2 {
        return Ok(vec![v.to_vec()]);
    }
    let mut out = Vec::new();
    for (i, x) in v.iter().enumerate() {
        let mut rest = v.to_vec();
        rest.remove(i);
        for mut o in orders(&rest)? {
            o.insert(0, *x);
            out.push(o);
        }
    }
    Ok(out)
}

impl Canon<'_> {
    fn hash_first(&self, n: usize) -> String {
        let name = |x: usize| if x == n { "_:a" } else { "_:z" };
        let mut lines: Vec<String> = self.of[n].iter().map(|q| self.line(&self.quads[*q], &|x| name(x).to_string())).collect();
        lines.sort();
        sha(&lines.concat())
    }

    fn line(&self, q: &Quad, name: &dyn Fn(usize) -> String) -> String {
        let o = match &q.o {
            Term::Iri(i) => format!("<{i}>"),
            Term::Blank(b) => name(*b),
            Term::Literal(l) => l.clone(),
        };
        format!("{} <{}> {o} .\n", name(q.s), q.p)
    }

    fn hash_related(&self, related: usize, q: &Quad, iss: &Issuer, position: char) -> String {
        let id = self.names.get(related).or_else(|| iss.get(related)).unwrap_or_else(|| self.first[related].clone());
        sha(&format!("{position}<{}>{id}", q.p))
    }

    fn hash_n(&self, n: usize, mut iss: Issuer) -> Result<(String, Issuer), String> {
        let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for qi in &self.of[n] {
            let q = &self.quads[*qi];
            if q.s != n {
                groups.entry(self.hash_related(q.s, q, &iss, 's')).or_default().push(q.s);
            }
            if let Term::Blank(o) = q.o {
                if o != n {
                    groups.entry(self.hash_related(o, q, &iss, 'o')).or_default().push(o);
                }
            }
        }
        let mut data = String::new();
        for (h, mut related) in groups {
            data.push_str(&h);
            related.sort_unstable();
            related.dedup();
            let all = orders(&related)?;
            let single = all.len() == 1;
            let mut best: Option<(String, Issuer)> = None;
            for order in all {
                // one order: nothing to compare with, so the names go on in the table there is
                let mut names = if single { std::mem::take(&mut iss) } else { iss.clone() };
                let mut path = String::new();
                let mut deeper = Vec::new();
                for r in order {
                    if let Some(id) = self.names.get(r).or_else(|| names.get(r)) {
                        path.push_str(&id);
                    } else {
                        path.push_str(&names.issue(r));
                        deeper.push(r);
                    }
                }
                for r in deeper {
                    let (hash, after) = self.hash_n(r, names)?;
                    names = after;
                    path.push_str(&names.get(r).unwrap_or_default());
                    path.push_str(&format!("<{hash}>"));
                }
                if best.as_ref().is_none_or(|(p, _)| path < *p) {
                    best = Some((path, names));
                }
            }
            if let Some((path, names)) = best {
                data.push_str(&path);
                iss = names;
            }
        }
        Ok((sha(&data), iss))
    }
}

fn canonical(quads: &[Quad], blanks: usize) -> Result<String, String> {
    let mut of = vec![Vec::new(); blanks];
    for (i, q) in quads.iter().enumerate() {
        of[q.s].push(i);
        if let Term::Blank(o) = q.o {
            of[o].push(i);
        }
    }
    let mut c = Canon { quads, of, first: Vec::new(), names: Issuer::new("c14n") };
    c.first = (0..blanks).map(|n| c.hash_first(n)).collect();
    let mut by_hash: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (n, h) in c.first.iter().enumerate() {
        by_hash.entry(h).or_default().push(n);
    }
    let groups: Vec<Vec<usize>> = by_hash.into_values().collect();
    for g in groups.iter().filter(|g| g.len() == 1) {
        c.names.issue(g[0]);
    }
    for g in groups.iter().filter(|g| g.len() > 1) {
        let mut results = Vec::new();
        for n in g.iter().filter(|n| !c.names.ids.contains_key(n)) {
            let mut temp = Issuer::new("b");
            temp.issue(*n);
            let (hash, names) = c.hash_n(*n, temp)?;
            results.push((hash, *n, names.order));
        }
        results.sort_by(|a, b| a.0.cmp(&b.0));
        for (_, n, order) in results {
            if !c.names.ids.contains_key(&n) {
                for x in order {
                    c.names.issue(x);
                }
            }
        }
    }
    let name = |x: usize| c.names.get(x).unwrap_or_default();
    let mut lines: Vec<String> = quads.iter().map(|q| c.line(q, &name)).collect();
    lines.sort();
    Ok(lines.concat())
}

/// The canonical N-Quads of a net document: what its CID is the hash of.
pub fn nquads(doc: &JsonValue) -> Result<String, String> {
    let o = doc.as_object().ok_or("a net is a JSON object")?;
    if o.get("@context").and_then(JsonValue::as_str) != Some(CONTEXT) {
        return Err(format!("a net whose @context is not {CONTEXT}"));
    }
    let mut e = Expander::default();
    let root = e.fresh();
    e.object(root, o, true)?;
    canonical(&e.quads, e.blanks)
}

/// The CID of a net document in the editor's JSON-LD, or why it has none here.
pub fn seal(doc: &JsonValue) -> Result<String, String> {
    let n = nquads(doc)?;
    Ok(format!("z{}", cid::encode_base58(&cid::cid_v1_bytes(&cid::sha256(n.as_bytes())))))
}
