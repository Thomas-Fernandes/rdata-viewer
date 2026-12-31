//! Reads one of the vectors that were left out, or a part of it.

use std::io::Read;
use std::ops::Range;

use crate::decompress::Content;
use crate::error::Result;
use crate::memory::{LIMIT, Memory};
use crate::parser::{Items, texts};
use crate::reader::{Ascii, Binary, ByteReader};
use crate::sexp::sexptype::INT;
use crate::sexp::{Document, Encoding, Value};

/// A vector that was too long to be read with the others.
#[derive(Debug, Clone)]
pub struct Skipped {
    pub sexptype: u8,
    pub len: u64,
    pub(crate) source: Source,
}

/// Where the elements come from.
#[derive(Debug, Clone)]
pub(crate) enum Source {
    /// Position of the first one, in the decompressed file.
    File {
        offset: u64,
    },
    Sequence {
        start: f64,
        step: f64,
    },
    /// Strings made from numbers.
    Numbers {
        numbers: Box<Skipped>,
        scipen: i32,
    },
}

impl Document {
    /// Reads the elements of `range`, counted from 0, or those that exist.
    /// `file` is the file this document comes from, from its start.
    pub fn read_vector(
        &self,
        file: impl Read,
        vector: &Skipped,
        range: Range<u64>,
    ) -> Result<Value> {
        let end = range.end.min(vector.len);
        let range = range.start.min(end)..end;
        match &vector.source {
            Source::File { offset } => {
                let mut content = Content::new(file)?;
                let mut r = ByteReader::new(&mut content);
                r.skip(*offset)?;
                let (t, native) = (vector.sexptype, self.native);
                match self.encoding {
                    Encoding::Xdr => Items::new(Binary::xdr(r), 0).window(t, native, range),
                    Encoding::Binary => Items::new(Binary::native(r), 0).window(t, native, range),
                    Encoding::Ascii => Items::new(Ascii::new(r), 0).window(t, native, range),
                }
            }
            Source::Sequence { start, step } => {
                vector.sequence(*start, *step, range, &mut Memory::new(LIMIT))
            }
            Source::Numbers { numbers, scipen } => {
                let numbers = self.read_vector(file, numbers, range)?;
                texts(&numbers, *scipen, &mut Memory::new(LIMIT))
            }
        }
    }
}

impl Skipped {
    pub(crate) fn sequence(
        &self,
        start: f64,
        step: f64,
        range: Range<u64>,
        memory: &mut Memory,
    ) -> Result<Value> {
        let n = range.end - range.start;
        let at = |k: u64| start + step * k as f64;
        Ok(if self.sexptype == INT {
            Value::Integer(collect(n, range.map(|k| at(k) as i32), memory)?)
        } else {
            Value::Real(collect(n, range.map(at), memory)?)
        })
    }
}

fn collect<T>(n: u64, elements: impl Iterator<Item = T>, memory: &mut Memory) -> Result<Vec<T>> {
    let mut v = Vec::new();
    memory.reserve(&mut v, usize::try_from(n).unwrap_or(usize::MAX))?;
    v.extend(elements);
    Ok(v)
}
