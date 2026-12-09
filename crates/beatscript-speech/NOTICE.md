# Notices: spoken samples

**Runtime.** `vendor/ptts-0.8.1/` is ptts 0.8.1 by Gradium (https://github.com/gradium-ai/xn-ptts, tag `v0.8.1`, commit
`c59d579471b6fb5d90bff307ed109b55b6e2c294`; crates.io `ptts-0.8.1.crate`, SHA-256
`4e8958e0e00e45fd0bd134be96cf7630dc684c4d622ee37926db94b2fa24b730`), licensed MIT OR Apache-2.0 (`vendor/ptts-0.8.1/LICENSE-MIT`,
`vendor/ptts-0.8.1/LICENSE-APACHE`). Modified: one line of `src/synth.rs`, `vendor/PATCH.diff` and `vendor/PATCH.md`.

**Model, not in this repository.** Phonon 31M English, `gradium/phonon-31m-en` on Hugging Face, revision
`8f7a37c94a4c58b04c8287300c53f11d2e208eae`: "The weights, tokenizer and voices in this repository are released under Apache 2.0"
(its README; its `LICENSE` is the Apache License 2.0, SHA-256 `c71d239df91726fc519c6eb72d318ec65820627232b2f796219e87dcf35d0ab4`).
`scripts/fetch-phonon.sh` downloads it with that `LICENSE` into the model directory, and nothing of it is redistributed from here.

**Voices, not in this repository.** `gradium/phonon-voices`, revision `0ee17205f254b5abc43b266c8a0f215565c352f7`, `license:
apache-2.0` in its README's metadata (the repository has no separate LICENSE file). The voice embeddings are fetched by
`scripts/fetch-phonon.sh`; their names and SHA-256 are in `crates/djlive/src/say.rs`.

Not used: the Phonon 40M models (CC BY-NC 4.0).

**Clips.** A spoken clip is the model's output for a program's text. The Apache-2.0 terms cover the weights; whether rendered
clips may be published as CC0 beside the program is an open decision (docs/beatscript/ext-say.md, "Not done").
