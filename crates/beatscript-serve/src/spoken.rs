//! Spoken samples (`sample NAME from say "..."`, docs/beatscript/ext-say.md) are local only: their clips are made by a speech
//! model (Phonon), and beatscript.app neither serves that model nor plays its audio. The language keeps the feature, so a program
//! that speaks still checks, keeps its CID and plays, without the spoken clips.
//!
//! - [`allowed`]: whether this server is somebody's own machine, asked for it. `-local-speech` on the command line (never the
//!   environment), with `-addr` and `-public-url` both on this machine; anything else is refused at the start, so a public deploy
//!   cannot turn it on.
//! - [`note`]: the warning every check of this server gives at the first spoken sample (`/api/check` and every MCP tool that
//!   checks a program). It changes no `ok`, no canonical text and no CID.
//! - [`local_host`]: a request that came to this machine by its own name, checked again on every `/speech/` request.

use std::sync::atomic::{AtomicBool, Ordering};

use djlive::ast::StmtKind;
use djlive::diag::Diagnostic;
use serde_json::Value;

/// The flag's name.
pub const FLAG: &str = "local-speech";
/// What the page asks before it loads anything of the speech model (site/web/js/app.js `localSpeechOn`).
pub const ENABLED: &str = "enabled";

static ON: AtomicBool = AtomicBool::new(false);

/// Spoken samples play on the page this server serves (set once, at the start).
pub fn turn_on() {
    ON.store(true, Ordering::Relaxed);
}

/// The host of a `Host` header, an address or a URL: no scheme, port, path or brackets.
fn host_of(s: &str) -> &str {
    let s = s.split_once("://").map_or(s, |(_, r)| r);
    let s = s.split(['/', '?', '#']).next().unwrap_or("");
    if let Some(r) = s.strip_prefix('[') {
        return r.split(']').next().unwrap_or("");
    }
    s.rsplit_once(':').map_or(s, |(h, _)| h)
}

/// Whether `s` (a `Host` header, an address or a URL) names this machine: localhost, 127.0.0.1 or ::1.
pub fn local_host(s: &str) -> bool {
    let h = host_of(s).to_ascii_lowercase();
    h == "localhost" || h == "127.0.0.1" || h == "::1" || h.ends_with(".localhost")
}

/// `-local-speech` as given, with the address this server listens on and the one it is known by.
pub fn allowed(flag: Option<&str>, addr: &str, public_url: &str) -> Result<bool, String> {
    match flag {
        None | Some("false" | "0" | "no") => return Ok(false),
        Some("true" | "1" | "yes") => {}
        Some(v) => return Err(format!("-{FLAG}: true or false, not {v}")),
    }
    if !local_host(addr) || !local_host(public_url) {
        return Err(format!("-{FLAG} is for a site on your own machine: -addr ({addr}) and -public-url ({public_url}) must both be localhost, for example -addr 127.0.0.1:18098 -public-url http://localhost:18098"));
    }
    Ok(true)
}

/// What an answer with no diagnostics of its own (share, render, listen) says of a program that speaks: the same warning, as text.
pub fn said(text: &str) -> Option<String> {
    let mut v = serde_json::json!({"diagnostics": []});
    note(text, &mut v);
    v["diagnostics"][0]["message"].as_str().map(str::to_string)
}

