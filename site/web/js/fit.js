// fit.js: the top bar and the transport fit their width by measuring, never by overflowing it.
//
// The rule (the UI style guide): nothing the user can act on is clipped, hidden or off screen at any width. So
//   - the top bar is a priority-plus bar: the tools that do not fit move, lowest priority first, into the menu (#tools-more,
//     opened by ☰). They are the same elements, moved, so their listeners and the panels that set aria-expanded on them are
//     unchanged. share, open and export stay longest (fmt is the code editor's own, in its corner); sign in goes after them only. The examples picker keeps its width
//     (160 to 280 px) until every tool is in the menu, and only then may shrink.
//   - the transport collapses in steps as its width runs out: the footer links move to the ⌃ sheet, then the keyboard hint
//     goes and the volume slider is at its 80 px floor, then the sound source is one dropdown, then the status uses its short
//     words, then the tempo and the time go. Each step is taken only when the bar (or its status) still does not fit.
// Both are measured: a ResizeObserver asks for a fit on the next frame, and fitting puts everything back first and then
// takes steps until it fits.

/** How long each tool stays in the bar: higher stays longer. */
export const TOOL_PRIORITY = {
  'btn-share': 9, 'btn-open': 8, 'btn-export': 7, 'btn-user': 6,
  'btn-generate': 5, 'btn-compose': 4, 'btn-marks': 3, 'btn-mcp': 2, 'btn-phone': 2,
  'btn-beta': 1, 'lnk-docs': 1, 'lnk-grammar': 1, 'lnk-radio': 1,
};

/** The order the tools leave the bar: the lowest priority first, and of equals the one further right first. */
export function dropOrder(ids, pri = TOOL_PRIORITY) {
  return ids.map((id, i) => ({ id, i, p: pri[id] ?? 0 }))
    .sort((a, b) => a.p - b.p || b.i - a.i)
    .map((x) => x.id);
}

/**
 * How many tools (taken in `order`) must leave to free `over` px: each frees its width and one gap, and the first one to
 * leave brings the menu button in (its width and a gap). 0 when nothing is over.
 */
export function countToDrop(order, widths, over, gap, menuW) {
  if (!(over > 0)) return 0;
  let need = over + menuW + gap;
  let n = 0;
  while (n < order.length && need > 0) { need -= (widths[order[n]] || 0) + gap; n++; }
  return n;
}

/** The transport's collapse steps, in order; each is a class on #transport (they add up). */
export const BAR_STEPS = ['fit-legal', 'fit-hint', 'fit-source', 'fit-status', 'fit-meta'];

const over = (e) => e.scrollWidth > e.clientWidth + 1;

export class Fit {
  /** `el` is the page's element map (app.js): top, tools, tools-more, btn-menu, transport, t-status, decks. */
  constructor(el, { narrow = () => false } = {}) {
    this.el = el;
    this.narrow = narrow; // a phone's bar (under 480 px) is laid out by css, wrapped into its sheet
    this.order = [...el.tools.children]; // the tools in the bar's own order
    this.legal = el.transport.querySelector('.t-legal');
    this.legalNext = this.legal ? this.legal.nextSibling : null;
    this.frame = 0;
    this.want = { top: false, bar: false };
  }

  /** Watch the bar and the transport; fit both now. */
  start() {
    if (typeof ResizeObserver === 'function') {
      // the top bar's width, and the tools' own (a sign-in name, the beta button shown)
      new ResizeObserver(() => this.schedule('top')).observe(this.el.top);
      new ResizeObserver(() => this.schedule('top')).observe(this.el.tools);
      // the transport's width, and its pieces' own: new words in the status, the tempo or the time do not resize the bar
      const bar = new ResizeObserver(() => this.schedule('bar'));
      bar.observe(this.el.transport);
      for (const c of this.el.transport.querySelectorAll(':scope > *, .t-status > span')) bar.observe(c);
    }
    window.addEventListener('resize', () => { this.schedule('top'); this.schedule('bar'); });
    this.fitTop();
    this.fitBar();
  }

  /** Fit on the next frame (a ResizeObserver callback must not change what it observes in the same frame). */
  schedule(what) {
    this.want[what] = true;
    if (this.frame) return;
    this.frame = requestAnimationFrame(() => {
      this.frame = 0;
      const { top, bar } = this.want;
      this.want = { top: false, bar: false };
      if (top) this.fitTop();
      if (bar) this.fitBar();
    });
  }

  // ---- the top bar ----------------------------------------------------------------------------------------------------------

  fitTop() {
    const { top, tools } = this.el;
    const more = this.el['tools-more'];
    const menu = this.el['btn-menu'];
    if (!top.clientWidth) return; // not shown (record mode)
    // everything back in the bar, in its order
    for (const t of this.order) tools.appendChild(t);
    top.classList.remove('has-more', 'tight');
    const shown = this.order.filter((t) => !t.hidden && t.getClientRects().length);
    const gap = parseFloat(getComputedStyle(tools).columnGap) || 8;
    let excess = top.scrollWidth - top.clientWidth;
    if (excess <= 1) { this._menuEmpty(); return; }
    const widths = Object.fromEntries(shown.map((t) => [t.id, t.getBoundingClientRect().width]));
    const order = dropOrder(shown.map((t) => t.id));
    top.classList.add('has-more');
    const menuW = menu.getBoundingClientRect().width;
    top.classList.remove('has-more');
    let n = countToDrop(order, widths, excess, gap, menuW);
    const moveOut = (k) => {
      const out = new Set(order.slice(0, k));
      // the menu lists them in the bar's order
      for (const t of this.order) if (out.has(t.id)) more.appendChild(t);
      top.classList.toggle('has-more', k > 0);
    };
    moveOut(n);
    // the estimate is checked: one more at a time until it fits, and the picker may shrink only when all are in the menu
    while ((excess = top.scrollWidth - top.clientWidth) > 1 && n < order.length) moveOut(++n);
    if (excess > 1) top.classList.add('tight');
  }

  _menuEmpty() {
    const menu = this.el['btn-menu'];
    if (menu.getAttribute('aria-expanded') === 'true' && this.onMenuEmpty) this.onMenuEmpty();
  }

  // ---- the transport --------------------------------------------------------------------------------------------------------

  fitBar() {
    const bar = this.el.transport;
    if (!bar.clientWidth) return;
    bar.classList.remove(...BAR_STEPS);
    const phone = this.narrow();
    this._legal(phone);
    if (phone) { if (this.legal) bar.classList.add('fit-legal'); return; }
    const status = this.el['t-status'];
    const fits = () => !over(bar) && !over(status);
    for (const step of BAR_STEPS) {
      if (fits()) break;
      bar.classList.add(step);
      if (step === 'fit-legal') this._legal(true);
    }
  }

  /** The footer links: in the bar, or in the ⌃ sheet (the decks panel) when the bar has no room for them. */
  _legal(inSheet) {
    const nav = this.legal;
    if (!nav) return;
    const decks = this.el.decks;
    if (inSheet) { if (nav.parentNode !== decks) decks.appendChild(nav); }
    else if (nav.parentNode !== this.el.transport) this.el.transport.insertBefore(nav, this.legalNext);
  }
}
