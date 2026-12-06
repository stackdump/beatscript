// The examples picker's two groups, with no DOM (app.js builds the <optgroup>s; unit-tested in site/test/landing-unit.mjs).
// Tracks are whole songs to listen to; Learn the language are the short programs that each teach one thing. An example this
// list does not name goes under Learn, after the named ones, in the order the server lists it.

/** The tracks, in the order the picker shows them. */
export const TRACKS = Object.freeze(['trance-138-radio-edit', 'trance-138', 'matrix-130', 'hand-dubstep-140-v4', 'hand-dubstep-140-v2', 'such-stuff-as-dreams-122', 'assyrian-122']);

/** The lessons, in the order the picker shows them. */
export const LEARN = Object.freeze(['first-beat', 'arrange-in-eight-lines', 'acid-line', 'trap-expression', 'vocals', 'pattern-sugar', 'evolve-demo', 'arrange-mutations', 'commit-message-122', 'markers-demo']);

/** The groups' labels, as the picker shows them. */
export const GROUP_LABELS = Object.freeze({ tracks: 'Tracks', learn: 'Learn the language' });

/**
 * What the picker shows for an example: its title (else its name) with a capital first letter, as the landing and the Android
 * picker say it (`Trance 138, radio edit`, `The Assyrian, 122`). The index (site/examples/index.json) keeps its titles as they are.
 */
export function exampleLabel(ex) {
  const s = String((ex && (ex.title || ex.name)) || '');
  return s ? s[0].toUpperCase() + s.slice(1) : '';
}

/** 'tracks' | 'learn': the group an example's name is in (a name neither list has is a lesson). */
export function exampleGroup(name) {
  return TRACKS.includes(String(name)) ? 'tracks' : 'learn';
}

/**
 * The server's examples ({name, title, ...}) -> [{id, label, items}], Tracks first. Each group is in its list's order, an unnamed
 * example after the named lessons; a group with nothing in it is left out, and an entry with no name is dropped.
 */
export function groupExamples(examples) {
  const list = (Array.isArray(examples) ? examples : []).filter((e) => e && typeof e.name === 'string' && e.name);
  const rank = (order, name) => { const i = order.indexOf(name); return i < 0 ? order.length : i; };
  const of = (id, order) => list
    .map((e, at) => ({ e, at }))
    .filter(({ e }) => exampleGroup(e.name) === id)
    .sort((a, b) => rank(order, a.e.name) - rank(order, b.e.name) || a.at - b.at)
    .map(({ e }) => e);
  return [{ id: 'tracks', label: GROUP_LABELS.tracks, items: of('tracks', TRACKS) }, { id: 'learn', label: GROUP_LABELS.learn, items: of('learn', LEARN) }].filter((g) => g.items.length);
}
