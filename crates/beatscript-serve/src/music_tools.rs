//! Two read-only MCP tools, no account: `lineage` (a program's family tree: the same JSON-LD document
//! `/p/<cid>/tree.jsonld` serves, from beatscript_serve::lineage) and `genre_template` (a starting program for a genre, from the
//! ontology's conventions in beatscript_serve::genres).

use serde_json::Value;

use crate::compose::Fail;

/// The tool's description (`p` is the site's origin).
pub fn description(p: &str) -> String {
    format!(
        "A stored program's family tree: its ancestors, its siblings, every generation of its forks, and what changed in the music from each parent to its fork. Use it to see where a program came from or what was made from it.\n\n\
It answers the JSON-LD document {p}/p/<CID>/tree.jsonld serves (the same tree to browse is {p}/p/<CID>/tree), with each program's name, licence, tempo, key and credits, and the roots, crosses and varieties its header lines name. Only public programs appear; a chain that passes through a private one stops there. Read-only, no sign-in. The fields: {p}/docs/mcp#lineage."
    )
}

/// The tree of `cid_or_link`, or a 404 that does not say whether a private program has that CID.
pub fn call(l: &beatscript_serve::lineage::Lineage, public: &str, cid_or_link: &str) -> Result<Value, Fail> {
    let arg = cid_or_link.trim();
    if arg.is_empty() {
        return Err(Fail::new(400, "bad_request", "argument \"cid\" is empty: give a program's CID"));
    }
    let Some(cid) = crate::mcp::tools::bare_cid(arg) else {
        return Err(Fail::new(400, "bad_request", "argument \"cid\" is not a CID (it starts with z) or a /p/<CID> link"));
    };
    match l.tree(&cid) {
        Some(t) => Ok(t.json_ld(public)),
        None => Err(Fail::new(404, "not_found", format!("no public program with CID {cid} is stored here or among the examples"))),
    }
}

/// The MCP `genre_template` tool's description.
pub fn genre_template_description() -> String {
    "A starting program for a genre, as text to edit, built by fixed rules from the BeatScript ontology's data for it: tempo, key, swing, drum rhythms, voices, a chord progression and the family's song sections. Use it to begin a track; generate gives a finished one.\n\n\
With phrase (a phrasebook id or any words) the melody part sings it. With form (quodlibet, passacaglia, canon, rondo, fugue, theme-and-variations or cross) the program is that classical form at the genre's tempo, with roles binding its parts to sources. With theme a public-domain theme goes in, moved to the genre's key.\n\n\
Answers text (it passes check), cid, seconds and genre, and with a phrase, form or theme what each one is. Read-only: nothing is stored, no sign-in. The answer and the roles: https://beatscript.app/docs/mcp#genre-template. The forms: https://beatscript.app/docs/forms.md.".to_string()
}
