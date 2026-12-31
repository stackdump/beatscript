# The music boxes

`https://beatscript.app/boxes/` is a shelf of seven music boxes. Each is a small instrument with a face: one button, a few knobs, and music that
does not end. Five play one genre each with an engine of their own, Likstatik plays whole episodes, and one is the radio.

| Address | What it is | Where |
|---|---|---|
| `/boxes/` | the shelf | `web/boxes/index.html`, `shelf.css`, `shelf.js`, from `boxes.json` |
| `/boxes/radio/` | the Owl, the wise one: knows every genre | the page is `web/radio/index.html`; its box is `web/boxes/radio/` |
| `/boxes/acid/` | acid house | `web/boxes/acid/` |
| `/boxes/acid/beatscript/` | the acid box as one BeatScript program, on the editor's engine; not on the shelf | `web/boxes/acid/beatscript/` |
| `/boxes/tropical/` | tropical house | `web/boxes/tropical/` |
| `/boxes/deep/` | deep house | `web/boxes/deep/` |
| `/boxes/dnb/` | drum and bass | `web/boxes/dnb/` |
| `/boxes/bossa/` | bossa nova | `web/boxes/bossa/` |
| `/boxes/likstatik/` | episodes of twenty-odd minutes: acid, breaks, dub and a robot that talks | `web/boxes/likstatik/` |
| `/boxes/<name>/embed` | the box alone, for another site's page | the box's own page, marked by the server |
| `/boxes/embed/` | how to put a box on a page | `web/boxes/embed/` |

The address without the last slash answers 307 to the one with it, query kept (`mux_redirect`, `crates/beatscript-serve/src/main.rs`): the folder
is the scope of the box's app and of its service worker, and the address without the slash is outside it.

The code is MIT, the artwork (the drawings, icons and cards) CC0. Likstatik is Matt's DJ name: the art is free to use; please don't present
yourself as him. The six boxes do not read or write BeatScript programs; each song is a seed,
in the address after `#`.

## The parts

- **`shell/`** is what all seven share: `shell.js` and `shell.css` (the **?** button and its panel, the line that speaks up, the start button's
  pulse and labels; acid's button is a tongue with a wiggle of its own) and `worker.js` (what every service worker does). The colours are the box's own, as `--sh-*` variables. How a box keeps
  playing in the background is not shared: it stays in each box.
- **The menu**, the button opposite the **?**, is made by `shell.js`, so a page has no markup for it. It shows every box in `boxes.json` with its
  `icons/icon-192.png`, asked for when the menu is opened, and marks the box whose address is the page's canonical one. It is not made in an
  embed. With no network it says which boxes need one: those whose page is not saved. Keep the top corners, 68 by 68 px, free of controls.
  A box on a site of its own copies `shell.js`, `shell.css` and `boxes.json` and says so on the script's tag: `data-list` is the list's full address
  (`https://beatscript.app/boxes/boxes.json`, which any site may read), `data-box` its own `url` in the list, `data-saved` its copy of the list.
- **A box** is `index.html`, `box.css`, `box.js`, `clock.js`, `sw.js`, `manifest.webmanifest`, its icons and `og.png`. `clock.js` is the same file
  in each of the six: a browser matches a worker's script to a service worker by the script's own address, so a shared one would be missing with no network.
  Bossa's `box.js` is the face and the clock only: its music is `score.js` (data and rules, no sound code) and its instruments are `sound.js`.
  Likstatik is the same, and more: `lines.txt` is everything its robot says, `lexicon.txt` how the words sound, `words.js` puts them on the beat,
  `voice.js` is the robot (a formant synthesizer, no recording and no model) and `tv.js` the picture. Its button skips to the next part of the
  episode, and held it starts a new episode; there is no "hold to keep".
- **The policy** (`script-src 'self'`, `style-src 'self'`, `worker-src 'self'`) is the site's and is not loosened: no inline script or style. Styles
  set from a script go through the CSSOM, which it allows.
- Nothing here is in the editor's precache (`SHELL_DIRS` in `site.rs`), and the editor and the home page load none of it.
- **The way in from the site** is Likstatik's icon in every top bar, with "music boxes" beside it (in the editor's menu when the bar is narrow).
  The drawing is `icons/likstatik.svg`: the docs and ontology pages take it from there (`boxes_links`, `docs.rs`), the static pages hold a copy, and a test
  compares them. From the editor and the home page both open a tab of their own, because a program that has not been played is saved nowhere.

## The radio is the owl

