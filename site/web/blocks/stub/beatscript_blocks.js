// A STAND-IN for the beatscript_blocks wasm package (crates/beatscript-blocks, docs/blocks.md on feat/blocks-core), so
// the web host (js/blocks.js) can be built and tested before the crate lands. It has the package's surface (an `init`
// default export and a `Workspace` class whose methods answer JSON strings) and only as much logic as the host's tests
// need: one piece per line, a deck's parts as pieces with a 16-step grid when the part's pattern is sixteen x/~ steps,
// drag to reorder with grammar-typed slots (a part goes in a deck, a statement between statements), a tap on a step,
// a field edit, undo/redo, diagnostics by line. The real crate replaces every line of this; the host does not change.
// Only the host's loader (blocks.js) picks it: when site/web/blocks/pkg/ is not built, or with ?blocks=stub.

const STEP = 20;
const CELL = 17;
const ROW = 34;
const PART_H = 50;
const HEAD = 34;
const ARM = 14;
const INSET = 18;
const COLORS = {
  header: '#5c6a7e', comment: '#4b5563', song: '#d9902f', deck: '#3d7fe0', part: '#8a5cf0', define: '#3fa863',
  section: '#d0558c', arrange: '#cf6b33', master: '#16a3a3', raw: '#6b7280',
};

const isStep = (t) => t === 'x' || t === '~' || t === 'x!';

function kindOf(line) {
  const t = line.trim();
  if (t.startsWith('#!')) return 'header';
  if (t.startsWith('#') || t === '') return 'comment';
  if (/^deck [A-Z]:/.test(t)) return 'deck';
  if (/^(tempo|key|swing|end)\b/.test(t)) return 'song';
  if (/^(let|def)\b/.test(t)) return 'define';
  if (/^section\b/.test(t)) return 'section';
  if (/^arrange\b/.test(t)) return 'arrange';
  if (/^master:/.test(t)) return 'master';
  return 'raw';
}

function parsePart(src) {
  const toks = src.trim().split(/\s+/);
  const role = toks[0] || '';
  const rest = toks.slice(1);
  const grid = rest.length >= 16 && rest.slice(0, 16).every(isStep) ? rest.slice(0, 16) : null;
  return { role, grid, params: grid ? rest.slice(16) : rest, src: src.trim() };
}

function partText(p) {
  return p.grid ? [p.role, ...p.grid, ...p.params].join(' ') : p.src;
}

/** A line: a top-level statement; a deck line also has parts. Blocks spanning several lines (def { }) stay one raw piece per line here. */
function parseLine(text) {
  const kind = kindOf(text);
  if (kind !== 'deck' || /[{}]/.test(text)) return { kind: kind === 'deck' ? 'raw' : kind, text };
  const m = /^(\s*deck [A-Z]:)\s*(.*)$/.exec(text);
  const parts = m[2].split(' | ').map(parsePart);
  return { kind, head: m[1].trim(), indent: /^\s*/.exec(text)[0], parts };
}

function lineText(s) {
  return s.kind === 'deck' ? `${s.indent}${s.head} ${s.parts.map(partText).join(' | ')}` : s.text;
}

function width(text) {
  return Math.max(220, Math.min(900, 24 + text.length * 7.4));
}

/** A statement piece's outline: rounded corners, a notch in the top edge and a tab under the bottom one. */
function stmtPath(x, y, w, h) {
  const r = 6;
  return `M${x + r},${y} H${x + 14} l5,5 h14 l5,-5 H${x + w - r} q${r},0 ${r},${r} V${y + h - r} q0,${r} -${r},${r} H${x + 38} l-5,5 h-14 l-5,-5 H${x + r} q-${r},0 -${r},-${r} V${y + r} q0,-${r} ${r},-${r} Z`;
}

/** A deck: a C whose mouth holds its parts. */
function deckPath(x, y, w, h, mouth) {
  const r = 6;
  const ix = x + INSET;
  const my = y + HEAD;
  const by = my + mouth;
  return `M${x + r},${y} H${x + 14} l5,5 h14 l5,-5 H${x + w - r} q${r},0 ${r},${r} V${my - r} q0,${r} -${r},${r} H${ix + 38} l-5,5 h-14 l-5,-5 H${ix + r} q-${r},0 -${r},${r} V${by - r} q0,${r} ${r},${r} H${x + w - r} q${r},0 ${r},${r} V${y + h - r} q0,${r} -${r},${r} H${x + 38} l-5,5 h-14 l-5,-5 H${x + r} q-${r},0 -${r},-${r} V${y + r} q0,-${r} ${r},-${r} Z`;
}

