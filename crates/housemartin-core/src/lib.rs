//! The rules of housemartin, with no input or output. The core reads a source and its settings
//! from file names and bytes that the caller gives it, so a binary can run it at compile time
//! and a port can wrap it.

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

mod error;
mod migration;
mod settings;
mod source;

pub use error::SourceError;
pub use migration::{Migration, Version};
pub use settings::{FormatVersion, Numbering, Settings};
pub use source::Source;