There is no separate radio page: the owl on the shelf, `/boxes/radio/`, is the one way in, and it is called by its character, Owl. `/radio` answers a
307 to it with the query kept (`mux_redirect`, `crates/beatscript-serve/src/main.rs`), and the browser keeps the fragment, so station, queue and shared
links, the player package and copies installed from `/radio` go on working. The language is as it was: `station`, `next`, `gen`, the MCP `station` tool,
`<beatscript-radio>` and `<beatscript-box name="radio">`. The page itself is still kept in `web/radio/`.

The owl (`boxes/radio/front.js`) has no radio of its own: it turns the knobs and presses the buttons of the page's `Radio` (`js/station.js`). The
beak starts it and then goes to the next track; held, it locks the genre. The sign on its chest opens every genre
(the engine's own list, `beatscript_genres`), and the left eye turns through them. The right eye is the tempo, the moon the power, the right wing the
listener's EQ. There is no player under it: the owl is the page. The other boxes stay simple, with one genre each.

## On another site

`<beatscript-box>` (`web/js/box.js`) puts a box on any page as a sandboxed, lazy iframe of `/boxes/<name>/embed`. Its attributes, its two messages
and what a page must allow are in `docs/beatscript/embed.md` ("Music boxes"); `/boxes/embed/` shows them all.

- **The embed page is the box's own page**, so there is no second copy to fall behind. The server (`embed_page` in `site.rs`, and the same in
  `test/mock-server.mjs`) puts `class="embed"` on its root, takes out the lines that make it an app, and sends the one policy that lets
  another site frame it. Only the exact address gets that; a page without the mark's place is a 404.
- **`shell/embed.js`** is what the two do differently: in a frame, links open a tab of their own, a wheel scrolls the page around the frame, and
  the messages are sent and heard; on the full box, the panel offers the code to copy. A box ends its script with `Embed.ready({knobs, stop})` and
  registers its service worker only when `Embed.on` is false. The look in a frame is at the end of `shell/shell.css`.
- **A knob's name** is its `data-knob`, the word written on the box, and its value is what it reads out (`aria-valuenow`). The first song keeps the
  address's pace and swing; the next one brings its own. The full box reads the same query.
- **The radio in a frame is the owl alone** (`EMBED` in `js/station.js`): no session, queue, account or render, no cookie on any request, and the
  engine loads at the first press.
- A new box also needs its line in `BOXES` in `js/box.js` (its drawing's shape and its knobs) and in `site.rs`. A test compares them with the page.

## Apps and service workers

Each has a manifest with its own `id`, `start_url` and `scope`, all the folder. The site's own app is `/`, whose scope holds these; the most
specific scope wins, so a box's page belongs to the box's worker, and `/sw.js` passes on everything asked for by a page that is not the editor.
A box's worker answers only for its page and the files it lists, network first, and touches only caches that start with `box-<name>-`. The six
boxes and the shelf work with no network after one visit. The radio does not: its stations and code come from the site, so its worker keeps one
page that says so.

## Changing or adding a box

1. Change the files. A new box also needs its line in `boxes.json` and the `<noscript>` list of the shelf, its card in `shelf`'s `FILES`, the site map
   (`opendata.rs`) and the lists in the tests.
2. `node site/scripts/boxes-cards.mjs [name]` draws the share cards from the pages, and the radio's icons from their SVG.
3. `node site/scripts/boxes-stamp.mjs` writes each worker's version. A test fails when it was forgotten.
4. `node --test site/test/boxes-unit.mjs`, and `node site/test/boxes-browser.mjs` (a real browser: starting, knobs, a change of song without
   silence, another tab in front, no network, the old radio links).

## Moving a box from its old address

Prepared here, not switched on: `site/deploy/nginx/box-redirect.conf.tmpl` and `site/deploy/nginx/box-moved-sw.js`. For each old address:

1. Put `box-moved-sw.js` at `/var/www/box-moved/sw.js`, and the filled-in template in place of the old vhost (keep a copy of the old one, and its web root).
   `nginx -t`, then reload.
2. Check: `/` answers 302 to the new address, `/sw.js` answers 200 with the script.
3. After some weeks without trouble the 302 can become a 301. Keep the certificate and `/sw.js` for as long as the redirect stands.

To go back, put the old vhost back and reload. Nothing else was changed; a phone that lost its saved copy makes a new one on its next visit.

**What an installed copy does.** The old worker asks the network first and hands a redirect to the browser untouched, so an installed copy that is online
goes to the new address at once. That is outside its own scope, so it opens with the browser's bar at the top. The visit also makes the browser look for a new
`/sw.js`; it gets the one that deletes the saved copy and removes itself. With no network an installed copy that has not been online since the
move still plays its saved copy. The icon on the home screen stays the old one: the person installs the new box and removes the old icon. A song's
`#seed` goes along, because a browser keeps the fragment over a redirect.
