#!/usr/bin/env node
// What pflow's own engines say of the lowered programs of crates/beatscript-api/tests/pflow_net.rs, written beside them as
// tests/fixtures/pflow/NAME.answers.json (the test reads the answers back through the vocabulary map; it calls nothing).
//
//   node scripts/pflow-net-answers.mjs --beatscript target/debug/beatscript --pflow http://127.0.0.1:8391/mcp --commit 216e8ab [--check]
//
// The server is pflow-xyz's own cmd/webserver, built from a checkout and run on this machine; --commit says of what. With --check
// nothing is written: the answers must be the ones on disk. It asks: pflow_cid (the net's CID under pflow's sealing contract),
// pflow_reachability (does it stop, where, and what never happens) and pflow_verify (what the map's `constraints` claim, and whether
// each two parts of one name on the two decks ever play at once).
import { execFile } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';
import { promisify } from 'node:util';

const run = promisify(execFile);
const arg = (name, or) => { const i = process.argv.indexOf(name); return i < 0 ? or : process.argv[i + 1]; };
const server = arg('--pflow', 'http://127.0.0.1:8391/mcp');
const beatscript = arg('--beatscript', 'target/debug/beatscript');
const commit = arg('--commit', '');
const check = process.argv.includes('--check');
const root = new URL('..', import.meta.url).pathname;
const dir = `${root}crates/beatscript-api/tests/fixtures/pflow/`;
const programs = JSON.parse(readFileSync(`${dir}programs.json`, 'utf8'));

let id = 0;
async function call(name, args) {
  const r = await fetch(server, {
    method: 'POST',
    headers: { 'content-type': 'application/json', accept: 'application/json, text/event-stream' },
    body: JSON.stringify({ jsonrpc: '2.0', id: ++id, method: 'tools/call', params: { name, arguments: args } }),
  });
  const text = await r.text();
  const body = JSON.parse(text.startsWith('{') ? text : text.split('\n').find((l) => l.startsWith('data:')).slice(5));
  if (body.error || body.result.isError) throw new Error(`${name}: ${JSON.stringify(body.error ?? body.result.content).slice(0, 400)}`);
  const out = body.result.structuredContent ?? JSON.parse(body.result.content[0].text);
  delete out.provenance; // the build and the time of this run: --commit says what answered
  return out;
}

async function ask([name, file]) {
  const { stdout } = await run(beatscript, ['net', '--file', root + file], { maxBuffer: 1 << 26 });
  const { net, members } = JSON.parse(stdout);
  const both = Object.keys(members.places).filter((p) => p.startsWith('A_') && members.places[`B_${p.slice(2)}`]).map((p) => p.slice(2));
  const properties = [
    ...members.constraints.map((c) => ({ kind: 'invariant', name: c.id, expr: c.expr })),
    ...both.map((r) => ({ kind: 'mutual-exclusion', name: `deck A ${r} and deck B ${r}`, places: [`A_${r}`, `B_${r}`], bound: 1 })),
  ].slice(-50);
  const started = Date.now();
  const cid = await call('pflow_cid', { net });
  const took = Date.now() - started;
  const [reachability, verify] = [await call('pflow_reachability', { net, max_states: 20000 }), await call('pflow_verify', { net, properties, max_states: 20000 })];
  // (the marking a proof is quoted at is long, and nothing here reads it)
  const verdicts = verify.verdicts.map((v) => ({ name: v.property.name, kind: v.property.kind, status: v.status, method: v.method, ...(v.counterexample ? { counterexample: v.counterexample } : {}) }));
  reachability.dead_transitions?.sort(); // (pflow lists them in no order)
  const answers = { pflow: commit, cid: cid.cid, reachability, verdicts };
  const path = `${dir}${name}.answers.json`;
  const text = `${JSON.stringify(answers, null, 1)}\n`;
  if (check) {
    if (readFileSync(path, 'utf8') !== text) throw new Error(`${name}: pflow does not answer what ${path} says`);
  } else {
    writeFileSync(path, text);
  }
  console.log(`${name}: ${cid.cid} sealed in ${took} ms; ${reachability.states} states, complete ${reachability.complete}; ${verdicts.filter((v) => v.status === 'proved').length}/${verdicts.length} proved`);
}

// (side by side: each program is its own question)
const results = await Promise.allSettled(Object.entries(programs).map(ask));
for (const r of results) if (r.status === 'rejected') { console.error(String(r.reason)); process.exitCode = 1; }
