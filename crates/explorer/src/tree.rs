//! The objects of a file, and what is in them, one level at a time. Nothing is
//! followed further, so environments that hold each other are not a problem.

use std::ops::Range;

use rdata::sexptype::*;
use rdata::{Cell, Format, Name, RObject, Value};
use serde::Serialize;
use ts_rs::TS;

use crate::code::{self, Code, Origin};
use crate::file::{Elements, FIRST, File, Kind};
use crate::list;
use crate::object::{self, resolve};
use crate::path::{Path, Step};
use crate::shown::{Shown, State};
use crate::table;
use crate::vector::Vector;

/// One line of the tree.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Element {
    pub path: Path,
    /// `[[3]]` for the elements of a list that have no name.
    pub name: Shown,
    pub role: Role,
    pub class: Vec<String>,
    /// `typeof()`.
    pub type_of: &'static str,
    pub dim: Option<Vec<u64>>,
    /// Nothing when the file does not say it.
    pub length: Option<u64>,
    /// One line that says what it holds.
    pub preview: Shown,
    pub is_table: bool,
    /// How many elements are under this one.
    pub children: u64,
}

/// What an element is for the one above it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Role {
    Object,
    Element,
    Column,
    Variable,
    Slot,
    Attribute,
    Slice,
    Environment,
}

/// An object, or one of the matrices of an array.
#[derive(Clone, Copy)]
pub struct Place<'a> {
    pub object: &'a RObject,
    pub slice: Option<u64>,
}

impl<'a> Place<'a> {
    pub fn of(object: &'a RObject) -> Self {
        Place {
            object,
            slice: None,
        }
    }
}

/// The attributes that the tree and the tables already show.
const SHOWN: [&str; 6] = ["names", "class", "dim", "dimnames", "row.names", "srcref"];

/// The objects of a file.
pub fn objects(file: &File) -> rdata::Result<Vec<Element>> {
    let root = Place::of(resolve(&file.document.root));
    if file.document.format == Format::Rds {
        let name = Shown::value("");
        let object = element(file, root, Path::default(), name, Role::Object)?;
        return Ok(vec![object]);
    }
    let objects = items(file, root.object, 0..u64::MAX).into_iter().zip(0..);
    let objects = objects.map(|((name, object), i)| {
        let path = Path(vec![Step::Item(i)]);
        element(
            file,
            Place::of(object),
            path,
            item_name(name, i),
            Role::Object,
        )
    });
    objects.collect()
}

/// What is at this place, or `None` when nothing is.
pub fn find<'a>(file: &'a File, path: &Path) -> Option<Place<'a>> {
    let document = &file.document;
    let mut place = Place::of(resolve(&document.root));
    for step in &path.0 {
        if place.slice.is_some() {
            return None;
        }
        let object = place.object;
        place = match *step {
            Step::Item(i) => {
                let (_, item) = items(file, object, i..i.checked_add(1)?).pop()?;
                Place::of(item)
            }
            Step::Attribute(i) => {
                let attributes = object::attributes(document, object);
                let (_, value) = attributes.get(usize::try_from(i).ok()?)?;
                Place::of(resolve(value))
            }
            Step::Slice(i) => Place {
                object,
                slice: Some(Some(i).filter(|&i| i < slices(object))?),
            },
            Step::Environment => Place::of(own_environment(object)?),
        };
    }
    // The top of an `.RData` file is not an object.
    let is_top = path.0.is_empty() && document.format == Format::RData;
    (!is_top).then_some(place)
}

/// How many elements are under a place.
pub fn count_children(file: &File, place: Place) -> u64 {
    match place.slice {
        Some(_) => 0,
        None => Parts::of(file, place.object).len(),
    }
}

