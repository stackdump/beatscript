# Blocks: what the web host asks of the workspace contract

The web host (site/web/js/blocks.js, branch `feat/blocks-web`) draws the `beatscript_blocks` workspace and forwards input.
It changes no crate logic. This file lists what the host relies on that docs/blocks.md (branch `feat/blocks-core`) should
say, or does not say yet. Until the crate is pushed, site/web/blocks/stub/beatscript_blocks.js implements exactly this
surface. Each item names what the host does when the item is missing.

## The surface the host calls

| Call | The host uses it for | If missing |
|---|---|---|
| `default init()` (wasm-bindgen `--target web`) | loading the package from `site/web/blocks/pkg/beatscript_blocks.js` | the stub is used |
| `Workspace.from_text(text)` | showing Blocks, and again whenever the text changes elsewhere (an MCP eval, an example, a link) | throws: the view says "cannot be shown as blocks yet (line N: message)" |
| `ws.to_text()` | after an Effects with `text_changed`, written into the code editor as an edit | required |
| `ws.layout(viewport_json)` → DisplayList JSON | every frame that needs a redraw | required |
| `ws.pointer(event_json)` → Effects JSON | pointer down / move / up / cancel, in world units | required |
| `ws.edit_field(piece_id, value)` → Effects | the native field's value on Enter, change or blur | required |
| `ws.undo()`, `ws.redo()` → Effects | Cmd/Ctrl+Z, Shift+Cmd/Ctrl+Z, Ctrl+Y | the keys do nothing |
| `ws.set_diagnostics(report_json)` | the page's check report `{diagnostics:[{line, col, end_col, start, end, severity, message}]}` after every check | no highlights |
| `ws.free()` | dropping a workspace when the text is read again | leaked until GC |

## What the host assumes; please confirm or correct in docs/blocks.md

1. **World units and the camera.** The host owns pan and zoom. `pointer()` gets world coordinates
   (`world = cam + css / zoom`); `layout()` gets `{x, y, w, h, scale}`: the world rect the canvas shows and device px per
   world unit (for culling and text detail). Ops are in world units.
2. **Display list ops.** `{ops: [...], bounds?: {x, y, w, h}}`, drawn in order:
   - `{op: "path", d: <SVG path string>, fill?, stroke?, width?, alpha?, shadow?, piece_id, category?, bbox?: {x, y, w, h}}`
   - `{op: "text", x, y, text, size, color, weight?, mono?, italic?, align?, baseline?, max_width?, piece_id?}`
   - `{op: "cell", x, y, w, h, on, accent?, beat?, playing?, color?, piece_id, step}` (a step of a grid)
   - `{op: "highlight", kind: "error" | "snap" | "selected", d? | rect?, color?, piece_id?, message?}`
   - `{op: "rect", x, y, w, h, fill}`
   An op the host does not know is skipped, so new ops can be added without a host change.
3. **`category` and `bbox` on a piece's path op.** The e2e test (site/test/blocks-browser.mjs) finds "a part", "the
   tempo statement" and "a header line" by them, and so would an accessibility tree later. **Request:** carry
   `category` (the grammar area: header, comment, song, define, section, deck, part, arrange, master, raw) and `bbox` on
   the outline op of every piece.
4. **Effects.** `{redraw, text_changed, edit: null | {piece_id, kind: "text" | "number" | "select", value, options?, min?,
   max?, step?, label?, rect: <world rect>}, cursor?, captured, snap_rejected?}`.
   - **Request: `captured: false`** on a `down` that hit no piece, so the host pans the camera instead. Without it a
     drag on empty canvas does nothing.
   - **Request: `snap_rejected: true`** on an `up` that dropped a piece where the grammar does not allow it. The host
     shakes the canvas and says "That piece does not fit there."
5. **Pointer events.** `{kind: "down" | "move" | "up" | "cancel", x, y, pointer_id, button, shift, touch}`. A second
   finger sends `cancel` for the first finger's press, and the two then pinch the camera. The crate never sees a pinch.
   A `move` with no press is sent for a mouse (hover cursor).
6. **Piece ids are strings** that stay stable across `layout()` calls for one workspace. The host passes them back
   unchanged to `edit_field`.
7. **`cid()`.** The host shows the page's own CID, from its check of the text. It never calls `cid()`, so a toggle
   cannot change the CID shown. (`cid()` is fine to keep for Android.)

## Gaps the host works around

- **The playing step.** A `cell` op could carry `playing: true` for the step the engine is on, which the host already
  draws. That needs the host to pass the transport position (bar, step) to `layout()`. **Request:** an optional
  `viewport.play = {deck, bar, step}`. Not needed for v1.
- **Scroll to a piece.** `piece_rect(piece_id)` → world rect, for "jump to the first problem" from the problems list.
  The stub has it; the host does not call it yet.
- **Keyboard focus between pieces.** This is an accessibility gap for v1: the canvas is one focusable element, and the
  arrow keys pan it.
