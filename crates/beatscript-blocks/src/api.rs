//! The types of the contract (docs/blocks.md): what a host hands in and what it is handed back. Every type here is
//! serialised to the JSON the WASM package and the UniFFI object return, so a field added here is a field added to both.

use serde::{Deserialize, Serialize};

/// The contract's version. A rename or a removal in this file bumps it; an added field does not.
pub const CONTRACT_VERSION: u32 = 1;

/// A piece's id: stable for the life of a [`crate::Workspace`], across edits and undo.
pub type PieceId = u32;

/// The visible world rectangle and the zoom. `layout` uses it only to cull.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Viewport {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    #[serde(default = "one")]
    pub scale: f32,
    /// The transport's step within the bar (0-based), or -1 when stopped; absent: as last set. Cells of that step are
    /// drawn `playing`. (Workspace::set_playhead does the same.)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub play: Option<i32>,
}

fn one() -> f32 {
    1.0
}

impl Viewport {
    /// A viewport that culls nothing.
    pub fn everything() -> Viewport {
        Viewport { x: -1.0e6, y: -1.0e6, w: 2.0e6, h: 2.0e6, scale: 1.0, play: None }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    pub fn intersects(&self, o: &Rect) -> bool {
        self.x < o.x + o.w && o.x < self.x + self.w && self.y < o.y + o.h && o.y < self.y + self.h
    }
    pub fn union(&self, o: &Rect) -> Rect {
        if self.w <= 0.0 && self.h <= 0.0 {
            return *o;
        }
        let x = self.x.min(o.x);
        let y = self.y.min(o.y);
        Rect { x, y, w: (self.x + self.w).max(o.x + o.w) - x, h: (self.y + self.h).max(o.y + o.h) - y }
    }
}

/// A colour, 0xRRGGBBAA; serialised as `"#rrggbbaa"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgba(pub u32);

impl Rgba {
    pub fn hex(&self) -> String {
        format!("#{:08x}", self.0)
    }
}

impl Serialize for Rgba {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.hex())
    }
}

impl<'de> Deserialize<'de> for Rgba {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Rgba, D::Error> {
        let s = String::deserialize(d)?;
        let h = s.trim_start_matches('#');
        let v = u32::from_str_radix(h, 16).map_err(serde::de::Error::custom)?;
        Ok(Rgba(if h.len() == 6 { (v << 8) | 0xff } else { v }))
    }
}

/// The display list: ops in paint order, in world units.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DisplayList {
    /// The whole content (not only what the viewport shows).
    pub bounds: Rect,
    pub ops: Vec<Op>,
    /// The ids of the palette's pieces (templates: dragging one makes a new piece; they are not in the program).
    #[serde(default)]
    pub palette_ids: Vec<PieceId>,
    /// The trash: a piece dropped on it is deleted.
    #[serde(default)]
    pub trash: Rect,
    /// Every piece of the program laid out, in paint order: its rectangle and a label (for an accessibility tree, or
    /// to scroll a piece into view).
    #[serde(default)]
    pub pieces: Vec<PieceBox>,
    /// The piece the view is focused on (`set_focus`, or a tap on a nested piece): only it is laid out, at the program's
    /// origin, and `bounds` is its rectangle. `None`: the whole program.
    #[serde(default)]
    pub focus: Option<PieceId>,
    /// The way back out of a focus, drawn pinned to the top of the viewport: the program (`piece_id` 0), then each piece
    /// the focused one is inside, then the focused one. A tap on one focuses it. Empty with no focus.
    #[serde(default)]
    pub crumbs: Vec<Crumb>,
    /// The breadcrumb's back and forward buttons are live: there is an earlier / later view in the history of views visited.
    #[serde(default)]
    pub can_back: bool,
    #[serde(default)]
    pub can_forward: bool,
    /// The palette's panel as drawn (zero when it is off): what a host keeps clear when it fits a focus to the view.
    #[serde(default)]
    pub palette_panel: Rect,
}

