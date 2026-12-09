# ptts 0.8.1, vendored with one change

`ptts-0.8.1/` is the `ptts` crate (Phonon text-to-speech runtime, https://github.com/gradium-ai/xn-ptts, tag `v0.8.1`,
commit `c59d579471b6fb5d90bff307ed109b55b6e2c294`) exactly as published on crates.io
(`ptts-0.8.1.crate`, SHA-256 `4e8958e0e00e45fd0bd134be96cf7630dc684c4d622ee37926db94b2fa24b730`), MIT OR Apache-2.0
(`ptts-0.8.1/LICENSE-MIT`, `ptts-0.8.1/LICENSE-APACHE`), with `Cargo.lock` and `.cargo_vcs_info.json` left out and one
line changed (`PATCH.diff`).

**The change.** On the CPU, ptts 0.8.1 runs the flow LM and the Mimi decoder on two threads, and the decoder decodes
"every latent the flow-LM has already queued in one call". How many that is depends on thread timing, and the decoder
is exact for any batch only in real numbers, not in floats: the same text, voice and seed gave PCM that differed in the
last bits from run to run (13 to 18 of 18 test clips differed, at 1 and at 14 threads). The patch makes the CPU path
decode each frame inline on the flow LM's thread, which ptts already does on Metal. With it, 18 of 18 clips were
bit-identical run to run and at 1, 4 and 14 threads on an Apple M4 Pro; on an Intel i7-4790 (x86_64) run to run, but
not between 1 and 8 threads, so `beatscript-speech` fixes the thread count at 1. The cost: about 3.6x real time instead
of about 10x on the M4 Pro, which is plenty for clips made ahead of playback.

**Upstream.** The clean fix is a `SynthBuilder` switch (`inline_decode(true)` or `deterministic(true)`); until ptts has
one, this copy stands in. To move to a newer ptts: vendor it the same way, re-apply the diff, run
`cargo test -p beatscript-speech --release -- --ignored` with the model in place (the determinism test).
