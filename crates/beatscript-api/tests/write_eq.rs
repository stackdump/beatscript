//! "Write to code" (write_eq.rs): the listener's EQ as `master: low / mid / high` in the program's own text.

use beatscript_api::write_eq::{write_eq, Written};
use djengine::json::JsonValue;

const SONG: &str = "#! beatscript 2\n#! name: a song\n# the head\ntempo 124   # fast\nkey am\n\ndeck A: kick x ~ x ~   # four\ndeck B: bass a1 ~ a1 ~\n";

fn w(text: &str, db: [f64; 3]) -> Written {
    write_eq(text, db).unwrap_or_else(|e| panic!("{e}\n{text}"))
}

/// The lines of `b` that are not in `a`.
fn new_lines(a: &str, b: &str) -> Vec<String> {
    b.lines().filter(|l| !a.lines().any(|x| x == *l)).map(str::to_string).collect()
}

#[test]
fn a_program_with_no_master_gets_one_line_a_band_under_its_settings() {
    let r = w(SONG, [3.0, 0.0, -2.5]);
    assert_eq!(r.text, SONG.replace("key am\n", "key am\nmaster: low 3db\nmaster: high -2.5db\n"));
    assert_eq!((r.limited.len(), r.left, r.held.len()), (0, 0, 0));
    // no settings: above the first statement, under the header and the comments
    assert_eq!(w("#! beatscript 2\n# hi\ndeck A: kick x\n", [1.0, 0.0, 0.0]).text, "#! beatscript 2\n# hi\nmaster: low 1db\ndeck A: kick x\n");
    // no newline at the end, and Windows line ends, stay as they are
    assert_eq!(w("deck A: kick x\nmaster: tilt dark", [0.0, 2.0, 0.0]).text, "deck A: kick x\nmaster: tilt dark\nmaster: mid 2db");
    assert_eq!(w("tempo 120\r\ndeck A: kick x\r\n", [0.0, 2.0, 0.0]).text, "tempo 120\r\nmaster: mid 2db\r\ndeck A: kick x\r\n");
}

#[test]
fn a_line_that_is_there_is_edited_and_the_rest_of_the_master_kept() {
    let src = format!("{SONG}master: auto off\nmaster: low +2db    # warm\nmaster: tilt dark\n");
    let r = w(&src, [3.0, 1.0, 0.0]);
    assert_eq!(r.text, src.replace("low +2db ", "low 5db ").replace("tilt dark\n", "tilt dark\nmaster: mid 1db\n"));
    // twice is the sum, and back is where it was
    assert_eq!(w(&w(SONG, [2.0, 0.0, 0.0]).text, [1.5, 0.0, 0.0]).text, w(SONG, [3.5, 0.0, 0.0]).text);
    for (was, db, is) in [("-3", 1.0, "-2db"), ("- 3db", 1.0, "-2db"), ("-3db", 3.0, "0db"), ("0.1", 0.5, "0.6db"), ("2.25db", -0.5, "1.75db"), ("(1 + 2)", 1.0, "4db"), ("1 + 2", 1.0, "4db")] {
        let src = format!("deck A: kick x\nmaster: mid {was}\n");
        assert_eq!(w(&src, [0.0, db, 0.0]).text, format!("deck A: kick x\nmaster: mid {is}\n"), "{was}");
    }
}

#[test]
fn a_sum_past_nine_is_held_there_and_said() {
    let r = w(&format!("{SONG}master: low 7db\nmaster: high -8db\n"), [5.0, 9.0, -4.0]);
    assert!(r.text.contains("master: low 9db\n") && r.text.contains("master: high -9db\n") && r.text.contains("master: mid 9db\n"), "{}", r.text);
    let l: Vec<_> = r.limited.iter().map(|l| (l.band, l.wanted, l.written)).collect();
    assert_eq!(l, [("low", 12.0, 9.0), ("high", -12.0, -9.0)]);
}

#[test]
fn what_moves_a_band_keeps_its_move_that_much_higher() {
    let src = "tempo 120\nmaster: low 0db -> 4db over 8 bars\nmaster: mid lfo sine 2 bars center=1 depth=2\nmaster: high lfo sine 2 bars depth=2 over 8 bars\nat bar 4: master: low 1db -> -1 over 2 bars exp\nfor 2 bars: master: high 3db\nsection one 8 bars {\n  deck A: kick x\n  master: mid -1db # here\n}\narrange one\n";
    let r = w(src, [2.0, -1.0, 1.0]);
    for l in ["master: low 2db -> 6db over 8 bars\n", "mid lfo sine 2 bars center=0 depth=2\n", "at bar 4: master: low 3db -> 1db over 2 bars exp\n", "for 2 bars: master: high 4db\n", "  master: mid -2db # here\n", "center="] {
        assert!(r.text.contains(l), "{l:?} in\n{}", r.text);
    }
    assert_eq!(r.text.lines().count(), src.lines().count(), "no line was added:\n{}", r.text);
    assert_eq!((r.left, r.held.as_slice()), (0, &["high"][..]));
    // a band set later only: it stands from the start as well
    let late = "tempo 120\ndeck A: kick x\nat bar 8: master: low 2db\n";
    assert_eq!(w(late, [1.0, 0.0, 0.0]).text, "tempo 120\ndeck A: kick x\nat bar 8: master: low 3db\nmaster: low 1db\n");
}

