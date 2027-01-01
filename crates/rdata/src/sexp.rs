//! R object model produced by the parser.

use std::rc::Rc;

use crate::on_demand::Skipped;
use crate::text::{Name, Native, Strings};

/// SEXPTYPE codes as written in R's serialization stream (see R's `serialize.c`).
pub mod sexptype {
    pub const SYM: u8 = 1;
    pub const LIST: u8 = 2;
    pub const CLO: u8 = 3;
    pub const ENV: u8 = 4;
    pub const PROM: u8 = 5;
    pub const LANG: u8 = 6;
    pub const SPECIAL: u8 = 7;
    pub const BUILTIN: u8 = 8;
    pub const CHAR: u8 = 9;
    pub const LGL: u8 = 10;
    pub const INT: u8 = 13;
    pub const REAL: u8 = 14;
    pub const CPLX: u8 = 15;
    pub const STR: u8 = 16;
    pub const DOT: u8 = 17;
    pub const VEC: u8 = 19;
    pub const EXPR: u8 = 20;
    pub const BCODE: u8 = 21;
    pub const EXTPTR: u8 = 22;
    pub const WEAKREF: u8 = 23;
    pub const RAW: u8 = 24;
    pub const S4: u8 = 25;
    pub const ALTREP: u8 = 238;
    /// Inside byte code constant pools only.
    pub const BCREPREF: u8 = 243;
    pub const BCREPDEF: u8 = 244;
    pub const ATTRLIST: u8 = 239;
    pub const ATTRLANG: u8 = 240;
    pub const BASEENV: u8 = 241;
    pub const EMPTYENV: u8 = 242;
    pub const PACKAGE: u8 = 248;
    pub const NAMESPACE: u8 = 249;
    pub const BASENAMESPACE: u8 = 250;
    pub const MISSINGARG: u8 = 251;
    pub const UNBOUNDVALUE: u8 = 252;
    pub const GLOBALENV: u8 = 253;
    pub const NILVALUE: u8 = 254;
    pub const REF: u8 = 255;
}

/// R's integer/logical NA.
pub const NA_INTEGER: i32 = i32::MIN;
/// R's `NA_real_`: a NaN whose low word is 1954.
pub const NA_REAL: f64 = f64::from_bits(0x7ff0_0000_0000_07a2);

/// Cloned only where the file refers to something again: names and
/// environments, whose copies share their content.
#[derive(Debug, Clone)]
pub enum Value {
    Null,
    Symbol(Rc<Name>),
    /// Pairlists, calls and `...`.
    Pairlist {
        sexptype: u8,
        items: Vec<Cell>,
    },
    Closure {
        environment: Box<RObject>,
        formals: Box<RObject>,
        body: Box<RObject>,
    },
    /// Without an environment once its value is known.
    Promise {
        environment: Option<Box<RObject>>,
        value: Box<RObject>,
        code: Box<RObject>,
    },
    /// `NA` is `i32::MIN`, here and in integers. Any other number but 0 is `TRUE`.
    Logical(Vec<i32>),
    Integer(Vec<i32>),
    /// `NA` is a NaN whose lower 32 bits are 1954. The others are `NaN`.
    Real(Vec<f64>),
    Complex(Vec<[f64; 2]>),
    Raw(Vec<u8>),
    Character(Strings),
    List(Vec<RObject>),
    Expression(Vec<RObject>),
    /// S4 object; its slots are the attributes.
    S4,
    /// Index into [`Document::environments`].
    Environment(usize),
    Builtin {
        special: bool,
        name: String,
    },
    ExternalPointer,
    WeakReference,
    /// Singleton environments and markers (globalenv, baseenv, missing arg, ...).
    Singleton(u8),
    /// Byte-compiled code: the constant pool, which holds the original
    /// expression first.
    Bytecode(Vec<Rc<RObject>>),
    /// The environment of a package or its namespace, identified by its name and
    /// maybe its version.
    Reference {
        sexptype: u8,
        info: Rc<Strings>,
    },
    /// A vector longer than what the caller wanted. It may be in
    /// [`Document::kept`].
    Skipped(Box<Skipped>),
}

impl Value {
    /// Bytes of memory that the elements of an atomic vector use, or a little
    /// less.
    pub fn size(&self) -> usize {
        match self {
            Value::Logical(x) | Value::Integer(x) => size_of_val(x.as_slice()),
            Value::Real(x) => size_of_val(x.as_slice()),
            Value::Complex(x) => size_of_val(x.as_slice()),
            Value::Raw(x) => x.len(),
            Value::Character(x) => x.size(),
            _ => 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct RObject {
    pub value: Value,
    pub attributes: Vec<(Rc<Name>, Rc<RObject>)>,
    /// Marked as an S4 object, whatever its type.
    pub is_s4: bool,
}

/// One node of a pairlist. Compiled code can use the same value many times.
#[derive(Debug, Clone)]
pub struct Cell {
    pub tag: Option<Rc<Name>>,
    pub value: Rc<RObject>,
    /// For the variables of an environment.
    pub locked: bool,
    pub active: bool,
}

impl RObject {
    pub fn new(value: Value) -> Self {
        RObject {
            value,
            attributes: Vec::new(),
            is_s4: false,
        }
    }

    pub fn null() -> Self {
        Self::new(Value::Null)
    }
}

/// An environment read from the stream. Environments can reference themselves,
/// so objects point to them by index instead of owning them.
#[derive(Debug)]
pub struct Environment {
    pub locked: bool,
    pub enclosure: RObject,
    pub frame: RObject,
    pub hashtab: RObject,
    pub attributes: RObject,
}

/// How the stream encodes numbers and strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Encoding {
    /// Big-endian binary, R's default.
    Xdr,
    /// `ascii = TRUE` (decimal) or `ascii = NA` (hexadecimal doubles).
    Ascii,
    /// `xdr = FALSE`: the writer's native byte order, read as little-endian.
    Binary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// `saveRDS()`: a single object.
    Rds,
    /// `save()` (`.RData`, `.rda`, `.Robj`): `NULL` or a pairlist of named
    /// objects, without those that `load()` replaces by another of the same name.
    RData,
}

/// Result of parsing one stream.
#[derive(Debug)]
pub struct Document {
    pub format: Format,
    pub root: RObject,
    pub environments: Vec<Environment>,
    /// Long vectors that were read, by [`Skipped::offset`].
    pub kept: Vec<(u64, Value)>,
    /// Whether others are only in the file.
    pub is_partial: bool,
    pub(crate) encoding: Encoding,
    pub(crate) native: Native,
}
