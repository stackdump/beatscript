//! The piece model: a program as a tree of pieces, read from the formatter's text and printed back to it.
//!
//! How nothing is lost. A workspace is read from `djlive::format::format`'s output, which is regular: one statement a
//! line, blocks indented two spaces, `}` on a line of its own. Every line becomes a piece, and every piece prints its own
//! text from its segments. A piece whose printed text is not exactly the line it was read from is not used: the line is a
//! **raw** piece instead, which prints the line as it was. The whole is checked the same way: if the tree does not print
//! the text it was read from, containers fall back to raw, and then every top-level chunk does. So `to_text()` of a
//! workspace nobody has touched is the formatted text, byte for byte, and its CID is the CID of the original program.

use crate::api::{Category, FieldKind, PieceId};
use crate::generated::PieceKind;
use std::collections::BTreeMap;

/// A segment of a piece: what it prints, in order.
#[derive(Clone, Debug, PartialEq)]
pub struct Seg {
    /// A space before it (when it is not the first thing printed on the line).
    pub sp: bool,
    pub kind: SegKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    /// Items side by side (a pattern's terms, a call's arguments).
    Row,
    /// Items one under another (a deck line's parts).
    Column,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SegKind {
    /// Fixed text: a keyword, punctuation.
    Kw(String),
    /// One child piece (a field, a pattern).
    Child(PieceId),
    /// Child pieces joined by `sep`, each one a piece the slot's nonterminal derives.
    List { items: Vec<PieceId>, sep: String, accepts: &'static str, dir: Dir },
    /// A block's body: statements, one a line, indented one step.
    Stack { items: Vec<PieceId>, accepts: &'static str },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub id: PieceId,
    pub kind: PieceKind,
    /// The grammar nonterminal the piece stands for: what a slot must derive to take it.
    pub nt: &'static str,
    pub segs: Vec<Seg>,
    /// A field's value; a raw piece's text (lines joined by `\n`, indented relative to the piece); a comment's or a
    /// header line's whole text.
    pub text: String,
    /// What native input edits it (fields, raw pieces, comments, headers).
    pub field: Option<FieldKind>,
    /// A statement's comment after its code (`# ...`), printed two spaces after it.
    pub comment: Option<String>,
    /// A container's comment on its `}` line.
    pub close_comment: Option<String>,
    /// A blank line before it.
    pub blank_before: bool,
    /// Glued after it: a compound term's `*2`, `?0.5`, `!`.
    pub suffix: String,
    /// A grid cell's hit before it was turned off (turning it on again puts it back).
    pub memo: String,
    /// The part's role, for a pattern (drum or tonal): which notes a cell may hold.
    pub role: String,
}

impl Piece {
    pub fn new(id: PieceId, kind: PieceKind, nt: &'static str) -> Piece {
        Piece {
            id,
            kind,
            nt,
            segs: Vec::new(),
            text: String::new(),
            field: None,
            comment: None,
            close_comment: None,
            blank_before: false,
            suffix: String::new(),
            memo: String::new(),
            role: String::new(),
        }
    }

    pub fn category(&self) -> Category {
        self.kind.category()
    }

    /// Is it a statement (stacks vertically, top notch and bottom tab)?
    pub fn is_statement(&self) -> bool {
        self.kind.is_statement()
    }

    pub fn children(&self) -> Vec<PieceId> {
        let mut out = Vec::new();
        for s in &self.segs {
            match &s.kind {
                SegKind::Child(c) => out.push(*c),
                SegKind::List { items, .. } | SegKind::Stack { items, .. } => out.extend(items.iter().copied()),
                SegKind::Kw(_) => {}
            }
        }
        out
    }
}

/// Where a piece sits: in which slot of which parent (or which top-level stack), at what index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// Top-level stack `stack`, index `index`.
    Top { stack: usize, index: usize },
    /// Segment `seg` of `parent` (a List or a Stack), index `index`.
    In { parent: PieceId, seg: usize, index: usize },
    /// Segment `seg` of `parent`, a single Child.
    Child { parent: PieceId, seg: usize },
}

/// A stack of statements on the canvas.
#[derive(Clone, Debug, PartialEq)]
pub struct TopStack {
    pub x: f32,
    pub y: f32,
    pub items: Vec<PieceId>,
}

/// All of a program's pieces.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Tree {
    pub pieces: BTreeMap<PieceId, Piece>,
    /// The `#!` header lines, in order, above everything.
    pub headers: Vec<PieceId>,
    /// The program's statements: every top-level stack, printed in order of position (top to bottom, then left to
    /// right). Stack 0 is where the text was read into.
    pub stacks: Vec<TopStack>,
    /// The text ends with a blank line before its end (kept as read).
    pub next_id: PieceId,
}

impl Tree {
    pub fn get(&self, id: PieceId) -> &Piece {
        &self.pieces[&id]
    }
    pub fn get_mut(&mut self, id: PieceId) -> &mut Piece {
        self.pieces.get_mut(&id).expect("a piece of this tree")
    }
    pub fn try_get(&self, id: PieceId) -> Option<&Piece> {
        self.pieces.get(&id)
    }

