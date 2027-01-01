//! Turns an R data file into what a screen shows: a tree of its objects, and
//! windows on its tables, as text.
//!
//! The screen keeps nothing and decides nothing. It names an element by its
//! [`Path`], and all that it receives is ready to be shown.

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

use std::fmt;
use std::ops::Range;

pub use code::{Code, Origin};
pub use file::Open;
pub use path::{Path, Step};
pub use shown::{Shown, State};
pub use table::{Column, Row, Table};
pub use tree::{Element, Role};

use file::File;
use serde::Serialize;
use table::Sheet;
use tree::Place;
use ts_rs::TS;

/// An open file. Ranges are counted from 0, and cut to what exists. Those that
/// still hold too much are errors.
pub struct Explorer {
    file: File,
}

/// Elements, or columns, that can be asked for at once.
const MOST_ELEMENTS: u64 = 10_000;
const MOST_CELLS: u64 = 100_000;

/// Why something cannot be shown, in words for the person who asked.
#[derive(Debug)]
pub enum Error {
    File(rdata::Error),
    NotFound,
    NotATable,
    NotCode,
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
        Ok(Explorer { file })
    }

    /// The objects of the file. An `.rds` file has one, without a name.
    pub fn objects(&self) -> Result<Vec<Element>> {
        Ok(tree::objects(&self.file)?)
    }

    /// What is under an element, one level down.
    pub fn children(&self, path: &Path, range: Range<u64>) -> Result<Vec<Element>> {
        let place = self.find(path)?;
        let range = cut(range, tree::count_children(&self.file, place));
        check(length(&range), MOST_ELEMENTS)?;
        Ok(tree::children(&self.file, place, path, range)?)
    }

    pub fn table(&self, path: &Path) -> Result<Table> {
        Ok(self.sheet(path)?.table(&self.file)?)
    }

    /// The headers of some columns.
    pub fn columns(&self, path: &Path, columns: Range<u64>) -> Result<Vec<Column>> {
        let sheet = self.sheet(path)?;
        let columns = cut(columns, sheet.count_columns());
        check(length(&columns), MOST_ELEMENTS)?;
        Ok(sheet.headers(&self.file, columns)?)
    }

    /// Some rows of some columns.
    pub fn rows(&self, path: &Path, rows: Range<u64>, columns: Range<u64>) -> Result<Vec<Row>> {
        let sheet = self.sheet(path)?;
        let rows = cut(rows, sheet.rows);
        let columns = cut(columns, sheet.count_columns());
        // With their names.
        let cells = (length(&rows) + 1).saturating_mul(length(&columns) + 1);
        check(cells, MOST_CELLS)?;
        Ok(sheet.rows(&self.file, rows, columns)?)
    }

    /// One cell with all its digits, or its whole text.
    pub fn cell(&self, path: &Path, row: u64, column: u64) -> Result<Shown> {
        let cell = self.sheet(path)?.exact_cell(&self.file, row, column)?;
        cell.ok_or(Error::NotFound)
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

    fn sheet(&self, path: &Path) -> Result<Sheet<'_>> {
        Sheet::of(&self.file, self.find(path)?, path)?.ok_or(Error::NotATable)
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
