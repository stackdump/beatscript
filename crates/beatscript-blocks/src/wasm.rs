//! The WASM package `beatscript_blocks` (docs/blocks.md, "The WASM package"): one class, `Workspace`, whose methods keep
//! the Rust names and take and return JSON strings.

use crate::api::*;
use wasm_bindgen::prelude::*;

fn json<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_string(v).unwrap_or_else(|e| format!("{{\"error\":{:?}}}", e.to_string()))
}

/// Runs once as the module is instantiated: a panic is written to the console (console.error, with its message and
/// place) before it becomes the trap the page sees, "RuntimeError: unreachable". The page's recovery from that trap
/// (blocks.js `_trapped`) is unchanged; the console now says which panic it was.
#[wasm_bindgen(start)]
pub fn start() {
    console_error_panic_hook::set_once();
}

#[wasm_bindgen]
pub fn contract_version() -> u32 {
    CONTRACT_VERSION
}

/// The pickers' catalogue as JSON: the grammar's alternations and the host's sets (docs/blocks.md, "Pickers").
#[wasm_bindgen]
pub fn catalogue() -> String {
    crate::catalogue::catalogue_json()
}

/// Fill the sets only the host knows: `{"voices": [...], "kits": [...], "macros": [...], "snippets": [{name, cid}]}`. Returns
/// an empty string, or why it was refused.
#[wasm_bindgen]
pub fn set_catalogue(json: &str) -> String {
    crate::catalogue::set_host(json).err().unwrap_or_default()
}

#[wasm_bindgen(js_name = Workspace)]
pub struct WasmWorkspace {
    inner: crate::Workspace,
}

#[wasm_bindgen(js_class = Workspace)]
impl WasmWorkspace {
    /// Throws a JSON string of Diagnostics when the text does not read.
    pub fn from_text(src: &str) -> Result<WasmWorkspace, JsValue> {
        crate::Workspace::from_text(src).map(|inner| WasmWorkspace { inner }).map_err(|d| JsValue::from_str(&d.to_json()))
    }
    pub fn to_text(&self) -> String {
        self.inner.to_text()
    }
    pub fn cid(&self) -> String {
        self.inner.cid()
    }
    /// `viewport`: `{x, y, w, h, scale}`. Returns DisplayList JSON.
    pub fn layout(&mut self, viewport: &str) -> String {
        let vp = serde_json::from_str::<Viewport>(viewport).unwrap_or_else(|_| Viewport::everything());
        json(&self.inner.layout(vp))
    }
    /// `event`: `{kind: "down"|"move"|"up"|"cancel", x, y, pointer_id}`. Returns Effects JSON.
    pub fn pointer(&mut self, event: &str) -> String {
        match serde_json::from_str::<PointerEvent>(event) {
            Ok(ev) => json(&self.inner.pointer(ev)),
            Err(e) => json(&Effects { error: Some(format!("not a pointer event: {e}")), ..Effects::default() }),
        }
    }
    pub fn edit_field(&mut self, piece_id: u32, value: &str) -> String {
        json(&self.inner.edit_field(piece_id, value))
    }
    pub fn undo(&mut self) -> String {
        json(&self.inner.undo())
    }
    pub fn redo(&mut self) -> String {
        json(&self.inner.redo())
    }
    pub fn diagnostics(&self) -> String {
        json(&self.inner.diagnostics())
    }
    /// The transport's step within the bar; -1: stopped. Returns Effects JSON.
    pub fn set_playhead(&mut self, step: i32) -> String {
        json(&self.inner.set_playhead(if step < 0 { None } else { Some(step as u32) }))
    }
    pub fn set_palette_group(&mut self, group: &str) -> String {
        json(&self.inner.set_palette_group(group))
    }
    pub fn set_palette(&mut self, on: bool) {
        self.inner.set_palette(on)
    }
    /// Fold the palette to its tabs whatever the viewport's width (a tablet held upright); off: only a narrow viewport folds it.
    pub fn set_palette_tabs(&mut self, on: bool) {
        self.inner.set_palette_tabs(on)
    }
    /// Draw the trash (a bin); off for a phone's sheet.
    pub fn set_trash(&mut self, on: bool) {
        self.inner.set_trash(on)
    }
    /// Focus the view on a piece; 0 (or a negative id): back to the whole program. Returns Effects JSON.
    pub fn set_focus(&mut self, piece_id: i32) -> String {
        json(&self.inner.set_focus(if piece_id <= 0 { None } else { Some(piece_id as u32) }))
    }
    /// Back through the views visited (a zoom in, up, sideways): view navigation only, never the text or undo. Returns Effects JSON.
    pub fn focus_back(&mut self) -> String {
        json(&self.inner.focus_back())
    }
    /// Forward again after `focus_back`. Returns Effects JSON.
    pub fn focus_forward(&mut self) -> String {
        json(&self.inner.focus_forward())
    }
    /// Up one level (what Escape does). Returns Effects JSON.
    pub fn focus_up(&mut self) -> String {
        json(&self.inner.focus_up())
    }
    /// The focused piece; 0: the whole program.
    pub fn focus(&self) -> u32 {
        self.inner.focus().unwrap_or(0)
    }
    /// Follow: `{step, spans: [[start, end], ...]}` (bytes of `to_text()`) of what sounds now. Returns FollowState JSON.
    pub fn follow(&mut self, input: &str) -> String {
        let i = serde_json::from_str::<FollowInput>(input).unwrap_or_default();
        json(&self.inner.follow(i))
    }
    /// Draw a container piece collapsed (or open). Returns Effects JSON.
    pub fn set_collapsed(&mut self, piece_id: u32, collapsed: bool) -> String {
        json(&self.inner.set_collapsed(piece_id, collapsed))
    }
    pub fn toggle_collapsed(&mut self, piece_id: u32) -> String {
        json(&self.inner.toggle_collapsed(piece_id))
    }
    /// Select a piece and bring it into view (a link in a field's hint). Returns Effects JSON.
    pub fn reveal(&mut self, piece_id: u32) -> String {
        json(&self.inner.reveal(piece_id))
    }
    /// The palette's templates: `[{group, id, text, statement}]`.
    pub fn palette_items(&self) -> String {
        let v: Vec<serde_json::Value> = self.inner.palette_templates().into_iter().map(|(g, id, t, s)| serde_json::json!({"group": g, "id": id, "text": t, "statement": s})).collect();
        json(&v)
    }
    /// Insert a copy of a palette template after `anchor` (0: at the end), as a drop would. Returns Effects JSON.
    pub fn insert_template(&mut self, item: u32, anchor: u32) -> String {
        json(&self.inner.insert_template(item, if anchor == 0 { None } else { Some(anchor) }))
    }
    /// A menu action (`copy`, `duplicate`, `delete`) on a piece. Returns Effects JSON.
    pub fn act(&mut self, piece_id: u32, action: &str) -> String {
        json(&self.inner.act(piece_id, action))
    }
}
