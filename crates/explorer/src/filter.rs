//! The rows of a table that stay when somebody looks for some values.

use std::ops::RangeInclusive;

use serde::Serialize;
use ts_rs::TS;

use crate::arrange;
use crate::file::Kind;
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
#[ts(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Test {
    Range(Bounds),
    /// Some texts of the list of values, or all but these. `null` is the level `NA`.
    OneOf {
        values: Vec<Option<String>>,
        is_excluded: bool,
    },
    /// In any case, as `grepl(tolower(text), tolower(x), fixed = TRUE)`.
    Contains {
        text: String,
    },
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
#[serde(rename_all = "camelCase")]
pub struct Values {
    /// How many are not missing.
    pub known: u64,
    /// As `is.na()` counts them.
    pub missing: u64,
    /// The smallest and the largest value, as a filter reads them: sent back
    /// unchanged, they keep all the values. Nothing when the column has no range, or
    /// has a list. One of them is missing when there is no value, or when no text means
    /// this one, such as an infinite date.
    pub bounds: Option<Bounds>,
    /// Nothing for numbers when one has no label, and when R may read a text in
    /// another way. Tests on texts then fail.
    pub list: Option<List>,
    /// There is no memory for the list. Tests on texts can still work.
    pub is_too_large: bool,
}

/// The different values of a column, among those that contain a text.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct List {
    pub total: u64,
    /// The 1,000 most frequent, without texts of megabytes. Texts start with the most
    /// frequent, and others are in the order of a sort.
    pub values: Vec<Listed>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct Listed {
    /// Nothing for the level `NA`, which is not missing for `is.na()`.
    pub text: Option<String>,
    /// How many rows have it.
    pub count: u64,
}

/// Values in a list.
const MOST_LISTED: usize = 1000;
/// Bytes of their texts.
const MOST_TEXT: usize = 10_000_000;

impl Filter {
    /// Removes the rows that do not pass.
    pub fn apply(&self, column: &Vector, rows: &mut Vec<u32>) -> Result<()> {
        match &self.test {
            None => self.retain_keys(column, rows, &(0..=u64::MAX)),
            Some(Test::Range(bounds)) => {
                self.retain_keys(column, rows, &self.range(column, bounds)?);
            }
            Some(Test::OneOf {
                values,
                is_excluded,
            }) => {
                let mut sorted: Vec<Option<&str>> = Vec::new();
                for value in values {
                    if let Err(at) = sorted.binary_search(&value.as_deref()) {
                        sorted.insert(at, value.as_deref());
                    }
                }
                self.retain_texts(column, rows, &|text| {
                    sorted.binary_search(&text).is_ok() != *is_excluded
                })?;
            }
            Some(Test::Contains { text }) => {
                let find: String = text.chars().map(lower).collect();
                self.retain_texts(column, rows, &|text| {
                    text.is_some_and(|text| contains(text, &find))
                })?;
            }
        }
        Ok(())
    }

    fn range(&self, column: &Vector, bounds: &Bounds) -> Result<RangeInclusive<u64>> {
        if !column.has_range() {
            return Err(Error::NotFilterable);
        }
        let all = 0..=u64::MAX;
        let keys = |bound: &Option<String>| match bound {
            Some(text) => column.bound(text),
            None => Ok(all.clone()),
        };
        match (keys(&bounds.from), keys(&bounds.to)) {
            (Ok(from), Ok(to)) => Ok(*from.start()..=*to.end()),
            (from, to) => Err(Error::WrongBounds(WrongBounds {
                column: self.column,
                from: from.err(),
                to: to.err(),
            })),
        }
    }

    fn retain_keys(&self, column: &Vector, rows: &mut Vec<u32>, range: &RangeInclusive<u64>) {
        rows.retain(|&row| match column.known(row as usize) {
            Some(key) => self.keeps_values && range.contains(&key),
            None => self.keeps_missing,
        });
    }

    fn retain_texts(
        &self,
        column: &Vector,
        rows: &mut Vec<u32>,
        passes: &dyn Fn(Option<&str>) -> bool,
    ) -> Result<()> {
        if !column.has_texts() {
            return Err(Error::NotFilterable);
        }
        let mut places = Places(Vec::new());
        let mut failure = None;
        rows.retain(|&row| {
            let i = row as usize;
            if failure.is_some() || column.known(i).is_none() {
                return self.keeps_missing;
            }
            let place = column.place(i);
            let passes = if column.kind() == Kind::Character && place.is_none() {
                column.listed(i, passes)
            } else {
                places.at(place, column, i, passes).map(|passes| *passes)
            };
            let passes = passes.unwrap_or_else(|error| {
                failure = Some(error);
                false
            });
            self.keeps_values && passes
        });
        match failure {
            None => Ok(()),
            Some(Error::UncertainText(_)) => Err(Error::NotFilterable),
            Some(error) => Err(error),
        }
    }
}

/// What is found for each level or label when a row first has it: some are long.
struct Places<T>(Vec<Option<T>>);

