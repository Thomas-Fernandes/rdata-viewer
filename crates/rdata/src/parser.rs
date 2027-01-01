//! Single-pass parser for R's serialization format, mirroring `ReadItem` in
//! R's `src/main/serialize.c`.

use std::collections::BTreeMap;
use std::io::Read;
use std::ops::RangeInclusive;
use std::rc::Rc;

use crate::error::{Error, Path, Result, Step, grouped, shorten};
use crate::kept::{Kept, Role};
use crate::memory::{LIMIT, Memory};
use crate::number;
use crate::on_demand::{Skipped, Source};
use crate::reader::{Ascii, Binary, ByteReader, Wire};
use crate::sexp::sexptype::*;
use crate::sexp::{Cell, Document, Encoding, Environment, Format, NA_INTEGER, RObject, Value};
use crate::text::{Name, Native, Strings, Text, TextEncoding};

const IS_OBJECT: i32 = 1 << 8;
const HAS_ATTR: i32 = 1 << 9;
const HAS_TAG: i32 = 1 << 10;
const LATIN1_MASK: i32 = 1 << 2;
const UTF8_MASK: i32 = 1 << 3;
const BYTES_MASK: i32 = 1 << 1;
const S4_MASK: i32 = 1 << 4;
const ASCII_MASK: i32 = 1 << 6;
const LOCKED_MASK: i32 = 1 << 14;
const ACTIVE_MASK: i32 = 1 << 15;
/// Deeper objects are refused. In WebAssembly this needs a stack of 4 MB, and the
/// workers of Chromium stop from 1000 on, whatever that stack.
const MAX_DEPTH: u32 = 800;
/// In bytes, for R as well.
const LONGEST_NAME: i64 = 10_000;
/// For the name of an encoding, R has the same limit. No builtin comes close.
const LONGEST_PLAIN_NAME: i64 = 63;
/// The first elements, which stay with the description of a long vector.
const FIRST: u64 = 10;
/// The longest vector that R itself can hold.
const MAX_LENGTH: f64 = 4_503_599_627_370_496.0;
/// Compiled code can end many pairlists with the same cells, and each of them
/// gets a copy. Real code copies a few; a file made on purpose, billions.
const MAX_COPIED_CELLS: usize = 1_000_000;

type Attributes = Vec<(Rc<Name>, Rc<RObject>)>;

/// An object that the file can refer to again.
#[derive(Clone)]
struct Known {
    object: Rc<RObject>,
    /// How many objects are inside each other in it, itself included.
    height: u32,
}

/// Parts of compiled code that are used more than once, by number. Unlike those
/// of a hash map, its lookups cannot be made slow by the choice of the numbers.
type Shared = BTreeMap<i32, Known>;

/// What R says of these bytes. `None` when they have to be converted, or are not
/// valid.
#[inline(always)]
fn encoding(flags: i32, text: &[u8]) -> Option<TextEncoding> {
    let has = |mask| (flags >> 12) & mask != 0;
    match text {
        _ if text.contains(&0) => None,
        _ if text.is_ascii() || has(UTF8_MASK) => Some(TextEncoding::Utf8),
        _ if has(LATIN1_MASK) => Some(TextEncoding::Latin1),
        _ if has(BYTES_MASK) => Some(TextEncoding::Bytes),
        _ if has(ASCII_MASK) => Some(TextEncoding::Unknown), // R trusts the mark
        _ => None,
    }
}

fn is_pairlike(t: u8) -> bool {
    matches!(t, LIST | LANG | DOT)
}

/// Reads one serialized document from an already decompressed stream (see
/// [`crate::decompress`]), in any of R's encodings.
pub fn parse(input: &mut dyn Read, largest: u64, kept: &mut Kept) -> Result<Document> {
    let mut r = ByteReader::new(input);
    let mut head: [u8; 2] = r.array()?;
    let format = if &head == b"RD" {
        // save(): "RDX3\n", "RDA2\n", "RDB3\n", ... then the serialization header.
        let [b'A' | b'B' | b'X', b'2' | b'3', b'\n'] = r.array()? else {
            return Err(Error::NotSerialized);
        };
        head = r.array()?;
        Format::RData
    } else {
        Format::Rds
    };
    // Like R's `InFormat`, only the first byte counts ("A\r\n" from Windows is
    // fine), and a newline may precede ASCII's format byte.
    let encoding = match head {
        [b'X', _] => Encoding::Xdr,
        [b'A', _] => Encoding::Ascii,
        [b'B', _] => Encoding::Binary,
        [b'\n', b'A'] => {
            r.byte()?;
            Encoding::Ascii
        }
        _ => return Err(Error::NotSerialized),
    };
    match encoding {
        Encoding::Xdr => Items::new(Binary::xdr(r), largest, kept).document(format, encoding),
        Encoding::Binary => Items::new(Binary::native(r), largest, kept).document(format, encoding),
        Encoding::Ascii => Items::new(Ascii::new(r), largest, kept).document(format, encoding),
    }
}

pub struct Items<'a, W> {
    w: W,
    /// Longer vectors are skipped, or kept.
    largest: u64,
    kept: &'a mut Kept,
    /// `None` for a pointer whose attributes are not read yet.
    refs: Vec<Option<Known>>,
    envs: Vec<Environment>,
    path: Path,
    native: Native,
    /// How many objects the current one is in, itself included.
    depth: u32,
    /// The height of the tallest object read so far in the current one.
    height: u32,
    copied_cells: usize,
    memory: Memory,
    /// Each different name once, by its bytes. Those of an encoding that we do
    /// not know are apart.
    names: BTreeMap<(bool, Vec<u8>), Rc<Name>>,
    /// The last string, and the room to convert it.
    text: Vec<u8>,
    converted: Vec<u8>,
}

impl<'a, W: Wire> Items<'a, W> {
    pub fn new(w: W, largest: u64, kept: &'a mut Kept) -> Self {
        Items {
            w,
            largest,
            kept,
            refs: Vec::new(),
            envs: Vec::new(),
            path: Path::default(),
            native: Native::Unknown,
            depth: 0,
            height: 0,
            copied_cells: 0,
            memory: Memory::new(LIMIT),
            names: BTreeMap::new(),
            text: Vec::new(),
            converted: Vec::new(),
        }
    }

    fn document(mut self, format: Format, encoding: Encoding) -> Result<Document> {
        let root = self.root(format).map_err(|e| match e {
            // The wire reports malformed numbers without knowing where they are.
            Error::Malformed { msg, path, offset } if path.0.is_empty() => Error::Malformed {
                msg,
                path: self.path.clone(),
                offset,
            },
            e => e,
        })?;
        Ok(Document {
            format,
            root,
            environments: self.envs,
            kept: std::mem::take(&mut self.kept.vectors),
            is_partial: self.kept.is_partial,
            encoding,
            native: self.native,
        })
    }

    fn root(&mut self, format: Format) -> Result<RObject> {
        let version = self.w.int()?;
        let _writer = self.w.int()?;
        let _min_reader = self.w.int()?;
        if !matches!(version, 2 | 3) {
            return Err(self.unsupported(format!("version {version} of the R data format")));
        }
        if version == 3 {
            self.native = Native::from_name(&self.plain_name()?);
        }
        let mut root = self.item_as(match format {
            Format::RData => Role::File,
            Format::Rds => Role::OBJECT,
        })?;
        if format == Format::RData {
            self.named_objects(&mut root.value)?;
        }
        Ok(root)
    }

