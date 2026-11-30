//! The workspace: a program as pieces (first push: the text and its CID; the piece model follows on this branch).

use crate::api::*;

pub struct Workspace {
    text: String,
}

impl Workspace {
    pub fn from_text(src: &str) -> Result<Workspace, Diagnostics> {
        let env = crate::env::env();
        let text = djlive::format::format(src, &env).map_err(|ds| crate::env::diags_of(&ds, src))?;
        Ok(Workspace { text })
    }
    pub fn to_text(&self) -> String {
        self.text.clone()
    }
    pub fn cid(&self) -> String {
        crate::env::cid_of(&self.text).unwrap_or_default()
    }
    pub fn layout(&mut self, _viewport: Viewport) -> DisplayList {
        DisplayList::default()
    }
    pub fn pointer(&mut self, _ev: PointerEvent) -> Effects {
        Effects::default()
    }
    pub fn edit_field(&mut self, _piece_id: PieceId, _value: &str) -> Effects {
        Effects::default()
    }
    pub fn undo(&mut self) -> Effects {
        Effects::default()
    }
    pub fn redo(&mut self) -> Effects {
        Effects::default()
    }
    pub fn diagnostics(&self) -> Diagnostics {
        Diagnostics::default()
    }
}
