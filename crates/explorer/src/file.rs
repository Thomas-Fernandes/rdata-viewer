//! The open file, and the long vectors read from it so far.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::io::{self, Read};
use std::mem;
use std::ops::Range;
use std::rc::Rc;

use rdata::{Document, Error, RObject, Skipped, Strings, Text, Value};

use crate::object::{self, Position, Variables};
use crate::vector::Format;
use crate::zone::Zone;

/// Opens the file from its start, as many times as needed.
pub type Open = Box<dyn Fn() -> io::Result<Box<dyn Read>>>;

/// Longer vectors are kept apart, or only read when they are shown.
pub const LONG: u64 = 10_000;
/// Elements that are always there, and enough for a preview.
pub const FIRST: u64 = 10;
/// Bytes of the vectors kept for the next windows.
const ROOM: usize = 1 << 30;

pub struct File {
    pub document: Document,
    /// The name of the one of the computer.
    zone: String,
    zones: RefCell<HashMap<String, Rc<Zone>>>,
    open: Open,
    /// The last ones used are at the end.
    kept: RefCell<Vec<Kept>>,
    /// How many bytes of them to keep.
    room: usize,
    /// By type and offset: a time has the offset of its seconds.
    formats: RefCell<HashMap<(&'static str, Key), Format>>,
    /// The variables of each environment, sorted.
    orders: RefCell<HashMap<usize, Rc<[Position]>>>,
}

/// The offset of a long vector, and some of its elements.
type Key = (u64, Range<u64>);

struct Kept {
    key: Key,
    values: Rc<Value>,
    /// The file is gone: these values cannot be read again.
    is_only_copy: bool,
}

impl Kept {
    fn holds(&self, (vector, range): &Key) -> bool {
        let (own, all) = &self.key;
        own == vector && all.start <= range.start && range.end <= all.end
    }
}

/// Elements of a vector: all of them, or those of one column of a matrix.
pub struct Elements<'a> {
    values: Values<'a>,
    range: Range<usize>,
}

enum Values<'a> {
    Here(&'a Value),
    Kept(Rc<Value>),
}

impl File {
    pub fn new(open: Open, zone: &str) -> rdata::Result<Self> {
        Self::with_room(open, zone, ROOM)
    }

    fn with_room(open: Open, zone: &str, room: usize) -> rdata::Result<Self> {
        let mut document = rdata::read(&open, LONG, room)?;
        let kept = mem::take(&mut document.kept).into_iter();
        let kept = kept.map(|(offset, values)| Kept {
            key: (offset, 0..u64::MAX),
            values: Rc::new(values),
            is_only_copy: !document.is_partial,
        });
        // When everything is in memory, nobody needs the file any more.
        let empty = || Ok(Box::new(io::empty()) as Box<dyn Read>);
        Ok(File {
            zone: zone.into(),
            zones: RefCell::default(),
            open: if document.is_partial {
                open
            } else {
                Box::new(empty)
            },
            kept: RefCell::new(kept.collect()),
            document,
            room,
            formats: RefCell::default(),
            orders: RefCell::default(),
        })
    }

    /// Reads in one pass the vectors that are needed and not there yet.
    pub fn load(&self, parts: &[(&RObject, Range<u64>)]) -> rdata::Result<()> {
        let mut needed = HashSet::new();
        let mut missing: Vec<(&Skipped, Range<u64>)> = Vec::new();
        for (object, range) in parts {
            if let Value::Skipped(vector) = &object.value {
                let key = (vector.offset, range.clone());
                if let Some(kept) = self.use_again(&key) {
                    needed.insert(kept);
                } else if needed.insert(key) {
                    missing.push((vector, range.clone()));
                }
            }
        }
        if missing.is_empty() {
            return Ok(());
        }
        let read = || self.document.read_vectors((self.open)()?, &missing);
        let mut kept = self.kept.borrow_mut();
        let values = match read() {
            // What is kept may have taken the memory.
            Err(Error::OutOfMemory) if forget(&mut kept, needed.len() - missing.len(), 0) => read(),
            values => values,
        }?;
        let new = missing.into_iter().zip(values);
        kept.extend(new.map(|((vector, range), values)| Kept {
            key: (vector.offset, range),
            values: Rc::new(values),
            is_only_copy: false,
        }));
        forget(&mut kept, needed.len(), self.room);
        Ok(())
    }

