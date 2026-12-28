//! Licence states at share time (Matt's policy of Dec 9; the lineage module's `ns:LicenseState`, `ns:effectiveLicense`).
//!
//! Every program has an **effective licence state**: the worst among its own and all its ancestors', ranked cc0 < licensed <
//! nfd = unknown (djlive::tree::LicenseState). This module works it out on the server, from the lineage the server itself
//! stored (each stored program's `meta.lineage`, which the gate read from the text it admitted, and `meta.forked_from`),
//! never from what a client says of it:
//!
//! - an **audio parent** (`#! from: sha256:… license=…`) is what its `license=` record says, and **unknown** with none: audio is
//!   not kept here, so the line is its only record. ACE input audio is such a parent (policy (b));
//! - a **program** (a `from:` parent, a `root:` program or the meta's `forked_from`) is walked: an example is cc0, a stored
//!   program is its own record (its stored licence: CC0-1.0 is cc0, any other licence is licensed under it) and then its own
//!   ancestors, and a program this server does not have is **unknown** (policy (a)). A `license=` written on a program parent
//!   can only make it stricter, never better;
//! - an **ACE-prompt root** is the person's own words: cc0;
//! - `#! distribution: none` makes the program nfd.
//!
//! Policy (c): licences are checked at share time only, here, on the server. A program whose effective state is nfd or
//! unknown is not shared ([`share_refusal`]: every write of the store goes through `gate::admit` and `gate::write_program`,
//! which ask it), and one that says `#! distribution: none` is not either. Private work is never checked here: the checker
//! only notes it (djlive::tree::license_notes).
//!
//! Publishing (the open data: sitemap, feeds and the dump, `opendata.rs`) is **cc0-only** for now: [`publishable`] refuses
//! licensed as well as nfd and unknown. [`PUBLISH_ALLOWS_LICENSED`] is the one switch that lets licensed through later.

use std::collections::{HashSet, VecDeque};
use std::path::Path;

use djlive::tree::LicenseState;
use serde_json::{json, Value};

use super::origins::Origins;

/// Whether a publish path takes a program whose effective state is licensed. Publishing is cc0-only for now (Matt, Dec 9):
/// licensed may be allowed later, by turning this on and nothing else.
pub const PUBLISH_ALLOWS_LICENSED: bool = false;

/// The most programs one walk reads: an ancestry longer than this is unknown past it (a store is append-only and content
/// addressed, so a real tree is never near it).
pub const MAX_WALK: usize = 512;

/// A program's effective licence state, and how it came to be that.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Effective {
    pub state: LicenseState,
    /// The node whose own state is the effective one, when that is worse than cc0: a program's CID, audio's `sha256:`, or
    /// `"distribution"` (the program's own `#! distribution: none`). The nearest, when several are as bad. None for cc0.
    pub set_by: Option<String>,
    /// Why, in one line for people.
    pub why: String,
    /// The licence ids recorded on licensed ancestors (an SPDX id, a stored program's licence, or `licensed` where no id was
    /// given), each once, in the order the walk met them.
    pub licences: Vec<String>,
}

impl Effective {
    fn cc0() -> Effective {
        Effective { state: LicenseState::Cc0, set_by: None, why: "every ancestor is cc0".into(), licences: Vec::new() }
    }

    /// Whether the program may be shared at all (cc0 or licensed).
    pub fn may_share(&self) -> bool {
        self.state.may_share()
    }

    /// `{state, set_by, why, licences, may_share, may_publish}`.
    pub fn to_json(&self) -> Value {
        json!({
            "state": self.state.id(),
            "set_by": self.set_by,
            "why": self.why,
            "licences": self.licences,
            "may_share": self.may_share(),
            "may_publish": publishable(self.state),
        })
    }

    fn take(&mut self, s: LicenseState, who: &str, why: String) {
        let w = self.state.worse(s);
        if w != self.state {
            self.state = w;
            self.set_by = Some(who.to_string());
            self.why = why;
        }
    }

