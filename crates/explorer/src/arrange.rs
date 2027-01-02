//! The rows of a table in another order, the one of `order()`.

use std::borrow::Cow;
use std::rc::Rc;

use rdata::TextEncoding;
use serde::Serialize;
use ts_rs::TS;

use crate::file::Kind;
use crate::filter::Filter;
use crate::vector::Vector;
use crate::{Error, Result};

/// How somebody looks at the rows of a table.
#[derive(Debug, Clone, Default, PartialEq, TS)]
pub struct View {
    pub sort: Option<Sort>,
    /// A row stays when it passes all of them.
    pub filters: Vec<Filter>,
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

/// All the rows, in the order of the file.
pub fn all(count: u64) -> Result<Vec<u32>> {
    let count = u32::try_from(count).map_err(|_| rdata::Error::TooLarge)?;
    let mut rows = with_room(count as usize)?;
    rows.extend(0..count);
    Ok(rows)
}

/// Sorts rows by a column.
pub fn sort(column: &Vector, is_down: bool, rows: &mut Vec<u32>) -> Result<()> {
    if column.kind() != Kind::Character {
        return sort_by(&Keys::Numbers(column), is_down, rows);
    }
    let texts = Keys::texts(column, rows)?;
    // All of them: a second list would only take memory.
    if rows.len() == column.len() {
        return sort_by(&texts, is_down, rows);
    }
    // Only the texts of these rows are there, by their place among them.
    let mut places = all(rows.len() as u64)?;
    sort_by(&texts, is_down, &mut places)?;
    for place in &mut places {
        *place = rows.get(*place as usize).copied().unwrap_or_default();
    }
    *rows = places;
    Ok(())
}

fn sort_by(keys: &Keys, is_down: bool, order: &mut Vec<u32>) -> Result<()> {
    let direction = if is_down { u64::MAX } else { 0 };
    let mut known = with_room(order.len())?;
    order.retain(|&row| {
        let key = keys.get(row as usize, 0);
        known.extend(key.map(|key| (key ^ direction, row)));
        key.is_none()
    });
    let missing = order.len();
    // Rows that are equal so far, and where what can tell them apart starts.
    let mut equal = vec![(0..known.len(), 0)];
    while let Some((range, mut at)) = equal.pop() {
        let start = range.start;
        let Some(rows) = known.get_mut(range) else {
            continue;
        };
        if at > 0 {
            // Once: when short texts leave one by one, long ones would be read each time.
            if at == 8 {
                at = keys.skip_same(rows, at);
            }
            for (key, row) in rows.iter_mut() {
                *key = keys.get(*row as usize, at).unwrap_or_default() ^ direction;
            }
        }
        rows.sort_unstable();
        let mut end = start;
        for same in rows.chunk_by(|a, b| a.0 == b.0) {
            let start = end;
            end += same.len();
            if let [(key, _), _, ..] = same
                && keys.has_more(key ^ direction, at)
            {
                equal
                    .try_reserve(1)
                    .map_err(|_| rdata::Error::OutOfMemory)?;
                equal.push((start..end, at + 8));
            }
        }
    }
    order.extend(known.iter().map(|(_, row)| row));
    order.rotate_left(missing);
    Ok(())
}

/// What `order()` compares, 8 bytes at a time: as a number that is larger for what
/// it puts later. The next bytes count only between elements that are equal so far.
enum Keys<'a> {
    Numbers(&'a Vector<'a>),
    Texts(Vec<Option<Cow<'a, str>>>),
}

impl<'a> Keys<'a> {
    fn texts(column: &'a Vector, rows: &[u32]) -> Result<Self> {
        let mut texts = with_room(rows.len())?;
        for &row in rows {
            let i = row as usize;
            let text = column.string(i).map(|text| match text.encoding {
                TextEncoding::Latin1 => text.text.ok_or(rdata::Error::OutOfMemory.into()),
                _ => text.text.ok_or(Error::UncertainText(i)),
            });
            texts.push(text.transpose()?);
        }
        Ok(Keys::Texts(texts))
    }

    /// The 8 bytes from `at`, or nothing for what is missing.
    fn get(&self, i: usize, at: usize) -> Option<u64> {
        match self {
            Keys::Numbers(column) => column.key(i, at / 8),
            Keys::Texts(texts) => {
                let bytes = texts.get(i)?.as_ref()?.as_bytes().get(at..)?;
                let mut key = [0; 8];
                key.iter_mut().zip(bytes).for_each(|(to, &byte)| *to = byte);
                Some(u64::from_be_bytes(key))
            }
        }
    }

    /// Where these rows stop to be the same, from `at`.
    fn skip_same(&self, rows: &[(u64, u32)], at: usize) -> usize {
        let Keys::Texts(texts) = self else {
            return at;
        };
        let rest = |&(_, row): &(u64, u32)| {
            let text = texts.get(row as usize).and_then(Option::as_deref);
            text.and_then(|text| text.as_bytes().get(at..))
                .unwrap_or_default()
        };
        let mut rests = rows.iter().map(rest);
        let mut same = rests.next().unwrap_or_default();
        for rest in rests {
            if !rest.starts_with(same) {
                let count = same.iter().zip(rest).take_while(|(a, b)| a == b).count();
                same = same.get(..count).unwrap_or_default();
            }
        }
        at + same.len()
    }

    /// Whether elements with this key can differ in the next 8 bytes.
    fn has_more(&self, key: u64, at: usize) -> bool {
        match self {
            Keys::Numbers(column) => at == 0 && column.kind() == Kind::Complex,
            // No text holds a zero byte: one here comes after the end.
            Keys::Texts(_) => key & 0xff != 0,
        }
    }
}

fn with_room<T>(count: usize) -> Result<Vec<T>> {
    let mut all = Vec::new();
    let room = all.try_reserve_exact(count);
    room.map_err(|_| rdata::Error::OutOfMemory)?;
    Ok(all)
}
