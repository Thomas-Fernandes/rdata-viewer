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
use crate::object::{self, Attribute, resolve};
use crate::path::{Path, Step};
use crate::shown::{LONGEST, Shown, State};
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
    pub is_code: bool,
    /// How many elements have a line under this one.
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
    for &step in &path.0 {
        if place.slice.is_some() {
            return None;
        }
        let attributes = object::attributes(document, place.object);
        (_, place) = follow(file, place.object, &attributes, step)?;
    }
    // The top of an `.RData` file is not an object.
    let is_top = path.0.is_empty() && document.format == Format::RData;
    (!is_top).then_some(place)
}

/// What is one step under an object, and the name that it has there.
fn follow<'a>(
    file: &'a File,
    object: &'a RObject,
    attributes: &[Attribute<'a>],
    step: Step,
) -> Option<(Option<&'a Name>, Place<'a>)> {
    Some(match step {
        Step::Item(i) => {
            let (name, item) = items(file, object, i..i.checked_add(1)?).pop()?;
            (name, Place::of(item))
        }
        Step::Attribute(i) => {
            let &(name, value) = attributes.get(usize::try_from(i).ok()?)?;
            (Some(name), Place::of(resolve(value)))
        }
        Step::Slice(i) => {
            let slice = Some(Some(i).filter(|&i| i < slices(object))?);
            (None, Place { object, slice })
        }
        Step::Environment => (None, Place::of(own_environment(object)?)),
    })
}

/// The elements of `range` under a place, whose lines are given.
pub fn children(
    file: &File,
    place: Place,
    path: &Path,
    lines: &Lines,
    range: Range<u64>,
) -> rdata::Result<Vec<Element>> {
    let object = place.object;
    let names = match &object.value {
        Value::List(_) | Value::Expression(_) => object::names(object),
        _ => None,
    };
    let names = names.map(|names| file.elements(names)).transpose()?;
    let attributes = object::attributes(&file.document, object);
    let mut children = Vec::new();
    for (step, role) in range.map_while(|i| lines.get(i)) {
        let Some((name, place)) = follow(file, object, &attributes, step) else {
            break;
        };
        let name = match (step, name) {
            (Step::Item(i), name) => match names.as_ref().map(|names| names.string(i as usize)) {
                Some(Some(name)) if name.bytes.is_empty() => item_name(None, i),
                Some(name) => Shown::string(name),
                None => item_name(name, i),
            },
            (Step::Slice(i), _) => Shown::value(table::slice_name(file, object, i)?),
            (_, Some(name)) => Shown::name(name),
            (_, None) => Shown::value("environment"),
        };
        children.push(element(file, place, path.with(step), name, role)?);
    }
    Ok(children)
}

/// What has a line under a place: its elements, then its attributes. The columns
/// of a table that are vectors have none.
pub struct Lines {
    items: u64,
    role: Role,
    slices: u64,
    others: Vec<(Step, Role)>,
}

impl Lines {
    pub fn under(file: &File, Place { object, slice }: Place) -> Self {
        if slice.is_some() {
            return Lines {
                items: 0,
                role: Role::Element,
                slices: 0,
                others: Vec::new(),
            };
        }
        let is_table = |object| table::is_table(file, Place::of(object));
        let has_sides = |object| object::dim(object).is_some();
        let in_table = is_table(object);
        let (mut count, role) = count_items(file, object);
        let mut others = Vec::new();
        if own_environment(object).is_some() {
            others.push((Step::Environment, Role::Environment));
        }
        if in_table && role == Role::Column {
            let columns = items(file, object, 0..count).into_iter().zip(0..);
            let columns = columns.filter(|((_, column), _)| has_sides(column) || !is_table(column));
            others.extend(columns.map(|(_, i)| (Step::Item(i), role)));
            count = 0;
        }
        // Under a table of several columns: its slots, and other such tables.
        let is_wide = has_sides(object);
        let has_line =
            |value| !in_table || is_wide && (object.is_s4 || has_sides(value) && is_table(value));
        let role_of_attribute = if object.is_s4 {
            Role::Slot
        } else {
            Role::Attribute
        };
        for ((name, value), i) in object::attributes(&file.document, object).iter().zip(0..) {
            let is_shown = name.text().is_some_and(|name| SHOWN.contains(&name));
            if !is_shown && has_line(resolve(value)) {
                others.push((Step::Attribute(i), role_of_attribute));
            }
        }
        Lines {
            items: count,
            role,
            slices: slices(object),
            others,
        }
    }

    pub fn len(&self) -> u64 {
        self.items + self.slices + self.others.len() as u64
    }

    fn get(&self, i: u64) -> Option<(Step, Role)> {
        let Some(slice) = i.checked_sub(self.items) else {
            return Some((Step::Item(i), self.role));
        };
        let Some(other) = slice.checked_sub(self.slices) else {
            return Some((Step::Slice(slice), Role::Slice));
        };
        self.others.get(usize::try_from(other).ok()?).copied()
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
            let range = (skipped..variables.len()).take(count);
            range
                .map_while(|i| Some(named(variables.get(i)?.1)))
                .collect()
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
        is_code: code::is_code(object),
        children: Lines::under(file, place).len(),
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
    let mut joined = Shown::join(first.into_iter().take(FIRST as usize), ", ", LONGEST);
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
    Shown { text, state }.cut(LONGEST)
}
