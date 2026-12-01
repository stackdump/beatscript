# Blocks on a phone

At 600 CSS px wide and under (and in the Android app) Blocks is a **list**, not the canvas. It is a different view of the
same tree: the grammar, the snapping and the CID are the workspace's (`crates/beatscript-blocks`), never this view's.
Desktop and tablet keep the canvas. `?blocks-layout=list|canvas` picks one for a load (to compare).

| | Canvas (wider pages) | List (phone) |
|---|---|---|
| the program | a canvas you pan and zoom | one statement per row, full width, nested statements indented, scrolls vertically only |
| a pattern | a step grid | a strip of cells in the row (it shrinks to fit: nothing runs off the right edge) |
| edit a piece | tap it (zoom into it) | tap the row: a **bottom sheet** opens with the piece, focused, on the canvas (fields, the step grid, the note picker) |
| leave it | the back control top left, Escape, a click on empty canvas, a pinch out | swipe the sheet down, tap outside it, or Done; the header shows the `Program › part` breadcrumb |
| add a piece | drag from the palette | **+ add** (a second sheet of the palette's groups): a tap inserts after the chosen row (`insert_template`) |
| delete, duplicate, copy | long press / the bin | the row's **⋮** menu (also *Add below*) |
| Style | a button in the corner | in the list's header, beside + add |
| the playhead | the camera follows | the sounding row is lit, and with follow on the list scrolls to keep it centred; a manual scroll pauses follow |
| a landing | the piece drops and squashes | the new or changed row does the same (a short drop and blink); the four looks restyle the rows |

Targets are 44 px or more; the sheets keep out of the home indicator (`env(safe-area-inset-bottom)`).

## Leaving a zoomed view (every host)

There is no X. In a focus the breadcrumb bar has **‹ and ›** (back and forward through the views you visited: a zoom in, up,
sideways to another part; they are view state, never the text, undo or the CID), then the way out (`Program › section › deck`,
a click goes up to it) and, dimmed to its right, **the branch you came up from**: a click goes back down to it. The trail is
dropped only when you go down a different branch. Also: the back control (`← all blocks`, or the parent's name), Escape (up
one level), a click or tap on empty canvas, a pinch out; `Alt+←` / `Alt+→` or `[` / `]` step the history; on the phone a
horizontal swipe on the sheet's header does. The trash is a bin (a piece dragged onto it is deleted), no longer a way out.

The crate owns it: `focus_back()`, `focus_forward()`, `focus_up()`, the `can_back` / `can_forward` of the display list and
the `ahead` of a `Crumb`. `set_trash(false)` hides the bin (a phone's sheet).

## Taste calls (picked, shipped; Matt can reverse any)

- The phone breakpoint is 600 px; a rotated phone or a tablet is the canvas.
- The sheet shows the *canvas* for the opened piece (so every picker and the step grid are the ones already tested), not a second set of DOM editors.
- Tapping a pattern's cell in the list does not toggle it: it opens the sheet (a stray scroll touch must not edit the program).
- "+ add" inserts after the last row you opened or chose in the ⋮ menu; with none, at the end.
- Headers (`#!`) are rows, muted; they are not hidden.
