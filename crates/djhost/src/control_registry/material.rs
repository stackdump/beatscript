//! What a call of the control language names that is not in the program: a file, a folder, an address, or an item of this
//! machine's library (a loop, a saved track, a kit, a recording). It is the one list of them. BeatScript's `check` asks it of every
//! line of the expanded program (`djlive::assets`), and a program that names any is restricted: it plays here, and it is never
//! stored or published, because nothing says who may give that material away.
//!
//! What is not material: the program's own words (a role, a knob, a lyric), what the engine makes from a seed or a name of its
//! own (`techno:42`, a voice, a kit of the synth), a place the DJ put something (a slot, a cue, a pad), a live input, and a name the
//! call gives to what it makes.
//!
//! The params the noun's schema marks `"asset": true` (a file by its content address) are material too, and stay marked there.
//! Every other param that takes free text is either in [`OUTSIDE`] or in the test's list of those that are not material: a param
//! added to the registry fails the test until somebody has said which it is.

/// One way a call names outside material.
pub struct Material {
    pub noun: &'static str,
    /// The param that names it. "": the verb does by itself (`browse load`, by a place in a search).
    pub param: &'static str,
    /// The verbs it does so for. Empty: every verb.
    pub verbs: &'static [&'static str],
    /// What the value starts with when it names material (`library:` of a vocoder's source). Empty: whatever it is.
    pub when: &'static [&'static str],
}

const fn any(noun: &'static str, param: &'static str) -> Material {
    Material { noun, param, verbs: &[], when: &[] }
}

const fn on(noun: &'static str, param: &'static str, verbs: &'static [&'static str]) -> Material {
    Material { noun, param, verbs, when: &[] }
}

const fn when(noun: &'static str, param: &'static str, when: &'static [&'static str]) -> Material {
    Material { noun, param, verbs: &[], when }
}

/// How a path is written from its root, a home or a folder.
const PATH: &[&str] = &["/", "~", "."];

pub const OUTSIDE: &[Material] = &[
    any("deck", "path"),
    any("lane", "path"),
    any("loops", "id"),
    on("loops", "", &["library_row"]),
    any("clips", "id"),
    any("clips", "replacing"),
    any("clips", "steps"),
    on("clips", "name", &["scene_launch", "scene_rename", "scene_delete"]),
    any("vox", "dir"),
    // (a pad of the folder of vocals this machine has)
    on("vox", "", &["play"]),
    any("kits", "kit"),
    any("kits", "file"),
    any("kits", "clip"),
    any("ace", "sample"),
    any("ace", "request"),
    any("log", "path"),
    any("screenshot", "path"),
    any("track", "id"),
    any("setlist", "id"),
    any("setlist", "source"),
    any("queue", "id"),
    any("btw", "id"),
    // (a program in a string: nothing judges its lines)
    any("btw", "text"),
    any("btw", "path"),
    any("btw", "url"),
    any("vocal", "id"),
    any("vocal", "path"),
    any("render", "path"),
    any("render", "out"),
    any("render", "stems"),
    any("render", "loops_dir"),
    any("post", "in"),
    any("post", "out"),
    on("browse", "", &["load", "audition", "select"]),
    any("browse", "path"),
    any("net", "cid"),
    any("net", "url"),
    any("record", "id"),
    any("analysis", "id"),
    any("analysis", "path"),
    any("mashup", "id"),
    when("mashup", "spec", &["audio:"]),
    when("mashup", "source", &["audio:"]),
    when("vocoder", "modulator", &["library:", "clip:"]),
    when("vocoder", "carrier", &["library:", "clip:"]),
    when("config", "value", PATH),
];

