//! scores: a music-notation compiler.
//!
//! Front ends parse a notation into the [`ir::Score`] tree; back ends emit a
//! notation from it. Built with `--features wasm`, the same API is exported to
//! JavaScript (see `src/wasm.rs`).

pub mod abc;
pub mod drums;
pub mod gm;
pub mod harmony;
pub mod ir;
pub mod midi;
pub mod musicxml;
pub mod schedule;

#[cfg(feature = "wasm")]
mod wasm;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
