"use strict";
/* What every box shares, the radio included: the "?" button and its panel, the menu that leads to the other boxes, the line that
   speaks up when there is something to say, and the start button's label and pulse. Each page has the same few elements (#help, #panel, #now, #note, #btn); the
   words are the page's own. A plain script, loaded before the box's, that leaves one name behind: Shell. */
const Shell = (() => {
  const tag = document.currentScript.dataset; /* a box on a site of its own says where the list is (site/BOXES.md) */
  const $ = (i) => document.getElementById(i);
  const help = $("help"), panel = $("panel"), note = $("note"), now = $("now"), heard = $("heard"), start = $("btn");
  const words = { start: start.getAttribute("aria-label"), next: start.dataset.next };

  /* a sheet: the panel, and what a box opens beside it. A modal <dialog>: the browser keeps the focus in it, closes it on Escape and
     gives the focus back to the button */
  const sheet = (d, x) => {
    const open = () => { if (d.open) return; for (const o of document.querySelectorAll("dialog[open]")) o.close(); if (d.showModal) d.showModal(); else d.setAttribute("open", ""); };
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

  /* The menu: a button opposite the "?", and a panel with every box in boxes.json, the shelf's own list. Made here, so that no page
     has to have it; not made in a frame on another site. The list is asked for when the menu is opened. */
  const LIST = new URL(tag.list || "/boxes/boxes.json", location.href);
  const HERE = tag.box || new URL(document.querySelector("link[rel=canonical]").href).pathname; /* the radio has two addresses */
  const make = (name, props, ...kids) => { const e = Object.assign(document.createElement(name), props); e.append(...kids); return e; };
  const link = (to, ...kids) => make("a", { href: new URL(to, LIST).href }, ...kids);
  function menu() {
    const button = make("button", { type: "button", id: "menu", className: "sh-help sh-menu", innerHTML: '<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M3 4.5h14M3 10h14M3 15.5h14"/></svg>' });
    const x = make("button", { type: "button", id: "boxes-x", className: "sh-x", textContent: "×" });
    const list = make("ul", { id: "boxes-list" }), msg = make("p", { id: "boxes-msg" });
    const links = make("nav", { className: "links" }, link("/boxes/", "The whole shelf"), link("/", "BeatScript"));
    const d = make("dialog", { id: "boxes", className: "sh-panel" }, x, make("h2", { id: "boxes-name", textContent: "Music boxes" }), msg, list, links);
    button.setAttribute("aria-label", "Other boxes"); button.setAttribute("aria-haspopup", "dialog"); x.setAttribute("aria-label", "Close");
    d.setAttribute("aria-labelledby", "boxes-name"); links.setAttribute("aria-label", "More"); list.setAttribute("role", "list"); msg.setAttribute("role", "status");
    help.before(button); panel.before(d);
    const s = sheet(d, x);

    const item = (b) => {
      const face = make("span", { className: "face" }), why = make("small"), a = link(b.url, face, make("b", { textContent: b.name }), why);
      const own = b.url === HERE && document.querySelector("link[rel=apple-touch-icon]"); /* this page has its own, also with no network */
      const pic = make("img", { alt: "", width: 192, height: 192, src: own ? own.href : new URL(b.url + "icons/icon-192.png", LIST).href });
      face.style.background = b.colour; face.append(pic); pic.onerror = () => pic.remove(); /* its colour is there without it */
      if (b.url === HERE) { a.setAttribute("aria-current", "page"); why.textContent = "You are here"; }
      a.addEventListener("click", (e) => { if (b.url === HERE) { e.preventDefault(); s.close(); } else if (a.ariaDisabled === "true") e.preventDefault(); });
      return { b, a, why };
    };
    let items = null;
    /* with no network, a box opens if its page was saved on an earlier visit (its service worker's); the radio's never is */
    async function reach() {
      const off = !navigator.onLine;
      msg.textContent = off ? "There is no network now." : "";
      for (const { b, a, why } of items || []) {
        if (b.url === HERE) continue;
        const no = off && !(globalThis.caches && await caches.match(a.href, { ignoreSearch: true }).catch(() => null));
        a.ariaDisabled = no ? "true" : null; why.textContent = no ? "Needs the network" : "";
      }
    }
    const get = (u) => fetch(u, { cache: "no-cache" }).then((r) => { if (!r.ok) throw new Error(r.status); return r.json(); });
    async function fill() {
      if (!items) try {
        const all = await get(LIST).catch((e) => { if (tag.saved) return get(tag.saved); throw e; });
        items = all.map(item);
        list.replaceChildren(...items.map(({ a }) => make("li", {}, a)));
      } catch (e) { msg.textContent = "The list did not load. Try again in a moment."; return; }
      await reach();
    }
    button.addEventListener("click", () => { s.open(); fill(); });
    for (const t of ["online", "offline"]) addEventListener(t, () => { if (d.open) fill(); });
  }
  if (!document.documentElement.classList.contains("embed")) menu();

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
