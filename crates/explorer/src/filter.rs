//! The rows of a table that stay when somebody looks for some values.

use serde::Serialize;
use ts_rs::TS;

use crate::vector::Vector;
use crate::{Error, Result};

/// What a column must hold for a row to stay.
#[derive(Debug, Clone, PartialEq, TS)]
#[ts(rename_all = "camelCase")]
pub struct Filter {
    pub column: u64,
    /// For the values. Without one, all of them pass.
    pub test: Option<Test>,
    pub keeps_values: bool,
    pub keeps_missing: bool,
}

#[derive(Debug, Clone, PartialEq, TS)]
#[ts(tag = "kind", rename_all = "camelCase")]
pub enum Test {
    Range(Bounds),
}

/// The smallest and the largest value, both included, written like the values of
/// the column: `12.5`, `2024-12-31`, `2024-12-31 18:30`, `18:30:00`. A day without a
/// time is the whole day.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct Bounds {
    pub from: Option<String>,
    pub to: Option<String>,
}

/// Bounds that cannot be read: the reason of each, such as `not a date, such as
/// 2024-12-31`.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct WrongBounds {
    /// Of the filter.
    pub column: u64,
    pub from: Option<&'static str>,
    pub to: Option<&'static str>,
}

/// What a column holds.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct Values {
    /// How many are not missing.
    pub known: u64,
    /// As `is.na()` counts them.
    pub missing: u64,
    /// The smallest and the largest value, as a filter reads them: sent back
    /// unchanged, they keep all the values. Nothing when the column has no range. One
    /// of them is missing when there is no value, or when no text means this one, such
    /// as an infinite date.
    pub bounds: Option<Bounds>,
}

impl Filter {
    /// Removes the rows that do not pass.
    pub fn apply(&self, column: &Vector, rows: &mut Vec<u32>) -> Result<()> {
        let all = 0..=u64::MAX;
        let keys = |bound: &Option<String>| match bound {
            Some(text) => column.bound(text),
            None => Ok(all.clone()),
        };
        let range = match &self.test {
            None => all,
            Some(Test::Range(_)) if !column.has_range() => return Err(Error::NotFilterable),
            Some(Test::Range(Bounds { from, to })) => match (keys(from), keys(to)) {
                (Ok(from), Ok(to)) => *from.start()..=*to.end(),
                (from, to) => {
                    return Err(Error::WrongBounds(WrongBounds {
                        column: self.column,
                        from: from.err(),
                        to: to.err(),
                    }));
                }
            },
        };
        rows.retain(|&row| match column.known(row as usize) {
            Some(key) => self.keeps_values && range.contains(&key),
            None => self.keeps_missing,
        });
        Ok(())
    }
}

impl Values {
    pub fn of(column: &Vector) -> Self {
        let mut known = 0;
        let mut first = (u64::MAX, usize::MAX);
        let mut last = (0, 0);
        for i in 0..column.len() {
            if let Some(key) = column.known(i) {
                known += 1;
                first = first.min((key, i));
                last = last.max((key, i));
            }
        }
        Values {
            known,
            missing: column.len() as u64 - known,
            bounds: column.has_range().then(|| Bounds {
                from: column.bound_at(first.1),
                to: column.bound_at(last.1),
            }),
        }
    }
}
