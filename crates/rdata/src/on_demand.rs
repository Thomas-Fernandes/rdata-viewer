//! Reads vectors that were left out, or parts of them.

use std::io::{self, Read};
use std::ops::Range;

use crate::decompress::Content;
use crate::error::{Error, Result};
use crate::kept::Kept;
use crate::memory::{LIMIT, Memory};
use crate::parser::{Items, texts};
use crate::reader::{Ascii, Binary, ByteReader, Wire};
use crate::sexp::sexptype::INT;
use crate::sexp::{Document, Encoding, Value};

/// A long vector. Its values are in [`Document::kept`], or only in the file.
#[derive(Debug, Clone)]
pub struct Skipped {
    /// Where it is in the decompressed file, or where its description ends. No other
    /// vector has the same.
    pub offset: u64,
    pub sexptype: u8,
    pub len: u64,
    /// The first ten elements, or less: enough to say what it holds.
    pub first: Value,
    pub(crate) source: Source,
}

/// Where the elements come from.
#[derive(Debug, Clone)]
pub(crate) enum Source {
    /// The file, from the offset of the vector.
    File,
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

/// Elements to read in the file.
struct Place {
    offset: u64,
    range: Range<u64>,
    sexptype: u8,
    /// Its position in what the caller asked for.
    position: usize,
}

impl Document {
    /// Reads parts of vectors, in one pass over the file. Ranges are counted from
    /// 0 and cut to the elements that exist. Those of one vector cannot overlap.
    /// `file` is the file this document comes from, from its start.
    pub fn read_vectors(
        &self,
        file: impl Read,
        parts: &[(&Skipped, Range<u64>)],
    ) -> Result<Vec<Value>> {
        let mut memory = Memory::new(LIMIT);
        let mut values = Vec::new();
        let mut places = Vec::new();
        for (position, (vector, range)) in parts.iter().enumerate() {
            let end = range.end.min(vector.len);
            let range = range.start.min(end)..end;
            let stored = vector.stored();
            values.push(match stored.source {
                Source::Sequence { start, step } => {
                    stored.sequence(start, step, range, &mut memory)?
                }
                Source::File => {
                    places.push(Place {
                        offset: stored.offset,
                        range,
                        sexptype: stored.sexptype,
                        position,
                    });
                    Value::Null
                }
                Source::Numbers { .. } => Value::Null,
            });
        }
        if !places.is_empty() {
            places.sort_by_key(|place| (place.offset, place.range.start, place.range.end));
            let mut content = Content::new(file)?;
            let r = ByteReader::new(&mut content);
            match self.encoding {
                Encoding::Xdr => self.read_places(Binary::xdr(r), places, &mut values),
                Encoding::Binary => self.read_places(Binary::native(r), places, &mut values),
                Encoding::Ascii => self.read_places(Ascii::new(r), places, &mut values),
            }?;
        }
        for (value, (vector, _)) in values.iter_mut().zip(parts) {
            if let Source::Numbers { scipen, .. } = vector.source {
                *value = texts(value, scipen, &mut memory)?;
            }
        }
        Ok(values)
    }

    /// `places` are in the order of the file.
    fn read_places(&self, w: impl Wire, places: Vec<Place>, values: &mut [Value]) -> Result<()> {
        let mut kept = Kept::default();
        let mut items = Items::new(w, 0, &mut kept);
        items.set_native(self.native);
        // The vector that the last elements came from, and the next one in it.
        let mut last = (u64::MAX, 0);
        for place in places {
            if place.offset != last.0 {
                items.go_to(place.offset)?;
                last = (place.offset, 0);
            }
            let skipped = place.range.start.checked_sub(last.1);
            let skipped = skipped.ok_or_else(|| Error::Io(io::ErrorKind::InvalidInput.into()))?;
            let n = place.range.end - place.range.start;
            items.skip_elements(place.sexptype, skipped)?;
            if let Some(value) = values.get_mut(place.position) {
                *value = items.elements(place.sexptype, n)?;
            }
            last.1 = place.range.end;
        }
        Ok(())
    }
}

impl Skipped {
    /// What the file holds for this vector: itself, or the numbers its strings
    /// are made from.
    fn stored(&self) -> &Skipped {
        match &self.source {
            Source::Numbers { numbers, .. } => numbers,
            _ => self,
        }
    }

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
