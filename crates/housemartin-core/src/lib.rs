//! The rules of housemartin, with no input or output. The core takes file names and bytes from
//! the caller, so a binary can run it at compile time and a port can wrap it. It reads a source
//! and its settings, and gives each migration its checksum and the statements of its up and of
//! its down.

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

mod error;
mod migration;
mod settings;
mod source;

pub use error::{SourceError, TextProblem};
pub use migration::{Checksum, Down, Migration, Statement, Version};
pub use settings::{FormatVersion, Numbering, Settings};
pub use source::Source;