    /// Finds the vector that holds these elements, and moves it to the end, away
    /// from those that are forgotten first.
    fn use_again(&self, key: &Key) -> Option<Key> {
        let mut kept = self.kept.borrow_mut();
        let position = kept.iter().rposition(|kept| kept.holds(key))?;
        let last = kept.remove(position);
        let key = last.key.clone();
        kept.push(last);
        Some(key)
    }

    pub fn elements<'a>(&self, object: &'a RObject) -> rdata::Result<Elements<'a>> {
        self.part(object, 0..object::elements(object))
    }

    pub fn part<'a>(&self, object: &'a RObject, range: Range<u64>) -> rdata::Result<Elements<'a>> {
        let from = |start| (range.start - start) as usize..(range.end - start) as usize;
        let Value::Skipped(vector) = &object.value else {
            return Ok(Elements {
                values: Values::Here(&object.value),
                range: from(0),
            });
        };
        self.load(&[(object, range.clone())])?;
        let key = (vector.offset, range.clone());
        let kept = self.kept.borrow();
        let kept = kept.iter().rfind(|kept| kept.holds(&key));
        let kept = kept.ok_or_else(|| Error::Io(io::ErrorKind::NotFound.into()))?;
        Ok(Elements {
            values: Values::Kept(Rc::clone(&kept.values)),
            range: from(kept.key.1.start),
        })
    }

    /// The zone that has this name. R takes the one of the computer when there is
    /// none, and UTC, with a warning, when it does not know it.
    pub fn zone(&self, name: Option<&String>) -> Rc<Zone> {
        let name = name.filter(|name| !name.is_empty()).unwrap_or(&self.zone);
        let find = || Rc::new(Zone::find(name).unwrap_or_else(Zone::utc));
        let mut zones = self.zones.borrow_mut();
        Rc::clone(zones.entry(name.clone()).or_insert_with(find))
    }

    /// `length()`.
    pub fn length(&self, object: &RObject) -> u64 {
        match &object.value {
            Value::List(fields) if object::inherits(object, "POSIXlt") => {
                let lengths = fields.iter().map(object::elements);
                lengths.max().unwrap_or(0)
            }
            Value::Environment(i) => self.variables(*i).len() as u64,
            _ => object::elements(object),
        }
    }

    /// What stands for an object that cannot be shown.
    pub fn hidden(&self, object: &RObject) -> String {
        format!("<{}>", object::class(&self.document, object).join("/"))
    }

    /// The variables of an environment, sorted by name.
    pub fn variables(&self, environment: usize) -> Variables<'_> {
        let mut orders = self.orders.borrow_mut();
        let order = orders.entry(environment);
        let order = order.or_insert_with(|| object::order(&self.document, environment));
        Variables::new(&self.document, environment, Rc::clone(order))
    }

    /// The format of some elements, computed once when they are many.
    pub fn format(
        &self,
        object: &RObject,
        range: &Range<u64>,
        compute: impl FnOnce() -> Format,
    ) -> Format {
        let first = match &object.value {
            Value::List(fields) => fields.first(),
            _ => Some(object),
        };
        let vector = match first.map(|first| &first.value) {
            Some(Value::Skipped(vector)) if range.end - range.start > LONG => vector,
            _ => return compute(),
        };
        let key = (object::type_of(object), (vector.offset, range.clone()));
        *self.formats.borrow_mut().entry(key).or_insert_with(compute)
    }
}

/// Keeps `room` bytes, or more for the last vectors, which are `needed` now, and
/// for those that cannot be read again. Returns whether something was forgotten.
fn forget(kept: &mut Vec<Kept>, needed: usize, room: usize) -> bool {
    let count = kept.len();
    let mut size: usize = kept.iter().map(|kept| kept.values.size()).sum();
    let mut others = count.saturating_sub(needed);
    kept.retain(|kept| {
        let stays = size <= room || others == 0 || kept.is_only_copy;
        others = others.saturating_sub(1);
        if !stays {
            size -= kept.values.size();
        }
        stays
    });
    kept.len() < count
}

/// How R combines what different vectors hold, from the first to the last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Raw,
    Logical,
    Integer,
    Real,
    Complex,
    Character,
    List,
    Other,
}

impl<'a> Elements<'a> {
    pub fn first(object: &'a RObject) -> Self {
        let values = match &object.value {
            Value::Skipped(vector) => &vector.first,
            values => values,
        };
        Elements {
            values: Values::Here(values),
            range: 0..object::elements(object).min(FIRST) as usize,
        }
    }

