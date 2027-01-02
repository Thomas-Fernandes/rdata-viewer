//! Tables: data frames, matrices, vectors. Only the cells that are asked for
//! are written.

use std::cell::Cell;
use std::iter;
use std::ops::Range;
use std::rc::Rc;

use rdata::{RObject, Value};
use serde::Serialize;
use ts_rs::TS;

use crate::cut;
use crate::file::{Elements, File, Kind};
use crate::object::{self, attribute, side_names};
use crate::path::{Path, Step};
use crate::shown::{LONGEST, Shown};
use crate::tree::{Place, is_vector};
use crate::vector::{self, Vector};

/// The size of a table, and the names of its two sides if it has them, as the
/// result of `table()` does.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Table {
    pub rows: u64,
    pub columns: u64,
    pub row_title: Option<Shown>,
    pub column_title: Option<Shown>,
}

/// The header of a column.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Column {
    /// The element that holds it.
    pub path: Path,
    pub name: Shown,
    pub class: Vec<String>,
    /// `typeof()`.
    pub type_of: &'static str,
    /// What the column means, in the words of its author.
    pub label: Option<Shown>,
    /// The time zone of date-times.
    pub zone: Option<String>,
    /// What the cells show after each number, such as `days`.
    pub unit: Option<String>,
    /// Numbers are aligned on the right.
    pub is_number: bool,
    /// It has a class that we do not know, and that R may print in its own way: the
    /// cells show what the file stores, or what the next class says.
    pub is_stored: bool,
    /// The rows can be sorted by it.
    pub can_sort: bool,
    /// Some rows can be kept by what it holds.
    pub can_filter: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct Row {
    /// Where it is in the file, from 0.
    pub row: u64,
    pub name: Shown,
    pub cells: Vec<Shown>,
}

/// A table before it is written, and some of its columns.
pub struct Sheet<'a> {
    path: Path,
    pub rows: u64,
    row_names: RowNames<'a>,
    /// Those that are asked for and that exist.
    pub columns: Range<u64>,
    count: u64,
    /// What they are in. A data frame can have many others.
    groups: Vec<Group<'a>>,
    /// How many columns come before the groups.
    before: u64,
    titles: Option<&'a RObject>,
}

enum RowNames<'a> {
    /// `1`, `2`, `3`.
    Numbers,
    /// `[1]`, or `[1,]` in a matrix.
    Brackets(&'static str),
    Vector(&'a RObject),
}

/// The columns that come from one object: one, or all those of a matrix.
struct Group<'a> {
    object: &'a RObject,
    /// Where it is, when it is in a data frame.
    level: Option<Rc<Level>>,
    /// Where the first column starts in the object.
    start: u64,
    columns: u64,
    names: Names<'a>,
    /// A matrix in a data frame has the same number of decimals everywhere.
    is_together: bool,
}

/// A column as its data frame stores it: it can be a data frame too. The columns
/// inside share it, as they can be many.
struct Level {
    position: u64,
    name: Shown,
    /// The columns inside start with its name. When there is only one, its own is
    /// enough.
    is_prefix: Cell<bool>,
    outer: Option<Rc<Level>>,
}

/// How the columns of an object are named.
enum Names<'a> {
    /// It has one column, which takes the name of the object.
    Own,
    /// `[,1]`.
    Brackets,
    /// `m.1`.
    Numbers,
    Vector(&'a RObject),
}

/// Whether [`Sheet::of`] gives something. This one is quick.
pub fn is_table(file: &File, place: Place) -> bool {
    let Place { object, slice } = place;
    if slice.is_some() {
        return true;
    }
    if let (Value::List(columns), Some(rows), true) = (
        &object.value,
        object::rows(object),
        object::is_data_frame(object),
    ) {
        return columns.iter().all(|column| has_rows(file, column, rows));
    }
    match object::dim(object).map(|dim| dim.len()) {
        None | Some(1) => is_vector(object),
        Some(2) => Elements::first(object).kind() <= Kind::List,
        Some(_) => false,
    }
}

fn has_rows(file: &File, column: &RObject, rows: u64) -> bool {
    let dim = object::dim(column);
    let first = dim.and_then(|dim| dim.first().copied());
    if first.unwrap_or_else(|| file.length(column)) != rows {
        return false;
    }
    !object::is_data_frame(column) || is_table(file, Place::of(column))
}