    fn licensed(&mut self, id: &str) {
        if !self.licences.iter().any(|l| l == id) {
            self.licences.push(id.to_string());
        }
    }
}

/// What the walk finds for a program's CID.
#[derive(Clone, Debug)]
pub enum Found {
    /// One of the server's examples: CC0, and its own header lines are its lineage.
    Example(Origins),
    /// A stored program: its lineage, its `forked_from`, its stored licence.
    Stored { origins: Origins, forked_from: String, license: String },
    /// Not here: its licence is unknown.
    Missing,
    /// Not looked up (the text-only verdict, before the store is asked): nothing said of it.
    Deferred,
}

/// The effective state of a program whose own lineage is `own` (and `forked_from`, "" for none), every program it names looked
/// up with `look`. Breadth first, so the node that sets the state is the nearest one.
pub fn effective(own: &Origins, forked_from: &str, look: &dyn Fn(&str) -> Found) -> Effective {
    let mut e = Effective::cc0();
    if own.no_distribution {
        e.take(LicenseState::Nfd, "distribution", "it says `#! distribution: none`".into());
    }
    let mut queue: VecDeque<String> = VecDeque::new();
    visit(own, forked_from, &mut e, &mut queue);
    walk(&mut e, queue, look);
    e
}

/// The effective state of the program `cid` itself, with its own record (a stored program's licence, its `#! distribution:`
/// line) as well as its ancestors': what a publish path asks of a stored program. None when `look` does not find it.
pub fn of_program(cid: &str, look: &dyn Fn(&str) -> Found) -> Option<Effective> {
    if matches!(look(cid), Found::Missing | Found::Deferred) {
        return None;
    }
    let mut e = Effective::cc0();
    walk(&mut e, VecDeque::from([cid.to_string()]), look);
    Some(e)
}

fn walk(e: &mut Effective, mut queue: VecDeque<String>, look: &dyn Fn(&str) -> Found) {
    let mut seen: HashSet<String> = HashSet::new();
    while let Some(cid) = queue.pop_front() {
        if !seen.insert(cid.clone()) {
            continue;
        }
        if seen.len() > MAX_WALK {
            e.take(LicenseState::Unknown, &cid, format!("its ancestry is longer than {MAX_WALK} programs, so {} past it is unknown", super::short_cid(&cid)));
            break;
        }
        match look(&cid) {
            Found::Deferred => {}
            Found::Missing => e.take(LicenseState::Unknown, &cid, format!("{} is not stored on beatscript.app", super::short_cid(&cid))),
            Found::Example(o) => visit(&o, "", e, &mut queue),
            Found::Stored { origins, forked_from, license } => {
                let lic = license.trim();
                if !(lic.is_empty() || lic == "CC0-1.0") {
                    e.licensed(lic);
                    e.take(LicenseState::Licensed, &cid, format!("{} is stored under {lic}", super::short_cid(&cid)));
                }
                if origins.no_distribution {
                    e.take(LicenseState::Nfd, &cid, format!("{} says `#! distribution: none`", super::short_cid(&cid)));
                }
                visit(&origins, &forked_from, e, &mut queue);
            }
        }
    }
}

/// One node's own records into `e`, and the programs it names onto `queue`.
fn visit(o: &Origins, forked_from: &str, e: &mut Effective, queue: &mut VecDeque<String>) {
    for p in &o.parents {
        let rec = p.license_record();
        if let Some(r) = &rec {
            if r.state == LicenseState::Licensed {
                e.licensed(&r.value());
            }
            e.take(r.state, &p.id, format!("{} says license={}", super::short_cid(&p.id), r.value()));
        } else if p.is_audio() {
            e.take(LicenseState::Unknown, &p.id, format!("the audio {} has no licence record (license=)", super::short_cid(&p.id)));
        }
        if !p.is_audio() {
            queue.push_back(p.id.clone());
        }
    }
    for r in o.roots.iter().filter(|r| r.ace.is_none()) {
        queue.push_back(r.id.clone());
    }
    if super::is_cid(forked_from) {
        queue.push_back(forked_from.to_string());
    }
}

