//! The workspace: a program as pieces, and everything a host asks of it (docs/blocks.md).
//!
//! Every change goes the same way: the tree is copied (the undo step), changed, printed, and the text it prints is read
//! back by the parser. A change whose text does not read is not made: the copy is put back and `Effects.error` says why.
//! So a workspace's text always reads.

use crate::api::*;
use crate::generated::PieceKind;
use crate::layout::{self, Ctx, Geo, Layouter, Target};
use crate::model::{print, Place, Ranges, SegKind, TopStack, Tree};
use crate::palette::{graft, Palette};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

/// The breadcrumb bar's back and forward buttons are hit like crumbs, under these ids (no piece has one).
const NAV_BACK: PieceId = u32::MAX - 1;
const NAV_FORWARD: PieceId = u32::MAX;
/// How far a pointer moves before a press is a drag.
const DRAG_SLOP: f32 = 5.0;
/// How close a dragged piece must be to a place to snap there.
const SNAP_X: f32 = 70.0;
const SNAP_Y: f32 = 26.0;

#[derive(Clone, Debug)]
struct Drag {
    items: Vec<PieceId>,
    statement: bool,
    before: Tree,
    dx: f32,
    dy: f32,
    x: f32,
    y: f32,
    h: f32,
    target: Option<Target>,
    over_trash: bool,
    /// Where it was taken from (none for a palette piece).
    origin: Option<Place>,
}

#[derive(Clone, Debug)]
struct Press {
    x0: f32,
    y0: f32,
    piece: Option<PieceId>,
    cell: Option<layout::CellHit>,
    palette_item: Option<PieceId>,
    drag: Option<Drag>,
    /// A press on a collapse toggle (it never drags).
    toggle: Option<PieceId>,
    /// A press on a breadcrumb: the piece it focuses (0: the program).
    crumb: Option<PieceId>,
}

pub struct Workspace {
    pub(crate) tree: Tree,
    /// The text the tree prints, and where each piece went in it.
    pub(crate) text: String,
    pub(crate) ranges: Ranges,
    palette: Palette,
    show_palette: bool,
    /// Draw the trash (a bin). A phone's sheet turns it off.
    show_trash: bool,
    palette_group: String,
    geo: Geo,
    last_vp: Viewport,
    undo: Vec<Tree>,
    redo: Vec<Tree>,
    presses: BTreeMap<u32, Press>,
    selected: Option<PieceId>,
    /// The step the transport is on (0-based within the bar), for `Cell.playing`.
    playhead: Option<u32>,
    /// On a narrow viewport the palette is its tabs until one is tapped.
    palette_open: bool,
    /// The host asked for the palette's tabs whatever the viewport's width (`set_palette_tabs`).
    palette_tabs: bool,
    diag_cache: RefCell<Option<(String, Diagnostics)>>,
    /// The piece the view is focused on (only it is laid out); none: the program.
    focus: Option<PieceId>,
    /// The deepest piece of the branch the view is on (its breadcrumb's dimmed crumbs): kept while the focus moves up it or down it again, dropped when the view goes down another branch.
    trail: Option<PieceId>,
    /// The views visited, oldest first (None: the whole program), and where the view is in them: back and forward step through it. View state only: not the text, not undo.
    hist: Vec<Option<PieceId>>,
    hist_at: usize,
    /// The pieces drawn collapsed. A view state, like the camera: the text and the CID never depend on it.
    collapsed: BTreeSet<PieceId>,
    /// Follow: what plays now (containers), what sounds now (statements), the collapsed pieces held open for it, and those
    /// the user folded again while follow held them open (left folded until follow no longer needs them).
    follow_active: BTreeSet<PieceId>,
    follow_sounding: BTreeSet<PieceId>,
    follow_open: BTreeSet<PieceId>,
    follow_shut: BTreeSet<PieceId>,
}

impl Workspace {
    pub fn from_text(src: &str) -> Result<Workspace, Diagnostics> {
        let env = crate::env::env();
        let text = djlive::format::format(src, &env).map_err(|ds| crate::env::diags_of(&ds, src))?;
        let parsed = djlive::parse::parse_with(&text, &env);
        let comments: Vec<(usize, usize)> = parsed.comments.iter().map(|s| (s.start, s.end)).collect();
        let mut tree = crate::build::build(&text, &comments);
        if let Some(s) = tree.stacks.first_mut() {
            (s.x, s.y) = layout::ORIGIN;
        }
        let mut ws = Workspace {
            tree,
            text: String::new(),
            ranges: Ranges::new(),
            palette: Palette::new(),
            show_palette: true,
            show_trash: true,
            palette_group: "Settings".into(),
            geo: Geo::default(),
            last_vp: Viewport { x: 0.0, y: 0.0, w: 1024.0, h: 768.0, scale: 1.0, play: None },
            undo: Vec::new(),
            redo: Vec::new(),
            presses: BTreeMap::new(),
            selected: None,
            playhead: None,
            palette_open: false,
            palette_tabs: false,
            diag_cache: RefCell::new(None),
            focus: None,
            trail: None,
            hist: vec![None],
            hist_at: 0,
            collapsed: BTreeSet::new(),
            follow_active: BTreeSet::new(),
            follow_sounding: BTreeSet::new(),
            follow_open: BTreeSet::new(),
            follow_shut: BTreeSet::new(),
        };
        ws.reprint();
        ws.relayout();
        Ok(ws)
    }

    pub(crate) fn reprint(&mut self) {
        let (t, r) = print(&self.tree);
        self.text = t;
        self.ranges = r;
    }

    pub fn to_text(&self) -> String {
        self.text.clone()
    }

    pub fn cid(&self) -> String {
        crate::env::cid_of(&self.text).unwrap_or_default()
    }

    pub fn tree(&self) -> &Tree {
        &self.tree
    }

    /// Show the palette down the left of the viewport (on by default).
    /// Draw the trash at the bottom right of the view (on by default). With it off nothing is drawn there, a tap there is
    /// not a way out of a focus, and a drag cannot be dropped on it.
    pub fn set_trash(&mut self, on: bool) {
        self.show_trash = on;
    }

    pub fn set_palette(&mut self, on: bool) {
        self.show_palette = on;
    }

    /// Fold the palette to its tabs whatever the viewport's width, as a narrow viewport does (off by default: then it folds
    /// only under about 730 units). A tablet held upright asks for it: the open palette would take some 40% of its width.
    /// Turning it on folds an open palette; a tap on a tab opens it, and a tap on the open group's tab folds it again.
    pub fn set_palette_tabs(&mut self, on: bool) {
        if on != self.palette_tabs {
            self.palette_tabs = on;
            self.palette_open = false;
            self.relayout();
        }
    }

    pub fn palette(&self) -> &Palette {
        &self.palette
    }

    /// The step the transport is on (0-based, within the bar; `None`: stopped). Cells of that step draw `playing`.
    pub fn set_playhead(&mut self, step: Option<u32>) -> Effects {
        let changed = self.playhead != step;
        self.playhead = step;
        Effects { redraw: changed, ..Effects::default() }
    }

    /// Show this group of the palette (its tabs do the same when tapped; on a narrow viewport a tap on the open group's tab
    /// folds the palette back to its tabs).
    pub fn set_palette_group(&mut self, group: &str) -> Effects {
        if self.palette.items.iter().any(|(g, _)| *g == group) {
            if self.palette_narrow() && self.palette_open && self.palette_group == group {
                self.palette_open = false;
            } else {
                self.palette_open = true;
            }
            self.palette_group = group.to_string();
            self.relayout();
            return Effects { redraw: true, ..Effects::default() };
        }
        Effects { error: Some(format!("no palette group {group:?}")), ..Effects::default() }
    }

    /// The piece the view is focused on; `None`: the whole program.
    pub fn focus(&self) -> Option<PieceId> {
        self.focus
    }

    /// Focus the view on a piece of the program (`None`: back to the whole program). Only that piece is laid out, at the
    /// program's origin under a breadcrumb back out; dragging, snapping and editing work inside it as anywhere. The focused
    /// piece itself does not drag (it is the view). A tap on a nested piece does the same (`pointer`). Refused for a piece
    /// that is not in the program, or that is a field.
    pub fn set_focus(&mut self, id: Option<PieceId>) -> Effects {
        self.focus_to(id, true)
    }

    fn focus_to(&mut self, id: Option<PieceId>, record: bool) -> Effects {
        if let Some(i) = id {
            match self.tree.try_get(i) {
                Some(p) if self.tree.live().contains(&i) && !matches!(p.kind, PieceKind::Field | PieceKind::Header) => {}
                _ => return Effects { error: Some("no such piece to focus on".into()), ..Effects::default() },
            }
        }
        let changed = self.focus != id;
        if changed {
            // the trail: going up, or down again, along the branch keeps it; going down another branch starts a new one
            let live = self.tree.live();
            let tip = self.trail.filter(|t| live.contains(t)).or(self.focus);
            let on_branch = match (id, tip) {
                (None, Some(_)) => true,
                (Some(n), Some(t)) => n == t || self.ancestors(t).contains(&n),
                _ => false,
            };
            self.trail = if on_branch { tip } else { id };
            if record {
                self.hist.truncate(self.hist_at + 1);
                self.hist.push(id);
                self.hist_at = self.hist.len() - 1;
                if self.hist.len() > 200 {
                    self.hist.remove(0);
                    self.hist_at -= 1;
                }
            }
        }
        self.focus = id;
        if changed {
            self.selected = None;
            self.presses.clear();
            self.relayout();
        }
        Effects { redraw: changed, focus_changed: changed, ..Effects::default() }
    }