    /// All of them if they are not many, or the first ones.
    pub fn here(object: &'a RObject) -> Self {
        let mut elements = Self::first(object);
        if !matches!(object.value, Value::Skipped(_)) {
            elements.range = 0..object::elements(object) as usize;
        }
        elements
    }

    pub fn none() -> Self {
        Elements {
            values: Values::Here(&Value::Null),
            range: 0..0,
        }
    }

    /// Some of these elements, counted from the first of them.
    pub fn within(mut self, range: Range<u64>) -> Self {
        let start = self.range.start;
        self.range = start + range.start as usize..start + range.end as usize;
        self
    }

    fn value(&self) -> &Value {
        match &self.values {
            Values::Here(values) => values,
            Values::Kept(values) => values,
        }
    }

    pub fn kind(&self) -> Kind {
        match self.value() {
            Value::Raw(_) => Kind::Raw,
            Value::Logical(_) => Kind::Logical,
            Value::Integer(_) => Kind::Integer,
            Value::Real(_) => Kind::Real,
            Value::Complex(_) => Kind::Complex,
            Value::Character(_) => Kind::Character,
            Value::List(_) => Kind::List,
            _ => Kind::Other,
        }
    }

    pub fn len(&self) -> usize {
        self.range.len()
    }

    /// Also logicals, where 1 is `TRUE`.
    pub fn integers(&self) -> &[i32] {
        match self.value() {
            Value::Logical(x) | Value::Integer(x) => self.slice(x),
            _ => &[],
        }
    }

    pub fn reals(&self) -> &[f64] {
        match self.value() {
            Value::Real(x) => self.slice(x),
            _ => &[],
        }
    }

    pub fn complexes(&self) -> &[[f64; 2]] {
        match self.value() {
            Value::Complex(x) => self.slice(x),
            _ => &[],
        }
    }

    pub fn bytes(&self) -> &[u8] {
        match self.value() {
            Value::Raw(x) => self.slice(x),
            _ => &[],
        }
    }

    pub fn objects(&self) -> &[RObject] {
        match self.value() {
            Value::List(x) => self.slice(x),
            _ => &[],
        }
    }

