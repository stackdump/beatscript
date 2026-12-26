# BeatScript Blocks: the core contract

BeatScript Blocks is a Scratch-like visual editor for BeatScript 2. The editor toggles between **Code** and **Blocks**.
Blocks are a *view* of the text, not a second language. A program read into blocks and written back out is the same
canonical text, so it has the same CID. Comments and `#!` header lines survive the round trip.

All of the logic lives in one Rust crate, `crates/beatscript-blocks` (MIT): the piece model, snapping, layout, hit
testing, dragging, field editing, undo and diagnostics. A host only draws the display list it is handed and forwards
pointer input and text-field values. There are three hosts: the web page (`beatscript_blocks` WASM package, part 2), the
Android app (UniFFI, part 3) and native tests. No third-party block library is used. The shapes, colours and geometry are
our own.

Status: **contract v1**, implemented on branch `feat/blocks-core`. The names below are fixed. Fields, methods and enum
variants may be added; none will be renamed or removed without a version bump of `CONTRACT_VERSION` (now `1`). A host
skips JSON fields and op tags it does not know.

## Core directives

Blocks are derived from a syntax graph of the entire grammar. Every EBNF production is a node; a *cut* chooses where block boundaries fall (repetition → draggable stacks, alternation → slots/dropdowns, terminals → fields). The cut is a declared, versioned config, so grammar + cut config → blocks is a pure, deterministic function: the same inputs always yield the same block set. Taste calls (grouping, naming, which rules are fields vs blocks) may be proposed by a model, but only take effect once committed to the cut config. Cuts are validated by text→blocks→text round-tripping every example with unchanged CIDs, and may be scored (e.g. block count per typical program) to choose between candidates.

## The Rust API

```rust
use beatscript_blocks::{Workspace, Viewport, PointerEvent, PointerKind, Effects, DisplayList, Diagnostics};

let mut ws = Workspace::from_text(src)?;        // Err(Diagnostics) when the text does not read
let text: String = ws.to_text();                // the formatted text (comments and `#!` lines kept)
let cid: String = ws.cid();                     // == djlive::program_cid of the canonical text
let dl: DisplayList = ws.layout(Viewport { x: 0.0, y: 0.0, w: 800.0, h: 600.0, scale: 1.0, play: None });
let fx: Effects = ws.pointer(PointerEvent { kind: PointerKind::Down, x: 120.0, y: 40.0, pointer_id: 1 });
let fx: Effects = ws.edit_field(piece_id, "128");   // the value typed into the native input that fx.edit asked for
let fx: Effects = ws.undo();
let fx: Effects = ws.redo();
let d: Diagnostics = ws.diagnostics();          // the program's `check` diagnostics, each mapped to a piece id

// added in v1, beside the names above
ws.act(piece_id, "duplicate");                  // a menu action from Effects.menu: copy | duplicate | delete
ws.set_playhead(Some(4));                       // the transport's step within the bar (Cell.playing); None: stopped
ws.set_palette_group("Parts");                  // the palette's group (its tabs do this when tapped)
ws.set_palette(false);                          // no palette (on by default)
ws.set_focus(Some(id)); ws.set_focus(None);     // focus the view on a piece, or back to the program (see below)
ws.set_collapsed(id, true); ws.toggle_collapsed(id);   // fold a container to one row (a view state, never an edit)
ws.move_piece(id, place); ws.delete_piece(id);  // what a drop or the trash does, without a pointer (Rust only)
```

- `from_text` reads the text with the BeatScript parser (`djlive`). On success, `to_text()` equals the
  formatter's output for that text (`djlive::format::format`), and `cid()` equals the CID of the original text.
- `layout` is pure with respect to the program. It also records the geometry that `pointer` hit-tests against, so a host
  calls `layout` after every effect that asks for a redraw, before it forwards the next pointer event.
- `pointer` drives everything a finger or mouse does: pick up a piece (a drag lifts it and every piece below it in its
  stack), move it with a snap preview, drop it (snapped, or loose on the canvas), tap a grid cell to toggle a step, or tap a
  field to edit it. A `Down` that hits no piece returns `Effects { hit: false, .. }`, and the host may then pan. Several
  `pointer_id`s may be down at once; each drags its own piece.
- `edit_field(piece_id, value)` sets a field piece's value. A value that does not read for that field is refused
  (`Effects.error` says why) and nothing changes. Every accepted change is one undo step. Pitch words are spelled the
  canonical way on the way in (`Bb4` becomes `a#4`).
- **Every change is checked by reading it back.** A drop, a cell toggle, an edit, a duplicate or a delete is made, printed
  and parsed. If the text does not read, the change is put back and `Effects.error` says why, so a workspace's text always
  reads (it may still have `check` errors, such as an unknown voice; those are diagnostics, not refusals).
- After any effect with `text_changed: true`, `to_text()` and `cid()` give the new program. `text_changed` is false for
  a pick-up and a drop back in place, a tap that selects, a pan, a layout, and a move of a loose stack that does not change
  the order statements print in.
