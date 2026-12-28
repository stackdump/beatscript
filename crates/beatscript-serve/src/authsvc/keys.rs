//! The keys of an account, over HTTP: `/api/auth/keys` and `/api/auth/link` (`beatscript_serve::accounts::keys` has the rules).
//!
//! All of it is for the site's own page and the session cookie: a pasted token, a connected app or a phone cannot link, name or remove
//! a key.
//!
//! | route | who | what |
//! |---|---|---|
//! | `GET /api/auth/keys` | any key | the account's keys: name, added, last used, what each has |
//! | `POST /api/auth/keys/rename` `{key, label}` | any key | name one |
//! | `POST /api/auth/keys/remove` `{key}` | any key | remove one: `last_key` for the only one |
//! | `POST /api/auth/link` | the first key | a code: a link and its QR code, 10 minutes, one use |
//! | `GET /api/auth/link` | the first key | waiting, or what the other key agreed to |
//! | `DELETE /api/auth/link` | the first key | call it off |
//! | `POST /api/auth/link/open` `{code}` | the other key | what would move |
//! | `POST /api/auth/link/accept` `{code, seen}` | the other key | agree to it |
//! | `POST /api/auth/link/approve` `{seen}` | the first key | approve it: one account from here on |

use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

use axum::extract::Request;
use axum::http::Method;
use base64::Engine;
use serde_json::{json, Value};

use beatscript_serve::accounts::keys::{Address, Counts, Preview, MAX_KEYS};
use beatscript_serve::accounts::Refusal;

use super::{ip_of, one_field, read_upto, rfc3339, AuthSvc, Reply, User, LOGIN_MAX_BODY};
use crate::hub::qr;
use crate::{ApiError, AppState};

/// The page a linking code opens, the code in its fragment (so no request and no log carries it).
pub const PAGE: &str = "/link-key";

fn at(t: i64) -> String {
    rfc3339(UNIX_EPOCH + Duration::from_secs(t.max(0) as u64))
}

fn refused(e: Refusal) -> Reply {
    Reply::Raw(ApiError::from(e).response())
}

/// `ApiError` of the stores as a refusal the accounts pass on.
fn moving(app: &AppState, from: &str, to: &str) -> Result<Counts, Refusal> {
    let p = app.playlists.get().ok_or_else(|| Refusal::unavailable("playlists are not open on this server, so keys cannot be linked"))?;
    p.moving(from, to).map_err(|e| Refusal { status: e.status, code: if e.code == "too_much" { "too_much" } else { "unavailable" }, message: e.message, retry_after: 0, confirm_url: None })
}

fn preview_json(p: &Preview) -> Value {
    json!({
        "seen": p.digest(), "starter": p.starter, "joiner": p.joiner, "account_keys": p.to_keys, "joining_keys": p.from_keys, "confirmed": p.confirmed,
        "address": match p.address { Address::None => "none", Address::Stays => "stays", Address::Moves => "moves" },
        "moves": {"playlists": p.counts.playlists, "drafts": p.counts.drafts, "marks": p.counts.marks},
    })
}

fn keys_json(a: &AuthSvc, app: &AppState, u: &User) -> Value {
    let tokens = a.load_tokens().unwrap_or_default();
    let list: Vec<Value> = app.accounts.keys(&u.account).iter().map(|k| {
        json!({
            "id": k.id, "label": k.key.label, "current": k.id == u.id,
            "added": (k.key.added > 0).then(|| at(k.key.added)), "last_used": (k.key.used > 0).then(|| at(k.key.used * 86_400)[..10].to_string()),
            "tokens": tokens.iter().filter(|t| t.user == k.id).count(),
            "apps": crate::oauth::get().map_or(0, |o| o.list(std::slice::from_ref(&k.id)).len()),
            "phones": app.hub.get().map_or(0, |h| h.phones_of(&k.id)),
        })
    }).collect();
    json!({"keys": list, "max": MAX_KEYS})
}

