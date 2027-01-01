# genmix: measuring and calibrating the seeded generator's mix

The seeded generator (`crates/beatscript-api/src/generate_v5.rs`) writes its mix as plain text: velocities, deck trims, a
duck, a master level and drive. Nothing is rendered when a program is generated: `gen@N` is expanded by every player (the
browser's wasm, the Android app, the booth, the render farm), so generation stays pure arithmetic and a program's CID can
never depend on a renderer's float output. The numbers it uses were measured offline, with the tools here.

## The voice table (seeded@7)

`crates/beatscript-api/src/voice_levels.rs` is a generated, static table: for every (role, voice) the generator can pick
(`generate_v5::voice_roles()`), the voice's loudness on a fixed reference program, alone on its deck: at the role's working
velocity (`hi`, about what seeded@6 plays the role at), at half of it (`lo`), and at the working velocity an octave off
(`alt`, the role's other octave: seeded@6 plays the chords at oct 3 or 4 by key, and seeded@7 lifts some hooks to oct 6).

```
cargo build --release -p beatscript-cli
target/release/beatscript voice-levels                     # JSON lines, one per (role, voice)
target/release/beatscript voice-levels --write crates/beatscript-api/src/voice_levels.rs
target/release/beatscript voice-levels --check             # exit 1 when the engine's sound drifted from the table
```

The probe (`crates/beatscript-cli/src/voices.rs`, `PROBE = "voice-levels/2"`): key A minor, 120 BPM, four bars; a bass
figure on A1/A2, the pad's four chords held for a bar each, the same chords comped, a hook from A5, an arp of the chords;
measured whole with `listen` (integrated LUFS). The two velocities a doubling apart give the voice's level and how far its
velocity moves it: a muted pluck whose velocity mostly opens its filter gains 3 dB from a doubled velocity, a square lead 6,
so the same decibel of level takes a very different velocity on each. The working velocities (pad 10, comp and arp 20, hook
24, bass 120) are low enough that the engine's deck loudness stage, which lifts a deck alone to its target and no further,
does not flatten a loud voice's two levels into one; the bass already plays near full velocity, so it is measured (the drift
check hears it) but seeded@7 leaves its velocities as seeded@6 wrote them. The octave matters: a bright pluck an octave up is
6.6 dB quieter, a piano 1.2 dB louder.

seeded@7 sets each pitched part's velocities by plain arithmetic on that table (`Mix::voice_gain`):

1. `level` = the table's `alt` when the part sounds at the role's other octave (a drop 2's `octave(hook, 1)` sounds one
   over its `oct=`), else `hi`;
2. `slope = (hi - lo) / 6.02` (dB of level per dB of velocity, held to 0.3 .. 1);
3. `vel_db = (target(role) - level) / slope`, the velocity change that puts the voice at its role's target;
4. rounded to a half-decibel grid (-18 .. +24 dB) and looked up in a written-out table of gains (no `powf` at generation time);
5. the part's seeded@6 velocities times that gain (and the role's seeded@6 gain), rounded, held to 1 .. 127.

The targets (LUFS on the probe): pad -21, comp -22.5, hook -22, arp -22.5. (Lifting ambient's pad and arp 1.5 dB moved its
songs 0.1 LU: the engine's per-deck loudness stage takes it back, so that is not the lever for ambient's level.) They were calibrated with `measure.py --main`
over the 70 programs: the median voice of each role stays near its seeded@6 level, the hook's tail comes up out of the
buried range, and the harmony stays at or under the kick.

A voice that cannot reach its role's target even at velocity 127 (its level plus its slope times the role's headroom from the
working velocity to 127, more than 1.5 dB short) is not picked for that role (`Mix::reaches`, `Mix::cast`): the seed's draw
is unchanged and the role's first candidate that can reach takes its place. Today that is the muted pluck as a hook (acid's
seed 1 drew it, and in seeded@6 its hook sat 17 dB under the kick); as an arp it reaches and stays.

The drums keep seeded@6's velocities (kits are not in the table), and so does any voice the table lacks.

## The register rule (seeded@7)

seeded@6 puts the hook an octave over the chords, so in a key whose tonic is C..E (the pad at oct 4) and in dnb (its pad
lifted one more) the two are only an octave apart and share the 500 Hz .. 2 kHz band. seeded@7 keeps the chords (pad and
comp) at least two octaves under the hook (`separate`). The hook goes up (to oct 6 at most) when the genre has drums and the
hook's voice keeps its level an octave up (the table's `alt` no more than 2 dB under its `hi`); otherwise the chords come
down (to oct 3 at least): in ambient, and under a hook voice that fades up there (a bright pluck, an electric guitar, a
pluck, the muted pluck). What the hook's cap leaves short comes off the chords. The arp keeps the chords' seeded@6 octave.
Integer arithmetic on the key and the genre's family, and one comparison of two tabled numbers.

The rule was chosen by trying the candidates on seeded@6's main sections (lowering the chords everywhere, lifting the hook
everywhere, both, and a split by family) and then on whole songs. Lowering the chords takes them into the bass's 60-250 Hz:
with song, blues and jazz genres lowering, the whole-song bass/chord clashes in the low band went from 66 to 172. Lifting
every hook buried the voices that fade an octave up (country's and metal's electric guitar, dubstep's bright pluck, 8-13 dB
under the kick). Lifting the hooks that keep their level and lowering the chords under the rest left no main section with a
buried part and the low band where seeded@6 had it.

### The drift check

