"use strict";
/* What every box shares, the radio included: the "?" button and its panel, the line that speaks up when there is something to
   say, and the start button's label and pulse. Each page has the same few elements (#help, #panel, #now, #note, #btn); the
   words are the page's own. A plain script, loaded before the box's, that leaves one name behind: Shell. */
const Shell = (() => {
  const $ = (i) => document.getElementById(i);
  const help = $("help"), panel = $("panel"), note = $("note"), now = $("now"), heard = $("heard"), start = $("btn");
  const words = { start: start.getAttribute("aria-label"), next: start.dataset.next };

  /* a sheet: the panel, and what a box opens beside it. A modal <dialog>: the browser keeps the focus in it, closes it on Escape and
     gives the focus back to the button */
  const sheet = (d, x) => {
    const open = () => { if (d.open) return; if (d.showModal) d.showModal(); else d.setAttribute("open", ""); };
    const close = () => { if (d.close) d.close(); else d.removeAttribute("open"); };
    x.addEventListener("click", close);
    /* a press on the dialog itself but outside its edges is a press on the page behind it */
    d.addEventListener("click", (e) => {
      const r = d.getBoundingClientRect();
      if (e.target === d && (e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom)) close();
    });
    /* the box's own keys (Escape stops the radio) are not for the sheet */
    d.addEventListener("keydown", (e) => { e.stopPropagation(); if (e.key === "Escape" && !d.showModal) close(); });
    return { open, close };
  };
  const { open, close } = sheet(panel, $("panel-x"));
  help.addEventListener("click", open);

  /* the line under the box: empty until there is something to know. `stay`: until it is no longer true, else a few seconds. */
  let timer = 0;
  const say = (text, stay) => { clearTimeout(timer); note.textContent = text || ""; if (text && !stay) timer = setTimeout(() => { note.textContent = ""; }, 5000); };

  let was = false;
  return {
    say, open, close, sheet,
    /* live: it plays. held: it stays on what it plays. seed and line: what the panel says is playing. */
    state({ live, held = false, seed = "", line = "", kept = "" }) {
      if (live) document.body.classList.add("started");
      start.setAttribute("aria-label", live ? words.next : words.start);
      now.replaceChildren();
      if (live) {
        now.append("Playing now: ");
        if (seed) { const c = document.createElement("code"); c.textContent = seed; now.append("seed ", c, ", "); }
        now.append(line);
      } else now.append("Not playing.");
      const text = live ? now.textContent : "";
      if (heard.textContent !== text) heard.textContent = text;
      if (held !== was) { was = held; say(held ? kept : ""); }
      document.dispatchEvent(new CustomEvent("box", { detail: { live, held, seed } })); /* for embed.js */
    },
    /* the sound was asked for: say so if it does not come */
    sound(ctx, still) {
      setTimeout(() => {
        if (!still() || document.hidden || ctx.state === "running") return;
        say("The sound has not started. Press the button again, or check that this page may play sound.", true);
        ctx.addEventListener("statechange", () => { if (ctx.state === "running") say(""); }, { once: true });
      }, 2500);
    },
  };
})();
globalThis.BeatScriptBox = { Shell }; /* for a module (the radio's front), which has no plain-script names */
