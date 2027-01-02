//! Turns an R data file into what a screen shows: a tree of its objects, and
//! windows on its tables, as text.
//!
//! The screen keeps nothing and decides nothing. It names an element by its
//! [`Path`], and all that it receives is ready to be shown.

mod arrange;
mod calendar;
mod code;
mod file;
mod list;
mod number;
mod object;
mod path;
mod shown;
mod table;
mod tree;
mod vector;
mod zone;

use std::cell::RefCell;
use std::fmt;
use std::ops::Range;
use std::rc::Rc;

pub use arrange::{Arrangement, Sort, View};
pub use code::{Code, Origin};
pub use file::Open;
pub use path::{Path, Step};
pub use shown::{Shown, State};
pub use table::{Column, Row, Table};
pub use tree::{Element, Role};

use arrange::Rows;
use file::File;
use serde::Serialize;
use table::Sheet;
use tree::{Lines, Place};
use ts_rs::TS;

/// An open file. Ranges are counted from 0, and cut to what exists. Those that
/// still hold too much are errors.
pub struct Explorer {
    file: File,
    /// The last view of a table, and its rows: they take time to find.
    last: RefCell<Option<(Path, View, Rows)>>,
}

/// Elements, or columns, that can be asked for at once.
const MOST_ELEMENTS: u64 = 10_000;
const MOST_CELLS: u64 = 100_000;
/// Rows that can be sorted. Each takes at least 20 bytes, and a tiny file can have
/// billions.
const MOST_SORTED: u64 = 100_000_000;

/// Why something cannot be shown, in words for the person who asked.
#[derive(Debug)]
pub enum Error {
    File(rdata::Error),
    NotFound,
    NotATable,
    NotCode,
    NotSortable,
    /// In this row, from 0. R may read it in another way: the column cannot be sorted.
    UncertainText(usize),
    /// Too many things, or too large ones: tiny files can announce billions.
    TooLarge,
}

/// The reason of an [`Error`], for a program. The first five are about the file,
/// and the others about what was asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    NotR,
    Incomplete,
    Damaged,
    Unsupported,
    TooLarge,
    NotFound,
    NotATable,
    NotCode,
    NotSortable,
    TooMuch,
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn kind(&self) -> Kind {
        match self {
            Error::File(rdata::Error::NotSerialized) => Kind::NotR,
            Error::File(rdata::Error::UnexpectedEof { .. }) => Kind::Incomplete,
            Error::File(rdata::Error::Io(_) | rdata::Error::Malformed { .. }) => Kind::Damaged,
            Error::File(rdata::Error::Unsupported { .. }) => Kind::Unsupported,
            Error::File(rdata::Error::TooLarge | rdata::Error::OutOfMemory) => Kind::TooLarge,
            Error::NotFound => Kind::NotFound,
            Error::NotATable => Kind::NotATable,
            Error::NotCode => Kind::NotCode,
            Error::NotSortable | Error::UncertainText(_) => Kind::NotSortable,
            Error::TooLarge => Kind::TooMuch,
        }
    }
}

impl std::error::Error for Error {}

impl From<rdata::Error> for Error {
    fn from(error: rdata::Error) -> Self {
        match error {
            // The file is open: only what is asked for is too large.
            rdata::Error::TooLarge | rdata::Error::OutOfMemory => Error::TooLarge,
            error => Error::File(error),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::File(error) => write!(f, "{error}"),
            Error::NotFound => write!(f, "this element is not in the file"),
            Error::NotATable => write!(f, "this element cannot be shown as a table"),
            Error::NotCode => write!(f, "this element is not code"),
            Error::NotSortable => write!(f, "this column cannot be sorted here"),
            Error::UncertainText(row) => {
                let row = rdata::grouped(*row as u64 + 1);
                write!(
                    f,
                    "the text of row {row} is not certain: its column cannot be sorted"
                )
            }
            Error::TooLarge => write!(f, "this is too much to show at once"),
        }
    }
}

impl Explorer {
    /// Reads a file. Of its long vectors, only those that a screen starts with.
    /// `zone` is the time zone of the computer, such as `Europe/Paris`: R shows in
    /// it the date-times that do not name another one.
    ///
    /// `open` must give the same bytes each time: what the first reading finds
    /// says where the next ones look.
    pub fn open(open: Open, zone: &str) -> Result<Self> {
        let file = File::new(open, zone).map_err(Error::File)?;
        Ok(Explorer {
            file,
            last: RefCell::default(),
        })
    }

    /// The objects of the file. An `.rds` file has one, without a name.
    pub fn objects(&self) -> Result<Vec<Element>> {
        Ok(tree::objects(&self.file)?)
    }

