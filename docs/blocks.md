# BeatScript Blocks: the core contract

BeatScript Blocks is a Scratch-like visual editor for BeatScript 2. The editor toggles between **Code** and **Blocks**.
Blocks are a *view* of the text, not a second language. A program read into blocks and written back out is the same
canonical text, so it has the same CID. Comments and `#!` header lines survive the round trip.

All of the logic lives in one Rust crate, `crates/beatscript-blocks` (MIT): the piece model, snapping, layout, hit
testing, dragging, field editing, undo and diagnostics. A host only draws the display list it is handed and forwards
pointer input and text-field values. There are three hosts: the web page (`beatscript_blocks` WASM package, part 2), the
Android app (UniFFI, part 3) and native tests. No third-party block library is used. The shapes, colours and geometry are
our own.

Status: **contract v1**. The names below are fixed. Fields may be added; none will be renamed or removed without a
version bump of `CONTRACT_VERSION` (now `1`).

## The Rust API

```rust
use beatscript_blocks::{Workspace, Viewport, PointerEvent, PointerKind, Effects, DisplayList, Diagnostics};

let mut ws = Workspace::from_text(src)?;        // Err(Diagnostics) when the text does not read
let text: String = ws.to_text();                // the formatted text (comments and `#!` lines kept)
let cid: String = ws.cid();                     // == djlive::program_cid of the canonical text
let dl: DisplayList = ws.layout(Viewport { x: 0.0, y: 0.0, w: 800.0, h: 600.0, scale: 1.0 });
let fx: Effects = ws.pointer(PointerEvent { kind: PointerKind::Down, x: 120.0, y: 40.0, pointer_id: 1 });
let fx: Effects = ws.edit_field(piece_id, "128");   // the value typed into the native input that fx.edit asked for
let fx: Effects = ws.undo();
let fx: Effects = ws.redo();
let d: Diagnostics = ws.diagnostics();          // the program's `check` diagnostics, each mapped to a piece id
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
  (`Effects.error` says why) and nothing changes. Every accepted change is one undo step.
- After any effect with `text_changed: true`, `to_text()` and `cid()` give the new program.

### Coordinates

Everything is in **world units** (1 unit is 1 CSS px at zoom 1). The **host owns pan and zoom**. It converts a screen
point to world coordinates (`(screen - origin) / zoom + scroll`) before calling `pointer`, and it applies its own
transform when it draws the ops. `Viewport { x, y, w, h, scale }` is the visible world rectangle plus the zoom. `layout`
uses it only to cull, so ops wholly outside it may be left out. Loose stacks have world positions that the crate keeps, and
a dropped stack keeps the world point where it was dropped.

## The piece model

A program is a tree of **pieces**. Every piece has:

- `id: u32`. Ids are stable for the life of a `Workspace`, across edits and undo.
- `kind: PieceKind`. This is generated from the grammar's nonterminals (see "Generated from grammar.ebnf" below). A
  piece of kind `Raw` holds text that v1 does not model (see "What v1 covers").
- `category: Category`. This sets the fill colour: `Settings`, `Structure`, `Deck`, `Part`, `Pattern`, `Control`, `Value`,
  `Comment`, `Raw`.
- `connectors`. A **statement** piece has a top notch and a bottom tab and stacks vertically. A **value** piece has a left
  plug and sits in a slot of its parent. A **container** piece (a section, a def, a deck line) also has one or more
  mouths, statement slots that hold a stack.

Each connector is typed by a grammar nonterminal. A slot accepts a piece **iff** the slot's nonterminal derives the
piece's nonterminal in `grammar.ebnf`, closed over single-nonterminal alternatives. For example, a section's mouth is
typed `line` and accepts every statement kind; a deck line's parts slot is typed `pitem` and accepts `part`, `stack` and
`then`; a `tempo` slot accepts a number value but not a pattern. `snap::accepts(slot, kind)` is the one function that
decides this, and the snap preview and the drop both call it.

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

A **pattern** piece carries a step grid. A part's pattern that is a plain run of up to 16 single slots (each one `x`,
`~`, a note, a degree or a numeral) is shown as 16 cells, and tapping a cell toggles it between a rest and a hit. Any other
pattern (calls such as `e(5,8)`, `<...>` cycles, groups, marks, `arp()`, `markov()` and so on) is shown as a row of term
pieces. Each call is a value piece with its arguments as fields. A cell edit keeps the rest of the pattern exactly as it
was.

## The display list

```rust
pub struct DisplayList { pub bounds: Rect, pub ops: Vec<Op> }   // bounds: the whole content, in world units
pub enum Op {
    Path { piece_id: u32, d: String, fill: Rgba, stroke: Rgba, stroke_width: f32 },   // a piece's puzzle outline
    Text { piece_id: u32, x: f32, y: f32, text: String, size: f32, color: Rgba, bold: bool, mono: bool },   // baseline, left
    Cell { piece_id: u32, step: u8, x: f32, y: f32, w: f32, h: f32, on: bool, accent: bool, color: Rgba },
    Highlight { piece_id: u32, d: String, kind: HighlightKind, color: Rgba },   // Error | Warning | Snap | Selected | Drop
}
pub struct Rgba(pub u32);   // 0xRRGGBBAA; serialised as "#rrggbbaa"
```