    pub fn alloc(&mut self, kind: PieceKind, nt: &'static str) -> PieceId {
        self.next_id += 1;
        let id = self.next_id;
        self.pieces.insert(id, Piece::new(id, kind, nt));
        id
    }

    pub fn field(&mut self, nt: &'static str, text: &str, kind: FieldKind) -> PieceId {
        let id = self.alloc(PieceKind::Field, nt);
        let p = self.get_mut(id);
        p.text = text.to_string();
        p.field = Some(kind);
        id
    }

    /// Every piece under `id`, itself first.
    pub fn subtree(&self, id: PieceId) -> Vec<PieceId> {
        let mut out = vec![id];
        let mut i = 0;
        while i < out.len() {
            if let Some(p) = self.try_get(out[i]) {
                out.extend(p.children());
            }
            i += 1;
        }
        out
    }

    /// Drop `id` and every piece under it from the arena (it must already be out of its slot).
    pub fn forget(&mut self, id: PieceId) {
        for c in self.subtree(id) {
            self.pieces.remove(&c);
        }
    }

    /// The order the top-level stacks print in.
    pub fn stack_order(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.stacks.len()).collect();
        order.sort_by(|a, b| {
            let (sa, sb) = (&self.stacks[*a], &self.stacks[*b]);
            sa.y.partial_cmp(&sb.y).unwrap_or(std::cmp::Ordering::Equal).then(sa.x.partial_cmp(&sb.x).unwrap_or(std::cmp::Ordering::Equal)).then(a.cmp(b))
        });
        order
    }

    /// Where `id` sits, if it sits anywhere.
    pub fn place_of(&self, id: PieceId) -> Option<Place> {
        for (si, s) in self.stacks.iter().enumerate() {
            if let Some(i) = s.items.iter().position(|x| *x == id) {
                return Some(Place::Top { stack: si, index: i });
            }
        }
        for p in self.pieces.values() {
            for (si, s) in p.segs.iter().enumerate() {
                match &s.kind {
                    SegKind::Child(c) if *c == id => return Some(Place::Child { parent: p.id, seg: si }),
                    SegKind::List { items, .. } | SegKind::Stack { items, .. } => {
                        if let Some(i) = items.iter().position(|x| *x == id) {
                            return Some(Place::In { parent: p.id, seg: si, index: i });
                        }
                    }
                    _ => {}
                }
            }
        }
        None
    }

    pub fn parent_of(&self, id: PieceId) -> Option<PieceId> {
        match self.place_of(id)? {
            Place::Top { .. } => None,
            Place::In { parent, .. } | Place::Child { parent, .. } => Some(parent),
        }
    }

    /// The list of items at a place (a top-level stack, or a List/Stack segment).
    pub fn items_at(&mut self, place: Place) -> Option<&mut Vec<PieceId>> {
        match place {
            Place::Top { stack, .. } => self.stacks.get_mut(stack).map(|s| &mut s.items),
            Place::In { parent, seg, .. } => match &mut self.pieces.get_mut(&parent)?.segs.get_mut(seg)?.kind {
                SegKind::List { items, .. } | SegKind::Stack { items, .. } => Some(items),
                _ => None,
            },
            Place::Child { .. } => None,
        }
    }

    /// The nonterminal a slot takes.
    pub fn accepts_at(&self, place: Place) -> &'static str {
        match place {
            Place::Top { .. } => "statement",
            Place::In { parent, seg, .. } | Place::Child { parent, seg } => match self.try_get(parent).and_then(|p| p.segs.get(seg)).map(|s| &s.kind) {
                Some(SegKind::List { accepts, .. }) | Some(SegKind::Stack { accepts, .. }) => accepts,
                _ => "",
            },
        }
    }

    /// Every piece that is printed (in the headers or under a top-level stack).
    pub fn live(&self) -> Vec<PieceId> {
        let mut out: Vec<PieceId> = self.headers.clone();
        for s in &self.stacks {
            for i in &s.items {
                out.extend(self.subtree(*i));
            }
        }
        out
    }

    /// Remove empty top-level stacks (but stack 0).
    pub fn tidy(&mut self) {
        let mut i = 1;
        while i < self.stacks.len() {
            if self.stacks[i].items.is_empty() {
                self.stacks.remove(i);
            } else {
                i += 1;
            }
        }
    }
}