impl<T> Places<T> {
    fn at(
        &mut self,
        place: Option<usize>,
        column: &Vector,
        i: usize,
        find: impl FnOnce(Option<&str>) -> T,
    ) -> Result<&mut T> {
        let place = place.ok_or(Error::NotFilterable)?;
        if self.0.get(place).is_none_or(Option::is_none) {
            let found = column.listed(i, find)?;
            let more = (place + 1).saturating_sub(self.0.len());
            let room = self.0.try_reserve(more);
            room.map_err(|_| rdata::Error::OutOfMemory)?;
            self.0.extend((0..more).map(|_| None));
            self.0.get_mut(place).map(|to| to.insert(found));
        }
        let found = self.0.get_mut(place).and_then(Option::as_mut);
        found.ok_or(Error::NotFilterable)
    }
}

/// In any case, and without a copy: a text can be very long. What is looked for is in
/// lower case.
fn contains(text: &str, find: &str) -> bool {
    let Some(first) = find.bytes().next() else {
        return true;
    };
    if text.is_ascii() {
        let mut parts = text.as_bytes().windows(find.len());
        return parts.any(|part| {
            part.first().map(u8::to_ascii_lowercase) == Some(first)
                && part.eq_ignore_ascii_case(find.as_bytes())
        });
    }
    let mut rest = text.chars();
    loop {
        let mut letters = rest.clone().map(lower);
        if find.chars().all(|letter| letters.next() == Some(letter)) {
            return true;
        }
        if rest.next().is_none() {
            return false;
        }
    }
}

fn copy(text: &str) -> Result<String> {
    let mut copy = String::new();
    let room = copy.try_reserve_exact(text.len());
    room.map_err(|_| rdata::Error::OutOfMemory)?;
    copy.push_str(text);
    Ok(copy)
}

/// As `tolower()`, which makes one letter of each.
fn lower(letter: char) -> char {
    letter.to_lowercase().next().unwrap_or(letter)
}

impl Values {
    pub fn of(column: &Vector, list: Result<List>) -> Result<Self> {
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
        let is_too_large = matches!(list, Err(Error::TooLarge));
        let list = match list {
            Err(Error::NotFilterable | Error::UncertainText(_) | Error::TooLarge) => None,
            list => Some(list?),
        };
        let has_bounds = list.is_none() && column.has_range();
        Ok(Values {
            known,
            missing: column.len() as u64 - known,
            bounds: has_bounds.then(|| Bounds {
                from: column.bound_at(first.1),
                to: column.bound_at(last.1),
            }),
            list,
            is_too_large,
        })
    }
}

impl List {
    /// The values that contain the text `find`.
    pub fn of(column: &Vector, find: &str) -> Result<Self> {
        if !column.has_texts() {
            return Err(Error::NotFilterable);
        }
        let groups = if column.kind() == Kind::Character {
            let mut rows = arrange::all(column.len() as u64)?;
            let filter = Filter {
                column: 0,
                // Also of an empty text: it reads each text, and some are not certain.
                test: Some(Test::Contains {
                    text: find.to_owned(),
                }),
                keeps_values: true,
                keeps_missing: false,
            };
            filter.apply(column, &mut rows)?;
            arrange::groups(column, rows)?
        } else {
            let find: String = find.chars().map(lower).collect();
            let mut places = Places(Vec::new());
            for i in 0..column.len() {
                if column.known(i).is_some() {
                    let group = places.at(column.place(i), column, i, |text| {
                        let passes = find.is_empty() || text.is_some_and(|x| contains(x, &find));
                        passes.then_some((0, i as u32))
                    })?;
                    if let Some((count, _)) = group {
                        *count += 1;
                    }
                }
            }
            let mut groups = arrange::with_room(places.0.len())?;
            groups.extend(places.0.into_iter().flatten().flatten());
            groups
        };
        let mut frequent = arrange::with_room(groups.len())?;
        frequent.extend(groups.iter().zip(0u32..).map(|((count, _), i)| (!count, i)));
        frequent.sort_unstable();
        frequent.truncate(MOST_LISTED);
        if column.kind() != Kind::Character {
            for (order, i) in &mut frequent {
                let first = groups.get(*i as usize);
                *order = first.map_or(0, |(_, row)| column.known(*row as usize).unwrap_or(0));
            }
            frequent.sort_unstable();
        }
        let mut total = groups.len() as u64;
        let mut values: Vec<Listed> = arrange::with_room(frequent.len())?;
        let mut room = MOST_TEXT;
        for (_, i) in frequent {
            let Some(&(count, row)) = groups.get(i as usize) else {
                break;
            };
            column.listed(row as usize, |text| -> Result<()> {
                // A label can be written in another text, and a damaged factor has the
                // same level twice. Those after the first 1,000 are not looked for.
                let mut listed = values.iter();
                let same =
                    listed.position(|other| !column.is_text() && other.text.as_deref() == text);
                if let Some(at) = same {
                    let mut same = values.remove(at);
                    same.count += count;
                    total -= 1;
                    let at = match column.kind() {
                        Kind::Character => {
                            values.partition_point(|other| other.count >= same.count)
                        }
                        _ => at,
                    };
                    values.insert(at, same);
                } else if let Some(rest) = room.checked_sub(text.map_or(0, str::len)) {
                    room = rest;
                    let text = text.map(copy).transpose()?;
                    values.push(Listed { text, count });
                }
                Ok(())
            })??;
        }
        Ok(List { total, values })
    }
}
