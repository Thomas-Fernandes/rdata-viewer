//! Reads R data files (`.rds`, `.RData`, `.rda`) without R.
//!
//! A value is the one R sees, or the file is refused. The file is read forwards.
//! [`read`] can leave long vectors out, except those that a screen shows first,
//! and [`Document::read_vectors`] then reads all or part of the others.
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
mod kept;
mod memory;
mod number;
mod on_demand;
mod parser;
mod reader;
mod sexp;
mod text;

use std::io::{self, Read};

use kept::Kept;

pub use error::{Error, Path, Result, Step, grouped};
pub use on_demand::Skipped;
pub use sexp::{Cell, Document, Environment, Format, RObject, Value, sexptype};
pub use text::{Name, Strings, Text, TextEncoding};

/// Reads a file, compressed or not. Vectors of more than `largest` elements are
/// only described, as [`Value::Skipped`]. Lists, expressions and pairlists are
/// always read in full.
///
/// About `room` bytes of these vectors are in [`Document::kept`]: those at the top
/// of the file, the columns of data frames, and their names and levels.
///
/// `open` gives the file from its start, always with the same bytes. It is called
/// again when what is kept may be why the file is refused.
pub fn read<R: Read>(
    open: impl Fn() -> io::Result<R>,
    largest: u64,
    room: usize,
) -> Result<Document> {
    let read = |kept: &mut Kept| {
        let mut content = decompress::Content::new(open()?)?;
        let document = parser::parse(&mut content, largest, kept)?;
        content.verify()?;
        Ok(document)
    };
    let mut kept = Kept::new(room);
    match read(&mut kept) {
        Err(error) if kept.explains(&error) => {
            drop(kept);
            read(&mut Kept::default())
        }
        document => document,
    }
}
