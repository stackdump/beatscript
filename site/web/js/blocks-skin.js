// How each Blocks theme paints the workspace's display list (docs/blocks.md) onto a canvas 2D context. blocks.js owns the
// state and the landing animation (blocks-theme.js); this file only draws what it is handed, op by op, and never changes a
// position, a size or a hit area: the layout is the crate's, so every theme lays out alike and the CID is the same.
//
// Cost: no shadowBlur on the hot path (a glow is a wide low-alpha stroke under a crisp one), a clip only on pieces big enough
// to show a bevel, and Path2D parsing is cached by the path string. That is what keeps a phone at its frame rate.

import { mix, lightness, neon, usePixel, pixelRects, rgba } from './blocks-theme.js';

const cache = new Map();
const pixCache = new Map();
/** The Path2D of an op's path data, parsed once (the strings repeat frame to frame; only the camera's transform changes). */
export function path2d(d) {
  let p = cache.get(d);
  if (!p) {
    if (cache.size > 6000) cache.clear();
    p = new Path2D(d);
    cache.set(d, p);
  }
  return p;
}

const SANS = 'system-ui, -apple-system, Segoe UI, Roboto, sans-serif';
const MONO = 'ui-monospace, SFMono-Regular, Menlo, Consolas, monospace';

const PANEL = { a: '#26346aee', b: '#08081aee', c: '#121a34ee' };

/** A piece the bevel and depth are drawn on: a statement or a container, not a field pill or a grid cell. */
const big = (op) => !!op.bbox && op.bbox.h >= 24 && op.bbox.w >= 40;

/**
 * One path op. `s`: {flash (0..1 white overlay), tint, beat (0..1), lift (0..1), phone}. The fill and the stroke are as the
 * workspace gave them in classic; the other themes restyle around them (the colour roles stay: lime variables, the dark
 * label tab, the category colours).
 */
export function skinPath(c, th, op, s) {
  const p = path2d(op.d);
  const fill = op.fill;
  const sw = op.stroke_width ?? op.width ?? 1;
  if (op.category === 'raw' && th !== 'classic' && op.bbox && op.bbox.h > 200) {
    // the palette's panel: the page's light panel does not belong on a dark stage
    c.fillStyle = PANEL[th];
    c.fill(p);
    c.strokeStyle = th === 'b' ? 'rgba(0,240,255,0.35)' : 'rgba(255,255,255,0.12)';
    c.lineWidth = 1.5;
    c.stroke(p);
    return;
  }
  const fc = rgba(fill);
  // a solid piece colour is themed; a translucent one (the label tab) and an ink glyph (a fold triangle) are drawn as they came
  const icon = sw === 0 && fill && op.stroke === fill;
  const hasFill = !!fc && fc[3] > 0.95 && !icon;
  if (icon && th === 'b') {
    c.fillStyle = lightness(fill) < 0.4 ? ((s.fillOf && s.fillOf.get(op.piece_id) && neon(s.fillOf.get(op.piece_id))) || '#e8ecff') : fill;
    c.fill(p);
  } else if (th === 'a' && hasFill) {
    const b = big(op);
    const depth = b ? 4 : 2;
    c.save();
    c.translate(0, depth);
    c.fillStyle = mix(fill, '#000000', 0.42);
    c.fill(p);
    c.restore();
    c.fillStyle = fill;
    c.fill(p);
    if (b) {
      c.save();
      c.clip(p);
      c.translate(0, 2);
      c.strokeStyle = 'rgba(255,255,255,0.42)';
      c.lineWidth = 3;
      c.stroke(p);
      c.translate(0, -4);
      c.strokeStyle = 'rgba(0,0,0,0.24)';
      c.stroke(p);
      c.restore();
    }
    c.strokeStyle = mix(fill, '#000000', 0.5);
    c.lineWidth = b ? 2 : 1.5;
    c.stroke(p);
  } else if (th === 'b' && hasFill) {
    const edge = neon(fill);
    c.fillStyle = mix(fill, '#05050c', 0.74);
    c.fill(p);
    c.strokeStyle = edge;
    if (!s.phone) { // the under-glow is a second stroke of every piece: not on a phone
      c.globalAlpha *= 0.14 + 0.2 * (s.beat || 0);
      c.lineWidth = 5;
      c.stroke(p);
      c.globalAlpha = op.alpha != null ? op.alpha : 1;
    }
    c.lineWidth = 1.6;
    c.stroke(p);
  } else if (th === 'c' && hasFill) {
    const lift = s.lift || 0;
    if (big(op)) {
      c.save();
      c.translate(0, 2 + 3 * lift);
      c.fillStyle = `rgba(0,0,0,${0.22 + 0.12 * lift})`;
      c.fill(p);
      c.restore();
    }
    c.fillStyle = lift > 0.05 ? mix(fill, '#ffffff', 0.1 * lift) : fill;
    c.fill(p);
    if (big(op)) {
      // a soft sheen: lighter at the top, a touch darker at the foot
      const bb = op.bbox;
      const g = c.createLinearGradient(0, bb.y, 0, bb.y + bb.h);
      g.addColorStop(0, 'rgba(255,255,255,0.2)');
      g.addColorStop(0.55, 'rgba(255,255,255,0)');
      g.addColorStop(1, 'rgba(0,0,0,0.14)');
      c.save();
      c.clip(p);
      c.fillStyle = g;
      c.fillRect(bb.x - 1, bb.y - 1, bb.w + 2, bb.h + 2);
      c.restore();
    }
    c.strokeStyle = mix(fill, '#ffffff', 0.28);
    c.lineWidth = 1.2;
    c.stroke(p);
  } else {
    if (op.shadow) { c.shadowColor = 'rgba(0,0,0,0.45)'; c.shadowBlur = 12; c.shadowOffsetY = 4; }
    if (fill) { c.fillStyle = fill; c.fill(p); }
    c.shadowColor = 'transparent';
    if (op.stroke && sw > 0) { c.strokeStyle = op.stroke; c.lineWidth = sw; c.stroke(p); }
  }
  if (s.flash > 0.01) {
    c.globalAlpha = (op.alpha != null ? op.alpha : 1) * Math.min(1, s.flash);
    c.fillStyle = s.tint || '#ffffff';
    c.fill(p);
  }
}

