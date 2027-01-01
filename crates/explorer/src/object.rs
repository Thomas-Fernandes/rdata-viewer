//! What R functions such as `class()`, `dim()` and `names()` say of an object.

use std::rc::Rc;

use rdata::sexptype::*;
use rdata::{Cell, Document, Environment, Name, RObject, Value};

/// Compiled code starts with the code that it comes from.
pub fn resolve(object: &RObject) -> &RObject {
    match &object.value {
        Value::Bytecode(constants) => constants.first().map_or(object, |code| resolve(code)),
        // R only ever shows the value.
        Value::Promise { value, .. } if is_known(value) => resolve(value),
        _ => object,
    }
}

fn is_known(value: &RObject) -> bool {
    !matches!(value.value, Value::Singleton(UNBOUNDVALUE))
}

pub fn attribute<'a>(object: &'a RObject, name: &str) -> Option<&'a RObject> {
    let mut attributes = object.attributes.iter();
    let (_, value) = attributes.find(|(other, _)| other.text() == Some(name))?;
    Some(value)
}

/// The elements of an attribute that holds a few strings.
pub fn strings(object: &RObject, name: &str) -> Vec<String> {
    attribute(object, name).map(texts).unwrap_or_default()
}

pub fn texts(object: &RObject) -> Vec<String> {
    let Value::Character(strings) = &object.value else {
        return Vec::new();
    };
    let text = |string: Option<rdata::Text>| {
        string.map_or("NA".into(), |x| {
            x.text
                .map_or_else(|| x.bytes.escape_ascii().to_string(), |x| x.into_owned())
        })
    };
    strings.iter().map(text).collect()
}

/// The whole numbers of an attribute.
pub fn integers(object: &RObject, name: &str) -> Option<Vec<i64>> {
    match &attribute(object, name)?.value {
        Value::Integer(x) => Some(x.iter().map(|&x| x.into()).collect()),
        Value::Real(x) => Some(x.iter().map(|&x| x as i64).collect()),
        _ => None,
    }
}

/// The class that an object was given.
pub fn own_class(object: &RObject) -> Vec<String> {
    strings(object, "class")
}

pub fn inherits(object: &RObject, class: &str) -> bool {
    own_class(object).iter().any(|other| other == class)
}

/// What the numbers of a factor stand for. Always strings.
pub fn levels(object: &RObject) -> Option<&RObject> {
    let levels = attribute(object, "levels").filter(|_| inherits(object, "factor"))?;
    (type_of(levels) == "character").then_some(levels)
}

/// The number of levels of a factor when they are not read yet.
pub fn unread_levels(object: &RObject) -> Option<u64> {
    match &levels(object)?.value {
        Value::Skipped(levels) => Some(levels.len),
        _ => None,
    }
}

/// `names()`: those of an array of one dimension are with its dimensions.
pub fn names(object: &RObject) -> Option<&RObject> {
    let is_array = matches!(dim(object).as_deref(), Some([_]));
    let side = side_names(object, 0).filter(|_| is_array);
    side.or_else(|| attribute(object, "names"))
}

/// The names of the rows, or of the columns, of a matrix.
pub fn side_names(object: &RObject, side: usize) -> Option<&RObject> {
    let Value::List(sides) = &attribute(object, "dimnames")?.value else {
        return None;
    };
    let names = sides.get(side)?;
    (!matches!(names.value, Value::Null)).then_some(names)
}

/// The attributes of an object. Those of an environment are next to its
/// variables, as many objects can refer to it.
pub fn attributes<'a>(document: &'a Document, object: &'a RObject) -> Vec<Attribute<'a>> {
    if let Value::Environment(i) = object.value {
        let attributes = document.environments.get(i).map(|x| &x.attributes.value);
        let Some(Value::Pairlist { items, .. }) = attributes else {
            return Vec::new();
        };
        let named = |cell: &'a Cell| Some((&**cell.tag.as_ref()?, &*cell.value));
        return items.iter().filter_map(named).collect();
    }
    let attributes = object.attributes.iter();
    attributes
        .map(|(name, value)| (&**name, &**value))
        .collect()
}

