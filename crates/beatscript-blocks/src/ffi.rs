//! The Android surface (docs/blocks.md, "The Android surface"): a `uniffi::Object` in library mode (UniFFI 0.32). The
//! methods take `&self` (a Mutex inside) and return the same JSON strings as the WASM package.

use crate::api::*;
use std::sync::Mutex;

#[derive(Debug, uniffi::Error)]
pub enum BlocksException {
    /// The text did not read: Diagnostics JSON.
    Parse { diagnostics_json: String },
}


impl std::error::Error for BlocksException {}

impl std::fmt::Display for BlocksException {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BlocksException::Parse { diagnostics_json } => write!(f, "the program does not read: {diagnostics_json}"),
        }
    }
}

#[derive(Clone, Copy, Debug, uniffi::Enum)]
pub enum FfiPointerKind {
    Down,
    Move,
    Up,
    Cancel,
    LongPress,
}

fn json<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_string(v).unwrap_or_default()
}

#[derive(uniffi::Object)]
pub struct BlocksWorkspace {
    inner: Mutex<crate::Workspace>,
}

#[uniffi::export]
pub fn contract_version() -> u32 {
    CONTRACT_VERSION
}

/// The pickers' catalogue as JSON: the grammar's alternations and the host's sets (docs/blocks.md, "Pickers").
#[uniffi::export]
pub fn catalogue() -> String {
    crate::catalogue::catalogue_json()
}

/// Fill the sets only the host knows: `{"voices": [...], "kits": [...], "macros": [...], "snippets": [{name, cid}]}`. Returns
/// an empty string, or why it was refused.
#[uniffi::export]
pub fn set_catalogue(json: String) -> String {
    crate::catalogue::set_host(&json).err().unwrap_or_default()
}

#[uniffi::export]
impl BlocksWorkspace {
    #[uniffi::constructor]
    pub fn from_text(src: String) -> Result<std::sync::Arc<BlocksWorkspace>, BlocksException> {
        crate::Workspace::from_text(&src)
            .map(|w| std::sync::Arc::new(BlocksWorkspace { inner: Mutex::new(w) }))
            .map_err(|d| BlocksException::Parse { diagnostics_json: d.to_json() })
    }
    pub fn to_text(&self) -> String {
        self.inner.lock().unwrap().to_text()
    }
    pub fn cid(&self) -> String {
        self.inner.lock().unwrap().cid()
    }
    pub fn layout(&self, x: f32, y: f32, w: f32, h: f32, scale: f32) -> String {
        json(&self.inner.lock().unwrap().layout(Viewport { x, y, w, h, scale, play: None }))
    }
    pub fn pointer(&self, kind: FfiPointerKind, x: f32, y: f32, pointer_id: u32) -> String {
        let kind = match kind {
            FfiPointerKind::Down => PointerKind::Down,
            FfiPointerKind::Move => PointerKind::Move,
            FfiPointerKind::Up => PointerKind::Up,
            FfiPointerKind::Cancel => PointerKind::Cancel,
            FfiPointerKind::LongPress => PointerKind::LongPress,
        };
        json(&self.inner.lock().unwrap().pointer(PointerEvent { kind, x, y, pointer_id }))
    }
    pub fn edit_field(&self, piece_id: u32, value: String) -> String {
        json(&self.inner.lock().unwrap().edit_field(piece_id, &value))
    }
    pub fn undo(&self) -> String {
        json(&self.inner.lock().unwrap().undo())
    }
    pub fn redo(&self) -> String {
        json(&self.inner.lock().unwrap().redo())
    }
    pub fn diagnostics(&self) -> String {
        json(&self.inner.lock().unwrap().diagnostics())
    }
    pub fn set_playhead(&self, step: Option<u32>) -> String {
        json(&self.inner.lock().unwrap().set_playhead(step))
    }
    pub fn set_palette_group(&self, group: String) -> String {
        json(&self.inner.lock().unwrap().set_palette_group(&group))
    }
    pub fn set_palette(&self, on: bool) {
        self.inner.lock().unwrap().set_palette(on)
    }
    /// Fold the palette to its tabs whatever the viewport's width (a tablet held upright); off: only a narrow viewport folds it.
    pub fn set_palette_tabs(&self, on: bool) {
        self.inner.lock().unwrap().set_palette_tabs(on)
    }
    /// Draw the trash (a bin); off for a phone's sheet.
    pub fn set_trash(&self, on: bool) {
        self.inner.lock().unwrap().set_trash(on)
    }
    pub fn reveal(&self, piece_id: u32) -> String {
        json(&self.inner.lock().unwrap().reveal(piece_id))
    }
    /// The palette's templates as JSON: `[{group, id, text, statement}]` (a phone's add sheet).
    pub fn palette_items(&self) -> String {
        let v: Vec<serde_json::Value> = self.inner.lock().unwrap().palette_templates().into_iter().map(|(g, id, t, s)| serde_json::json!({"group": g, "id": id, "text": t, "statement": s})).collect();
        json(&v)
    }
    /// Insert a copy of a palette template after `anchor` (0: at the end), as a drop would. Returns Effects JSON.
    pub fn insert_template(&self, item: u32, anchor: u32) -> String {
        json(&self.inner.lock().unwrap().insert_template(item, if anchor == 0 { None } else { Some(anchor) }))
    }
    /// Back through the views visited (view navigation only: never the text or undo). Returns Effects JSON.
    pub fn focus_back(&self) -> String {
        json(&self.inner.lock().unwrap().focus_back())
    }
    /// Forward again after `focus_back`. Returns Effects JSON.
    pub fn focus_forward(&self) -> String {
        json(&self.inner.lock().unwrap().focus_forward())
    }
    /// Up one level. Returns Effects JSON.
    pub fn focus_up(&self) -> String {
        json(&self.inner.lock().unwrap().focus_up())
    }
    pub fn act(&self, piece_id: u32, action: String) -> String {
        json(&self.inner.lock().unwrap().act(piece_id, &action))
    }
    /// Focus the view on a piece; None: back to the whole program. Returns Effects JSON.
    pub fn set_focus(&self, piece_id: Option<u32>) -> String {
        json(&self.inner.lock().unwrap().set_focus(piece_id.filter(|i| *i != 0)))
    }
    pub fn focus(&self) -> Option<u32> {
        self.inner.lock().unwrap().focus()
    }
    /// Follow: `{"step":4,"spans":[[start,end],...]}` (bytes of toText()) of what sounds now. Returns FollowState JSON.
    pub fn follow(&self, input: String) -> String {
        let i = serde_json::from_str::<FollowInput>(&input).unwrap_or_default();
        json(&self.inner.lock().unwrap().follow(i))
    }
    pub fn set_collapsed(&self, piece_id: u32, collapsed: bool) -> String {
        json(&self.inner.lock().unwrap().set_collapsed(piece_id, collapsed))
    }
    pub fn toggle_collapsed(&self, piece_id: u32) -> String {
        json(&self.inner.lock().unwrap().toggle_collapsed(piece_id))
    }
}