    /// Step back through the views visited (a zoom in, up, sideways to another part): view navigation only, it never touches the
    /// program, undo or the CID. A view whose piece is gone is skipped.
    pub fn focus_back(&mut self) -> Effects {
        self.step_history(false)
    }

    /// Step forward again after `focus_back`; nothing at the newest view.
    pub fn focus_forward(&mut self) -> Effects {
        self.step_history(true)
    }

    fn step_history(&mut self, forward: bool) -> Effects {
        let live = self.tree.live();
        let ok = |h: &Option<PieceId>| h.is_none_or(|p| live.contains(&p));
        let n = if forward {
            (self.hist_at + 1..self.hist.len()).find(|i| ok(&self.hist[*i]))
        } else {
            (0..self.hist_at).rev().find(|i| ok(&self.hist[*i]))
        };
        let Some(n) = n else { return Effects::default() };
        self.hist_at = n;
        let id = self.hist[n];
        self.focus_to(id, false)
    }

    /// Can `focus_back` / `focus_forward` go anywhere?
    pub fn history(&self) -> (bool, bool) {
        (self.hist_at > 0, self.hist_at + 1 < self.hist.len())
    }

    /// Up one level: to the piece the focus is inside, or the whole program.
    pub fn focus_up(&mut self) -> Effects {
        let Some(f) = self.focus else { return Effects::default() };
        let up = self.ancestors(f).last().copied();
        self.set_focus(up)
    }

    /// The pieces below the focus on the branch it came up from (the breadcrumb's dimmed crumbs), outermost first.
    fn ahead_of(&self, focus: Option<PieceId>) -> Vec<PieceId> {
        let live = self.tree.live();
        let Some(t) = self.trail.filter(|t| live.contains(t)) else { return Vec::new() };
        let mut full = self.ancestors(t);
        full.push(t);
        match focus {
            None => full,
            Some(f) => full.iter().position(|x| *x == f).map(|i| full[i + 1..].to_vec()).unwrap_or_default(),
        }
    }

    /// The pieces drawn collapsed (those that are still in the program).
    pub fn collapsed(&self) -> Vec<PieceId> {
        let live = self.tree.live();
        self.collapsed.iter().copied().filter(|id| live.contains(id)).collect()
    }

    /// Draw a container piece collapsed to one row (or open again). Its text and the CID do not change, and it is not an
    /// undo step. A piece with no collapse toggle (see `PieceBox.collapsible`) is refused.
    pub fn set_collapsed(&mut self, id: PieceId, collapsed: bool) -> Effects {
        if !self.tree.live().contains(&id) {
            return Effects { error: Some("no such piece in the program".into()), ..Effects::default() };
        }
        if collapsed && !self.can_collapse(id) {
            return Effects { error: Some("that piece has nothing inside to fold away".into()), ..Effects::default() };
        }
        let changed = if collapsed { self.collapsed.insert(id) } else { self.collapsed.remove(&id) };
        if changed {
            self.relayout();
        }
        Effects { redraw: changed, ..Effects::default() }
    }

    /// Collapse a piece that is open, open one that is collapsed. A piece follow holds open folds again (and follow leaves
    /// it folded until it no longer needs it).
    pub fn toggle_collapsed(&mut self, id: PieceId) -> Effects {
        if self.follow_open.remove(&id) {
            self.follow_shut.insert(id);
            self.relayout();
            return Effects { redraw: true, ..Effects::default() };
        }
        let now = self.collapsed.contains(&id);
        self.set_collapsed(id, !now)
    }

    /// Follow (docs/blocks.md, "Follow"): what the transport sounds now. The spans (bytes of `to_text()`) are mapped to
    /// pieces: a line that fired is a sounding statement, a span on a container's own head (a section's header) makes it
    /// active, and every container a sounding statement sits in is active too. Collapsed pieces that hold something
    /// sounding are drawn open for as long as it sounds (`opened`), then fold again; a piece the user opened is not in
    /// `collapsed` and so is never folded by follow. The step lights the grids (as `set_playhead`). No spans: follow
    /// draws nothing and holds nothing open.
    pub fn follow(&mut self, input: FollowInput) -> FollowState {
        let mut redraw = self.playhead != input.step;
        self.playhead = input.step;
        let live: BTreeSet<PieceId> = self.tree.live().into_iter().collect();
        let mut sounding: BTreeSet<PieceId> = BTreeSet::new();
        let mut active: BTreeSet<PieceId> = BTreeSet::new();
        for [s, e] in input.spans.iter().copied() {
            if s > e || e > self.text.len() {
                continue;
            }
            let Some(mut st) = self.piece_at_offset(s, e) else { continue };
            while !self.tree.get(st).is_statement() {
                match self.tree.parent_of(st) {
                    Some(p) => st = p,
                    None => break,
                }
            }
            if !live.contains(&st) {
                continue;
            }
            let has_body = self.tree.get(st).segs.iter().any(|g| matches!(g.kind, SegKind::Stack { .. }));
            if has_body {
                active.insert(st);
            } else {
                sounding.insert(st);
            }
            for a in self.ancestors(st) {
                if self.tree.get(a).segs.iter().any(|g| matches!(g.kind, SegKind::Stack { .. })) {
                    active.insert(a);
                }
            }
        }
        // what must be open for the sounding statements to show: every collapsed piece they sit in, and themselves
        let mut need: BTreeSet<PieceId> = BTreeSet::new();
        for id in sounding.iter().chain(active.iter()) {
            for a in self.ancestors(*id).into_iter().chain(std::iter::once(*id)) {
                if self.collapsed.contains(&a) {
                    need.insert(a);
                }
            }
        }
        self.follow_shut.retain(|id| need.contains(id));
        let open: BTreeSet<PieceId> = need.difference(&self.follow_shut).copied().collect();
        if open != self.follow_open || active != self.follow_active || sounding != self.follow_sounding {
            redraw = true;
        }
        self.follow_open = open;
        self.follow_active = active;
        self.follow_sounding = sounding;
        self.relayout();
        // the order the host reads them in: program order (the order of the layout), outermost first
        let order: Vec<PieceId> = self.geo.order.clone();
        let rank = |id: &PieceId| order.iter().position(|o| o == id).unwrap_or(usize::MAX);
        let mut act: Vec<PieceId> = self.follow_active.iter().copied().collect();
        act.sort_by_key(|id| (self.ancestors(*id).len(), rank(id)));
        let mut snd: Vec<PieceId> = self.follow_sounding.iter().copied().collect();
        snd.sort_by_key(rank);
        let section = act.first().and_then(|id| self.geo.rects.get(id)).copied();
        let mut sounding_rect: Option<Rect> = None;
        for id in &snd {
            if let Some(r) = self.geo.rects.get(id) {
                sounding_rect = Some(sounding_rect.map_or(*r, |u| u.union(r)));
            }
        }
        let leave_focus = match self.focus {
            Some(f) if !snd.is_empty() => !snd.iter().chain(act.iter()).any(|s| *s == f || self.inside(*s, f) || self.inside(f, *s)),
            _ => false,
        };
        FollowState { sounding: snd, active: act, opened: self.follow_open.iter().copied().collect(), section, sounding_rect, leave_focus, redraw }
    }

    fn can_collapse(&self, id: PieceId) -> bool {
        let none = BTreeSet::new();
        let marks = BTreeMap::new();
        let cx = Ctx { tree: &self.tree, marks: &marks, selected: None, key: None, playhead: None, collapsed: &none, focus: None, toggles: true, opened: None, active: None, sounding: None };
        Layouter::new(&cx).collapsible(id)
    }

    /// Is `id` inside `outer` (strictly)?
    fn inside(&self, id: PieceId, outer: PieceId) -> bool {
        let mut cur = id;
        while let Some(p) = self.tree.parent_of(cur) {
            if p == outer {
                return true;
            }
            cur = p;
        }
        false
    }

    /// The pieces `id` is inside, outermost first.
    fn ancestors(&self, id: PieceId) -> Vec<PieceId> {
        let mut out = Vec::new();
        let mut cur = id;
        while let Some(p) = self.tree.parent_of(cur) {
            out.push(p);
            cur = p;
        }
        out.reverse();
        out
    }

    /// A piece a tap focuses on: the innermost container at the tap that sits inside another piece (and is not the focus).
    fn zoom_target(&self, id: PieceId) -> Option<PieceId> {
        let mut cur = Some(id);
        while let Some(c) = cur {
            if Some(c) == self.focus {
                return None;
            }
            let p = self.tree.get(c);
            let container = !matches!(p.kind, PieceKind::Field | PieceKind::RawValue | PieceKind::Header | PieceKind::Comment | PieceKind::Raw | PieceKind::Param)
                && p.children().iter().any(|k| self.tree.try_get(*k).is_some());
            let nested = self.tree.parent_of(c).is_some();
            if container {
                return nested.then_some(c);
            }
            cur = self.tree.parent_of(c);
        }
        None
    }

