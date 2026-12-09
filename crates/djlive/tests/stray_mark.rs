//! A step's mark (`!`, `^`, `?0.3`) set apart from its step by a space is an error at the mark, saying how to glue it, and in
//! a `let` that an `arrange { }` mutates it is that error, not "`acid` is not a `let` pattern" at the arrange line (the
//! misreading the Qwen bench found: `a1! ^` for `a1!^`).

use djlive::compile::check;
use djlive::diag::{line_col, render_all, Diagnostic};

/// An acid program whose `acid` is `pattern`, mutated by the arrange block.
fn acid_let(pattern: &str) -> String {
    format!("#! beatscript 2\ntempo 128\nkey am\nlet acid = {pattern}\nlet kik = x ~ x ~\nsection drop 4 bars {{\n  deck A: kick kik | bass acid\n}}\narrange {{\n  ~ acid rot 2\n  drop\n}}\n")
}

/// The same pattern written in the part line itself.
fn acid_part(pattern: &str) -> String {
    format!("#! beatscript 2\ntempo 128\nkey am\nsection drop 4 bars {{\n  deck A: kick x ~ x ~ | bass {pattern}\n}}\narrange drop\n")
}

fn errors(src: &str) -> Vec<Diagnostic> {
    check(src).diagnostics.into_iter().filter(Diagnostic::is_error).collect()
}

/// (pattern, the mark as it stands, the message)
const CASES: &[(&str, &str, &str)] = &[
    ("a1! ^ ~ c2 e2", "^", "`^` must touch the step before it: write `a1!^`"),
    ("a1 ! ~ c2 e2", "!", "`!` must touch the step before it: write `a1!`"),
    ("a1 ?0.3 ~ c2 e2", "?0.3", "`?0.3` must touch the step before it: write `a1?0.3`"),
    ("^ a1 ~ c2 e2", "^", "`^` must touch the step before it, and no step comes before it: write it after a step, as `a1^`"),
    ("! a1 ~ c2 e2", "!", "`!` must touch the step before it, and no step comes before it: write it after a step, as `a1!`"),
    ("?0.3 a1 ~ c2 e2", "?0.3", "`?0.3` must touch the step before it, and no step comes before it: write it after a step, as `a1?0.3`"),
    ("a1 ~ ^ c2 e2", "^", "`^` must touch the step before it, and the term before it is a rest (`~`): write it after a step, as `c2^`"),
    ("a1 ~ ! c2 e2", "!", "`!` must touch the step before it, and the term before it is a rest (`~`): write it after a step, as `c2!`"),
    ("a1 ~ ?0.3 c2 e2", "?0.3", "`?0.3` must touch the step before it, and the term before it is a rest (`~`): write it after a step, as `c2?0.3`"),
];

/// The one error is at the mark (its line and column), with the message; nothing at the arrange line.
fn says_at_the_mark(src: &str, pattern: &str, mark: &str, message: &str) {
    let errs = errors(src);
    assert_eq!(errs.len(), 1, "{pattern:?}: one error, at the mark\n{}", render_all(&errs, src));
    let e = &errs[0];
    assert_eq!(e.message, message, "{pattern:?}");
    assert!(e.help.as_deref().is_some_and(|h| h.contains("glued")), "{pattern:?}: {:?}", e.help);
    assert_eq!(e.span.text(src), mark, "{pattern:?}: the span is the mark");
    // the mark's own line and column, on the line it is written on
    let line_text = src.lines().find(|l| l.contains(pattern)).unwrap();
    let line = src.lines().position(|l| l == line_text).unwrap() + 1;
    let col = line_text.find(pattern).unwrap() + pattern.find(mark).unwrap() + 1;
    assert_eq!(line_col(src, e.span.start), (line, col), "{pattern:?}");
    assert!(!errs.iter().any(|d| d.message.contains("is not a `let` pattern")), "{pattern:?}");
}

#[test]
fn a_spaced_mark_in_a_mutated_let_is_said_at_the_mark() {
    for (pattern, mark, message) in CASES {
        says_at_the_mark(&acid_let(pattern), pattern, mark, message);
    }
}

#[test]
fn a_spaced_mark_in_a_part_line_is_said_at_the_mark() {
    for (pattern, mark, message) in CASES {
        says_at_the_mark(&acid_part(pattern), pattern, mark, message);
    }
}

#[test]
fn a_spaced_mark_in_a_let_without_mutations_is_said_at_the_mark() {
    for (pattern, mark, message) in CASES {
        let src = format!("#! beatscript 2\nlet acid = {pattern}\nsection drop 4 bars {{\n  deck A: bass acid\n}}\narrange drop\n");
        says_at_the_mark(&src, pattern, mark, message);
    }
}

#[test]
fn glued_marks_still_read() {
    for pattern in ["a1!^ ~ c2 e2", "a1! ~ c2 e2", "a1?0.3 ~ c2 e2", "a1^ ~ c2 e2", "a1 ~ c2! e2", "a1 ~! c2 e2", "[a1 c2^] ~ e2?30%"] {
        for src in [acid_let(pattern), acid_part(pattern)] {
            let c = check(&src);
            assert!(c.ok(), "{pattern:?}\n{}", render_all(&c.diagnostics, &src));
        }
    }
}

/// A mutation of a pattern that does not read says nothing of its own; a misspelt target still gets its did-you-mean, and the
/// broken pattern its error, earliest first.
#[test]
fn an_unread_pattern_does_not_cascade() {
    let src = acid_let("a1! ^ ~ c2 e2").replace("~ acid rot 2", "~ acid rot 2, acid up 3");
    let errs = errors(&src);
    assert_eq!(errs.len(), 1, "{}", render_all(&errs, &src));
    let src = "#! beatscript 2\nlet acid = a1 c2\nlet hoov = a3 ! c4\nsection drop 4 bars {\n  deck A: bass acid | melody hoov\n}\narrange {\n  ~ acid_z rot 2\n  drop\n}\n";
    let errs = errors(src);
    assert_eq!(errs.len(), 2, "{}", render_all(&errs, src));
    assert_eq!(errs[0].message, "`!` must touch the step before it: write `a3!`");
    assert!(errs[1].message.contains("`acid_z` is not a `let` pattern") && errs[1].help.as_deref() == Some("did you mean `acid`?"), "{errs:?}");
}
