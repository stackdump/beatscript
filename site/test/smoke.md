# Browser smoke run

`node site/test/smoke.mjs` executes this file: headless Chrome driven by a 100-line CDP client
(`cdp.mjs`, no npm: Node's global `fetch` and `WebSocket`) against `mock-server.mjs`, a stand-in for the Go
service that speaks the routes of DESIGN.md "HTTP API" (and runs the **real wasm** for check/fmt/share/open when
`site/web/wasm/` is built, else the page's JS mock). Screenshots land in `site/test/shots/`.

```
node site/test/smoke.mjs                            everything, against the mock server
node site/test/smoke.mjs --only 2,3                 only those steps
node site/test/smoke.mjs --mock-wasm                page and server on the JS mock of the wasm (?mock=1)
node site/test/smoke.mjs --server http://127.0.0.1:18199   against a real beatscript-serve (crates/beatscript-serve);
                                                       the pushed-event checks are the mock's, the real server
                                                       gets the MCP JSON-RPC variant of step 7
node --test site/test/unit.mjs                      the pure-JS unit tests (no browser)
node site/test/mobile.mjs [--shots DIR]             the phone layout (412 x 915, touch) and that the desktop one is unchanged
node site/test/mobile-shots.mjs --prefix before     screenshots of the page as a phone shows it, for before/after
node site/test/landing-shots.mjs [--only phone]     a new visitor's landing (1440 x 900 and 412 x 915): Play to the first sound,
                                                       Another one, See the code and hide code; every other script here is a
                                                       returning visitor (cdp.mjs sets `codeSeen`; `launch({ newcomer: true })` does not)
node site/test/newcomer-browser.mjs [--shots DIR]   the newcomer path (1440 x 900 and 412 x 915): the hero and the top bar, Play to the
                                                       first sound and Another one (each under 3 s, printed with the time to interactive),
                                                       See the code, a reload remembering it, hide code
node site/test/newcomer-slow-browser.mjs [--delay 1500]   the landing's presses while the server starts a render (the mock holds
                                                       each render's first byte --delay ms): Stop and loading within 200 ms of
                                                       Play, a second press stops quietly, Another one during Play's start plays
                                                       the new track, three arrow keys on the genre picker make one generation
                                                       and keep the focus, the skip link and See the code's focus
node site/test/mock-server.mjs --render-delay 1500  (or MOCK_RENDER_DELAY_MS=1500) the mock with the real server's time to a render's
                                                       first byte; 0 by default
node site/test/background-browser.mjs [--seconds 30] [--mode frozen] [--without-pump]
                                                       a hidden tab keeps time (see DESIGN.md "A phone, and the page in the background")
node site/test/playback-browser.mjs [--browser webkit] [--web DIR]
                                                       what the page's engine plays, live, against the beat: decks that come in and
                                                       go out, a section's tempo, a ramp, and Stop then Play at once 24 times. WebKit is
                                                       Safari's engine over WebDriver (webdriver.mjs; Linux: webkit2gtk-driver, xvfb-run)
node site/test/embed-play.mjs [--web DIR]         an embed's Play, Stop (silent) and Play again
BEATSCRIPT_CHROME_ARGS="--disable-audio-output" ...           extra Chrome flags for every launch: a null audio sink when the sound card is busy
node site/test/mock-server.mjs --port 18197         the mock alone, to open the page by hand
```

Chrome is `/Applications/Google Chrome.app/...` (override with `CHROME=`), started with
`--autoplay-policy=no-user-gesture-required`; a click or Cmd+Enter still makes the AudioContext, as in a real
browser. Exit code 1 if any check fails or the page logs a console error.

## Steps

1. **Load.** The page loads, the module comes up, the editor shows syntax-coloured code (spans from
   `beatscript_highlight`), the example picker is filled from `/api/examples`, the gutter has a number per line.
   Shot `01-load.png`.
2. **A broken program.** Type `deck A: kick | snare ~ x` and `foo bar`. A red squiggle under the span, a red mark in
   the gutter, "2 errors" in the problems bar; its row reads `2:14 error: ...`, `expected: ...` and
   `did you mean: kick x ~ x ~`; hovering the squiggle shows the message; clicking the row puts the caret on the span.
   Fix the text: squiggles gone, "no problems". Shot `02-error.png`.
3. **An example, evaluated.** Pick an example (nothing plays). Cmd+Enter: it plays; the header says
   `section n/m`; gutter dots light on playing lines, a token flashes (a lamp behind it), the section bar is under
   the section's header line, one phrase light is current. Typing afterwards hides the markers (they wait for the next
   eval) and the header says so. Esc stops. With the engine loaded (it loads behind the first stream), Cmd+Enter plays
   on the engine, the header names the section again after a stop and a play, the next edit hot-reloads on the same
   runtime (no restart), and the decks panel (the chevron) lists each deck's roles (`15-decks.png`). Shot `03-playing.png`.
4. **Sections advance and the editor follows.** A 4-section program at 240 bpm with the second section far below
   the fold: the header goes to the second section, the editor scrolls down to it; `L` toggles follow off and on.
   Shot `04-follow.png`.
5. **fmt, share, open.** fmt puts the formatted text in the editor (canonical lines, the `#!` header, the comments and one blank line kept), Cmd+Z restores the old text and a second fmt says there is nothing to change; share shows
   the self-sealing link (`https://.../#<CID>.<packed>`, its character count, the social `/c/` form) and puts it in the
   address bar; a fresh load of that link shows the program, a verified banner and a Play button and does **not**
   play; the banner's Play starts the stream; a link with a wrong CID is refused loudly and its text not loaded;
   a bare `#<CID>` is fetched and verified. Shots `05-share.png`, `06-open-link.png`.
6. **Compose (the seeded generator), sign-in, MCP** (mock server only). Compose needs no sign-in and has no prompt box:
   a genre, BPM, key, length and a seed put the generated program in the editor; sign in with a browser-local
   Ed25519 key (`btw-ed25519-v1` in localStorage); the MCP panel shows the session id and a created token once, with the `claude mcp add` line. The token
   is on one line that scrolls, and its Copy button copies exactly the token.
   Shots `07` to `11`.
7. **The MCP bridge.** Mock server: the page opens a session and an event stream; a pushed `eval` (with `play`) sets
   the text (as the server sends it, formatted: the page does not change it, and fmt finds nothing to change) and plays; the page's report carries text, cid, playing, source and marks; a pushed `get` is answered with
   a reply; a pushed `stop` stops. Real server: the page signs in, makes a token in its MCP panel, and JSON-RPC to
   `/mcp` (`eval` with `play`, `get`, `stop`) drives the tab.
8. **A phone and a failed module.** At 390 x 844 nothing overflows horizontally and the editor keeps most of the
   screen (`12-phone.png`). With `?wasm=off` the page says the module could not be loaded and stays a working plain
   editor (`13-no-wasm.png`).
9. **Record mode.** `?record=1&clock=manual&example=hand-dubstep-140-v4` at 1920 x 1080: `window.__btw.ready` (`window.__beatscript` is the same object),
   `info()`; no AudioContext is made; the chrome is hidden; stepping the fake clock (`setTime`, `frame`) to the same
   times twice gives byte-identical screenshots; bar 0 is at t = 0 (section 2 begins at 13.714 s, no bar of lag);
   `?record=1&cid=<CID>` works too; a new generation flashes the evolve block and says `gen N`
   (`16-evolve-flash-record.png`); `prefers-reduced-motion` is read. Shot `14-record-1920x1080.png`.
10. **No console errors** on any page (the deliberate 4xx/5xx of the error cases excepted).
11. **Hostile input and secrets** (the SEC-3 review; runs on the mock and on the real server): a mangled link (`#%`) does not
   stop the page from starting and a link that turns mangled later is refused in words with no unhandled rejection; a 33 KB link
   that inflates to ~1 MiB of program (minutes of checking in the page's one thread) and a 64 MiB deflate bomb are refused before
   the module is asked; hostile program text, names and a hostile `#! name:` are text (only the page's own `c-*` spans in the
   highlighted layer, no handlers, no images, a cleaned title); pushed events (over-long text, path tricks in a CID or example
   name, a `javascript:` URL, another origin) make the page fetch nothing and do nothing; a `#! visibility: private` program is
   never streamed or reported to an assistant (no text, CID, section, marks or diagnostics) and has no share link; streaming a
   public program says the server keeps it; the browser key is a non-extractable CryptoKey in IndexedDB with only its public half
   in localStorage, it signs again after a reload, "Forget this key" removes it everywhere, and a challenge that is not this
   site's sign-in message is never signed; a shown MCP token survives the panel's re-renders, leaves the DOM when the panel
   closes and is nowhere else; `?mock=1` does nothing off this machine; on the real server (and under `--strict-csp`) the
   headers say no framing, no plugins, no `unsafe-inline`/`unsafe-eval` scripts; every control has an accessible name and each
   panel takes the focus, closes on Esc and gives the focus back.
13. **The caret is where the text is drawn.** A program with a line long enough to soft-wrap: a click on a glyph as the
   highlighted `<pre>` draws it puts the textarea's caret just before that glyph, on a short line and on the first and a later
   row of the wrapped one. (A hanging `text-indent` on both layers drew Chrome's textarea caret 4ch right of the text: the
   textarea indents every row, the `<pre>` only a wrapped line's later rows.)
14. **The gutter rows sit on the text lines.** A 60-line program: gutter row N's top equals text line N's top within 1 px at
   lines 1, 20 and 50, at 1280 px and again after a load at 700 px and a widen to 1280 px. (editor.js set the measured `--lh`
   on `.ed-code` only, so the gutter kept the stylesheet's; across the 760 px breakpoint the two were 20 and 21 px and the
   gutter, with its run and playing markers, drifted a row low by line ~20.)
16. **The radio** (`/radio`, station-model.js and station.js). The default station's answer (the module's `beatscript_station`
   when it has one, else `POST /api/station`; the mock server's is wasm-mock.js `mockStation`): its text and CID on the page,
   now playing track 0, up next track 1 and the segue between. Next moves to position 1 and the URL follows; tempo + is one
   notch (128 to 130) and keeps position 1; a locked tempo's notches are off and Scan turns another knob, still at 1; the
   page's link opens the same station at the same position, and a stored station opens by CID. A short, fast station plays:
   track 0, its segue, then track 1, with N moved on by itself; Stop stops it.
17. **A reference's expansion** (assist.js and expansion-model.js over the module's `beatscript/expand`; real module only). With the
   caret on `let bed = gen@2 techno seed=42 section=drop part=bass`, `⇒ show expansion` stands at the end of its line; Alt+E
   shows the expansion there as a note (`⇒ let bed_1 = …  … N more lines  [z…cid]`, the textarea's text untouched, a screen
   reader told); hovering it shows the expansion under its `# from:` line; a click opens the whole with *Hide*, *Copy* and
   *Eject*; Copy puts the `# from:` line and the text on the clipboard; an edit that moves the reference keeps it shown at its
   new line; Alt+E again hides it, Alt+Shift+E shows and hides every one's; Alt+Enter lists eject, copy, show and open; Eject
   from Alt+Enter (the refactor) and from the note's popup (the `beatscript.eject` command) write the same text, which checks, and one
   Undo takes it back. Option+E (a dead key, €, ę) is left to type in a comment and off a reference, and toggles on one; a
   program loaded in place of the text drops what was shown; a paste with no key and a load close the popup; an eject whose
   length is another text's is refused; on a reference line exactly as wide as the row the expansion is shown with no note
   over the text; a pasted stored reference (`<cid>.drop.bass`, its program PUT to the mock server first) has its lens and
   Alt+E as soon as the program is fetched; opening the whole is read out.
21. **The side panel's left edge** (`js/drawer-size.js`): a drag, the arrow keys, Home and End resize it, a reload keeps the width, a
   narrower window clamps it and a wide one gives it back, a double-click puts it back to 400 px, Esc in a drag drops the drag;
   at 412 px the panel is the screen's width with no handle. Shots `21-panel-wide.png`, `21-panel-phone.png`.

## What it does not cover

Real audio output (headless Chrome plays into nowhere): the stream's scheduling is covered by the unit tests on a
fake AudioContext, the engine's sound by R2's own tests. `?mock=1` pages use a silent mock engine. Wallet sign-in
(`window.ethereum`) is unit-tested with a fake provider only.

When the Mac's audio device is stuck, headless Chrome's AudioContext clock stands still and steps 3 and 4 time out (the markers
never advance). That is the machine, not the page: run with `CHROME=<a script that execs Chrome with --disable-audio-output "$@">`,
which gives the page a null audio sink driven by the wall clock.
