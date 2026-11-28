#!/usr/bin/env node
// The install icons of the web app manifest (site/web/manifest.webmanifest), drawn from the site's own art: favicon.svg
// (purpose "any": its rounded square on a transparent ground) and icons/maskable.svg (purpose "maskable" and the
// apple-touch-icon: the same glyphs, full bleed, inside the 80% safe zone a launcher's mask keeps). Rendered by the
// headless Chrome already on the machine (no npm), written to site/web/icons/ and committed: the PNGs are generated,
// the SVGs are the source.
//
//   node site/scripts/pwa-icons.mjs        (CHROME=/path/to/chrome if it is not where cdp.mjs looks)

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { launch } from '../test/cdp.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const web = path.join(here, '..', 'web');

/** Every icon the manifest and index.html name: [file, source svg, size px]. site/test/pwa-unit.mjs checks the same list. */
export const ICONS = [
  ['icons/icon-192.png', 'favicon.svg', 192],
  ['icons/icon-512.png', 'favicon.svg', 512],
  ['icons/maskable-192.png', 'icons/maskable.svg', 192],
  ['icons/maskable-512.png', 'icons/maskable.svg', 512],
  ['icons/apple-touch-icon.png', 'icons/maskable.svg', 180],
];

if (process.argv[1] && fileURLToPath(import.meta.url) === path.resolve(process.argv[1])) {
  const page = await launch({ width: 512, height: 512 });
  try {
    for (const [out, src, n] of ICONS) {
      const svg = fs.readFileSync(path.join(web, src), 'utf8');
      await page.cdp('Emulation.setDeviceMetricsOverride', { width: n, height: n, deviceScaleFactor: 1, mobile: false });
      await page.cdp('Emulation.setDefaultBackgroundColorOverride', { color: { r: 0, g: 0, b: 0, a: 0 } });
      const html = `<!doctype html><html><head><style>html,body{margin:0;background:transparent}img{display:block;width:${n}px;height:${n}px}</style></head><body><img src="data:image/svg+xml;base64,${Buffer.from(svg).toString('base64')}"></body></html>`;
      await page.goto(`data:text/html;base64,${Buffer.from(html).toString('base64')}`);
      const shot = await page.cdp('Page.captureScreenshot', { format: 'png', clip: { x: 0, y: 0, width: n, height: n, scale: 1 } });
      fs.writeFileSync(path.join(web, out), Buffer.from(shot.data, 'base64'));
      console.log(`${out} ${n}x${n} from ${src}`);
    }
  } finally {
    page.close ? await page.close() : null;
    process.exit(0);
  }
}