/** One text op. B writes labels in pixel letters where they are big enough to read (blocks-theme.js usePixel) and lights dark ink. */
export function skinText(c, th, op, s) {
  const size = op.size || 12;
  let color = op.color || '#fff';
  const fam = op.mono ? MONO : SANS;
  if (th === 'b') {
    const fill = s.fillOf && s.fillOf.get(op.piece_id);
    if (fill && lightness(color) < 0.55) color = lightness(fill) > 0.9 ? '#f2f5ff' : neon(fill);
    else if (!fill && lightness(color) < 0.45) color = '#dfe6ff'; // ink on a piece whose path carries no id (the header comment): dark ink would vanish on the dark stage
  }
  c.fillStyle = color;
  c.textAlign = op.align || 'left';
  c.textBaseline = op.baseline || 'alphabetic';
  if (th === 'b' && !op.italic) {
    const m = c.getTransform();
    const scale = Math.hypot(m.a, m.b);
    if (usePixel(op.text, size, scale)) {
      c.font = `${op.bold ? 700 : 400} ${size}px ${fam}`;
      const w = c.measureText(op.text).width;
      const x0 = c.textAlign === 'center' ? op.x - w / 2 : c.textAlign === 'right' ? op.x - w : op.x;
      const key = `${op.text}|${Math.round(w * 10)}|${size}`;
      let rects = pixCache.get(key);
      if (!rects) { if (pixCache.size > 3000) pixCache.clear(); rects = pixelRects(op.text, 0, 0, w, size); pixCache.set(key, rects); }
      c.beginPath();
      for (const r of rects) c.rect(x0 + r.x, op.y + r.y, r.w, r.h);
      c.fill();
      return;
    }
  }
  const wt = op.bold ? 700 : op.weight || 400; // the crate's text widths are for these weights: a heavier one would run into its field
  c.font = `${op.italic ? 'italic ' : ''}${wt} ${size}px ${fam}`;
  if (th === 'a' && lightness(color) > 0.7 && size >= 11) {
    c.fillStyle = 'rgba(0,0,0,0.28)';
    c.fillText(op.text, op.x, op.y + 1, op.max_width || undefined);
    c.fillStyle = color;
  }
  if (op.max_width) c.fillText(op.text, op.x, op.y, op.max_width); else c.fillText(op.text, op.x, op.y);
}