/// What the transport sounds now, for follow (docs/blocks.md, "Follow"): the step within the bar and the byte spans, in
/// `to_text()`, of what is playing (the section's header, the lines that fired). No spans: nothing plays.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FollowInput {
    #[serde(default)]
    pub step: Option<u32>,
    #[serde(default)]
    pub spans: Vec<[usize; 2]>,
}

/// What follow found, and where it is in the world (after the layout it implies).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FollowState {
    /// The statements sounding now (the lines that fired), in program order.
    pub sounding: Vec<PieceId>,
    /// The containers playing now (a section, a repeat, a loop, a def), outermost first.
    pub active: Vec<PieceId>,
    /// Collapsed pieces follow is holding open because something inside them sounds. They fold again when it moves on;
    /// a piece the user opened is never folded by follow.
    pub opened: Vec<PieceId>,
    /// The outermost active container's rectangle, when it is laid out (keep it in view when it fits).
    pub section: Option<Rect>,
    /// The sounding statements' rectangle, when laid out (keep it in view when the section does not fit).
    pub sounding_rect: Option<Rect>,
    /// The view is focused on a piece that holds nothing that sounds: a host that is not paused goes back out.
    pub leave_focus: bool,
    /// Something drawn changed: lay out and draw again.
    pub redraw: bool,
}

