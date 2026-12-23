// A page in WebKit (Safari's engine) over WebDriver, with the few calls the browser tests make: cdp.mjs's shape. The driver is
// WebKitGTK's WebKitWebDriver (Debian and Ubuntu: webkit2gtk-driver; needs a display: xvfb-run) or, on a Mac, safaridriver
// (`safaridriver --enable` once). WEBDRIVER=<path> picks one.
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
export const WEBDRIVER = process.env.WEBDRIVER || ['/usr/bin/WebKitWebDriver', '/usr/bin/safaridriver'].find((p) => fs.existsSync(p)) || '';

export async function launch() {
  const port = await new Promise((res) => { const s = net.createServer(); s.listen(0, '127.0.0.1', () => { const p = s.address().port; s.close(() => res(p)); }); });
  const safari = /safaridriver$/.test(WEBDRIVER);
  const proc = spawn(WEBDRIVER, safari ? ['-p', String(port)] : [`--port=${port}`], { stdio: 'ignore' });
  process.on('exit', () => { try { proc.kill('SIGKILL'); } catch { /* gone */ } });
  const rpc = async (method, path, body) => {
    const r = await fetch(`http://127.0.0.1:${port}${path}`, { method, ...(body ? { body: JSON.stringify(body), headers: { 'content-type': 'application/json' } } : {}) });
    const d = await r.json();
    if (!r.ok) throw new Error(`webdriver ${path}: ${d.value && d.value.message}`);
    return d.value;
  };
  for (let i = 0; i < 100; i++) { try { await rpc('GET', '/status'); break; } catch { await sleep(100); } }
  const options = safari ? {} : { 'webkitgtk:browserOptions': { binary: process.env.WEBKIT_BROWSER || '/usr/lib/x86_64-linux-gnu/webkit2gtk-4.1/MiniBrowser', args: ['--automation'] } };
  const session = await rpc('POST', '/session', { capabilities: { alwaysMatch: options } });
  const at = `/session/${session.sessionId}`;
  const page = {
    name: `${session.capabilities.browserName} ${session.capabilities.browserVersion}`,
    goto: (url) => rpc('POST', `${at}/url`, { url }),
    eval: (expression) => rpc('POST', `${at}/execute/sync`, { script: `return (${expression});`, args: [] }),
    async waitFor(expr, ms = 15000, step = 200) {
      for (const t0 = Date.now(); ;) {
        if (await page.eval(expr).catch(() => false)) return;
        if (Date.now() - t0 > ms) throw new Error(`timeout waiting for: ${expr}`);
        await sleep(step);
      }
    },
    async click(sel) {
      const e = await rpc('POST', `${at}/element`, { using: 'css selector', value: sel });
      await rpc('POST', `${at}/element/${Object.values(e)[0]}/click`, {});
    },
    async close() { try { await rpc('DELETE', at); } catch { /* gone */ } proc.kill('SIGKILL'); },
  };
  return page;
}
