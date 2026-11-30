//! The environment programs are read and checked against: the web's (the control registry, the instrument catalogue and
//! the snippets the page knows), so a block view and the code editor beside it cannot disagree.

use djlive::env::Env;

pub fn env() -> Env<'static> {
    beatscript_api::web_env().env()
}

/// Spans to 1-based line and column.
pub fn line_col(src: &str, at: usize) -> (u32, u32) {
    let (l, c) = djlive::diag::line_col(src, at);
    (l as u32, c as u32)
}

pub fn diags_of(ds: &[djlive::Diagnostic], src: &str) -> crate::api::Diagnostics {
    crate::api::Diagnostics {
        items: ds
            .iter()
            .map(|d| {
                let (line, col) = line_col(src, d.span.start);
                crate::api::Diag { message: d.message.clone(), severity: severity(d.severity), line, col, piece_id: None }
            })
            .collect(),
    }
}

pub fn severity(s: djlive::Severity) -> crate::api::Severity {
    match s {
        djlive::Severity::Error => crate::api::Severity::Error,
        djlive::Severity::Warning => crate::api::Severity::Warning,
        _ => crate::api::Severity::Info,
    }
}

/// The CID of a text: of the canonical text of the program it reads as.
pub fn cid_of(text: &str) -> Option<String> {
    let parsed = djlive::parse::parse_with(text, &env());
    if parsed.diagnostics.iter().any(djlive::Diagnostic::is_error) {
        return None;
    }
    Some(djlive::program_cid(&djlive::print::canonical(&parsed.program)))
}