impl<'a> Sheet<'a> {
    /// `None` for what is not a table.
    pub fn of(
        file: &'a File,
        place: Place<'a>,
        path: &Path,
        columns: Range<u64>,
    ) -> rdata::Result<Option<Self>> {
        if !is_table(file, place) {
            return Ok(None);
        }
        let Place { object, slice } = place;
        if object::is_data_frame(object) {
            return Self::of_frame(file, object, path, columns).map(Some);
        }
        let side = |i: usize| side_names(object, i);
        Ok(Some(match object::dim(object).as_deref() {
            Some([rows, count, ..]) => Sheet {
                path: path.clone(),
                rows: *rows,
                row_names: side(0).map_or(RowNames::Brackets(",]"), RowNames::Vector),
                columns: cut(columns, *count),
                count: *count,
                before: 0,
                groups: vec![Group {
                    object,
                    level: None,
                    start: object::count(&[*rows, *count, slice.unwrap_or(0)]),
                    columns: *count,
                    names: side(1).map_or(Names::Brackets, Names::Vector),
                    is_together: false,
                }],
                titles: attribute(object, "dimnames").and_then(|x| attribute(x, "names")),
            },
            _ => {
                let names = object::names(object).filter(|_| is_atomic(object));
                Sheet {
                    path: path.clone(),
                    rows: file.length(object),
                    row_names: names.map_or(RowNames::Brackets("]"), RowNames::Vector),
                    columns: cut(columns, 1),
                    count: 1,
                    before: 0,
                    groups: vec![Group {
                        object,
                        level: None,
                        start: 0,
                        columns: 1,
                        names: Names::Own,
                        is_together: true,
                    }],
                    titles: attribute(object, "dimnames").and_then(|x| attribute(x, "names")),
                }
            }
        }))
    }

    fn of_frame(
        file: &'a File,
        frame: &'a RObject,
        path: &Path,
        columns: Range<u64>,
    ) -> rdata::Result<Self> {
        let names = attribute(frame, "row.names");
        let is_automatic = names
            .is_none_or(|names| Elements::first(names).integers().first() == Some(&object::NA));
        let names_of_columns = names_of_columns(file, frame)?;
        let (mut count, mut before, mut groups) = (0_u64, 0, Vec::new());
        for (i, object) in items(frame).iter().enumerate() {
            let next = count.saturating_add(count_columns(object));
            if count < columns.end && columns.start < next {
                if groups.is_empty() {
                    before = count;
                }
                let names = names_of_columns.as_ref();
                add_column(file, (object, i), names, None, &mut groups)?;
            }
            count = next;
        }
        Ok(Sheet {
            path: path.clone(),
            rows: object::rows(frame).unwrap_or(0),
            row_names: match names {
                Some(names) if !is_automatic => RowNames::Vector(names),
                _ => RowNames::Numbers,
            },
            columns: cut(columns, count),
            count,
            before,
            groups,
            titles: None,
        })
    }

    pub fn table(&self, file: &File) -> rdata::Result<Table> {
        let titles = self
            .titles
            .map(|titles| file.elements(titles))
            .transpose()?;
        let title = |i| {
            let title = titles.as_ref()?.string(i)?;
            (!title.bytes.is_empty()).then(|| Shown::string(Some(title)))
        };
        Ok(Table {
            rows: self.rows,
            columns: self.count,
            row_title: title(0),
            column_title: title(1),
        })
    }

    /// The columns that are asked for: which object they come from, and their
    /// position in it.
    fn columns(&self) -> Vec<(&Group<'a>, u64)> {
        let mut found = Vec::new();
        let mut first = self.before;
        for group in &self.groups {
            let next = group.columns.saturating_add(first);
            let start = self.columns.start.clamp(first, next);
            let end = self.columns.end.clamp(start, next);
            found.extend((start..end).map(|j| (group, j - first)));
            first = next;
        }
        found
    }

    pub fn headers(&self, file: &File) -> rdata::Result<Vec<Column>> {
        let columns = self.columns().into_iter();
        let header = |(group, j): (&Group, u64)| group.header(file, &self.path, j);
        columns.map(header).collect()
    }