pub type Attribute<'a> = (&'a Name, &'a RObject);

/// `class()`: R gives one to the objects that have none.
pub fn class(document: &Document, object: &RObject) -> Vec<String> {
    let mut attributes = attributes(document, object).into_iter();
    let own = attributes.find(|(name, _)| name.text() == Some("class"));
    let own = own.map(|(_, class)| texts(class)).unwrap_or_default();
    if !own.is_empty() {
        return own;
    }
    let names: &[&str] = match (&object.value, dim(object).map(|dim| dim.len())) {
        (_, Some(2)) => &["matrix", "array"],
        (_, Some(_)) => &["array"],
        (Value::Symbol(_), _) => &["name"],
        (Value::Singleton(MISSINGARG), _) => &["name"],
        (
            Value::Pairlist {
                sexptype: LANG,
                items,
            },
            _,
        ) => &[class_of_call(items)],
        _ => match type_of(object) {
            "double" => &["numeric"],
            "closure" | "builtin" | "special" => &["function"],
            other => &[other],
        },
    };
    names.iter().map(|&name| name.to_owned()).collect()
}

fn class_of_call(items: &[Cell]) -> &str {
    match items.first().map(|head| &head.value.value) {
        Some(Value::Symbol(name)) => match name.text() {
            Some(name @ ("if" | "for" | "while" | "(" | "{" | "<-" | "=")) => name,
            _ => "call",
        },
        _ => "call",
    }
}

/// `typeof()`.
pub fn type_of(object: &RObject) -> &'static str {
    match &object.value {
        Value::Null => "NULL",
        Value::Symbol(_) => "symbol",
        Value::Pairlist { sexptype, .. } => match *sexptype {
            LANG => "language",
            DOT => "...",
            _ => "pairlist",
        },
        Value::Closure { .. } => "closure",
        Value::Promise { .. } => "promise",
        Value::Logical(_) => "logical",
        Value::Integer(_) => "integer",
        Value::Real(_) => "double",
        Value::Complex(_) => "complex",
        Value::Raw(_) => "raw",
        Value::Character(_) => "character",
        Value::List(_) => "list",
        Value::Expression(_) => "expression",
        Value::S4 if object.is_s4 => "S4",
        Value::S4 => "object",
        Value::Builtin { special: true, .. } => "special",
        Value::Builtin { .. } => "builtin",
        Value::ExternalPointer => "externalptr",
        Value::WeakReference => "weakref",
        Value::Bytecode(_) => "bytecode",
        Value::Singleton(MISSINGARG | UNBOUNDVALUE) => "symbol",
        Value::Environment(_) | Value::Singleton(_) | Value::Reference { .. } => "environment",
        Value::Skipped(vector) => match vector.sexptype {
            LGL => "logical",
            INT => "integer",
            REAL => "double",
            CPLX => "complex",
            RAW => "raw",
            _ => "character",
        },
    }
}

/// `dim()`, or `None` when the number of elements is another one.
pub fn dim(object: &RObject) -> Option<Vec<u64>> {
    if is_data_frame(object) {
        return Some(vec![rows(object)?, elements(object)]);
    }
    // The matrices of the package Matrix are not vectors.
    let slot = matches!(object.value, Value::S4).then_some("Dim");
    let dim = integers(object, slot.unwrap_or("dim"))?;
    let dim: Option<Vec<u64>> = dim.into_iter().map(|n| n.try_into().ok()).collect();
    let dim = dim.filter(|dim| !dim.is_empty())?;
    let count = dim
        .iter()
        .try_fold(1_u64, |count, &n| count.checked_mul(n))?;
    (slot.is_some() || count == elements(object)).then_some(dim)
}

