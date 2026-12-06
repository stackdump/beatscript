//! The flip (docs/beatscript/flip.md): a vocal and a style in, a program out that checks, follows the vocal's key, and is
//! the same text for the same request.

use beatscript_api::flip::{flip, key_clash, parse_phrases, styles, AudioVocal, FlipRequest, LyricVocal, Phrase, Vocal};
use djengine::key::Key;

const CID: &str = "sha256:0e5f3a1c9b2d4e6f8a0b1c2d3e4f5a6b7c8d9e0f1a2b3c4d5e6f7a8b9c0d1e2f";

/// What `beatscript phrases` prints for a 140 BPM rap vocal (the shape of tonight's "Crank That" stems; a stand-in CID).
const PHRASES: &str = "# phrases of `crank`, found from its loudness on the beat grid (a suggestion: read, rename, keep what you use)
# let crank = stems \"sha256:0e5f3a1c9b2d4e6f8a0b1c2d3e4f5a6b7c8d9e0f1a2b3c4d5e6f7a8b9c0d1e2f\" bpm 140 offset 14.95s
cue crank.intro_talk at bar 0   # 4 bars, quiet
cue crank.hook at bar 4   # 8 bars, the most repeated phrase (5x)
cue crank.verse at bar 12   # 8 bars, active
cue crank.chorus_a at bar 20   # 8 bars, repeated 2x
# cue crank.dip at bar 27   # 1 bars quieter (-31.2 dB)
cue crank.hook_2 at bar 28   # 8 bars, the most repeated phrase (5x)
cue crank.outro at bar 36   # 3 bars, silent
";

fn crank(key: &str) -> AudioVocal {
    let mut v = parse_phrases(PHRASES).expect("phrases");
    v.key = key.to_string();
    v
}

fn errors(text: &str) -> Vec<String> {
    let c = djlive::compile::check(text);
    c.diagnostics.iter().filter(|d| d.is_error()).map(|d| format!("{} ({:?}) at {:?}", d.message, d.help, d.span)).collect()
}

fn req(vocal: Vocal, style: &str) -> FlipRequest {
    FlipRequest { vocal, style: style.to_string(), seed: "7".to_string(), ..FlipRequest::default() }
}

#[test]
fn the_phrases_output_reads_back() {
    let v = parse_phrases(PHRASES).unwrap();
    assert_eq!(v.name, "crank");
    assert_eq!(v.cid, CID);
    assert_eq!(v.bpm, 140.0);
    assert!(v.stems);
    assert_eq!(v.offset, 14.95);
    let names: Vec<&str> = v.phrases.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["intro_talk", "hook", "verse", "chorus_a", "hook_2", "outro"], "the commented-out dip is skipped");
    let labels: Vec<&str> = v.phrases.iter().map(|p| p.label.as_str()).collect();
    assert_eq!(labels, ["quiet", "hook", "active", "chorus", "hook", "silent"]);
    // bar 4 at 140 BPM: 14.95 + 4 * 4 * 60 / 140
    assert!((v.phrases[1].at - (14.95 + 16.0 * 60.0 / 140.0)).abs() < 1e-9);
    assert_eq!(v.phrases[0].bars, 4);
    assert!(parse_phrases("nothing here").is_err());
    assert!(parse_phrases("cue a.b at bar 4  # 8 bars, active").is_err(), "bars without a tempo");
    let secs = parse_phrases("cue a.b at 12.5s  # 8 bars, active").unwrap();
    assert_eq!(secs.phrases[0].at, 12.5);
}

#[test]
fn every_style_flips_a_recording_into_a_program_that_checks() {
    for (id, _) in styles() {
        let f = flip(&req(Vocal::Audio(crank("am")), id)).unwrap_or_else(|e| panic!("{id}: {e}"));
        let errs = errors(&f.text);
        assert!(errs.is_empty(), "{id}: {errs:?}\n{}", f.text);
        assert!(f.text.contains("deck A: crank vocals @hook"), "{id}");
        assert!(f.text.contains("use restricted") && f.text.contains("#! visibility: private"), "{id}: a sampled vocal is private");
        assert!(f.private);
        // every vocal section ends with a move
        for s in f.sections.iter().filter(|s| s.phrase.is_some()) {
            assert!(s.end_move.is_some(), "{id}: {s:?}");
        }
        assert!(!f.sections.iter().any(|s| s.phrase.as_deref() == Some("outro")), "{id}: a silent phrase is left out");
    }
}