    pub fn rows(&self, file: &File, rows: impl Iterator<Item = u64>) -> rdata::Result<Vec<Row>> {
        let names = match self.row_names {
            RowNames::Vector(names) => Some(names),
            _ => None,
        };
        let vectors = self.vectors(file, names)?;
        let names = names.map(|names| Vector::whole(file, names)).transpose()?;
        let row = |i: u64| {
            let cells = vectors.iter().map(|vector| vector.cell(i as usize));
            Ok(Row {
                row: i,
                name: self.row_name(names.as_ref(), i)?,
                cells: cells.collect::<rdata::Result<_>>()?,
            })
        };
        rows.map(row).collect()
    }

    /// The first of the columns that are asked for.
    pub fn column(&self, file: &'a File) -> rdata::Result<Option<Vector<'a>>> {
        Ok(self.vectors(file, None)?.into_iter().next())
    }

    /// The columns. All that they need is read at once, with `names`.
    fn vectors<'b>(&self, file: &'b File, names: Option<&RObject>) -> rdata::Result<Vec<Vector<'b>>>
    where
        'a: 'b,
    {
        let columns = self.columns();
        let others = columns
            .iter()
            .flat_map(|(group, _)| vector::needs(group.object));
        let others = others.chain(names).map(|x| (x, 0..object::elements(x)));
        let values = columns.iter();
        let values = values.map(|(group, j)| (group.object, group.together(self.rows, *j)));
        file.load(&values.chain(others).collect::<Vec<_>>())?;
        let vector = |(group, j): (&Group<'a>, u64)| {
            let (range, together) = (group.range(self.rows, j), group.together(self.rows, j));
            Vector::new(file, group.object, range, together)
        };
        columns.into_iter().map(vector).collect()
    }

    fn row_name(&self, names: Option<&Vector>, i: u64) -> rdata::Result<Shown> {
        match (&self.row_names, names) {
            (RowNames::Brackets(end), _) => Ok(Shown::value(format!("[{}{end}", i + 1))),
            (RowNames::Vector(_), Some(names)) => names.cell(i as usize),
            _ => Ok(Shown::value((i + 1).to_string())),
        }
    }
}

fn is_atomic(object: &RObject) -> bool {
    Elements::first(object).kind() < Kind::List
}

/// What a data frame stores as its columns.
fn items(frame: &RObject) -> &[RObject] {
    match &frame.value {
        Value::List(items) => items,
        _ => &[],
    }
}

fn names_of_columns<'a>(file: &'a File, frame: &'a RObject) -> rdata::Result<Option<Elements<'a>>> {
    let names = attribute(frame, "names");
    names.map(|names| file.elements(names)).transpose()
}

/// R writes a matrix or a data frame that is in a data frame as several columns,
/// named `m.1` and `m.2`. Answers how many there are.
fn count_columns(object: &RObject) -> u64 {
    if object::is_data_frame(object) {
        let inside = items(object).iter().map(count_columns);
        return inside.fold(0, u64::saturating_add);
    }
    match object::dim(object).as_deref() {
        Some([_, rest @ ..]) => object::count(rest),
        _ => 1,
    }
}

/// Adds the columns of an object, if it has any. `position` is its place in its data
/// frame.
fn add_column<'a>(
    file: &'a File,
    (object, position): (&'a RObject, usize),
    names: Option<&Elements>,
    outer: Option<&Rc<Level>>,
    groups: &mut Vec<Group<'a>>,
) -> rdata::Result<()> {
    let name = names.map(|names| Shown::string(names.string(position)));
    let level = Rc::new(Level {
        position: position as u64,
        name: name.unwrap_or_else(|| Shown::value("")),
        is_prefix: Cell::new(false),
        outer: outer.cloned(),
    });
    let first = groups.len();
    let is_frame = object::is_data_frame(object);
    if is_frame {
        let names = names_of_columns(file, object)?;
        for (i, object) in items(object).iter().enumerate() {
            add_column(file, (object, i), names.as_ref(), Some(&level), groups)?;
        }
    } else {
        let group = group_of_column(object, Rc::clone(&level));
        groups.extend((group.columns > 0).then_some(group));
    }
    // To count the columns of each level would be slow when there are many levels.
    level.is_prefix.set(match groups.get(first..) {
        Some([one]) if one.columns == 1 => !is_frame && matches!(one.names, Names::Own),
        _ => true,
    });
    Ok(())
}