/** A grid cell. The classic cell is the workspace's contract (a rounded rectangle, radius 3); the themes round and light it differently. */
export function skinCell(c, th, op, s, label) {
  const r = th === 'c' ? Math.min(op.w, op.h) / 2.6 : Math.min(th === 'a' ? 4 : th === 'b' ? 1 : 3, op.w / 4);
  c.beginPath();
  c.roundRect ? c.roundRect(op.x, op.y, op.w, op.h, r) : c.rect(op.x, op.y, op.w, op.h);
  const on = !!op.on;
  if (th === 'b') c.fillStyle = on ? mix(op.color || '#ffd23f', '#05050c', 0.2) : op.beat ? 'rgba(0,240,255,0.1)' : 'rgba(0,240,255,0.05)';
  else c.fillStyle = on ? (op.color || '#ffd23f') : (op.beat ? 'rgba(0,0,0,0.32)' : 'rgba(0,0,0,0.22)');
  c.fill();
  if (th === 'a' && on) {
    c.save();
    c.clip();
    c.translate(0, 1.5);
    c.strokeStyle = 'rgba(255,255,255,0.45)';
    c.lineWidth = 2.5;
    c.stroke();
    c.restore();
  }
  if (th === 'b') {
    c.strokeStyle = on ? neon(op.color || '#ffd23f') : 'rgba(0,240,255,0.22)';
    c.lineWidth = on ? 1.4 : 1;
    c.stroke();
  } else if (op.accent) { c.strokeStyle = '#fff'; c.lineWidth = 1.5; c.stroke(); }
  if (label) {
    c.fillStyle = th === 'b' ? '#05050c' : '#10162a';
    c.font = `700 ${label.size}px ${MONO}`;
    c.textAlign = 'center'; c.textBaseline = 'middle';
    c.fillText(label.text, op.x + op.w / 2, op.y + op.h / 2, op.w - 1);
  }
  if (s.flash > 0.01) { c.globalAlpha = Math.min(1, s.flash); c.fillStyle = '#ffffff'; c.fill(); c.globalAlpha = 1; }
  if (op.playing) {
    if (!on) { c.fillStyle = 'rgba(255,255,255,0.18)'; c.fill(); }
    c.strokeStyle = '#ffffff';
    if (th === 'b') { c.globalAlpha = 0.3; c.lineWidth = 5; c.stroke(); c.globalAlpha = 1; c.lineWidth = 1.8; } else c.lineWidth = 2.5;
    c.stroke();
  }
}

/** A highlight: the sounding line and the playing section are the ones a theme makes more of (combo grows C's). */
export function skinHighlight(c, th, op, s) {
  const k = op.kind;
  const col = op.color || '#ffd23f';
  if (op.d && (k === 'sounding' || k === 'active') && th !== 'classic') {
    const p = path2d(op.d);
    const hot = th === 'c' ? 1 + Math.min(1, (s.combo || 0) / 8) : 1;
    c.strokeStyle = col;
    c.globalAlpha = (th === 'b' ? 0.22 + 0.2 * (s.beat || 0) : 0.22) * hot;
    c.lineWidth = th === 'a' ? 7 : 6;
    c.stroke(p);
    c.globalAlpha = 1;
    c.lineWidth = th === 'a' ? 4 : 3;
    c.stroke(p);
    return;
  }
  c.strokeStyle = col;
  c.lineWidth = 3;
  if (k === 'error' || k === 'warning') c.setLineDash([5, 3]);
  if (op.d) c.stroke(path2d(op.d));
  else if (op.rect) {
    if (k === 'snap') { c.fillStyle = col; c.fillRect(op.rect.x, op.rect.y, op.rect.w, op.rect.h); } else c.strokeRect(op.rect.x, op.rect.y, op.rect.w, op.rect.h);
  }
}