#[test]
fn every_style_flips_typed_lyrics_into_a_cc0_program_that_checks() {
    let lyrics = LyricVocal { lines: vec!["lamps in the harbor glowing slow".into(), "hold me close".into(), "robots on the road tonight, robots on the road".into(), "hush _ lan-tern".into()], voice: String::new() };
    for (id, _) in styles() {
        let f = flip(&req(Vocal::Lyrics(lyrics.clone()), id)).unwrap_or_else(|e| panic!("{id}: {e}"));
        let errs = errors(&f.text);
        assert!(errs.is_empty(), "{id}: {errs:?}\n{}", f.text);
        assert!(f.text.contains("#! license: CC0-1.0"), "{id}");
        assert!(!f.text.contains("use restricted") && !f.private, "{id}");
        assert!(f.text.contains("sing \"hold me close\" on melody"), "{id}");
    }
}

#[test]
fn the_same_request_is_the_same_text() {
    let a = flip(&req(Vocal::Audio(crank("am")), "trap")).unwrap();
    let b = flip(&req(Vocal::Audio(crank("am")), "trap")).unwrap();
    assert_eq!(a.text, b.text);
    // another seed, another style or another vocal moves the choices
    let mut r = req(Vocal::Audio(crank("am")), "trap");
    let texts: Vec<String> = (1..12)
        .map(|s| {
            r.seed = s.to_string();
            flip(&r).unwrap().text
        })
        .collect();
    let distinct: std::collections::BTreeSet<&String> = texts.iter().collect();
    assert!(distinct.len() > 3, "seeds should vary the beat");
    let mut other = crank("am");
    other.cid = format!("sha256:{}", "c".repeat(64));
    assert_ne!(flip(&req(Vocal::Audio(other), "trap")).unwrap().text.replace(&"c".repeat(64), "x"), a.text.replace(&CID[7..], "x"));
}

#[test]
fn the_beat_follows_the_vocals_key() {
    let f = flip(&req(Vocal::Audio(crank("am")), "trap")).unwrap();
    assert_eq!(f.key, Key::parse("am").unwrap());
    assert!(f.text.contains("\nkey am\n"));
    assert!(f.text.contains("bpm 140 key am offset 14.95s"));
    assert!(f.warnings.is_empty(), "{:?}", f.warnings);
    assert_eq!(f.speed, "natural");
    assert_eq!(f.bpm, 140.0);
}

#[test]
fn a_key_that_clashes_is_written_as_asked_with_a_warning() {
    // tonight: an A minor vocal over a D minor acid line
    let mut r = req(Vocal::Audio(crank("am")), "house");
    r.key = "dm".into();
    r.speed = "keylock".into();
    let f = flip(&r).unwrap();
    assert!(f.text.contains("\nkey dm\n"));
    let w = f.warnings.join("\n");
    assert!(w.contains("A minor") && w.contains("D minor") && w.contains("adjacent"), "{w}");
    assert!(w.contains('B') && w.contains("Bb"), "names the notes that rub: {w}");
    // the relative major shares its notes: no warning
    assert!(key_clash(Key::parse("am").unwrap(), Key::parse("c").unwrap()).is_none());
    assert!(key_clash(Key::parse("am").unwrap(), Key::parse("am").unwrap()).is_none());
    assert!(key_clash(Key::parse("am").unwrap(), Key::parse("f#m").unwrap()).unwrap().contains("clash"));
}

#[test]
fn chopped_and_screwed_slows_to_0_8_and_the_beat_follows_the_pitch_down() {
    let mut v = crank("am");
    v.bpm = 70.0;
    v.offset = 0.0;
    v.cid = CID.into();
    v.phrases = vec![Phrase { name: "hook".into(), at: 0.0, bars: 8, label: "hook".into() }];
    let f = flip(&req(Vocal::Audio(v), "screwed")).unwrap();
    assert_eq!(f.grid_bpm, 70.0);
    assert_eq!(f.bpm, 56.0);
    assert!((f.shift - 12.0 * 0.8f64.log2()).abs() < 1e-9, "-3.86 semitones");
    // A minor heard four semitones down: F minor
    assert_eq!(f.heard_key, Some(Key::parse("fm").unwrap()));
    assert_eq!(f.key, Key::parse("fm").unwrap());
    assert!(f.text.contains("tempo 56\n") && f.text.contains("key fm\n"));
    assert!(!f.text.contains("keylock"), "a screw is varispeed");
    assert!(f.warnings.iter().any(|w| w.contains("cents")), "0.8x is 14 cents off a semitone: {:?}", f.warnings);
    assert!(errors(&f.text).is_empty(), "{:?}", errors(&f.text));
}

