//! X2: `row: clip NAME [crop=A..B] [gain=G] [fade=F] [route=vocoder[:N]]`, an audio placement of a declared sample on the loop row
//! (docs/BEATSCRIPT.md, "Audio placements"). It lowers to registry calls that name the asset by its content address.

use djlive::compile::{check, Compiled, Effect};
use djlive::print::canonical;

const H1: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const H2: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

fn head() -> String {
    format!("#! beatscript 2\nuse restricted\ntempo 124\nkey am\nsample vox_a from \"sha256:{H1}\" license restricted-private else bright-pluck\nsample vox_b from \"sha256:{H2}\" license restricted-private\n")
}

fn prog(body: &str) -> String {
    format!("{}section drop 16 bars {{\n  deck A: kick x ~ x ~\n{body}\n}}\narrange drop\n", head())
}

fn compiled(src: &str) -> Compiled {
    let c = check(src);
    let errs: Vec<String> = c.diagnostics.iter().filter(|d| d.is_error()).map(|d| d.message.clone()).collect();
    assert!(errs.is_empty(), "{errs:?}\n{src}");
    c.compiled.expect("compiled")
}

fn errors(src: &str) -> Vec<String> {
    check(src).diagnostics.iter().filter(|d| d.is_error()).map(|d| d.message.clone()).collect()
}

fn calls(k: &djlive::compile::Control) -> Vec<String> {
    match &k.effect {
        Effect::Calls(cs) => cs.iter().map(|c| c.text()).collect(),
        _ => Vec::new(),
    }
}

fn clip_control(c: &Compiled) -> &djlive::compile::Control {
    c.controls.iter().find(|k| matches!(&k.effect, Effect::Calls(cs) if cs.iter().any(|x| x.text().contains("\"action\":\"play\"")))).expect("a clip control")
}

#[test]
fn a_clip_lowers_to_the_rows_calls_by_asset() {
    let c = compiled(&prog("  at bar 4 for 8 bars: row: clip vox_a crop=32..64 gain=0.8 fade=bar route=vocoder"));
    let k = clip_control(&c);
    let got = calls(k);
    let asset = format!("sha256:{H1}");
    let want = [
        format!("loops {{\"action\":\"library_load\",\"asset\":\"{asset}\"}}"),
        format!("clips {{\"action\":\"crop\",\"asset\":\"{asset}\",\"from\":32,\"to\":64}}"),
        format!("clips {{\"action\":\"quantize\",\"asset\":\"{asset}\",\"beats\":4}}"),
        format!("clips {{\"action\":\"gain\",\"asset\":\"{asset}\",\"value\":0.8}}"),
        format!("clips {{\"action\":\"fade\",\"asset\":\"{asset}\",\"fade\":\"bar\"}}"),
    ];
    for w in &want {
        assert!(got.iter().any(|g| g == w), "{w}\nin {got:#?}");
    }
    assert!(got.iter().any(|g| g.starts_with("vocoder") && g.contains(&format!("\"modulator\":\"clip:{asset}\""))), "{got:#?}");
    assert_eq!(got.last().unwrap(), &format!("clips {{\"action\":\"play\",\"asset\":\"{asset}\"}}"));
    // it ends with its `for`: the clip is stopped and the vocoder let go
    assert_eq!(k.hold.map(|d| d.canonical()), Some("8 bars".to_string()));
    let undo: Vec<String> = k.undo.iter().map(|u| u.text()).collect();
    assert!(undo.iter().any(|u| u == &format!("clips {{\"action\":\"stop\",\"asset\":\"{asset}\"}}")), "{undo:#?}");
    assert!(undo.iter().any(|u| u.starts_with("vocoder") && u.contains("\"modulator\":\"none\"")), "{undo:#?}");
}

#[test]
fn a_bare_clip_plays_to_the_end_of_its_section() {
    let c = compiled(&prog("  at bar 4: row: clip vox_a"));
    let k = clip_control(&c);
    assert_eq!(k.hold.map(|d| d.canonical()), Some("12 bars".to_string()));
    assert!(k.undo.iter().any(|u| u.text().contains("\"action\":\"stop\"")));
    // no crop, gain, fade or route: the load, the quantise and the play
    assert_eq!(calls(k).len(), 3, "{:?}", calls(k));
}