#[test]
fn what_the_edit_cannot_reach_is_counted() {
    let src = "tempo 120\ndef lift(n) { master: high $n }\ndeck A: kick x\nat bar 4: lift(4)\n";
    let r = w(src, [0.0, 0.0, 2.0]);
    assert_eq!((r.left, new_lines(src, &r.text)), (1, vec!["master: high 2db".to_string()]), "{}", r.text);
    // a number by name: the name is not touched, the line says the sum
    let named = "let warm = 2\ndeck A: kick x\nmaster: low warm\n";
    let r = w(named, [1.0, 0.0, 0.0]);
    assert!(r.text.contains("let warm = 2\n") && r.text.contains("master: low 3db\n"), "{}", r.text);
}

/// What was written formats to itself and expands to the same program: one CID the whole way round.
#[test]
fn what_was_written_goes_round_fmt_and_expand() {
    let r = w(&format!("{SONG}at bar 4: master: mid 0db -> 2db over 2 bars\n"), [3.0, -1.5, 9.0]);
    let field = |j: &str, k: &str| JsonValue::parse(j).unwrap().get(k).and_then(JsonValue::as_str).map(str::to_string).unwrap_or_else(|| panic!("{k} in {j}"));
    let once = beatscript_api::fmt_json(&r.text);
    assert_eq!(field(&once, "cid"), r.cid);
    let text = field(&once, "text");
    for l in ["master: low 3db\n", "master: mid -1.5db\n", "master: high 9db\n", "at bar 4: master: mid -1.5db -> 0.5db over 2 bars\n", "# the head\n"] {
        assert!(text.contains(l), "{l:?} in\n{text}");
    }
    assert_eq!(field(&beatscript_api::fmt_json(&text), "text"), text);
    let out = beatscript_api::expand_json(&r.text, false);
    assert_eq!(field(&out, "cid"), r.cid);
    assert_eq!(field(&beatscript_api::check_json(&field(&out, "text")), "cid"), r.cid);
}

#[test]
fn it_refuses_with_a_sentence() {
    for (text, db, want) in [("deck A: kick x\n", [0.0; 3], "flat"), ("deck A: kick (\n", [1.0, 0.0, 0.0], "has errors"), ("deck A: kick x\n", [f64::NAN, 0.0, 0.0], "three numbers")] {
        assert!(write_eq(text, db).unwrap_err().contains(want), "{text}");
    }
}

/// Every example takes it: one line a band, nothing else moved, and what was written reads back.
#[test]
fn every_example_takes_it_and_keeps_every_other_byte() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples");
    let (mut n, mut refused) = (0, vec![]);
    let files = [dir.to_string(), format!("{dir}/beatscript")].into_iter().flat_map(|d| std::fs::read_dir(d).unwrap().flatten().map(|f| f.path()));
    for f in files.filter(|p| p.extension().is_some_and(|e| e == "beatscript")) {
        let src = std::fs::read_to_string(&f).unwrap();
        if write_eq(&src, [f64::NAN; 3]).is_ok() || JsonValue::parse(&beatscript_api::check_json(&src)).unwrap().get("ok").and_then(JsonValue::as_bool) != Some(true) {
            continue;
        }
        match write_eq(&src, [3.0, -1.5, 2.0]) {
            Ok(r) => {
                n += 1;
                // (the bossa box sets bands of its own, and by a knob: they are moved, and their lines say the sum)
                if f.ends_with("box-bossa.beatscript") {
                    assert_eq!(new_lines(&src, &r.text), ["master: low 3db", "master: high 0.5db", "master: mid -1.5db"]);
                    continue;
                }
                assert_eq!(new_lines(&src, &r.text), ["master: low 3db", "master: mid -1.5db", "master: high 2db"], "{}", f.display());
                let without: String = r.text.split_inclusive('\n').filter(|l| !["master: low 3db", "master: mid -1.5db", "master: high 2db"].contains(&l.trim_end())).collect();
                assert_eq!(without, src, "{}", f.display());
            }
            Err(e) => refused.push(format!("{}: {e}", f.file_name().unwrap().to_string_lossy())),
        }
    }
    eprintln!("{n} examples, refused: {refused:?}");
    assert!(n > 50, "{n}, refused {refused:?}");
}

#[test]
fn the_page_gets_one_edit_in_utf16() {
    let src = "tempo 120\n# café 🎛\nmaster: high 1db\ndeck A: kick x\nmaster: low 1db\n";
    let j = JsonValue::parse(&beatscript_api::write_eq_json(src, 2.0, 0.0, 1.0)).unwrap();
    let get = |k: &str| j.get(k).cloned().unwrap();
    let (from, to) = (get("from16").as_f64().unwrap() as usize, get("to16").as_f64().unwrap() as usize);
    let u: Vec<u16> = src.encode_utf16().collect();
    let made = format!("{}{}{}", String::from_utf16(&u[..from]).unwrap(), get("insert").as_str().unwrap(), String::from_utf16(&u[to..]).unwrap());
    assert_eq!(Some(made.as_str()), get("text").as_str());
    assert_eq!(made, src.replace("high 1db", "high 2db").replace("low 1db", "low 3db"));
    assert_eq!(beatscript_api::write_eq_json(src, 0.0, 0.0, 0.0), r#"{"ok":false,"error":"The EQ is flat: there is nothing to write."}"#);
}