/// One step of the breadcrumb back out of a focus.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Crumb {
    /// The piece this step focuses; 0 is the whole program.
    pub piece_id: PieceId,
    pub label: String,
    /// Where it is drawn (world units, pinned to the viewport).
    pub rect: Rect,
    /// A step below the focus on the branch it came up from, drawn dimmed: a tap goes back down to it. Not a way out: the way out is the last crumb that is not `ahead`.
    #[serde(default)]
    pub ahead: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PieceBox {
    pub piece_id: PieceId,
    pub rect: Rect,
    pub category: Category,
    /// The piece kind (`Setting`, `DeckLine`, `Part`, `Field` ...).
    pub kind: String,
    /// What it says: a field's value, a statement's first line.
    pub label: String,
    /// It has a collapse toggle (a container with nesting: a section, a def, a deck line, a call, a cycle, a group).
    #[serde(default)]
    pub collapsible: bool,
    /// It is drawn collapsed: one row that says what it holds.
    #[serde(default)]
    pub collapsed: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
    /// A piece's outline: SVG path data (absolute `M L Q A Z` only). Fill, then stroke. `piece_id` 0 is chrome (the
    /// palette's panel, the trash, the header hat).
    Path { piece_id: PieceId, d: String, fill: Rgba, stroke: Rgba, stroke_width: f32, category: Category, bbox: Rect },
    /// Text at a baseline, left-aligned.
    Text { piece_id: PieceId, x: f32, y: f32, text: String, size: f32, color: Rgba, bold: bool, mono: bool },
    /// One step of a pattern's grid: a rounded rectangle (radius 3).
    /// `label`: the pitch a lit cell holds, written in it (`c3`, `3`, `V`); empty for a rest and for a plain `x` (the key's root or the drum).
    Cell { piece_id: PieceId, step: u8, x: f32, y: f32, w: f32, h: f32, on: bool, accent: bool, playing: bool, color: Rgba, #[serde(default, skip_serializing_if = "String::is_empty")] label: String },
    /// A stroke of `color`, 3 units wide, along `d`.
    Highlight { piece_id: PieceId, d: String, kind: HighlightKind, color: Rgba },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HighlightKind {
    Error,
    Warning,
    Snap,
    Selected,
    Drop,
    /// Follow: a container playing now (the section, a repeat, a def being called).
    Active,
    /// Follow: a statement that sounds now (the line that fired).
    Sounding,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PointerKind {
    Down,
    Move,
    Up,
    Cancel,
    /// A press held still (the host decides how long; about 500 ms): asks for the piece's menu (`Effects.menu`). It ends
    /// the pointer's press, so no `up` need follow.
    LongPress,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PointerEvent {
    pub kind: PointerKind,
    pub x: f32,
    pub y: f32,
    #[serde(default)]
    pub pointer_id: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cursor {
    #[default]
    Default,
    Grab,
    Grabbing,
    Pointer,
    Text,
}

/// What the native input for a field is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FieldKind {
    Number,
    Name,
    Text,
    Choice { options: Vec<String> },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EditRequest {
    pub piece_id: PieceId,
    pub rect: Rect,
    pub kind: FieldKind,
    pub value: String,
    /// Where the step's sound comes from, in words ("root of am, oct 2"); empty when there is nothing to say.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub hint: String,
    /// Words worth offering to a text field as it is typed (a duration, a timing, a guard's operators, a def's name, a
    /// sound): the grammar's and the program's own. The field still takes anything.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub suggestions: Vec<String>,
    /// What each option of a `Choice` is called, one for each (empty: the option's own text).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub option_labels: Vec<String>,
    /// Pieces the hint names (the key line, an `oct=`, the let or def a step comes from): the host offers each as a link and
    /// calls `reveal(piece_id)` when it is followed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<EditLink>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EditLink {
    pub label: String,
    pub piece_id: PieceId,
}

/// What a host does after an event.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Effects {
    /// Call `layout()` and draw again.
    pub redraw: bool,
    /// `to_text()` and `cid()` changed.
    pub text_changed: bool,
    /// A `Down` landed on a piece (false: the host may pan).
    pub hit: bool,
    /// Show a native input over `rect` for this field piece.
    pub edit: Option<EditRequest>,
    /// An edit was refused or a drop rejected: say this near the piece.
    pub error: Option<String>,
    /// The last drop could not snap where it was let go.
    pub snap_rejected: bool,
    pub cursor: Cursor,
    /// Show a menu of these actions for a piece (a long press); the host calls `act(piece_id, action)` with the one chosen.
    #[serde(default)]
    pub menu: Option<MenuRequest>,
    /// Put this text on the clipboard (the `copy` action).
    #[serde(default)]
    pub clipboard: Option<String>,
    /// The focus changed (into a piece, back out, or gone with its piece): the host fits its camera to the new layout's
    /// `bounds`, or puts back the camera it had before it went in.
    #[serde(default)]
    pub focus_changed: bool,
    /// A line to say, not an error (a drum cell's tap: what the hit plays).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub info: Option<String>,
    /// Bring this world rectangle into view (the `reveal` call: a link was followed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reveal: Option<Rect>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MenuRequest {
    pub piece_id: PieceId,
    pub rect: Rect,
    /// Of `copy`, `duplicate`, `delete`.
    pub actions: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
    Info,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Diag {
    pub message: String,
    pub severity: Severity,
    /// 1-based, in the text the diagnostic is of.
    pub line: u32,
    /// 1-based, in characters.
    pub col: u32,
    pub piece_id: Option<PieceId>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Diagnostics {
    pub items: Vec<Diag>,
}

impl Diagnostics {
    pub fn has_errors(&self) -> bool {
        self.items.iter().any(|d| d.severity == Severity::Error)
    }
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{\"items\":[]}".into())
    }
}

impl std::fmt::Display for Diagnostics {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for d in &self.items {
            writeln!(f, "{}:{}: {:?}: {}", d.line, d.col, d.severity, d.message)?;
        }
        Ok(())
    }
}

impl std::error::Error for Diagnostics {}

/// The colour category of a piece.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Settings,
    Structure,
    Deck,
    Part,
    Pattern,
    Control,
    Value,
    Comment,
    Raw,
    /// A variable: a def's `$name` where it is used, and the def's parameter where it is declared (a field's colour only;
    /// no piece kind is a Variable).
    Variable,
    /// A line's target (`master:`, `control:`, `deck A:`): the tab drawn behind it (a draw op's category only).
    Label,
}
