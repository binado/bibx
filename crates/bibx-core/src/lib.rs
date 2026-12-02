//! Model, identifiers, file discovery and operations behind the `bibx` CLI.
//!
//! Operations return plans (the new file text, what was removed) and never print or write;
//! the caller decides what to do with them. `add` and `remove` are byte-range splices of
//! the original text. [`fmt`](ops::fmt::fmt) rebuilds entry and `@string` spans and copies
//! every other byte.

#[cfg(feature = "arxiv")]
pub mod arxiv;
pub mod bibfile;
pub mod discover;
pub mod error;
pub mod identifier;
mod latex;
pub mod ops;
pub mod provider;
pub mod write;

pub use bibfile::{BibFile, LineEnding};
pub use discover::{Target, resolve_file};
pub use error::{Error, Result};
pub use identifier::{Identifier, Kind};