/// Add the warning to a check report (beatscript-api's JSON) of a program that has spoken samples, at the first of them.
pub fn note(text: &str, report: &mut Value) {
    if ON.load(Ordering::Relaxed) || !text.contains("say") {
        return;
    }
    let text = djlive::lex::normalise_input(text).to_string();
    let parsed = djlive::parse::parse(&text);
    let said: Vec<_> = parsed.program.stmts.iter().filter_map(|s| if let StmtKind::Say(d) = &s.kind { Some((s.span, &d.name.text)) } else { None }).collect();
    let Some((span, _)) = said.first() else { return };
    let names = said.iter().map(|(_, n)| format!("`{n}`")).collect::<Vec<_>>().join(", ");
    let d = Diagnostic::warning(*span, format!("spoken samples are local only: beatscript.app makes no sound for {names} (`from say`), and the rest of the program plays"))
        .help("for a voice that plays everywhere, use the built-in formant voice: deck B: sing \"hands up\" on melody");
    let d: Value = serde_json::from_str(&beatscript_api::diagnostic_json(&d, &text, &beatscript_api::Utf16Index::new(&text)).js_stringified()).unwrap_or(Value::Null);
    let Some(list) = report.get_mut("diagnostics").and_then(Value::as_array_mut) else { return };
    // in its place by line, so a long list that is cut keeps it beside its neighbours
    let at = list.iter().position(|x| x["start"].as_u64() > d["start"].as_u64()).unwrap_or(list.len());
    list.insert(at, d);
    if let Some(n) = report["warnings"].as_u64() {
        report["warnings"] = Value::from(n + 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEAKS: &str = "tempo 140\nsample hands from say \"hands up\" voice=easton\nsection chop 2 bars {\n  deck A: kick x ~ x ~\n  row: clip hands x ~ x x\n}\narrange chop\n";

    #[test]
    fn local_speech_is_off_and_only_this_machine_can_turn_it_on() {
        let (addr, here) = ("127.0.0.1:18098", "http://localhost:18098");
        assert_eq!(allowed(None, addr, here), Ok(false));
        assert_eq!(allowed(Some("false"), "0.0.0.0:80", "https://beatscript.app"), Ok(false));
        assert_eq!(allowed(Some("true"), addr, here), Ok(true));
        assert_eq!(allowed(Some("true"), "[::1]:80", "http://127.0.0.1:18098/"), Ok(true));
        // the deploy's own flags: loopback behind nginx, known by the public name
        assert!(allowed(Some("true"), addr, "https://beatscript.app").is_err());
        assert!(allowed(Some("true"), "0.0.0.0:18098", here).is_err());
        assert!(allowed(Some("true"), "192.168.1.20:18098", here).is_err());
        assert!(allowed(Some("on"), addr, here).is_err());
        for h in ["localhost", "localhost:18098", "127.0.0.1:1", "[::1]:9", "a.localhost"] {
            assert!(local_host(h), "{h}");
        }
        for h in ["beatscript.app", "localhost.example.com", "127.0.0.1.example.com:80", "", "http://beatscript.app/localhost"] {
            assert!(!local_host(h), "{h}");
        }
    }

    /// The warning is at the spoken line and changes nothing else of the answer.
    #[test]
    fn a_check_says_spoken_samples_are_local_only() {
        let raw: Value = serde_json::from_str(&beatscript_api::check_json(SPEAKS)).unwrap();
        assert_eq!(raw["ok"], true, "{raw}");
        let mut v = raw.clone();
        note(SPEAKS, &mut v);
        let d = v["diagnostics"].as_array().unwrap().iter().find(|d| d["message"].as_str().unwrap().contains("local only")).expect("the warning");
        assert_eq!((d["severity"].as_str(), d["line"].as_u64()), (Some("warning"), Some(2)), "{d}");
        assert!(d["message"].as_str().unwrap().contains("`hands`") && d["help"].as_str().unwrap().contains("sing"), "{d}");
        assert_eq!(v["warnings"].as_u64(), raw["warnings"].as_u64().map(|n| n + 1));
        for k in ["ok", "errors", "cid", "canonical"] {
            assert_eq!(v[k], raw[k], "{k}");
        }
        // a program that only sings, or that has the words in a string, is as it was
        for quiet in ["tempo 120\ndeck B: sing \"say it\" on melody\ndeck B: melody a4 ~ c5 ~\n", "tempo 120\ndeck A: kick x ~ x ~\n"] {
            let raw: Value = serde_json::from_str(&beatscript_api::check_json(quiet)).unwrap();
            let mut v = raw.clone();
            note(quiet, &mut v);
            assert_eq!(v, raw);
        }
    }
}
