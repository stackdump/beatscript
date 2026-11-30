//! The workspace: a program as pieces, and everything a host asks of it (docs/blocks.md).

use crate::api::*;
use crate::model::{print, Ranges, Tree};

pub struct Workspace {
    pub(crate) tree: Tree,
    /// The text the tree prints, and where each piece went in it.
    pub(crate) text: String,
    pub(crate) ranges: Ranges,
}

impl Workspace {
    pub fn from_text(src: &str) -> Result<Workspace, Diagnostics> {
        let env = crate::env::env();
        let text = djlive::format::format(src, &env).map_err(|ds| crate::env::diags_of(&ds, src))?;
        let parsed = djlive::parse::parse_with(&text, &env);
        let comments: Vec<(usize, usize)> = parsed.comments.iter().map(|s| (s.start, s.end)).collect();
        let tree = crate::build::build(&text, &comments);
        let mut ws = Workspace { tree, text: String::new(), ranges: Ranges::new() };
        ws.reprint();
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