    /// Checks and keeps what `load()` does. R also takes a list with names, but
    /// never writes one here.
    fn named_objects(&mut self, root: &mut Value) -> Result<()> {
        let items = match root {
            Value::Null => return Ok(()),
            Value::Pairlist {
                sexptype: LIST,
                items,
            } => items,
            _ => return Err(self.malformed("the objects have no names")),
        };
        for cell in items.iter() {
            if cell.tag.is_none() {
                return Err(self.malformed("an object without a name"));
            }
            if matches!(cell.value.value, Value::Singleton(UNBOUNDVALUE)) {
                return Err(self.malformed("an object without a value"));
            }
        }
        // The last object of a name replaces the others.
        let mut replaced = self.repeated_names(items)?;
        replaced.sort_unstable();
        let mut positions = 0..;
        items.retain(|_| {
            let position = positions.next();
            position.is_none_or(|position| replaced.binary_search(&position).is_err())
        });
        Ok(())
    }

    /// The positions of the cells whose name comes again after them.
    fn repeated_names(&mut self, items: &[Cell]) -> Result<Vec<usize>> {
        let mut names = Vec::new();
        self.memory.reserve(&mut names, items.len())?;
        // Equal names are the same object. Comparing long texts would take hours.
        let places = items.iter().map(|cell| cell.tag.as_ref().map(Rc::as_ptr));
        names.extend(places.zip(0..));
        names.sort_unstable();
        let mut repeated = Vec::new();
        for pair in names.windows(2) {
            if let [(name, position), (next, _)] = pair
                && name == next
            {
                self.memory.push(&mut repeated, *position)?;
            }
        }
        self.memory.free(names);
        Ok(repeated)
    }

    pub fn set_native(&mut self, native: Native) {
        self.native = native;
    }

    /// Goes forwards to a position in the decompressed file.
    pub fn go_to(&mut self, offset: u64) -> Result<()> {
        self.w.skip_bytes(offset.saturating_sub(self.w.consumed()))
    }

    fn malformed(&self, msg: impl Into<String>) -> Error {
        Error::Malformed {
            msg: msg.into(),
            path: self.path.clone(),
            offset: self.w.consumed(),
        }
    }

    fn unsupported(&self, what: impl Into<String>) -> Error {
        Error::Unsupported {
            what: what.into(),
            path: self.path.clone(),
            offset: self.w.consumed(),
        }
    }

    fn item(&mut self) -> Result<RObject> {
        self.item_as(Role::Inside)
    }

    fn item_as(&mut self, role: Role) -> Result<RObject> {
        let flags = self.w.int()?;
        self.nested(|items| items.item_flags(flags, role))
    }

    /// Objects inside objects use the stack, to read them and to drop them. It
    /// must not run out.
    fn nested<T>(&mut self, read: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        self.check_depth(1)?;
        // The height of what was read before this object, next to it.
        let siblings = std::mem::take(&mut self.height);
        self.depth += 1;
        let object = read(self)?;
        self.depth -= 1;
        self.height = siblings.max(self.height + 1);
        Ok(object)
    }

    fn check_depth(&self, more: u32) -> Result<()> {
        if self.depth + more > MAX_DEPTH {
            return Err(self.unsupported("objects this deep inside each other"));
        }
        Ok(())
    }

    /// Makes an object read before the current one, or a part of it.
    fn reuse(&mut self, known: &Known) -> Result<()> {
        let inside = known.height - 1;
        self.check_depth(inside)?;
        self.height = self.height.max(inside);
        Ok(())
    }

    fn rc(&mut self, object: RObject) -> Result<Rc<RObject>> {
        self.memory.count(size_of::<RObject>())?;
        Ok(Rc::new(object))
    }

    /// Gives an object the next number for the references of the file.
    fn remember(&mut self, object: RObject) -> Result<()> {
        let object = self.rc(object)?;
        let known = Known { object, height: 1 };
        self.memory.push(&mut self.refs, Some(known))
    }

    /// Reads with `step` appended to the current path. On error the path is
    /// left pointing at the failure.
    fn at<T>(&mut self, step: Step, read: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        self.path.0.push(step);
        let object = read(self)?;
        self.path.0.pop();
        Ok(object)
    }

    fn part(&mut self, name: &'static str) -> Result<RObject> {
        self.at(Step::Part(name), Self::item)
    }

    fn boxed_part(&mut self, name: &'static str) -> Result<Box<RObject>> {
        self.memory.count(size_of::<RObject>())?;
        self.part(name).map(Box::new)
    }

    fn length(&mut self) -> Result<u64> {
        match self.w.int()? {
            -1 => {
                let hi = self.w.int()? as u32 as u64;
                let lo = self.w.int()? as u32 as u64;
                Ok((hi << 32) | lo)
            }
            n if n < -1 => Err(self.malformed(format!("negative length {n}"))),
            n => Ok(n as u64),
        }
    }

    /// The marks of a string and its length in bytes, `None` for `NA`.
    #[inline(always)]
    fn charsxp(&mut self) -> Result<(i32, Option<u64>)> {
        let flags = self.w.int()?;
        if flags & (0xff | HAS_ATTR) != i32::from(CHAR) {
            return Err(self.malformed("expected a string"));
        }
        match self.w.int()? {
            -1 => Ok((flags, None)),
            n => match u64::try_from(n) {
                Ok(n) => Ok((flags, Some(n))),
                Err(_) => Err(self.malformed(format!("bad string length {n}"))),
            },
        }
    }

    /// Reads a string into `self.text`. `None` for `NA`.
    fn string(&mut self) -> Result<Option<TextEncoding>> {
        let (flags, length) = self.charsxp()?;
        length.map(|length| self.text(flags, length)).transpose()
    }

    /// Reads the bytes of a string into `self.text`.
    fn text(&mut self, flags: i32, length: u64) -> Result<TextEncoding> {
        self.w.string(length, &mut self.text, &mut self.memory)?;
        if let Some(encoding) = encoding(flags, &self.text) {
            return Ok(encoding);
        }
        if self.text.contains(&0) {
            return Err(self.malformed("a string with a zero byte"));
        }
        let encoding = self
            .native
            .convert(&self.text, &mut self.converted, &mut self.memory)?;
        if encoding == TextEncoding::Utf8 {
            std::mem::swap(&mut self.text, &mut self.converted);
        }
        Ok(encoding)
    }

    /// The next `n` strings. When they take more than `room`, only the first ones,
    /// with at least those that are always there.
    fn strings(&mut self, n: u64, room: u64) -> Result<Strings> {
        /// Enough to guess how much all of them take.
        const MANY: u64 = 4096;
        let mut strings = Strings::default();
        let mut size = 0;
        for i in 1..=n {
            let (flags, length) = self.charsxp()?;
            let there = length.and_then(|length| self.w.string_in_memory(length));
            let there = there.and_then(|text| Some((encoding(flags, text)?, text)));
            let length = if let Some((_, text)) = there {
                let length = text.len();
                strings.push(there, &mut self.memory)?;
                self.w.skip_string(length as u64)?;
                length
            } else {
                let encoding = length.map(|length| self.text(flags, length));
                let string = encoding.transpose()?.map(|x| (x, self.text.as_slice()));
                strings.push(string, &mut self.memory)?;
                string.map_or(0, |(_, text)| text.len())
            };
            size += (Strings::EACH + length) as u64;
            let all = if i.is_multiple_of(MANY) {
                (size / i).saturating_mul(n)
            } else {
                size
            };
            if all > room && i >= FIRST {
                break;
            }
        }
        Ok(strings)
    }

