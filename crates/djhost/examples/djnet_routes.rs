//! djnet routes, from a shell (docs/NET-PROTOCOL.md §2.1): what this machine advertises, and
//! which route reaches a host from here.
//!
//! ```sh
//! cargo run -p djhost --features network --example djnet_routes              # this machine's routes
//! cargo run -p djhost --features network --example djnet_routes -- HOST[:PORT]  # probe a host's routes
//! cargo run -p djhost --features network --example djnet_routes -- --serve 18795  # a bare host to probe (no app)
//! ```
//!
//! Probing a host asks it `hello` on the address given (no pairing needed: `hello` comes before it),
//! prints the routes it advertises and the route it says we came in on, then runs the peers' rule
//! over them: every route at once, the first in order that answers wins.

use std::sync::Arc;
use std::time::Duration;

use djengine::json::{JsonObject, JsonValue};
use djhost::net::{route, Conn, Host, HostConfig, Store, Trust};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None => {
            println!("this machine advertises (port 8795):");
            for r in route::local_routes(8795) {
                println!("  {:<8} {}", r.kind.label(), r.spec());
            }
            println!("interfaces:");
            for (n, ip) in route::interfaces() {
                println!("  {n:<10} {ip:<28} {}", route::iface_kind(&n, ip).map_or("-", |k| k.label()));
            }
        }
        Some("--serve") => {
            let port: u16 = args.get(1).and_then(|p| p.parse().ok()).unwrap_or(18795);
            let h = Host::start(
                HostConfig {
                    bind: std::net::SocketAddr::from(([0, 0, 0, 0], port)),
                    name: "djnet_routes".into(),
                    app: "djnet_routes/1".into(),
                    trust: Trust::Code,
                    store: Store::open(None),
                    caps: vec![],
                    strip: String::new(),
                    advertise: None,
                },
                Arc::new(|_m: &str, _p: &JsonValue| Ok(JsonValue::Null)),
            )
            .unwrap_or_else(|e| panic!("{e}"));
            println!("serving djnet on :{port} (id {}, pairing code {}), advertising:", h.id, h.pair_code());
            for r in h.routes() {
                println!("  {:<8} {}", r.kind.label(), r.spec());
            }
            let mut seen = 0;
            loop {
                std::thread::sleep(Duration::from_millis(250));
                let log = h.log();
                for l in log.iter().skip(seen) {
                    println!("host: {l}");
                }
                seen = log.len();
            }
        }
        Some(spec) => {
            let (host, port) = route::split_spec(spec);
            let first = route::Route::new(route::Kind::Lan, host, port);
            let addr = route::resolve(&first).unwrap_or_else(|e| panic!("{e}"));
            let mut c = Conn::connect(addr, Duration::from_secs(3)).unwrap_or_else(|e| panic!("{e}"));
            let h = c
                .call(
                    "hello",
                    JsonValue::Object(JsonObject::from_pairs([
                        ("proto", "djnet".into()),
                        ("version", JsonValue::int(1)),
                        ("min_version", JsonValue::int(1)),
                        ("id", JsonValue::str("djnet_routes")),
                        ("name", JsonValue::str("djnet_routes")),
                        ("app", JsonValue::str("djnet_routes/1")),
                    ])),
                )
                .unwrap_or_else(|e| panic!("{e}"));
            drop(c);
            let s = |k: &str| h.get(k).and_then(JsonValue::as_str).unwrap_or("").to_string();
            let routes = route::routes_from_json(h.get("routes"));
            println!("{} ({}) at {addr}: we came in via {}", s("name"), s("id"), route::Kind::parse(&s("via")).map_or("?", |k| k.label()));
            println!("it advertises:");
            for r in &routes {
                println!("  {:<8} {}", r.kind.label(), r.spec());
            }
            let cands = route::candidates(Some(spec), &routes);
            let id = s("id");
            let check: Arc<route::Check> = Arc::new(move |r: &route::Route, to: Duration| route::check_hello(r, to, Some(&id)));
            match route::probe(&cands, check) {
                Ok(p) => println!("route: {} {} answered first in order ({} ms)", p.route.kind.label(), p.route.spec(), p.took.as_millis()),
                Err(errs) => {
                    println!("no route answers:");
                    for e in errs {
                        println!("  {e}");
                    }
                }
            }
        }
    }
}