    /// After a change: a focus whose piece is gone goes back to the program.
    fn keep_focus(&mut self, fx: &mut Effects) {
        if let Some(f) = self.focus {
            if !self.tree.live().contains(&f) {
                self.focus = None;
                fx.focus_changed = true;
                fx.redraw = true;
                self.relayout();
            }
        }
    }

    /// The geometry of the last layout (for tests and hosts that want to find a piece).
    pub fn geometry(&self) -> &Geo {
        &self.geo
    }

    // == Layout ==

    /// The geometry again, after a change (input needs it before the host lays out); no diagnostics, which only colour.
    fn relayout(&mut self) {
        let vp = self.last_vp;
        self.layout_with(vp, false);
    }

    pub fn layout(&mut self, viewport: Viewport) -> DisplayList {
        if let Some(p) = viewport.play {
            self.playhead = if p < 0 { None } else { Some(p as u32) };
        }
        self.layout_with(viewport, true)
    }

    /// Is the viewport narrow enough (a phone) that the palette folds to its tabs, or has the host asked for its tabs?
    fn palette_narrow(&self) -> bool {
        self.palette_tabs || self.last_vp.w < 2.0 * layout::PALETTE_W + 40.0
    }

    fn layout_with(&mut self, viewport: Viewport, with_diagnostics: bool) -> DisplayList {
        self.last_vp = viewport;
        let mut marks: BTreeMap<PieceId, HighlightKind> = BTreeMap::new();
        let diags = if with_diagnostics { self.diagnostics().items } else { Vec::new() };
        for d in diags {
            if let Some(p) = d.piece_id {
                let k = match d.severity {
                    Severity::Error => HighlightKind::Error,
                    Severity::Warning => HighlightKind::Warning,
                    Severity::Info => continue,
                };
                if marks.get(&p) != Some(&HighlightKind::Error) {
                    marks.insert(p, k);
                }
            }
        }
        let key = self.program_key();
        let focus = self.focus.filter(|f| self.tree.try_get(*f).is_some());
        let cx = Ctx { tree: &self.tree, marks: &marks, selected: self.selected, key: key.clone(), playhead: self.playhead, collapsed: &self.collapsed, focus, toggles: true, opened: Some(&self.follow_open), active: Some(&self.follow_active), sounding: Some(&self.follow_sounding) };
        let mut lo = Layouter::new(&cx);
        let mut bounds = Rect::default();
        let vrect = Rect::new(viewport.x, viewport.y, viewport.w, viewport.h);
        if let Some(f) = focus {
            // the focused piece alone, where the program would start, under the breadcrumb
            let (x, y) = (layout::ORIGIN.0, layout::ORIGIN.1 + layout::CRUMB_BAR);
            for a in self.ancestors(f) {
                let ap = self.tree.get(a);
                if !ap.is_statement() {
                    lo.cats.push(ap.category());
                }
            }
            let (w, h) = lo.size(f);
            if self.tree.get(f).is_statement() {
                lo.statement(f, x, y);
            } else {
                lo.value(f, x, y);
            }
            lo.cats.clear();
            bounds = Rect::new(x, y, w, h);
            lo.geo.stacks.push(bounds);
        }
        for si in 0..self.tree.stacks.len() {
            if focus.is_some() {
                break;
            }
            let before = lo.ops.len();
            let r = lo.stack(si);
            lo.geo.stacks.push(r);
            bounds = bounds.union(&r);
            if !r.intersects(&vrect) && !(r.w == 0.0 && r.h == 0.0) {
                lo.ops.truncate(before);
            }
        }
        let mut ops = std::mem::take(&mut lo.ops);
        let mut geo = std::mem::take(&mut lo.geo);
        // the dragged pieces, where the pointers hold them
        let mut ghost_ops = Vec::new();
        for press in self.presses.values() {
            let Some(d) = &press.drag else { continue };
            if let Some(t) = &d.target {
                let bar = if t.across { Rect::new(t.x, t.y - 2.0, t.len, 4.0) } else { Rect::new(t.x - 2.0, t.y, 4.0, t.len) };
                ghost_ops.push(Op::Highlight { piece_id: d.items[0], d: layout::rounded(bar, 2.0), kind: HighlightKind::Snap, color: layout::highlight_color(HighlightKind::Snap) });
            }
            let mut y = d.y - d.dy;
            for id in &d.items {
                let (_, h) = lo.ghost(*id, d.x - d.dx, y, false);
                y += h;
            }
            ghost_ops.append(&mut lo.ops);
        }
        // the palette, over the content at the left of the view
        let mut palette_ids = Vec::new();
        if self.show_palette {
            let folded = self.palette_narrow() && !self.palette_open;
            let pw = if folded { layout::PALETTE_TABS_W } else { layout::PALETTE_W };
            let panel = Rect::new(viewport.x, viewport.y, pw, viewport.h);
            ops.push(Op::Path { piece_id: 0, d: layout::rect_path(panel), fill: Rgba(0xf6f8faf0), stroke: Rgba(0xd0d7deff), stroke_width: 1.0, category: Category::Raw, bbox: panel });
            geo.palette_panel = panel;
            let pmarks = BTreeMap::new();
            let none = BTreeSet::new();
            let pcx = Ctx { tree: &self.palette.tree, marks: &pmarks, selected: None, key, playhead: None, collapsed: &none, focus: None, toggles: false, opened: None, active: None, sounding: None };
            let mut pl = Layouter::new(&pcx);
            // the group tabs, wrapped
            let mut groups: Vec<&str> = Vec::new();
            for (g, _) in &self.palette.items {
                if !groups.contains(g) {
                    groups.push(g);
                }
            }
            let (mut tx, mut ty) = (viewport.x + 10.0, viewport.y + 10.0);
            for g in groups {
                let w = crate::metrics::text_width(g, 12.0, false) + 18.0;
                if tx + w > viewport.x + pw - 8.0 {
                    tx = viewport.x + 10.0;
                    ty += 28.0;
                }
                let r = Rect::new(tx, ty, w, 22.0);
                let on = g == self.palette_group;
                ops.push(Op::Path { piece_id: 0, d: layout::pill(r), fill: Rgba(if on { 0x24292fff } else { 0xeaeef2ff }), stroke: Rgba(0xd0d7deff), stroke_width: 1.0, category: Category::Raw, bbox: r });
                ops.push(Op::Text { piece_id: 0, x: r.x + 9.0, y: r.y + 15.0, text: g.to_string(), size: 12.0, color: Rgba(if on { 0xffffffff } else { 0x24292fff }), bold: on, mono: false });
                geo.palette_tabs.push((g.to_string(), r));
                tx += w + 6.0;
            }
            let mut y = ty + 36.0;
            for (g, id) in &self.palette.items {
                if *g != self.palette_group || folded {
                    continue;
                }
                let x = viewport.x + 16.0;
                let (w, h) = pl.ghost(*id, x, y, false);
                geo.palette.push((*id, Rect::new(x, y, w, h)));
                palette_ids.extend(self.palette.tree.subtree(*id));
                y += h + 12.0;
            }
            ops.append(&mut pl.ops);
        }
        // the breadcrumb out of a focus, pinned along the top of the view right of the palette: back and forward through the
        // views visited, the way out (Program > ... > the focus), and the branch it came up from, dimmed
        let mut crumbs = Vec::new();
        let ahead = self.ahead_of(focus);
        let (can_back, can_forward) = self.history();
        if focus.is_some() || !ahead.is_empty() || can_forward {
            let left = viewport.x + geo.palette_panel.w;
            let bar = Rect::new(left, viewport.y, (viewport.w - geo.palette_panel.w).max(0.0), layout::CRUMB_BAR);
            ops.push(Op::Path { piece_id: 0, d: layout::rect_path(bar), fill: Rgba(0xf6f8faf0), stroke: Rgba(0xd0d7deff), stroke_width: 1.0, category: Category::Raw, bbox: bar });
            let by = viewport.y + 9.0;
            for (k, (glyph, on, id)) in [("\u{2039}", can_back, NAV_BACK), ("\u{203a}", can_forward, NAV_FORWARD)].into_iter().enumerate() {
                let r = Rect::new(left + 8.0 + 36.0 * k as f32, by, 32.0, 22.0);
                ops.push(Op::Path { piece_id: 0, d: layout::pill(r), fill: Rgba(if on { 0xeaeef2ff } else { 0xeaeef266 }), stroke: Rgba(if on { 0xd0d7deff } else { 0xd0d7de88 }), stroke_width: 1.0, category: Category::Raw, bbox: r });
                ops.push(Op::Text { piece_id: 0, x: r.x + 11.0, y: r.y + 17.0, text: glyph.into(), size: 20.0, color: Rgba(if on { 0x24292fff } else { 0x24292f55 }), bold: true, mono: false });
                if on {
                    geo.crumbs.push((id, r));
                }
            }
            let mut chain: Vec<(PieceId, String)> = vec![(0, "Program".into())];
            if let Some(f) = focus {
                for a in self.ancestors(f).into_iter().chain(std::iter::once(f)) {
                    chain.push((a, self.crumb_label(a)));
                }
            }
            let mut past = chain.len();
            for a in &ahead {
                chain.push((*a, self.crumb_label(*a)));
            }
            let width = |l: &str| crate::metrics::text_width(l, 12.0, false) + 18.0;
            let sep = 16.0;
            let room = bar.w - 24.0 - 80.0;
            let total = |c: &[(PieceId, String)], el: bool| c.iter().map(|(_, l)| width(l) + sep).sum::<f32>() + if el { width("\u{2026}") + sep } else { 0.0 };
            // too long: the branch ahead is cut from its end first, then the steps after "Program" (the outermost first) go behind an ellipsis, keeping the focus
            let mut cut = false;
            while chain.len() > past && total(&chain, false) + if cut { width("\u{2026}") + sep } else { 0.0 } > room {
                chain.pop();
                cut = true;
            }
            if cut {
                // what did not fit is one crumb "…" that goes straight to the deepest step of the branch
                if let Some(tip) = ahead.last() {
                    chain.push((*tip, "\u{2026}".into()));
                }
            }
            let mut elided = false;
            while past > 2 && total(&chain, elided) > room {
                chain.remove(1);
                past -= 1;
                elided = true;
            }
            let (mut x, y) = (left + 84.0, viewport.y + 9.0);
            for (i, (id, label)) in chain.iter().enumerate() {
                if i > 0 {
                    ops.push(Op::Text { piece_id: 0, x: x + 3.0, y: y + 16.0, text: "\u{203a}".into(), size: 14.0, color: Rgba(if i >= past { 0x57606a66 } else { 0x57606aff }), bold: false, mono: false });
                    x += sep;
                    if i == 1 && elided {
                        ops.push(Op::Text { piece_id: 0, x, y: y + 15.0, text: "\u{2026}".into(), size: 12.0, color: Rgba(0x57606aff), bold: false, mono: false });
                        x += width("\u{2026}") - 10.0;
                        ops.push(Op::Text { piece_id: 0, x: x + 3.0, y: y + 16.0, text: "\u{203a}".into(), size: 14.0, color: Rgba(0x57606aff), bold: false, mono: false });
                        x += sep;
                    }
                }
                let ahead_crumb = i >= past;
                let last = i + 1 == past;
                let r = Rect::new(x, y, width(label), 22.0);
                let (fill, stroke, ink) = if ahead_crumb { (0xeaeef266, 0xd0d7de88, 0x24292f77) } else if last && focus.is_some() { (0x24292fff, 0xd0d7deff, 0xffffffff) } else { (0xeaeef2ff, 0xd0d7deff, 0x24292fff) };
                ops.push(Op::Path { piece_id: 0, d: layout::pill(r), fill: Rgba(fill), stroke: Rgba(stroke), stroke_width: 1.0, category: Category::Raw, bbox: r });
                ops.push(Op::Text { piece_id: 0, x: r.x + 9.0, y: r.y + 15.0, text: label.clone(), size: 12.0, color: Rgba(ink), bold: last && focus.is_some(), mono: false });
                geo.crumbs.push((*id, r));
                crumbs.push(Crumb { piece_id: *id, label: label.clone(), rect: r, ahead: ahead_crumb });
                x += r.w;
            }
        }
        // the trash
        let trash = if self.show_trash { Rect::new(viewport.x + viewport.w - layout::TRASH - 14.0, viewport.y + viewport.h - layout::TRASH - 14.0, layout::TRASH, layout::TRASH) } else { Rect::new(-1.0e6, -1.0e6, 0.0, 0.0) };
        let hot = self.presses.values().any(|p| p.drag.as_ref().is_some_and(|d| d.over_trash));
        if self.show_trash {
        ops.push(Op::Path { piece_id: 0, d: layout::rounded(trash, 10.0), fill: Rgba(if hot { 0xe5383bff } else { 0x8c959fcc }), stroke: Rgba(0x57606aff), stroke_width: 1.0, category: Category::Raw, bbox: trash });
        {
            // a bin (a lid, a handle and a tapering body), not an X: an X reads as "close"
            let (x, y) = (trash.x, trash.y);
            let d = format!("M {} {} L {} {} L {} {} L {} {} Z M {} {} L {} {} L {} {} L {} {} Z M {} {} L {} {} L {} {} L {} {} Z", x + 12.0, y + 17.0, x + 36.0, y + 17.0, x + 33.0, y + 40.0, x + 15.0, y + 40.0, x + 9.0, y + 12.0, x + 39.0, y + 12.0, x + 39.0, y + 15.0, x + 9.0, y + 15.0, x + 19.0, y + 8.0, x + 29.0, y + 8.0, x + 29.0, y + 12.0, x + 19.0, y + 12.0);
            ops.push(Op::Path { piece_id: 0, d, fill: Rgba(0xffffffff), stroke: Rgba(0xffffffff), stroke_width: 1.0, category: Category::Raw, bbox: trash });
        }
        }
        geo.trash = trash;
        ops.append(&mut ghost_ops);
        let pieces = geo
            .order
            .iter()
            .filter(|id| !self.palette.contains(**id) && self.tree.try_get(**id).is_some())
            .map(|id| {
                let p = self.tree.get(*id);
                let text = if p.segs.is_empty() { p.text.clone() } else { crate::model::piece_text(&self.tree, *id) };
                let mut label: String = text.trim_start().lines().next().unwrap_or("").trim_end_matches(" {").to_string();
                if label.chars().count() > 80 {
                    label = label.chars().take(79).collect::<String>() + "\u{2026}";
                }
                let collapsible = geo.toggles.iter().any(|(t, _)| t == id);
                let collapsed = collapsible && self.collapsed.contains(id) && focus != Some(*id) && !self.follow_open.contains(id);
                PieceBox { piece_id: *id, rect: geo.rects[id], category: p.category(), kind: format!("{:?}", p.kind), label, collapsible, collapsed }
            })
            .collect();
        let palette_panel = geo.palette_panel;
        self.geo = geo;
        DisplayList { bounds, ops, palette_ids, trash, pieces, focus, crumbs, palette_panel, can_back, can_forward }
    }