    /// The name of a symbol.
    fn name(&mut self) -> Result<Rc<Name>> {
        let encoding = self.string()?.unwrap_or_else(|| {
            self.text.clear();
            self.text.extend(b"NA");
            TextEncoding::Utf8
        });
        if encoding == TextEncoding::Bytes {
            return Err(self.malformed("a name that is not a text"));
        }
        self.check_name(self.text.len() as i64, 1..=LONGEST_NAME)?;
        let text = Text::new(encoding, &self.text).text;
        let length = text.as_ref().map_or(1, |text| text.len());
        self.check_name(length as i64, 1..=LONGEST_NAME)?;
        // R ignores the mark of a name that it cannot read.
        let bytes = text
            .as_ref()
            .map_or(self.text.as_slice(), |text| text.as_bytes());
        let key = (encoding == TextEncoding::Other, bytes.to_vec());
        if let Some(known) = self.names.get(&key) {
            return Ok(Rc::clone(known));
        }
        let name = Rc::new(match text {
            Some(text) => Name::Text(text.into_owned()),
            None => Name::Unreadable {
                encoding,
                bytes: self.text.clone(),
            },
        });
        let size = size_of_val(&key) + size_of::<Name>() + 2 * key.1.len();
        self.memory.count(size)?;
        self.names.insert(key, Rc::clone(&name));
        Ok(name)
    }

    fn check_name(&self, length: i64, allowed: RangeInclusive<i64>) -> Result<()> {
        if allowed.contains(&length) {
            return Ok(());
        }
        let sign = if length < 0 { "-" } else { "" };
        let length = grouped(length.unsigned_abs());
        Err(self.malformed(format!("a name of {sign}{length} bytes")))
    }

    /// The name of an encoding or of a builtin, which has no marks.
    fn plain_name(&mut self) -> Result<String> {
        let n = self.w.int()?;
        self.check_name(n.into(), 0..=LONGEST_PLAIN_NAME)?;
        self.w.string(n as u64, &mut self.text, &mut self.memory)?;
        Ok(String::from_utf8_lossy(&self.text).into_owned())
    }

    /// `InStringVec`: a leading 0, a length, then CHARSXP items.
    fn string_vec(&mut self) -> Result<Strings> {
        if self.w.int()? != 0 {
            return Err(self.malformed("bad string vector"));
        }
        let n = self.length()?;
        self.strings(n, u64::MAX)
    }

    fn vector(&mut self, t: u8, role: Role) -> Result<Value> {
        let len = self.length()?;
        if len <= self.largest {
            return self.elements(t, len);
        }
        let offset = self.w.consumed();
        let size = match t {
            REAL => 8,
            CPLX => 16,
            RAW => 1,
            // Without the texts, which are counted when they come.
            STR => Strings::EACH as u64,
            _ => 4,
        };
        let (first, read) = if self.kept.accept(role, len.saturating_mul(size)) {
            let kept = self.keep(t, len, offset);
            // All of it was checked, and what stays in the file is not.
            self.kept.is_damaged = matches!(kept, Err(Error::Malformed { .. }));
            kept?
        } else {
            let read = len.min(FIRST);
            (self.elements(t, read)?, read)
        };
        self.skip_elements(t, len - read)?;
        self.skipped(Skipped {
            offset,
            sexptype: t,
            len,
            first,
            source: Source::File,
        })
    }

    /// Keeps a long vector if there is room. Gives its first elements, and how many
    /// were read.
    fn keep(&mut self, t: u8, len: u64, offset: u64) -> Result<(Value, u64)> {
        fn first<T: Copy>(v: &[T]) -> Vec<T> {
            v.iter().take(FIRST as usize).copied().collect()
        }
        let (elements, read) = if t == STR {
            let strings = self.strings(len, self.kept.room as u64)?;
            let read = strings.len() as u64;
            (Value::Character(strings), read)
        } else {
            (self.elements(t, len)?, len)
        };
        let first = match &elements {
            Value::Logical(v) => Value::Logical(first(v)),
            Value::Integer(v) => Value::Integer(first(v)),
            Value::Real(v) => Value::Real(first(v)),
            Value::Complex(v) => Value::Complex(first(v)),
            Value::Raw(v) => Value::Raw(first(v)),
            Value::Character(v) => Value::Character(v.first(FIRST as usize, &mut self.memory)?),
            _ => Value::Null,
        };
        self.kept.add(offset, elements, read == len);
        Ok((first, read))
    }

    fn skipped(&mut self, vector: Skipped) -> Result<Value> {
        self.memory.count(size_of::<Skipped>())?;
        Ok(Value::Skipped(Box::new(vector)))
    }

    /// The next `n` elements of an atomic vector.
    pub fn elements(&mut self, t: u8, n: u64) -> Result<Value> {
        let (w, memory) = (&mut self.w, &mut self.memory);
        Ok(match t {
            LGL => Value::Logical(memory.filled(n, |out| w.ints(out))?),
            INT => Value::Integer(memory.filled(n, |out| w.ints(out))?),
            REAL => Value::Real(memory.filled(n, |out| w.reals(out))?),
            CPLX => Value::Complex(
                memory.filled(n, |out: &mut [[f64; 2]]| w.reals(out.as_flattened_mut()))?,
            ),
            RAW => Value::Raw(memory.filled(n, |out| w.raw(out))?),
            STR => Value::Character(self.strings(n, u64::MAX)?),
            _ => return Err(self.unsupported(format!("vectors of type {t}"))),
        })
    }

    pub fn skip_elements(&mut self, t: u8, n: u64) -> Result<()> {
        match t {
            LGL | INT => self.w.skip_ints(n),
            REAL => self.w.skip_reals(n),
            CPLX => self.w.skip_reals(n.saturating_mul(2)),
            RAW => self.w.skip_raw(n),
            STR => {
                for _ in 0..n {
                    if let (_, Some(length)) = self.charsxp()? {
                        self.w.skip_string(length)?;
                    }
                }
                Ok(())
            }
            _ => Err(self.unsupported(format!("vectors of type {t}"))),
        }
    }

    /// `role` is the one of each element.
    fn list(&mut self, mut role: Role) -> Result<Vec<RObject>> {
        let n = self.length()?;
        let mut v = Vec::new();
        for k in 0..n {
            self.memory.make_room(&mut v, n)?;
            let element = self.at(Step::Element(k), |items| items.item_as(role))?;
            // The columns of a data frame are all as long as the first one, which
            // can be a list. A model looks like one, but starts with a few numbers.
            let is_column = matches!(element.value, Value::Skipped(_) | Value::List(_));
            if k == 0 && matches!(role, Role::Shown(_)) && !is_column {
                role = Role::Inside;
            }
            v.push(element);
        }
        Ok(v)
    }

    /// An object already read, that the file refers to by its number.
    fn reference(&mut self, flags: i32) -> Result<RObject> {
        let packed = flags.cast_unsigned() >> 8;
        let i = if packed == 0 {
            self.w.int()?.cast_unsigned()
        } else {
            packed
        };
        let known = (i as usize).checked_sub(1).and_then(|k| self.refs.get(k));
        let known = match known {
            Some(Some(known)) => known.clone(),
            Some(None) => return Err(self.unsupported("a pointer that is in its own attributes")),
            None => return Err(self.malformed(format!("reference #{i} out of range"))),
        };
        self.reuse(&known)?;
        let attributes = &known.object.attributes;
        self.memory.count(size_of_val(attributes.as_slice()))?;
        Ok(RObject::clone(&known.object))
    }