fn group_of_column(object: &RObject, level: Rc<Level>) -> Group<'_> {
    let columns = count_columns(object);
    let is_matrix = object::dim(object).is_some_and(|dim| dim.len() == 2);
    let names = match side_names(object, 1).filter(|_| is_matrix) {
        Some(names) => Names::Vector(names),
        None if columns == 1 => Names::Own,
        None => Names::Numbers,
    };
    Group {
        object,
        level: Some(level),
        start: 0,
        columns,
        names,
        is_together: true,
    }
}

impl Group<'_> {
    fn range(&self, rows: u64, j: u64) -> Range<u64> {
        let start = self.start + j * rows;
        start..start + rows
    }

    /// The elements that have the same number of decimals as those of a column.
    fn together(&self, rows: u64, j: u64) -> Range<u64> {
        if self.is_together {
            return 0..rows * self.columns;
        }
        self.range(rows, j)
    }

    /// What it is in, from the inside.
    fn levels(&self) -> impl Iterator<Item = &Level> {
        iter::successors(self.level.as_deref(), |level| level.outer.as_deref())
    }

    /// `table` is the path of the whole table.
    fn header(&self, file: &File, table: &Path, j: u64) -> rdata::Result<Column> {
        let object = self.object;
        let first = Vector::first(file, object)?;
        let own = object::own_class(object);
        let label = attribute(object, "label").filter(|label| is_atomic(label));
        let label = label.and_then(|label| {
            let label = Elements::first(label);
            Some(Shown::string(Some(label.string(0)?)))
        });
        let steps = self.levels().map(|level| Step::Item(level.position));
        let mut steps: Vec<Step> = steps.collect();
        steps.reverse();
        Ok(Column {
            path: Path(table.0.iter().copied().chain(steps).collect()),
            name: self.name(file, j)?,
            class: match object::dim(object) {
                Some(_) if own.is_empty() => vec![first.class_of_elements().into()],
                _ => object::class(&file.document, object),
            },
            type_of: object::type_of(object),
            label,
            zone: first.zone().map(str::to_owned),
            unit: first.unit().map(str::to_owned),
            is_number: first.is_number(),
            is_stored: first.has_unknown_class,
            can_sort: first.can_sort(),
            can_filter: first.can_filter(),
        })
    }

    fn name(&self, file: &File, j: u64) -> rdata::Result<Shown> {
        let own = match &self.names {
            Names::Own => None,
            Names::Brackets => Some(Shown::value(format!("[,{}]", j + 1))),
            Names::Numbers => Some(Shown::value((j + 1).to_string())),
            Names::Vector(names) => {
                let names = file.elements(names)?;
                let name = Shown::string(names.string(j as usize));
                let is_in_frame = self.level.is_some();
                Some(if is_in_frame && name.text.is_empty() {
                    Shown::value(format!("V{}", j + 1))
                } else {
                    name
                })
            }
        };
        let prefixes = self.levels().filter(|level| level.is_prefix.get());
        let names = own
            .into_iter()
            .chain(prefixes.map(|level| level.name.clone()));
        // `m.1`, but only `1` when `m` is empty.
        let names = names
            .enumerate()
            .filter(|(i, x)| *i == 0 || !x.text.is_empty());
        let mut names: Vec<Shown> = names.map(|(_, name)| name).collect();
        if names.len() > 1 {
            return Ok(Shown::join(names.into_iter().rev(), ".", LONGEST));
        }
        Ok(names.pop().unwrap_or_else(|| Shown::value("")))
    }
}

/// The name of a matrix in an array: `, , u`, or `, , 1, 2` without names.
pub fn slice_name(file: &File, object: &RObject, slice: u64) -> rdata::Result<String> {
    let dim = object::dim(object).unwrap_or_default();
    let titles = attribute(object, "dimnames").and_then(|names| attribute(names, "names"));
    let titles = titles.map(|titles| file.elements(titles)).transpose()?;
    let mut text = String::from(", ");
    let mut rest = slice;
    for (side, n) in dim.iter().enumerate().skip(2) {
        let (position, n) = (rest % n.max(&1), n.max(&1));
        rest /= n;
        let Some(names) = side_names(object, side) else {
            text.push_str(&format!(", {}", position + 1));
            continue;
        };
        let name = |names: &Elements, i| {
            let name = names.string(i);
            name.map_or("NA".into(), |name| Shown::string(Some(name)).text)
        };
        text.push_str(", ");
        if let Some(titles) = &titles {
            text.push_str(&format!("{} = ", name(titles, side)));
        }
        text.push_str(&name(&file.elements(names)?, position as usize));
    }
    Ok(text)
}