`beatscript voice-levels --check`, and the test `voices::tests::voice_levels_match_the_table` in `cargo test -p
beatscript-cli`, measure every (role, voice) again and fail when a level moved more than 0.75 dB from the table, or a voice
was added or dropped, naming each one and saying how to regenerate. It takes about a minute and a half (156
listens). When it fails the engine's sound has changed (a voice, a
filter, the loudness stage): regenerate the table, then re-run the calibration below. A new table that changes any
generated program is a new generator version, never an edit to seeded@7: the old versions must keep printing what they
printed.

## Measuring generated programs

`measure.py` runs `beatscript listen` over genlab's output:

```
cargo build --release -p beatscript-api --example genlab
target/release/examples/genlab gen --version 7 --seeds 1-3,51859 --lengths standard --out /tmp/v7
python3 tools/genmix/measure.py --bs target/release/beatscript --corpus /tmp/v7 --prefix v7 --out docs/genmix/seeded7-whole-song
python3 tools/genmix/measure.py --bs target/release/beatscript --corpus /tmp/v7 --prefix v7 --out /tmp/q --main   # quick: main sections only
```

With no list it takes the 70 programs the calibration uses (23 genres x seeds 1-3, and trance 51859). Whole-song mode
listens to the song once (master LUFS, true peak) and to every section with part renders (each part's LUFS and the clashes
by band); `--main` listens only to the main section as a program of its own, for quick iterations. It writes a JSON with
everything and a CSV with one row per (program, section, part), and prints the summary: buried parts, clashes by band, the
song loudness range and the worst true peak.

A part is buried when it is more than 8 dB under the kick. It counts against the target where it is meant to be heard: a
pitched part in a main section (verse, groove, chorus, drop, drop2, head, chorus2, solo) that has a kick. Clashes are
`listen`'s: two parts each putting a quarter or more of their power in one band, within 10 dB of the master there, for at
least a bar; the summary counts the chord/hook/arp pairs in the mid band and the kick/bass pairs in the sub band (the kick and
bass meeting in the low band, 60-250 Hz, is the punch of a kick and a bass line and is counted apart).

`measure.py --summarize OUT.json` recomputes the summary and the CSV from a JSON already measured.

What `listen` measures a part as: the program rendered with only that part on its deck. The engine brings a deck to its
loudness (up to +18 dB), so a quiet part alone reads louder than it plays in the mix; `beatscript export --format stems`
renders a part in place (the other lanes at level 0) and measures what the mix really plays. The two agree on the
direction; the PR for seeded@7 quotes both for the acid lead.

The tables measured for seeded@6 and seeded@7 are in `docs/genmix/`.

## Balance by genre (seeded@8)

seeded@7's parts sit at their roles' levels, and its songs still missed the genre targets (djrust's `fx::master_targets`): acid
had too little bass and too much above 2 kHz, trap was too dark, and in every genre two neighbouring sections were more than 6 LU
apart. `Balance::of(genre, family)` in `generate_v5.rs` holds seeded@8's corrections, all of them plain numbers: gains on a role's
velocities, a breakdown's chords and lead, the 303's octave, deck trims and a `mix { }` EQ.

```
scripts/balance-gate.sh                          # the gate: 23 genres, seeds 1 2 3 42 1234, whole songs; exit 1 when one is outside
scripts/balance-gate.sh --generator 7            # an older version, to compare
target/release/beatscript balance --genres acid --seeds 7,99 --write /tmp/songs
```

The mix is judged before the auto master, the loudness (-14 LUFS, 1 LU either way) and the true peak (-1 dBTP) after it.
`deploy/deploy.sh all` runs it when the generator, the language, the voices or the engine moved since the last deploy. CI runs
only the fast tests: rendering 115 songs is for a machine of one's own.

## The levels (seeded@9)

seeded@6 to seeded@8 say `master: drive 0.4`. It is no mastering touch: it is the DJ's distortion, a wave shaper on each whole deck (djrust
`tone_distortion`), which lifts a quiet signal by 13.6 dB and holds full scale to -9 dB. So every full section was flat on top, and the
parts sat where the shaper put them, not where their velocities did: in seeded@8's dnb and funk the hats were the loudest stem of the
drop. The auto master and the gate saw -14 LUFS, a tone inside the targets and a true peak under the ceiling.

seeded@9 has no drive and its own levels, `Clean::of(genre)`. They were fitted, not picked: the drop (or chorus, or head) of
seeds 1, 3 and 42 exported as stems (`beatscript export --format stems`), each stem's loudness against the kick's (drums) or the bass's
(music), and the velocity factors moved until they sat at these offsets (LU), then corrected by hand until the gate passed:

| | bass to kick | snare or clap to kick | hats to kick | chords to bass | hook to bass |
|---|---|---|---|---|---|
| club genres | -1.5 | -6 | -9 | -6.5 | -7.5 |
| dnb | +0.5 | -1 | -4.5 | -8 | -8 |
| dubstep, garage, trap | -1.5 | -3 | -7 | -5.5 | -7 |
| country, funk, lofi, synthwave | -0.5 | -3 | -6 | -6 | -5.5 |
| blues, bossa, jazz | 0 | -5 | -5.5 | -6 | -4.5 |

The gate also holds each full section's true peak at least 10 dB over its loudness (`gate.rs`, `PEAK_ROOM`): seeded@8 fails it in most
genres. (The targets' own bands are medians of seeded@7, distortion and all, so a clean mix sits near their edge in the sub: they are
due to be measured again.)

**A new generator version** passes the gate before it becomes the default: copy the constants under a new version, never edit a
shipped one (its programs are pinned), run the gate with `--generator N`, then also with seeds it was not tuned on. After it, measure
the `made` rows of `fx::master_targets` again.
