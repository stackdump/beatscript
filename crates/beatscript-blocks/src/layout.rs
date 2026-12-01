//! Layout: the pieces placed in the world and drawn as a display list (docs/blocks.md, "The display list"). The shapes are
//! our own: a statement is a rounded slab with a notch on top and a tab below, a block (a section, a def, a deck line) is
//! a C with a mouth its body sits in, a field is a pill, a part a rounded row, a pattern a strip of step cells. The layout
//! also keeps what input needs: each piece's rectangle, the grid cells, and the places a dragged piece may snap to.

use crate::api::*;
use crate::generated::PieceKind;
use crate::metrics::text_width;
use crate::model::{Dir, Place, Seg, SegKind, Tree};
use std::collections::{BTreeMap, BTreeSet};

pub const FONT: f32 = 13.0;
pub const FIELD_FONT: f32 = 12.0;
pub const PAD: f32 = 8.0;
pub const GAP: f32 = 5.0;
pub const ROW_H: f32 = 34.0;
pub const PILL_H: f32 = 20.0;
pub const ARM: f32 = 16.0;
pub const FOOT: f32 = 16.0;
pub const NOTCH_X: f32 = 14.0;
pub const NOTCH_W: f32 = 18.0;
pub const NOTCH_D: f32 = 5.0;
pub const CELL_W: f32 = 16.0;
pub const CELL_H: f32 = 20.0;
pub const CELL_GAP: f32 = 2.0;
pub const BEAT_GAP: f32 = 4.0;
pub const LINE_H: f32 = 16.0;
pub const PALETTE_W: f32 = 344.0;
/// The palette folded to its tabs (a narrow viewport).
pub const PALETTE_TABS_W: f32 = 96.0;
pub const TRASH: f32 = 52.0;
/// The collapse toggle's room at the left of a piece that has one.
pub const CHEV_W: f32 = 14.0;
/// The breadcrumb bar of a focus, pinned to the top of the viewport (world units).
pub const CRUMB_BAR: f32 = 40.0;
/// A collapsed value says this much of its text.
const SUMMARY_CHARS: usize = 18;
/// Where stack 0 sits, right of the palette.
pub const ORIGIN: (f32, f32) = (PALETTE_W + 30.0, 20.0);

pub fn color(c: Category) -> Rgba {
    Rgba(match c {
        Category::Settings => 0xf2a33aff,
        Category::Structure => 0x9466e8ff,
        Category::Deck => 0x4c8df0ff,
        Category::Part => 0x2f9fb8ff,
        Category::Pattern => 0x4fae5bff,
        Category::Control => 0xe85d79ff,
        Category::Value => 0xc75fc9ff,
        Category::Comment => 0xe9e08fff,
        Category::Raw => 0xa3a8aeff,
        Category::Variable => 0xcddc39ff,
        Category::Label => 0x0000004d,
    })
}

/// The fill of a piece nested directly in one of its own colour (every other level), so nesting reads.
pub fn alternate(c: Rgba) -> Rgba {
    let ch = |s: u32| (((c.0 >> s) & 0xff) as f32 * 0.82) as u32;
    Rgba((ch(24) << 24) | (ch(16) << 16) | (ch(8) << 8) | (c.0 & 0xff))
}

pub fn darker(c: Rgba) -> Rgba {
    let ch = |s: u32| (((c.0 >> s) & 0xff) as f32 * 0.72) as u32;
    Rgba((ch(24) << 24) | (ch(16) << 16) | (ch(8) << 8) | 0xff)
}

fn ink_on(c: Category) -> Rgba {
    match c {
        Category::Comment | Category::Raw | Category::Variable => Rgba(0x1f2328ff),
        Category::Label => Rgba(0xffffffff),
        _ => Rgba(0xffffffff),
    }
}

pub const FIELD_FILL: Rgba = Rgba(0xffffffff);
pub const FIELD_INK: Rgba = Rgba(0x24292fff);
pub const CELL_OFF: Rgba = Rgba(0x0000002e);
pub const CELL_ON: Rgba = Rgba(0xffffffff);
pub const CELL_ACCENT: Rgba = Rgba(0xffd54fff);

pub fn highlight_color(k: HighlightKind) -> Rgba {
    Rgba(match k {
        HighlightKind::Error => 0xe5383bff,
        HighlightKind::Warning => 0xf5a623ff,
        HighlightKind::Snap => 0xffffffff,
        HighlightKind::Selected => 0x1f6feb_ff,
        HighlightKind::Drop => 0x1f6feb66,
        HighlightKind::Active => 0xffffffd0,
        HighlightKind::Sounding => 0xffd23fff,
    })
}

// == Paths ==

pub struct PathBuf(String);

fn f(v: f32) -> String {
    let r = (v * 10.0).round() / 10.0;
    if r == r.trunc() {
        format!("{}", r as i64)
    } else {
        format!("{r}")
    }
}

impl PathBuf {
    pub fn new() -> PathBuf {
        PathBuf(String::new())
    }
    pub fn m(&mut self, x: f32, y: f32) -> &mut Self {
        self.0.push_str(&format!("M{} {}", f(x), f(y)));
        self
    }
    pub fn l(&mut self, x: f32, y: f32) -> &mut Self {
        self.0.push_str(&format!(" L{} {}", f(x), f(y)));
        self
    }
    pub fn q(&mut self, cx: f32, cy: f32, x: f32, y: f32) -> &mut Self {
        self.0.push_str(&format!(" Q{} {} {} {}", f(cx), f(cy), f(x), f(y)));
        self
    }
    pub fn a(&mut self, r: f32, x: f32, y: f32) -> &mut Self {
        self.0.push_str(&format!(" A{} {} 0 0 1 {} {}", f(r), f(r), f(x), f(y)));
        self
    }
    pub fn z(&mut self) -> String {
        self.0.push_str(" Z");
        std::mem::take(&mut self.0)
    }
}

