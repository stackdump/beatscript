//! What the runtime says of the next bar line to a host whose player is a message away (the browser's engine), a bar ahead:
//! the deck that stops there, the tempo a net lands at. And the count of the bars where the deck that keeps it changes.

use djengine::json::JsonValue;
use djlive::runtime::{Grid, Live, LiveHost};

/// Two decks with a clock each, counted from their own net's top; a load lands on the line, a start and a stop are asked for a bar
/// ahead and made on it, as the browser's engine makes them.
#[derive(Default)]
struct Late {
    /// The song's beat, and each deck's: None while it does not play.
    beat: f64,
    top: [Option<f64>; 2],
    due: Vec<(usize, Option<f64>)>,
    said: Vec<(f64, String)>,
}

fn ix(d: &str) -> usize {
    usize::from(d == "B")
}

impl LiveHost for Late {
    fn grid(&self) -> Option<Grid> {
        let d = (0..2).find(|d| self.top[*d].is_some())?;
        Some(Grid { deck: ["A", "B"][d].into(), beat: self.beat - self.top[d].unwrap(), bpm: 120.0 })
    }
    fn playing(&self, deck: &str) -> bool {
        self.top[ix(deck)].is_some()
    }
    fn load_net(&mut self, deck: &str, _: &JsonValue) -> Result<(), String> {
        self.said.push((self.beat, format!("load {deck}")));
        let at = self.top.iter().any(Option::is_some).then(|| (self.beat / 4.0).floor() * 4.0 + 4.0);
        match at {
            Some(line) => self.due.push((ix(deck), Some(line))),
            None => self.top[ix(deck)] = Some(self.beat),
        }
        Ok(())
    }
    fn set_playing(&mut self, deck: &str, on: bool) {
        self.said.push((self.beat, format!("{} {deck}", if on { "play" } else { "stop" })));
        if !on {
            self.top[ix(deck)] = None;
        }
    }
    fn landing_tempo(&mut self, deck: &str, bpm: f64) {
        self.said.push((self.beat, format!("tempo {bpm} {deck}")));
    }
    fn stop_on_next_bar(&mut self, deck: &str) {
        self.said.push((self.beat, format!("stop next {deck}")));
        self.due.push((ix(deck), None));
    }
    fn call(&mut self, _: &str, _: &JsonValue) -> Result<JsonValue, String> {
        Ok(JsonValue::Null)
    }
}

/// The program `text` for `bars` bars, and the section of each (as the runtime counts them, half way through the bar).
fn play(text: &str, bars: usize) -> (Late, Vec<String>) {
    let mut h = Late::default();
    let mut live = Live::new();
    assert!(live.eval(text).ok, "{text}");
    live.service(&mut h);
    let mut sections = Vec::new();
    for k in 1..=bars * 16 {
        h.beat = k as f64 / 4.0;
        if h.beat % 4.0 == 0.0 {
            let line = h.beat;
            for (d, top) in std::mem::take(&mut h.due) {
                h.top[d] = top.map(|_| line);
            }
        }
        live.service(&mut h);
        if k % 16 == 8 {
            sections.push(live.section().map(|s| s.0).unwrap_or_default());
        }
    }
    (h, sections)
}

fn song(sections: &[(&str, &str)]) -> String {
    let body: String = sections.iter().map(|(n, b)| format!("section {n} 2 bars {{\n{b}}}\n")).collect();
    let names: Vec<&str> = sections.iter().map(|s| s.0).collect();
    format!("#! beatscript 2\ntempo 120\n{body}arrange {}\nend after {}\n", names.join(" "), names[names.len() - 1])
}

const A: &str = "  deck A: kick x x x x\n";
const B: &str = "  deck B: kick x ~ ~ ~\n";

/// Deck A keeps the count when it plays. Where it came in over deck B the runtime looked at another deck's beat and counted no line:
/// every section from there on was a bar long too much, and what played went on into the next one's first bar.
#[test]
fn a_bar_line_is_counted_when_the_deck_that_keeps_the_count_changes_on_it() {
    let ab = format!("{A}{B}");
    for (one, two, three) in [(B, ab.as_str(), B), (B, A, B), (A, B, ab.as_str())] {
        let (_, got) = play(&song(&[("one", one), ("two", two), ("three", three)]), 6);
        assert_eq!(got, ["one", "one", "two", "two", "three", "three"], "{one}{two}{three}");
    }
}

#[test]
fn a_deck_that_goes_out_is_said_a_bar_ahead_and_the_last_one_is_not() {
    let (h, _) = play(&song(&[("one", &format!("{A}{B}")), ("two", A), ("three", B)]), 7);
    let stops: Vec<&(f64, String)> = h.said.iter().filter(|s| s.1.starts_with("stop")).collect();
    // B leaves on bar 2 (beat 8), A on bar 4, and the song ends on bar 6 with the deck that kept its count to there
    let want = [(4.0, "stop next B"), (8.0, "stop B"), (12.0, "stop next A"), (16.0, "stop A"), (24.0, "stop B")];
    assert_eq!(stops.iter().map(|s| (s.0, s.1.as_str())).collect::<Vec<_>>(), want);
}

#[test]
fn a_net_is_loaded_with_the_tempo_of_the_line_it_lands_on() {
    let text = song(&[("one", &format!("  tempo 100 -> 140 over 4 bars\n{A}")), ("two", A), ("three", &format!("  tempo 90\n{A}"))]);
    let (h, _) = play(&text, 6);
    let tempos: Vec<&str> = h.said.iter().filter(|s| s.1.starts_with("tempo")).map(|s| s.1.as_str()).collect();
    // (a section with no tempo of its own goes on where the ramp has got to)
    assert_eq!(tempos, ["tempo 100 A", "tempo 120 A", "tempo 90 A"]);
    // one tempo is in the nets, and nothing is said
    let (h, _) = play(&song(&[("one", A), ("two", B)]), 4);
    assert!(!h.said.iter().any(|s| s.1.starts_with("tempo")), "{:?}", h.said);
}
