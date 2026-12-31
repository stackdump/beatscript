// The names of a pattern's parameters, for the phone's Blocks list (blocks-mobile.js draws the strip): `degrade(hats, 0.4, 527)`
// shows its cells as `hats`, `drop 0.4` and `seed 527` instead of three bare values. The names come from the language's
// signatures (docs/BEATSCRIPT.md, "Pattern functions" and the term table): a value that is a call's whole argument gets that
// argument's name; a pattern argument (`p`, `q`) and anything outside a call get none. Pure, and the same as the Android app's
// BlocksParams (unit-tested in site/test/unit.mjs). It only labels: the cells, their ids and every edit stay the workspace's.

const NUMBER = /^-?\d+(\.\d+)?(k|%)?$/;
const isNumber = (s) => NUMBER.test(String(s));

/**
 * The names of `fn`'s arguments, given the arguments as written (`args`: an argument's text when it is one value, else null).
 * null for a pattern argument or one with no plain name; an unknown function names nothing.
 */
export function signature(fn, args) {
  const first = args && args.length ? args[0] : null;
  switch (fn) {
    case 'e': case 'euclid': return ['hits', 'steps', 'rotate'];
    // markov(density), markov(density, seed) or markov(key, density, seed): a key is a word, a density a number
    case 'markov': return first != null && !isNumber(first) ? ['key', 'density', 'seed'] : ['density', 'seed'];
    case 'comp': return ['changes', 'rhythm'];
    case 'fit': return ['tune', 'changes'];
    case 'rich': return ['changes', 'amount'];
    case 'pick': return ['which'];
    case 'jam': return [null, 'density', 'seed', 'bars', 'from'];
    case 'arp': return ['chord', 'mode', 'steps'];
    case 'chord': return ['chord', 'octave'];
    case 'transpose': return [null, 'semitones'];
    case 'octave': return [null, 'octaves'];
    case 'rotate': return [null, 'steps'];
    case 'every': return ['every', null, null];
    case 'degrade': return [null, 'drop', 'seed'];
    case 'slow': return [null, 'bars'];
    case 'fast': case 'ply': return [null, 'times'];
    case 'humanize': return [null, 'seed', 'amount'];
    case 'maybe': return [null, 'chance', 'seed'];
    case 'vary': return [null, 'depth', 'seed', 'bars'];
    case 'off': return [null, 'steps', 'semitones'];
    case 'poly': return first != null && isNumber(first) ? ['steps'] : [];
    default: return [];
  }
}

/**
 * The values of `text` in order (every atom that is not a call's name), each `[value, name | null]`. `<markov(0.4, 7)
 * markov(0.4, 9)>` is 0.4, 7, 0.4, 9 named density, seed, density, seed.
 */
export function leaves(text) {
  const s = String(text || '');
  const vals = [];
  const names = [];
  // a call (or a group) being read: its name and, per argument, the leaves in it (one leaf and nothing else: a plain value)
  const frame = (fn) => ({ fn, args: [[]], complex: [false] });
  const stack = [frame(null)];
  const top = () => stack[stack.length - 1];
  let lastAtomEnd = -1; // where the last atom ended: a `(` right there makes that atom a call's name
  const note = (complex, leaf = null) => {
    const f = top();
    if (leaf != null) f.args[f.args.length - 1].push(leaf);
    if (complex) f.complex[f.complex.length - 1] = true;
  };
  const close = (f) => {
    if (!f.fn) return;
    const single = f.args.map((a, i) => (!f.complex[i] && a.length === 1 ? vals[a[0]] : null));
    const sig = signature(f.fn, single);
    f.args.forEach((a, i) => { if (sig[i] && single[i] != null) names[a[0]] = sig[i]; });
  };
  let i = 0;
  while (i < s.length) {
    const c = s[i];
    if (/\s/.test(c)) { i++; continue; }
    if (c === '(') {
      // a call when an atom ends right here: that atom is its name, not a value
      let fn = null;
      if (lastAtomEnd === i && vals.length) {
        const f = top();
        f.args[f.args.length - 1].pop();
        names.pop();
        fn = vals.pop();
      }
      note(true);
      stack.push(frame(fn));
      i++;
    } else if (c === '[' || c === '<' || c === '{') {
      note(true);
      stack.push(frame(null));
      i++;
    } else if (c === ')' || c === ']' || c === '>' || c === '}') {
      if (stack.length > 1) close(stack.pop());
      i++;
    } else if (c === ',') {
      const f = top();
      f.args.push([]);
      f.complex.push(false);
      i++;
    } else if (c === '|') {
      note(true);
      i++;
    } else {
      const start = i;
      while (i < s.length && !/\s/.test(s[i]) && !'()[]<>{},|'.includes(s[i])) i++;
      vals.push(s.slice(start, i));
      names.push(null);
      note(false, vals.length - 1);
      lastAtomEnd = i;
    }
  }
  while (stack.length > 1) close(stack.pop());
  return vals.map((v, k) => [v, names[k]]);
}

/**
 * The name of each cell of a strip whose pattern reads `text` and whose cells say `cells` (their labels), in order; [] when no
 * cell has a name, or when the cells are not the text's values one for one (the workspace split it another way: no guessing).
 */
export function paramNames(text, cells) {
  const l = leaves(text);
  if (l.length !== (cells || []).length || l.some(([v], k) => v !== cells[k]) || !l.some(([, n]) => n != null)) return [];
  return l.map(([, n]) => n);
}