    /// A breadcrumb's words for a piece: what it is, shortly (`section verse`, `deck B`, `melody`, `degrade()`, `<…>`,
    /// `[…]`), so the whole way out usually fits along the top of the view.
    fn crumb_label(&self, id: PieceId) -> String {
        let p = self.tree.get(id);
        let text = crate::model::piece_text(&self.tree, id);
        let first = text.trim_start().lines().next().unwrap_or("").trim_end_matches(" {").to_string();
        let words: Vec<&str> = first.split_whitespace().collect();
        let short = match p.kind {
            PieceKind::Call => format!("{}()", first.split('(').next().unwrap_or("").trim()),
            PieceKind::Cycle => "<\u{2026}>".to_string(),
            PieceKind::Group => "[\u{2026}]".to_string(),
            PieceKind::Pattern => "pattern".to_string(),
            PieceKind::Part => words.first().map(|w| w.to_string()).unwrap_or_default(),
            PieceKind::DeckLine | PieceKind::Control => first.split(':').next().unwrap_or("").trim().to_string(),
            _ if p.is_statement() => words.iter().take(2).copied().collect::<Vec<_>>().join(" "),
            _ => words.join(" "),
        };
        if short.chars().count() > 20 {
            short.chars().take(19).collect::<String>() + "\u{2026}"
        } else if short.is_empty() {
            format!("{:?}", p.kind).to_lowercase()
        } else {
            short
        }
    }

    /// The text of the program's `key` setting, if it has one at the top level.
    fn program_key(&self) -> Option<String> {
        self.key_piece().map(|c| self.tree.get(c).text.clone())
    }

    /// The field of the `key` line in force (the first one).
    fn key_piece(&self) -> Option<PieceId> {
        for id in self.tree.live() {
            let p = self.tree.get(id);
            if p.kind == PieceKind::Setting && matches!(p.segs.first().map(|s| &s.kind), Some(SegKind::Kw(k)) if k == "key") {
                if let Some(SegKind::Child(c)) = p.segs.get(1).map(|s| &s.kind) {
                    return Some(*c);
                }
            }
        }
        None
    }

    /// The part a step is in (however deep in groups and cycles), if any.
    fn part_of(&self, mut id: PieceId) -> Option<PieceId> {
        while let Some(p) = self.tree.parent_of(id) {
            if self.tree.get(p).kind == PieceKind::Part {
                return Some(p);
            }
            id = p;
        }
        None
    }

    /// The value field of a part's `name=` param, if it has one.
    fn param_field_of(&self, part: PieceId, name: &str) -> Option<PieceId> {
        let key = format!("{name}=");
        for seg in &self.tree.get(part).segs {
            if let SegKind::List { items, accepts: "param", .. } = &seg.kind {
                for it in items {
                    let p = self.tree.get(*it);
                    if matches!(p.segs.first().map(|s| &s.kind), Some(SegKind::Kw(k)) if *k == key) {
                        if let Some(SegKind::Child(c)) = p.segs.get(1).map(|s| &s.kind) {
                            return Some(*c);
                        }
                    }
                }
            }
        }
        None
    }