// == Printing ==

/// Where each piece's text went in the printed program: byte ranges (a container's covers its whole block).
pub type Ranges = BTreeMap<PieceId, (usize, usize)>;

pub struct Printer<'a> {
    pub tree: &'a Tree,
    pub out: String,
    pub ranges: Ranges,
}

impl<'a> Printer<'a> {
    pub fn new(tree: &'a Tree) -> Printer<'a> {
        Printer { tree, out: String::new(), ranges: Ranges::new() }
    }

    pub fn program(mut self) -> (String, Ranges) {
        let t = self.tree;
        for h in &t.headers {
            let start = self.out.len();
            self.out.push_str(&t.get(*h).text);
            self.ranges.insert(*h, (start, self.out.len()));
            self.out.push('\n');
        }
        for si in t.stack_order() {
            for id in &t.stacks[si].items {
                self.stmt(*id, 0);
            }
        }
        (self.out, self.ranges)
    }

    fn indent(&mut self, depth: usize) {
        for _ in 0..depth {
            self.out.push_str("  ");
        }
    }

    /// A statement, with its line break(s).
    pub fn stmt(&mut self, id: PieceId, depth: usize) {
        let p = self.tree.get(id);
        if p.blank_before {
            self.out.push('\n');
        }
        let start = self.out.len();
        match p.kind {
            PieceKind::Raw | PieceKind::Comment if p.segs.is_empty() => {
                for (i, l) in p.text.split('\n').enumerate() {
                    if i > 0 {
                        self.out.push('\n');
                    }
                    if !l.is_empty() {
                        self.indent(depth);
                    }
                    self.out.push_str(l);
                }
                self.ranges.insert(id, (start, self.out.len()));
                self.out.push('\n');
            }
            _ => {
                self.indent(depth);
                let mut first = true;
                for (si, s) in p.segs.iter().enumerate() {
                    if let SegKind::Stack { items, .. } = &s.kind {
                        self.end_line(p.comment.as_deref());
                        for c in items {
                            self.stmt(*c, depth + 1);
                        }
                        self.indent(depth);
                        self.out.push('}');
                        // a foot: what follows the body's `}` on its line (an arrange block's `loop 4 then outro end`)
                        let mut first = false;
                        for f in &p.segs[si + 1..] {
                            self.seg(f, &mut first);
                        }
                        let end = self.out.len();
                        self.end_line(p.close_comment.as_deref());
                        self.ranges.insert(id, (start, end));
                        return;
                    }
                    self.seg(s, &mut first);
                }
                self.ranges.insert(id, (start, self.out.len()));
                self.end_line(p.comment.as_deref());
            }
        }
    }

    fn end_line(&mut self, comment: Option<&str>) {
        if let Some(c) = comment {
            self.out.push_str("  ");
            self.out.push_str(c);
        }
        self.out.push('\n');
    }

    fn seg(&mut self, s: &Seg, first: &mut bool) {
        let space = |me: &mut Printer, first: &mut bool| {
            if s.sp && !*first {
                me.out.push(' ');
            }
            *first = false;
        };
        match &s.kind {
            SegKind::Kw(k) => {
                space(self, first);
                self.out.push_str(k);
            }
            SegKind::Child(c) => {
                space(self, first);
                self.value(*c);
            }
            SegKind::List { items, sep, .. } => {
                if items.is_empty() {
                    return;
                }
                space(self, first);
                for (i, c) in items.iter().enumerate() {
                    if i > 0 {
                        self.out.push_str(sep);
                    }
                    self.value(*c);
                }
            }
            SegKind::Stack { .. } => {}
        }
    }

    /// A value piece, inline.
    pub fn value(&mut self, id: PieceId) {
        let p = self.tree.get(id);
        let start = self.out.len();
        if p.segs.is_empty() {
            self.out.push_str(&p.text);
        } else {
            let mut first = true;
            for s in &p.segs {
                self.seg(s, &mut first);
            }
        }
        self.out.push_str(&p.suffix);
        self.ranges.insert(id, (start, self.out.len()));
    }
}

/// The text of one piece on its own (a statement at depth 0 without its trailing newline, or a value).
pub fn piece_text(tree: &Tree, id: PieceId) -> String {
    let mut pr = Printer::new(tree);
    if tree.get(id).is_statement() {
        pr.stmt(id, 0);
        let mut s = pr.out;
        if s.ends_with('\n') {
            s.pop();
        }
        s
    } else {
        pr.value(id);
        pr.out
    }
}

pub fn print(tree: &Tree) -> (String, Ranges) {
    Printer::new(tree).program()
}