pub fn rounded(r: Rect, rad: f32) -> String {
    let rad = rad.min(r.h / 2.0).min(r.w / 2.0);
    let (x, y, w, h) = (r.x, r.y, r.w, r.h);
    PathBuf::new()
        .m(x + rad, y)
        .l(x + w - rad, y)
        .q(x + w, y, x + w, y + rad)
        .l(x + w, y + h - rad)
        .q(x + w, y + h, x + w - rad, y + h)
        .l(x + rad, y + h)
        .q(x, y + h, x, y + h - rad)
        .l(x, y + rad)
        .q(x, y, x + rad, y)
        .z()
}

pub fn pill(r: Rect) -> String {
    let rad = r.h / 2.0;
    if r.w <= r.h {
        return rounded(r, rad);
    }
    PathBuf::new().m(r.x + rad, r.y).l(r.x + r.w - rad, r.y).a(rad, r.x + r.w - rad, r.y + r.h).l(r.x + rad, r.y + r.h).a(rad, r.x + rad, r.y).z()
}

/// The top edge with its notch, left to right, from `x0` to `x1` at `y` (the notch at `nx`).
fn notch_lr(p: &mut PathBuf, nx: f32, y: f32) {
    p.l(nx, y).l(nx + 3.0, y + NOTCH_D).l(nx + NOTCH_W - 3.0, y + NOTCH_D).l(nx + NOTCH_W, y);
}

/// The bottom edge's tab, right to left, at `y` (the tab at `nx`).
fn tab_rl(p: &mut PathBuf, nx: f32, y: f32) {
    p.l(nx + NOTCH_W, y).l(nx + NOTCH_W - 3.0, y + NOTCH_D).l(nx + 3.0, y + NOTCH_D).l(nx, y);
}

/// A statement: notch on top, tab below. `hat`: a rounded top and no notch (the header).
pub fn slab(r: Rect, hat: bool) -> String {
    let (x, y, w, h) = (r.x, r.y, r.w, r.h);
    let rad = 4.0;
    let mut p = PathBuf::new();
    if hat {
        p.m(x, y + 10.0).q(x, y, x + 14.0, y).l(x + w - 14.0, y).q(x + w, y, x + w, y + 10.0);
    } else {
        p.m(x + rad, y);
        notch_lr(&mut p, x + NOTCH_X, y);
        p.l(x + w - rad, y).q(x + w, y, x + w, y + rad);
    }
    p.l(x + w, y + h - rad).q(x + w, y + h, x + w - rad, y + h);
    tab_rl(&mut p, x + NOTCH_X, y + h);
    p.l(x + rad, y + h).q(x, y + h, x, y + h - rad);
    if hat {
        p.l(x, y + 10.0);
    } else {
        p.l(x, y + rad).q(x, y, x + rad, y);
    }
    p.z()
}

/// A block: a C whose mouth (from `y + head` for `mouth`) holds its body. `notched_mouth`: the mouth's top has the tab a
/// statement in it locks onto.
pub fn c_block(r: Rect, head: f32, mouth: f32, notched_mouth: bool) -> String {
    let (x, y, w, h) = (r.x, r.y, r.w, r.h);
    let rad = 4.0;
    let my = y + head;
    let mb = my + mouth;
    let mut p = PathBuf::new();
    p.m(x + rad, y);
    notch_lr(&mut p, x + NOTCH_X, y);
    p.l(x + w - rad, y).q(x + w, y, x + w, y + rad).l(x + w, my - rad).q(x + w, my, x + w - rad, my);
    if notched_mouth {
        tab_rl(&mut p, x + ARM + NOTCH_X, my);
    }
    p.l(x + ARM + rad, my).q(x + ARM, my, x + ARM, my + rad).l(x + ARM, mb - rad).q(x + ARM, mb, x + ARM + rad, mb);
    if notched_mouth {
        notch_lr(&mut p, x + ARM + NOTCH_X, mb);
    }
    p.l(x + w - rad, mb).q(x + w, mb, x + w, mb + rad).l(x + w, y + h - rad).q(x + w, y + h, x + w - rad, y + h);
    tab_rl(&mut p, x + NOTCH_X, y + h);
    p.l(x + rad, y + h).q(x, y + h, x, y + h - rad).l(x, y + rad).q(x, y, x + rad, y);
    p.z()
}

pub fn rect_path(r: Rect) -> String {
    PathBuf::new().m(r.x, r.y).l(r.x + r.w, r.y).l(r.x + r.w, r.y + r.h).l(r.x, r.y + r.h).z()
}

// == Geometry kept for input ==

#[derive(Clone, Debug, PartialEq)]
pub struct CellHit {
    pub term: PieceId,
    pub pattern: PieceId,
    pub step: usize,
    pub rect: Rect,
}

/// A place a dragged piece may go: insertion at `place`, drawn as a bar from (x, y), `len` long (across for a statement or
/// a column, down for a row).
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub place: Place,
    pub accepts: &'static str,
    pub statement: bool,
    pub across: bool,
    pub x: f32,
    pub y: f32,
    pub len: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Geo {
    pub rects: BTreeMap<PieceId, Rect>,
    /// Paint order of the pieces (a later one is drawn over an earlier one).
    pub order: Vec<PieceId>,
    pub cells: Vec<CellHit>,
    pub targets: Vec<Target>,
    pub palette: Vec<(PieceId, Rect)>,
    pub palette_panel: Rect,
    /// The palette's group tabs: (group, rectangle).
    pub palette_tabs: Vec<(String, Rect)>,
    pub trash: Rect,
    pub stacks: Vec<Rect>,
    /// The collapse toggles: (piece, the rectangle a tap on toggles it in).
    pub toggles: Vec<(PieceId, Rect)>,
    /// The breadcrumb of a focus: (the piece a tap focuses, 0 for the program; its rectangle).
    pub crumbs: Vec<(PieceId, Rect)>,
}