- After an edit, `to_text()` is the tree's own printing. That is the formatter's layout for every piece the crate builds,
  but a value is kept as it was typed (`128.0` stays `128.0`), so a host that wants the canonical text runs `fmt`. The CID
  is always that of the canonical text.
- `pointer_id`s are opaque: they are only compared for equality (a host may pass the low 32 bits of a longer id).

### Coordinates

Everything is in **world units** (1 unit is 1 CSS px at zoom 1). The **host owns pan and zoom**. It converts a screen
point to world coordinates (`(screen - origin) / zoom + scroll`) before calling `pointer`, and it applies its own
transform when it draws the ops. `Viewport { x, y, w, h, scale }` is the visible world rectangle plus the zoom. `layout`
uses it only to cull: a top-level stack wholly outside it has no ops, but it is still in `bounds` and `pieces`. Loose
stacks have world positions that the crate keeps, and a dropped stack keeps the world point where it was dropped. The
program's first stack starts at world (374, 20), right of the palette. The palette and the trash are drawn **pinned to
the viewport** (at its left edge and bottom-right corner, in world units at the viewport's position), so they stay put as
the host pans; they zoom with the content.

Top-level stacks print in order of position: top to bottom, then left to right. So dragging a statement out to the canvas
keeps it in the program, and where it is put decides where it prints.

## The piece model

A program is a tree of **pieces**. Every piece has:

- `id: u32`. Ids are stable for the life of a `Workspace`, across edits and undo.
- `kind: PieceKind`. This is generated from the grammar's nonterminals (see "Generated from grammar.ebnf" below):
  `Setting`, `Let`, `Def`, `Section`, `Arrange`, `End`, `Loop`, `DeckLine`, `Control`, `Invoke`, `Repeat`, `Evolve`,
  `Rule`, `Assert`, `Wire`, `Use`, `Launch`, `Start`, `Emit`, `MixLine`, `Station`, `Item` (statements); `Part`,
  `Pattern`, `Call`, `Cycle`, `Group`, `Param`, `Field`, `Op`, `Combine`, `MixItem` (values); `Comment`, `Header`; and
  `Raw` / `RawValue` for text that is not modelled (see "What v1 covers").
- `category: Category`. This sets the fill colour: `Settings`, `Structure`, `Deck`, `Part`, `Pattern`, `Control`, `Value`,
  `Comment`, `Raw`, and two that only a draw op has (no piece kind does): `Variable` (see "Variables") and `Label` (see
  "Targets").
- `connectors`. A **statement** piece has a top notch and a bottom tab and stacks vertically. A **value** piece has a left
  plug and sits in a slot of its parent. A **container** piece (a section, a def, a deck line) also has one or more
  mouths, statement slots that hold a stack.

Each connector is typed by a grammar nonterminal. A slot accepts a piece **iff** the slot's nonterminal derives the
piece's nonterminal in `grammar.ebnf`, closed over single-nonterminal alternatives. For example, a section's mouth is
typed `line` and accepts every statement kind; a deck line's parts slot is typed `pitem` and accepts `part`, `stack` and
`then`; a pattern's slot is typed `term` and accepts a step, a call, a `<...>` cycle and a `[...]` group; a call's
argument slot is typed `arg` and accepts a call but not a step. `snap::accepts(slot, kind, nonterminal)` is the one
function that decides this, and the snap preview, the drop and `move_piece` all call it.

What a drag moves: a statement takes every statement below it in its stack (as in Scratch); a part, a term, a param, a
section name in an `arrange` or a call in an argument moves alone. A press on a field drags the piece it belongs to. A
value dropped where no slot takes it goes back where it came from (`snap_rejected`, with a short `error`); a statement
dropped there becomes a loose stack. A drop on the trash deletes. A deck line left with no parts, or a pattern left with
no terms, is removed with its part.

A **field** is a value piece whose content is one token or a short text: a number, a name, a note, a chord, a voice or kit.
A field's `FieldKind` tells the host what native input to show:

| FieldKind | input | example |
|---|---|---|
| `Number` | numeric text | `tempo 128`, `vel=70..100` |
| `Name` | identifier text | `section drop 16 bars` |
| `Choice { options }` | a picker | `inst=`, `kit=`, `key`, a role, a shape, a note, a chord, a Roman numeral |
| `Text` | free text | a comment, a pattern too irregular for the grid, a raw piece |

`Choice` options are enumerated from the instrument catalogue (voices and kits), the key list, and the notes, chords and
Roman numerals of the program's key.

A **pattern** piece carries a step grid. A pattern of 2 to 32 steps is shown as cells while every step is one single atom
(`x`, `~`, a note, a scale degree, a Roman numeral, with its marks). A lit cell is a hit or a pitch, an unlit one a rest
(`~`); a lit cell holding a pitch writes it in itself (`Cell.label`: `c3`, `3`, `V`), and a plain `x` has no label. A pick
leaves the grid a grid; only a group, a cycle, a call or a `$param` makes the pattern a row of pills. Tapping a **drum** cell (or a cell of a `let` rhythm that is only hits and rests) toggles it between a rest and a hit, restoring the hit it had
(`x!`), and `Effects.info` says what the hit plays ("a hit plays the kick's own sound (kit 909)"). Tapping a **tonal**
part's cell (bass, melody, harmony, arp) asks for a `Choice` instead: a rest, the hit, degrees 1 to 7, the numerals and the
key's notes, each written back as that atom (`x` is the key's root, so the text round-trips byte for byte). The request carries `hint` ("a hit plays the root of am, oct 2"),
`option_labels` (one per option: "3  degree 3: c3") and `links` (the `key` line, the part's `oct=`, or the let or def a
`$param` or name comes from); the host offers each link and calls `reveal(piece_id)`, which selects the piece and answers with
`Effects.reveal`, a world rectangle to scroll into view. Any other pattern is a row of
term pieces: calls such as `e(5, 8)`, `arp()`, `markov()`, `every()` with their arguments, `<...>` cycles and
`[...]` groups (which may hold grids of their own), and names of lets. A cell edit keeps the rest of the pattern exactly
as it was.

