//! Snapping is the grammar's (docs/blocks.md, "The piece model"): property tests over the corpus. For pseudo-random
//! (piece, place) pairs, a move is refused when `snap::accepts` says no; when it says yes the move is made only if the
//! program still reads, and either way the workspace's text reads afterwards. Undo puts each one back.

mod common;
use beatscript_blocks::generated::PieceKind;
use beatscript_blocks::model::{Place, SegKind, Tree};
use beatscript_blocks::{snap, Workspace};

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn pick(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

fn places(t: &Tree) -> Vec<Place> {
    let mut out = Vec::new();
    for (si, s) in t.stacks.iter().enumerate() {
        for i in 0..=s.items.len() {
            out.push(Place::Top { stack: si, index: i });
        }
    }
    for id in t.live() {
        for (seg, s) in t.get(id).segs.iter().enumerate() {
            if let SegKind::List { items, .. } | SegKind::Stack { items, .. } = &s.kind {
                for i in 0..=items.len() {
                    out.push(Place::In { parent: id, seg, index: i });
                }
            }
        }
    }
    out
}

fn reads(text: &str) -> bool {
    !djlive::parse::parse_with(text, &beatscript_blocks::env::env()).diagnostics.iter().any(|d| d.is_error())
}

#[test]
fn a_move_is_made_iff_the_grammar_takes_it_and_the_program_still_reads() {
    let corpus = common::corpus();
    let mut rng = Lcg(0x5eed);
    let (mut tried, mut accepted, mut made, mut refused_by_grammar) = (0, 0, 0, 0);
    for (name, src) in corpus.iter() {
        let mut ws = Workspace::from_text(src).unwrap();
        let t0 = ws.to_text();
        let cid0 = ws.cid();
        for _ in 0..40 {
            let t = ws.tree().clone();
            let movers: Vec<u32> = t.live().into_iter().filter(|id| t.get(*id).kind != PieceKind::Header && ws.draggable(*id) == Some(*id)).collect();
            let ps = places(&t);
            if movers.is_empty() || ps.is_empty() {
                break;
            }
            let m = movers[rng.pick(movers.len())];
            // half the time a place the grammar takes, half the time any place
            let fits: Vec<Place> = ps.iter().copied().filter(|p| snap::accepts(t.accepts_at(*p), t.get(m).kind, t.get(m).nt)).collect();
            let place = if rng.pick(2) == 0 && !fits.is_empty() { fits[rng.pick(fits.len())] } else { ps[rng.pick(ps.len())] };
            let inside = matches!(place, Place::In { parent, .. } if t.subtree(m).contains(&parent));
            let ok = snap::accepts(t.accepts_at(place), t.get(m).kind, t.get(m).nt) && !inside;
            let before = ws.to_text();
            let fx = ws.move_piece(m, place);
            tried += 1;
            if !ok {
                refused_by_grammar += 1;
                assert!(fx.snap_rejected, "{name}: a move the grammar refuses was made: {} -> {place:?}", beatscript_blocks::model::piece_text(&t, m));
                assert_eq!(ws.to_text(), before, "{name}: a refused move changed the text");
                continue;
            }
            accepted += 1;
            if fx.snap_rejected {
                assert_eq!(ws.to_text(), before, "{name}: a move that did not read changed the text");
            } else {
                assert!(reads(&ws.to_text()), "{name}: a move left a program that does not read:\n{}", ws.to_text());
                if ws.to_text() != before {
                    made += 1;
                }
                if ws.can_undo() {
                    ws.undo();
                    assert_eq!(ws.to_text(), before, "{name}: undo did not put the move back");
                }
            }
        }
        // every move undone: the program as read
        while ws.can_undo() {
            ws.undo();
        }
        assert_eq!(ws.to_text(), t0, "{name}");
        assert_eq!(ws.cid(), cid0, "{name}");
    }
    assert!(tried > 1000 && accepted > 300 && made > 100 && refused_by_grammar > 300, "tried {tried}, accepted {accepted}, made {made}, refused by the grammar {refused_by_grammar}");
}

#[test]
fn the_derivations_say_what_the_grammar_says() {
    assert!(snap::derives("line", "section"));
    assert!(snap::derives("line", "headed"));
    assert!(snap::derives("def_line", "headed"));
    assert!(snap::derives("pitem", "part"));
    assert!(snap::derives("term", "call"));
    assert!(snap::derives("term", "atom"));
    assert!(!snap::derives("pitem", "section"));
    assert!(!snap::derives("line", "part"));
    assert!(!snap::derives("term", "part"));
    assert!(!snap::derives("param", "atom"));
    assert!(!snap::derives("arg", "atom"), "a step is not a call's argument; a call is");
    assert!(snap::derives("arg", "call"));
    assert!(snap::accepts("line", PieceKind::Comment, "statement"));
    assert!(!snap::accepts("term", PieceKind::Comment, "statement"));
}

#[test]
fn every_palette_template_makes_a_program_that_reads() {
    let ws = Workspace::from_text("#! beatscript 2\ntempo 120\ndeck A: kick x ~ x ~\nsection a 4 bars {\n  deck A: kick x ~ x ~\n}\narrange a\n").unwrap();
    let p = ws.palette();
    assert_eq!(p.items.len(), 20, "every template builds");
    for (_, id) in &p.items {
        let text = beatscript_blocks::model::piece_text(&p.tree, *id);
        let k = p.tree.get(*id).kind;
        let prog = match k {
            k if k.is_statement() => format!("#! beatscript 2\n{text}\n"),
            PieceKind::Part => format!("#! beatscript 2\ndeck A: {text}\n"),
            PieceKind::Param => format!("#! beatscript 2\ndeck A: bass 1 ~ 1 ~ {text}\n"),
            _ => format!("#! beatscript 2\ndeck A: melody {text}\n"),
        };
        assert!(reads(&prog), "the palette's {text:?} reads in {prog:?}");
    }
}
