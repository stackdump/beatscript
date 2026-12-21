//! The timeline view (djlive::view, docs/BEATSCRIPT.md "The timeline view") as a host builds it, so the same text gives the same
//! bytes in every host that draws it:
//!
//! - [`view`]: with the seeded generator installed (djlive::gen), so a `gen@` call draws the program the generator makes for it,
//!   and nothing else to look names up in, so a booth's own calls check. **The booth calls this** (boothcore, by git rev).
//! - [`view_known`]: also with the programs the host was told by CID (known.rs), as the page's `check` resolves an `import` or a
//!   `use` of a stored program: the page draws what its check accepts (djweb `beatscript_timeline_view`). For a program that
//!   names no stored program its bytes are [`view`]'s; one that does has no view in a host that knows no programs (the booth).
//!
//! The generator is the same seeded one every check here makes (web_env installs it): deterministic, so a `gen@` program's view
//! is a function of its CID too.

use djlive::env::Env;
use djlive::view::{View, ViewError};
use djlive::Compiled;

static KNOWN: crate::known::Known = crate::known::Known;

/// What a page checks a program's references against: the programs it was told (known.rs), nothing else. No registry, as
/// [`djlive::view::view`] has none.
pub fn known_env() -> Env<'static> {
    Env { snippets: Some(&KNOWN), ..Env::none() }
}

/// The view of a program as the booth builds it: djlive::view with the seeded generator installed.
pub fn view(text: &str) -> Result<View, ViewError> {
    crate::generate::install();
    djlive::view::view(text)
}

/// The view of a program as beatscript.app builds it: [`view`], and an `import` or a `use` of a stored program resolves from
/// the programs the host knows (known.rs).
pub fn view_known(text: &str) -> Result<View, ViewError> {
    checked_known(text).map(|c| djlive::view::of(&c))
}

/// The program [`view_known`] draws (djlive::view::checked: its canonical text, checked), for a host that asks more of it than
/// the view (the page's Timeline: the second a bar starts at, through its tempo map).
pub fn checked_known(text: &str) -> Result<Compiled, ViewError> {
    crate::generate::install();
    djlive::view::checked(text, &known_env())
}