/// The elements of `range` under a place.
pub fn children(
    file: &File,
    place: Place,
    path: &Path,
    range: Range<u64>,
) -> rdata::Result<Vec<Element>> {
    if place.slice.is_some() {
        return Ok(Vec::new());
    }
    let object = place.object;
    let parts = Parts::of(file, object);
    let mut children = Vec::new();
    let names = match &object.value {
        Value::List(_) | Value::Expression(_) => object::names(object),
        _ => None,
    };
    let names = names.map(|names| file.elements(names)).transpose()?;
    let items = items(file, object, range.start..range.end.min(parts.items));
    for ((name, item), i) in items.into_iter().zip(range.start..) {
        let name = match names.as_ref().map(|names| names.string(i as usize)) {
            Some(Some(name)) if name.bytes.is_empty() => item_name(None, i),
            Some(name) => Shown::string(name),
            None => item_name(name, i),
        };
        let path = path.with(Step::Item(i));
        children.push(element(file, Place::of(item), path, name, parts.role)?);
    }
    let attributes = object::attributes(&file.document, object);
    for i in range.start.max(parts.items)..range.end.min(parts.len()) {
        let Some((step, role)) = parts.other(i - parts.items) else {
            break;
        };
        let (name, place) = match step {
            Step::Slice(k) => {
                let name = Shown::value(table::slice_name(file, object, k)?);
                let slice = Some(k);
                (name, Place { object, slice })
            }
            Step::Attribute(k) => match attributes.get(k as usize) {
                Some((name, value)) => (Shown::name(name), Place::of(resolve(value))),
                None => break,
            },
            _ => match own_environment(object) {
                Some(environment) => (Shown::value("environment"), Place::of(environment)),
                None => break,
            },
        };
        children.push(element(file, place, path.with(step), name, role)?);
    }
    Ok(children)
}

/// What is under an object: its elements, then its attributes.
struct Parts {
    items: u64,
    role: Role,
    slices: u64,
    has_environment: bool,
    /// The positions of those that are worth showing.
    attributes: Vec<u64>,
    attribute_role: Role,
}

impl Parts {
    fn of(file: &File, object: &RObject) -> Self {
        let (items, role) = count_items(file, object);
        let attributes = object::attributes(&file.document, object);
        let attributes = attributes
            .iter()
            .zip(0..)
            .filter(|((name, _), _)| name.text().is_none_or(|name| !SHOWN.contains(&name)));
        Parts {
            items,
            role,
            slices: slices(object),
            has_environment: own_environment(object).is_some(),
            attributes: attributes.map(|(_, i)| i).collect(),
            attribute_role: if object.is_s4 {
                Role::Slot
            } else {
                Role::Attribute
            },
        }
    }

    fn len(&self) -> u64 {
        let environment = u64::from(self.has_environment);
        self.items + self.slices + environment + self.attributes.len() as u64
    }

    /// What comes after the items.
    fn other(&self, mut i: u64) -> Option<(Step, Role)> {
        if i < self.slices {
            return Some((Step::Slice(i), Role::Slice));
        }
        i -= self.slices;
        if self.has_environment {
            if i == 0 {
                return Some((Step::Environment, Role::Environment));
            }
            i -= 1;
        }
        let attribute = self.attributes.get(usize::try_from(i).ok()?)?;
        Some((Step::Attribute(*attribute), self.attribute_role))
    }
}

/// How many objects an object holds, and what they are for it.
fn count_items(file: &File, object: &RObject) -> (u64, Role) {
    let role = match &object.value {
        // These lists are shown as vectors.
        Value::List(_) if is_vector(object) => return (0, Role::Element),
        Value::List(_) if object::is_data_frame(object) => Role::Column,
        Value::List(_) | Value::Expression(_) => Role::Element,
        Value::Pairlist { sexptype, .. } if *sexptype != LANG => Role::Element,
        Value::Environment(_) => Role::Variable,
        _ => return (0, Role::Element),
    };
    (file.length(object), role)
}

/// Objects that an object holds. The names of a list are in an attribute.
fn items<'a>(
    file: &'a File,
    object: &'a RObject,
    range: Range<u64>,
) -> Vec<(Option<&'a Name>, &'a RObject)> {
    let skipped = usize::try_from(range.start).unwrap_or(usize::MAX);
    let count = range.end.saturating_sub(range.start);
    let count = usize::try_from(count).unwrap_or(usize::MAX);
    let named = |cell: &'a Cell| (cell.tag.as_deref(), resolve(&cell.value));
    match &object.value {
        Value::List(items) | Value::Expression(items) => {
            let items = items.iter().skip(skipped).take(count);
            items.map(|item| (None, resolve(item))).collect()
        }
        Value::Pairlist { items, .. } => {
            let items = items.iter().skip(skipped).take(count);
            items.map(named).collect()
        }
        Value::Environment(environment) => {
            let variables = file.variables(*environment);
            let variables = variables.iter().skip(skipped).take(count);
            variables.map(|(_, cell)| named(cell)).collect()
        }
        _ => Vec::new(),
    }
}

fn item_name(name: Option<&Name>, i: u64) -> Shown {
    name.map_or_else(|| Shown::value(format!("[[{}]]", i + 1)), Shown::name)
}