const clone = (v) => JSON.parse(JSON.stringify(v));

export class Workspace {
  constructor(text) {
    this.trailing = text.endsWith('\n');
    const body = this.trailing ? text.slice(0, -1) : text;
    this.stmts = body.split('\n').map(parseLine);
    this.undoStack = [];
    this.redoStack = [];
    this.diags = new Map();
    this.press = null;
    this.drag = null;
    this.flash = null;
    this._place();
  }

  /** `Workspace.from_text(text)`: the wasm throws a {diagnostics} on text it cannot read; the stub reads any text. */
  static from_text(text) {
    if (typeof text !== 'string') throw JSON.stringify({ items: [{ line: 1, col: 1, message: 'no text', severity: 'error', piece_id: null }] });
    return new Workspace(text);
  }

  to_text() {
    return this.stmts.map(lineText).join('\n') + (this.trailing ? '\n' : '');
  }

  /** The stub cannot hash: the host takes the CID from the page's own check. */
  cid() {
    return null;
  }

  free() {}

  // ---- layout ----------------------------------------------------------------------------------------------------

  _place() {
    let y = 0;
    this.boxes = [];
    this.stmts.forEach((s, i) => {
      if (s.kind === 'deck') {
        const mouth = Math.max(PART_H, s.parts.length * PART_H);
        const w = Math.max(width(s.head) , ...s.parts.map((p) => INSET + Math.max(16 * STEP + 70, width(`${p.role} ${p.params.join(' ')}`) + (p.grid ? 16 * STEP : 0) - 40) + 16));
        const box = { id: i * 100, i, kind: 'deck', x: 0, y, w, h: HEAD + mouth + ARM, mouth, parts: [] };
        s.parts.forEach((p, j) => {
          const py = y + HEAD + j * PART_H;
          box.parts.push({ id: i * 100 + j + 1, i, j, kind: 'part', x: INSET, y: py, w: w - INSET - 8, h: PART_H - 4 });
        });
        this.boxes.push(box);
        y += box.h + 6;
      } else {
        const t = s.text;
        const h = ROW;
        this.boxes.push({ id: i * 100, i, kind: s.kind, x: 0, y, w: width(t), h });
        y += h + 6;
      }
    });
    this.height = y;
  }

  _cells(pb) {
    const s = this.stmts[pb.i].parts[pb.j];
    if (!s.grid) return [];
    const x0 = pb.x + 12;
    const y0 = pb.y + 24;
    return s.grid.map((t, k) => ({ k, x: x0 + k * STEP + Math.floor(k / 4) * 4, y: y0, w: CELL, h: CELL, on: t !== '~', accent: t === 'x!' }));
  }