/** The stage under the pieces: classic's dots, a baseplate's studs (A), a neon grid (B), soft dots (C). World units, camera in `cam`. */
export function skinDots(c, th, cam, cssW, cssH) {
  const g = 24;
  const x0 = Math.floor(cam.x / g) * g;
  const y0 = Math.floor(cam.y / g) * g;
  const x1 = cam.x + cssW / cam.zoom;
  const y1 = cam.y + cssH / cam.zoom;
  if ((x1 - x0) / g * ((y1 - y0) / g) > 6000) return;
  if (th === 'b') {
    c.strokeStyle = 'rgba(0,240,255,0.07)';
    c.lineWidth = 1 / Math.max(0.5, cam.zoom);
    c.beginPath();
    for (let x = x0; x < x1; x += g) { c.moveTo(x, y0); c.lineTo(x, y1); }
    for (let y = y0; y < y1; y += g) { c.moveTo(x0, y); c.lineTo(x1, y); }
    c.stroke();
    return;
  }
  if (th === 'a') {
    c.fillStyle = 'rgba(255,255,255,0.07)';
    c.beginPath();
    for (let x = x0; x < x1; x += g) for (let y = y0; y < y1; y += g) { c.moveTo(x + 4, y); c.arc(x, y, 4, 0, Math.PI * 2); }
    c.fill();
    c.fillStyle = 'rgba(255,255,255,0.09)';
    c.beginPath();
    for (let x = x0; x < x1; x += g) for (let y = y0; y < y1; y += g) { c.moveTo(x - 0.5 + 1.4, y - 1.5); c.arc(x - 1.5, y - 1.5, 1.4, 0, Math.PI * 2); }
    c.fill();
    return;
  }
  c.fillStyle = th === 'c' ? 'rgba(255,255,255,0.045)' : 'rgba(255,255,255,0.06)';
  for (let x = x0; x < x1; x += g) for (let y = y0; y < y1; y += g) c.fillRect(x, y, 1.5, 1.5);
}

/**
 * The arcade's score HUD in screen space (B): BAR and SECTION in pixel letters on a dark plate, and the combo. `px` is the
 * pixel size (2 on a desktop, 1.5 on a phone).
 */
export function drawHud(c, hud, px, x = 10, y = 10, fromRight = false) {
  const line = (text, yy, color) => {
    const rects = pixelRects(text, x + 8, yy + 7 * px, text.length * 6 * px, 7 / 0.74 * px);
    c.fillStyle = color;
    c.beginPath();
    for (const r of rects) c.rect(r.x, r.y, r.w, r.h);
    c.fill();
  };
  const lines = [[`BAR ${String(hud.bar || 0).padStart(3, '0')}`, '#00f0ff']];
  if (hud.section) lines.push([`SECT ${hud.section.slice(0, 10).toUpperCase()}`, '#c6ff00']);
  if (hud.combo >= 2) lines.push([`COMBO X${hud.combo}`, '#ff2bd6']);
  const w = Math.max(...lines.map((l) => l[0].length)) * 6 * px + 16;
  const h = lines.length * 10 * px + 6;
  if (fromRight) x -= w; // x is the right edge: the plate sits left of the zoom buttons
  const lineX = x;
  c.fillStyle = 'rgba(5,5,12,0.82)';
  c.fillRect(x, y, w, h);
  c.strokeStyle = 'rgba(0,240,255,0.55)';
  c.lineWidth = 1.5;
  c.strokeRect(x + 0.5, y + 0.5, w - 1, h - 1);
  lines.forEach(([t, col], i) => line(t, y + 5 + i * 10 * px, col));
}

/** The combo chip (C, screen space): a rounded pill at the bottom centre that warms as the count rises. */
export function drawCombo(c, n, cssW, cssH, phone) {
  if (n < 3) return;
  const label = `×${n}`;
  c.save();
  c.font = `700 ${phone ? 16 : 14}px ${SANS}`;
  const w = c.measureText(label).width + 26;
  const h = phone ? 30 : 26;
  const x = cssW / 2 - w / 2;
  const y = cssH - (phone ? 150 : 70);
  const heat = Math.min(1, n / 12);
  c.fillStyle = mix('#5b6cff', '#ff7a59', heat);
  c.globalAlpha = 0.92;
  c.beginPath();
  c.roundRect ? c.roundRect(x, y, w, h, h / 2) : c.rect(x, y, w, h);
  c.fill();
  c.globalAlpha = 1;
  c.fillStyle = '#fff';
  c.textAlign = 'center';
  c.textBaseline = 'middle';
  c.fillText(label, cssW / 2, y + h / 2 + 1);
  c.restore();
}