    /// The `let NAME` or `def NAME` statement that a step spelled `name` or `$name` comes from: (what it is, its name field).
    fn source_of_name(&self, text: &str) -> Option<(&'static str, PieceId)> {
        let (is_param, name) = match text.strip_prefix('$') {
            Some(n) => (true, n),
            None => (false, text),
        };
        for id in self.tree.live() {
            let p = self.tree.get(id);
            let Some(SegKind::Child(nid)) = p.segs.get(1).map(|s| &s.kind) else { continue };
            if is_param {
                if p.kind == PieceKind::Def {
                    if let Some(SegKind::List { items, .. }) = p.segs.get(3).map(|s| &s.kind) {
                        if let Some(pid) = items.iter().find(|i| self.tree.get(**i).text == name) {
                            return Some(("a parameter of the def", *pid));
                        }
                    }
                }
            } else if p.kind == PieceKind::Let && self.tree.get(*nid).text == name {
                return Some(("the let", *nid));
            }
        }
        None
    }

    /// What a step field says about where its sound comes from, with the pieces to follow.
    fn step_hint(&self, id: PieceId) -> (String, Vec<EditLink>) {
        let p = self.tree.get(id);
        let role = p.role.as_str();
        let text = p.text.as_str();
        let mut links = Vec::new();
        if text.starts_with('$') || (crate::vocab::is_name(text) && text != "x" && !crate::build::is_step(text)) {
            return match self.source_of_name(text) {
                Some((what, src)) => {
                    links.push(EditLink { label: format!("{what} {}", text.trim_start_matches('$')), piece_id: src });
                    (format!("{text}: comes from {what} `{}`", text.trim_start_matches('$')), links)
                }
                None => (format!("{text}: not defined above"), links),
            };
        }
        if crate::vocab::DRUMS.contains(&role) {
            let kit = self.part_of(id).and_then(|part| self.param_field_of(part, "kit"));
            let mut s = format!("a hit plays the {role}'s own sound");
            if let Some(k) = kit {
                s.push_str(&format!(" (kit {})", self.tree.get(k).text));
                links.push(EditLink { label: "kit=".into(), piece_id: k });
            }
            return (s, links);
        }
        if role.is_empty() {
            return (String::new(), links);
        }
        let key = self.program_key();
        let oct_field = self.part_of(id).and_then(|part| self.param_field_of(part, "oct"));
        let oct = oct_field.and_then(|f| self.tree.get(f).text.parse::<i32>().ok()).unwrap_or_else(|| djlive::music::role_octave(role));
        let keyname = key.clone().unwrap_or_else(|| "c".into());
        let mut s = String::new();
        if text.starts_with('x') {
            s = format!("a hit plays the root of {keyname}, oct {oct}");
        } else if text.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            s = format!("a scale degree of {keyname}, oct {oct}");
        } else if !text.starts_with('~') {
            s = format!("a chord or note of {keyname}");
        }
        if !s.is_empty() {
            if let Some(k) = self.key_piece() {
                links.push(EditLink { label: format!("key {keyname}"), piece_id: k });
            } else {
                s.push_str(" (no key line: c)");
            }
            if let Some(f) = oct_field {
                links.push(EditLink { label: format!("oct={oct}"), piece_id: f });
            }
        }
        (s, links)
    }

    /// The names the program itself gives: its sections, its defs, its lets (and the `$params` of the defs a piece is in).
    fn program_names(&self, kind: PieceKind) -> Vec<String> {
        let mut out = Vec::new();
        for id in self.tree.live() {
            let p = self.tree.get(id);
            if p.kind == kind {
                if let Some(SegKind::Child(n)) = p.segs.get(1).map(|s| &s.kind) {
                    let name = self.tree.get(*n).text.clone();
                    if !out.contains(&name) {
                        out.push(name);
                    }
                }
            }
        }
        out
    }

    fn def_params_around(&self, mut id: PieceId) -> Vec<String> {
        let mut out = Vec::new();
        while let Some(parent) = self.tree.parent_of(id) {
            let p = self.tree.get(parent);
            if p.kind == PieceKind::Def {
                if let Some(SegKind::List { items, .. }) = p.segs.get(3).map(|s| &s.kind) {
                    out.extend(items.iter().map(|i| format!("${}", self.tree.get(*i).text)));
                }
            }
            id = parent;
        }
        out
    }

    /// What a field offers beyond its own kind: a section name is picked from the program's sections; a text field gets the
    /// words the grammar and the program say it takes (src/catalogue.rs).
    fn complete(&self, id: PieceId, kind: &mut FieldKind, suggestions: &mut Vec<String>) {
        let p = self.tree.get(id);
        if p.kind != PieceKind::Field {
            return;
        }
        let parent = self.tree.parent_of(id).map(|x| self.tree.get(x));
        let owner = parent.map(|x| x.kind);
        match p.nt {
            "sexpr" => {
                let mut options = self.program_names(PieceKind::Section);
                if !options.contains(&p.text) {
                    options.insert(0, p.text.clone());
                }
                *kind = FieldKind::Choice { options };
            }
            "atom" => {
                if let FieldKind::Choice { options } = kind {
                    let mut extra = self.program_names(PieceKind::Let);
                    extra.extend(self.def_params_around(id));
                    for n in extra {
                        if !options.contains(&n) {
                            options.push(n);
                        }
                    }
                }
            }
            "timing" => {
                let mut s: Vec<String> = Vec::new();
                for w in crate::catalogue::timing_words() {
                    s.push(w);
                }
                s.extend(["every 4 bars", "every 16 bars", "at bar 16", "on next bar", "on phrase"].map(String::from));
                for sec in self.program_names(PieceKind::Section) {
                    s.push(format!("after {sec}"));
                }
                *suggestions = s;
            }
            "dur" => *suggestions = crate::catalogue::durations(),
            "guard" | "cguard" => {
                let mut s: Vec<String> = ["and", "or", "not"].map(String::from).to_vec();
                s.extend(crate::catalogue::words("cmp"));
                *suggestions = s;
            }
            "NAME" if owner == Some(PieceKind::Invoke) => *suggestions = self.program_names(PieceKind::Def),
            "pvalue" => {
                // the param's own name says which set it takes
                let pname = parent.and_then(|x| match x.segs.first().map(|s| &s.kind) {
                    Some(SegKind::Kw(k)) => Some(k.trim_end_matches('=').to_string()),
                    _ => None,
                });
                if pname.as_deref() == Some("sound") {
                    *suggestions = crate::catalogue::sounds();
                }
            }
            _ => {}
        }
    }

    /// Select a piece and ask the host to bring it into view (a link in a hint was followed). Not `focus`: that is the
    /// click-to-zoom view state (`set_focus`).
    pub fn reveal(&mut self, id: PieceId) -> Effects {
        if !self.tree.live().contains(&id) {
            return Effects { error: Some("no such piece in the program".into()), ..Effects::default() };
        }
        self.selected = Some(id);
        Effects { redraw: true, hit: true, reveal: self.geo.rects.get(&id).copied(), ..Effects::default() }
    }

    // == Input ==

    pub fn pointer(&mut self, ev: PointerEvent) -> Effects {
        match ev.kind {
            PointerKind::Down => self.down(ev),
            PointerKind::Move => self.moved(ev),
            PointerKind::Up => self.up(ev),
            PointerKind::Cancel => self.cancel(ev),
            PointerKind::LongPress => self.long_press(ev),
        }
    }

    fn long_press(&mut self, ev: PointerEvent) -> Effects {
        if let Some(Press { drag: Some(_), .. }) = self.presses.get(&ev.pointer_id) {
            return Effects { hit: true, cursor: Cursor::Grabbing, ..Effects::default() };
        }
        self.presses.remove(&ev.pointer_id);
        let piece = self.geo.cell_at(ev.x, ev.y).and_then(|c| self.tree.parent_of(c.pattern)).or_else(|| self.geo.piece_at(ev.x, ev.y));
        let Some(root) = piece.and_then(|p| self.draggable(p)) else {
            return Effects { hit: piece.is_some(), ..Effects::default() };
        };
        self.selected = Some(root);
        let rect = self.geo.rects.get(&root).copied().unwrap_or_default();
        let actions = self.actions(root);
        Effects { redraw: true, hit: true, menu: Some(MenuRequest { piece_id: root, rect, actions }), ..Effects::default() }
    }

    /// The palette's templates as a phone's "add" sheet lists them: (group, template id, the template's text, is it a statement).
    pub fn palette_templates(&self) -> Vec<(String, PieceId, String, bool)> {
        self.palette
            .items
            .iter()
            .map(|(g, id)| (g.to_string(), *id, crate::model::piece_text(&self.palette.tree, *id).trim().to_string(), self.palette.tree.get(*id).is_statement()))
            .collect()
    }

    /// Insert a copy of palette template `item` as a drop would, without a pointer: a statement right after `anchor` (or at the end
    /// of the program), anything else into the first slot of `anchor` (or of what holds it) that takes it. Refused, with the reason
    /// in `Effects.error`, when no slot does or the result does not read.
    pub fn insert_template(&mut self, item: PieceId, anchor: Option<PieceId>) -> Effects {
        if !self.palette.items.iter().any(|(_, i)| *i == item) {
            return Effects { error: Some("no such palette piece".into()), ..Effects::default() };
        }
        let anchor = anchor.filter(|a| self.tree.live().contains(a));
        let (statement, kind, nt) = {
            let p = self.palette.tree.get(item);
            (p.is_statement(), p.kind, p.nt)
        };
        let before = self.tree.clone();
        let id = graft(&self.palette.tree, item, &mut self.tree);
        let place = if statement {
            let mut cur = anchor;
            let mut found = None;
            while let Some(a) = cur {
                match self.tree.place_of(a) {
                    Some(Place::Top { stack, index }) => { found = Some(Place::Top { stack, index: index + 1 }); break; }
                    Some(Place::In { parent, seg, index }) => { found = Some(Place::In { parent, seg, index: index + 1 }); break; }
                    Some(Place::Child { parent, .. }) => cur = Some(parent),
                    None => break,
                }
            }
            found.or_else(|| Some(Place::Top { stack: 0, index: self.tree.stacks.first().map_or(0, |s| s.items.len()) }))
        } else {
            // the anchor and what is inside it first, then what holds it, outward
            let mut chain: Vec<PieceId> = Vec::new();
            if let Some(a) = anchor {
                chain.extend(self.tree.subtree(a));
                let mut up = self.tree.parent_of(a);
                while let Some(p) = up {
                    chain.push(p);
                    up = self.tree.parent_of(p);
                }
            }
            let mut found = None;
            'outer: for pid in chain {
                let Some(p) = self.tree.try_get(pid) else { continue };
                for (si, s) in p.segs.iter().enumerate() {
                    if let SegKind::List { items, accepts, .. } | SegKind::Stack { items, accepts } = &s.kind {
                        if crate::snap::accepts(accepts, kind, nt) {
                            found = Some(Place::In { parent: pid, seg: si, index: items.len() });
                            break 'outer;
                        }
                    }
                }
            }
            found
        };
        let Some(place) = place else {
            self.tree = before;
            return Effects { snap_rejected: true, error: Some("select the line it belongs to first, then add it".into()), ..Effects::default() };
        };
        match self.tree.items_at(place) {
            Some(list) => {
                let at = match place {
                    Place::Top { index, .. } | Place::In { index, .. } => index.min(list.len()),
                    Place::Child { .. } => 0,
                };
                list.insert(at, id);
            }
            None => return self.reject(before, "that place is gone".into()),
        }
        if let Some(p) = self.tree.pieces.get_mut(&id) {
            p.blank_before = false;
        }
        self.tidy_empty();
        self.tree.tidy();
        self.selected = Some(id);
        let fx = Effects { redraw: true, ..Effects::default() };
        self.commit(before, fx).unwrap_or_else(|e| e)
    }

    /// What a piece's menu offers.
    pub fn actions(&self, id: PieceId) -> Vec<String> {
        let mut out = vec!["copy".to_string()];
        if self.draggable(id) == Some(id) {
            out.push("duplicate".into());
            out.push("delete".into());
        }
        out
    }

    /// Do one of a piece's menu actions: `copy` (its text to `Effects.clipboard`), `duplicate` (a copy after it) or
    /// `delete`.
    pub fn act(&mut self, piece_id: PieceId, action: &str) -> Effects {
        if !self.tree.live().contains(&piece_id) {
            return Effects { error: Some("no such piece in the program".into()), ..Effects::default() };
        }
        match action {
            "copy" => Effects { clipboard: Some(crate::model::piece_text(&self.tree, piece_id).trim_start_matches('\n').to_string()), ..Effects::default() },
            "delete" => self.delete_piece(piece_id),
            "duplicate" => {
                let Some(place) = self.tree.place_of(piece_id) else { return Effects::default() };
                let before = self.tree.clone();
                let src = self.tree.clone();
                let copy = graft(&src, piece_id, &mut self.tree);
                self.tree.get_mut(copy).blank_before = false;
                let at = match place {
                    Place::Top { index, .. } | Place::In { index, .. } => index + 1,
                    Place::Child { .. } => return Effects { error: Some("that piece is part of another; duplicate that one".into()), ..Effects::default() },
                };
                match self.tree.items_at(place) {
                    Some(list) => list.insert(at.min(list.len()), copy),
                    None => return Effects::default(),
                }
                self.commit(before, Effects { redraw: true, ..Effects::default() }).unwrap_or_else(|e| e)
            }
            other => Effects { error: Some(format!("no action {other:?}: one of copy, duplicate, delete")), ..Effects::default() },
        }
    }

    fn down(&mut self, ev: PointerEvent) -> Effects {
        let (x, y) = (ev.x, ev.y);
        let mut press = Press { x0: x, y0: y, piece: None, cell: None, palette_item: None, drag: None, toggle: None, crumb: None };
        if let Some(c) = self.geo.crumb_at(x, y) {
            press.crumb = Some(c);
            self.presses.insert(ev.pointer_id, press);
            return Effects { hit: true, cursor: Cursor::Pointer, ..Effects::default() };
        }
        if self.show_palette && self.geo.palette_panel.contains(x, y) {
            press.palette_item = self.geo.palette.iter().find(|(_, r)| r.contains(x, y)).map(|(id, _)| *id);
            let grab = press.palette_item.is_some();
            self.presses.insert(ev.pointer_id, press);
            return Effects { hit: true, cursor: if grab { Cursor::Grab } else { Cursor::Default }, ..Effects::default() };
        }
        if let Some(t) = self.geo.toggle_at(x, y) {
            press.toggle = Some(t);
            self.presses.insert(ev.pointer_id, press);
            return Effects { hit: true, cursor: Cursor::Pointer, ..Effects::default() };
        }
        if let Some(c) = self.geo.cell_at(x, y).cloned() {
            press.piece = self.tree.parent_of(c.pattern);
            press.cell = Some(c);
        } else {
            press.piece = self.geo.piece_at(x, y);
        }
        let hit = press.piece.is_some() || press.cell.is_some();
        if hit {
            self.presses.insert(ev.pointer_id, press);
        }
        Effects { hit, cursor: if hit { Cursor::Grab } else { Cursor::Default }, ..Effects::default() }
    }

    fn moved(&mut self, ev: PointerEvent) -> Effects {
        let Some(mut press) = self.presses.remove(&ev.pointer_id) else {
            return Effects::default();
        };
        if press.drag.is_none() {
            if (ev.x - press.x0).hypot(ev.y - press.y0) < DRAG_SLOP {
                self.presses.insert(ev.pointer_id, press);
                return Effects { hit: true, cursor: Cursor::Grab, ..Effects::default() };
            }
            press.drag = self.start_drag(&press);
            if press.drag.is_none() {
                self.presses.insert(ev.pointer_id, press);
                return Effects { hit: true, ..Effects::default() };
            }
            // what the pieces left behind looks like now: the places to snap to come from it
            self.presses.insert(ev.pointer_id, press.clone());
            self.relayout();
            self.presses.remove(&ev.pointer_id);
        }
        if let Some(d) = press.drag.as_mut() {
            d.x = ev.x;
            d.y = ev.y;
            d.over_trash = self.geo.trash.contains(ev.x, ev.y);
            d.target = if d.over_trash { None } else { self.best_target(d) };
        }
        self.presses.insert(ev.pointer_id, press);
        Effects { redraw: true, hit: true, cursor: Cursor::Grabbing, ..Effects::default() }
    }

    fn start_drag(&mut self, press: &Press) -> Option<Drag> {
        let before = self.tree.clone();
        if let Some(item) = press.palette_item {
            let r = self.geo.palette.iter().find(|(i, _)| *i == item).map(|(_, r)| *r)?;
            let id = graft(&self.palette.tree, item, &mut self.tree);
            let statement = self.tree.get(id).is_statement();
            return Some(Drag { items: vec![id], statement, before, dx: press.x0 - r.x, dy: press.y0 - r.y, x: press.x0, y: press.y0, h: r.h, target: None, over_trash: false, origin: None });
        }
        let root = self.draggable(press.piece?)?;
        // in a focus only what is inside the focused piece moves: the focused piece is the view
        if let Some(f) = self.focus {
            if !self.inside(root, f) {
                return None;
            }
        }
        let r = *self.geo.rects.get(&root)?;
        let origin = self.tree.place_of(root);
        let items = self.detach(root)?;
        let statement = self.tree.get(root).is_statement();
        self.selected = None;
        Some(Drag { items, statement, before, dx: press.x0 - r.x, dy: press.y0 - r.y, x: press.x0, y: press.y0, h: r.h, target: None, over_trash: false, origin })
    }

    /// The piece a press on `id` drags: the statement it is in, or the list item it is (a part, a term, a param, a name
    /// in an arrange, a call in an argument).
    pub fn draggable(&self, id: PieceId) -> Option<PieceId> {
        let mut cur = id;
        loop {
            match self.tree.place_of(cur)? {
                Place::Top { .. } => return Some(cur),
                Place::In { parent, seg, .. } => {
                    let pk = &self.tree.get(parent).segs[seg].kind;
                    match pk {
                        SegKind::Stack { .. } => return Some(cur),
                        SegKind::List { accepts, .. } if matches!(*accepts, "pitem" | "term" | "param" | "sexpr" | "arg" | "pattern") => return Some(cur),
                        _ => cur = parent,
                    }
                }
                Place::Child { parent, .. } => cur = parent,
            }
        }
    }

    /// Take `id` out of its place: a statement with everything below it in its stack, any other piece alone.
    fn detach(&mut self, id: PieceId) -> Option<Vec<PieceId>> {
        let place = self.tree.place_of(id)?;
        let is_stack = match place {
            Place::Top { .. } => true,
            Place::In { parent, seg, .. } => matches!(self.tree.get(parent).segs[seg].kind, SegKind::Stack { .. }),
            Place::Child { .. } => return None,
        };
        let index = match place {
            Place::Top { index, .. } | Place::In { index, .. } => index,
            Place::Child { .. } => 0,
        };
        let items = self.tree.items_at(place)?;
        Some(if is_stack { items.drain(index..).collect() } else { vec![items.remove(index)] })
    }

    fn best_target(&self, d: &Drag) -> Option<Target> {
        let first = self.tree.get(d.items[0]);
        // a place across (a stack, a column of parts) is met by the piece's top edge; a place in a row by its middle
        let (ax, top) = (d.x - d.dx, d.y - d.dy);
        let mut best: Option<(f32, &Target)> = None;
        for t in &self.geo.targets {
            if !crate::snap::accepts(t.accepts, first.kind, first.nt) {
                continue;
            }
            let dist = if t.across {
                let ay = top;
                if (ax - t.x).abs() > SNAP_X || (ay - t.y).abs() > SNAP_Y {
                    continue;
                }
                (ax - t.x).hypot(ay - t.y)
            } else {
                let ay = top + d.h / 2.0;
                if (ax - t.x).abs() > 28.0 || ay < t.y - 10.0 || ay > t.y + t.len + 10.0 {
                    continue;
                }
                (ax - t.x).abs()
            };
            if best.is_none_or(|(b, _)| dist < b) {
                best = Some((dist, t));
            }
        }
        best.map(|(_, t)| t.clone())
    }

    /// Move a piece (a statement takes the ones below it in its stack) to `place`, as a drag dropped there would: refused
    /// when the slot does not take it or the result does not read. For tests and for hosts with a keyboard.
    pub fn move_piece(&mut self, id: PieceId, place: Place) -> Effects {
        let Some(root) = self.draggable(id).filter(|r| *r == id) else {
            return Effects { snap_rejected: true, error: Some("that piece does not move on its own".into()), ..Effects::default() };
        };
        let p = self.tree.get(root);
        let (kind, nt) = (p.kind, p.nt);
        if !crate::snap::accepts(self.tree.accepts_at(place), kind, nt) {
            return Effects { snap_rejected: true, error: Some(format!("a {} does not go there", what(nt))), ..Effects::default() };
        }
        // the place must not be inside what moves
        if let Place::In { parent, .. } = place {
            if self.tree.subtree(root).contains(&parent) {
                return Effects { snap_rejected: true, error: Some("a piece does not go inside itself".into()), ..Effects::default() };
            }
        }
        let before = self.tree.clone();
        let old_place = self.tree.place_of(root);
        let Some(items) = self.detach(root) else {
            return Effects { snap_rejected: true, ..Effects::default() };
        };
        // the index counts the pieces as they were: moving down the same list, the ones taken out come before it
        let place = match (old_place, place) {
            (Some(Place::Top { stack: a, index: i }), Place::Top { stack: b, index: j }) if a == b && j > i => Place::Top { stack: b, index: j.saturating_sub(items.len()).max(i) },
            (Some(Place::In { parent: a, seg: sa, index: i }), Place::In { parent: b, seg: sb, index: j }) if a == b && sa == sb && j > i => Place::In { parent: b, seg: sb, index: j.saturating_sub(items.len()).max(i) },
            (_, p) => p,
        };
        let back = match (old_place, place) {
            (Some(Place::Top { stack: a, index: i }), Place::Top { stack: b, index: j }) => a == b && i == j,
            (Some(Place::In { parent: a, seg: sa, index: i }), Place::In { parent: b, seg: sb, index: j }) => a == b && sa == sb && i == j,
            _ => false,
        };
        if !back {
            if let Some(p) = self.tree.pieces.get_mut(&items[0]) {
                p.blank_before = false;
            }
        }
        match self.tree.items_at(place) {
            Some(list) => {
                let at = match place {
                    Place::Top { index, .. } | Place::In { index, .. } => index.min(list.len()),
                    Place::Child { .. } => 0,
                };
                for (k, it) in items.iter().enumerate() {
                    list.insert(at + k, *it);
                }
            }
            None => return self.reject(before, "that place is gone".into()),
        }
        self.tidy_empty();
        self.tree.tidy();
        self.commit(before, Effects { redraw: true, ..Effects::default() }).unwrap_or_else(|e| e)
    }

    /// Delete a piece (a statement alone, not the ones below it), as the trash would.
    pub fn delete_piece(&mut self, id: PieceId) -> Effects {
        let Some(place) = self.tree.place_of(id) else { return Effects { error: Some("no such piece in the program".into()), ..Effects::default() } };
        let before = self.tree.clone();
        match self.tree.items_at(place) {
            Some(list) => list.retain(|x| *x != id),
            None => return Effects { error: Some("that piece is part of another; delete that one".into()), ..Effects::default() },
        }
        self.tree.forget(id);
        self.tidy_empty();
        self.tree.tidy();
        self.commit(before, Effects { redraw: true, ..Effects::default() }).unwrap_or_else(|e| e)
    }

    fn up(&mut self, ev: PointerEvent) -> Effects {
        let Some(press) = self.presses.remove(&ev.pointer_id) else {
            return Effects::default();
        };
        if let Some(d) = press.drag {
            return self.drop(d);
        }
        if press.palette_item.is_some() {
            return Effects { hit: true, ..Effects::default() };
        }
        if let Some(c) = press.crumb {
            let mut fx = match c {
                NAV_BACK => self.focus_back(),
                NAV_FORWARD => self.focus_forward(),
                0 => self.set_focus(None),
                c => self.set_focus(Some(c)),
            };
            fx.hit = true;
            return fx;
        }
        if let Some(t) = press.toggle {
            let mut fx = self.toggle_collapsed(t);
            fx.hit = true;
            return fx;
        }
        if let Some((g, _)) = self.geo.palette_tabs.iter().find(|(_, r)| r.contains(ev.x, ev.y)).cloned() {
            let mut fx = self.set_palette_group(&g);
            fx.hit = true;
            return fx;
        }
        if let Some(c) = press.cell {
            // a drum's cell (and a rhythm of only hits and rests) is a switch; a cell of a pattern with pitches in it asks which step it is
            let drum = self.cell_is_switch(c.term, c.pattern);
            if !drum {
                if let Some(req) = self.edit_request(c.term) {
                    self.selected = Some(c.term);
                    return Effects { redraw: true, hit: true, edit: Some(req), cursor: Cursor::Text, ..Effects::default() };
                }
            }
            let mut fx = self.toggle(c.term);
            if drum {
                fx.info = Some(self.step_hint(c.term).0).filter(|s| !s.is_empty());
            }
            return fx;
        }
        let Some(id) = press.piece else { return Effects::default() };
        if let Some(req) = self.edit_request(id) {
            self.selected = Some(id);
            return Effects { redraw: true, hit: true, edit: Some(req), cursor: Cursor::Text, ..Effects::default() };
        }
        // a tap on a piece inside another: the view focuses on it (a breadcrumb leads back out)
        if let Some(z) = self.zoom_target(id) {
            let mut fx = self.set_focus(Some(z));
            fx.hit = true;
            return fx;
        }
        self.selected = self.draggable(id).or(Some(id));
        Effects { redraw: true, hit: true, ..Effects::default() }
    }

    fn cancel(&mut self, ev: PointerEvent) -> Effects {
        if let Some(Press { drag: Some(d), .. }) = self.presses.remove(&ev.pointer_id) {
            self.tree = d.before;
            self.reprint();
            self.relayout();
        }
        Effects { redraw: true, ..Effects::default() }
    }

    fn drop(&mut self, d: Drag) -> Effects {
        let before = d.before.clone();
        let mut fx = Effects { redraw: true, hit: true, ..Effects::default() };
        if d.over_trash {
            for id in &d.items {
                self.tree.forget(*id);
            }
        } else if let Some(t) = &d.target {
            if Some(t.place) != d.origin {
                // a blank line above it stays where it was
                if let Some(p) = self.tree.pieces.get_mut(&d.items[0]) {
                    p.blank_before = false;
                }
            }
            let index = match t.place {
                Place::Top { index, .. } | Place::In { index, .. } => index,
                Place::Child { .. } => 0,
            };
            match self.tree.items_at(t.place) {
                Some(items) => {
                    let at = index.min(items.len());
                    for (k, id) in d.items.iter().enumerate() {
                        items.insert(at + k, *id);
                    }
                }
                None => return self.reject(before, "that place is gone".into()),
            }
        } else if d.statement && self.focus.is_some() {
            return self.reject(before, "drop it in a slot here, or go back out to the program (the breadcrumb) to put it on the canvas".into());
        } else if d.statement {
            if let Some(p) = self.tree.pieces.get_mut(&d.items[0]) {
                p.blank_before = false;
            }
            self.tree.stacks.push(TopStack { x: d.x - d.dx, y: d.y - d.dy, items: d.items.clone() });
        } else {
            let nt = self.tree.get(d.items[0]).nt;
            return self.reject(before, format!("a {} goes in a slot that takes one; drop it there, or on the trash", what(nt)));
        }
        self.tidy_empty();
        self.tree.tidy();
        self.commit(before, fx.clone()).unwrap_or_else(|e| {
            fx = e;
            fx.clone()
        })
    }

    /// Put `before` back: the change did not make a program that reads.
    fn reject(&mut self, before: Tree, why: String) -> Effects {
        self.tree = before;
        self.reprint();
        self.relayout();
        Effects { redraw: true, hit: true, snap_rejected: true, error: Some(why), ..Effects::default() }
    }

    /// Print the changed tree and keep it if its text reads (then `before` is an undo step); else put `before` back.
    fn commit(&mut self, before: Tree, mut fx: Effects) -> Result<Effects, Effects> {
        let old = std::mem::take(&mut self.text);
        self.reprint();
        if let Err(why) = reads(&self.text) {
            self.text = old;
            return Err(self.reject(before, why));
        }
        fx.text_changed = self.text != old;
        if self.tree != before {
            self.undo.push(before);
            self.redo.clear();
        }
        self.relayout();
        self.keep_focus(&mut fx);
        Ok(fx)
    }

    /// A deck line with no parts, a part with no pattern, a group or cycle with nothing in it: gone.
    fn tidy_empty(&mut self) {
        loop {
            let mut gone = None;
            for id in self.tree.live() {
                let p = self.tree.get(id);
                let empty_list = |k: &SegKind| matches!(k, SegKind::List { items, .. } if items.is_empty());
                let dead = match p.kind {
                    PieceKind::DeckLine => p.segs.iter().any(|s| matches!(&s.kind, SegKind::List { accepts: "pitem", items, .. } if items.is_empty())),
                    PieceKind::Pattern | PieceKind::Cycle | PieceKind::Group => p.segs.iter().any(|s| empty_list(&s.kind)),
                    _ => false,
                };
                if dead {
                    gone = Some(id);
                    break;
                }
            }
            let Some(id) = gone else { return };
            // a pattern takes its part with it
            let id = if self.tree.get(id).kind == PieceKind::Pattern && self.tree.parent_of(id).is_some_and(|p| self.tree.get(p).kind == PieceKind::Part) { self.tree.parent_of(id).unwrap() } else { id };
            match self.tree.place_of(id) {
                Some(place @ (Place::Top { .. } | Place::In { .. })) => {
                    if let Some(items) = self.tree.items_at(place) {
                        items.retain(|x| *x != id);
                    }
                    self.tree.forget(id);
                }
                _ => return,
            }
        }
    }

    /// Is the cell a plain switch (drum part, or a pattern of nothing but hits and rests, with no part to say which note)?
    fn cell_is_switch(&self, term: PieceId, pattern: PieceId) -> bool {
        if crate::vocab::DRUMS.contains(&self.tree.get(term).role.as_str()) {
            return true;
        }
        let Some(SegKind::List { items, .. }) = self.tree.get(pattern).segs.first().map(|s| &s.kind) else { return false };
        self.tree.get(term).role.is_empty() && items.iter().all(|i| matches!(self.tree.get(*i).text.trim_end_matches(|c: char| "!^&.".contains(c)), "x" | "~"))
    }

    fn toggle(&mut self, term: PieceId) -> Effects {
        let before = self.tree.clone();
        let p = self.tree.get_mut(term);
        if p.text.starts_with('~') {
            p.text = if p.memo.is_empty() { "x".into() } else { std::mem::take(&mut p.memo) };
        } else {
            p.memo = std::mem::replace(&mut p.text, "~".into());
        }
        self.commit(before, Effects { redraw: true, hit: true, ..Effects::default() }).unwrap_or_else(|e| e)
    }

    /// The native input a tap on `id` asks for, if it is a field (or a raw piece, a comment, a header line).
    fn edit_request(&self, id: PieceId) -> Option<EditRequest> {
        let p = self.tree.try_get(id)?;
        let mut kind = p.field.clone()?;
        let (mut hint, mut links, mut option_labels): (String, Vec<EditLink>, Vec<String>) = (String::new(), Vec::new(), Vec::new());
        if p.kind == PieceKind::Field && p.nt == "atom" {
            let key = self.program_key();
            let mut options = crate::vocab::atom_options(&p.role, key.as_deref());
            // a step that is none of the pickable ones (a `$param`, a let's name) stays what it is in the list
            if !options.contains(&p.text) {
                options.insert(0, p.text.clone());
            }
            kind = FieldKind::Choice { options };
            (hint, links) = self.step_hint(id);
        }
        let mut suggestions = Vec::new();
        self.complete(id, &mut kind, &mut suggestions);
        if p.kind == PieceKind::Field && p.nt == "atom" {
            if let FieldKind::Choice { options } = &kind {
                option_labels = crate::vocab::atom_labels(&p.role, self.program_key().as_deref(), options);
            }
        }
        let rect = *self.geo.rects.get(&id)?;
        Some(EditRequest { piece_id: id, rect, kind, value: p.text.clone(), hint, option_labels, links, suggestions })
    }

    pub fn edit_field(&mut self, piece_id: PieceId, value: &str) -> Effects {
        let refuse = |why: &str| Effects { redraw: false, error: Some(why.to_string()), ..Effects::default() };
        if !self.tree.live().contains(&piece_id) {
            return refuse("no such piece in the program");
        }
        let p = self.tree.get(piece_id).clone();
        if p.field.is_none() {
            return refuse("this piece has no field to edit");
        }
        let v = value.trim_end_matches(['\n', '\r']);
        let new = match p.kind {
            PieceKind::Field | PieceKind::RawValue => {
                let v = v.trim();
                if v.is_empty() {
                    return refuse("a value is needed");
                }
                if v.contains('\n') {
                    return refuse("one line only");
                }
                if matches!(p.nt, "NAME" | "sexpr") && !crate::vocab::is_name(v) {
                    return refuse("a name: letters, digits, - and _");
                }
                crate::vocab::canonical_value(p.nt, v)
            }
            PieceKind::Comment => {
                if v.contains('\n') {
                    return refuse("a comment is one line");
                }
                if v.trim_start().starts_with('#') {
                    v.trim().to_string()
                } else {
                    format!("# {}", v.trim())
                }
            }
            PieceKind::Header => {
                if !v.starts_with("#!") || v.contains('\n') {
                    return refuse("a header line starts with #!");
                }
                v.to_string()
            }
            _ => v.to_string(),
        };
        if new == p.text {
            return Effects::default();
        }
        let before = self.tree.clone();
        self.tree.get_mut(piece_id).text = new;
        self.commit(before, Effects { redraw: true, ..Effects::default() }).unwrap_or_else(|e| e)
    }

    pub fn undo(&mut self) -> Effects {
        let Some(prev) = self.undo.pop() else { return Effects::default() };
        let now = std::mem::replace(&mut self.tree, prev);
        self.redo.push(now);
        self.after_history()
    }

    pub fn redo(&mut self) -> Effects {
        let Some(next) = self.redo.pop() else { return Effects::default() };
        let now = std::mem::replace(&mut self.tree, next);
        self.undo.push(now);
        self.after_history()
    }

    fn after_history(&mut self) -> Effects {
        let old = std::mem::take(&mut self.text);
        self.presses.clear();
        self.reprint();
        self.relayout();
        let mut fx = Effects { redraw: true, text_changed: self.text != old, ..Effects::default() };
        self.keep_focus(&mut fx);
        fx
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    // == Diagnostics ==

    pub fn diagnostics(&self) -> Diagnostics {
        if let Some((t, d)) = self.diag_cache.borrow().as_ref() {
            if *t == self.text {
                return d.clone();
            }
        }
        let env = crate::env::env();
        let chk = djlive::compile::check_with(&self.text, &env);
        let mut out = crate::env::diags_of(&chk.diagnostics, &self.text);
        for (d, src) in out.items.iter_mut().zip(chk.diagnostics.iter()) {
            d.piece_id = self.piece_at_offset(src.span.start, src.span.end);
        }
        *self.diag_cache.borrow_mut() = Some((self.text.clone(), out.clone()));
        out
    }

    /// The innermost piece whose text covers bytes `[start, end)`.
    pub fn piece_at_offset(&self, start: usize, end: usize) -> Option<PieceId> {
        self.ranges
            .iter()
            .filter(|(_, (s, e))| *s <= start && (start < *e || (start == *e && end == start)) && end <= (*e).max(start))
            .min_by_key(|(_, (s, e))| e - s)
            .map(|(id, _)| *id)
    }

    /// Where a piece's text is in `to_text()`.
    pub fn range_of(&self, id: PieceId) -> Option<(usize, usize)> {
        self.ranges.get(&id).copied()
    }
}

/// Does `text` read (no parse errors)? The first error's message when not.
fn reads(text: &str) -> Result<(), String> {
    let parsed = djlive::parse::parse_with(text, &crate::env::env());
    match parsed.diagnostics.iter().find(|d| d.is_error()) {
        Some(d) => Err(d.message.clone()),
        None => Ok(()),
    }
}

fn what(nt: &str) -> &'static str {
    match nt {
        "part" => "part",
        "param" => "setting like vel=",
        "atom" | "call" => "step or pattern call",
        "sexpr" => "section name",
        _ => "piece",
    }
}
