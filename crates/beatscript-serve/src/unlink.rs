//! `beatscript-serve unlink-accounts`: take linked accounts apart, so that a server from before linking can read `accounts.json`.
//!
//! Linking needs no migration: an account with one key is written as it always was, and the file becomes version 2 with the first
//! link, name or removal. Going back does: a server from before linking refuses a version 2 file, and publishing is closed there.
//! This writes it as version 1. Each key is an account of its own again; the keys of a confirmed account all stay confirmed; the
//! playlists, drafts and marks stay with the key that names the account; tokens, connected apps and phones were always the key's own.
//!
//!   beatscript-serve unlink-accounts --data <dir> [--apply]
//!
//! Without `--apply` it changes nothing and says what it would do. Stop the server first: a running one would write its own copy over
//! this. It reads `BEATSCRIPT_EMAIL_KEYS` and `BEATSCRIPT_EMAIL_MAC_KEY`, as the server does (an address is sealed to its account).
//! The file as it was is kept beside it, as `accounts.json.linked`: put it back to undo this, before anyone changes anything.
//! Running it again finds nothing to do.

use std::path::Path;

use beatscript_serve::accounts::{Accounts, Config, Secrets, FILE};

const USAGE: &str = "usage: beatscript-serve unlink-accounts --data <dir> [--apply]";

pub fn main(args: &[String]) -> i32 {
    let (mut data, mut apply) = (None, false);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--data" | "-data" => data = it.next().cloned(),
            "--apply" => apply = true,
            _ => {
                eprintln!("{USAGE}");
                return 2;
            }
        }
    }
    let Some(data) = data else {
        eprintln!("{USAGE}");
        return 2;
    };
    match run(Path::new(&data), Secrets::from_env(), apply) {
        Ok(m) => {
            println!("{m}");
            0
        }
        Err(e) => {
            eprintln!("beatscript-serve unlink-accounts: {e}");
            1
        }
    }
}

pub fn run(data: &Path, secrets: Result<Secrets, String>, apply: bool) -> Result<String, String> {
    let path = data.join(FILE);
    if !path.exists() {
        return Ok(format!("no {FILE}: nothing to do"));
    }
    let a = Accounts::open(Config { data: data.into(), public_url: String::new(), secrets, mailer: Err("no mail is sent".into()) });
    let n = a.unlink_all(false).map_err(|e| e.message)?;
    if !apply {
        return Ok(format!("{n} linked accounts would be taken apart. Nothing was changed; run it with --apply, the server stopped."));
    }
    // (not over an earlier copy: a second run has nothing linked left to keep)
    let kept = data.join(format!("{FILE}.linked"));
    if n > 0 || !kept.exists() {
        std::fs::copy(&path, &kept).map_err(|e| format!("{}: {e}", kept.display()))?;
    }
    a.unlink_all(true).map_err(|e| e.message)?;
    Ok(format!("{n} linked accounts taken apart. {FILE} as it was is in {FILE}.linked."))
}