  layout(viewportJson) {
    const ops = [];
    const drawPart = (pb, dx = 0, dy = 0, alpha = 1) => {
      const p = this.stmts[pb.i].parts[pb.j];
      const x = pb.x + dx;
      const y = pb.y + dy;
      ops.push({ op: 'path', d: stmtPath(x, y, pb.w, pb.h), fill: COLORS.part, stroke: '#00000040', stroke_width: 1, piece_id: pb.id, category: 'part', bbox: { x, y, w: pb.w, h: pb.h }, alpha });
      ops.push({ op: 'text', x: x + 12, y: y + 15, text: p.role, size: 12, color: '#ffffff', bold: true, piece_id: pb.id });
      if (p.params.length) ops.push({ op: 'text', x: x + 12 + Math.max(50, p.role.length * 8 + 12), y: y + 15, text: p.grid ? p.params.join(' ') : p.params.join(' '), size: 11, color: '#ece6ff', piece_id: pb.id });
      for (const c of this._cells(pb)) ops.push({ op: 'cell', x: c.x + dx, y: c.y + dy, w: c.w, h: c.h, on: c.on, accent: c.accent, beat: c.k % 4 === 0, color: '#ffd23f', piece_id: pb.id, step: c.k });
    };
    for (const b of this.boxes) {
      const s = this.stmts[b.i];
      const dragging = this.drag && this.drag.id === b.id && this.drag.moved;
      const alpha = dragging ? 0.35 : 1;
      if (b.kind === 'deck') {
        ops.push({ op: 'path', d: deckPath(b.x, b.y, b.w, b.h, b.mouth), fill: COLORS.deck, stroke: '#00000040', stroke_width: 1, piece_id: b.id, category: 'deck', bbox: { x: b.x, y: b.y, w: b.w, h: b.h }, alpha });
        ops.push({ op: 'text', x: b.x + 12, y: b.y + 21, text: s.head, size: 13, color: '#ffffff', bold: true, piece_id: b.id });
        for (const pb of b.parts) {
          const pd = this.drag && this.drag.id === pb.id && this.drag.moved;
          if (pd) ops.push({ op: 'path', d: stmtPath(pb.x, pb.y, pb.w, pb.h), fill: COLORS.part, stroke: '#00000040', stroke_width: 1, piece_id: pb.id, alpha: 0.3 });
          else drawPart(pb);
        }
      } else {
        const color = COLORS[b.kind] || COLORS.raw;
        ops.push({ op: 'path', d: stmtPath(b.x, b.y, b.w, b.h), fill: color, stroke: '#00000040', stroke_width: 1, piece_id: b.id, category: b.kind, bbox: { x: b.x, y: b.y, w: b.w, h: b.h }, alpha });
        ops.push({ op: 'text', x: b.x + 12, y: b.y + 21, text: s.text || ' ', size: 12, color: '#ffffff', bold: !(b.kind === 'comment' || b.kind === 'header'), mono: true, piece_id: b.id });
      }
      const d = this.diags.get(b.i);
      if (d) {
        ops.push({ op: 'highlight', kind: 'error', d: stmtPath(b.x - 2, b.y - 2, b.w + 4, b.h + 4), color: '#ff5d5dff', piece_id: b.id });
        ops.push({ op: 'text', x: b.x + b.w + 10, y: b.y + 21, text: `⚠ ${d.message}`, size: 12, color: '#ff8a8a', piece_id: b.id });
      }
    }
    if (this.drag && this.drag.moved) {
      const t = this._target();
      if (t && t.ok) ops.push({ op: 'highlight', kind: 'snap', d: `M${t.x},${t.y} L${t.x + t.w},${t.y}`, color: '#ffffffff', piece_id: this.drag.id });
      const src = this._find(this.drag.id);
      if (src.kind === 'part') drawPart(src, this.drag.dx, this.drag.dy, 0.92);
      else {
        const s = this.stmts[src.i];
        ops.push({ op: 'path', d: src.kind === 'deck' ? deckPath(src.x + this.drag.dx, src.y + this.drag.dy, src.w, src.h, src.mouth) : stmtPath(src.x + this.drag.dx, src.y + this.drag.dy, src.w, src.h), fill: COLORS[src.kind] || COLORS.raw, stroke: '#00000060', stroke_width: 1, piece_id: src.id, alpha: 0.92, shadow: true });
        ops.push({ op: 'text', x: src.x + this.drag.dx + 12, y: src.y + this.drag.dy + 21, text: s.kind === 'deck' ? s.head : s.text, size: 12, color: '#ffffff', bold: true, mono: true, piece_id: src.id });
      }
    }
    if (this.flash) ops.push({ op: 'highlight', kind: 'selected', d: `M${this.flash.x},${this.flash.y} h${this.flash.w} v${this.flash.h} h-${this.flash.w} Z`, color: '#ffd23fff', piece_id: 0 });
    void viewportJson;
    return JSON.stringify({ ops, bounds: { x: 0, y: 0, w: Math.max(...this.boxes.map((b) => b.w), 300), h: this.height } });
  }

  // ---- input -----------------------------------------------------------------------------------------------------

  _find(id) {
    for (const b of this.boxes) {
      if (b.id === id) return b;
      for (const p of b.parts || []) if (p.id === id) return p;
    }
    return null;
  }

  _hit(x, y) {
    for (const b of this.boxes) {
      for (const p of b.parts || []) {
        if (x >= p.x && x <= p.x + p.w && y >= p.y && y <= p.y + p.h) {
          for (const c of this._cells(p)) if (x >= c.x && x <= c.x + c.w && y >= c.y && y <= c.y + c.h) return { piece: p, cell: c.k };
          return { piece: p };
        }
      }
      if (x >= b.x && x <= b.x + b.w && y >= b.y && y <= b.y + b.h) return { piece: b };
    }
    return null;
  }