#[test]
fn route_vocoder_n_picks_the_instance() {
    let c = compiled(&prog("  at bar 0 for 4 bars: row: clip vox_a route=vocoder:2"));
    assert!(calls(clip_control(&c)).iter().any(|g| g.starts_with("vocoder") && g.contains("\"instance\":1")), "{:?}", calls(clip_control(&c)));
}

#[test]
fn a_clip_name_is_taken_where_the_vocoder_takes_a_clip_id() {
    let c = compiled(&prog("  at bar 2: vocoder set modulator=clip:vox_b"));
    let all: Vec<String> = c.controls.iter().flat_map(calls).collect();
    assert!(all.iter().any(|g| g.contains(&format!("\"modulator\":\"clip:sha256:{H2}\""))), "{all:#?}");
}

#[test]
fn two_clips_of_one_slot_may_not_overlap() {
    let e = errors(&prog("  at bar 0 for 8 bars: row: clip vox_a\n  at bar 4 for 8 bars: row: clip vox_a"));
    assert!(e.iter().any(|m| m.contains("already plays") && m.contains("one slot")), "{e:?}");
    // end to end is fine, and two samples may sound together
    compiled(&prog("  at bar 0 for 8 bars: row: clip vox_a\n  at bar 8 for 8 bars: row: clip vox_a"));
    compiled(&prog("  at bar 0 for 8 bars: row: clip vox_a\n  at bar 4 for 8 bars: row: clip vox_b"));
}

#[test]
fn what_it_refuses_it_says() {
    let e = errors(&prog("  at bar 0: row: clip nope"));
    assert!(e.iter().any(|m| m.contains("is no `sample` or `loop` of this program")), "{e:?}");
    let e = errors(&prog("  at bar 0: row: clip vox_a crop=64..32"));
    assert!(e.iter().any(|m| m.contains("whole source beats")), "{e:?}");
    let e = errors(&prog("  at bar 0: row: clip vox_a gain=9"));
    assert!(e.iter().any(|m| m.contains("gain is 0 to 4")), "{e:?}");
    let e = errors(&prog("  at bar 0: row: clip vox_a route=radio"));
    assert!(e.iter().any(|m| m.contains("is not a route a clip has")), "{e:?}");
    let e = errors(&prog("  at bar 0: row: clip vox_a pitch=2"));
    assert!(e.iter().any(|m| m.contains("is not a param of a clip")), "{e:?}");
    let e = errors(&prog("  at bar 0: deck A: row: clip vox_a"));
    assert!(!e.is_empty());
}

#[test]
fn a_clip_with_no_time_word_starts_with_its_section() {
    let c = compiled(&prog("  row: clip vox_a"));
    let k = clip_control(&c);
    assert_eq!(k.hold.map(|d| d.canonical()), Some("16 bars".to_string()), "{:?}", k.timing);
}

#[test]
fn a_clip_names_a_private_asset_so_the_program_is_private() {
    let c = check(&prog("  at bar 0 for 4 bars: row: clip vox_a"));
    let comp = c.compiled.expect("compiled");
    assert!(comp.rights.restricted());
    assert_eq!(comp.rights.tier.id(), "private");
}

#[test]
fn the_canonical_text_is_a_fixed_point() {
    let src = prog("  at bar 4 for 8 bars: row: clip vox_a crop=32..64 gain=0.8 fade=10ms route=vocoder:2");
    let p = djlive::parse::parse(&src);
    let once = canonical(&p.program);
    assert!(once.contains("row: clip vox_a crop=32..64 gain=0.8 fade=10ms route=vocoder:2"), "{once}");
    let twice = canonical(&djlive::parse::parse(&once).program);
    assert_eq!(once, twice);
}

#[test]
fn a_substitute_fork_drops_the_clip_lines_of_the_swapped_sample() {
    let src = prog("  at bar 0 for 8 bars: row: clip vox_a crop=32..64\n  at bar 8 for 8 bars: deck B: bass a2 ~ c3 ~ inst=vox_a").replace("license restricted-private\n", "license restricted-private else bright-pluck\n");
    let out = djlive::assets::substitute(&src, &djlive::env::Env::default()).expect("a fork");
    assert!(!out.contains("row: clip"), "{out}");
    assert!(!out.contains("sample vox_a"), "{out}");
    assert!(out.contains("inst=bright-pluck"), "{out}");
}