impl Geo {
    /// The innermost piece at (x, y): the last drawn whose rectangle holds the point.
    pub fn piece_at(&self, x: f32, y: f32) -> Option<PieceId> {
        self.order.iter().rev().find(|id| self.rects.get(id).is_some_and(|r| r.contains(x, y))).copied()
    }
    pub fn cell_at(&self, x: f32, y: f32) -> Option<&CellHit> {
        self.cells.iter().find(|c| c.rect.contains(x, y))
    }
    pub fn toggle_at(&self, x: f32, y: f32) -> Option<PieceId> {
        self.toggles.iter().rev().find(|(_, r)| r.contains(x, y)).map(|(id, _)| *id)
    }
    pub fn crumb_at(&self, x: f32, y: f32) -> Option<PieceId> {
        self.crumbs.iter().find(|(_, r)| r.contains(x, y)).map(|(id, _)| *id)
    }
}

/// What layout needs beside the tree.
pub struct Ctx<'a> {
    pub tree: &'a Tree,
    pub marks: &'a BTreeMap<PieceId, HighlightKind>,
    pub selected: Option<PieceId>,
    /// The program's key (for nothing yet but labels).
    pub key: Option<String>,
    /// The transport's step within the bar.
    pub playhead: Option<u32>,
    /// The pieces drawn collapsed (a view state: the text does not change).
    pub collapsed: &'a BTreeSet<PieceId>,
    /// The focused piece: drawn open even when it is in `collapsed`.
    pub focus: Option<PieceId>,
    /// Draw collapse toggles (off for the palette's templates).
    pub toggles: bool,
    /// Follow: collapsed pieces held open because something in them sounds.
    pub opened: Option<&'a BTreeSet<PieceId>>,
    /// Follow: the containers playing now and the statements sounding now (drawn with an outline).
    pub active: Option<&'a BTreeSet<PieceId>>,
    pub sounding: Option<&'a BTreeSet<PieceId>>,
}

pub struct Layouter<'a> {
    cx: &'a Ctx<'a>,
    pub ops: Vec<Op>,
    pub geo: Geo,
    sizes: BTreeMap<PieceId, (f32, f32)>,
    /// Record geometry for input (off for the dragged pieces and the palette's insides).
    record: bool,
    /// Recording targets (off inside the palette and the dragged pieces).
    targets: bool,
    /// The categories of the values being placed, outermost first (to alternate a colour nested in itself).
    pub cats: Vec<Category>,
}