  /** The slots a piece can go in: statements between statements, a part between a deck's parts. ok: the grammar allows it. */
  _target() {
    const src = this._find(this.drag.id);
    const x = this.drag.px;
    const y = this.drag.py;
    const slots = [];
    this.boxes.forEach((b, k) => slots.push({ kind: 'stmt', at: k, x: 0, y: b.y - 3, w: b.w }));
    const last = this.boxes[this.boxes.length - 1];
    slots.push({ kind: 'stmt', at: this.boxes.length, x: 0, y: last ? last.y + last.h + 3 : 0, w: 300 });
    for (const b of this.boxes) {
      if (b.kind !== 'deck') continue;
      b.parts.forEach((p, j) => slots.push({ kind: 'part', deck: b.i, at: j, x: p.x, y: p.y - 2, w: p.w }));
      const lp = b.parts[b.parts.length - 1];
      slots.push({ kind: 'part', deck: b.i, at: b.parts.length, x: INSET, y: lp ? lp.y + lp.h + 2 : b.y + HEAD, w: b.w - INSET });
    }
    let best = null;
    for (const s of slots) {
      const dist = Math.abs(s.y - y) + (x < s.x - 30 || x > s.x + s.w ? 400 : 0) + (s.kind === 'part' ? 0 : Math.abs(x - s.x) * 0.05);
      if (dist < 28 && (!best || dist < best.dist)) best = { ...s, dist };
    }
    if (!best) return null;
    const want = src.kind === 'part' ? 'part' : 'stmt';
    return { ...best, ok: best.kind === want };
  }

  _snapshot() {
    this.undoStack.push(clone(this.stmts));
    if (this.undoStack.length > 200) this.undoStack.shift();
    this.redoStack = [];
  }

  pointer(eventJson) {
    const e = typeof eventJson === 'string' ? JSON.parse(eventJson) : eventJson;
    const fx = { redraw: false, text_changed: false, hit: true, edit: null, error: null, snap_rejected: false, cursor: 'default' };
    if (e.kind === 'down') {
      const hit = this._hit(e.x, e.y);
      this.flash = null;
      if (!hit) { fx.hit = false; return JSON.stringify(fx); }
      this.press = { ...hit, x: e.x, y: e.y };
      this.drag = hit.cell == null ? { id: hit.piece.id, x0: e.x, y0: e.y, px: e.x, py: e.y, dx: 0, dy: 0, moved: false } : null;
      fx.cursor = hit.cell == null ? 'grabbing' : 'pointer';
      return JSON.stringify(fx);
    }
    if (e.kind === 'move') {
      if (!this.press) {
        const hit = this._hit(e.x, e.y);
        fx.cursor = !hit ? 'default' : hit.cell != null ? 'pointer' : 'grab';
        fx.hit = !!hit;
        return JSON.stringify(fx);
      }
      if (this.drag) {
        this.drag.dx = e.x - this.drag.x0;
        this.drag.dy = e.y - this.drag.y0;
        this.drag.px = e.x;
        this.drag.py = e.y;
        if (!this.drag.moved && Math.hypot(this.drag.dx, this.drag.dy) > 5) this.drag.moved = true;
        fx.redraw = this.drag.moved;
        fx.cursor = 'grabbing';
      }
      return JSON.stringify(fx);
    }
    if (e.kind === 'cancel') {
      this.press = null;
      this.drag = null;
      fx.redraw = true;
      return JSON.stringify(fx);
    }
    // up
    const press = this.press;
    const drag = this.drag;
    this.press = null;
    this.drag = null;
    fx.redraw = true;
    if (!press) { fx.hit = false; return JSON.stringify(fx); }
    if (drag && drag.moved) {
      this.drag = drag;
      const t = this._target();
      this.drag = null;
      if (!t) return JSON.stringify(fx);
      if (!t.ok) { fx.snap_rejected = true; fx.error = 'That piece does not fit there.'; return JSON.stringify(fx); }
      this._move(drag.id, t);
      fx.text_changed = true;
      return JSON.stringify(fx);
    }
    if (press.cell != null) {
      const p = this.stmts[press.piece.i].parts[press.piece.j];
      this._snapshot();
      p.grid[press.cell] = p.grid[press.cell] === '~' ? 'x' : '~';
      fx.text_changed = true;
      return JSON.stringify(fx);
    }
    // a tap on a piece: edit its field
    const b = press.piece;
    if (b.kind === 'part') {
      const p = this.stmts[b.i].parts[b.j];
      fx.edit = { piece_id: b.id, kind: { kind: 'text' }, value: p.grid ? p.params.join(' ') : p.src, label: p.grid ? `${p.role}: parameters` : 'part', rect: { x: b.x + 60, y: b.y + 2, w: b.w - 70, h: 20 } };
    } else if (b.kind === 'deck') {
      return JSON.stringify(fx);
    } else {
      const s = this.stmts[b.i];
      const tm = /^tempo (\d+(?:\.\d+)?)$/.exec(s.text.trim());
      fx.edit = tm
        ? { piece_id: b.id, kind: { kind: 'number' }, value: tm[1], rect: { x: b.x + 8, y: b.y + 4, w: 120, h: b.h - 8 } }
        : { piece_id: b.id, kind: { kind: 'text' }, value: s.text, rect: { x: b.x + 4, y: b.y + 4, w: Math.max(b.w - 8, 320), h: b.h - 8 } };
    }
    return JSON.stringify(fx);
  }