pub fn is_data_frame(object: &RObject) -> bool {
    matches!(object.value, Value::List(_)) && inherits(object, "data.frame")
}

/// Whether the file says the length of an object. Classes of S4 compute it, and
/// the environments of R and of its packages are not in the file.
pub fn has_length(object: &RObject) -> bool {
    match object.value {
        Value::Environment(_) => true,
        _ => !matches!(type_of(object), "S4" | "environment"),
    }
}

/// The number of elements of an array, or of a part of it.
pub fn count(dim: &[u64]) -> u64 {
    dim.iter().fold(1, |count, &n| count.saturating_mul(n))
}

/// The number of rows of a data frame. R stores the names `1`, `2`, `3` as
/// `NA, -3`.
pub fn rows(object: &RObject) -> Option<u64> {
    let names = attribute(object, "row.names")?;
    match &names.value {
        Value::Integer(x) => match x.as_slice() {
            [NA, n] => Some(n.unsigned_abs().into()),
            x => Some(x.len() as u64),
        },
        _ => Some(elements(names)),
    }
}

/// `NA` in integers and logicals.
pub const NA: i32 = i32::MIN;

/// The number of elements stored in a vector.
pub fn elements(object: &RObject) -> u64 {
    let n = match &object.value {
        Value::Pairlist { items, .. } => items.len(),
        Value::Logical(x) | Value::Integer(x) => x.len(),
        Value::Real(x) => x.len(),
        Value::Complex(x) => x.len(),
        Value::Raw(x) => x.len(),
        Value::Character(x) => x.len(),
        Value::List(x) | Value::Expression(x) => x.len(),
        Value::Skipped(vector) => return vector.len,
        Value::Null => 0,
        _ => 1,
    };
    n as u64
}

/// The variables of an environment.
pub struct Variables<'a> {
    environment: Option<&'a Environment>,
    order: Rc<[Position]>,
}

/// A list of an environment, and a place in this list.
pub type Position = (usize, usize);

impl<'a> Variables<'a> {
    /// `order` comes from [`order`].
    pub fn new(document: &'a Document, environment: usize, order: Rc<[Position]>) -> Self {
        Variables {
            environment: document.environments.get(environment),
            order,
        }
    }

    pub fn len(&self) -> usize {
        self.order.len()
    }

    pub fn get(&self, i: usize) -> Option<(&'a Rc<Name>, &'a Cell)> {
        let &(list, i) = self.order.get(i)?;
        let cell = variables(self.environment?, list).get(i)?;
        Some((cell.tag.as_ref()?, cell))
    }

    pub fn iter(&self) -> impl Iterator<Item = (&'a Rc<Name>, &'a Cell)> {
        (0..self.len()).filter_map(|i| self.get(i))
    }
}

/// Where the variables of an environment are, sorted by name.
pub fn order(document: &Document, environment: usize) -> Rc<[Position]> {
    let Some(environment) = document.environments.get(environment) else {
        return Rc::new([]);
    };
    let lists = match &environment.hashtab.value {
        Value::List(buckets) => 1 + buckets.len(),
        _ => 1,
    };
    let mut names = Vec::new();
    for list in 0..lists {
        for (i, cell) in variables(environment, list).iter().enumerate() {
            if let Some(name) = &cell.tag {
                names.push((name.to_string(), (list, i)));
            }
        }
    }
    names.sort();
    names.into_iter().map(|(_, position)| position).collect()
}

/// The first list of an environment is its frame. The others are the buckets of
/// its table, if it has one.
fn variables(environment: &Environment, list: usize) -> &[Cell] {
    let object = match (list.checked_sub(1), &environment.hashtab.value) {
        (None, _) => Some(&environment.frame),
        (Some(i), Value::List(buckets)) => buckets.get(i),
        _ => None,
    };
    match object.map(|object| &object.value) {
        Some(Value::Pairlist { items, .. }) => items,
        _ => &[],
    }
}