    /// An external pointer or a weak reference. The file does not say what it
    /// points to.
    fn pointer(&mut self, flags: i32, value: Value) -> Result<RObject> {
        let mut object = RObject::new(value);
        object.is_s4 = flags >> 12 & S4_MASK != 0;
        let has_attributes = flags & HAS_ATTR != 0;
        let number = self.refs.len();
        if has_attributes {
            self.memory.push(&mut self.refs, None)?;
        } else {
            self.remember(object.clone())?;
        }
        if matches!(object.value, Value::ExternalPointer) {
            self.part("prot")?;
            self.part("tag")?;
        }
        if has_attributes {
            object.attributes = self.attributes(Role::Inside)?;
            let known = Known {
                object: self.rc(object.clone())?,
                height: self.height + 1,
            };
            if let Some(place) = self.refs.get_mut(number) {
                *place = Some(known);
            }
        }
        Ok(object)
    }

    fn item_flags(&mut self, flags: i32, role: Role) -> Result<RObject> {
        let t = (flags & 0xff) as u8;
        let has_class = flags & IS_OBJECT != 0;
        let is_s4 = flags >> 12 & S4_MASK != 0;
        let value = match t {
            NILVALUE => return Ok(RObject::null()),
            BASEENV | EMPTYENV | GLOBALENV | UNBOUNDVALUE | MISSINGARG | BASENAMESPACE => {
                return Ok(RObject::new(Value::Singleton(t)));
            }
            REF => return self.reference(flags),
            PACKAGE | NAMESPACE => {
                self.memory.count(size_of::<Strings>())?;
                let info = Rc::new(self.string_vec()?);
                let o = RObject::new(Value::Reference { sexptype: t, info });
                self.remember(o.clone())?;
                return Ok(o);
            }
            SYM => {
                let o = RObject::new(Value::Symbol(self.name()?));
                self.remember(o.clone())?;
                return Ok(o);
            }
            ENV => return self.environment(),
            t if is_pairlike(t) => {
                return self.pairlist(
                    flags,
                    Step::Tag,
                    if t == LIST {
                        role.of_elements(false)
                    } else {
                        Role::Inside
                    },
                );
            }
            CLO => return self.closure(flags),
            PROM => return self.promise(flags),
            ALTREP => self.altrep(role)?,
            LGL | INT | REAL | CPLX | RAW | STR => self.vector(t, role)?,
            VEC => Value::List(self.list(role.of_elements(has_class))?),
            EXPR => Value::Expression(self.list(Role::Inside)?),
            S4 => Value::S4,
            EXTPTR => return self.pointer(flags, Value::ExternalPointer),
            WEAKREF => return self.pointer(flags, Value::WeakReference),
            SPECIAL | BUILTIN => Value::Builtin {
                special: t == SPECIAL,
                name: self.plain_name()?,
            },
            BCODE => {
                let _count = self.w.int()?;
                self.bytecode(&mut Shared::new())?
            }
            _ => return Err(self.unsupported(format!("objects of unknown type {t}"))),
        };
        // ALTREP always has them, without a flag.
        let attributes = if flags & HAS_ATTR != 0 || t == ALTREP {
            // The attributes of an S4 object are its slots.
            let is_shown = match role {
                Role::Shown(_) | Role::Label => t != S4,
                Role::Listed => t == VEC && has_class,
                Role::File | Role::Inside => false,
            };
            self.attributes(if is_shown { Role::Label } else { Role::Inside })?
        } else {
            Vec::new()
        };
        Ok(RObject {
            value,
            attributes,
            is_s4,
        })
    }

    /// `ReadBC1`: the code vector, then the constant pool, whose language
    /// objects use a compact encoding that can share repeated subtrees.
    fn bytecode(&mut self, shared: &mut Shared) -> Result<Value> {
        self.part("code")?;
        let n = self.w.int()?;
        let mut consts = Vec::new();
        for _ in 0..n {
            let t = self.w.int()?;
            let constant = self.at(Step::Part("consts"), |items| match u8::try_from(t) {
                Ok(BCODE) => items.nested(|items| {
                    let code = items.bytecode(shared)?;
                    items.rc(RObject::new(code))
                }),
                Ok(LANG | LIST | BCREPDEF | BCREPREF | ATTRLANG | ATTRLIST) => {
                    items.bytecode_lang(t, shared)
                }
                _ => {
                    let object = items.item()?;
                    items.rc(object)
                }
            })?;
            self.memory.push(&mut consts, constant)?;
        }
        Ok(Value::Bytecode(consts))
    }

    /// `ReadBCLang`: a call or pairlist node of a constant pool.
    fn bytecode_lang(&mut self, t: i32, shared: &mut Shared) -> Result<Rc<RObject>> {
        self.nested(|items| items.bytecode_nodes(t, shared))
    }

    /// Walked along CDR iteratively, like [`Self::pairlist`].
    fn bytecode_nodes(&mut self, mut t: i32, shared: &mut Shared) -> Result<Rc<RObject>> {
        let mut items: Vec<Cell> = Vec::new();
        let mut attributes = Vec::new();
        let mut sexptype = LIST;
        // Which cells start a list that is used again, and its number.
        let mut definitions = Vec::new();
        let end = loop {
            let is_defined = t == i32::from(BCREPDEF);
            if is_defined {
                let number = self.w.int()?;
                self.memory.push(&mut definitions, (number, items.len()))?;
                t = self.w.int()?;
            }
            let (node, has_attr) = match u8::try_from(t) {
                Ok(BCREPREF) => {
                    let i = self.w.int()?;
                    let known = shared.get(&i).cloned();
                    let known = known.ok_or_else(|| {
                        self.malformed(format!("unknown bytecode reference #{i}"))
                    })?;
                    self.reuse(&known)?;
                    break known.object;
                }
                Ok(ATTRLANG) => (LANG, true),
                Ok(ATTRLIST) => (LIST, true),
                Ok(t @ (LANG | LIST)) => (t, false),
                // After a padding 0.
                _ => {
                    let object = self.item()?;
                    break self.rc(object)?;
                }
            };
            let a = if has_attr {
                self.attributes(Role::Inside)?
            } else {
                Vec::new()
            };
            if items.is_empty() {
                sexptype = node;
                attributes = a;
            } else if is_defined && (node != LIST || !a.is_empty()) {
                return Err(self.unsupported("compiled code that uses part of a call again"));
            }
            let tag = self.tag()?;
            let car = self.w.int()?;
            let cell = Cell {
                tag,
                value: self.bytecode_lang(car, shared)?,
                locked: false,
                active: false,
            };
            self.memory.push(&mut items, cell)?;
            t = self.w.int()?;
        };
        if items.is_empty() {
            return Ok(end);
        }
        match &end.value {
            Value::Null => {}
            Value::Pairlist { items: rest, .. } => self.copy_cells(&mut items, rest)?,
            _ => return Err(self.unsupported("a pairlist that ends with a value")),
        }
        // The lists that start after the first cell of this one.
        for &(number, start) in definitions.iter().filter(|(_, start)| *start > 0) {
            let mut rest = Vec::new();
            self.copy_cells(&mut rest, items.get(start..).unwrap_or_default())?;
            let rest = self.rc(RObject::new(Value::Pairlist {
                sexptype: LIST,
                items: rest,
            }))?;
            self.share(number, rest, shared)?;
        }
        let object = self.rc(RObject {
            value: Value::Pairlist { sexptype, items },
            attributes,
            is_s4: false,
        })?;
        for (number, _) in definitions.iter().filter(|(_, start)| *start == 0) {
            self.share(*number, Rc::clone(&object), shared)?;
        }
        Ok(object)
    }

