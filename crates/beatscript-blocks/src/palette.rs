//! The palette: template pieces drawn down the left of the viewport. Dragging one grafts a copy of it into the program
//! (new ids); the templates themselves never change and are never printed. They live in a tree of their own whose ids
//! start at [`PALETTE_BASE`], so they cannot meet a program's ids.

use crate::build;
use crate::generated::PieceKind;
use crate::model::{Piece, Seg, SegKind, Tree};
use crate::api::PieceId;

pub const PALETTE_BASE: PieceId = 1 << 30;

/// (group title, template text, what the text is)
const TEMPLATES: &[(&str, &str, Tpl)] = &[
    ("Settings", "tempo 120", Tpl::Statement),
    ("Settings", "key am", Tpl::Statement),
    ("Settings", "swing 0.1", Tpl::Statement),
    ("Blocks", "section verse 8 bars {\n}\n", Tpl::Block),
    ("Blocks", "repeat 4 every 4 bars {\n}\n", Tpl::Block),
    ("Blocks", "let groove = x ~ x ~ x ~ x ~", Tpl::Statement),
    ("Blocks", "arrange verse", Tpl::Statement),
    ("Blocks", "arrange {\n  verse\n  ~ groove thin 0.25\n} loop 2 then end\n", Tpl::Block),
    ("Deck", "deck A: kick x ~ ~ ~ x ~ ~ ~", Tpl::Statement),
    ("Parts", "snare ~ ~ ~ ~ x ~ ~ ~", Tpl::Part),
    ("Parts", "hihat x x x x x x x x", Tpl::Part),
    ("Parts", "bass 1 ~ ~ 1 ~ 5 ~ ~", Tpl::Part),
    ("Patterns", "e(3, 8)", Tpl::Term),
    ("Patterns", "<1 3 5>", Tpl::Term),
    ("Patterns", "markov(0.5, 7)", Tpl::Term),
    ("Params", "vel=70..100", Tpl::Param),
    ("Params", "inst=bass", Tpl::Param),
    ("Params", "kit=drums", Tpl::Param),
    ("Mix", "master: filter lp 1k -> 8k over 8 bars", Tpl::Statement),
    ("Mix", "master: reverb 0.2", Tpl::Statement),
    ("Notes", "# a note", Tpl::Comment),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tpl {
    Statement,
    Block,
    Part,
    Term,
    Param,
    Comment,
}

pub struct Palette {
    pub tree: Tree,
    /// (group, template piece)
    pub items: Vec<(&'static str, PieceId)>,
}

impl Palette {
    pub fn new() -> Palette {
        let mut t = Tree { next_id: PALETTE_BASE, ..Tree::default() };
        let mut items = Vec::new();
        for (group, text, tpl) in TEMPLATES {
            let id = match tpl {
                Tpl::Statement => build::statement(&mut t, text),
                Tpl::Block => {
                    let sub = build::build_mode(text, &[], build::Mode::Full);
                    sub.stacks[0].items.first().map(|i| graft(&sub, *i, &mut t))
                }
                Tpl::Part => build::part(&mut t, text),
                Tpl::Term => build::term(&mut t, text, ""),
                Tpl::Param => build::param(&mut t, text, ""),
                Tpl::Comment => {
                    let id = t.alloc(PieceKind::Comment, "statement");
                    t.get_mut(id).text = text.to_string();
                    t.get_mut(id).field = Some(crate::api::FieldKind::Text);
                    Some(id)
                }
            };
            if let Some(id) = id {
                items.push((*group, id));
            }
        }
        Palette { tree: t, items }
    }

    pub fn contains(&self, id: PieceId) -> bool {
        id >= PALETTE_BASE
    }

    /// The template item a palette piece belongs to (the piece itself or the template it is inside).
    pub fn item_of(&self, id: PieceId) -> Option<PieceId> {
        self.items.iter().map(|(_, i)| *i).find(|i| self.tree.subtree(*i).contains(&id))
    }
}

impl Default for Palette {
    fn default() -> Self {
        Palette::new()
    }
}

/// A copy of `src`'s piece `id` (and everything under it) in `dst`, with new ids; the copy's id.
pub fn graft(src: &Tree, id: PieceId, dst: &mut Tree) -> PieceId {
    let p = src.get(id).clone();
    let nid = dst.alloc(p.kind, p.nt);
    let segs: Vec<Seg> = p
        .segs
        .iter()
        .map(|s| Seg {
            sp: s.sp,
            kind: match &s.kind {
                SegKind::Kw(k) => SegKind::Kw(k.clone()),
                SegKind::Child(c) => SegKind::Child(graft(src, *c, dst)),
                SegKind::List { items, sep, accepts, dir } => SegKind::List { items: items.iter().map(|c| graft(src, *c, dst)).collect(), sep: sep.clone(), accepts, dir: *dir },
                SegKind::Stack { items, accepts } => SegKind::Stack { items: items.iter().map(|c| graft(src, *c, dst)).collect(), accepts },
            },
        })
        .collect();
    let np: &mut Piece = dst.get_mut(nid);
    *np = Piece { id: nid, segs, ..p };
    nid
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Viewport;
    use crate::layout::PALETTE_W;
    use crate::workspace::Workspace;

    /// Every template, laid out in its palette group, fits the pane with 16px of margin each side.
    #[test]
    fn every_palette_item_fits_the_pane() {
        let mut ws = Workspace::from_text("#! beatscript 2\n").unwrap();
        let groups: Vec<&str> = {
            let mut g: Vec<&str> = Vec::new();
            for (n, _) in &ws.palette().items {
                if !g.contains(n) {
                    g.push(n);
                }
            }
            g
        };
        let mut seen = 0;
        for g in groups {
            ws.set_palette_group(g);
            ws.layout(Viewport { x: 0.0, y: 0.0, w: 1200.0, h: 800.0, scale: 1.0, play: None });
            for (_, r) in &ws.geometry().palette {
                seen += 1;
                assert!(r.w <= PALETTE_W - 32.0, "{g}: a palette item is {} wide, the pane holds {}", r.w, PALETTE_W - 32.0);
            }
        }
        assert_eq!(seen, ws.palette().items.len(), "every palette item was laid out");
    }
}