impl<'a> Layouter<'a> {
    pub fn new(cx: &'a Ctx<'a>) -> Layouter<'a> {
        Layouter { cx, ops: Vec::new(), geo: Geo::default(), sizes: BTreeMap::new(), record: true, targets: true, cats: Vec::new() }
    }

    fn t(&self) -> &'a Tree {
        self.cx.tree
    }

    // == measuring ==

    pub fn size(&mut self, id: PieceId) -> (f32, f32) {
        if let Some(s) = self.sizes.get(&id) {
            return *s;
        }
        let s = self.measure(id);
        self.sizes.insert(id, s);
        s
    }

    fn measure(&mut self, id: PieceId) -> (f32, f32) {
        let p = self.t().get(id);
        match p.kind {
            PieceKind::Raw | PieceKind::Comment | PieceKind::Header if p.segs.is_empty() => {
                let mono = p.kind == PieceKind::Raw;
                let lines: Vec<&str> = p.text.split('\n').collect();
                let w = lines.iter().map(|l| text_width(l, FIELD_FONT, mono)).fold(0.0, f32::max) + 2.0 * PAD + 4.0;
                (w.max(120.0), lines.len() as f32 * LINE_H + 12.0)
            }
            PieceKind::Field | PieceKind::RawValue => {
                let mono = !matches!(p.nt, "NAME" | "sexpr" | "role" | "deck");
                ((text_width(&p.text, FIELD_FONT, mono) + 14.0).max(22.0), PILL_H)
            }
            PieceKind::Pattern if self.is_grid(id) => {
                let n = self.grid_terms(id).len();
                (grid_width(n) + 8.0, CELL_H + 6.0)
            }
            _ if self.is_collapsed(id) => {
                let sw = text_width(&self.summary(id), FIELD_FONT, !p.is_statement());
                if p.is_statement() {
                    let head = self.body_seg(id).unwrap_or(p.segs.len());
                    let (hw, hh) = self.inline_size(id, 0, head);
                    ((hw + 2.0 * PAD + CHEV_W + GAP + sw).max(120.0), (hh + 12.0).max(ROW_H))
                } else {
                    (CHEV_W + 6.0 + sw + 10.0, PILL_H + 8.0)
                }
            }
            _ if p.is_statement() => self.measure_statement(id),
            _ => {
                let (w, h) = self.inline_size(id, 0, p.segs.len());
                (w + 12.0 + self.chev(id), h.max(PILL_H) + 8.0)
            }
        }
    }

    fn measure_statement(&mut self, id: PieceId) -> (f32, f32) {
        let p = self.t().get(id);
        if let Some(si) = p.segs.iter().position(|s| matches!(s.kind, SegKind::Stack { .. })) {
            let (hw, hh) = self.inline_size(id, 0, si);
            let head = (hh + 12.0).max(ROW_H);
            let (mut mw, mut mh) = (0.0f32, 0.0f32);
            if let SegKind::Stack { items, .. } = &p.segs[si].kind {
                for c in items.clone() {
                    let (w, h) = self.size(c);
                    mw = mw.max(w);
                    mh += h;
                }
            }
            let mh = mh.max(24.0);
            // a foot (an arrange block's tail) is a row of its own under the body
            let (fw, fh) = self.inline_size(id, si + 1, p.segs.len());
            let foot = if fw > 0.0 { (fh + 10.0).max(ROW_H - 6.0) } else { FOOT };
            ((hw + 2.0 * PAD + self.chev(id)).max(ARM + mw + 8.0).max(fw + 2.0 * PAD).max(170.0), head + mh + foot)
        } else if let Some(li) = p.segs.iter().position(|s| matches!(s.kind, SegKind::List { dir: Dir::Column, .. })) {
            let (hw, hh) = self.inline_size(id, 0, li);
            let head = (hh + 12.0).max(ROW_H);
            let (mut mw, mut mh) = (0.0f32, 4.0f32);
            if let SegKind::List { items, .. } = &p.segs[li].kind {
                for c in items.clone() {
                    let (w, h) = self.size(c);
                    mw = mw.max(w);
                    mh += h + 4.0;
                }
            }
            let (fw, fh) = self.inline_size(id, li + 1, p.segs.len());
            let foot = if fw > 0.0 { (fh + 10.0).max(ROW_H - 6.0) } else { FOOT };
            ((hw + 2.0 * PAD + self.chev(id)).max(ARM + mw + 8.0).max(fw + 2.0 * PAD).max(170.0), head + mh + foot)
        } else {
            let (w, h) = self.inline_size(id, 0, p.segs.len());
            ((w + 2.0 * PAD).max(120.0), (h + 12.0).max(ROW_H))
        }
    }

    /// The size of segs `[from, to)` of `id` laid side by side.
    fn inline_size(&mut self, id: PieceId, from: usize, to: usize) -> (f32, f32) {
        let segs = self.t().get(id).segs.clone();
        let (mut w, mut h) = (0.0f32, 0.0f32);
        let mut first = true;
        for s in segs.iter().take(to).skip(from) {
            let (sw, sh) = match &s.kind {
                SegKind::Kw(k) => (text_width(k, FONT, false), FONT),
                SegKind::Child(c) => self.size(*c),
                SegKind::List { items, sep, dir: Dir::Row, .. } => {
                    if items.is_empty() {
                        (0.0, 0.0)
                    } else {
                        let sepw = sep_width(sep);
                        let mut lw = 0.0f32;
                        let mut lh = 0.0f32;
                        for (i, c) in items.iter().enumerate() {
                            let (cw, ch) = self.size(*c);
                            lw += cw + if i > 0 { sepw } else { 0.0 };
                            lh = lh.max(ch);
                        }
                        (lw, lh)
                    }
                }
                _ => (0.0, 0.0),
            };
            if sw == 0.0 && sh == 0.0 {
                continue;
            }
            if !first {
                w += if s.sp { GAP } else { 2.0 };
            }
            first = false;
            w += sw;
            h = h.max(sh);
        }
        (w, h)
    }

    /// A pattern drawn as a grid of cells while every term is one single atom (`x`, `~`, a note, a scale degree, a Roman
    /// numeral, with its marks): a lit cell writes its pitch in it, so a cell hides no note and a pick leaves the grid a grid.
    /// Any other pattern (a group, an alternation, a call, a `$param`) is a row of term pieces, each with its text.
    pub fn is_grid(&self, id: PieceId) -> bool {
        let t = self.t();
        let terms = self.grid_terms(id);
        terms.len() >= 2 && terms.len() <= 32 && terms.iter().all(|c| t.get(*c).is_cell())
    }

    pub fn grid_terms(&self, id: PieceId) -> Vec<PieceId> {
        match self.t().get(id).segs.first().map(|s| &s.kind) {
            Some(SegKind::List { items, .. }) => items.clone(),
            _ => Vec::new(),
        }
    }

    // == collapsing ==

    /// The segment a container's body is in: a statement stack (a section, a def) or a column of values (a deck line's
    /// parts).
    fn body_seg(&self, id: PieceId) -> Option<usize> {
        self.t().get(id).segs.iter().position(|s| matches!(s.kind, SegKind::Stack { .. } | SegKind::List { dir: Dir::Column, .. }))
    }

    /// Has it a collapse toggle? A statement with a body that holds something, or a call, a cycle, a group or a pattern
    /// of terms that holds another piece of its own (not only fields): the nesting that makes a block hard to read.
    pub fn collapsible(&self, id: PieceId) -> bool {
        if !self.cx.toggles {
            return false;
        }
        let t = self.t();
        let p = t.get(id);
        match p.kind {
            _ if p.is_statement() => match self.body_seg(id).map(|i| &p.segs[i].kind) {
                Some(SegKind::Stack { items, .. }) | Some(SegKind::List { items, .. }) => !items.is_empty(),
                _ => false,
            },
            PieceKind::Call | PieceKind::Cycle | PieceKind::Group | PieceKind::Pattern => {
                if p.kind == PieceKind::Pattern && self.is_grid(id) {
                    return false;
                }
                // two or more pieces of its own inside (a group of notes is one: its pattern), so a toggle folds real nesting
                let inner = t.subtree(id).iter().skip(1).filter(|c| !matches!(t.get(**c).kind, PieceKind::Field | PieceKind::RawValue)).count();
                if inner < 2 {
                    return false;
                }
                // a pattern that is one collapsible term: that term has the toggle
                let kids = p.children();
                !(p.kind == PieceKind::Pattern && kids.len() == 1 && self.collapsible(kids[0]))
            }
            _ => false,
        }
    }

    /// Is it drawn collapsed (asked to be, has a toggle, and is not the focus)?
    pub fn is_collapsed(&self, id: PieceId) -> bool {
        self.cx.collapsed.contains(&id) && self.cx.focus != Some(id) && !self.cx.opened.is_some_and(|o| o.contains(&id)) && self.collapsible(id)
    }

    fn chev(&self, id: PieceId) -> f32 {
        if self.collapsible(id) {
            CHEV_W
        } else {
            0.0
        }
    }

    /// What a collapsed piece says: a value's text, shortened; a statement's count of what its body holds.
    fn summary(&self, id: PieceId) -> String {
        let t = self.t();
        let p = t.get(id);
        if p.is_statement() {
            let (n, noun) = match self.body_seg(id).map(|i| &p.segs[i].kind) {
                Some(SegKind::Stack { items, .. }) => (items.len(), "line"),
                Some(SegKind::List { items, accepts, .. }) => (items.len(), if *accepts == "pitem" { "part" } else { "item" }),
                _ => (0, "line"),
            };
            return format!("\u{2026} {n} {noun}{}", if n == 1 { "" } else { "s" });
        }
        let text = crate::model::piece_text(t, id);
        let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if flat.chars().count() > SUMMARY_CHARS {
            flat.chars().take(SUMMARY_CHARS - 1).collect::<String>() + "\u{2026}"
        } else {
            flat
        }
    }

    /// The toggle: a small triangle (down: open, right: collapsed) centred on (cx, cy), and the place a tap toggles it.
    fn chevron(&mut self, id: PieceId, cx: f32, cy: f32, collapsed: bool, cat: Category) {
        let d = if collapsed {
            PathBuf::new().m(cx - 2.5, cy - 4.5).l(cx + 3.5, cy).l(cx - 2.5, cy + 4.5).z()
        } else {
            PathBuf::new().m(cx - 4.5, cy - 2.5).l(cx + 4.5, cy - 2.5).l(cx, cy + 3.5).z()
        };
        let ink = ink_on(cat);
        let bbox = Rect::new(cx - 5.0, cy - 5.0, 10.0, 10.0);
        self.ops.push(Op::Path { piece_id: id, d, fill: ink, stroke: ink, stroke_width: 0.0, category: cat, bbox });
        if self.record {
            self.geo.toggles.push((id, Rect::new(cx - 8.0, cy - 10.0, 16.0, 20.0)));
        }
    }

    /// The fill of a value of category `cat` placed now: its colour, or the alternate when it sits directly in a value of
    /// its own colour an odd number of levels deep. The caller pops `cats` when the piece is placed.
    fn shade(&mut self, cat: Category) -> Rgba {
        let run = self.cats.iter().rev().take_while(|c| **c == cat).count();
        self.cats.push(cat);
        if run % 2 == 1 {
            alternate(color(cat))
        } else {
            color(cat)
        }
    }

    // == placing and drawing ==

    fn rec(&mut self, id: PieceId, r: Rect) {
        if self.record {
            self.geo.rects.insert(id, r);
            self.geo.order.push(id);
        }
    }

    fn bold(&mut self, id: PieceId, x: f32, cy: f32, s: &str, size: f32, color: Rgba) {
        self.ops.push(Op::Text { piece_id: id, x, y: cy + size * 0.35, text: s.to_string(), size, color, bold: true, mono: false });
    }

    /// Where a line's target that starts at seg `si` ends (exclusive): `master:`, `control:`, or `deck X:` (`deck`, the
    /// deck field, a glued `:`).
    fn label_end(&self, segs: &[Seg], si: usize) -> Option<usize> {
        match &segs.get(si)?.kind {
            SegKind::Kw(k) if k == "master:" || k == "control:" => Some(si + 1),
            SegKind::Kw(k) if k == "deck" => match (&segs.get(si + 1)?.kind, &segs.get(si + 2)?.kind) {
                (SegKind::Child(c), SegKind::Kw(colon)) if colon == ":" && self.t().get(*c).nt == "deck" => Some(si + 3),
                _ => None,
            },
            _ => None,
        }
    }

    /// The width of segs `[from, to)` as inline() lays them (the gaps between them included).
    fn span_width(&mut self, segs: &[Seg], from: usize, to: usize) -> f32 {
        let mut w = 0.0;
        for (i, s) in segs.iter().enumerate().take(to).skip(from) {
            let sw = match &s.kind {
                SegKind::Kw(k) => text_width(k, FONT, false),
                SegKind::Child(c) => self.size(*c).0,
                _ => 0.0,
            };
            if i > from {
                w += if s.sp { GAP } else { 2.0 };
            }
            w += sw;
        }
        w
    }

    fn text(&mut self, id: PieceId, x: f32, cy: f32, s: &str, size: f32, color: Rgba, mono: bool) {
        self.ops.push(Op::Text { piece_id: id, x, y: cy + size * 0.35, text: s.to_string(), size, color, bold: false, mono });
    }

    /// A field that is a variable: a `$name` (a def's parameter where it is used), or a def's parameter where it is declared.
    fn is_variable(&self, id: PieceId) -> bool {
        let t = self.t();
        let text = t.get(id).text.as_str();
        if text.strip_prefix('$').is_some_and(crate::vocab::is_name) {
            return true;
        }
        t.parent_of(id).is_some_and(|d| {
            let def = t.get(d);
            def.kind == PieceKind::Def && def.segs.iter().any(|s| matches!(&s.kind, SegKind::List { items, .. } if items.contains(&id)))
        })
    }

    fn path(&mut self, id: PieceId, d: String, fill: Rgba, cat: Category, bbox: Rect) {
        self.ops.push(Op::Path { piece_id: id, d, fill, stroke: darker(fill), stroke_width: 1.0, category: cat, bbox });
    }

    fn mark(&mut self, id: PieceId, d: &str) {
        let mut kinds: Vec<HighlightKind> = Vec::new();
        if let Some(k) = self.cx.marks.get(&id) {
            kinds.push(*k);
        }
        if self.cx.selected == Some(id) && self.record {
            kinds.push(HighlightKind::Selected);
        }
        if self.record && self.cx.active.is_some_and(|a| a.contains(&id)) {
            kinds.push(HighlightKind::Active);
        }
        if self.record && self.cx.sounding.is_some_and(|a| a.contains(&id)) {
            kinds.push(HighlightKind::Sounding);
        }
        for k in kinds {
            self.ops.push(Op::Highlight { piece_id: id, d: d.to_string(), kind: k, color: highlight_color(k) });
        }
    }

    /// Place a statement at (x, y); its height.
    pub fn statement(&mut self, id: PieceId, x: f32, y: f32) -> f32 {
        let (w, h) = self.size(id);
        let p = self.t().get(id).clone();
        let cat = p.category();
        let fill = color(cat);
        let r = Rect::new(x, y, w, h);
        self.rec(id, r);
        match p.kind {
            PieceKind::Raw | PieceKind::Comment if p.segs.is_empty() => {
                let d = slab(r, false);
                self.path(id, d.clone(), fill, cat, r);
                for (i, l) in p.text.split('\n').enumerate() {
                    let cy = y + 6.0 + LINE_H * (i as f32 + 0.5);
                    self.text(id, x + PAD + 2.0, cy, l, FIELD_FONT, ink_on(cat), p.kind == PieceKind::Raw);
                }
                self.mark(id, &d);
            }
            _ if self.is_collapsed(id) => {
                // one row: the head, then what the body holds
                let si = self.body_seg(id).unwrap_or(p.segs.len());
                let d = slab(r, false);
                self.path(id, d.clone(), fill, cat, r);
                self.chevron(id, x + PAD + 4.0, y + h / 2.0, true, cat);
                self.inline(id, 0, si, x + PAD + CHEV_W, y + h / 2.0, cat);
                let (hw, _) = self.inline_size(id, 0, si);
                let ink = ink_on(cat);
                let dim = Rgba((ink.0 & 0xffffff00) | 0xc8);
                let summary = self.summary(id);
                self.text(id, x + PAD + CHEV_W + hw + GAP, y + h / 2.0, &summary, FIELD_FONT, dim, false);
                self.mark(id, &d);
            }
            _ => {
                let cw = self.chev(id);
                if let Some(si) = p.segs.iter().position(|s| matches!(s.kind, SegKind::Stack { .. })) {
                    let (_, hh) = self.inline_size(id, 0, si);
                    let head = (hh + 12.0).max(ROW_H);
                    let (fw, fh) = self.inline_size(id, si + 1, p.segs.len());
                    let foot = if fw > 0.0 { (fh + 10.0).max(ROW_H - 6.0) } else { FOOT };
                    let mouth = h - head - foot;
                    let d = c_block(r, head, mouth, true);
                    self.path(id, d.clone(), fill, cat, r);
                    if cw > 0.0 {
                        self.chevron(id, x + PAD + 4.0, y + head / 2.0, false, cat);
                    }
                    self.inline(id, 0, si, x + PAD + cw, y + head / 2.0, cat);
                    if let SegKind::Stack { items, accepts } = &p.segs[si].kind {
                        let mut cy = y + head;
                        let mx = x + ARM;
                        for (i, c) in items.iter().enumerate() {
                            self.target(Place::In { parent: id, seg: si, index: i }, accepts, true, true, mx, cy, 120.0);
                            cy += self.statement(*c, mx, cy);
                        }
                        self.target(Place::In { parent: id, seg: si, index: items.len() }, accepts, true, true, mx, cy, 120.0);
                    }
                    if fw > 0.0 {
                        self.inline(id, si + 1, p.segs.len(), x + PAD, y + h - foot / 2.0, cat);
                    }
                    self.mark(id, &d);
                } else if let Some(li) = p.segs.iter().position(|s| matches!(s.kind, SegKind::List { dir: Dir::Column, .. })) {
                    let (_, hh) = self.inline_size(id, 0, li);
                    let head = (hh + 12.0).max(ROW_H);
                    let (fw, fh) = self.inline_size(id, li + 1, p.segs.len());
                    let foot = if fw > 0.0 { (fh + 10.0).max(ROW_H - 6.0) } else { FOOT };
                    let mouth = h - head - foot;
                    let d = c_block(r, head, mouth, false);
                    self.path(id, d.clone(), fill, cat, r);
                    if cw > 0.0 {
                        self.chevron(id, x + PAD + 4.0, y + head / 2.0, false, cat);
                    }
                    self.inline(id, 0, li, x + PAD + cw, y + head / 2.0, cat);
                    if let SegKind::List { items, accepts, .. } = &p.segs[li].kind {
                        let mut cy = y + head + 4.0;
                        let mx = x + ARM;
                        for (i, c) in items.iter().enumerate() {
                            self.target(Place::In { parent: id, seg: li, index: i }, accepts, false, true, mx, cy - 2.0, 160.0);
                            let (_, ch) = self.size(*c);
                            self.value(*c, mx, cy);
                            cy += ch + 4.0;
                        }
                        self.target(Place::In { parent: id, seg: li, index: items.len() }, accepts, false, true, mx, cy - 2.0, 160.0);
                    }
                    if fw > 0.0 {
                        self.inline(id, li + 1, p.segs.len(), x + PAD, y + h - foot / 2.0, cat);
                    }
                    self.mark(id, &d);
                } else {
                    let d = slab(r, false);
                    self.path(id, d.clone(), fill, cat, r);
                    self.inline(id, 0, p.segs.len(), x + PAD, y + h / 2.0, cat);
                    self.mark(id, &d);
                }
                if let Some(c) = &p.comment {
                    self.text(id, x + w + 8.0, y + 16.0, c, FIELD_FONT, Rgba(0x6e7781ff), false);
                }
            }
        }
        h
    }

    /// The header lines, as one hat on top of stack 0; its height.
    pub fn headers(&mut self, x: f32, y: f32) -> f32 {
        let hs = self.t().headers.clone();
        if hs.is_empty() {
            return 0.0;
        }
        let mut w: f32 = 160.0;
        for h in &hs {
            w = w.max(text_width(&self.t().get(*h).text, FIELD_FONT, false) + 2.0 * PAD + 14.0);
        }
        let h = hs.len() as f32 * (LINE_H + 4.0) + 20.0;
        let r = Rect::new(x, y, w, h);
        let fill = color(Category::Comment);
        self.path(0, slab(r, true), fill, Category::Comment, r);
        for (i, hid) in hs.iter().enumerate() {
            let line = Rect::new(x + PAD, y + 12.0 + i as f32 * (LINE_H + 4.0), w - 2.0 * PAD, LINE_H + 2.0);
            self.rec(*hid, line);
            let text = self.t().get(*hid).text.clone();
            self.text(*hid, line.x + 4.0, line.y + line.h / 2.0, &text, FIELD_FONT, ink_on(Category::Comment), false);
            if let Some(k) = self.cx.marks.get(hid) {
                let k = *k;
                self.ops.push(Op::Highlight { piece_id: *hid, d: rounded(line, 3.0), kind: k, color: highlight_color(k) });
            }
        }
        h
    }

    /// Segs `[from, to)` of `id` side by side from x, centred on cy.
    fn inline(&mut self, id: PieceId, from: usize, to: usize, x: f32, cy: f32, cat: Category) {
        let segs = self.t().get(id).segs.clone();
        let mut cx = x;
        let mut first = true;
        let mut label_end = 0usize;
        for (si, s) in segs.iter().enumerate().take(to).skip(from) {
            let (sw, _) = match &s.kind {
                SegKind::Kw(k) => (text_width(k, FONT, false), FONT),
                SegKind::Child(c) => self.size(*c),
                SegKind::List { items, .. } if items.is_empty() => {
                    if let SegKind::List { accepts, .. } = &s.kind {
                        if matches!(*accepts, "param" | "arg" | "term" | "sexpr") {
                            self.target(Place::In { parent: id, seg: si, index: 0 }, accepts, false, false, cx + 2.0, cy - PILL_H / 2.0, PILL_H);
                        }
                    }
                    (0.0, 0.0)
                }
                SegKind::List { .. } => (1.0, 1.0),
                _ => (0.0, 0.0),
            };
            if sw == 0.0 {
                continue;
            }
            if !first {
                cx += if s.sp { GAP } else { 2.0 };
            }
            first = false;
            if let Some(end) = self.label_end(&segs, si).filter(|e| *e <= to) {
                // the line's target: a dark tab behind it, its words bold, the deck in it a word (still a field to tap)
                let w = self.span_width(&segs, si, end);
                let r = Rect::new(cx - 4.0, cy - PILL_H / 2.0, w + 8.0, PILL_H);
                self.ops.push(Op::Path { piece_id: id, d: rounded(r, 5.0), fill: color(Category::Label), stroke: Rgba(0x00000000), stroke_width: 0.0, category: Category::Label, bbox: r });
                label_end = end;
            }
            let in_label = si < label_end;
            match &s.kind {
                SegKind::Kw(k) if in_label => {
                    self.bold(id, cx, cy, k, FONT, ink_on(Category::Label));
                    cx += sw;
                }
                SegKind::Child(c) if in_label => {
                    let (cw, ch) = self.size(*c);
                    let r = Rect::new(cx, cy - ch / 2.0, cw, ch);
                    self.rec(*c, r);
                    let text = self.t().get(*c).text.clone();
                    let ink = if self.is_variable(*c) { color(Category::Variable) } else { ink_on(Category::Label) };
                    self.bold(*c, cx + (cw - text_width(&text, FONT, false)) / 2.0, cy, &text, FONT, ink);
                    self.mark(*c, &pill(r));
                    cx += sw;
                }
                SegKind::Kw(k) => {
                    self.text(id, cx, cy, k, FONT, ink_on(cat), false);
                    cx += sw;
                }
                SegKind::Child(c) => {
                    let (_, ch) = self.size(*c);
                    self.value(*c, cx, cy - ch / 2.0);
                    cx += sw;
                }
                SegKind::List { items, sep, accepts, .. } => {
                    let sepw = sep_width(sep);
                    let mut lh = 0.0f32;
                    for c in items {
                        lh = lh.max(self.size(*c).1);
                    }
                    for (i, c) in items.iter().enumerate() {
                        if i > 0 {
                            if sepw > 6.0 {
                                self.text(id, cx + 1.0, cy, sep.trim(), FONT, ink_on(cat), false);
                            }
                            cx += sepw;
                        }
                        self.target(Place::In { parent: id, seg: si, index: i }, accepts, false, false, cx - 1.0, cy - lh / 2.0, lh);
                        let (cw, ch) = self.size(*c);
                        self.value(*c, cx, cy - ch / 2.0);
                        cx += cw;
                    }
                    self.target(Place::In { parent: id, seg: si, index: items.len() }, accepts, false, false, cx + 1.0, cy - lh / 2.0, lh);
                }
                _ => {}
            }
        }
    }

    /// Place a value piece with its top-left at (x, y).
    pub fn value(&mut self, id: PieceId, x: f32, y: f32) {
        let (w, h) = self.size(id);
        let p = self.t().get(id).clone();
        let r = Rect::new(x, y, w, h);
        self.rec(id, r);
        match p.kind {
            PieceKind::Field | PieceKind::RawValue => {
                let d = pill(r);
                let cat = if p.kind == PieceKind::RawValue {
                    Category::Raw
                } else if self.is_variable(id) {
                    Category::Variable
                } else {
                    Category::Value
                };
                let (fill, ink) = if cat == Category::Value { (FIELD_FILL, FIELD_INK) } else { (color(cat), ink_on(cat)) };
                self.path(id, d.clone(), fill, cat, r);
                let mono = !matches!(p.nt, "NAME" | "sexpr" | "role" | "deck");
                self.text(id, x + 7.0, y + h / 2.0, &p.text, FIELD_FONT, ink, mono);
                self.mark(id, &d);
            }
            PieceKind::Pattern if self.is_grid(id) => {
                let d = rounded(r, 4.0);
                let cat = Category::Pattern;
                let fill = self.shade(cat);
                self.cats.pop();
                self.path(id, d.clone(), fill, cat, r);
                let terms = self.grid_terms(id);
                for (i, term) in terms.iter().enumerate() {
                    let cx = x + 4.0 + cell_x(i);
                    let cr = Rect::new(cx, y + 3.0, CELL_W, CELL_H);
                    let tp = self.t().get(*term);
                    let on = !tp.text.starts_with('~');
                    let accent = tp.text.contains('!');
                    self.ops.push(Op::Cell {
                        piece_id: *term,
                        step: i as u8,
                        x: cr.x,
                        y: cr.y,
                        w: cr.w,
                        h: cr.h,
                        on,
                        accent,
                        playing: self.cx.playhead.is_some_and(|p| p as usize % terms.len().max(1) == i),
                        color: if accent { CELL_ACCENT } else if on { CELL_ON } else { CELL_OFF },
                        label: cell_label(&tp.text),
                    });
                    if self.record {
                        self.geo.cells.push(CellHit { term: *term, pattern: id, step: i, rect: cr });
                        self.geo.rects.insert(*term, cr);
                        self.geo.order.push(*term);
                    }
                    if let Some(k) = self.cx.marks.get(term) {
                        let k = *k;
                        self.ops.push(Op::Highlight { piece_id: *term, d: rounded(cr, 3.0), kind: k, color: highlight_color(k) });
                    }
                }
                self.mark(id, &d);
            }
            _ if self.is_collapsed(id) => {
                let cat = p.category();
                let d = rounded(r, 6.0);
                let fill = self.shade(cat);
                self.cats.pop();
                self.path(id, d.clone(), fill, cat, r);
                self.chevron(id, x + 6.0 + 4.0, y + h / 2.0, true, cat);
                let summary = self.summary(id);
                self.text(id, x + 6.0 + CHEV_W, y + h / 2.0, &summary, FIELD_FONT, ink_on(cat), true);
                self.mark(id, &d);
            }
            _ => {
                let cat = p.category();
                let d = if p.kind == PieceKind::Part { part_shape(r) } else { rounded(r, if p.kind == PieceKind::Param { h / 2.0 } else { 6.0 }) };
                let fill = self.shade(cat);
                self.path(id, d.clone(), fill, cat, r);
                let cw = self.chev(id);
                if cw > 0.0 {
                    self.chevron(id, x + 6.0 + 4.0, y + h / 2.0, false, cat);
                }
                self.inline(id, 0, p.segs.len(), x + 6.0 + cw, y + h / 2.0, cat);
                self.cats.pop();
                if !p.suffix.is_empty() {
                    self.text(id, x + w - 6.0 - text_width(&p.suffix, FIELD_FONT, true), y + h / 2.0, &p.suffix, FIELD_FONT, ink_on(cat), true);
                }
                self.mark(id, &d);
            }
        }
    }

    fn target(&mut self, place: Place, accepts: &'static str, statement: bool, across: bool, x: f32, y: f32, len: f32) {
        if self.record && self.targets {
            self.geo.targets.push(Target { place, accepts, statement, across, x, y, len });
        }
    }

    /// Place a top-level stack (index `si`) at its position; the rectangle it covers.
    pub fn stack(&mut self, si: usize) -> Rect {
        let s = self.t().stacks[si].clone();
        let mut y = s.y;
        let mut r = Rect::new(s.x, s.y, 0.0, 0.0);
        if si == 0 {
            let h = self.headers(s.x, y);
            if h > 0.0 {
                r = r.union(&Rect::new(s.x, y, 160.0, h));
            }
            y += h;
        }
        for (i, id) in s.items.iter().enumerate() {
            self.target(Place::Top { stack: si, index: i }, "line", true, true, s.x, y, 120.0);
            let (w, h) = self.size(*id);
            self.statement(*id, s.x, y);
            r = r.union(&Rect::new(s.x, y, w, h + NOTCH_D));
            y += h;
        }
        self.target(Place::Top { stack: si, index: s.items.len() }, "line", true, true, s.x, y, 120.0);
        r
    }

    /// Lay a piece out where nothing records it (a dragged piece, a palette item); its size.
    pub fn ghost(&mut self, id: PieceId, x: f32, y: f32, record: bool) -> (f32, f32) {
        let (rec, tg) = (self.record, self.targets);
        self.record = record;
        self.targets = false;
        let s = self.size(id);
        if self.t().get(id).is_statement() {
            self.statement(id, x, y);
        } else {
            self.value(id, x, y);
        }
        self.record = rec;
        self.targets = tg;
        s
    }
}

