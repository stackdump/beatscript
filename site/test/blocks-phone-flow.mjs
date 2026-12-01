// The phone flow for blocks-phone-shots.mjs --hook: list (already shot as "closed"), a row's menu, the editing sheet, the add sheet, and the result.
export default async ({ page, tapXY, shot, sleep }) => {
  const tapSel = async (sel) => { const r = await page.rect(sel); if (!r) throw new Error(`no ${sel}`); await tapXY(r.x + r.w / 2, r.y + r.h / 2); };
  const scrollTo = (sel) => page.eval(`document.querySelector(${JSON.stringify(sel)}).scrollIntoView({block:'center'}); true`);
  await tapSel('.blk-row[data-kind="Let"] .blk-row-more');
  await sleep(300);
  await shot('menu');
  await tapXY(200, 130); // outside the menu (the header): closes it
  await sleep(300);
  await tapSel('.blk-row[data-kind="Let"] .blk-row-main');
  await sleep(1000);
  await shot('sheet');
  await tapSel('.blk-sheet-done');
  await sleep(500);
  await tapSel('.blk-m-add');
  await sleep(500);
  await shot('add');
  await tapSel('.blk-add-item');
  await sleep(700);
  await shot('added');
  await page.eval(`document.querySelector('.blk-m-list').scrollTop = 600; true`);
  await sleep(300);
  await shot('scrolled');
  // a section's nested rows: open one deep row
  const deep = await page.eval(`(()=>{const e=[...document.querySelectorAll('.blk-row')].find(r=>r.dataset.kind==='DeckLine'); if(!e) return null; e.scrollIntoView({block:'center'}); return e.dataset.id})()`);
  if (deep) { await sleep(300); await tapSel(`.blk-row[data-id="${deep}"] .blk-row-main`); await sleep(1000); await shot('sheet-deck'); }
};