/// What the text alone says (no program looked up): the verdict the gate can give before it asks the store.
pub fn of_text(o: &Origins) -> Effective {
    effective(o, "", &|_| Found::Deferred)
}

/// The store's own record of program `cid`, read from `<dir>/<cid>.json` (the file must be the program it names and public), or an
/// example (`is_example`).
pub fn find_in(dir: &Path, cid: &str, example: Option<Origins>) -> Found {
    if let Some(o) = example {
        return Found::Example(o);
    }
    if !super::is_cid(cid) {
        return Found::Missing;
    }
    let Ok(b) = std::fs::read(dir.join(format!("{cid}.json"))) else { return Found::Missing };
    let Ok(v) = serde_json::from_slice::<Value>(&b) else { return Found::Missing };
    let text = v["text"].as_str().unwrap_or("");
    if v["cid"].as_str() != Some(cid) || text.is_empty() || crate::gate::declares_not_public(text) {
        return Found::Missing;
    }
    let m = &v["meta"];
    let s = |k: &str| m.get(k).and_then(Value::as_str).unwrap_or("").trim().to_string();
    let vis = s("visibility");
    if !(vis.is_empty() || vis.eq_ignore_ascii_case("public")) {
        return Found::Missing;
    }
    let mut origins = Origins::of_meta(&m["lineage"]);
    if origins.is_empty() {
        if let Some(f) = v.get("formatted").and_then(Value::as_str) {
            origins = Origins::of_text(f);
        }
    }
    origins.roots.retain(|r| r.id != cid);
    origins.parents.retain(|p| p.id != cid);
    let ff = s("forked_from");
    Found::Stored { origins, forked_from: if ff == cid { String::new() } else { ff }, license: s("license") }
}

/// The lookup of the store at `dir`, with the examples of the process's lineage index (when one is installed).
pub fn store_lookup(dir: &Path) -> impl Fn(&str) -> Found + '_ {
    let ix = super::installed();
    move |cid: &str| find_in(dir, cid, ix.as_ref().and_then(|l| l.example_origins(cid)))
}

/// Why a program in this state may not be shared, or None when it may. The message says what to do.
pub fn share_refusal(e: &Effective) -> Option<String> {
    if e.may_share() {
        return None;
    }
    let what = if e.set_by.as_deref() == Some("distribution") {
        "it says `#! distribution: none`, so it is not for distribution".to_string()
    } else {
        let tail = if e.state == LicenseState::Unknown { " (unknown counts as not for distribution)" } else { "" };
        format!("its effective licence is {}: {}{tail}", e.state.label(), e.why)
    };
    Some(format!(
        "beatscript.app does not share this program: {what}. It still plays on your own devices. To share it, record each audio parent's licence on its `#! from:` line (license=cc0, licensed or its SPDX id) and share the programs it grew from first; a program grown from nfd material carries `#! distribution: none` and stays private"
    ))
}

