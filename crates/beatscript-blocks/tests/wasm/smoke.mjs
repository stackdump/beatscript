// The WASM package through its JS surface (docs/blocks.md, "The WASM package"):
//   scripts/build-blocks-wasm.sh /tmp/pkg && node crates/beatscript-blocks/tests/wasm/smoke.mjs /tmp/pkg
import { readFileSync } from "node:fs";
import { join } from "node:path";
const pkg = process.argv[2];
const mod = await import(join(pkg, "beatscript_blocks.js"));
mod.initSync({ module: readFileSync(join(pkg, "beatscript_blocks_bg.wasm")) });
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } };
ok(mod.contract_version() === 1, "contract version 1");
const src = "#! beatscript 2\ntempo 120\ndeck A: kick x ~ x ~ x ~ x ~ x ~ x ~ x ~ x ~\n";
const ws = mod.Workspace.from_text(src);
const cid = ws.cid();
ok(cid.length > 20, "a cid");
const dl = JSON.parse(ws.layout(JSON.stringify({ x: 0, y: 0, w: 1200, h: 800, scale: 1 })));
ok(dl.ops.some((o) => o.op === "path" && o.d.startsWith("M")), "path ops");
ok(dl.ops.filter((o) => o.op === "cell").length === 16, "16 cells");
const cell = dl.ops.find((o) => o.op === "cell" && o.step === 1);
let fx = JSON.parse(ws.pointer(JSON.stringify({ kind: "down", x: cell.x + 2, y: cell.y + 2, pointer_id: 1 })));
ok(fx.hit, "a down on a cell hits");
fx = JSON.parse(ws.pointer(JSON.stringify({ kind: "up", x: cell.x + 2, y: cell.y + 2, pointer_id: 1 })));
ok(fx.text_changed && ws.to_text().includes("kick x x x ~"), "a tap toggles the step");
ok(ws.cid() !== cid, "the cid moves");
fx = JSON.parse(ws.undo());
ok(fx.text_changed && ws.cid() === cid, "undo puts it back");
const tempo = dl.ops.find((o) => o.op === "text" && o.text === "120");
JSON.parse(ws.layout(JSON.stringify({ x: 0, y: 0, w: 1200, h: 800, scale: 1 })));
ws.pointer(JSON.stringify({ kind: "down", x: tempo.x + 3, y: tempo.y - 4, pointer_id: 1 }));
fx = JSON.parse(ws.pointer(JSON.stringify({ kind: "up", x: tempo.x + 3, y: tempo.y - 4, pointer_id: 1 })));
ok(fx.edit && fx.edit.kind.kind === "number" && fx.edit.value === "120", "a tap on the tempo asks for a number: " + JSON.stringify(fx));
fx = JSON.parse(ws.edit_field(fx.edit.piece_id, "128"));
ok(fx.text_changed && ws.to_text().includes("tempo 128"), "the edit lands");
let threw = false;
try { mod.Workspace.from_text("tempo"); } catch (e) { threw = JSON.parse(e).items.length > 0; }
ok(threw, "a text that does not read throws its diagnostics");
console.log("wasm smoke: ok");