fn start(a: &AuthSvc, app: &AppState, u: &User) -> Reply {
    let (code, expires) = match app.accounts.link_start(&u.id) {
        Ok(x) => x,
        Err(e) => return refused(e),
    };
    let url = format!("{}{PAGE}#{code}", a.public_url.trim_end_matches('/'));
    let png = match qr::encode_png(&url, qr::Level::Medium, 320) {
        Ok(p) => p,
        Err(e) => return Reply::err(500, "internal", format!("could not draw the QR code: {e}")),
    };
    Reply::json(json!({"code": code, "url": url, "expires": at(expires), "qr": format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png))}))
}

/// Run on a blocking thread: these read and write files.
async fn blocking(f: impl FnOnce() -> Reply + Send + 'static) -> Reply {
    tokio::task::spawn_blocking(f).await.unwrap_or_else(|_| Reply::err(500, "internal", "it did not finish; look at your keys before trying again"))
}

/// Err: no such route (the request, for the static site's answer).
pub async fn serve(a: &Arc<AuthSvc>, app: &AppState, req: Request) -> Result<Reply, Request> {
    let route = (req.method().clone(), req.uri().path().trim_start_matches("/api/auth/").to_string());
    let route = match (route.0, route.1.as_str()) {
        (Method::GET, "keys") => "list",
        (Method::POST, "keys/rename") => "rename",
        (Method::POST, "keys/remove") => "remove",
        (Method::POST, "link") => "start",
        (Method::GET, "link") => "view",
        (Method::DELETE, "link") => "cancel",
        (Method::POST, "link/open") => "open",
        (Method::POST, "link/accept") => "accept",
        (Method::POST, "link/approve") => "approve",
        _ => return Err(req),
    };
    let ip = ip_of(&req);
    let (parts, body) = req.into_parts();
    let u = match a.own_account(&parts.headers) {
        Ok(u) => u,
        Err(r) => return Ok(r),
    };
    let body = read_upto(body, LOGIN_MAX_BODY).await;
    let (a, app) = (a.clone(), app.clone());
    Ok(blocking(move || {
        let moving = |from: &str, to: &str| moving(&app, from, to);
        let field = |k: &str| one_field(&body, k);
        let r = || -> Result<Reply, Reply> {
            Ok(match route {
                "list" => Reply::json(keys_json(&a, &app, &u)),
                "rename" => {
                    app.accounts.label(&u.id, &field("key")?, &field("label")?).map_err(refused)?;
                    Reply::json(keys_json(&a, &app, &u))
                }
                "remove" => {
                    let key = field("key")?;
                    app.accounts.remove_key(&u.id, &key).map_err(refused)?;
                    a.settle(&app);
                    if key == u.id {
                        // this browser's own key: it is signed out
                        return Ok(Reply::Json(json!({"removed": true, "signed_out": true}), vec![a.clear_cookie()]));
                    }
                    // (the account may have a new name)
                    let u = User { account: app.accounts.account_of(&u.id), ..u.clone() };
                    let mut v = keys_json(&a, &app, &u);
                    v["removed"] = json!(true);
                    Reply::json(v)
                }
                "start" => start(&a, &app, &u),
                "view" => Reply::json(match app.accounts.link_view(&u.id, &moving) {
                    None => json!({"state": "none"}),
                    Some(v) => json!({"state": if v.agreed.is_some() { "accepted" } else { "waiting" }, "expires": at(v.expires), "link": v.agreed.as_ref().map(preview_json)}),
                }),
                "cancel" => {
                    app.accounts.link_cancel(&u.id);
                    Reply::json(json!({"state": "none"}))
                }
                "open" => Reply::json(preview_json(&app.accounts.link_open(&ip, &u.id, &field("code")?, &moving).map_err(refused)?)),
                "accept" => {
                    app.accounts.link_accept(&ip, &u.id, &field("code")?, &field("seen")?, &moving).map_err(refused)?;
                    Reply::json(json!({"accepted": true}))
                }
                _ => {
                    app.accounts.link_approve(&u.id, &field("seen")?, &moving).map_err(refused)?;
                    a.settle(&app);
                    Reply::json(keys_json(&a, &app, &u))
                }
            })
        };
        r().unwrap_or_else(|e| e)
    })
    .await)
}