    fn share(&mut self, number: i32, object: Rc<RObject>, shared: &mut Shared) -> Result<()> {
        self.memory.count(size_of::<(i32, Known)>())?;
        // `object` contains what was read in the current one.
        let height = self.height + 1;
        shared.insert(number, Known { object, height });
        Ok(())
    }

    fn copy_cells(&mut self, to: &mut Vec<Cell>, from: &[Cell]) -> Result<()> {
        self.copied_cells += from.len();
        if self.copied_cells > MAX_COPIED_CELLS {
            return Err(self.unsupported("compiled code that repeats itself this much"));
        }
        self.memory.reserve(to, from.len())?;
        to.extend_from_slice(from);
        Ok(())
    }

    fn environment(&mut self) -> Result<RObject> {
        let locked = self.w.int()? != 0;
        let idx = self.envs.len();
        // Registered before its contents: environments may contain references to themselves.
        let empty = Environment {
            locked,
            enclosure: RObject::null(),
            frame: RObject::null(),
            hashtab: RObject::null(),
            attributes: RObject::null(),
        };
        self.memory.push(&mut self.envs, empty)?;
        self.remember(RObject::new(Value::Environment(idx)))?;
        let environment = Environment {
            locked,
            enclosure: match self.part("enclos")? {
                // Like R, here and in functions.
                RObject {
                    value: Value::Null, ..
                } => RObject::new(Value::Singleton(EMPTYENV)),
                enclosure => enclosure,
            },
            frame: self.part("frame")?,
            hashtab: self.part("hashtab")?,
            attributes: self.part("attr")?,
        };
        if let Some(registered) = self.envs.get_mut(idx) {
            *registered = environment;
        }
        Ok(RObject::new(Value::Environment(idx)))
    }

    /// `role` is the one of each of them.
    fn attributes(&mut self, role: Role) -> Result<Attributes> {
        let flags = self.w.int()?;
        let t = (flags & 0xff) as u8;
        if t == NILVALUE {
            return Ok(Vec::new());
        }
        if t != LIST {
            return Err(self.malformed(format!("attributes are of type {t}, expected a pairlist")));
        }
        let Value::Pairlist { mut items, .. } = self
            .nested(|items| items.pairlist(flags, Step::Attribute, role))?
            .value
        else {
            return Ok(Vec::new());
        };
        if !self.repeated_names(&items)?.is_empty() {
            return Err(self.unsupported("two attributes of the same name"));
        }
        let mut attributes = Vec::new();
        self.memory.reserve(&mut attributes, items.len())?;
        for Cell { tag, value, .. } in items.drain(..) {
            let name = tag.ok_or_else(|| self.malformed("an attribute without a name"))?;
            // S4 slots cannot hold NULL, so R stores the symbol `\001NULL\001` instead.
            let value = match &value.value {
                Value::Symbol(s) if s.text() == Some("\u{1}NULL\u{1}") => {
                    self.rc(RObject::null())?
                }
                _ => value,
            };
            attributes.push((name, value));
        }
        self.memory.free(items);
        Ok(attributes)
    }

    /// The attributes and the environment of a function or of a promise.
    fn start(&mut self, flags: i32) -> Result<(Attributes, Option<Box<RObject>>)> {
        let attributes = match flags & HAS_ATTR {
            0 => Vec::new(),
            _ => self.attributes(Role::Inside)?,
        };
        let environment = match flags & HAS_TAG {
            0 => None,
            _ => Some(self.boxed_part("environment")?),
        };
        Ok((attributes, environment))
    }

    fn closure(&mut self, flags: i32) -> Result<RObject> {
        let (attributes, environment) = self.start(flags)?;
        let environment = environment
            .filter(|environment| !matches!(environment.value, Value::Null))
            .unwrap_or_else(|| Box::new(RObject::new(Value::Singleton(BASEENV))));
        Ok(RObject {
            value: Value::Closure {
                environment,
                formals: self.boxed_part("formals")?,
                body: self.boxed_part("body")?,
            },
            attributes,
            is_s4: flags >> 12 & S4_MASK != 0,
        })
    }

    fn promise(&mut self, flags: i32) -> Result<RObject> {
        let (attributes, environment) = self.start(flags)?;
        Ok(RObject {
            value: Value::Promise {
                environment,
                value: self.boxed_part("value")?,
                code: self.boxed_part("code")?,
            },
            attributes,
            is_s4: false,
        })
    }

    /// Pairlist-like nodes, walked along CDR iteratively so long lists don't recurse.
    /// `role` is the one of each value.
    fn pairlist(
        &mut self,
        mut flags: i32,
        step: fn(Rc<Name>) -> Step,
        role: Role,
    ) -> Result<RObject> {
        let sexptype = (flags & 0xff) as u8;
        let is_s4 = flags >> 12 & S4_MASK != 0;
        let mut items: Vec<Cell> = Vec::new();
        let mut attributes = Vec::new();
        loop {
            if flags & HAS_ATTR != 0 {
                let a = self.attributes(Role::Inside)?;
                // R shows those of the first node only.
                if items.is_empty() {
                    attributes = a;
                }
            }
            let tag = match flags & HAS_TAG {
                0 => None,
                _ => self.tag()?,
            };
            let place = match &tag {
                Some(name) => step(Rc::clone(name)),
                None => Step::Element(items.len() as u64),
            };
            let value = self.at(place, |items| items.item_as(role))?;
            let cell = Cell {
                locked: flags >> 12 & LOCKED_MASK != 0,
                active: flags >> 12 & ACTIVE_MASK != 0,
                value: self.rc(value)?,
                tag,
            };
            self.memory.push(&mut items, cell)?;
            flags = self.w.int()?;
            match (flags & 0xff) as u8 {
                NILVALUE => break,
                // R shows no difference between a call that goes on as a list or as a call.
                t if is_pairlike(t) => {}
                _ => return Err(self.unsupported("a pairlist that ends with a value")),
            }
        }
        Ok(RObject {
            value: Value::Pairlist { sexptype, items },
            attributes,
            is_s4,
        })
    }

    /// The name of a cell, or `NULL`.
    fn tag(&mut self) -> Result<Option<Rc<Name>>> {
        match self.item()?.value {
            Value::Null => Ok(None),
            Value::Symbol(name) => Ok(Some(name)),
            _ => Err(self.malformed("a tag that is not a symbol")),
        }
    }

    /// An object that is needed whatever its length.
    fn whole_item(&mut self) -> Result<RObject> {
        let largest = std::mem::replace(&mut self.largest, u64::MAX);
        let object = self.item();
        self.largest = largest;
        object
    }

    /// A vector that R stores in its own way. Packages can add theirs, and what R
    /// then shows depends on the packages that are installed.
    fn altrep(&mut self, role: Role) -> Result<Value> {
        let Value::Pairlist { items, .. } = self.part("altinfo")?.value else {
            return Err(self.malformed("ALTREP info is not a pairlist"));
        };
        let mut names = items.iter().map(|cell| match &cell.value.value {
            Value::Symbol(name) => name.text(),
            _ => None,
        });
        let (Some(Some(class)), Some(Some(package))) = (names.next(), names.next()) else {
            return Err(self.malformed("ALTREP info without a class"));
        };
        match (package, class) {
            ("base", "compact_intseq") => self.compact_sequence(INT),
            ("base", "compact_realseq") => self.compact_sequence(REAL),
            ("base", "deferred_string") => self.deferred_string(),
            (
                "base",
                "wrap_logical" | "wrap_integer" | "wrap_real" | "wrap_complex" | "wrap_string"
                | "wrap_raw" | "wrap_list",
            ) => self.wrapper(role),
            _ => {
                let (class, package) = (shorten(class), shorten(package));
                Err(self.unsupported(format!("vectors of class {class} of package {package}")))
            }
        }
    }

