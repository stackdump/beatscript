//! The richer chord names (docs/BEATSCRIPT.md, "Chord names"): `c69`, `cmaj9`, `am11`, `g13`, `g7b9`, `g9sus4`, `cmaj9#11`. They are
//! read where a chord is asked for and nowhere else, so a program that has a name of that shape, or a `#` glued to one as a
//! comment, is the program it was.

use djlive::ast::Deck;
use djlive::check;
use djlive::music::{midi, Chord};

fn notes(src: &str) -> Vec<Vec<u8>> {
    let c = check(src);
    assert!(c.ok(), "{src:?}: {:?}", c.diagnostics.iter().map(|d| d.message.clone()).collect::<Vec<_>>());
    c.compiled.unwrap().decks[&Deck::B].parts[0].cycles.iter().map(|b| b.iter().map(|h| h.note).collect()).collect()
}

fn text(src: &str) -> String {
    let c = check(src);
    assert!(c.ok(), "{src:?}: {:?}", c.diagnostics.iter().map(|d| d.message.clone()).collect::<Vec<_>>());
    c.compiled.unwrap().text
}

#[test]
fn every_name_plays_its_notes_in_chord_and_arp() {
    for q in Chord::qualities() {
        for root in ["c", "f#", "a#"] {
            let name = format!("{root}{q}");
            let ch = Chord::parse(&name).unwrap();
            let src = format!("deck B: harmony chord({name})\n");
            let want: Vec<u8> = ch.intervals.iter().map(|i| (midi(ch.root, 3) + i) as u8).collect();
            assert_eq!(notes(&src), [want], "{name}");
            assert_eq!(text(&src), src, "{name} prints as it is written");
            assert!(check(&format!("deck B: arp arp({name}, up, 8)\n")).ok(), "{name}");
        }
    }
}

#[test]
fn a_flat_or_a_capital_is_the_same_chord_and_the_same_program() {
    for (written, canonical) in [("Bb13", "a#13"), ("EbMaj9", "d#maj9"), ("abm7b5", "g#m7b5"), ("Db9#11", "c#9#11")] {
        assert_eq!(text(&format!("deck B: harmony chord({written})\n")), format!("deck B: harmony chord({canonical})\n"));
    }
}

#[test]
fn a_sharp_eleventh_is_no_comment_inside_a_call_or_a_group() {
    assert_eq!(notes("deck B: harmony [chord(c9#11) ~] ~   # the #11 is an f sharp\n"), [[48, 52, 55, 58, 62, 66]]);
    assert_eq!(notes("deck B: harmony <chord(g7#9) chord(cmaj7#11)>\n").len(), 2);
    // outside of them a `#` is the comment it was, glued or not
    assert_eq!(text("let tune = c4 e4 g4#11\ndeck B: melody tune\n"), text("let tune = c4 e4 g4\ndeck B: melody tune\n"));
    assert_eq!(text("deck B: melody c4 e4 #11 and on\n"), "deck B: melody c4 e4\n");
}

#[test]
fn names_of_that_shape_are_still_names() {
    let src = "let a13 = c4 e4\nlet Bb13 = g4 ~\nsection c69 1 bars {\n  deck B: melody a13\n}\nsection g11 1 bars {\n  deck B: melody Bb13\n}\narrange c69 g11\n";
    assert_eq!(text(src), src);
    // and what was reserved is reserved
    assert!(!check("let am9 = c4\ndeck B: melody am9\n").ok());
}

#[test]
fn what_is_not_a_chord_is_said_and_shown_one() {
    let c = check("deck B: harmony chord(c15)\n");
    let e = c.diagnostics.iter().find(|d| d.is_error()).unwrap();
    assert!(e.message.contains("`c15` is not a chord"), "{}", e.message);
    assert!(e.expected.iter().any(|x| x.contains("d13")), "{:?}", e.expected);
}
