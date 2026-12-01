# Blocks looks

The Code | Blocks view has four looks, chosen with the **Style** button in the Blocks pane (top right under the
zoom buttons; on a phone it is in the list's header beside **+ add**, see `docs/blocks-mobile.md`). The choice is remembered per browser
(`localStorage` `beatscript.blocksTheme`, read and written inside try/catch like every preference, `js/prefs.js`).
Sounds are a separate switch in the same menu (`beatscript.blocksSound`), **off until switched on**.

| look | id | what it is |
|---|---|---|
| Toy bricks | `a` | thick bevelled bricks with a side wall, a baseplate of studs, a hard bounce and a wooden click. **The default** until Matt picks one. |
| Retro arcade | `b` | neon edges on a dark CRT stage (static scanlines), pixel letters, sparks when a section starts, a BAR / SECT / COMBO plate |
| Modern | `c` | soft sheen and shadow, a lift under the mouse, a press you can feel on touch, a ring around a section that starts, a combo chip |
| Classic | `classic` | the look Blocks shipped with, unchanged, no effects |

`?blocks-theme=a|b|c|classic` picks a look for one page load and **never stores it** (a link is a preview; only a choice in the picker is remembered, `setTheme(id, { remember: true })`), and `?view=blocks` opens
the Blocks view for one load. Together with `?cid=` they make a link that shows a program in a look:
`https://beatscript.app/?cid=<cid>&view=blocks&blocks-theme=b`.

A look is a layer over the workspace's display list (`docs/blocks.md`). It changes how ops are painted and what happens
when a piece lands. It never changes a position, a size, a hit area, the snapping or the text, so **the CID is the
same in every look** (`site/test/blocks-browser.mjs` runs the toggle checks under the default look).

## The landing

The core of A, B and C, as in a falling-block matching game. A piece that **lands** drops a little, squashes against the
stage and settles, and blinks. A piece lands when:

- it is dropped from the palette or snapped into place (a new piece), or the piece carried is let go (a moved piece);
- an eval, an MCP call or a link places or changes it (the layout after the text changed has a piece it did not have: `landed()`);
- a field's value is edited (the field lands, not the line round it);
- a drum or note step is switched on (the cell pops).

A loaded or different program lands nothing (six or more unmatched pieces, over 60% of the program).

The **playhead** landing is the same effect, gentler (smaller squash, no fall, fewer blinks): a piece or cell the
playhead enters, the section when it starts, with a combo count while it keeps moving.

`js/blocks-theme.js` has the numbers per look (`land`, `play`: duration, fall, squash, ring-out, blinks) and the maths
(`landFx`, `spring`, `landed`); `js/blocks-skin.js` paints. Both are DOM-free and unit-tested
(`site/test/unit.mjs`, "blocks-theme"). The Android app has the same numbers (`BlocksTheme.kt`, `BlocksThemeTest`).

## Phone rules

- **Touch has no hover.** C's lift-on-hover is mouse only; a touch press squeezes the piece (a spring) and a long press blinks it, in every look.
- **Pixel letters stay legible.** B writes a label in its 5 x 7 pixel letters only when the capitals would be at least 9 device px tall
  and every character has a glyph; otherwise the page's own font (small field text on a phone stays plain).
- **Cheap.** No `shadowBlur` (a glow is a wide low-alpha stroke under a crisp one); a clip only on pieces big enough to bevel;
  `Path2D` parsing and pixel-letter rects are cached; one canvas transform per landing piece; at most 48 sparks (24 on a phone),
  8 landings at once on a phone; frames are asked for only while something moves.
- **The picker is under the thumb**, every row at least 56 px tall on a phone.

## Reduced motion

`prefers-reduced-motion: reduce` (and the page's own `reduced`): no fall, no squash, no tilt, no hover lift, no particles, no
rings; a landing is a single brief fade of the flash. B's scanlines are static.

## Fonts and sounds

Nothing is downloaded or licensed. B's pixel letters are a 5 x 7 glyph table in `js/blocks-theme.js` (drawn as squares). The
sounds are synthesised with Web Audio from the recipes in `THEMES[..].sound` (a sine click, a square blip), only when switched on.

## Tests

`site/test/unit.mjs` (blocks-theme: the choice and its default, the landing curve, blink counts, reduced motion, which pieces
landed, the pixel table, caps); `site/test/blocks-browser.mjs` (the Blocks view under the default look).
