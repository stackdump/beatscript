// What the page sends when it stores a program (the short link's PUT /api/shares, streaming and export's PUT /api/programs):
// its canonical text (what the CID is of) with its provenance lines after it, and no other comment. A provenance line says
// where written-out notes came from and the CID that pins them (docs/beatscript/ext-ffi.md, "Saved"): eject's `# from: <call> -> <cid>`,
// or expand's `# from <cid>.<section>` over a section it borrowed. The server keeps them as meta.based_on; comments are not in
// the CID, so the CID stays the canonical text's. Its lineage header lines are sent too (`lineageLines`, below). Doc comments, the other
// `#!` header lines and every other comment stay on the device (a BeatScript 2 text's version line is not a comment: it is the
// canonical text's first line, in the CID, so it is sent first).
//
// The rule is djlive refs::pinned's (the server applies it again to what it is sent), read from the comments `fmt` answers
// (`comments`: each comment's text, its `#` marks stripped and trimmed).

const CID = /^z[1-9A-HJ-NP-Za-km-z]{20,80}$/;
const WORD = /^[A-Za-z0-9_-]+$/;

/** One comment's text (as fmt's `comments` give it) as a provenance line `<call> -> <cid>`, or null. */
export function provenanceLine(note) {
  if (typeof note !== 'string') return null;
  const n = note.trim();
  let call, cid;
  if (n.startsWith('from:')) {
    const rest = n.slice(5).trim();
    const i = rest.lastIndexOf(' -> ');
    if (i < 0) return null;
    call = rest.slice(0, i).trim();
    cid = rest.slice(i + 4).trim();
  } else if (n.startsWith('from ')) {
    const r = n.slice(5).trim();
    const dot = r.indexOf('.');
    if (dot < 0 || !r.slice(dot + 1).split('.').every((w) => WORD.test(w))) return null;
    call = r;
    cid = r.slice(0, dot);
  } else {
    return null;
  }
  if (!call || !CID.test(cid)) return null;
  // a call that names a stored program is pinned by that program
  const lead = call.split('.')[0];
  if (CID.test(lead) && lead !== cid) return null;
  return `${call} -> ${cid}`;
}

/** The provenance lines among a text's comments, in order, each once. */
export function provenanceLines(comments) {
  const out = [];
  for (const c of Array.isArray(comments) ? comments : []) {
    const l = provenanceLine(c);
    if (l && !out.includes(l)) out.push(l);
  }
  return out;
}

// The lineage header lines (docs/BEATSCRIPT.md, "Lineage"; djlive tree.rs): `#! root:`, `#! from:`, `#! variety:`, `#! verdict:` in the
// text's header block (its leading `#!` lines), which say where the program grew from. They are provenance too, the tree the
// server shows, and are sent with it; a station's own `#! from: next(<cid>) <step>` line is not one, and no other header line
// (a name, a genre, a note) is sent.
// `#! distribution: none` is sent too (the licence policy of Dec 9): the server refuses to store a program that says it, so a page that
// dropped it would store what its author marked not for distribution. (The page does not send such a program: notForDistribution.)
const LINEAGE_KEYS = ['root', 'from', 'variety', 'verdict', 'distribution'];

/** The lineage header lines of a text's header block, as `#! key: value` lines, in order, each once. */
export function lineageLines(text) {
  const out = [];
  if (typeof text !== 'string') return out;
  for (const raw of text.replace(/^\uFEFF/, '').split('\n')) {
    const t = raw.replace(/\r$/, '').trimEnd();
    if (!t.startsWith('#!')) break;
    const m = /^#!\s*([A-Za-z-]+)\s*:\s*(.*)$/.exec(t);
    if (!m || !LINEAGE_KEYS.includes(m[1])) continue;
    const value = m[2].trim();
    if (!value || (m[1] === 'from' && value.startsWith('next('))) continue;
    const line = `#! ${m[1]}: ${value}`;
    if (!out.includes(line)) out.push(line);
  }
  return out;
}

/** The text to store: the canonical text with the text's lineage header lines in its header block (after the version line,
 *  which stays first), then a `# from: <call> -> <cid>` line for each provenance line (none of either: the canonical text). */
export function storedText(canonical, comments, text) {
  const lines = provenanceLines(comments);
  const lineage = lineageLines(text);
  if (!lines.length && !lineage.length) return canonical;
  let head = canonical.endsWith('\n') ? canonical : `${canonical}\n`;
  if (lineage.length) {
    const block = lineage.map((l) => `${l}\n`).join('');
    const first = head.indexOf('\n');
    head = /^#!\s*(beatscript|btw)\b/.test(head) ? head.slice(0, first + 1) + block + head.slice(first + 1) : block + head;
  }
  return head + lines.map((l) => `# from: ${l}\n`).join('');
}
