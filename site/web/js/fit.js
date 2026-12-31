// fit.js: the top bar and the transport fit their width by measuring, never by overflowing it.
//
// The rule (the UI style guide): nothing the user can act on is clipped, hidden or off screen at any width. So
//   - the top bar is short: the examples picker, Likstatik's icon (it never leaves), music boxes, generate, share and the menu (☰, always there). The menu (#tools-more) holds
//     every other tool in groups (index.html). The bar's tools that do not fit move, lowest priority first, into the menu's first
//     group (#tools-moved); they are the same elements, moved, so their listeners and the panels that set aria-expanded on them
//     are unchanged. generate stays longest (fmt is the code editor's own, in its corner). The examples picker keeps its width
//     (160 to 280 px) until every bar tool is in the menu, and only then may shrink.
//   - the transport collapses in steps as its width runs out: the footer links move to the ⌃ sheet, then the keyboard hint
//     goes and the volume slider is at its 80 px floor, then the status drops a render's progress (its word stays), then the
//     tempo and the time go. Each step is taken only when the bar (or its status) still does not fit. (The sound source is
//     behind the gear, so it takes no room in the bar.)
// Both are measured: a ResizeObserver asks for a fit on the next frame, and fitting puts everything back first and then
// takes steps until it fits.

/** How long each of the bar's tools stays in the bar: higher stays longer. The menu's own tools are not here: they never leave it. */
export const TOOL_PRIORITY = { 'btn-generate': 9, 'btn-share': 8, 'lnk-boxes': 1 };

/** The order the tools leave the bar: the lowest priority first, and of equals the one further right first. */
export function dropOrder(ids, pri = TOOL_PRIORITY) {
  return ids.map((id, i) => ({ id, i, p: pri[id] ?? 0 }))
    .sort((a, b) => a.p - b.p || b.i - a.i)
    .map((x) => x.id);
}

/**
 * How many tools (taken in `order`) must leave to free `over` px: each frees its width and one gap. `menuW`: the width the
 * first one to leave brings in (a menu button shown only then, and its gap); 0 when the menu button is always there.
 * 0 when nothing is over.
 */
export function countToDrop(order, widths, over, gap, menuW = 0) {
  if (!(over > 0)) return 0;
  let need = over + (menuW > 0 ? menuW + gap : 0);
  let n = 0;
  while (n < order.length && need > 0) { need -= (widths[order[n]] || 0) + gap; n++; }
  return n;
}

/** The transport's collapse steps, in order; each is a class on #transport (they add up). */
export const BAR_STEPS = ['fit-legal', 'fit-hint', 'fit-status', 'fit-meta'];

const over = (e) => e.scrollWidth > e.clientWidth + 1;

export class Fit {
  /** `el` is the page's element map (app.js): top, tools, tools-more, btn-menu, transport, t-status, decks. */
  constructor(el, { narrow = () => false } = {}) {
    this.el = el;
    this.narrow = narrow; // a phone's bar (under 480 px) is laid out by css, wrapped into its sheet
    this.order = [...el.tools.children]; // the bar's tools in its own order
    // where the bar's tools that do not fit go: the menu's first group (or the menu itself, on a page without the group)
    this.moved = el['tools-more'].querySelector('#tools-moved') || el['tools-more'];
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
    if (!top.clientWidth) return; // not shown (record mode)
    // everything back in the bar, in its order
    for (const t of this.order) tools.appendChild(t);
    top.classList.remove('tight');
    const shown = this.order.filter((t) => !t.hidden && t.getClientRects().length);
    const gap = parseFloat(getComputedStyle(tools).columnGap) || 8;
    let excess = top.scrollWidth - top.clientWidth;
    if (excess <= 1) return;
    const widths = Object.fromEntries(shown.map((t) => [t.id, t.getBoundingClientRect().width]));
    const order = dropOrder(shown.map((t) => t.id));
    // the menu button is always in the bar: a tool leaving frees its width and brings nothing in
    let n = countToDrop(order, widths, excess, gap, 0);
    const moveOut = (k) => {
      const out = new Set(order.slice(0, k));
      // the menu's first group lists them in the bar's order
      for (const t of this.order) if (out.has(t.id)) this.moved.appendChild(t);
    };
    moveOut(n);
    // the estimate is checked: one more at a time until it fits, and the picker may shrink only when all are in the menu
    while ((excess = top.scrollWidth - top.clientWidth) > 1 && n < order.length) moveOut(++n);
    if (excess > 1) top.classList.add('tight');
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
