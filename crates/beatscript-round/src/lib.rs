//! beatscript-round: audio -> BeatScript program, by analysis by synthesis. See docs/ROUNDTRIP.md.
//!
//! The forward model is `beatscript render` (deterministic, frame exact). Recovery proposes events by
//! correlating rendered single-note templates against the residual, then lets a re-render accept or reject
//! each proposal. Scoring is L0 (sample identical), L1 (`same_as`), L2 (the diff) for a render, and a
//! perceptual score per section for audio that is not one. `onset` reads a grid off any audio, `structure`
//! finds the repeats and sections, `song` writes them as BeatScript 2.

pub mod activity;
pub mod beatscript;
pub mod dynamics;
pub mod model;
pub mod onset;
pub mod perceptual;
pub mod recover;
pub mod rhythm;
pub mod score;
pub mod song;
pub mod sound;
pub mod spec;
pub mod structure;
pub mod tempomap;
pub mod timbre;
pub mod vel;
pub mod wav;
