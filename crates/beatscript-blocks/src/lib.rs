//! BeatScript Blocks: a Scratch-like visual view of BeatScript 2, all of its logic in Rust. docs/blocks.md is the
//! contract: [`Workspace`] reads a program into pieces, lays them out as a backend-neutral [`DisplayList`], takes pointer
//! input and field edits, and writes the same canonical text (and so the same CID) back. The WASM package (`wasm`, on
//! wasm32) and the UniFFI object (`ffi`, with the `uniffi` feature) are thin wrappers over it.

pub mod api;
pub mod env;
pub mod codegen;
pub mod generated;
pub mod model;
pub mod build;
pub mod forms;
pub mod vocab;
pub mod catalogue;
pub mod snap;
pub mod layout;
pub mod metrics;
pub mod palette;
pub mod workspace;

#[cfg(feature = "uniffi")]
pub mod ffi;
#[cfg(target_arch = "wasm32")]
pub mod wasm;

pub use api::*;
pub use workspace::Workspace;

#[cfg(feature = "uniffi")]
uniffi::setup_scaffolding!("beatscript_blocks");
