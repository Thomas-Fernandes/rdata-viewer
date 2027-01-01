//! The rows of a table in another order, the one of `order()`.

use std::rc::Rc;

use rdata::Error;
use serde::Serialize;
use ts_rs::TS;

use crate::vector::Vector;

/// How somebody looks at the rows of a table.
#[derive(Debug, Clone, Default, PartialEq, TS)]
pub struct View {
    pub sort: Option<Sort>,
}

/// Missing values come last both ways, and equal ones stay in the order of the
/// file.
#[derive(Debug, Clone, PartialEq, TS)]
#[ts(rename_all = "camelCase")]
pub struct Sort {
    pub column: u64,
    /// The largest first.
    pub is_down: bool,
}

/// What a view shows.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct Arrangement {
    /// How many rows.
    pub rows: u64,
    /// Where the row that was asked for is, if it is shown.
    pub position: Option<u64>,
}

/// The rows of the file that are shown, in this order.
#[derive(Clone)]
pub enum Rows {
    All(u64),
    Listed(Rc<Vec<u32>>),
}

impl Rows {
    pub fn len(&self) -> u64 {
        match self {
            Rows::All(count) => *count,
            Rows::Listed(rows) => rows.len() as u64,
        }
    }

    pub fn get(&self, i: u64) -> Option<u64> {
        match self {
            Rows::All(count) => (i < *count).then_some(i),
            Rows::Listed(rows) => rows.get(usize::try_from(i).ok()?).copied().map(u64::from),
        }
    }

    pub fn position(&self, row: u64) -> Option<u64> {
        match self {
            Rows::All(_) => self.get(row),
            Rows::Listed(rows) => {
                let position = rows.iter().position(|&other| u64::from(other) == row)?;
                Some(position as u64)
            }
        }
    }
}

/// The rows, sorted by a column.
pub fn sort(column: &Vector, is_down: bool) -> rdata::Result<Vec<u32>> {
    let rows = u32::try_from(column.len()).map_err(|_| Error::TooLarge)?;
    let key = |row: u32, part| {
        let key = column.key(row as usize, part)?;
        Some(if is_down { !key } else { key })
    };
    let mut known = with_room(rows)?;
    let mut order = with_room(rows)?;
    for row in 0..rows {
        match key(row, 0) {
            Some(key) => known.push((key, row)),
            None => order.push(row),
        }
    }
    let missing = order.len();
    known.sort_unstable();
    if column.has_parts() {
        for ties in known.chunk_by_mut(|a, b| a.0 == b.0) {
            for (next, row) in ties.iter_mut() {
                *next = key(*row, 1).unwrap_or_default();
            }
            ties.sort_unstable();
        }
    }
    order.extend(known.iter().map(|(_, row)| row));
    order.rotate_left(missing);
    Ok(order)
}

fn with_room<T>(count: u32) -> rdata::Result<Vec<T>> {
    let mut all = Vec::new();
    let room = all.try_reserve_exact(count as usize);
    room.map_err(|_| Error::OutOfMemory)?;
    Ok(all)
}