  _move(id, t) {
    const src = this._find(id);
    this._snapshot();
    if (src.kind === 'part') {
      const from = this.stmts[src.i];
      const [part] = from.parts.splice(src.j, 1);
      const to = this.stmts[t.deck];
      let at = t.at;
      if (t.deck === src.i && src.j < at) at -= 1;
      to.parts.splice(at, 0, part);
      if (!from.parts.length) this.stmts.splice(src.i, 1);
    } else {
      const [s] = this.stmts.splice(src.i, 1);
      let at = t.at;
      if (src.i < at) at -= 1;
      this.stmts.splice(at, 0, s);
    }
    this._place();
  }

  edit_field(pieceId, value) {
    const fx = { redraw: true, text_changed: false, hit: true, edit: null, error: null, snap_rejected: false, cursor: 'default' };
    const b = this._find(pieceId);
    const v = String(value);
    if (!b || v.includes('\n')) return JSON.stringify(fx);
    this._snapshot();
    if (b.kind === 'part') {
      const p = this.stmts[b.i].parts[b.j];
      if (p.grid) p.params = v.trim() ? v.trim().split(/\s+/) : [];
      else Object.assign(p, parsePart(v));
    } else {
      const s = this.stmts[b.i];
      const next = /^tempo /.test(s.text.trim()) && /^\d+(\.\d+)?$/.test(v.trim()) ? s.text.replace(/tempo \S+/, `tempo ${v.trim()}`) : v;
      this.stmts[b.i] = parseLine(next);
    }
    this._place();
    fx.text_changed = true;
    return JSON.stringify(fx);
  }

  undo() {
    const fx = { redraw: true, text_changed: false, hit: true, edit: null, error: null, snap_rejected: false, cursor: 'default' };
    if (!this.undoStack.length) return JSON.stringify(fx);
    this.redoStack.push(clone(this.stmts));
    this.stmts = this.undoStack.pop();
    this._place();
    fx.text_changed = true;
    return JSON.stringify(fx);
  }

  redo() {
    const fx = { redraw: true, text_changed: false, hit: true, edit: null, error: null, snap_rejected: false, cursor: 'default' };
    if (!this.redoStack.length) return JSON.stringify(fx);
    this.undoStack.push(clone(this.stmts));
    this.stmts = this.redoStack.pop();
    this._place();
    fx.text_changed = true;
    return JSON.stringify(fx);
  }

  /** STUB ONLY (the crate checks its own text): the page's check report, kept for diagnostics() and the highlights. */
  set_report(reportJson) {
    const r = typeof reportJson === 'string' ? JSON.parse(reportJson) : reportJson;
    this.diags = new Map();
    for (const d of (r && r.diagnostics) || []) {
      const i = (d.line || 1) - 1;
      if (i < 0 || i >= this.stmts.length || this.diags.has(i)) continue;
      this.diags.set(i, d);
    }
    return this.diagnostics();
  }

  /** `diagnostics()`: {items: [{message, severity, line, col, piece_id}]}, from what set_report was handed. */
  diagnostics() {
    const items = [...this.diags.entries()].map(([i, d]) => ({ message: d.message, severity: d.severity || 'error', line: d.line, col: d.col, piece_id: i * 100 }));
    return JSON.stringify({ items });
  }

  /** The world rect of a piece (the host scrolls to it). */
  piece_rect(pieceId) {
    const b = this._find(pieceId);
    return JSON.stringify(b ? { x: b.x, y: b.y, w: b.w, h: b.h } : null);
  }
}

export function contract_version() {
  return 1;
}

export default async function init() {
  return {};
}