`d` is SVG path data that uses only `M`, `L`, `Q`, `A` and `Z` with absolute coordinates, so it goes straight into a
`Path2D` on the web and `PathParser.createPathFromPathData` on Android. The ops are in paint order. A host draws a `Path`
(fill, then stroke), a `Text`, a `Cell` (a rounded rectangle, radius 3) and a `Highlight` (a stroke of `color`, 3 units
wide).
Text widths come from the crate's own metrics (a fixed advance table for the UI font and for monospace), so every host
lays out alike. The host may use any sans-serif font for non-`mono` text and any monospace font for `mono` text.

## Input and effects

```rust
pub struct PointerEvent { pub kind: PointerKind, pub x: f32, pub y: f32, pub pointer_id: u32 }
pub enum PointerKind { Down, Move, Up, Cancel }
pub struct Effects {
    pub redraw: bool,                 // call layout() and draw again
    pub text_changed: bool,           // to_text()/cid() changed (a drop, a cell toggle, an accepted edit, undo/redo)
    pub hit: bool,                    // a Down landed on a piece (false: the host may pan)
    pub edit: Option<EditRequest>,    // show a native input over `rect` for this field piece
    pub error: Option<String>,        // an edit was refused, or a drop was rejected: say this near the piece
    pub snap_rejected: bool,          // the last drop could not snap where it was let go (it stays loose)
    pub cursor: Cursor,               // Default | Grab | Grabbing | Pointer | Text
}
pub struct EditRequest { pub piece_id: u32, pub rect: Rect, pub kind: FieldKind, pub value: String }
pub struct Rect { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }
```

A host shows the native input that `edit` asks for, over `rect`. When the user commits, the host calls
`edit_field(edit.piece_id, value)`. When the user cancels, the host calls nothing.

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
```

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
val fx: String = ws.pointer(PointerKind.DOWN, x, y, pointerId.toUInt())
ws.editField(pieceId, value); ws.undo(); ws.redo(); ws.diagnostics()
```

Methods take `&self` (there is a `Mutex` inside), as UniFFI objects require. They return the same JSON strings as the
WASM package, so both hosts parse one schema. Typed UniFFI records for the display list may follow if parsing JSON on
every frame proves too slow. The crate's `[lib] crate-type` includes `cdylib`, `staticlib` and `rlib`. wasm-bindgen is a
dependency only on `wasm32`, and UniFFI only with the `uniffi` feature, so a git dependency from `djmobile` pulls in
neither by default.

## Generated from grammar.ebnf

`crates/beatscript-blocks/src/generated.rs` is written by `cargo run -p beatscript-blocks --bin blocks-codegen` from
`crates/djlive/grammar.ebnf` and checked in. It holds:

- `PieceKind`: one variant per grammar nonterminal that v1 models, plus `Raw`, `Comment` and `Header`.
- `derives(slot_nonterminal, piece_nonterminal) -> bool`: the derivation closure that snapping uses.
- the terminal keywords of each modelled production, which are the fixed labels on a piece.

`tests/drift.rs` regenerates the file and fails if it differs from the checked-in copy. It also fails if a nonterminal
reachable from `statement` through v1's productions has neither a piece kind nor a declared raw fallback.

## What v1 covers

Pieces: `tempo`, `swing` and `key` settings (a tempo ramp too); `let`; `def` with its body and its calls; `section` with
its body; deck lines (`deck A: ...`) with their parts; a part's role, `/INT`, params (`inst=`, `kit=`, `vel=`, `oct=`,
`len=` and the other `pname`s) and pattern; the pattern's terms, including `e()`, `arp()`, `markov()`, `degrade()`,
`rotate()`, `every()`, `<...>` cycles, `[...]` groups, Roman numerals and degrees; `master:` controls, including `filter`
and `reverb` and their ramps; and `arrange`.

v2, shown as grey **raw** pieces (their text kept exactly, editable as text, never lost): `evolve`, `sing` and vocals, the
`control` deck, and everything else that v1 does not model (`set`, `station`, `assert`, `wire`, `use`, `import`, `sample`,
`cue`, `launch`, `repeat`, `mix`, `duck`, `do`, and the arrange-mutation blocks). A raw piece still snaps as a statement.

## Invariants the tests hold

- `tests/roundtrip.rs`: for every `examples/*.beatscript` and 20 `generate` outputs across genres,
  `Workspace::from_text(t)?.cid() == cid(t)`, and `to_text()` equals `format(t)`. The same holds after a layout, a pick-up
  and a drop back in place, and after an undo of every edit.
- `tests/snap.rs`: property tests that a drop is accepted iff `snap::accepts` says so, and that every accepted drop leaves
  a program that reads.
- `tests/layout.rs`: snapshot tests of the display list for a few small programs.
- `tests/drift.rs`: the generated file matches the grammar.
