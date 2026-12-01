#!/usr/bin/env node
// blocks-phone-shots.mjs: the Blocks view on a phone (390x844 and 412x915, touch, 2x), every look, palette/sheet open and closed.
//   node site/test/blocks-phone-shots.mjs --out DIR [--prefix before] [--example hand-dubstep-140-v4] [--themes a,b,c,classic]
import { spawn } from "node:child_process";
import fs from "node:fs";
import net from "node:net";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { launch, sleep } from "./cdp.mjs";
const here = path.dirname(fileURLToPath(import.meta.url));
const arg = (k, d) => { const i = process.argv.indexOf(`--${k}`); return i < 0 ? d : process.argv[i + 1]; };
const OUT = arg("out", path.join(here, "shots", "blocks-phone"));
const PREFIX = arg("prefix", "shot");
const EX = arg("example", "hand-dubstep-140-v4");
const TEXT = fs.readFileSync(path.join(here, "..", "examples", `${EX}.beatscript`), "utf8");
const THEMES = arg("themes", "a,b,c,classic").split(",");
const SIZES = arg("sizes", "390x844,412x915").split(",").map((s) => s.split("x").map(Number));
fs.mkdirSync(OUT, { recursive: true });
const port = await new Promise((res) => { const s = net.createServer(); s.listen(0, "127.0.0.1", () => { const p = s.address().port; s.close(() => res(p)); }); });
const server = spawn("node", [path.join(here, "mock-server.mjs"), "--port", String(port)], { stdio: ["ignore", "ignore", "inherit"] });
process.on("exit", () => { try { server.kill("SIGKILL"); } catch {} });
for (let i = 0; i < 50; i++) { try { if ((await fetch(`http://127.0.0.1:${port}/healthz`)).ok) break; } catch {} await sleep(100); }
const page = await launch({ width: 390, height: 844, args: ["--disable-audio-output"] });
const tapXY = async (x, y) => { await page.cdp("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x, y }] }); await sleep(40); await page.cdp("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] }); await sleep(250); };
let code = 0;
for (const [W, H] of SIZES) {
  await page.cdp("Emulation.setDeviceMetricsOverride", { width: W, height: H, deviceScaleFactor: 2, mobile: true });
  await page.cdp("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 5 });
  for (const t of THEMES) {
    await page.goto(`http://127.0.0.1:${port}/?view=blocks&blocks-theme=${t}`);
    await page.eval("(async()=>{ for (let i=0;i<300 && !(window.__btw);i++) await new Promise(r=>setTimeout(r,50)); await window.__btw.ready.catch(()=>{}); for (let i=0;i<300 && !(window.__btw.app.beatscript);i++) await new Promise(r=>setTimeout(r,50)); return true })()", true);
    await page.eval(`window.__btw.app.setProgram(${JSON.stringify(TEXT)}, { name: ${JSON.stringify(EX)}, quiet: true })`, true);
    await page.eval("window.__btw.app.blocks.setView('blocks', { remember: false })", true);
    await page.waitFor("window.__btw.app.blocks.debug().ops.length > 0", 25000);
    await sleep(900);
    await page.shot(path.join(OUT, `${PREFIX}-${W}x${H}-${t}-closed.png`));
    const hook = arg("hook", null);
    if (hook) { const m = await import(path.resolve(hook)); await m.default({ page, tapXY, W, H, t, shot: (n) => page.shot(path.join(OUT, `${PREFIX}-${W}x${H}-${t}-${n}.png`)), sleep }); }
  }
}
const errs = page.logs.filter((l) => l.type === "exception" || l.type === "error");
if (errs.length) { console.log(errs.slice(0, 5)); code = 1; }
process.exit(code);
