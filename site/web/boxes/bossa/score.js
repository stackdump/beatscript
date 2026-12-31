/* score.js: the music of this box as data and rules, and nothing else: no sound code, no page code, no clock, no chance outside the seed.
   It runs the same in a browser and in node, so it can be read, tested and ported on its own.

     const song = Score.Song(seed);  song.cell(n, spice)  ->  everything that is struck in cell n, for ever

   A CELL is two bars of 4/4 in sixteen eighths, because the bossa pattern is two bars long. All times below are in eighths of a cell.
   A note is [instrument, pitch or pitches, length, level 0..1, ms late, breeze needed, extra]. The breeze knob acts when a note is
   played: a note whose "breeze needed" is above the knob is left out. The spice knob acts here: it picks richer chords. Same seed, same
   cell, same spice: the same notes, in any order you ask. Pitches are MIDI numbers. */
(root => { "use strict";
const rng = a => () => { a = a + 0x6D2B79F5 | 0; let t = Math.imul(a ^ a >>> 15, 1 | a); t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t; return ((t ^ t >>> 14) >>> 0) / 4294967296; };
const pc = x => (x % 12 + 12) % 12, clamp = (x, a, b) => Math.min(b, Math.max(a, x));

/* ------------------------------------------------------------------ chords
   tones: what the three fingers may play, in semitones over the root (the thumb has the root). need: which of them must be there. best: the one that gives the chord
   its name; the hand gives it up only when reaching for it would mean a leap.
   hold: what a long melody note may be. pass: what a short one may be. */
const CHORDS = {
  "6":     { tones: [4, 7, 9],     need: [4, 9],     hold: [0, 2, 4, 7, 9],     pass: [0, 2, 4, 7, 9, 11] },
  "69":    { tones: [2, 4, 7, 9],  need: [4, 9], best: 2,  hold: [0, 2, 4, 7, 9],     pass: [0, 2, 4, 7, 9, 11] },
  "M7":    { tones: [4, 7, 11],    need: [4, 11],    hold: [2, 4, 7, 9, 11],    pass: [0, 2, 4, 7, 9, 11] },
  "M9":    { tones: [2, 4, 7, 11], need: [4, 11], best: 2, hold: [2, 4, 7, 9, 11],    pass: [0, 2, 4, 7, 9, 11] },
  "M9#11": { tones: [2, 4, 6, 11], need: [4, 6, 11], hold: [2, 4, 6, 9, 11],    pass: [2, 4, 6, 7, 9, 11] },
  "m7":    { tones: [3, 7, 10],    need: [3, 10],    hold: [0, 2, 3, 5, 7, 10], pass: [0, 2, 3, 5, 7, 9, 10] },
  "m9":    { tones: [2, 3, 7, 10], need: [3, 10], best: 2, hold: [0, 2, 5, 7, 10],    pass: [0, 2, 3, 5, 7, 9, 10] },
  "m11":   { tones: [3, 5, 10],    need: [3, 5, 10], hold: [0, 2, 3, 5, 7, 10], pass: [0, 2, 3, 5, 7, 9, 10] },
  "m6":    { tones: [3, 7, 9],     need: [3, 9],     hold: [0, 2, 3, 7, 9],     pass: [0, 2, 3, 5, 7, 9, 11] },
  "m69":   { tones: [2, 3, 7, 9],  need: [3, 9], best: 2,  hold: [0, 2, 5, 7, 9],     pass: [0, 2, 3, 5, 7, 9, 11] },
  "mM9":   { tones: [2, 3, 7, 11], need: [3, 11], best: 2, hold: [2, 5, 7, 9, 11],    pass: [0, 2, 3, 5, 7, 9, 11] },
  "7":     { tones: [4, 7, 10],    need: [4, 10],    hold: [0, 2, 4, 7, 9, 10], pass: [0, 2, 4, 7, 9, 10] },
  "9":     { tones: [2, 4, 7, 10], need: [4, 10], best: 2, hold: [0, 2, 4, 7, 9, 10], pass: [0, 2, 4, 7, 9, 10] },
  "13":    { tones: [4, 7, 9, 10], need: [4, 10], best: 9, hold: [0, 2, 4, 7, 9],     pass: [0, 2, 4, 7, 9, 10] },
  "7b9":   { tones: [1, 4, 10],    need: [1, 4, 10], hold: [1, 4, 7, 10],       pass: [0, 1, 4, 7, 8, 10] },
  "7b13":  { tones: [4, 8, 10],    need: [4, 8, 10], hold: [0, 4, 8, 10],       pass: [0, 1, 4, 8, 10] },
  "9#11":  { tones: [2, 4, 6, 10], need: [4, 6, 10], hold: [2, 4, 6, 9, 10],    pass: [0, 2, 4, 6, 7, 9, 10] },
  "7sus":  { tones: [5, 7, 10],    need: [5, 10],    hold: [0, 2, 5, 7, 9, 10], pass: [0, 2, 5, 7, 9, 10] },
  "9sus":  { tones: [2, 5, 10],    need: [2, 5, 10], hold: [0, 2, 5, 7, 9, 10], pass: [0, 2, 5, 7, 9, 10] },
  "m7b5":  { tones: [3, 6, 10],    need: [3, 6, 10], hold: [0, 3, 5, 6, 10],    pass: [0, 3, 5, 6, 8, 10] },
  "dim":   { tones: [3, 6, 9],     need: [3, 6, 9],  hold: [0, 3, 6, 9],        pass: [0, 2, 3, 5, 6, 8, 9, 11] } };
/* The only rub that is wanted: the flat ninth over its own root. */
const WANTED = { "7b9": [[1, 0]] };

/* How a chord's job in the song becomes a sound, as the spice knob goes up: [from this much spice, first bar, second bar if it lasts two].
   I, i: home, major and minor. IV: a major chord away from home. m: a minor chord on its way. V: a dominant (v: one that leads to a
   minor chord). s: a suspended dominant. h: half-diminished. o: diminished. */
const COLOURS = {
  I:  [[0, "6", "6"], [.22, "M7", "6"], [.5, "M9", "69"], [.84, "M9#11", "69"]],
  i:  [[0, "m6", "m6"], [.22, "m7", "m6"], [.5, "m9", "m69"], [.84, "mM9", "m69"]],
  IV: [[0, "M7", "6"], [.4, "M9", "69"], [.84, "M9#11", "M9"]],
  m:  [[0, "m7", "m7"], [.3, "m9", "m7"], [.74, "m11", "m9"]],
  V:  [[0, "7", "7"], [.24, "9", "7"], [.46, "13", "9"], [.8, "13", "7b9"]],
  v:  [[0, "7", "7"], [.3, "7b9", "7"], [.64, "7b13", "7b9"]],
  s:  [[0, "7sus", "7sus"], [.3, "9sus", "9sus"]],
  h:  [[0, "m7b5", "m7b5"]],
  o:  [[0, "dim", "dim"]] };
/* What more spice does to the changes themselves, and from where it may start (each place in the song has its own point, a little higher):
   sub: the second half of a dominant becomes the one a tritone away, so the bass slides down a semitone into the next chord.
   full: the whole dominant does. rise: a diminished chord fills the gap when the bass goes up a tone. fall: a minor chord a semitone
   above the next one fills it when the bass goes down a tone. */
const SPICE = { rise: .36, sub: .5, fall: .62, full: .88, spread: .1 };

/* ------------------------------------------------------------------ changes: [beats, semitones over home, job]. Eight bars each. */
const A_PART = {
  major: [
    [[8, 0, "I"], [4, 11, "h"], [4, 4, "V"], [8, 9, "m"], [4, 2, "m"], [4, 7, "V"]],
    [[8, 0, "I"], [8, 8, "IV"], [8, 2, "m"], [4, 7, "s"], [4, 7, "V"]],
    [[8, 0, "I"], [4, 10, "V"], [4, 9, "V"], [8, 2, "m"], [4, 8, "V"], [4, 7, "V"]],
    [[4, 4, "m"], [4, 3, "o"], [4, 2, "m"], [4, 7, "V"], [4, 0, "I"], [4, 9, "m"], [4, 2, "m"], [4, 7, "V"]],
    [[8, 0, "I"], [4, 5, "IV"], [4, 5, "i"], [4, 4, "m"], [4, 9, "V"], [4, 2, "m"], [4, 7, "V"]],
    [[4, 0, "I"], [4, 1, "o"], [4, 2, "m"], [4, 3, "o"], [4, 4, "m"], [4, 9, "V"], [4, 2, "m"], [4, 7, "V"]]],
  minor: [
    [[8, 0, "i"], [4, 9, "h"], [4, 8, "V"], [4, 5, "m"], [4, 10, "V"], [4, 2, "h"], [4, 7, "V"]],
    [[8, 0, "i"], [8, 1, "IV"], [4, 0, "i"], [4, 8, "IV"], [4, 2, "h"], [4, 7, "V"]],
    [[8, 0, "i"], [4, 7, "m"], [4, 0, "V"], [8, 5, "m"], [4, 8, "IV"], [4, 7, "V"]],
    [[8, 0, "i"], [4, 3, "IV"], [4, 2, "h"], [4, 1, "IV"], [4, 7, "V"], [4, 0, "i"], [4, 7, "V"]]] };
/* The middle part goes somewhere else and comes home on the last bar. */
const B_PART = {
  major: [
    [[4, 5, "m"], [4, 10, "V"], [8, 3, "IV"], [4, 8, "IV"], [4, 5, "i"], [4, 2, "m"], [4, 7, "V"]],
    [[4, 6, "h"], [4, 11, "V"], [8, 4, "m"], [4, 9, "m"], [4, 2, "V"], [4, 2, "m"], [4, 7, "V"]],
    [[8, 5, "IV"], [4, 5, "m"], [4, 10, "V"], [4, 4, "m"], [4, 9, "V"], [4, 2, "m"], [4, 7, "V"]],
    [[4, 10, "m"], [4, 3, "V"], [8, 8, "IV"], [4, 8, "m"], [4, 1, "V"], [4, 2, "m"], [4, 7, "V"]],
    [[4, 6, "m"], [4, 11, "V"], [4, 5, "m"], [4, 10, "V"], [4, 4, "m"], [4, 9, "V"], [4, 2, "m"], [4, 7, "V"]]],
  minor: [
    [[4, 5, "m"], [4, 10, "V"], [8, 3, "IV"], [4, 3, "m"], [4, 8, "V"], [4, 1, "IV"], [4, 7, "V"]],
    [[8, 0, "I"], [4, 1, "o"], [4, 2, "m"], [4, 7, "V"], [4, 4, "m"], [4, 2, "h"], [4, 7, "V"]],
    [[8, 5, "m"], [8, 10, "V"], [4, 8, "IV"], [4, 6, "o"], [8, 7, "V"]]] };
const INTRO = { major: [[8, 0, "I"], [4, 2, "m"], [4, 7, "V"]], minor: [[8, 0, "i"], [4, 2, "h"], [4, 7, "V"]] };
const TAG = { major: [[[4, 4, "m"], [4, 9, "V"], [4, 2, "m"], [4, 7, "V"]], [[4, 0, "I"], [4, 3, "o"], [4, 2, "m"], [4, 7, "V"]]], minor: [[[4, 0, "i"], [4, 8, "V"], [4, 2, "h"], [4, 7, "V"]], [[4, 3, "IV"], [4, 0, "V"], [4, 5, "m"], [4, 7, "V"]]] };
/* The last chord rings for two bars; the two bars after it are the way into the next song's key. */
const LAST = { major: [[8, 0, "I"]], minor: [[8, 0, "i"]] }, WAY = { major: [[4, 2, "m"], [4, 7, "V"]], minor: [[4, 2, "h"], [4, 7, "V"]] };
/* The next song: [semitones from this home, mode]. All share most of their notes with this one, or its home note. */
const NEXT = { major: [[5, "major"], [7, "major"], [9, "minor"], [2, "minor"], [4, "minor"], [0, "minor"]], minor: [[3, "major"], [0, "major"], [8, "major"], [5, "minor"], [7, "minor"]] };

/* ------------------------------------------------------------------ form, in cells of two bars. The knob cannot change it.
   lead: which of the song's two lead voices plays, 0 for none. tune: a, b or solo. */
const FORM = [
  { sec: "intro",  cells: 2, part: "intro", tune: "",     lead: 0, drums: .6 },
  { sec: "A",      cells: 4, part: "A",     tune: "a",    lead: 1, drums: .85 },
  { sec: "A",      cells: 4, part: "A",     tune: "a",    lead: 1, drums: 1 },
  { sec: "B",      cells: 4, part: "B",     tune: "b",    lead: 2, drums: .7 },
  { sec: "A",      cells: 4, part: "A",     tune: "a",    lead: 1, drums: 1 },
  { sec: "solo",   cells: 4, part: "A",     tune: "solo", lead: 2, drums: 1 },
  { sec: "solo",   cells: 4, part: "A",     tune: "solo", lead: 2, drums: 1.05 },
  { sec: "B",      cells: 4, part: "B",     tune: "",     lead: 0, drums: .7 },
  { sec: "A",      cells: 4, part: "A",     tune: "a",    lead: 1, drums: 1 },
  { sec: "B",      cells: 4, part: "B",     tune: "b",    lead: 2, drums: .75 },
  { sec: "A",      cells: 4, part: "A",     tune: "a",    lead: 1, drums: 1 },
  { sec: "tag",    cells: 2, part: "tag",   tune: "",     lead: 0, drums: .9 },
  { sec: "ending", cells: 2, part: "end",   tune: "",     lead: 0, drums: .55 }];
const LONG = FORM.reduce((a, f) => a + f.cells, 0);
/* Quarter notes a minute; felt in two. The pace knob goes from LO to HI. */
const PACE = { lo: 120, hi: 145 };

/* ------------------------------------------------------------------ rhythm. One character an eighth, two bars.
   X always, x from a little breeze, o from more, * only in a strong one, . nothing. */
const NEED = { X: 0, x: .26, o: .52, "*": .76 };
/* Each groove is one side of the bossa pattern: the stick and the guitar's chords belong together. fit: the last eighth of a bar takes
   the next bar's chord, so a chord there pulls the change forward. */
const GROOVES = [
  { stick: "X..X..x...X..x..", comp: ["X.xx..X.o.X..x.X", "X..X.oX..*X.x..X"] },
  { stick: "X..x..X...X..X..", comp: ["X.x..X.x..X.x..X", "x..X..X.o.X.x.*X"] },
  { stick: "..X..x..X..X..x.", comp: ["..X..x.X..X.o.xX", "X.x..X.X.o.X..xo"] },
  { stick: "..x..X..X..x..X.", comp: ["x..X.x.X..X..o.X", "..X.x..X*.X.x..X"] },
  { stick: "X..X...x..X..x..", comp: ["X..X.x.X..x..X.o", "X.o.x..X..X..x.X"] }];
/* The middle part: the hand opens the chord, one string at a time (1 low, 2 middle, 3 high). */
const ROLLS = ["X..1.23.X..2.31.", "X.1.2.3.X..3.2.1", "X..2.3.1x.2.3..2"];
/* thumb: 0 the root, 5 the fifth. The first of each bar is always there. */
const THUMB = [[0, 0, 1, 0], [4, 5, .8, .2], [8, 0, .94, 0], [12, 5, .8, .34]];
/* The double bass: a long note on one and three, and the short one before each that leans into it. */
const BASS = [[0, 3, "root", 1, 0], [3, 1, "into", .6, .5], [4, 3, "fifth", .9, .16], [7, 1, "next", .68, .36], [8, 3, "root", .96, 0], [11, 1, "into", .58, .62], [12, 3, "fifth", .9, .1], [15, 1, "next", .7, .3]];
const KICK = "X..oX..xX..oX..x", HATS = ["7353635473536355", "6354725363547253"], SHAKES = ["5274527352745274", "6253627462536274"];
/* Hands are not machines. Per instrument: ms late on average, ms either way, and how much the level wanders. The lead sits back. */
const HAND = { gtr: [2, 5, .07], thumb: [0, 3, .05], bass: [3, 4, .05], stick: [5, 4, .08], kick: [2, 3, .06], hat: [3, 5, .12], shk: [4, 6, .12], lead: [14, 9, .06], ep: [8, 6, .06] };
/* The three fingers: they land one after the other, low string first, this many ms apart, and are not equally strong. */
const FINGERS = { gap: [3, 9], level: [.86, .8, 1], strum: [16, 26] };

/* ------------------------------------------------------------------ tunes, written by hand: four cells of [start, length, step].
   Steps are steps of the home scale, 0 the home note, 7 the octave. The seed picks one; it never writes a note. Each note then goes to
   the nearest one that fits the chord under it (fit, below), which is what makes a repeated phrase change colour as the chords move. */
const TUNES = {
  a: [
    [[[2, 2, 4], [4, 3, 5], [7, 6, 4]], [[2, 2, 3], [4, 3, 4], [7, 6, 2]], [[2, 2, 2], [4, 3, 3], [7, 3, 5], [11, 4, 4]], [[3, 3, 3], [6, 7, 1]]],
    [[[0, 3, 6], [3, 3, 5], [6, 7, 4]], [[0, 3, 5], [3, 3, 4], [6, 7, 3]], [[0, 3, 4], [3, 3, 3], [6, 3, 2], [9, 5, 4]], [[3, 2, 3], [5, 2, 1], [7, 6, 2]]],
    [[[1, 1, 2], [3, 1, 2], [5, 3, 4], [9, 5, 6]], [[1, 1, 2], [3, 1, 2], [5, 3, 3], [9, 5, 5]], [[1, 1, 1], [3, 1, 1], [5, 3, 3], [9, 3, 4], [13, 2, 5]], [[0, 8, 4]]],
    [[[3, 2, 0], [5, 6, 7], [12, 3, 6]], [[0, 6, 5], [11, 2, 4], [13, 2, 5]], [[3, 2, -1], [5, 6, 6], [12, 3, 5]], [[0, 7, 4]]],
    [[[6, 2, 4], [8, 2, 6], [10, 5, 8]], [[6, 2, 7], [8, 6, 5]], [[6, 2, 3], [8, 2, 5], [10, 5, 7]], [[6, 2, 6], [8, 6, 4]]],
    [[[2, 1, 4], [3, 1, 5], [4, 5, 4], [11, 4, 2]], [[2, 1, 3], [3, 1, 4], [4, 5, 3], [11, 4, 1]], [[2, 1, 4], [3, 1, 5], [4, 5, 6], [11, 4, 4]], [[2, 3, 3], [5, 7, 2]]],
    [[[0, 6, 4], [7, 6, 2]], [[3, 3, 3], [6, 7, 5]], [[0, 6, 3], [7, 6, 1]], [[3, 3, 2], [6, 7, 4]]],
    [[[5, 2, 2], [7, 4, 4], [13, 2, 3]], [[5, 2, 1], [7, 6, 3]], [[5, 2, 2], [7, 3, 4], [10, 4, 6]], [[3, 3, 5], [6, 7, 4]]]],
  b: [
    [[[0, 9, 7], [11, 4, 6]], [[0, 9, 5]], [[0, 9, 6], [11, 4, 5]], [[0, 6, 4], [8, 6, 5]]],
    [[[3, 4, 2], [8, 6, 4]], [[3, 4, 3], [8, 6, 6]], [[3, 4, 4], [8, 6, 7]], [[3, 4, 5], [8, 6, 3]]],
    [[[0, 4, 8], [4, 4, 7], [8, 6, 5]], [], [[0, 4, 7], [4, 4, 6], [8, 6, 4]], [[6, 8, 6]]],
    [[[4, 3, 1], [7, 7, 3]], [[4, 3, 2], [7, 7, 4]], [[4, 3, 3], [7, 7, 5]], [[4, 9, 4]]]],
  solo: [
    [[[2, 1, 4], [3, 1, 5], [4, 1, 6], [5, 3, 7], [9, 1, 6], [10, 4, 4]], [[6, 2, 5], [8, 1, 4], [9, 5, 2]], [[2, 1, 2], [3, 1, 3], [4, 1, 4], [5, 1, 5], [6, 4, 6], [12, 3, 4]], [[1, 2, 5], [3, 6, 4]]],
    [[[3, 1, 7], [4, 1, 6], [5, 2, 5], [7, 5, 4]], [[3, 1, 6], [4, 1, 5], [5, 2, 4], [7, 5, 2]], [[0, 2, 4], [2, 1, 5], [3, 2, 6], [5, 1, 7], [6, 5, 8]], [[5, 2, 7], [7, 6, 5]]],
    [[[0, 1, 2], [1, 1, 4], [2, 4, 6], [8, 1, 5], [9, 1, 4], [10, 4, 5]], [[4, 9, 4]], [[0, 1, 1], [1, 1, 3], [2, 4, 5], [8, 1, 4], [9, 1, 3], [10, 4, 2]], [[3, 2, 3], [5, 8, 4]]],
    [[[6, 1, 4], [7, 1, 6], [8, 6, 8]], [[0, 2, 7], [2, 2, 6], [4, 7, 4]], [[6, 1, 3], [7, 1, 5], [8, 6, 7]], [[0, 2, 6], [2, 2, 5], [4, 8, 4]]],
    [[[1, 1, 5], [3, 1, 5], [5, 1, 5], [7, 6, 6]], [[1, 1, 4], [3, 1, 4], [5, 1, 4], [7, 6, 2]], [[2, 2, 3], [4, 2, 5], [6, 2, 6], [8, 6, 7]], [[5, 8, 5]]],
    [[[3, 3, 8], [6, 1, 7], [7, 1, 6], [8, 6, 5]], [[10, 1, 4], [11, 1, 3], [12, 3, 5]], [[3, 3, 7], [6, 1, 6], [7, 1, 5], [8, 6, 4]], [[6, 1, 2], [7, 7, 4]]]] };
const SCALE = { major: [0, 2, 4, 5, 7, 9, 11], minor: [0, 2, 3, 5, 7, 9, 10] };
/* The lead voices and where each one's home note may lie. */
const LEADS = { flute: { low: 65 }, mute: { low: 62 }, ep: { low: 63 } }, PAIRS = [["flute", "ep"], ["mute", "flute"], ["flute", "mute"], ["ep", "flute"], ["mute", "ep"]];

/* ------------------------------------------------------------------ rule 1: every chord is a shape a left hand can hold.
   Six strings; the thumb takes the root on one of the low three, the fingers take three of the others, at most one skipped. */
const STRINGS = [40, 45, 50, 55, 59, 64], HANDS = [[0, [2, 3, 4]], [0, [3, 4, 5]], [1, [2, 3, 4]], [1, [2, 3, 5]], [1, [3, 4, 5]], [2, [3, 4, 5]]], grips = {};
function gripsFor(rootPc, name) { const id = rootPc + name; if (grips[id]) return grips[id]; const C = CHORDS[name], out = [], set = C.tones.map(t => pc(rootPc + t)), must = C.need.map(t => pc(rootPc + t));
  for (const reach of [3, 4]) { if (out.length > 2) break; for (const [b, f] of HANDS) for (let bf = 0; bf < 14; bf++) { if (pc(STRINGS[b] + bf) !== rootPc) continue;
    const at = f.map(s => { const l = []; for (let x = 0; x < 15; x++) if (set.includes(pc(STRINGS[s] + x))) l.push(x); return l; });
    for (const x of at[0]) for (const y of at[1]) for (const z of at[2]) { const down = [bf, x, y, z].filter(q => q), lo = Math.min(...down, 99), hi = Math.max(...down, 0); if (down.length && hi - lo > reach || down.length < 4 && hi > 5) continue;
      const n = [STRINGS[f[0]] + x, STRINGS[f[1]] + y, STRINGS[f[2]] + z], p = n.map(pc), bass = STRINGS[b] + bf; if (n[1] - n[0] < 2 || n[2] - n[1] < 2 || new Set(p).size < 3 || !must.every(m => p.includes(m)) || n[0] < 50 || n[2] > 72 || n[0] - bass < 3) continue;
      if ([[0, 1], [1, 2], [0, 2]].some(([i, j]) => pc(n[j] - n[i]) === 1)) continue; if (out.some(o => o.notes.join() === n.join() && o.bass === bass)) continue; out.push({ bass, notes: n, short: C.best !== undefined && !p.includes(pc(rootPc + C.best)), strings: [b, ...f], frets: [bf, x, y, z], at: down.length ? lo : 0 }); } } }
  return grips[id] = out; }
/* The thumb's other note: the fifth, or the flat fifth of a chord that has one, or the root again if a fifth would rub. */
const fifthOf = (rootPc, name) => { const t = CHORDS[name].tones; return t.includes(8) || t.includes(6) && t.includes(4) ? 0 : t.includes(6) ? 6 : 7; };

/* ------------------------------------------------------------------ rule 2: voice leading.
   Of all the ways to hold a row of chords, take the row in which the fingers move least, counting the top string half again as much
   (it is the one you hear), staying near the middle of the neck. Searched over the whole row at once, not chord by chord. */
const away = g => Math.abs(g.notes[2] - 63.5) * .3 + (g.at > 7 ? (g.at - 7) * .6 : 0) + (g.short ? 5 : 0);
/* A song always opens on the most central shape of its first chord, so that the song before it knows where to land. */
function lead(chords) { let was = null; const rows = [];
  for (const c of chords) { let l = gripsFor(c.root, c.name); if (c.opens) l = [l.reduce((a, g) => away(g) < away(a) ? g : a)]; const row = l.map(g => { const top = g.notes[2], own = away(g); let best = 0, from = -1; if (was) { best = 1e9; was.forEach((w, k) => { const d = Math.abs(g.notes[0] - w.g.notes[0]) + Math.abs(g.notes[1] - w.g.notes[1]) + Math.abs(g.notes[2] - w.g.notes[2]) * 1.5 + Math.max(0, Math.abs(top - w.g.notes[2]) - 4) * 6 + Math.abs(g.at - w.g.at) * .25 + w.cost; if (d < best) { best = d; from = k; } }); } return { g, cost: best + own, from }; }); rows.push(row); was = row; }
  let k = 0; const last = rows[rows.length - 1]; last.forEach((r, i) => { if (r.cost < last[k].cost) k = i; }); for (let i = rows.length - 1; i >= 0; i--) { chords[i].grip = rows[i][k].g; k = rows[i][k].from; } return chords; }

/* ------------------------------------------------------------------ rule 3: a written tune over these chords.
   A long note must be one the chord can hold, and never a semitone over a note of the chord. A short one may pass. Among the notes that
   are allowed, take the row that stays closest to what is written and keeps its ups, downs and repeats. */
const rubs = (k, C) => C.tones.some(t => pc(k - t) === 1);
function fit(notes, chords, home, mode, cellOf) { const S = SCALE[mode], pitch = st => home + 12 * Math.floor(st / 7) + S[(st % 7 + 7) % 7];
  let was = null; const rows = [];
  notes.forEach(([at, len, st]) => { const want = pitch(st), over = chords.filter(c => { const a = Math.max(at, c.at - 1), b = Math.min(at + len, c.at + c.len); return b - a >= (len > 1 ? 1.5 : .5) && (len > 1 || c.at <= at); }), long = len > 1, prev = rows.length ? notes[rows.length - 1] : null, row = [];
    for (let p = Math.max(60, want - 4); p <= want + 4; p++) { if (!over.every(c => { const k = pc(p - c.root), C = CHORDS[c.name]; return long ? C.hold.includes(k) && !rubs(k, C) && !(p < 74 && C.tones.some(t => pc(t - k) === 1)) : C.pass.includes(k); })) continue;
      const own = Math.abs(p - want) * 1.2 + (over.some(c => pc(p - c.root) === 0) && long ? .5 : 0); let best = 0, from = -1;
      if (was && was.length) { best = 1e9; const w = pitch(prev[2]); was.forEach((q, k) => { const a = Math.sign(want - w), b = Math.sign(p - q.p), d = q.cost + (a === b ? 0 : a === 0 || b === 0 ? 1.6 : 5) + Math.max(0, Math.abs(p - q.p) - 9) * .8 + Math.abs((p - q.p) - (want - w)) * .3; if (d < best) { best = d; from = k; } }); }
      row.push({ p, cost: best + own, from }); }
    rows.push(row); was = row; });
  /* (a chord may be pushed an eighth ahead of its bar, so a long note answers to it from there) */
  /* a note with nowhere to go is left out */
  const out = []; let k = -1; for (let i = rows.length - 1; i >= 0; i--) { const r = rows[i]; if (!r.length) { k = -1; continue; } if (k < 0) { k = 0; r.forEach((x, j) => { if (x.cost < r[k].cost) k = j; }); } out.unshift([...notes[i].slice(0, 2), r[k].p]); k = r[k].from; } return out; }

/* ------------------------------------------------------------------ a song, and the songs after it, from one seed */
function where(n) { const trip = Math.floor(n / LONG); let p = n - trip * LONG, f = 0, from = trip * LONG; while (p >= FORM[f].cells) { p -= FORM[f].cells; from += FORM[f].cells; f++; } return { trip, block: f, pos: p, from, cells: FORM[f].cells, ...FORM[f] }; }
function Song(seed) { seed = seed >>> 0; const R = rng(seed), of = (q, l) => l[q() * l.length | 0], bpm = PACE.lo + 6 + (R() * 15 | 0);
  const sub = (...k) => { let h = seed | 0; for (const x of k) h = Math.imul(h ^ x + 0x51ED, 0x9E3779B1) ^ h >>> 13; return rng(h); };
  /* what the dice decide for each song of the seed */
  const memo = {}, trip = c => memo[c] || (memo[c] = (() => { const q = sub(1, c), P = c ? trip(c - 1) : null, first = q() < .58 ? "major" : "minor", k0 = q() * 12 | 0, other = (l, not) => { let x; do x = of(q, l); while (x === not && l.length > 1); return x; };
    const mode = P ? P.next[1] : first, key = P ? pc(P.key + P.next[0]) : k0, s1 = of(q, TUNES.solo), g1 = of(q, GROOVES);
    return { mode, key, next: of(q, NEXT[mode]), A: other(A_PART[mode], P && P.A), B: other(B_PART[mode], P && P.B), tag: of(q, TAG[mode]), a: other(TUNES.a, P && P.a), b: other(TUNES.b, P && P.b), solos: [s1, other(TUNES.solo, s1)], groove: g1, roll: of(q, ROLLS), hats: of(q, HATS), shake: of(q, SHAKES), leads: other(PAIRS, P && P.leads), turn: Array.from({ length: 40 }, () => q()) }; })());

  /* the written changes with this much spice: a list of { at, len (in eighths), root, name, job } */
  function changes(row, key, spice, turn, then) { const out = [], n = row.length, at0 = i => { let t = 0; for (let j = 0; j < i; j++) t += row[j][0] * 2; return t; };
    row.forEach(([beats, r, job], i) => { const nx = row[i + 1] || then, nextRoot = nx[1], u = turn[(i * 7 + r) % turn.length] * SPICE.spread, s = spice - u, len = beats * 2, at = at0(i), root = pc(key + r), step = pc(nextRoot - r), minorNext = "mih".includes(nx[2]);
      const kind = job === "V" && step === 5 && minorNext ? "v" : job, col = (half, extra = 0) => { let c = COLOURS[kind][0]; for (const x of COLOURS[kind]) if (s + extra >= x[0]) c = x; return c[1 + half]; }, add = (a, l, ro, name, j = kind) => out.push({ at: a, len: l, root: pc(ro), name, job: j });
      const bars = len / 8, body = (a, l) => { for (let b = 0; b < l; b += 8) add(a + b, Math.min(8, l - b), root, col(b / 8 & 1)); };
      if (job === "V" && step === 5 && s >= SPICE.full) { body(at, len - 8); add(at + len - 8, 8, root + 6, "9#11", "sub"); }
      else if (job === "V" && step === 5 && s >= SPICE.sub) { if (bars > 1) body(at, len - 8); add(at + len - 8, 4, root, col(0)); add(at + len - 4, 4, root + 6, "9#11", "sub"); }
      else if (step === 2 && job !== "V" && job !== "o" && s >= SPICE.rise) { if (bars > 1) body(at, len - 8); add(at + len - 8, 4, root, col(bars > 1 ? 1 : 0)); add(at + len - 4, 4, root + 1, "dim", "o"); }
      else if (step === 10 && job === "m" && nx[2] === "m" && s >= SPICE.fall) { if (bars > 1) body(at, len - 8); add(at + len - 8, 4, root, col(0)); add(at + len - 4, 4, root - 1, "m9", "fall"); }
      else body(at, len); }); return out; }

  /* the whole song at one spice: chords, how they are held, and the tunes set on them */
  const plans = new Map(); function plan(c, spice) { const id = c + ":" + spice; let P = plans.get(id); if (P) { plans.delete(id); plans.set(id, P); return P; }
    const T = trip(c), N = trip(c + 1), rows = { intro: INTRO[T.mode], A: T.A, B: T.B, tag: T.tag }, all = [], secs = []; let at = 0;
    FORM.forEach((f, i) => { let list; /* every part is heard as on its way home, so that the same part always has the same chords and its tune comes back as it was */
      if (f.part === "end") { const home = N.mode === "major" ? "I" : "i"; list = [...changes(LAST[T.mode], T.key, spice, T.turn, [4, 0, "x"]), ...changes(WAY[N.mode], N.key, spice, T.turn, [8, 0, home]).map(x => ({ ...x, at: x.at + 16 }))]; }
      else list = changes(rows[f.part], T.key, spice, T.turn, LAST[T.mode][0]);
      const lay = l => l.map(([s, d, k], j) => [s, d, k]), whole = t => t.flatMap((cell, j) => cell.map(([s, d, k]) => [s + 16 * j, d, k])); let tune = [], voice = "";
      if (f.tune) { voice = T.leads[f.lead - 1]; const home = LEADS[voice].low + pc(T.key - LEADS[voice].low) - (pc(T.key - LEADS[voice].low) > 8 ? 12 : 0), t = f.tune === "solo" ? T.solos[i & 1] : T[f.tune]; tune = fit(lay(whole(t)), list, home, T.mode); }
      secs.push({ list, tune, voice, at }); for (const x of list) all.push({ ...x, at: x.at + at }); at += f.cells * 16; });
    const nextFirst = changes(INTRO[N.mode], N.key, spice, N.turn, N.A[0])[0]; all.push({ ...nextFirst, at, ghost: true, opens: true }); all[0].opens = true; lead(all); P = { all, secs, length: at }; plans.set(id, P); if (plans.size > 8) plans.delete(plans.keys().next().value); return P; }

  /* spice is taken in tenths, so a slow turn of the knob makes a handful of versions, not hundreds */
  function cell(n, spice = .5) { spice = Math.round(clamp(spice, 0, 1) * 10) / 10; const w = where(n), T = trip(w.trip), P = plan(w.trip, spice), S = P.secs[w.block], base = S.at + w.pos * 16, q = sub(2, n), ev = Array.from({ length: 16 }, () => []), over = (a, b) => a + q() * (b - a);
    const now = s => { let c = P.all[0]; for (const x of P.all) { if (x.at > base + s) break; c = x; } return c; }, next = c => P.all[P.all.indexOf(c) + 1] || c, endOf = c => c.at + c.len - base;
    const { sec, pos, drums } = w, lastCell = pos === w.cells - 1, open = sec === "B", end = sec === "ending", ring = end && pos === 0;
    const put = (s, ins, m, d, v, need, who, extra) => { const [late, wide, wander] = HAND[who || ins]; ev[s].push([ins, m, +d.toFixed(2), +clamp(v * (1 + (q() - .5) * 2 * wander), 0, 1).toFixed(3), +(late + (q() - .5) * 2 * wide).toFixed(1), need || 0, extra]); };
    /* ---- the guitar: thumb, then fingers ---- */
    for (const [s, what, v, need] of THUMB) { if (ring && s) continue; const c = now(s), fresh = c.at === base + s, k = what && !fresh ? fifthOf(c.root, c.name) : 0, g = c.grip; let m = g.bass; const str = g.strings[0]; let on = str;
      if (k) { const down = m - (12 - k), up = m + k; if (str > 0 && down >= STRINGS[str - 1]) { m = down; on = str - 1; } else if (str === 0 && up >= STRINGS[1] && !g.strings.slice(1).includes(1)) { m = up; on = 1; } }
      put(s, "thumb", m, ring ? 14 : Math.min(3.6, endOf(c) - s), v * (open ? .92 : 1), fresh ? 0 : need, "thumb", on); }
    const comp = ring ? "X..............." : open ? T.roll : T.groove.comp[(pos + (w.block & 1)) & 1], hits = [...comp].map((x, s) => [x, s]).filter(x => x[0] !== ".");
    hits.forEach(([x, s], i) => { let c = now(s); const push = endOf(c) - s <= 1 && !open; if (push) c = next(c); const until = (hits[i + 1] ? hits[i + 1][1] : 16 + hits[0][1]) - s, stop = push ? 9 : endOf(c) - s, g = c.grip, one = "123".indexOf(x);
      if (one >= 0) { put(s, "gtr", [g.notes[one]], Math.min(5, stop), .8, .1 + .2 * (s & 1), "gtr", { strings: [g.strings[one + 1]], lag: [0], lv: [1] }); return; }
      const gap = end || open ? over(...FINGERS.strum) : over(...FINGERS.gap), acc = s === 7 || s === 15 ? 1 : s & 1 ? .92 : .84; put(s, "gtr", g.notes, ring ? 13 : Math.min(until - .12, open ? 6 : 2.7, stop), acc * (open ? .9 : 1), NEED[x], "gtr", { strings: g.strings.slice(1), lag: [0, +gap.toFixed(1), +(gap * over(1.8, 2.3)).toFixed(1)], lv: FINGERS.level.map(l => +(l * over(.94, 1.06)).toFixed(3)) }); });
    /* ---- the double bass: rests while the first bars are the guitar's ---- */
    if (!(sec === "intro" && pos === 0)) for (const [s, d, what, v, need] of BASS) { if (ring && s) continue; let c = now(s); const low = r => 28 + pc(r - 28), root = low(c.root), k = fifthOf(c.root, c.name), fifth = k ? (root + k <= 43 ? root + k : root + k - 12) : root; let m = root;
      if (what === "fifth") m = c.at === base + s ? root : fifth; else if (what === "next" || what === "into") { const c2 = now(s + 1), r2 = s === 15 ? P.all.find(x => x.at === base + 16) || c2 : c2; m = what === "next" || r2 !== c ? low(r2.root) : fifth; }
      put(s, "bass", m, ring ? 13 : Math.min(d - .15, Math.max(.8, endOf(c) - s)), v, need, "bass"); }
    /* ---- drums: very quiet, the stick has the pattern ---- */
    const D = drums, turnUp = lastCell && (sec === "A" || sec === "solo" || sec === "tag");
    [...KICK].forEach((x, s) => { if (x !== "." && !(sec === "intro" && pos === 0) && !(ring && s)) put(s, "kick", 1, 1, (s % 8 ? s % 4 ? .5 : .72 : .85) * D, NEED[x] * .9); });
    if (!open && !end && !(sec === "intro" && pos === 0)) [...T.groove.stick].forEach((x, s) => { if (x !== ".") put(s, "stick", 1, 1, (x === "X" ? .95 : .72) * D, NEED[x]); });
    if (turnUp) put(14, "stick", 1, 1, .5 * D, .56);
    [...T.hats].forEach((x, s) => { if (sec !== "intro" && !ring) put(s, "hat", open ? 2 : 1, 1, x / 8 * D * (open ? .9 : 1), s & 1 ? .4 : .12); });
    [...T.shake].forEach((x, s) => { const v = x / 8 * D; put(s, "shk", 1, 1, v, s & 1 ? .2 : 0); if (!ring && !open) put(s, "shk", .5, 1, v * .5, .66); });
    /* ---- the lead, and the electric piano under the middle part ---- */
    for (const [a, d, m] of S.tune) { const s = a - w.pos * 16; if (s < 0 || s > 15) continue; const i = S.tune.findIndex(x => x[0] === a), nx = S.tune[i + 1], tied = nx && nx[0] - a - d < .5; put(s, S.voice, m, d - (tied ? .02 : .3), (w.tune === "solo" ? .9 : .94) * (d > 2 ? 1 : .88) * (w.block === 1 ? .94 : 1), 0, "lead", { tied: !!tied }); }
    if (open || end) P.all.forEach(c => { const s = c.at - base; if (s < 0 || s > 15 || c.ghost) return; put(s, "pad", c.grip.notes, Math.min(c.len - .3, 15), w.lead ? .62 : .82, .08, "ep"); });
    if (sec === "tag" && pos === 1) { const suits = (x, c) => CHORDS[c.name].hold.includes(pc(x - c.root)) && !rubs(pc(x - c.root), CHORDS[c.name]), c = now(10), c2 = now(13), row = [76, 75, 77, 74, 78, 73, 79, 72], long = row.find(x => suits(x, c) && suits(x, c2)), m = long || row.find(x => suits(x, c)); if (m) put(10, T.leads[0], m, long ? 4 : 1.8, .7, .3, "lead", { tied: false }); } /* one last note, over both chords if the dominant has been split in two */
    return { n, ...w, spice, ev, key: T.key, mode: T.mode, chords: P.all.filter(c => !c.ghost && c.at < base + 16 && c.at + c.len > base).map(c => ({ at: Math.max(0, c.at - base), len: Math.min(16, c.at + c.len - base) - Math.max(0, c.at - base), root: c.root, name: c.name, job: c.job, grip: c.grip, starts: c.at >= base })) }; }
  return { seed, bpm, cell, trip, where, plan, key: trip(0).key, mode: trip(0).mode }; }

const NAMES = "C Db D Eb E F Gb G Ab A Bb B".split(" ");
const Score = { Song, rng, pc, where, gripsFor, fifthOf, fit, lead, NAMES, CHORDS, WANTED, COLOURS, SPICE, A_PART, B_PART, INTRO, TAG, LAST, WAY, NEXT, FORM, LONG, PACE, NEED, GROOVES, ROLLS, THUMB, BASS, KICK, HATS, SHAKES, HAND, FINGERS, TUNES, SCALE, LEADS, PAIRS, STRINGS };
if (typeof module === "object" && module.exports) module.exports = Score; else root.Score = Score;
})(typeof globalThis === "object" ? globalThis : this);