/// What a noun's calls name that is not in the program.
pub fn of(noun: &str) -> impl Iterator<Item = &'static Material> + '_ {
    OUTSIDE.iter().filter(move |m| m.noun == noun)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control_registry::{noun, nouns};
    use djengine::json::JsonValue;

    /// The params that take free text and name nothing outside the program, a noun a line.
    const INSIDE: &[(&str, &[&str])] = &[
        ("audio", &["device", "input"]),
        ("deck", &["genre", "structure", "spec", "label", "op", "role", "stem", "key", "id", "palette"]),
        ("transport", &["deck", "on"]),
        ("mixer", &["master_loudness", "master_limit", "master_auto"]),
        ("fx", &["deck", "param"]),
        ("acid", &["deck", "part"]),
        ("aux", &["strip", "deck"]),
        ("input", &["input"]),
        ("loops", &["pitch", "deck", "source"]),
        ("keys", &["deck"]),
        ("pads", &["notes", "bytes"]),
        ("vox", &["choke"]),
        ("capture", &["input"]),
        ("history", &["strip", "input", "deck"]),
        ("clock", &["pd705_loop_pads"]),
        ("td3", &["note", "slot"]),
        ("kits", &["to", "host", "pad", "name", "loop", "on"]),
        ("midi", &["device", "port", "bytes"]),
        ("bindings", &["device", "name", "group", "preset", "family"]),
        ("target", &["id", "deck"]),
        ("route", &["id", "part", "dest"]),
        ("lane", &["stem"]),
        ("ace", &["else", "crop", "fade", "bars"]),
        ("clips", &["to", "title", "color", "fade", "mode"]),
        ("wander", &["deck", "dimension"]),
        ("autonext", &["deck"]),
        ("trick", &["deck", "source", "quant"]),
        ("moves", &["deck"]),
        ("setlist", &["name", "genres", "transition", "op", "value", "author"]),
        ("track", &["deck", "name", "license", "visibility", "author", "value"]),
        ("btw", &["name", "license", "visibility", "author", "genre", "tags", "sig", "value", "scope", "kind", "do"]),
        ("freeze", &["strip", "input", "knob"]),
        ("vocoder", &["vowel", "osc1_wave", "osc2_wave", "osc3_wave", "sync", "preset", "voice", "name", "notes", "note", "knob"]),
        ("voice", &["deck", "vowel", "net", "genre", "style", "preset", "structure"]),
        ("vocal", &["lyrics", "key", "preset", "name", "license", "visibility", "author", "notes", "value", "deck", "role"]),
        ("render", &["post_chain"]),
        ("post", &["post_chain", "chain"]),
        ("heos", &["zone", "zones", "host"]),
        ("config", &["key"]),
        ("browse", &["query", "pack"]),
        ("describe", &["noun", "search"]),
        ("net", &["deck", "trust", "id"]),
        ("loopsets", &["spec", "genre", "deck", "id", "side"]),
        ("windows", &["window"]),
        ("inserts", &["target", "effect", "param"]),
        ("effects", &["target", "id", "length"]),
        ("wheel", &["preset", "beats", "deck", "ratio", "root", "notes"]),
        ("controllers", &["filter", "port", "mapping", "device"]),
        ("batch", &["commands", "at", "deck", "label", "id"]),
        ("key", &["deck", "profile", "key", "a", "b"]),
        ("analysis", &["target", "input", "snap"]),
        ("mashup", &["name", "label", "key", "slot", "stem", "deck"]),
        ("record", &["name", "kind", "label", "cid", "deck"]),
    ];

    #[test]
    fn every_param_that_takes_free_text_is_said_to_name_outside_material_or_not() {
        let mut unsaid = Vec::new();
        for n in nouns() {
            let schema = n.input_schema();
            let mut params: Vec<(String, bool)> = Vec::new();
            if let Some(props) = schema.get("properties").and_then(JsonValue::as_object) {
                for (k, v) in props.iter().filter(|(k, _)| *k != "action") {
                    let types: Vec<&str> = match v.get("type") {
                        Some(JsonValue::String(t)) => vec![t.as_str()],
                        Some(JsonValue::Array(ts)) => ts.iter().filter_map(JsonValue::as_str).collect(),
                        _ => Vec::new(),
                    };
                    let free = v.get("enum").is_none() && (types.is_empty() || types.iter().any(|t| matches!(*t, "string" | "array" | "any")));
                    if free && v.get("asset").and_then(JsonValue::as_bool) != Some(true) {
                        params.push((k.to_string(), true));
                    }
                }
            }
            for p in n.params.iter().chain(n.actions.iter().flat_map(|a| a.params)) {
                let listed = schema.get("properties").and_then(JsonValue::as_object).is_some_and(|o| o.get(p.name).is_some());
                if !listed && p.ty.split('|').any(|t| matches!(t, "string" | "array" | "any")) {
                    params.push((p.name.to_string(), true));
                }
            }
            params.sort();
            params.dedup();
            let inside: &[&str] = INSIDE.iter().find(|(x, _)| *x == n.name).map_or(&[], |(_, ps)| ps);
            for (p, _) in &params {
                let (out, inn) = (of(n.name).any(|m| m.param == p), inside.contains(&p.as_str()));
                // (a param that is material for some verbs or some values is in OUTSIDE alone: that line says when)
                if out == inn {
                    unsaid.push(format!("{} {p}{}", n.name, if out { " (said twice)" } else { "" }));
                }
            }
            for p in inside {
                assert!(params.iter().any(|(x, _)| x == p), "`{} {p}` is listed and is no free-text param", n.name);
            }
        }
        assert!(unsaid.is_empty(), "say of each, in control_registry/material.rs, whether it names material from outside the program:\n{}", unsaid.join("\n"));
    }

    #[test]
    fn the_list_names_what_the_registry_has() {
        for m in OUTSIDE {
            let n = noun(m.noun).unwrap_or_else(|| panic!("no noun `{}`", m.noun));
            assert_eq!(n.name, m.noun, "the noun's own name, not an alias");
            let known = m.param.is_empty() || n.param_list().iter().any(|(p, _, _)| p == m.param) || n.actions.iter().any(|a| a.params.iter().any(|p| p.name == m.param));
            assert!(known, "`{}` has no param `{}`", m.noun, m.param);
            assert!(!m.param.is_empty() || !m.verbs.is_empty(), "a noun is not material whole");
            for v in m.verbs {
                assert!(n.action(v).is_some(), "`{}` has no verb `{v}`", m.noun);
            }
        }
    }
}
