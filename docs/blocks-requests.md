# Blocks: what the web host asks of the workspace contract

The web host is site/web/js/blocks.js on branch `feat/blocks-web`. It draws the `beatscript_blocks` workspace and forwards
input, and it changes no crate logic. It is written against **contract v1** (docs/blocks.md, `feat/blocks-core`). This
file lists what the host relies on beyond that text, and what it would like added. The host already handles each item
when it is missing, so none of them blocks it.

The stand-in, site/web/blocks/stub/beatscript_blocks.js, has the v1 surface plus one stub-only method, `set_report`
(below). The page uses the stub when site/web/blocks/pkg/ is not built, or with `?blocks=stub`.

## How the host uses v1

- **`from_text`.** Called when Blocks is shown, and again whenever the editor's text is not the workspace's text (an MCP
  eval, an example, a link, typing in Code). The thrown Diagnostics JSON is shown as one line: "This text cannot be
  shown as blocks yet (line N: message). Fix it in Code; the program is unchanged."
- **The text is never written on a toggle**, so the CID shown cannot change. The host never calls `cid()`; it shows the
  page's own check of the text.
- **`to_text` after `text_changed`.** The result goes into the code editor as an edit, and the page checks it at once.
  Because `to_text` is `format(t)`, the first edit in Blocks also formats any text that was not canonical (see the
  open questions in the run's result).
- **`layout(viewport)`.** Called before any `pointer()` once a redraw is due, as docs/blocks.md asks, and otherwise once a
  frame. The viewport is `{x, y, w, h, scale}`, where `scale` is device px per world unit (zoom × devicePixelRatio).
- **`diagnostics()`.** Called each time the workspace gets new text: after `from_text`, and after an edit is committed.
  It is never called on a re-check of unchanged text, because the crate runs check itself.
- **Effects.** `hit: false` on a down makes the host pan the camera. `snap_rejected` shakes the canvas, and `error`, or
  "That piece does not fit there." when there is none, is shown as a toast. `cursor` is used as the CSS cursor (the
  names match). An `edit` request opens a native field: `number` gets an `<input type=number>`, `name` and `text` an
  `<input type=text>`, `choice` a `<select>`. Enter, change or blur commits it with `edit_field`; Esc cancels and
  calls nothing.
- **Pointer events.** The host sends exactly `{kind, x, y, pointer_id}`. When a second finger lands, it sends `cancel`
  for the first finger's press, and the two fingers pinch the camera. The crate never sees a pinch.
- **Ops.** `path` (fill, then `stroke` at `stroke_width`), `text` (`bold`, `mono`, baseline, left), `cell` (radius 3),
  `highlight` (a 3-unit stroke; `error` and `warning` dashed). An op tag the host does not know is skipped.

## Since contract v1's later commits (feat/blocks-core 5a7dfd5)

The core answered requests 1, 2, 3, 4 and 6 below. The host now uses them:

- **The long-press menu.** A press held still for 500 ms (or a secondary click) sends `long_press`. `Effects.menu` opens
  a small native menu under the piece (Copy as text, Duplicate, Delete; arrow keys and Esc work). A choice calls
  `act(piece_id, action)`, and `Effects.clipboard` goes to `navigator.clipboard`.
- **The playhead.** Each frame's `marks.bar` gives the step within the bar. It is sent with `set_playhead(step)` only
  when it changes, and with `-1` when nothing plays. The crate sets `playing` on those cells, and the host rings them.
- **Piece boxes.** A click on a problem's row in Blocks centres the piece that `diagnostics()` maps it to (from
  `DisplayList.pieces`). With no piece for it, the click falls back to the code editor's caret.
- **The folded palette.** On a narrow viewport the host's starting camera puts the program's left edge just right of
  the folded palette (the crate starts the program at x 374, which is off a phone's screen).

Still open: request 5 (keyboard access between pieces) is v2.

## Requests (optional; the host works without each)

1. **`category` on a piece's `path` op** (the `Category` already in the piece model, lower-case). It would give the e2e
   test and a later accessibility tree a way to tell a part from a statement without reading labels. Today the test
   finds pieces by their `text` ops (`kick`, `tempo …`, `#! …`).
2. **`bbox` on a piece's `path` op** (its world rect). The host would use it to scroll a piece into view when a problem
   in the problems list is clicked. Today that click does nothing in Blocks.
3. **The playing step.** An optional `viewport.play = {bar, step}` (or a `set_playhead(bar, step)` call), so that `cell`
   ops can carry `playing: true`. The host already draws it as a white ring. This is a nice-to-have for v1.
4. **`Effects.error` on a refused drop.** docs/blocks.md says `error` is set "when a drop was rejected". Please keep it
   short ("a part goes in a deck"), because the host shows it as a toast.
5. **Keyboard access between pieces.** This is an accessibility gap. The canvas is one focusable element: the arrow keys
   pan it, Cmd/Ctrl+Z and Shift+Cmd/Ctrl+Z (or Ctrl+Y) undo and redo, and Cmd/Ctrl+Enter evaluates. A
   `key(event_json) -> Effects` taking Tab, arrows and Enter (focus the next piece, open its field) would let a keyboard
   user edit without a pointer. This is v2.

6. **The palette on a phone.** The crate draws its palette, pinned to the viewport, at about 270 world units wide. At
   390 CSS px and zoom 0.8 that is over half the screen. A collapsed palette when `viewport.w` is narrow (only the
   category chips, opening on a tap) would leave the program room. The host can't do this itself without hiding the
   palette.

## Stub-only

`set_report(report_json)`: the stub cannot run check, so the host hands it the page's report. The host calls it only
when the method exists, so it never reaches the real package.
