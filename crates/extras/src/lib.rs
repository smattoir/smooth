//! What this fork adds to Smooth. Nothing here knows about the interface: how it looks is in `shell/src/extras`.
//!
//! It is a crate of its own so that the files of Smooth stay as they are, and a new version of it can be taken over by itself.
pub mod brush;
pub mod convert;
pub mod emoji;
pub mod encode;
pub mod kept;
pub mod lang;
pub mod look;
pub mod notes;
pub mod panes;
pub mod sound;
pub mod transfer;
pub mod translate;
pub mod walls;

pub use lang::xt;