    /// The state is (length, start, step), and the values are not in the file.
    /// Only integers have a state of integers, or one that is rounded.
    fn compact_sequence(&mut self, sexptype: u8) -> Result<Value> {
        let state = match self.whole_item()?.value {
            Value::Real(v) => v.get(..3).map(|v| v.to_vec()),
            Value::Integer(v) if sexptype == INT => v
                .get(..3)
                .map(|v| v.iter().copied().map(f64::from).collect()),
            _ => None,
        };
        let Some(&[len, mut start, mut step]) = state.as_deref() else {
            return Err(self.malformed("bad compact sequence"));
        };
        if sexptype == INT {
            (start, step) = (start.trunc(), step.trunc());
        }
        if !(0.0..MAX_LENGTH).contains(&len) || step.abs() != 1.0 {
            return Err(self.malformed("bad compact sequence"));
        }
        let len = len as u64;
        let integers = -f64::from(i32::MAX)..=f64::from(i32::MAX);
        let last = start + step * (len.max(1) - 1) as f64;
        if sexptype == INT && !(integers.contains(&start) && integers.contains(&last)) {
            return Err(self.malformed("a sequence of integers that are too large"));
        }
        let mut sequence = Skipped {
            offset: self.w.consumed(),
            sexptype,
            len,
            first: Value::Null,
            source: Source::Sequence { start, step },
        };
        if len > self.largest {
            sequence.first = sequence.sequence(start, step, 0..len.min(FIRST), &mut self.memory)?;
            return self.skipped(sequence);
        }
        sequence.sequence(start, step, 0..len, &mut self.memory)
    }

    /// Strings stored as the numbers they come from, with R's `scipen` option.
    fn deferred_string(&mut self) -> Result<Value> {
        self.pair()?;
        let numbers = self.item()?.value;
        let known = match &numbers {
            Value::Integer(_) | Value::Real(_) => true,
            Value::Skipped(vector) => matches!(vector.sexptype, INT | REAL),
            _ => false,
        };
        if !known {
            return Err(self.malformed("strings made from something else than numbers"));
        }
        let scipen = match self.whole_item()?.value {
            Value::Integer(v) => v.first().copied(),
            _ => None,
        };
        let scipen = scipen.ok_or_else(|| self.malformed("strings without their options"))?;
        if let Value::Skipped(numbers) = numbers {
            let first = texts(&numbers.first, scipen, &mut self.memory)?;
            return self.skipped(Skipped {
                offset: self.w.consumed(),
                sexptype: STR,
                len: numbers.len,
                first,
                source: Source::Numbers { numbers, scipen },
            });
        }
        texts(&numbers, scipen, &mut self.memory)
    }

    /// A plain vector, with what R knows about it: whether it is sorted, has NAs.
    fn wrapper(&mut self, role: Role) -> Result<Value> {
        self.pair()?;
        // R shows the attributes of the wrapper, not those of this vector.
        let vector = self.item_as(role)?.value;
        self.item()?;
        match vector {
            Value::Logical(_)
            | Value::Integer(_)
            | Value::Real(_)
            | Value::Complex(_)
            | Value::Raw(_)
            | Value::Character(_)
            | Value::List(_)
            | Value::Skipped(_) => Ok(vector),
            _ => Err(self.malformed("a wrapper around something else than a vector")),
        }
    }

    /// Starts a single node whose end is a value and not another node.
    fn pair(&mut self) -> Result<()> {
        let flags = self.w.int()?;
        if flags & (0xff | HAS_ATTR | HAS_TAG) != i32::from(LIST) {
            return Err(self.malformed("expected a pair"));
        }
        Ok(())
    }
}

/// The text of each number, as R would write it.
pub fn texts(numbers: &Value, scipen: i32, memory: &mut Memory) -> Result<Value> {
    let mut strings = Strings::default();
    match numbers {
        Value::Real(v) => {
            for &x in v {
                let text = number::text(x, scipen);
                let string = match &text {
                    _ if is_na(x) => None,
                    Some(text) => Some((TextEncoding::Utf8, text.as_bytes())),
                    None => Some((TextEncoding::Number, &*format!("{x:?}").into_bytes())),
                };
                strings.push(string, memory)?;
            }
        }
        Value::Integer(v) => {
            for &x in v {
                let text = x.to_string();
                let string = (TextEncoding::Utf8, text.as_bytes());
                strings.push((x != NA_INTEGER).then_some(string), memory)?;
            }
        }
        _ => {
            return Err(Error::Unsupported {
                what: "strings made from something else than numbers".into(),
                path: Path::default(),
                offset: 0,
            });
        }
    }
    Ok(Value::Character(strings))
}

/// Whether a double is `NA` and not `NaN`.
fn is_na(x: f64) -> bool {
    x.is_nan() && x.to_bits() & 0xffff_ffff == 1954
}

#[cfg(test)]
mod tests {
    use std::io;

    use super::*;
    use crate::memory::OVERHEAD;

    /// A version 2 file, uncompressed, that holds these numbers.
    fn file(numbers: &[u32]) -> Vec<u8> {
        let header = [2, 0, 0];
        let numbers = header.iter().chain(numbers);
        let bytes = numbers.flat_map(|number| number.to_be_bytes());
        b"X\n".iter().copied().chain(bytes).collect()
    }

    fn read(numbers: &[u32]) -> Result<RObject> {
        parse(
            &mut file(numbers).as_slice(),
            u64::MAX,
            &mut Kept::default(),
        )
        .map(|document| document.root)
    }

    const NIL: u32 = NILVALUE as u32;
    /// The symbol `aaaa`, and an attribute of this name.
    const SYMBOL: [u32; 4] = [1, 9, 4, 0x6161_6161];
    const ATTRIBUTE: [u32; 9] = [2 + 1024, 1, 9, 4, 0x6161_6161, 13, 1, 5, NIL];
    const GLOBAL: u32 = GLOBALENV as u32;

    /// `list(list(5L), <unknown>)`
    #[test]
    fn errors_say_where_they_are() {
        let error = read(&[19, 2, 19, 1, 13, 1, 5, 99]).unwrap_err();
        assert_eq!(
            error.to_string(),
            "cannot read objects of unknown type 99 at [[2]] (byte 46)"
        );
    }

    /// A name of a builtin, where its length is not one.
    #[test]
    fn lengths_of_names_are_written_like_others() {
        let message = |length: i32| read(&[8, length as u32]).unwrap_err().to_string();
        assert_eq!(message(100_000), "a name of 100,000 bytes (byte 22)");
        assert_eq!(message(-100_000), "a name of -100,000 bytes (byte 22)");
    }

    /// Packages written in C make such calls. R shows them like any other, and
    /// hides the attributes of the second cell.
    #[test]
    fn a_call_can_continue_with_a_call() {
        // The attribute is named `NA`, which takes no letters.
        let attribute = [2 + 1024, 1, 9, u32::MAX, 13, 0, NIL];
        let call = [&[6, NIL, 6 + 512][..], &attribute, &[NIL, NIL]].concat();
        let compiled = [21, 1, 13, 0, 1, 6, NIL, 0, NIL, 6, NIL, 0, NIL, 0, NIL];
        for file in [call.as_slice(), &compiled] {
            let object = read(file).unwrap();
            assert!(object.attributes.is_empty());
            let mut value = object.value;
            if let Value::Bytecode(constants) = value {
                value = constants[0].value.clone();
            }
            let Value::Pairlist { sexptype, items } = value else {
                panic!("not a call");
            };
            assert_eq!((sexptype, items.len()), (LANG, 2));
        }
    }