    /// What has a line in the tree under an element, one level down.
    pub fn children(&self, path: &Path, range: Range<u64>) -> Result<Vec<Element>> {
        let place = self.find(path)?;
        let lines = Lines::under(&self.file, place);
        let range = cut(range, lines.len());
        check(length(&range), MOST_ELEMENTS)?;
        Ok(tree::children(&self.file, place, path, &lines, range)?)
    }

    pub fn table(&self, path: &Path) -> Result<Table> {
        Ok(self.sheet(path, 0..0)?.table(&self.file)?)
    }

    /// The headers of some columns.
    pub fn columns(&self, path: &Path, columns: Range<u64>) -> Result<Vec<Column>> {
        let sheet = self.sheet(path, columns)?;
        check(length(&sheet.columns), MOST_ELEMENTS)?;
        Ok(sheet.headers(&self.file)?)
    }

    /// How many rows a view shows, and where a row of the file is in it.
    pub fn arrange(&self, path: &Path, view: &View, row: Option<u64>) -> Result<Arrangement> {
        let rows = self.arranged(path, view, &self.sheet(path, 0..0)?)?;
        Ok(Arrangement {
            rows: rows.len(),
            position: row.and_then(|row| rows.position(row)),
        })
    }

    /// Some rows of a view, and some columns.
    pub fn rows(
        &self,
        path: &Path,
        rows: Range<u64>,
        columns: Range<u64>,
        view: &View,
    ) -> Result<Vec<Row>> {
        let sheet = self.sheet(path, columns)?;
        let all = self.arranged(path, view, &sheet)?;
        let rows = cut(rows, all.len());
        // With their names.
        let [height, width] = [&rows, &sheet.columns].map(|side| length(side).saturating_add(1));
        check(height.saturating_mul(width), MOST_CELLS)?;
        Ok(sheet.rows(&self.file, rows.filter_map(|i| all.get(i)))?)
    }

    /// One cell with all its digits, or its whole text. The row is the one of a view.
    pub fn cell(&self, path: &Path, row: u64, column: u64, view: &View) -> Result<Shown> {
        let sheet = self.sheet(path, column..column.saturating_add(1))?;
        let row = self.arranged(path, view, &sheet)?.get(row);
        let row = row.ok_or(Error::NotFound)?;
        let column = sheet.column(&self.file)?.ok_or(Error::NotFound)?;
        Ok(column.exact_cell(row as usize)?)
    }

    /// The code of a function, a formula or a call.
    pub fn code(&self, path: &Path) -> Result<Code> {
        let object = self.find(path)?.object;
        if !code::is_code(object) {
            return Err(Error::NotCode);
        }
        Ok(code::code(&self.file, object, code::LONGEST))
    }

    fn find(&self, path: &Path) -> Result<Place<'_>> {
        tree::find(&self.file, path).ok_or(Error::NotFound)
    }

    /// The rows of a table that a view shows. The last ones are kept.
    fn arranged(&self, path: &Path, view: &View, sheet: &Sheet) -> Result<Rows> {
        let Some(Sort { column, is_down }) = view.sort else {
            return Ok(Rows::All(sheet.rows));
        };
        let mut last = self.last.borrow_mut();
        if let Some((of, by, rows)) = &*last
            && (of, by) == (path, view)
        {
            return Ok(rows.clone());
        }
        check(sheet.rows, MOST_SORTED)?;
        // Gives its memory back first.
        *last = None;
        let sheet = self.sheet(path, column..column.saturating_add(1))?;
        let column = sheet.column(&self.file)?.ok_or(Error::NotFound)?;
        if !column.can_sort() {
            return Err(Error::NotSortable);
        }
        let rows = Rows::Listed(Rc::new(arrange::sort(&column, is_down)?));
        *last = Some((path.clone(), view.clone(), rows.clone()));
        Ok(rows)
    }

    fn sheet(&self, path: &Path, columns: Range<u64>) -> Result<Sheet<'_>> {
        let sheet = Sheet::of(&self.file, self.find(path)?, path, columns)?;
        sheet.ok_or(Error::NotATable)
    }
}

/// What exists of a range.
fn cut(range: Range<u64>, count: u64) -> Range<u64> {
    range.start.min(count)..range.end.min(count)
}

fn length(range: &Range<u64>) -> u64 {
    range.end.saturating_sub(range.start)
}

fn check(count: u64, most: u64) -> Result<()> {
    if count > most {
        return Err(Error::TooLarge);
    }
    Ok(())
}