/// Whether a publish path (the open data) takes a program in this state: cc0, and licensed only when
/// [`PUBLISH_ALLOWS_LICENSED`] is on.
pub fn publishable(state: LicenseState) -> bool {
    match state {
        LicenseState::Cc0 => true,
        LicenseState::Licensed => PUBLISH_ALLOWS_LICENSED,
        LicenseState::Nfd | LicenseState::Unknown => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gate;

    const P: &str = "z4EBG9j9np3XWihrjc8J6Pm3UaJtbMRqxCyT5QtXK87KVFexdQh";
    const Q: &str = "z4EBG9jBATRr9XWGL7beKXF7dm5Je1rPzaSymt6pvg12kd1nqHf";
    const OK: &str = "#! beatscript 2\ntempo 120\ndeck A: kick x ~ x ~\n";

    fn sha(c: char) -> String {
        format!("sha256:{}", c.to_string().repeat(64))
    }

    fn text_state(headers: &str) -> Effective {
        of_text(&Origins::of_text(&format!("{headers}{OK}")))
    }

    /// A store file for `cid` written as data (the walk reads files; it does not hash them).
    fn file(dir: &Path, cid: &str, meta: Value) {
        std::fs::write(dir.join(format!("{cid}.json")), json!({"cid": cid, "text": OK, "meta": meta}).to_string()).unwrap();
    }

    fn walk_of(dir: &Path, headers: &str) -> Effective {
        effective(&Origins::of_text(&format!("{headers}{OK}")), "", &|c: &str| find_in(dir, c, None))
    }

    #[test]
    fn every_state_of_an_audio_parent() {
        use LicenseState::*;
        for (rec, state) in [("cc0", Cc0), ("CC0-1.0", Cc0), ("licensed", Licensed), ("CC-BY-4.0", Licensed), ("nfd", Nfd), ("NONE", Nfd), ("unknown", Unknown), ("NOASSERTION", Unknown)] {
            let e = text_state(&format!("#! from: {} kind=take license={rec}\n", sha('a')));
            assert_eq!(e.state, state, "{rec}");
            assert_eq!(e.set_by, if state == Cc0 { None } else { Some(sha('a')) }, "{rec}");
        }
        // no record: unknown, said so
        let e = text_state(&format!("#! from: {} kind=take\n", sha('a')));
        assert_eq!(e.state, Unknown);
        assert!(e.why.contains("no licence record"), "{}", e.why);
        // the licence ids of licensed ancestors, each once
        let e = text_state(&format!("#! from: {} kind=take license=CC-BY-4.0\n#! from: {} kind=split license=CC-BY-4.0\n#! from: {} kind=take license=licensed\n", sha('a'), sha('b'), sha('c')));
        assert_eq!((e.state, e.licences.clone()), (Licensed, vec!["CC-BY-4.0".to_string(), "licensed".to_string()]));
        // an ACE-prompt root is cc0; the line is nfd
        assert_eq!(text_state("#! root: ace prompt=\"warm rhodes\" seed=3\n").state, Cc0);
        assert_eq!(text_state("#! distribution: none\n").set_by.as_deref(), Some("distribution"));
    }

    #[test]
    fn the_worst_and_nearest_ancestor_sets_it() {
        let d = tempfile::tempdir().unwrap();
        // Q: stored, grown from licensed audio; P: stored, grown from Q
        file(d.path(), Q, json!({"license": "CC0-1.0", "lineage": {"roots": [], "from": [{"id": sha('a'), "kind": "take", "contributes": [], "license": "CC-BY-SA-4.0"}]}}));
        file(d.path(), P, json!({"license": "CC0-1.0", "lineage": {"roots": [], "from": [{"id": Q, "kind": "fork", "contributes": []}]}}));
        let e = walk_of(d.path(), &format!("#! from: {P} kind=fork\n"));
        assert_eq!((e.state, e.set_by.as_deref(), e.licences.clone()), (LicenseState::Licensed, Some(sha('a').as_str()), vec!["CC-BY-SA-4.0".to_string()]), "inherited two generations down");
        // a parent this server does not have: unknown, whichever else is licensed
        let z = "z4EBG9jCXhR8sXzrqXeyyqFsnSwiLFrxQ54eKDSRYLUcomN1pVB";
        let e = walk_of(d.path(), &format!("#! from: {P} kind=fork\n#! from: {z} kind=graft\n"));
        assert_eq!((e.state, e.set_by.as_deref()), (LicenseState::Unknown, Some(z)));
        assert!(e.why.contains("not stored"), "{}", e.why);
        // unknown further up: the grandparent is missing
        file(d.path(), Q, json!({"license": "CC0-1.0", "lineage": {"roots": [{"origin": "beatscript", "id": z}], "from": []}}));
        let e = walk_of(d.path(), &format!("#! from: {P} kind=fork\n"));
        assert_eq!((e.state, e.set_by.as_deref()), (LicenseState::Unknown, Some(z)), "a root program is an ancestor too");
        // nfd beats unknown, wherever it is; the nearer of two as bad sets it
        let e = walk_of(d.path(), &format!("#! from: {P} kind=fork\n#! from: {} kind=take license=nfd\n", sha('d')));
        assert_eq!((e.state, e.set_by.as_deref()), (LicenseState::Nfd, Some(sha('d').as_str())));
        // the stored licence of an ancestor is its record; forked_from is an ancestor
        file(d.path(), Q, json!({"license": "CC-BY-4.0"}));
        let e = effective(&Origins::default(), Q, &|c: &str| find_in(d.path(), c, None));
        assert_eq!((e.state, e.licences.clone()), (LicenseState::Licensed, vec!["CC-BY-4.0".to_string()]));
        // a claim on a program parent never makes it better
        let e = walk_of(d.path(), &format!("#! from: {Q} kind=fork license=cc0\n"));
        assert_eq!(e.state, LicenseState::Licensed);
        // an example is cc0, and its own lineage counts
        let ex = Origins::of_text(&format!("#! from: {} kind=take license=cc0\n{OK}", sha('e')));
        let e = effective(&Origins::of_text(&format!("#! from: {z} kind=fork\n{OK}")), "", &|c: &str| find_in(d.path(), c, (c == z).then(|| ex.clone())));
        assert_eq!(e.state, LicenseState::Cc0);
        // a private or tampered file is not found: unknown
        std::fs::write(d.path().join(format!("{P}.json")), json!({"cid": Q, "text": OK, "meta": {}}).to_string()).unwrap();
        assert!(matches!(find_in(d.path(), P, None), Found::Missing));
        file(d.path(), P, json!({"visibility": "private"}));
        assert!(matches!(find_in(d.path(), P, None), Found::Missing));
    }

    #[test]
    fn a_cycle_in_stored_data_ends() {
        let d = tempfile::tempdir().unwrap();
        file(d.path(), P, json!({"forked_from": Q}));
        file(d.path(), Q, json!({"forked_from": P}));
        assert_eq!(walk_of(d.path(), &format!("#! from: {P} kind=fork\n")).state, LicenseState::Cc0);
    }

    #[test]
    fn share_refuses_nfd_and_unknown_and_publish_is_cc0_only() {
        let st = |h: &str| text_state(h);
        assert_eq!(share_refusal(&st("")), None);
        assert_eq!(share_refusal(&st(&format!("#! from: {} kind=take license=CC-BY-4.0\n", sha('a')))), None, "licensed may be shared");
        let m = share_refusal(&st(&format!("#! from: {} kind=take license=nfd\n", sha('a')))).unwrap();
        assert!(m.contains("does not share") && m.contains("nfd"), "{m}");
        assert!(share_refusal(&st(&format!("#! from: {} kind=take\n", sha('a')))).unwrap().contains("unknown"));
        assert!(share_refusal(&st("#! distribution: none\n")).unwrap().contains("#! distribution: none"));
        // publishing: cc0 only, the one switch off
        assert!(!PUBLISH_ALLOWS_LICENSED);
        assert!(publishable(LicenseState::Cc0));
        for s in [LicenseState::Licensed, LicenseState::Nfd, LicenseState::Unknown] {
            assert!(!publishable(s), "{s:?}");
        }
        let j = st(&format!("#! from: {} kind=take license=CC-BY-4.0\n", sha('a'))).to_json();
        assert_eq!((j["state"].as_str(), j["may_share"].as_bool(), j["may_publish"].as_bool()), (Some("licensed"), Some(true), Some(false)));
    }

    /// The gate, at share time: the text's half in admit, the store's in write_program.
    #[test]
    fn the_gate_refuses_at_share_time() {
        let code = |t: &str| gate::admit(t, "", "").err().map(|r| r.code);
        assert_eq!(code(&format!("#! distribution: none\n{OK}")), Some(gate::NOT_FOR_DISTRIBUTION));
        assert_eq!(code(&format!("#! from: {} kind=take license=nfd\n{OK}", sha('a'))), Some(gate::NOT_FOR_DISTRIBUTION));
        assert_eq!(code(&format!("#! from: {} kind=take\n{OK}", sha('a'))), Some(gate::NOT_FOR_DISTRIBUTION), "no record: unknown");
        assert_eq!(code(&format!("#! from: {} kind=take license=unknown\n{OK}", sha('a'))), Some(gate::NOT_FOR_DISTRIBUTION));
        assert_eq!(code(&format!("#! from: {} kind=take license=cc0\n{OK}", sha('a'))), None);
        assert_eq!(code(&format!("#! from: {} kind=take license=CC-BY-4.0\n{OK}", sha('a'))), None);
        let r = gate::admit(&format!("#! from: {} kind=take license=nfd\n{OK}", sha('a')), "", "").unwrap_err();
        assert_eq!(r.status, 422);
        // the store's half: a program parent this store does not have is unknown, until it is stored
        let d = tempfile::tempdir().unwrap();
        let parent = gate::admit("#! beatscript 2\ntempo 121\ndeck A: kick x ~ x ~\n", "", "").unwrap();
        let child = gate::admit(&format!("#! from: {} kind=fork\n{OK}", parent.cid()), "", "").unwrap();
        let e = gate::write_program(&crate::accounts::Publisher::operator(), d.path(), &child, json!({}), |v| v.to_string()).unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::PermissionDenied);
        let r = gate::refusal_in(&e).expect("a refusal, not a failure");
        assert_eq!((r.status, r.code), (422, gate::NOT_FOR_DISTRIBUTION));
        assert!(r.message.contains("not stored on beatscript.app"), "{}", r.message);
        assert!(!d.path().join(format!("{}.json", child.cid())).exists());
        gate::write_program(&crate::accounts::Publisher::operator(), d.path(), &parent, json!({}), |v| v.to_string()).unwrap();
        assert!(gate::write_program(&crate::accounts::Publisher::operator(), d.path(), &child, json!({}), |v| v.to_string()).unwrap().is_some());
        // the meta's forked_from can only add an ancestor: one not here refuses
        let other = gate::admit("#! beatscript 2\ntempo 122\ndeck A: kick x ~ x ~\n", "", "").unwrap();
        let e = gate::write_program(&crate::accounts::Publisher::operator(), d.path(), &other, json!({"forked_from": P}), |v| v.to_string()).unwrap_err();
        assert_eq!(gate::refusal_in(&e).map(|r| r.code), Some(gate::NOT_FOR_DISTRIBUTION));
        // the stored lineage keeps the records, and the index reads them back
        let lic = gate::admit(&format!("#! from: {} kind=take license=CC-BY-4.0\n#! beatscript 2\ntempo 123\ndeck A: kick x ~ x ~\n", sha('b')), "", "");
        let lic = lic.unwrap_or_else(|_| gate::admit(&format!("#! beatscript 2\n#! from: {} kind=take license=CC-BY-4.0\ntempo 123\ndeck A: kick x ~ x ~\n", sha('b')), "", "").unwrap());
        gate::write_program(&crate::accounts::Publisher::operator(), d.path(), &lic, json!({}), |v| v.to_string()).unwrap();
        let ix = crate::lineage::Lineage::new(d.path(), Vec::new());
        let e = ix.effective_licence(lic.cid()).unwrap();
        assert_eq!((e.state, e.licences.clone()), (LicenseState::Licensed, vec!["CC-BY-4.0".to_string()]));
        assert_eq!(ix.effective_licence(child.cid()).unwrap().state, LicenseState::Cc0);
        assert_eq!(ix.effective_licence(P), None, "not stored, not an example");
    }
}