    /// In compiled code, `244, 1` gives the number 1 to what follows, here the
    /// end of a pairlist, and `243, 1` uses it again.
    #[test]
    fn the_end_of_a_pairlist_can_be_shared() {
        let code = [21, 2, 13, 0, 2];
        let first = [2, NIL, 0, NIL, 244, 1, 2, NIL, 0, 13, 0, 0, NIL];
        let second = [2, NIL, 0, NIL, 243, 1];
        let object = read(&[&code[..], &first, &second].concat()).unwrap();
        let Value::Bytecode(constants) = object.value else {
            panic!("not compiled code");
        };
        for constant in constants {
            let Value::Pairlist { items, .. } = &constant.value else {
                panic!("not a pairlist");
            };
            assert_eq!(items.len(), 2);
            assert!(matches!(items[0].value.value, Value::Null));
            assert!(matches!(items[1].value.value, Value::Integer(_)));
        }
    }

    /// Each pairlist adds a cell to the one before: together, a quadratic number.
    #[test]
    fn copies_of_shared_cells_are_limited() {
        let lists = 5000;
        let mut numbers = vec![21, lists, 13, 0, lists];
        numbers.extend([244, 0, 2, NIL, 0, NIL, 0, NIL]);
        for i in 1..lists {
            numbers.extend([244, i, 2, NIL, 0, NIL, 243, i - 1]);
        }
        let error = read(&numbers).unwrap_err().to_string();
        assert!(error.contains("repeats itself"), "{error}");
    }

    /// A file that repeats something without end reaches the limit of memory. In
    /// WebAssembly, it does so before it uses much more than that.
    #[test]
    fn everything_that_grows_is_counted() {
        const LIMIT: u64 = 64 << 20;
        const MANY: u32 = 2_000_000_000;
        let text = &SYMBOL[1..];
        let list = vec![19, MANY];
        let pointer = [&[19, MANY, 22 + 512, NIL, NIL][..], &ATTRIBUTE].concat();
        let cases = [
            ("NULL", list.clone(), vec![NIL]),
            ("symbols", list.clone(), SYMBOL.to_vec()),
            ("cells", vec![], vec![2, NIL]),
            (
                "named cells",
                [&[2 + 1024][..], &SYMBOL].concat(),
                vec![NIL, 2 + 1024, 511],
            ),
            (
                "attributes",
                list.clone(),
                [&[13 + 512, 0][..], &ATTRIBUTE].concat(),
            ),
            ("strings", vec![16, MANY], text.to_vec()),
            ("NA", vec![16, MANY], vec![9, u32::MAX]),
            ("a string", vec![16, 1, 9, MANY], vec![0x6161_6161]),
            ("numbers", vec![13, MANY], vec![7]),
            ("short vectors", list.clone(), vec![13, 1, 7]),
            ("short texts", list.clone(), [&[16, 1][..], text].concat()),
            ("builtins", list.clone(), [&[8][..], &text[1..]].concat()),
            ("environments", list.clone(), vec![4, 0, NIL, NIL, NIL, NIL]),
            (
                "namespaces",
                list.clone(),
                [&[249, 0, 1][..], text].concat(),
            ),
            ("functions", list.clone(), vec![3 + 1024, NIL, NIL, NIL]),
            ("promises", list.clone(), vec![5, NIL, NIL]),
            ("pointers", list.clone(), vec![22, NIL, NIL]),
            ("references", pointer, vec![511]),
            ("compiled code", list, vec![21, 1, 13, 0, 1, NIL, NIL]),
            ("constants", vec![21, 1, 13, 0, MANY], vec![NIL, NIL]),
            (
                "calls",
                vec![21, 1, 13, 0, MANY],
                vec![6, NIL, 0, NIL, 0, NIL],
            ),
            (
                "shared",
                vec![21, 1, 13, 0, 1],
                vec![244, 1, 2, NIL, 0, NIL],
            ),
        ];
        let before = used_memory();
        for (what, start, repeated) in cases {
            let repeated: Vec<u8> = repeated.iter().flat_map(|x| x.to_be_bytes()).collect();
            let chunk = repeated.repeat(1000);
            let mut input = io::Cursor::new(file(&start)).chain(Endless(io::Cursor::new(chunk)));
            input
                .by_ref()
                .take(14)
                .read_to_end(&mut Vec::new())
                .unwrap();
            let mut kept = Kept::default();
            let mut items = items(&mut input, &mut kept);
            items.memory = Memory::new(LIMIT);
            let error = items.item().unwrap_err();
            drop(items);
            assert!(matches!(error, Error::TooLarge), "{what}: {error}");
            let used = used_memory() - before;
            assert!(used < 2 * LIMIT as usize, "{what}: {used} bytes");
        }
    }

    /// A list of factors or of points has millions of small attributes. What is
    /// needed while they are read must not count once they are.
    #[test]
    fn small_objects_are_counted_once() {
        const COUNT: usize = 1000;
        let object = [13 + 512, 1, 7, 2 + 1024, 511, 13, 1, 5, NIL].repeat(COUNT);
        let file = file(&[&[19, 1 + COUNT as u32][..], &SYMBOL, &object].concat());
        let mut input = &file[14..];
        let mut kept = Kept::default();
        let mut items = items(&mut input, &mut kept);
        let allocated = [
            size_of::<i32>(),
            size_of::<(Rc<Name>, Rc<RObject>)>(),
            size_of::<RObject>(),
            size_of::<i32>(),
        ];
        let object =
            size_of::<RObject>() + allocated.map(|size| OVERHEAD + size).iter().sum::<usize>();
        items.memory = Memory::new((COUNT * object * 11 / 10) as u64);
        items.item().unwrap();
    }

    #[test]
    fn different_names_are_counted() {
        const COUNT: u32 = 50;
        let mut list = vec![19, COUNT];
        for i in 0..COUNT {
            list.extend([1, 9, 10_000, 0x6161_6141 + i]);
            list.extend([0x6161_6161; 2499]);
        }
        let file = file(&list);
        let mut input = &file[14..];
        let mut kept = Kept::default();
        let mut items = items(&mut input, &mut kept);
        items.memory = Memory::new(10_000 * u64::from(COUNT));
        assert!(matches!(items.item(), Err(Error::TooLarge)));
    }

