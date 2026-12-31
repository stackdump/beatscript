"use strict";
/* A box on another site (site/BOXES.md "On another site"). Loaded after shell.js and before the box's own script, on every box's page.
   Each page is served twice: as the box, and at /boxes/<name>/embed with class="embed" on its root, which any site may frame.
   Here is what the two do differently, the knobs an address may set, and the code to copy. Leaves one name behind: Embed. */
const Embed = (() => {
  const $ = (i) => document.getElementById(i);
  const on = document.documentElement.classList.contains("embed");
  const name = /^\/boxes\/([a-z]+)\//.exec(location.pathname)?.[1] || "radio"; /* the radio is at /radio too */
  const query = new URLSearchParams(location.search);
  const TYPE = "beatscript-box";
  let box = {}, seed = "", live = false;

  /* The knobs the address sets, each by its name on the box, in the units it reads out. Anything else is left out. */
  const knobs = [...document.querySelectorAll("#box [role=slider][data-knob]")];
  const num = (e, k) => Number(e.getAttribute("aria-value" + k));
  const touched = new Set(); /* turned by hand before the first song: the listener's now, not the address's */
  for (const g of knobs) for (const t of ["pointerdown", "keydown", "wheel"]) g.addEventListener(t, () => touched.add(g), { passive: true });
  function turn() {
    for (const g of knobs) {
      if (touched.has(g)) continue;
      const v = query.get(g.dataset.knob) || "", lo = num(g, "min"), hi = num(g, "max");
      if (/^\d{1,4}(\.\d{1,4})?$/.test(v)) box.knobs[g.id]((Math.min(hi, Math.max(lo, Number(v))) - lo) / (hi - lo));
    }
  }

  /* ---------- in a frame ---------- */
  const say = (m) => { if (parent !== window) parent.postMessage({ type: TYPE, ...m }, "*"); }; /* it holds nothing about the listener or the song */
  /* the full box, at what this one plays */
  const full = document.createElement("a");
  const state = () => {
    const q = new URLSearchParams();
    if (box.station) { const s = box.station(); q.set("s", s.text); q.set("n", s.n); }
    for (const g of knobs) q.set(g.dataset.knob, g.getAttribute("aria-valuenow"));
    return { q: q.toString().replace(/\+/g, "%20"), hash: seed ? "#" + seed : "" };
  };
  const address = () => { const s = state(); return `${location.origin}/boxes/${name}/${s.q ? "?" + s.q : ""}${s.hash}`; };
  if (on) {
    const s = query.get("seed") || "";
    if (/^[0-9a-z]{1,7}$/i.test(s)) try { history.replaceState(null, "", "#" + s.toLowerCase()); } catch (e) {} /* where the box reads its seed */
    /* the site's other pages refuse to be framed, so every link opens a tab of its own */
    full.id = "full"; full.className = "sh-full"; full.textContent = "Open the full box"; full.href = `/boxes/${name}/`;
    for (const t of ["pointerdown", "focus", "click"]) full.addEventListener(t, () => { full.href = address(); });
    document.body.append(full);
    for (const a of document.querySelectorAll("#panel a, #full")) { a.target = "_blank"; a.rel = "noopener"; }
    /* a wheel over a knob scrolls the page the box is on */
    addEventListener("wheel", (e) => e.stopPropagation(), { capture: true, passive: true });
    /* The page around us may ask for one thing, that the box stops, and only in these words. Any site may be that page. */
    addEventListener("message", (e) => {
      const d = e.data;
      if (e.source === parent && parent !== window && d && typeof d === "object" && d.type === TYPE && d.command === "stop" && box.stop) box.stop();
    });
  }

  /* ---------- the code to copy, in the full box's panel ---------- */
  const SANDBOX = "allow-scripts allow-same-origin allow-popups allow-popups-to-escape-sandbox";
  const esc = (s) => String(s).replace(/[&<>"\n]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "\n": "&#10;" })[c]);
  const attrs = (o) => Object.entries(o).filter(([, v]) => v !== "").map(([k, v]) => ` ${k}="${esc(v)}"`).join("");
  function code() {
    const o = location.origin, at = address(), title = name === "dnb" ? "DNB" : name[0].toUpperCase() + name.slice(1);
    const [, , w, h] = $("box").getAttribute("viewBox").split(" ").map(Number), W = 360, H = Math.round((W - 16) * h / w) + 44; /* as js/box.js boxSize */
    const st = box.station && box.station(), given = Object.fromEntries(knobs.map((g) => [g.dataset.knob, g.getAttribute("aria-valuenow")]));
    const q = [state().q, seed && "seed=" + seed].filter(Boolean).join("&");
    const alt = document.querySelector('meta[property="og:image:alt"]').content;
    return {
      tag: `<script type="module" src="${o}/js/box.js"></script>\n<beatscript-box${attrs({ name, seed, ...given, station: st ? st.text : "", n: st ? st.n : "" })}><a href="${o}/boxes/${name}/">${title} music box</a></beatscript-box>`,
      iframe: `<iframe${attrs({ src: `${o}/boxes/${name}/embed${q ? "?" + q : ""}`, width: W, height: H, title: `${title} music box, BeatScript`, sandbox: SANDBOX, loading: "lazy", referrerpolicy: "strict-origin-when-cross-origin", frameborder: 0 })}></iframe>`,
      picture: `<a href="${esc(at)}"><img${attrs({ src: `${o}/boxes/${name}/og.png`, width: 600, height: 315, alt })}></a>`,
    };
  }
  function offer() {
    const make = (tag, props, ...kids) => { const e = Object.assign(document.createElement(tag), props); e.append(...kids); return e; };
    const area = make("textarea", { id: "embed-code", readOnly: true, rows: 5, spellcheck: false });
    area.setAttribute("aria-label", "The code to copy");
    const kind = make("select", { id: "embed-kind" }, make("option", { value: "tag" }, "Tag"), make("option", { value: "iframe" }, "Iframe"), make("option", { value: "picture" }, "Picture with a link"));
    const copy = make("button", { type: "button", id: "embed-copy" }, "Copy embed code"), said = make("span", { id: "embed-said" });
    said.setAttribute("role", "status");
    const fill = () => { area.value = code()[kind.value]; said.textContent = ""; };
    kind.addEventListener("change", fill);
    copy.addEventListener("click", async () => {
      try { await navigator.clipboard.writeText(area.value); said.textContent = "Copied."; } catch (e) { area.focus(); area.select(); said.textContent = "Selected: copy it from here."; }
    });
    const more = make("details", { className: "sh-embed" }, make("summary", {}, "Put it on your site"),
      make("p", {}, "The box as it is now, its song and its knobs. Use the tag, the iframe where scripts are not allowed, or the picture where neither is."),
      make("p", {}, make("label", { htmlFor: "embed-kind" }, "As "), kind), area, make("p", {}, copy, " ", said), make("p", {}, make("a", { href: "/boxes/embed/" }, "How to embed a box")));
    more.addEventListener("toggle", () => { if (more.open) { fill(); more.scrollIntoView({ block: "nearest" }); } });
    document.addEventListener("box", () => { if (more.open) fill(); });
    /* the panel may be opened again after a knob was turned */
    $("help").addEventListener("click", () => { if (more.open) fill(); });
    $("panel").querySelector(".links").before(more);
  }

  /* shell.js says what the box does, each time it changes */
  let first = true, told = false; /* told: the page around us knows of this start */
  const start = () => { told = true; say({ event: "play" }); };
  document.addEventListener("box", (e) => {
    const was = live;
    live = e.detail.live;
    if (e.detail.seed) seed = e.detail.seed;
    /* a song brings a pace and a swing of its own; the first one keeps the address's, put back when the box is done loading it */
    if (live && first) { first = false; if (box.knobs) queueMicrotask(turn); }
    if (on && live && !told) start();
    if (was && !live) told = false;
  });

  return {
    on,
    /* The box's script is ready. knobs: id -> a function that takes 0 to 1. stop: silence. station: the radio's {text, n}. */
    /* For a box that sounds some time after its press (the radio): the page is told at the press, so the others stop then. */
    pressed() { if (on) start(); },
    ready(b) { box = b; if (b.knobs) turn(); if (!on) offer(); },
  };
})();
globalThis.BeatScriptBox.Embed = Embed;
