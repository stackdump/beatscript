/* tv.js: what is on the screen. A frame is a pure function, so the rule against flashing can be tested without a browser:
   a frame never comes sooner than GAP after the last, and each block may change in every second frame only, so no place on the
   screen can go through more than about one flash a second. Art CC0; the test-bar blocks around the edge are the box's own. */
(root => { "use strict";
const W = 28, H = 18, S = 20, X = 170, Y = 238, GAP = .36, BARS = ["#f4f1ea", "#ffd60a", "#19c7d1", "#2fd07a", "#e2207e", "#ff4b3e", "#465cbe"], GREY = ["#f4f1ea", "#b9b2a3", "#8d887e", "#5b5852"];
const hash = (a, b, c = 0) => { let t = Math.imul(a + 1, 374761393) + Math.imul(b + 1, 668265263) + Math.imul(c + 1, 1274126177) | 0; t = Math.imul(t ^ t >>> 13, 1274126177); return ((t ^ t >>> 16) >>> 0) / 4294967296; };
/* the blocks thin out towards the middle, where the face is */
const cells = []; for (let i = 0; i < W; i++) for (let j = 0; j < H; j++) { const e = Math.hypot((X + i * S + 10 - 450) / 235, (Y + j * S + 10 - 400) / 150), p = Math.max(0, Math.min(.86, (e - .86) * 2.1)); if (p > .02) cells.push({ i, j, p, x: X + i * S, y: Y + j * S, turn: hash(i, j, 5) < .5 ? 0 : 1 }); }
/* frame n: for each cell a colour, or "" for nothing. mode: snow or bars; lively: 0..1, how much is going on in the music */
const cell = (c, n, mode, lively) => { const m = n + c.turn >> 1, h = hash(c.i * 31 + c.j, m, mode === "snow" ? 1 : 2); if (h > c.p * (mode === "snow" ? 1 : .55 + .6 * lively)) return ""; return mode === "snow" ? GREY[hash(c.i, c.j, m) * 4 | 0] : BARS[Math.floor((c.i + (m >> 1)) % W * 7 / W)]; };
const TV = { W, H, S, GAP, BARS, cells, cell };
if (typeof module === "object" && module.exports) module.exports = TV; else root.TV = TV;
})(typeof globalThis === "object" ? globalThis : this);