fn sep_width(sep: &str) -> f32 {
    match sep {
        " " => GAP,
        ", " => 8.0,
        " | " => 12.0,
        _ => text_width(sep, FONT, false),
    }
}

fn part_shape(r: Rect) -> String {
    // a rounded row with a plug on its left: the part plugs into its deck line
    let (x, y, w, h) = (r.x, r.y, r.w, r.h);
    let rad = 6.0;
    let py = y + h / 2.0;
    PathBuf::new()
        .m(x + rad, y)
        .l(x + w - rad, y)
        .q(x + w, y, x + w, y + rad)
        .l(x + w, y + h - rad)
        .q(x + w, y + h, x + w - rad, y + h)
        .l(x + rad, y + h)
        .q(x, y + h, x, y + h - rad)
        .l(x, py + 5.0)
        .l(x - 4.0, py + 3.0)
        .l(x - 4.0, py - 3.0)
        .l(x, py - 5.0)
        .l(x, y + rad)
        .q(x, y, x + rad, y)
        .z()
}

/// What a lit cell writes in itself: the atom without its marks (`c3^` is `c3`, `V7/3` is `V7/3`); nothing for a rest or a
/// plain hit (`x`, `x!`, `x:3`).
pub fn cell_label(text: &str) -> String {
    let core = text.split(':').next().unwrap_or("").trim_end_matches(|c: char| "!^&.".contains(c));
    if core == "x" || core == "~" || core.is_empty() {
        String::new()
    } else {
        core.to_string()
    }
}

pub fn cell_x(i: usize) -> f32 {
    i as f32 * (CELL_W + CELL_GAP) + (i / 4) as f32 * BEAT_GAP
}

pub fn grid_width(n: usize) -> f32 {
    if n == 0 {
        0.0
    } else {
        cell_x(n - 1) + CELL_W
    }
}
