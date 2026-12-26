//! pflow_seal.rs computes the CIDs pflow does. The nets in tests/pflow-seal are pflow-xyz's own parity fixtures (MIT, copied from
//! parity/fixtures at 216e8ab), and the CIDs those of its parity/golden.json, which its Go and JavaScript sealers are held to.

use djengine::json::JsonValue;
use djlive::pflow_seal::seal;

const GOLDEN: [(&str, &str, &str); 6] = [
    ("coffee-shop", include_str!("pflow-seal/coffee-shop.jsonld"), "z4EBG9jDsuUdvVN4bUXRHxoDG3p274FfhcJd8BiruRcE1jLCHi8"),
    ("knapsack", include_str!("pflow-seal/knapsack.jsonld"), "z4EBG9jAJRwz8xUfq4ELvGPvUNfD13DqHERooMvJaqkb8bUHKaQ"),
    ("null-before-value", include_str!("pflow-seal/null-before-value.jsonld"), "z4EBG9jFshwdkWcoLpyugYmXfK7ZJyNv1jQTXwCzTfC6kgaSEbc"),
    ("null-before-value-twin", include_str!("pflow-seal/null-before-value-twin.jsonld"), "z4EBG9j7aezNS7vzFh5bmn6wxXH1eMLTjNMo9Dm99pytv5Qb1r3"),
    ("with-parents", include_str!("pflow-seal/with-parents.jsonld"), "z4EBG9j8Y5JUjbd6ZiaG9DkTSHHFf8tiNTUat5coaYBXVVVEngB"),
    ("with-rates", include_str!("pflow-seal/with-rates.jsonld"), "z4EBG9jA7f4q9yx4QjzH3RDPQXiqjnNTz3ALdpjHD3CRTbNrcCD"),
];

#[test]
fn the_cids_are_pflows_own() {
    for (name, text, cid) in GOLDEN {
        let doc = JsonValue::parse(text).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert_eq!(seal(&doc).as_deref(), Ok(cid), "{name}");
    }
}

/// An id is where a document was found, not what it says: pflow seals a net without it.
#[test]
fn an_id_does_not_move_the_cid() {
    let (_, text, cid) = GOLDEN[0];
    let Ok(JsonValue::Object(mut o)) = JsonValue::parse(text) else { panic!("not an object") };
    o.set("@id", JsonValue::str("https://pflow.xyz/anything"));
    assert_eq!(seal(&JsonValue::Object(o)).as_deref(), Ok(cid));
}
