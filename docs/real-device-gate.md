# The real-device gate for the installed app (R15)

The PWA (manifest, service worker, share target; see `site/DESIGN.md`, "The installed app") is the front door
only once this check passes on real hardware. The headless test (`site/test/pwa-browser.mjs`) covers install,
precache, offline, update and share in desktop Chrome. It cannot hear a dropout, and it runs no Safari and no
phone. Matt runs this check; the factory does not mark it passed.

**Requirement:** reliable playback on every device. The engine is the hard case, so the check plays it, not the
stream.

## Devices

| # | device | browser | install from |
|---|---|---|---|
| A | iPad mini | Safari (iPadOS 17 or later) | Share sheet → Add to Home Screen |
| B | a mid-range Android phone (not a flagship) | Chrome | ⋮ → Install app (or Add to Home screen) |
| C | a desktop or laptop | Chrome | the install icon in the address bar |

Note the model and OS version of each device in the results table.

## The program

Use the heavy example `hand-dubstep-v4`. It has section changes, Wheel moves, resonance, loop_roll and reverb, and
it is the program that showed the landing spike in the 2026-11-27 measurements. Open it from the examples menu
(or `https://beatscript.app/?example=hand-dubstep-v4`). Set the source to **engine** (the transport's source
switch), not stream or render.

## Steps, on each device

1. **Install.** Open `https://beatscript.app` in the browser and install it as the table says. The home-screen
   icon is the BeatScript glyph on navy. Open it from the icon: it opens without the browser's address bar. Nothing
   on the page asked you to install it.
2. **Cold first sound.** Close the app completely (swipe it away), then open it from the icon. Open the program,
   press Play, and note roughly how long until the first sound. (This number is for the record; the warm number
   in step 3 is the gate.)
3. **Warm first sound (gate: under 1 s).** Press Stop, wait two seconds, press Play. The first beat must start
   before you can say "one-one-thousand". Do it three times; all three pass.
4. **No dropouts across section changes (gate: none heard).** Let the program play through **every section** of
   its arrangement, at least two full passes, with headphones. A dropout is any click, gap, stutter or repeated
   fragment, most likely at the moment a section changes. If the page shows **"Audio stuttering? Try render."**,
   that is a fail. Note the section and the bar count where it happened.
5. **Screen and focus.** Touch the screen now and then so it stays on (the background audio case is a separate
   item, not this gate). Scroll the editor while it plays: there should still be no dropout.
6. **Offline.** Turn on airplane mode. Close the app and open it from the icon. The page loads, a strip says
   "Offline. …", the program opens from the examples menu, and Play plays it on the engine. Turn airplane mode
   off.
7. **Update round trip.** This needs a deploy of any change to the site's JS or CSS (ask the factory: "deploy a
   no-op shell change for the PWA gate"). Then, with the app open:
   - while a program **plays**, no update offer appears, even after a minute;
   - press Stop: within a few seconds, or on the next open of the app, a strip says "A new version of BeatScript
     is ready…" with **Reload** and **Later**;
   - press Reload: the app reloads once, opens normally, and the offer does not come back.
8. **Share in (Android only).** In another app (Messages, Keep), share a beatscript.app link (`/p#…` or
   `/p/<CID>`) and pick BeatScript in the share sheet. The installed app opens with that program in the editor
   and nothing playing. iPadOS has no web share target: skip this step there.
9. **Links stay the native app's (Android, with the BeatScript Android app installed).** Tap a
   `https://beatscript.app/p/<CID>` link in Messages. It opens the **native** app, as before; the PWA does not
   take it.

## Results

Copy this table into the reply to the factory, or into project-datum 6791.

| step | A iPad mini | B Android | C desktop |
|---|---|---|---|
| device / OS / browser | | | |
| 2 cold first sound (s) | | | |
| 3 warm first sound < 1 s (3 of 3) | | | |
| 4 no dropouts, two passes | | | |
| 6 offline open and play | | | |
| 7 update: waits while playing, offer, reload | | | |
| 8 share in (Android) | n/a | | n/a |
| 9 /p links still open the native app | n/a | | n/a |

**Pass:** every cell in rows 3, 4, 6 and 7 is a yes. Then the PWA can be called the front door. Until then it is
"ready for the real-device gate".

**If row 4 fails on B or A:** that is the section-landing spike on a slower core (R8's djrust
`roadmap/r8-landing-spike`, the pin bump in this repo's `Cargo.toml`). Note whether the beatscript.app build
already carries R8's djrust pin; the factory can tell which djrust commit it runs. Measure it on a desktop
with `node site/test/audio-perf.mjs` (CPU throttle has no effect on the audio thread, so only a real device shows it).
