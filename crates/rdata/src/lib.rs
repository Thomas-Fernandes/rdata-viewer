//! Reads R data files (`.rds`, `.RData`, `.rda`) without R.
//!
//! A value is the one R sees, or the file is refused. The file is read once,
//! forwards. [`read`] can leave long vectors out, and
//! [`Document::read_vectors`] then reads all or part of some of them.
//!
//! # Origin
//!
//! This crate started as a copy of [rdstream](https://github.com/HiroGitea/rdstream)
//! 0.1.0 by Hiro, which is MIT or Apache-2.0. We use it under the MIT licence,
//! in `LICENSE-MIT`. The parser, the encodings of the stream and the object
//! model come from there, corrected against files written by R. The
//! decompression and the reading on demand are ours.

mod decompress;
mod error;
mod memory;
mod number;
mod on_demand;
mod parser;
mod reader;
mod sexp;
mod text;

use std::io::Read;

pub use error::{Error, Path, Result, Step};
pub use on_demand::Skipped;
pub use sexp::{Cell, Document, Environment, Format, RObject, Value, sexptype};
pub use text::{Name, Strings, Text, TextEncoding};

/// Reads a file, compressed or not. Vectors of more than `largest` elements are
/// only described, as [`Value::Skipped`]. Lists, expressions and pairlists are
/// always read in full.
pub fn read(file: impl Read, largest: u64) -> Result<Document> {
    let mut content = decompress::Content::new(file)?;
    let document = parser::parse(&mut content, largest)?;
    content.verify()?;
    Ok(document)
}
