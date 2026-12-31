//! `examples/beatscript/box-bossa.beatscript`: every song at every knob is a program with nothing to say about it, and keeps the rules a bossa band does.

use djlive::ast::Deck;
use djlive::compile::{check, Compiled};
use djlive::knobs::{next_lap, turn};

const BOX: &str = include_str!("../../../examples/beatscript/box-bossa.beatscript");

fn at(song: f64, breeze: f64, spice: f64) -> Compiled {
    let text = turn(BOX, &[("song", song), ("breeze", breeze), ("spice", spice), ("warmth", breeze), ("pace", 120.0 + 25.0 * spice)]).unwrap();
    let c = check(&text);
    assert!(c.diagnostics.is_empty(), "song {song}: {:?}", c.diagnostics.iter().map(|d| &d.message).collect::<Vec<_>>());
    c.compiled.unwrap()
}

/// Every step of a role, through the song: the notes that start together.
fn chords(c: &Compiled, deck: Deck, role: &str) -> Vec<Vec<i32>> {
    let mut out = Vec::new();
    for s in &c.segments {
        for p in s.decks.get(&deck).into_iter().flat_map(|d| &d.parts).filter(|p| p.role == role) {
            for bar in &p.cycles {
                let mut steps: std::collections::BTreeMap<u8, Vec<i32>> = Default::default();
                for h in bar {
                    steps.entry(h.step).or_default().push(i32::from(h.note));
                }
                out.extend(steps.into_values().map(|mut v| {
                    v.sort_unstable();
                    v
                }));
            }
        }
    }
    out
}

#[test]
fn every_song_at_every_knob_checks_clean_and_keeps_the_hands_rules() {
    for song in 0..24 {
        for (breeze, spice) in [(0.0, 0.0), (0.5, 0.5), (1.0, 1.0), (0.3, 0.8)] {
            let c = at(f64::from(song), breeze, spice);
            let guitar = chords(&c, Deck::B, "harmony");
            assert!(guitar.len() > 40, "song {song}");
            for g in &guitar {
                assert!(g.len() <= 3 && g.iter().all(|n| (50..=72).contains(n)), "song {song} spice {spice}: a chord of {g:?}");
                assert!(g.windows(2).all(|w| w[1] - w[0] > 1), "song {song} spice {spice}: a rub in {g:?}");
            }
            assert!(chords(&c, Deck::B, "bass").iter().all(|b| b.len() == 1 && (28..=43).contains(&b[0])));
            assert!(chords(&c, Deck::B, "melody").iter().all(|m| m.len() == 1 && (55..=88).contains(&m[0])));
        }
    }
}

#[test]
fn breeze_adds_steps_and_takes_none_away() {
    let count = |b: f64| ["harmony", "arp", "bass"].iter().map(|r| chords(&at(0.0, b, 0.5), Deck::B, r).len()).sum::<usize>() + ["kick", "snare", "hihat", "clap"].iter().map(|r| chords(&at(0.0, b, 0.5), Deck::A, r).len()).sum::<usize>();
    let n: Vec<usize> = [0.0, 0.25, 0.5, 0.75, 1.0].map(count).to_vec();
    assert!(n.windows(2).all(|w| w[0] <= w[1]) && n[4] > n[0] * 3 / 2, "{n:?}");
}

#[test]
fn the_next_song_is_a_number_on_and_a_turn_is_that_number_in_the_text() {
    let next = next_lap(BOX).unwrap();
    assert_eq!(next, turn(BOX, &[("song", 1.0)]).unwrap());
    let typed = BOX.replacen("knob breeze = 0.5 in", "knob breeze = 0.8 in", 1);
    let (a, b) = (check(&turn(BOX, &[("breeze", 0.8)]).unwrap()).compiled.unwrap(), check(&typed).compiled.unwrap());
    assert_eq!((a.cid, a.text), (b.cid, b.text));
}

/// The last two bars of a song are the way into the next one's key: their last root is a fifth over its home.
#[test]
fn a_song_leads_into_the_next() {
    for song in 0..23 {
        let first_and_last = |n: i32| {
            let c = at(f64::from(n), 0.5, 0.0);
            let b = chords(&c, Deck::B, "arp");
            (b[0][0] % 12, b.clone())
        };
        let (_, this) = first_and_last(song);
        let (home, _) = first_and_last(song + 1);
        let last_root = this[this.len() - 2][0] % 12;
        // an odd song opens on the relative minor; `verse` may start away from home, the opening bars never do
        assert_eq!((last_root - home).rem_euclid(12), 7, "song {song} to {}", song + 1);
    }
}