#[test]
fn a_club_edit_speeds_up_by_whole_semitones() {
    // Garden Rush: the 133.47 BPM D minor vocal as a house edit, two semitones up: 149.8 BPM in E minor
    let mut v = crank("dm");
    v.bpm = 133.47;
    let f = flip(&req(Vocal::Audio(v), "house")).unwrap();
    assert_eq!(f.speed, "varispeed");
    assert_eq!(f.shift, 2.0);
    assert_eq!(f.key, Key::parse("em").unwrap());
    assert!((f.bpm - 149.81).abs() < 0.01, "{}", f.bpm);
    assert!(f.text.contains("do key lock deck=A on=false"), "a varispeed flip turns the key lock off");
    // 136 BPM: two up is past the range, so one up
    let mut v = crank("am");
    v.bpm = 136.0;
    let f = flip(&req(Vocal::Audio(v), "house")).unwrap();
    assert_eq!(f.shift, 1.0);
    assert_eq!(f.key, Key::parse("a#m").unwrap());
    // a 93.32 BPM vocal is too far from house to move like a turntable: it is key-locked into the range (on the double-time
    // grid, 186.64 stretched to 152: the smaller stretch), and says so
    let mut v = crank("am");
    v.bpm = 93.32;
    let f = flip(&req(Vocal::Audio(v), "house")).unwrap();
    assert_eq!(f.speed, "keylock");
    assert_eq!(f.grid_bpm, 186.64);
    assert_eq!(f.bpm, 152.0);
    assert_eq!(f.key, Key::parse("am").unwrap());
    assert!(f.warnings.iter().any(|w| w.contains("too far")));
    assert!(f.text.contains(" keylock"));
    assert!(!f.text.contains("do key lock deck=A on=false"));
}

#[test]
fn a_half_time_grid_keeps_a_70_bpm_vocal_as_it_is() {
    let mut v = crank("gm");
    v.bpm = 70.0;
    let f = flip(&req(Vocal::Audio(v), "dubstep")).unwrap();
    assert_eq!(f.grid_bpm, 140.0);
    assert_eq!(f.ratio, 1.0);
    assert!(f.text.contains("bpm 140 key gm"));
    // its 8-bar phrases are 16 bars on the doubled grid
    assert!(f.sections.iter().any(|s| s.phrase.as_deref() == Some("hook") && s.bars == 16));
}

#[test]
fn a_licensed_recording_is_not_private() {
    let mut v = crank("am");
    v.license = "cc0".into();
    let f = flip(&req(Vocal::Audio(v), "trap")).unwrap();
    assert!(!f.private);
    assert!(f.text.contains(" license cc0"));
    assert!(!f.text.contains("use restricted"));
    assert!(errors(&f.text).is_empty());
}

#[test]
fn bad_requests_say_what_to_write() {
    let mut v = crank("am");
    v.cid = "/home/me/vocal.wav".into();
    assert!(flip(&req(Vocal::Audio(v), "trap")).unwrap_err().contains("content address"));
    assert!(flip(&req(Vocal::Audio(crank("am")), "polka")).unwrap_err().contains("one of"));
    assert!(flip(&req(Vocal::Audio(crank("zz")), "trap")).unwrap_err().contains("not a key"));
    let f = flip(&req(Vocal::Audio(crank("")), "trap")).unwrap();
    assert!(f.warnings.iter().any(|w| w.contains("key is not known")));
    assert!(flip(&req(Vocal::Lyrics(LyricVocal::default()), "trap")).is_err());
}

#[test]
fn phrase_names_that_read_as_notes_or_words_are_renamed() {
    let mut v = crank("am");
    v.name = "a".into(); // reads as a note: the value is `vox`
    v.phrases = ["a", "dm", "intro", "hook", "hook", "i", "kick"].iter().enumerate().map(|(i, n)| Phrase { name: n.to_string(), at: i as f64 * 10.0, bars: 4, label: "active".into() }).collect();
    let f = flip(&req(Vocal::Audio(v), "trap")).unwrap();
    assert!(errors(&f.text).is_empty(), "{:?}\n{}", errors(&f.text), f.text);
    assert!(f.text.contains("let vox = stems"));
    let names: Vec<&str> = f.sections.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["intro", "a_v", "dm_v", "intro_v", "build", "hook", "hook_2", "i", "kick_v", "outro"]);
}