    fn items<'a>(input: &'a mut dyn Read, kept: &'a mut Kept) -> Items<'a, Binary<'a>> {
        Items::new(Binary::xdr(ByteReader::new(input)), u64::MAX, kept)
    }

    struct Endless(io::Cursor<Vec<u8>>);

    impl Read for Endless {
        fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
            if self.0.position() == self.0.get_ref().len() as u64 {
                self.0.set_position(0);
            }
            self.0.read(out)
        }
    }

    /// The memory of WebAssembly never shrinks. Elsewhere, nobody can tell.
    fn used_memory() -> usize {
        #[cfg(target_arch = "wasm32")]
        return core::arch::wasm32::memory_size::<0>() * 65536;
        #[cfg(not(target_arch = "wasm32"))]
        0
    }

    /// In compiled code, each constant can be a call of the one before, which the
    /// file then holds once.
    #[test]
    fn depth_includes_what_is_shared() {
        let chain = |depth: u32| {
            let mut numbers = vec![21, depth, 13, 0, depth, 244, 0, 6, NIL, 0, NIL, 0, NIL];
            for i in 1..depth {
                numbers.extend([244, i, 6, NIL, 243, i - 1, 0, NIL]);
            }
            read(&numbers)
        };
        // The calls are in the code, and NULL counts twice in the first one.
        assert!(chain(MAX_DEPTH - 3).is_ok());
        let error = chain(MAX_DEPTH - 2).unwrap_err().to_string();
        assert!(error.contains("this deep"), "{error}");
    }

    #[test]
    fn compiled_code_has_attributes() {
        let code = [&[21 + 512, 1, 13, 0, 1, NIL, NIL][..], &ATTRIBUTE].concat();
        let object = read(&code).unwrap();
        assert!(matches!(object.value, Value::Bytecode(_)));
        assert_eq!(object.attributes.len(), 1);
    }

    /// R would use whatever is in memory.
    #[test]
    fn texts_of_numbers_need_their_options() {
        let class = [b"defe", b"rred", b"_str", b"ing\0"].map(|text| u32::from_be_bytes(*text));
        // The class has 15 letters: 16 bytes here, the last of which starts a number.
        let mut numbers = vec![238, 2, 1, 9, 15];
        numbers.extend(class);
        let bytes = file(&numbers);
        let read = |options: &[u32]| {
            let rest = [
                &[2, 1, 9, 4, u32::from_be_bytes(*b"base"), NIL, 2, 13, 1, 7],
                options,
            ];
            let rest = rest.concat();
            let mut bytes = bytes[..bytes.len() - 1].to_vec();
            bytes.extend(rest.iter().chain(&[NIL]).flat_map(|x| x.to_be_bytes()));
            parse(&mut bytes.as_slice(), u64::MAX, &mut Kept::default())
        };
        assert!(read(&[13, 1, 0]).is_ok());
        for options in [&[13, 0][..], &[10, 1, 0], &[14, 1, 0, 0], &[NIL]] {
            assert!(read(options).is_err());
        }
    }

    /// Whether its vectors are read, kept or left out.
    #[test]
    fn a_cut_file_says_where_it_ends() {
        let text = 0x6161_6161;
        let strings = [16, 2, 9, 4, text, 9, 8, text, text];
        let numbers = [14, 2, 1, 2, 3, 4];
        let content = file(&[&[19 + 256, 3][..], &numbers, &strings, &[13, 2, 1, 2]].concat());
        for end in 14..content.len() {
            for (largest, room) in [(u64::MAX, 0), (0, usize::MAX), (0, 0)] {
                let cut = content.get(..end).unwrap();
                let error = crate::read(|| Ok(cut), largest, room).unwrap_err();
                assert_eq!(error.to_string(), format!("it ends after {end} bytes"));
            }
        }
    }

    /// Strings are taken from the buffer, but for those that it cuts.
    #[test]
    fn strings_are_read_across_buffers() {
        let text = |i: usize| match i % 1000 {
            0 => "x".repeat(70_000),
            1 => "é".repeat(i % 9),
            _ => i.to_string(),
        };
        let mut bytes = file(&[16, 30_000]);
        for i in 0..30_000 {
            let text = text(i);
            bytes.extend(
                [1 << 15 | 9, text.len() as u32]
                    .map(u32::to_be_bytes)
                    .concat(),
            );
            bytes.extend(text.bytes());
        }
        let read = |bytes: &[u8]| parse(&mut &*bytes, u64::MAX, &mut Kept::default());
        let Value::Character(strings) = read(&bytes).unwrap().root.value else {
            panic!("not strings");
        };
        assert_eq!(strings.len(), 30_000);
        for (i, string) in strings.iter().enumerate() {
            assert_eq!(string.and_then(|x| x.text), Some(text(i).into()));
        }
        let last = bytes.len();
        bytes[last - 1] = 0;
        let error = read(&bytes).unwrap_err().to_string();
        assert!(error.contains("a string with a zero byte"), "{error}");
    }

    #[test]
    fn depth_is_limited() {
        let nested = |depth: u32| {
            let mut numbers = [19, 1].repeat(depth as usize);
            numbers.push(NIL);
            numbers
        };
        let test = move || {
            assert!(read(&nested(MAX_DEPTH - 1)).is_ok());
            let error = read(&nested(MAX_DEPTH)).unwrap_err().to_string();
            let place = "[[1]]".repeat(8);
            let expected =
                format!("objects this deep inside each other at {place}... (byte 6,418)");
            assert_eq!(error, format!("cannot read {expected}"));
        };
        if cfg!(target_family = "wasm") {
            return test();
        }
        // The stack that WebAssembly is given.
        let thread = std::thread::Builder::new().stack_size(4 << 20).spawn(test);
        thread.unwrap().join().unwrap();
    }

    /// Like the functions that `setClass()` gives.
    #[test]
    fn a_function_can_be_an_s4_object() {
        let function = |mark: u32| read(&[3 + 1024 + (mark << 12), GLOBAL, NIL, NIL]).unwrap();
        assert!(function(16).is_s4);
        assert!(!function(0).is_s4);
    }

    /// R can put a vector in a wrapper, whose attributes and mark replace its own.
    #[test]
    fn a_wrapper_hides_what_it_wraps() {
        let class = [b"wrap", b"_int", b"eger"].map(|text| u32::from_be_bytes(*text));
        let package = u32::from_be_bytes(*b"base");
        let class = [&[2, 1, 9, 12][..], &class, &[2, 1, 9, 4, package, NIL]].concat();
        let attribute = [2 + 1024, 1, 9, u32::MAX, 13, 0, NIL];
        let vector = [&[13 + 512, 1, 7][..], &attribute].concat();
        let state = [&[2][..], &vector, &[13, 0]].concat();
        let read = |mark: u32, end: &[u32]| {
            let start = [238 + (mark << 12)];
            read(&[&start[..], &class, &state, end].concat()).unwrap()
        };
        let plain = read(0, &[NIL]);
        assert!(matches!(&plain.value, Value::Integer(x) if x == &[7]));
        assert!(plain.attributes.is_empty() && !plain.is_s4);
        let marked = read(16, &attribute);
        assert!(marked.attributes.len() == 1 && marked.is_s4);
    }

    #[test]
    fn sequences_of_integers_stay_in_range() {
        let sequence = |start: f64| {
            let state = [3.0, start, 1.0].map(f64::to_bits);
            let state = state.iter().flat_map(|x| [(x >> 32) as u32, *x as u32]);
            let mut numbers = vec![14, 3];
            numbers.extend(state);
            let file = file(&numbers);
            let mut input = file.get(14..).unwrap();
            let mut kept = Kept::default();
            items(&mut input, &mut kept).compact_sequence(INT)
        };
        let Value::Integer(numbers) = sequence(2_147_483_645.0).unwrap() else {
            panic!("not integers");
        };
        assert_eq!(numbers, [2_147_483_645, 2_147_483_646, 2_147_483_647]);
        assert!(sequence(2_147_483_646.0).is_err());
    }

    /// 3 integers that say they are 2 billion, or 2^32 + 3.
    #[test]
    fn an_announced_length_is_not_trusted() {
        for length in [&[2_000_000_000][..], &[u32::MAX, 1, 3]] {
            let file = [&[13], length, &[1, 2, 3]].concat();
            let error = read(&file).unwrap_err();
            assert!(matches!(error, Error::UnexpectedEof { .. }), "{error}");
        }
    }
}