    fn slice<'b, T>(&self, elements: &'b [T]) -> &'b [T] {
        elements.get(self.range.clone()).unwrap_or_default()
    }

    fn strings(&self) -> Option<&Strings> {
        match self.value() {
            Value::Character(x) => Some(x),
            _ => None,
        }
    }

    /// `None` for `NA`, and past the end.
    pub fn string(&self, i: usize) -> Option<Text<'_>> {
        self.strings()?.get(self.range.start + i)
    }

    pub fn has_string(&self, i: usize) -> bool {
        let strings = self.strings();
        strings.is_some_and(|strings| !strings.is_missing(self.range.start + i))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    const LENGTH: usize = 20_000;
    /// The integers from 1 to 20,000, which R only describes.
    const SEQUENCE: &str = "238\n2\n1\n262153\n14\ncompact_intseq\n2\n1\n262153\n4\nbase\n\
        2\n13\n1\n13\n254\n14\n3\n20000\n1\n1\n254\n";

    /// A list of a class, or without one. Also counts how many times it is opened.
    fn open(vectors: &[String], class: bool, room: usize) -> (File, Rc<Cell<u32>>) {
        let kind = if class { 19 + 256 } else { 19 };
        let start = format!("A\n2\n263682\n131840\n{kind}\n{}\n", vectors.len());
        let content = start + &vectors.concat();
        let count = Rc::new(Cell::new(0));
        let counted = Rc::clone(&count);
        let open = move || {
            counted.set(counted.get() + 1);
            Ok(Box::new(io::Cursor::new(content.clone())) as Box<_>)
        };
        let file = File::with_room(Box::new(open), "UTC", room).unwrap();
        (file, count)
    }

    /// Vectors that take 80,000 bytes each, full of their number.
    fn vectors(count: usize) -> Vec<String> {
        let vector = |i: usize| format!("13\n{LENGTH}\n") + &format!("{i}\n").repeat(LENGTH);
        (0..count).map(vector).collect()
    }

    fn list(file: &File) -> &[RObject] {
        match &file.document.root.value {
            Value::List(vectors) => vectors,
            _ => panic!("not a list"),
        }
    }

    /// One of the values of a vector.
    fn value(file: &File, vector: usize) -> i32 {
        file.elements(&list(file)[vector]).unwrap().integers()[7]
    }

    #[test]
    fn the_first_columns_are_kept_when_they_do_not_all_fit() {
        let (file, count) = open(&vectors(4), true, 2 * 4 * LENGTH + 1);
        assert_eq!([0, 1].map(|i| value(&file, i)), [0, 1]);
        assert_eq!(count.get(), 1);
        assert_eq!([2, 3].map(|i| value(&file, i)), [2, 3]);
        assert_eq!(count.get(), 3);
        assert_eq!(value(&file, 0), 0, "it had made room");
    }

    #[test]
    fn a_file_that_is_all_in_memory_is_forgotten() {
        let (_file, count) = open(&vectors(2), true, ROOM);
        assert_eq!(Rc::strong_count(&count), 1);
        let (_file, count) = open(&vectors(2), false, ROOM);
        assert_eq!(Rc::strong_count(&count), 2, "its vectors were left out");
    }

    /// The sequence is not in the file, and there is no room for it.
    #[test]
    fn columns_stay_when_the_file_is_forgotten() {
        let columns = [vectors(2), vec![SEQUENCE.into()]].concat();
        let (file, _) = open(&columns, true, 2 * 4 * LENGTH);
        assert_eq!([2, 0, 1, 2].map(|i| value(&file, i)), [8, 0, 1, 8]);
        // This one takes too much memory.
        let all = LENGTH.to_string();
        let columns = [vectors(1), vec![SEQUENCE.replace(&all, "999999999")]].concat();
        let (file, _) = open(&columns, true, ROOM);
        let result = file.elements(&list(&file)[1]).map(|x| x.len());
        assert!(matches!(result, Err(Error::TooLarge)), "{result:?}");
        assert_eq!(value(&file, 0), 0);
    }

    /// Making room would not help.
    #[test]
    fn what_is_too_large_alone_does_not_take_the_place_of_columns() {
        let all = LENGTH.to_string();
        let columns = [vectors(2), vec![SEQUENCE.replace(&all, "999999999")]].concat();
        let (file, count) = open(&columns, true, 4 * LENGTH);
        let result = file.elements(&list(&file)[2]).map(|x| x.len());
        assert!(matches!(result, Err(Error::TooLarge)), "{result:?}");
        assert_eq!(value(&file, 0), 0);
        assert_eq!(count.get(), 2);
    }

    /// The seconds of a time come first in it, and can also be shown alone.
    #[test]
    fn a_time_and_its_seconds_have_their_own_formats() {
        let (file, _) = open(&vectors(1), true, ROOM);
        let time = &file.document.root;
        let range = 0..LENGTH as u64;
        file.format(time, &range, || Format::Midnight);
        file.format(&list(&file)[0], &range, || Format::Each);
        let known = || panic!("it is computed once");
        let formats = [time, &list(&file)[0]].map(|x| file.format(x, &range, known));
        assert!(matches!(formats, [Format::Midnight, Format::Each]));
    }

    /// Even when it needs more than what is kept for the next ones.
    #[test]
    fn a_window_keeps_all_that_it_needs() {
        let (file, count) = open(&vectors(3), false, 1);
        let vectors = list(&file);
        file.elements(&vectors[0]).unwrap();
        // Two columns can come from the same vector.
        let all = vectors.iter().chain(vectors).map(|x| (x, 0..20_000));
        file.load(&all.collect::<Vec<_>>()).unwrap();
        assert_eq!(file.kept.borrow().len(), 3);
        assert_eq!(count.get(), 3);
        for vector in vectors {
            assert_eq!(file.elements(vector).unwrap().len(), 20_000);
        }
        assert_eq!(count.get(), 3);
    }

    #[test]
    fn old_vectors_make_room_for_new_ones() {
        let sizes_after = |needed, room| {
            let vector = |n| Kept {
                key: (0, 0..n),
                values: Rc::new(Value::Raw(vec![0; n as usize])),
                is_only_copy: false,
            };
            let mut kept: Vec<Kept> = [10, 20, 30].map(vector).into();
            forget(&mut kept, needed, room);
            kept.iter().map(|kept| kept.key.1.end).collect::<Vec<_>>()
        };
        assert_eq!(sizes_after(1, 60), [10, 20, 30]);
        assert_eq!(sizes_after(1, 55), [20, 30]);
        assert_eq!(sizes_after(2, 5), [20, 30], "both are needed");
    }
}