/// An array of more than two dimensions is a series of matrices.
fn slices(object: &RObject) -> u64 {
    match object::dim(object).as_deref() {
        // R does not show those of an empty one.
        Some([_, _, rest @ ..])
            if !rest.is_empty()
                && Elements::first(object).kind() <= Kind::List
                && object::elements(object) > 0 =>
        {
            object::count(rest)
        }
        _ => 0,
    }
}

/// The environment of a function, unless it is one that everybody knows.
fn own_environment(object: &RObject) -> Option<&RObject> {
    match &object.value {
        Value::Closure { environment, .. } => {
            matches!(environment.value, Value::Environment(_)).then_some(&**environment)
        }
        _ => None,
    }
}

/// Vectors, and the lists that R shows as vectors.
pub fn is_vector(object: &RObject) -> bool {
    let is_list = matches!(object.value, Value::List(_));
    Elements::first(object).kind() < Kind::List
        || (is_list
            && ["POSIXlt", "numeric_version"]
                .iter()
                .any(|x| object::inherits(object, x)))
}

fn element(
    file: &File,
    place: Place,
    path: Path,
    name: Shown,
    role: Role,
) -> rdata::Result<Element> {
    let Place { object, slice } = place;
    let document = &file.document;
    let mut dim = object::dim(object);
    let mut length = object::has_length(object).then(|| file.length(object));
    let mut class = object::class(document, object);
    if let (Some(dim), Some(_)) = (&mut dim, slice) {
        dim.truncate(2);
        length = Some(object::count(dim));
        class = vec!["matrix".into(), "array".into()];
    }
    Ok(Element {
        path,
        name,
        role,
        class,
        type_of: object::type_of(object),
        dim,
        length,
        preview: match slice {
            Some(_) => Shown::value(""),
            None => preview(file, object)?,
        },
        is_table: table::is_table(file, place),
        children: count_children(file, place),
    })
}

fn preview(file: &File, object: &RObject) -> rdata::Result<Shown> {
    Ok(match &object.value {
        Value::Null => Shown::value("NULL"),
        Value::Singleton(UNBOUNDVALUE) => Shown::unreadable("no value"),
        _ if let Some(count) = object::unread_levels(object) => {
            Shown::value(format!("{count} levels"))
        }
        _ if is_vector(object) => {
            let vector = Vector::first(file, object)?;
            let cell = |i| {
                let mut cell = vector.cell(i)?;
                if vector.is_text() && cell.state != State::Missing {
                    cell.text = format!("\"{}\"", cell.text.replace('"', "\\\""));
                }
                Ok(cell)
            };
            let cells: Vec<_> = (0..vector.len()).map(cell).collect::<rdata::Result<_>>()?;
            joined(cells, file.length(object))
        }
        Value::List(items) => match object::names(object) {
            Some(names) => {
                let first = Vector::first(file, names)?;
                let cells = (0..first.len()).map(|i| first.cell(i));
                let cells: Vec<_> = cells.collect::<rdata::Result<_>>()?;
                joined(cells, items.len() as u64)
            }
            None if items.is_empty() => joined([], 0),
            None => list::preview(file, object)?,
        },
        Value::Environment(i) => {
            let variables = file.variables(*i);
            let names = variables.iter().map(|(name, _)| Shown::name(name));
            joined(names, variables.len() as u64)
        }
        Value::S4 => {
            let slots = object::attributes(&file.document, object);
            let names = slots.iter().map(|(name, _)| *name);
            let names = names.filter(|name| name.text() != Some("class"));
            joined(names.clone().map(Shown::name), names.count() as u64)
        }
        Value::Promise { code, .. } => first_line(code::deparse(file, code, code::SHORT)),
        _ if object::type_of(object) == "environment" => Shown::value(code::environment(object)),
        _ => first_line(code::code(file, object, code::SHORT)),
    })
}

/// The first of `count` things.
fn joined(first: impl IntoIterator<Item = Shown>, count: u64) -> Shown {
    if count == 0 {
        return Shown::value("empty");
    }
    let mut joined = Shown::join(first.into_iter().take(FIRST as usize), ", ");
    if count > FIRST {
        joined.state = State::Cut;
    }
    joined
}

fn first_line(code: Code) -> Shown {
    let (line, is_cut) = match code.text.split_once('\n') {
        Some((line, _)) => (line.trim_end(), true),
        None => (code.text.as_str(), code.origin == Origin::Partial),
    };
    let state = if is_cut { State::Cut } else { State::Value };
    let text = line.to_owned();
    Shown { text, state }.cut()
}