The **palette** is a set of template pieces in groups (Settings, Blocks, Deck, Parts, Patterns, Params, Mix, Notes),
drawn down the left of the viewport with a row of group tabs. Dragging a template makes a new piece. Tapping a tab shows
its group. On a narrow viewport (under about 730 units) the palette folds to its tabs, and tapping a tab opens it.
`set_palette_tabs(true)` folds it the same way whatever the width: the site asks for it on a touch tablet held upright,
where the open palette would take some 40% of the screen.

## Pickers

Mouse first, minimal typing: a field with a fixed set of words is a picker, and an open field offers what the grammar and the
program say it takes. **No list of words is written by hand.**

- **From the grammar.** `blocks-codegen` writes `generated::ALTERNATIONS`: every alternation in `grammar.ebnf` with two or more
  literal words (`role`, `pname`, `shape`, `wave`, `cmp`, `deck`, an action's `lp | hp`, `delay | reverb | ...`, a duration's
  units ...), each with its `id` (the rule's name, or `rule#first-word`), the words that are one word (`bare`), the words an
  alternative starts with and goes on from (`lead`, e.g. `step` of `step INT`) and `open` (an alternative is not a word: the
  field also takes a number, a name or a `$param`). A word added to the grammar is a new option after `blocks-codegen`
  (`tests/drift.rs` fails until it has run). `vocab::roles()`, `shapes()`, `pnames()` and the action sets read them.
- **From the host.** Voices, kits, macros and stored snippets are not in the grammar. They default to the engine's and the host
  replaces any with the one catalogue API: `catalogue()` (the whole document: `grammar` pickers, `host` sets, `fields`, saying
  which set fills which field) and `set_catalogue(json)` (`{"voices": [...], "kits": [...], "macros": [...], "snippets":
  [{"name", "cid"}]}`; a set not named is left alone, `null` restores the engine's, a refusal returns why). The web calls it
  with `/api/instruments`; on Android it is `uniffi.beatscript_blocks.catalogue()` and `setCatalogue(json)`.
- **Choice fields** (a dropdown on the web, a list on Android): a role, a deck, a key, a shape, `inst=` and `kit=` (the host's
  voices and kits), `voice-lead`, an action's word (`lp`/`hp`, `delay`...`high`, `play`...`unmute`: a pick that does not read
  is refused and the text stays), a section in `arrange` (the program's own), and a step (rest, hit, degrees, numerals, the
  key's notes, the program's lets and a def's `$params`).
- **Text fields** carry `EditRequest.suggestions` (an HTML `<datalist>` on the web; the field still takes anything): a
  duration (`4 bars`, `1/2 bar`), a timing (`every`, `at`, `after drop` for each section), a guard (`and or not`, the cmp
  operators), a def's name in a call, `sound=` (`own`, `synth`, `synth:VOICE`).
- **The test.** `tests/pickers.rs` re-reads the grammar's text, independently of the generator, and fails for any alternation
  with literal words that has no picker; it also holds the roles, param names, shapes, waves and decks the pieces use to the
  grammar's rules, the host's sets to `set_catalogue`, and every choice field in a program to the catalogue.

## The display list

```rust
pub struct DisplayList {
    pub bounds: Rect,              // the whole program, in world units (valid when the viewport culls everything)
    pub ops: Vec<Op>,
    pub palette_ids: Vec<u32>,     // the palette's pieces (templates, not in the program)
    pub trash: Rect,               // a piece dropped here is deleted
    pub pieces: Vec<PieceBox>,     // every laid-out piece of the program, in paint order (an accessibility tree)
}
pub struct PieceBox { pub piece_id: u32, pub rect: Rect, pub category: Category, pub kind: String, pub label: String }
pub enum Op {
    Path { piece_id: u32, d: String, fill: Rgba, stroke: Rgba, stroke_width: f32, category: Category, bbox: Rect },
    Text { piece_id: u32, x: f32, y: f32, text: String, size: f32, color: Rgba, bold: bool, mono: bool },   // baseline, left
    Cell { piece_id: u32, step: u8, x: f32, y: f32, w: f32, h: f32, on: bool, accent: bool, playing: bool, color: Rgba, label: String /* the pitch a lit cell holds; omitted when empty */ },
    Highlight { piece_id: u32, d: String, kind: HighlightKind, color: Rgba },   // Error | Warning | Snap | Selected | Drop
}
pub struct Rgba(pub u32);   // 0xRRGGBBAA; serialised as "#rrggbbaa"
```

`piece_id` 0 is chrome: the palette's panel and tabs, the trash, the header hat. A `Cell`'s `piece_id` is the step's own
piece (a field), so a tap on it can be told from a tap on its part. `playing` is set on the cells of the step that
`set_playhead` (or `Viewport.play`) names, counted within each pattern's own length. A `PieceBox`'s `label` is a field's
value or a statement's first line, at most 80 characters.

`d` is SVG path data that uses only `M`, `L`, `Q`, `A` and `Z` with absolute coordinates, so it goes straight into a
`Path2D` on the web and `PathParser.createPathFromPathData` on Android. The ops are in paint order. A host draws a `Path`
(fill, then stroke), a `Text`, a `Cell` (a rounded rectangle, radius 3) and a `Highlight` (a stroke of `color`, 3 units
wide).
Text widths come from the crate's own metrics (a fixed advance table for the UI font and for monospace), so every host
lays out alike. The host may use any sans-serif font for non-`mono` text and any monospace font for `mono` text.

## Input and effects

```rust
pub struct PointerEvent { pub kind: PointerKind, pub x: f32, pub y: f32, pub pointer_id: u32 }
pub enum PointerKind { Down, Move, Up, Cancel, LongPress }   // LongPress: a press held still; ends the press
pub struct Effects {
    pub redraw: bool,                 // call layout() and draw again
    pub text_changed: bool,           // to_text()/cid() changed (a drop, a cell toggle, an accepted edit, undo/redo)
    pub hit: bool,                    // a Down landed on a piece (false: the host may pan)
    pub edit: Option<EditRequest>,    // show a native input over `rect` for this field piece
    pub error: Option<String>,        // an edit was refused, or a drop was rejected: say this near the piece
    pub snap_rejected: bool,          // the last drop could not snap where it was let go (it stays loose)
    pub cursor: Cursor,               // Default | Grab | Grabbing | Pointer | Text
    pub menu: Option<MenuRequest>,    // a long press: show these actions, then call act(piece_id, action)
    pub clipboard: Option<String>,    // the `copy` action: put this text on the clipboard
}
pub struct EditRequest { pub piece_id: u32, pub rect: Rect, pub kind: FieldKind, pub value: String }
pub struct MenuRequest { pub piece_id: u32, pub rect: Rect, pub actions: Vec<String> }   // of copy, duplicate, delete
pub struct Rect { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }
```

A host shows the native input that `edit` asks for, over `rect`. When the user commits, the host calls
`edit_field(edit.piece_id, value)`. When the user cancels, the host calls nothing. A tap asks for an edit on a field (a
number, a name, a step, a param's value), a header line, a comment or a raw piece (its whole text, several lines for a
raw block). A tap anywhere else on a piece selects it (`Highlight { kind: Selected }`).

`Cancel` puts a dragged piece back where it was. A host that turns a second finger into a pinch sends `cancel` for the
first finger's press.

## Focus and collapse

Deep pieces are hard to read: a melody whose cycle holds a `degrade()` of a group of a cycle of a group nests the
pattern colour seven levels deep. Three things help, and none of them is an edit (the text and the CID never change, and
nothing goes on the undo stack):

- **Focus (click-to-zoom).** A tap on a piece that sits inside another (a container: not a field, a param, a comment or a
  raw piece) focuses the view on it, as `set_focus(Some(id))` does. Only that piece is laid out, at the program's origin
  moved down by `CRUMB_BAR` (40), and `DisplayList.bounds` is its rectangle; `Effects.focus_changed` tells the host to fit
  its camera to it (the web's `focusCamera`, Android's `BlocksCamera.focus`: the piece fits the view beside the palette
  and under the breadcrumb with a margin, zoom 0.6 up to a cap: 1.5, and at most 1.6 times the zoom the view had, so a
  small piece does not fill an empty screen). The camera eases in and back out over 0.32 s (none with
  prefers-reduced-motion, or Android's animations off), starting from the camera that keeps the piece where it was on
  screen: the layout changes under it, as a focus lays out only its piece. `DisplayList.crumbs` is the way back out, drawn pinned along the top of the viewport right of the palette:
  `Program` (piece 0), then each piece the focus is inside, in short words (`section verse`, `deck B`, `melody`,
  `pattern`, `<…>`, `[…]`, `degrade()`), then the focus. A tap on a crumb focuses it; the hosts also step out one level on
  Escape (web) and system Back (Android), a back control top left (`← all blocks`, or the parent's name), and a tap or click on empty canvas: one
  level out, to the last-but-one crumb. The trash is a bin and no longer a way out (a drag onto it still deletes; `set_trash(false)` hides it). A tap on a piece inside the focus goes deeper; a tap on a top-level statement
  still selects it. In a focus only the pieces inside the focused one drag (the focused piece is the view), and a
  statement dropped off every slot goes back instead of landing loose on a canvas that is not shown. A focus whose piece
  is deleted goes back to the program (`focus_changed`).
- **Collapse.** A container with real nesting has a fold toggle, a small triangle at the left of its head: a statement
  with a body that holds something (a section, a def, a loop, a repeat, a deck line), and a call, a cycle, a group or a
  pattern of terms with two or more pieces of its own inside (a group of plain notes has none: there is nothing to fold;
  a pattern that is one collapsible term leaves the toggle to that term). A tap on the toggle, or `toggle_collapsed`,
  draws it as one row: a statement's head and what its body holds (`… 2 lines`, `… 1 part`), a value's own text cut to 18
  characters. Its insides are not laid out (no pieces, no targets). The focused piece is always drawn open.
  `PieceBox.collapsible` and `collapsed` say which is which (Android offers Fold and Unfold as accessibility actions).
- **Alternating shades.** A value placed directly in a value of its own category is filled with a darker shade of that
  colour every other level (`layout::alternate`), as Scratch does, so the green levels of a deep pattern read apart.
- **Variables.** A field that is a def's `$name` (`repeat $bars every $rate bars`, `deck $deck:`, `humanize($hats, 5)`),
  and each parameter where the def declares it (`def wub(rate, bars)`), is filled lime (`Category::Variable`, `#cddc39`,
  dark ink, the usual darker outline) instead of a plain field's white, so a def's moving parts read apart from the
  values written out, and a parameter matches its uses. A `$name` inside a larger value (`bar $i * 2`) stays plain.
  Lime is the hue the palette had free (between Comment's pale yellow and Pattern's green), dark-inked so it reads on
  every block colour and on a light or dark stage. Colour only: the text and the CID do not change.
- **Targets.** A line's target, `master:`, `control:` or `deck X:` (a deck line's head, a deck's control line,
  `deck $deck:` in a def), is a label, not a value: a dark tab (`Category::Label`, black at 30% over the block's colour,
  so it reads on every category and shade) behind bold white words. The deck in it is a bold word on the tab instead
  of a white field pill; it is still its own field, so a tap on it picks the deck as before, and a `$deck` keeps the
  variable colour as its ink. The widths are the ones the plain words had, so nothing moves. Drawing only: the text and
  the CID do not change.

The WASM methods are `set_focus(id)` (0 or less: the program), `focus()` (0: the program), `set_collapsed(id, bool)` and
`toggle_collapsed(id)`; UniFFI's are `setFocus(UInt?)`, `focus()`, `setCollapsed`, `toggleCollapsed`. Each returns
Effects JSON. `tests/zoom.rs` holds all of this on that seven-deep program, and over the corpus (every collapsible piece
folded, a dozen pieces focused per program: the text and the CID unchanged).

## Follow

With the page's follow on (the hdr's follow button, the phone's Follow switch), Blocks follows the song as the code view
does. A host hands the workspace what sounds, once per change, and the workspace answers what that is:

```rust
let st: FollowState = ws.follow(FollowInput { step: Some(4), spans: vec![[hdr_start, hdr_end], [line_start, line_end]] });
// st.sounding: the statements that fired (outlined, HighlightKind::Sounding)
// st.active: the containers they play in, outermost first: the section, a repeat, a loop (lit, HighlightKind::Active)
// st.opened: collapsed pieces held open because something in them sounds
// st.section / st.sounding_rect: where they are (world units) after the layout this implies
// st.leave_focus: the focus holds nothing that sounds
```

`spans` are UTF-8 byte ranges of `to_text()`: the section's header and the statement of each hit that sounded within the
last beat (the frame marks the code view's follow reads). A host sends them only while the text playing is the
workspace's own printing (otherwise only the step). `step` lights the grids, as `set_playhead`. No spans: nothing is lit
and nothing is held open. WASM `follow(json)`, UniFFI `follow(json)`; both return FollowState JSON.

Folded pieces: a collapsed piece that holds something sounding is drawn open while it sounds and folds again when the
song moves on. A piece the user opened is not in `collapsed`, so follow never folds it; a piece follow holds open that
the user folds by hand stays folded until follow no longer needs it.

The camera (each host's, as with focus): the playing section is kept in view when it fits beside the palette, zooming
out for it down to 0.6 when it does not fit at the current zoom; a section too tall even then gives way to the sounding
lines, a third of the way down. Follow never zooms in and does not move for what is already in view; it eases over 0.3 s.
A manual pan, zoom, pinch or focus (a tap into a piece, a crumb, Escape or Back) pauses it for 8 s or until the next
section, as a manual scroll of the code does. When the view is focused on a piece that holds nothing sounding and follow
is not paused, it goes back out to the program. `tests/follow.rs` holds the crate's half.

## Diagnostics

```rust
pub struct Diagnostics { pub items: Vec<Diag> }
pub struct Diag { pub message: String, pub severity: Severity, pub line: u32, pub col: u32, pub piece_id: Option<u32> }
```

`from_text`'s error carries the parser's diagnostics, with lines and columns in the given text and no pieces.
`Workspace::diagnostics()` runs `check` on the current text and maps each diagnostic's span to the innermost piece that
covers it. `layout` draws a `Highlight { kind: Error | Warning }` around each mapped piece.

## The WASM package (`beatscript_blocks`)

`scripts/build-blocks-wasm.sh <outdir>` builds it: `cargo build --release --target wasm32-unknown-unknown -p
beatscript-blocks`, then `wasm-bindgen --target web --out-name beatscript_blocks` (0.2.129, the version djweb pins). The
methods keep the Rust names:

```js
import init, { Workspace, contract_version } from "./pkg/beatscript_blocks.js";
await init();
const ws = Workspace.from_text(src);   // throws a JSON string of Diagnostics when the text does not read
ws.to_text(); ws.cid();
const dl = JSON.parse(ws.layout(JSON.stringify({ x, y, w, h, scale })));
const fx = JSON.parse(ws.pointer(JSON.stringify({ kind: "down", x, y, pointer_id })));   // kind: down | move | up | cancel
const fx2 = JSON.parse(ws.edit_field(pieceId, value));
ws.undo(); ws.redo();      // each returns Effects JSON
JSON.parse(ws.diagnostics());
ws.act(pieceId, "delete"); ws.set_playhead(step /* -1: stopped */); ws.set_palette_group("Parts"); ws.set_palette(false);
```

`crates/beatscript-blocks/tests/wasm/smoke.mjs <pkgdir>` runs the package under node: it reads a program, lays it out,
toggles a cell, undoes, edits the tempo and reads a broken program.

The JSON is the serde form of the Rust types above. Structs are objects with the same snake_case field names. `Op` is
tagged `{"op": "path" | "text" | "cell" | "highlight", ...}`, and the unit enums are lower-case strings (`"error"`,
`"grab"`). `Rgba` is a CSS hex string, `"#rrggbbaa"`. `FieldKind` is `{"kind": "number" | "name" | "text"}` or
`{"kind": "choice", "options": ["..."]}`. `Effects.edit` is `null` when there is no request.

## The Android surface (UniFFI)

With the `uniffi` feature (UniFFI **0.32**, library mode, no UDL), the crate exports a `uniffi::Object`:

```kotlin
val ws = BlocksWorkspace.fromText(src)          // throws BlocksException.Parse(diagnosticsJson)
ws.toText(); ws.cid()
val dl: String = ws.layout(x, y, w, h, scale)      // the same JSON as the WASM package
val fx: String = ws.pointer(FfiPointerKind.DOWN, x, y, pointerId.toUInt())   // DOWN MOVE UP CANCEL LONG_PRESS
ws.editField(pieceId, value); ws.undo(); ws.redo(); ws.diagnostics()
ws.act(pieceId, "duplicate"); ws.setPlayhead(4u); ws.setPaletteGroup("Parts"); ws.setPalette(false)
```

Methods take `&self` (there is a `Mutex` inside), as UniFFI objects require. They return the same JSON strings as the
WASM package, so both hosts parse one schema. Typed UniFFI records for the display list may follow if parsing JSON on
every frame proves too slow. The crate's `[lib] crate-type` includes `cdylib`, `staticlib` and `rlib`. wasm-bindgen is a
dependency only on `wasm32`, and a caret one (`0.2.100`): djweb holds the exact pin (`=0.2.129`) for this workspace's own
lock, so a git dependency from `djmobile` keeps its own resolution. UniFFI is a dependency only with the `uniffi` feature.

## Generated from grammar.ebnf

`crates/beatscript-blocks/src/generated.rs` is written by `cargo run -p beatscript-blocks --bin blocks-codegen` from
`crates/djlive/grammar.ebnf` and checked in. It holds:

- `PieceKind`, with each kind's nonterminal, category and whether it is a statement.
- `NONTERMINALS`: every production of the grammar.
- `UNIT_EDGES`: the unit derivations `X -> Y` (an alternative of `X` that is, but for optional or repeated parts and
  NEWLINEs, the one nonterminal `Y`). `snap::derives` is their reflexive, transitive closure; snapping obeys nothing else.
- `COVERAGE`: v1's decision for each nonterminal it reaches (a piece, a field, folded into its parent, or raw).
- `TERMINALS`: the terminals of each production a piece kind stands for.

The hand-written part is `src/codegen.rs`'s `KINDS` and `COVERAGE` tables. `tests/drift.rs` regenerates the file and fails
if it differs from the checked-in copy, if a nonterminal reachable from `statement` through v1's productions has no
decision, or if a decision names a nonterminal the grammar no longer has. (Adding the drift test found the music-from-
elsewhere productions, `seed`, `gen`, `template` and the rest; they are one field's text where a piece names them, as in
`section x from ...` and `arrange from ...`.)

How a program becomes pieces (`src/build.rs`, `src/model.rs`): the text is formatted, then read line by line along the
canonical layout. Every piece prints its own text, and a piece whose printing is not exactly the line it was read from is
not used: that line becomes a raw piece. The whole tree is held to printing the formatted text byte for byte, falling back
to raw containers and then raw top-level chunks if it does not. So the round trip is lossless by construction.

## What v1 covers

Pieces: `tempo`, `swing` and `key` settings (a tempo ramp too); `let`; `def` with its body and its calls, and with typed
ports (`def walker(oct) in: chords out: bass {`, its `emit` lines, and `wire a.out -> b.chords`); `section` with its body,
and `section NAME from <ref>`; deck lines (`deck A: ...`) with their parts; a part's role, `/INT`, params (`inst=`, `kit=`,
`vel=`, `oct=`, `len=` and the other `pname`s) and pattern; the pattern's terms, including `e()`, `arp()`, `markov()`,
`degrade()`, `rotate()`, `every()`, `<...>` cycles, `[...]` groups, Roman numerals and degrees; `master:` controls,
including `filter` and `reverb` and their ramps; and `arrange`, also named (`arrange open: intro drop then set`, with its
`then`/`loop [N]`/`end` tail), `arrange from <seed | template | gen>`, and `stack(...)`/`then(...)` as pieces of their own.

Also real pieces (src/forms.rs), each a block of its own colour with its words as labels and its values as fields:

- `repeat N { ... }` and `repeat N every M bars { ... }`: a C-block like `section`, its body a stack of statements (`$i`,
  the pass, is written in the fields of the lines inside).
- `evolve every N bars { ... }`: a C-block whose body is its rules (`bass: rotate <2 -4> | octave <1 0>`, each op a piece,
  `when gen % 4 == 0`) and its bound (`for 8 gens`, `stop when gen == 8`).
- `mix { A level 0.8, master level 0.9 }` on one line, and a `mix {` block of item lines; `duck B under A.kick 6db
  attack=5ms release=120ms`; both with a timing or `control:` before them.
- the control deck: `[timing:] control: ...` with its engine moves (`crossfader`, `tempo`, `move <MOVE> on A over 4 bars`,
  `macro riser on A over 8 bars`, `swap pairs`), and `do` lines (`do vocoder set ...`, and a registry noun said with no
  `do`, such as `freeze phrase bars=1`, after `control:` or a timing), the line after the noun one text field.
- `sing <lyric | @phrase | name> on ROLE bars= key= voice=`, after `deck X:` or on its own.
- `assert ...` (the claim one field), `use restricted`, `use <source> as NAME`, `start NAME`,
  `launch NAME on pad(N) next phrase 16`, `end at bar N`, `end after NAME`, and a `station { ... }` with its lines.
- arrange mutations: `arrange { ... }` and `arrange NAME: { ... }` are a C-block (Structure) whose body is lines of
  section names (each name a piece, as in `arrange`) and mutation lines (`~ acid_a rot 2 | accent 0.2, hoov up 2`,
  `@ hoov rev`, `~3 control off`: the `~`/`@` and its pass count, each target a field, each op a piece), typed
  `arr_gap`, so a statement does not go in and a mutation does. The tail after the closing brace is the block's **foot**,
  a row under its body: `loop`, `loop 4`, `loop 4 then outro end` (the count a number field, the coda's sections a row of
  names), `then NAME` for a named one; `end`, the default, is what the formatter prints as nothing. The printer and the
  layout give any statement block a foot in the same way.
- a repeat in a def counted by the def's parameters (`repeat $bars every $rate bars { ... }`): the same block, its
  `$name` counts text fields.
- a registry noun said without `do` and without a timing (`wheel play`, `wheel key transpose=1`): a Control piece, the
  noun as its label and what it is told as a text field (with a timing, `at bar 3: wheel key root=F`, it already was).
- the deck's and the master's longer actions (`trim 2.5db`, `comp on`, `loudness -14`, `limit off`, `tape 0 -> 0.3 over 8
  bars`, `noise`, `tilt dark`, `resonator a2 0.45`, `shift 2`, `mute drums`): a Control piece, the action's word as its
  label and what it is told as fields, a word of a fixed set (`on`, `dark`, `bell`) a picker. Which words these are comes
  from the grammar's `action`, so a new one is a piece after `blocks-codegen`.
- audio as notation: a deck that plays an audio value (`deck A: eden vocals @verse`, one text field), a clip on the loop
  row (`row: clip hands x ~ x ~ crop=0..1`), and `cue eden.verse at 86.077s` (a `Use` piece: it names a place).

Still grey **raw** pieces (their text kept exactly, editable as text, never lost): a deck line whose parts are music from elsewhere (`kick seed(techno, 42)[17..18]`), a part that holds a `choose` or a string
(a raw value), and `set`, `album`, `sample` and `import` (host-only lines). A raw
piece still snaps where its statement would.

Coverage today (`cargo test -p beatscript-blocks --test census -- --nocapture` prints it): over the examples, the site's
own examples (`site/examples`, what beatscript.app's picker opens) and 20 `generate` outputs, 3073 of 3077 statements
are modelled (99.9%; it was 1625 of 1800, 90%, before the forms above, 99.2% before the arrange blocks, and 99.3% when
the site's examples joined the corpus, before the `$`-counted repeats and the bare registry lines), and `generate`'s
programs have no raw piece at all. The census test holds a floor of 99.5%.

## Invariants the tests hold

- `tests/roundtrip.rs`: for every `examples/*.beatscript` and 20 `generate` outputs across genres,
  `Workspace::from_text(t)?.cid() == cid(t)`, and `to_text()` equals `format(t)`. `generate`'s programs have no raw piece.
  A pick-up and a drop back in place (by pointer, over 300 pieces of the corpus) changes nothing.
- `tests/snap.rs`: property tests over the corpus. For pseudo-random (piece, place) pairs, a move is refused when
  `snap::accepts` says no; when it says yes it is made only if the program still reads; undo puts each one back, and
  undoing everything gives the original text and CID. Also: the derivations say what the grammar says, and every palette
  template reads.
- `tests/interact.rs`: taps, edits (accepted and refused), cell toggles, drags between deck lines, a drop off any slot, a
  loose stack, the trash, a palette drag, two pointers at once, a long-press menu and its actions, the playhead, piece
  boxes, the folded palette, diagnostics mapped to pieces, undo and redo.
- `tests/layout.rs`: snapshot tests of the display list for three small programs (`BLESS=1` rewrites them), and that
  every layout of the corpus draws closed `M L Q A Z` paths and lays out every printed piece.
- `tests/drift.rs`: the generated file matches the grammar, and v1's coverage has no gap.
- `tests/forms.rs`: every `repeat` is a block whose body is pieces (and a statement dragged into one lands in its body,
  the text reading back to the same CID); the other forms above are pieces, not raw, with the CID unchanged.
- `tests/census.rs`: what is still raw over the corpus, by its first word, and the coverage floor.
- `tests/wasm/smoke.mjs`: the built WASM package under node.

Build and test on a build host (gir or workbit), not valoper: `cargo test -p beatscript-blocks`, `cargo build -p
beatscript-blocks --features uniffi`, `scripts/build-blocks-wasm.sh <outdir>`. `cargo run -p beatscript-blocks --example
svg -- prog.beatscript > out.svg` draws a display list as SVG, for looking at.

## Open questions (the default taken, for now)

1. **The palette zooms with the content.** It is pinned to the viewport but in world units, so zooming out shrinks it.
   The alternative is a constant screen size, with its geometry divided by `scale`.
2. **Loose stacks are in the program**, printed by position. Scratch's loose scripts do nothing, but here the text is the
   source of truth, so nothing on the canvas can be outside it. The alternative is a scratch area that does not print,
   which would make a block view and its text disagree.
3. **A grid while every step is one atom.** A lit cell writes its pitch in itself (`c3`, `3`, `V`; a plain `x` stays blank),
   so a pick never changes the piece's shape. The alternative was grids only for drums and all-`x` patterns, and a row of note
   pills for the rest (a first pick turned the grid into pills under the finger).
4. **Rows don't wrap.** A long `let` (four `arp()` calls in a cycle) is one wide row. The alternative is wrapping at about
   600 units.
5. **One comment line is one piece.** The alternative is to merge a run of comment lines into one multi-line piece, as the
   header hat does.
6. **A statement drag takes the ones below it**, as in Scratch. The alternative is a single statement by default, with a
   modifier or long-press for the stack.
7. **After an edit, the text is the tree's printing**, with values as typed and pitch words canonical. The alternative is
   to run `fmt` after every change and re-read, keeping piece ids by matching the trees.
8. **A def call's arguments are text fields**, not pattern pieces, because a call's arguments are whatever its body makes
   of them.
9. **The `#!` header lines are a hat on the first stack** that can't be dragged (the version line must stay first). Each
   line is editable as text.
