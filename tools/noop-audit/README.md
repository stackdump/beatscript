# Silent no-op audit

Renders every language feature with and without it, offline and on the native page path, and lists what does not change the sound.

    cargo test --release -p beatscript-cli --test noop_audit --no-run
    python3 tools/noop-audit/cases.py tools/noop-audit/instruments.json > cases.jsonl
    python3 tools/noop-audit/run.py TEST_BINARY cases.jsonl out.jsonl 8 [GROUP_PREFIX...]
    python3 tools/noop-audit/compact.py cases.jsonl out.jsonl noops|page|measure [GROUP_PREFIX...]

`instruments.json` is the `instruments` data after the bossa box's voices (2026-12-31): refresh it when voices or kits change. `hand/` holds the second-context cases.
`NOOP_TRACE=1` prints when the runtime loads, plays and stops decks. The page loop is not faithful for a deck that joins or stops mid-song.
As a regression test it still needs an allow-list of the intended no-ops (see the 2026-12-22 report).
