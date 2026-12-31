"use strict";
/* The shelf: one card for each box in boxes.json, in its order. A card's picture is the box's own share card, og.png; until it is
   here (or if it never comes) the card says the box's name and line in its colour. */
const shelf = document.getElementById("shelf"), msg = document.getElementById("msg");
const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text !== undefined) e.textContent = text; return e; };
/* Black or white words, whichever is easier to read on this colour. */
const ink = (h) => { const [r, g, b] = [1, 3, 5].map((i) => (parseInt(h.slice(i, i + 2), 16) / 255) ** 2.2); return .2126 * r + .7152 * g + .0722 * b > .2 ? "#1b1720" : "#fbf6ea"; };
function add(b) {
  const li = el("li"), a = el("a", "box"), card = el("span", "card"), words = el("span", "words"), pic = el("img", "pic new");
  li.style.setProperty("--back", b.colour); li.style.setProperty("--text", ink(b.colour));
  words.append(el("span", "name", b.name), " ", el("span", "desc", b.description));
  a.href = b.url; card.append(words); a.append(card); li.append(a); shelf.append(li);
  pic.alt = b.name + ". " + b.description; pic.width = 1200; pic.height = 630;
  /* decoded before it is put on the shelf, so it never shows as an empty card first */
  pic.src = b.url + "og.png";
  pic.decode().then(() => { card.append(pic); card.classList.add("has-pic"); }, () => {});
}
fetch("/boxes/boxes.json", { cache: "no-cache" }).then((r) => { if (!r.ok) throw new Error(r.status); return r.json(); })
  .then((list) => list.forEach(add), () => { msg.textContent = "The shelf did not load. Try again in a moment."; });
if ("serviceWorker" in navigator && isSecureContext) navigator.serviceWorker.register("/boxes/sw.js", { updateViaCache: "none" }).catch(() => {});
