//! The open file, and the long vectors read from it so far.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::io::{self, Read};
use std::ops::Range;
use std::rc::Rc;

use rdata::{Document, RObject, Skipped, Strings, Text, Value};

use crate::object::{self, Position, Variables};
use crate::vector::Format;
use crate::zone::Zone;

/// Opens the file from its start, as many times as needed.
pub type Open = Box<dyn Fn() -> io::Result<Box<dyn Read>>>;

/// Longer vectors are only read when they are shown.
pub const LONG: u64 = 10_000;
/// Elements that are always there, and enough for a preview.
pub const FIRST: u64 = 10;
/// Bytes of the vectors kept for the next windows.
const ROOM: usize = 1 << 30;

pub struct File {
    /// In a box, so that no object moves: the keys are addresses.
    pub document: Box<Document>,
    /// The name of the one of the computer.
    zone: String,
    zones: RefCell<HashMap<String, Rc<Zone>>>,
    open: Open,
    /// The last ones used are at the end.
    kept: RefCell<Vec<Kept>>,
    /// How many bytes of them to keep.
    room: usize,
    formats: RefCell<HashMap<Key, Format>>,
    /// The variables of each environment, sorted.
    orders: RefCell<HashMap<usize, Rc<[Position]>>>,
}

/// The address of an object, and some of its elements.
type Key = (*const RObject, u64, u64);

struct Kept {
    key: Key,
    values: Rc<Value>,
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
        Ok(File {
            document: Box::new(rdata::read(open()?, LONG)?),
            zone: zone.into(),
            zones: RefCell::default(),
            open,
            kept: RefCell::default(),
            room: ROOM,
            formats: RefCell::default(),
            orders: RefCell::default(),
        })
    }

    /// Reads in one pass the vectors that are needed and not there yet.
    pub fn load(&self, parts: &[(&RObject, Range<u64>)]) -> rdata::Result<()> {
        let mut needed = HashSet::new();
        let mut missing: Vec<(Key, (&Skipped, Range<u64>))> = Vec::new();
        for (object, range) in parts {
            let key = key(object, range);
            if let Value::Skipped(vector) = &object.value
                && needed.insert(key)
                && !self.use_again(key)
            {
                missing.push((key, (vector, range.clone())));
            }
        }
        if missing.is_empty() {
            return Ok(());
        }
        let (keys, parts): (Vec<Key>, Vec<_>) = missing.into_iter().unzip();
        let values = self.document.read_vectors((self.open)()?, &parts)?;
        let mut kept = self.kept.borrow_mut();
        let new = keys.into_iter().zip(values);
        kept.extend(new.map(|(key, values)| Kept {
            key,
            values: Rc::new(values),
        }));
        forget(&mut kept, needed.len(), self.room);
        Ok(())
    }

    /// Moves a vector to the end, away from those that are forgotten first.
    fn use_again(&self, key: Key) -> bool {
        let mut kept = self.kept.borrow_mut();
        let Some(position) = kept.iter().position(|kept| kept.key == key) else {
            return false;
        };
        let last = kept.remove(position);
        kept.push(last);
        true
    }

    pub fn elements<'a>(&self, object: &'a RObject) -> rdata::Result<Elements<'a>> {
        self.part(object, 0..object::elements(object))
    }

    pub fn part<'a>(&self, object: &'a RObject, range: Range<u64>) -> rdata::Result<Elements<'a>> {
        if !matches!(object.value, Value::Skipped(_)) {
            return Ok(Elements {
                values: Values::Here(&object.value),
                range: range.start as usize..range.end as usize,
            });
        }
        self.load(&[(object, range.clone())])?;
        let key = key(object, &range);
        let kept = self.kept.borrow();
        let values = kept.iter().rfind(|kept| kept.key == key);
        let values = values.map(|kept| Rc::clone(&kept.values));
        Ok(Elements {
            values: Values::Kept(values.unwrap_or_else(|| Rc::new(Value::Null))),
            range: 0..(range.end - range.start) as usize,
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
        if range.end - range.start <= LONG {
            return compute();
        }
        let mut formats = self.formats.borrow_mut();
        *formats.entry(key(object, range)).or_insert_with(compute)
    }
}

fn key(object: &RObject, range: &Range<u64>) -> Key {
    (object, range.start, range.end)
}

/// Keeps `room` bytes, or more for the last vectors, which are `needed` now.
fn forget(kept: &mut Vec<Kept>, needed: usize, room: usize) {
    let mut size: usize = kept.iter().map(|kept| size(&kept.values)).sum();
    while size > room && kept.len() > needed {
        size -= self::size(&kept.remove(0).values);
    }
}

fn size(values: &Value) -> usize {
    match values {
        Value::Logical(x) | Value::Integer(x) => size_of_val(x.as_slice()),
        Value::Real(x) => size_of_val(x.as_slice()),
        Value::Complex(x) => size_of_val(x.as_slice()),
        Value::Raw(x) => x.len(),
        Value::Character(x) => x.size(),
        _ => 0,
    }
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
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    /// Even when it needs more than what is kept for the next ones.
    #[test]
    fn a_window_keeps_all_that_it_needs() {
        let vector = [vec![13, 20_000], vec![0; 20_000]].concat();
        let start = vec![2, 0x0004_0602, 0x0002_0300, 19, 3];
        let words: Vec<i32> = [start, vector.repeat(3)].concat();
        let words = words.into_iter().flat_map(i32::to_be_bytes);
        let content: Vec<u8> = b"X\n".iter().copied().chain(words).collect();
        let count = Rc::new(Cell::new(0));
        let counted = Rc::clone(&count);
        let open = move || {
            counted.set(counted.get() + 1);
            Ok(Box::new(io::Cursor::new(content.clone())) as Box<_>)
        };
        let mut file = File::new(Box::new(open), "UTC").unwrap();
        file.room = 1;
        let Value::List(vectors) = &file.document.root.value else {
            panic!("not a list");
        };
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
                key: (std::ptr::null(), 0, n),
                values: Rc::new(Value::Raw(vec![0; n as usize])),
            };
            let mut kept: Vec<Kept> = [10, 20, 30].map(vector).into();
            forget(&mut kept, needed, room);
            kept.iter().map(|kept| kept.key.2).collect::<Vec<_>>()
        };
        assert_eq!(sizes_after(1, 60), [10, 20, 30]);
        assert_eq!(sizes_after(1, 55), [20, 30]);
        assert_eq!(sizes_after(2, 5), [20, 30], "both are needed");
    }
}
