//! Vectors, written like `format()` with what their class means.

use std::borrow::Cow;
use std::cell::OnceCell;
use std::collections::HashMap;
use std::ops::{Range, RangeInclusive};
use std::rc::Rc;

use rdata::{RObject, Text, TextEncoding, Value};

use crate::arrange::with_room;
use crate::bound;
use crate::calendar::{DAY, Date, clock, date, month, quarter, whole};
use crate::file::{Elements, FIRST, File, Kind};
use crate::list;
use crate::number::{NumberFormat, SHOWN, exact, is_na};
use crate::object::{self, NA, attribute, strings};
use crate::shown::{LONGEST, LONGEST_EXACT, Shown, State};
use crate::zone::Zone;
use crate::{Error, Result};

/// The first bit of a number of 64 bits.
const SIGN: u64 = 1 << 63;
const NA_INTEGER64: u64 = SIGN;

/// Elements of a vector, and how to write them.
pub struct Vector<'a> {
    file: &'a File,
    elements: Elements<'a>,
    len: usize,
    meaning: Meaning<'a>,
    /// Another class comes first, and we do not know what it changes.
    pub has_unknown_class: bool,
    format: Format,
    /// Whether date-times say their zone.
    has_zone: bool,
    /// Characters of a string at most.
    longest: usize,
}

/// What the class of a vector says about its elements.
enum Meaning<'a> {
    /// Nothing that we know: they are shown as they are stored.
    Stored,
    /// They cannot be shown, and this says why.
    Hidden(String),
    /// The position of a level, from 1.
    Factor(&'a RObject),
    /// Days from 1970-01-01.
    Date,
    /// Seconds from 1970, UTC.
    DateTime(Rc<Zone>),
    /// The parts of date-times: year, month...
    DateTimeParts(Box<DateTimeParts<'a>>),
    /// Numbers with a unit after them: `days` for a `difftime`, `[km/h]` for the
    /// package units.
    WithUnit(String),
    /// Years, where a month is a twelfth: `yearmon` and `yearqtr` of zoo.
    Month,
    Quarter,
    /// Seconds since midnight: `hms`, and `ITime` of data.table.
    Time,
    WholeTime,
    /// 64-bit integers, in the bits of doubles.
    Integer64,
    /// Values with a label, from haven.
    Labelled(Box<Labels<'a>>),
    /// The same without their label, and as wide as the widest one.
    Tagged(usize),
    /// Lists of whole numbers, such as 4.6.2.
    Version,
}

/// What the elements have in common once they are written.
#[derive(Debug, Clone, Copy)]
pub enum Format {
    /// Nothing: each is written alone.
    Each,
    Real(NumberFormat),
    /// The two parts, and the width of the second one.
    Complex(NumberFormat, NumberFormat, usize),
    /// Date-times that are all at midnight have no time.
    Midnight,
    /// Letters for the hours, and decimals of the seconds.
    Time(usize, usize),
}

impl<'a> Vector<'a> {
    /// Elements of `object`, a vector. Those of `together`, which contains
    /// `range`, are written with the same number of decimals.
    pub fn new(
        file: &'a File,
        object: &'a RObject,
        range: Range<u64>,
        together: Range<u64>,
    ) -> rdata::Result<Self> {
        let all = file.part(object, together.clone())?;
        let read = |object| file.elements(object);
        let (meaning, has_unknown_class) = Meaning::of(file, object, all.kind(), &read)?;
        let format = file.format(object, &together, || Format::of(&meaning, &all));
        let start = range.start - together.start..range.end - together.start;
        Ok(Vector {
            file,
            elements: all.within(start),
            len: (range.end - range.start) as usize,
            meaning,
            has_unknown_class,
            format,
            has_zone: true,
            longest: LONGEST,
        })
    }

    pub fn whole(file: &'a File, object: &'a RObject) -> rdata::Result<Self> {
        let all = 0..file.length(object);
        Self::new(file, object, all.clone(), all)
    }

    /// The first ten elements, without reading the others.
    pub fn first(file: &'a File, object: &'a RObject) -> rdata::Result<Self> {
        let elements = Elements::first(object);
        let read = |object| Ok(Elements::here(object));
        let (meaning, has_unknown_class) = Meaning::of(file, object, elements.kind(), &read)?;
        let format = Format::of(&meaning, &elements);
        Ok(Vector {
            file,
            elements,
            len: file.length(object).min(FIRST) as usize,
            meaning,
            has_unknown_class,
            format,
            has_zone: true,
            longest: LONGEST,
        })
    }

    /// As R writes the elements that share a cell of at most this many characters:
    /// without a zone nor labels, and not aligned.
    pub fn in_one_cell(mut self, longest: usize) -> Self {
        self.longest = longest;
        self.has_zone = false;
        if let Format::Complex(_, _, width) = &mut self.format {
            *width = 0;
        }
        if let Meaning::Labelled(_) = self.meaning {
            // But haven aligns numbers.
            let is_aligned = self.kind() == Kind::Real;
            let widths = (0..self.len).map(|i| self.tagged(i, false).text.len());
            let width = widths.max().filter(|_| is_aligned).unwrap_or(0);
            self.meaning = Meaning::Tagged(width);
        }
        self
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn kind(&self) -> Kind {
        self.elements.kind()
    }

    /// The class of one element of a matrix.
    pub fn class_of_elements(&self) -> &'static str {
        match self.kind() {
            Kind::Raw => "raw",
            Kind::Logical => "logical",
            Kind::Integer => "integer",
            Kind::Real => "numeric",
            Kind::Complex => "complex",
            Kind::Character => "character",
            _ => "list",
        }
    }

    /// Strings without another meaning.
    pub fn is_text(&self) -> bool {
        matches!(self.meaning, Meaning::Stored) && self.kind() == Kind::Character
    }

    /// Numbers, that a screen aligns on the right.
    pub fn is_number(&self) -> bool {
        let is_number = (Kind::Integer..=Kind::Complex).contains(&self.elements.kind());
        match &self.meaning {
            Meaning::Stored | Meaning::Labelled(_) => is_number,
            Meaning::WithUnit(_) | Meaning::Integer64 => true,
            _ => false,
        }
    }

    /// Whether we know how `order()` compares the elements.
    pub fn can_sort(&self) -> bool {
        match self.meaning {
            Meaning::Hidden(_) | Meaning::DateTimeParts(_) | Meaning::Version => false,
            _ => (Kind::Logical..=Kind::Character).contains(&self.kind()),
        }
    }

    pub fn text(&self, i: usize) -> Result<Option<Cow<'_, str>>> {
        certain(self.elements.string(i), i)
    }

    /// Whether its elements can be listed by their texts.
    pub fn has_texts(&self) -> bool {
        match self.meaning {
            Meaning::Factor(_) | Meaning::Labelled(_) => true,
            _ => matches!(self.kind(), Kind::Logical | Kind::Character),
        }
    }

    /// The place of the level or of the label of an element, or of its logical.
    pub fn place(&self, i: usize) -> Option<usize> {
        match &self.meaning {
            Meaning::Factor(_) => (self.number(i)? as usize).checked_sub(1),
            Meaning::Labelled(labels) => labels.place(&self.elements, i),
            _ => Some(usize::from(self.number(i)? != 0.0)),
        }
    }

    /// Reads an element that is not missing, as a list of values shows it. Nothing for
    /// the level `NA`.
    pub fn listed<T>(&self, i: usize, read: impl FnOnce(Option<&str>) -> T) -> Result<T> {
        match &self.meaning {
            Meaning::Factor(levels) => {
                let levels = self.file.elements(levels)?;
                let place = self.place(i).filter(|place| *place < levels.len());
                let level = levels.string(place.ok_or(Error::UncertainText(i))?);
                return Ok(read(certain(level, i)?.as_deref()));
            }
            Meaning::Labelled(labels) => {
                let text = self.text(i)?.map_or(0, |text| text.len());
                let name = certain(labels.name(&self.elements, i), i)?;
                // They are copied several times to make one text.
                with_room::<u8>(4 * (text + name.map_or(0, |name| name.len())))?;
            }
            _ if self.kind() == Kind::Character => return Ok(read(self.text(i)?.as_deref())),
            _ => {}
        }
        Ok(read(Some(&self.exact_cell(i)?.text)))
    }

    /// A number that is larger when `order()` puts the element later. Nothing for
    /// `NA` and `NaN`. Values that haven declares missing have one: `is.na()` says
    /// that they are missing, but `order()` sorts them like others.
    pub fn key(&self, i: usize, part: usize) -> Option<u64> {
        let x = match (&self.meaning, self.kind()) {
            (Meaning::Integer64, _) => {
                let bits = self.elements.reals().get(i)?.to_bits();
                return (bits != NA_INTEGER64).then_some(bits ^ SIGN);
            }
            (_, Kind::Complex) => {
                let x = self.elements.complexes().get(i)?;
                *x.get(part).filter(|_| !x.iter().any(|x| x.is_nan()))?
            }
            _ => self.number(i).filter(|x| !x.is_nan())?,
        };
        Some(key_of(x))
    }

    /// Whether we know which elements are missing.
    pub fn can_filter(&self) -> bool {
        match &self.meaning {
            Meaning::Hidden(_) => false,
            Meaning::DateTimeParts(_) | Meaning::Version => true,
            // For R, a range of texts depends on the language of the computer.
            Meaning::Labelled(labels) if labels.missing_range.is_some() => self.is_number(),
            _ => (Kind::Logical..=Kind::Character).contains(&self.kind()),
        }
    }

    /// The key of an element, or 0 when it has none. Nothing for those that are
    /// missing for `is.na()`.
    pub fn known(&self, i: usize) -> Option<u64> {
        match &self.meaning {
            Meaning::DateTimeParts(parts) => parts.is_known(i).then_some(0),
            Meaning::Version => {
                let version = self.elements.objects().get(i);
                version.filter(|x| object::elements(x) > 0).map(|_| 0)
            }
            Meaning::Labelled(labels) if labels.is_missing(&self.elements, i) => None,
            _ if self.kind() == Kind::Character => self.elements.has_string(i).then_some(0),
            _ => self.key(i, 0),
        }
    }

    /// Whether somebody can type a value of this column, and compare it with others.
    pub fn has_range(&self) -> bool {
        let is_number = matches!(self.kind(), Kind::Integer | Kind::Real);
        let is_other = matches!(
            self.meaning,
            Meaning::Factor(_) | Meaning::Month | Meaning::Quarter
        );
        is_number && !is_other
    }

    /// The keys of what somebody typed: a day holds many times.
    pub fn bound(&self, text: &str) -> std::result::Result<RangeInclusive<u64>, &'static str> {
        let text = text.trim();
        let value = match &self.meaning {
            Meaning::Integer64 => match text.parse::<i64>() {
                Ok(value) => {
                    let key = value.cast_unsigned() ^ SIGN;
                    return Ok(key..=key);
                }
                Err(_) => Err("not a whole number, such as 12"),
            },
            Meaning::Date => bound::date(text),
            Meaning::DateTime(zone) => bound::date_time(text, zone),
            Meaning::Time | Meaning::WholeTime => bound::time(text),
            _ => bound::number(text),
        };
        value.map(|value| key_of(*value.start())..=key_of(*value.end()))
    }

    /// An element as somebody would type it. Nothing when no text means this one, such
    /// as an infinite date.
    pub fn bound_at(&self, i: usize) -> Option<String> {
        let key = self.known(i)?;
        let is_same = |text: &String| self.bound(text).is_ok_and(|keys| keys.contains(&key));
        // As few digits of a second as possible.
        let fraction = |x: f64, count| {
            let text = format!("{:.count$}", x.fract());
            text.trim_start_matches('0').to_owned()
        };
        match &self.meaning {
            Meaning::DateTime(zone) => {
                let x = self.number(i)?;
                let text = |count, has_zone| {
                    self.date_time(x, zone, &fraction(x - x.floor(), count), has_zone)
                };
                let mut texts = (0..10).flat_map(|n| [text(n, false), text(n, true)]);
                texts.find_map(|text| text.filter(is_same))
            }
            Meaning::Time | Meaning::WholeTime => {
                let x = self.number(i)?;
                let sign = if x < 0.0 { "-" } else { "" };
                let time = clock(whole(x.abs())?);
                let text = |count| format!("{sign}{time}{}", fraction(x.abs(), count));
                (0..10).map(text).find(is_same)
            }
            Meaning::WithUnit(_) | Meaning::Labelled(_) => {
                Some(self.stored(i, true).text).filter(is_same)
            }
            _ => Some(self.exact_cell(i).ok()?.text).filter(is_same),
        }
    }

    pub fn zone(&self) -> Option<&str> {
        match &self.meaning {
            Meaning::DateTime(zone) => Some(&zone.name),
            _ => None,
        }
    }

    pub fn unit(&self) -> Option<&str> {
        match &self.meaning {
            Meaning::WithUnit(unit) => Some(unit),
            _ => None,
        }
    }

    pub fn cell(&self, i: usize) -> rdata::Result<Shown> {
        self.write(i, false)
    }

    /// The same without rounding nor cutting: all the digits of a number, or a
    /// string with its line breaks.
    pub fn exact_cell(&self, i: usize) -> rdata::Result<Shown> {
        self.write(i, true)
    }

    fn write(&self, i: usize, is_exact: bool) -> rdata::Result<Shown> {
        let missing = Shown::missing("<NA>");
        Ok(match &self.meaning {
            Meaning::Stored if self.kind() == Kind::List => {
                let object = self.elements.objects().get(i);
                let longest = if is_exact { LONGEST_EXACT } else { LONGEST };
                return object.map_or(Ok(missing), |x| list::cell(self.file, x, longest));
            }
            Meaning::Stored => self.stored(i, is_exact),
            Meaning::Hidden(why) => Shown::unreadable(why),
            Meaning::Factor(levels) => match self.number(i) {
                None => missing,
                Some(code) if code >= 1.0 && code <= object::elements(levels) as f64 => {
                    let levels = self.file.elements(levels)?;
                    string(levels.string(code as usize - 1), is_exact, self.longest)
                }
                Some(code) => Shown::unreadable(format!("{code} has no level")),
            },
            Meaning::Date => self.instant(i, date),
            Meaning::DateTime(zone) => {
                self.instant(i, |x| self.date_time(x, zone, "", self.has_zone))
            }
            Meaning::DateTimeParts(parts) => parts.cell(i),
            Meaning::WithUnit(unit) => {
                let Shown { text, state } = self.stored(i, is_exact);
                Shown {
                    text: format!("{text} {unit}"),
                    state,
                }
            }
            Meaning::Month => match self.number(i).filter(|x| !x.is_nan()) {
                None => missing,
                Some(x) => month(x).map_or_else(
                    || Shown::unreadable(format!("{} has no month", exact(x))),
                    Shown::value,
                ),
            },
            Meaning::Quarter => match self.number(i).filter(|x| !x.is_nan()) {
                None => missing,
                Some(x) => Shown::value(quarter(x)),
            },
            Meaning::Time => match self.number(i) {
                None => Shown::missing("NA"),
                Some(x) => Shown::value(self.time(x)),
            },
            Meaning::WholeTime => self.instant(i, |x| {
                let sign = if x < 0.0 { "-" } else { "" };
                Some(format!("{sign}{}", clock(whole(x.abs())?)))
            }),
            Meaning::Integer64 => match self.elements.reals().get(i).map(|x| x.to_bits()) {
                None | Some(NA_INTEGER64) => missing,
                Some(bits) => Shown::value(bits.cast_signed().to_string()),
            },
            Meaning::Labelled(labels) => {
                let shown = self.tagged(i, is_exact);
                labels.cell(&self.elements, i, shown, is_exact)
            }
            Meaning::Tagged(width) => {
                let Shown { text, state } = self.tagged(i, is_exact);
                Shown {
                    text: format!("{text:>width$}"),
                    state,
                }
            }
            Meaning::Version => match self.elements.objects().get(i) {
                Some(version) if object::elements(version) > 0 => {
                    let parts = self.file.elements(version)?;
                    let parts = parts.integers().iter();
                    Shown::join(parts.map(|x| Shown::value(x.to_string())), ".", LONGEST)
                }
                _ => missing,
            },
        })
    }

    /// `None` for `NA`, which is not `NaN`.
    fn number(&self, i: usize) -> Option<f64> {
        number(&self.elements, i)
    }

    /// An element of an atomic vector, as it is stored.
    fn stored(&self, i: usize, is_exact: bool) -> Shown {
        let missing = Shown::missing("NA");
        let elements = &self.elements;
        match (elements.kind(), self.format) {
            (Kind::Logical, _) => match elements.integers().get(i) {
                Some(&x) if x != NA => Shown::value(if x == 0 { "FALSE" } else { "TRUE" }),
                _ => missing,
            },
            (Kind::Integer, _) => match elements.integers().get(i) {
                Some(&x) if x != NA => Shown::value(x.to_string()),
                _ => missing,
            },
            (Kind::Real, Format::Real(format)) => match self.number(i) {
                Some(x) if is_exact => Shown::value(exact(x)),
                Some(x) => Shown::value(format.write(x)),
                None => missing,
            },
            (Kind::Complex, Format::Complex(real, imaginary, width)) => {
                match elements.complexes().get(i) {
                    Some(&x) if is_missing(x) => missing,
                    Some(&[x, y]) if is_exact => {
                        let sign = if y < 0.0 { '-' } else { '+' };
                        Shown::value(format!("{}{sign}{}i", exact(x), exact(y.abs())))
                    }
                    Some(&x) => Shown::value(complex(x, real, imaginary, width)),
                    None => missing,
                }
            }
            (Kind::Raw, _) => match elements.bytes().get(i) {
                Some(x) => Shown::value(format!("{x:02x}")),
                None => missing,
            },
            _ => string(elements.string(i), is_exact, self.longest),
        }
    }

    /// The same, where `NA(a)` is a missing value with the tag `a` of haven.
    fn tagged(&self, i: usize, is_exact: bool) -> Shown {
        let mut shown = self.stored(i, is_exact);
        if let Some(tag) = self.elements.reals().get(i).copied().and_then(tag) {
            shown.text = format!("NA({tag})");
        }
        shown
    }

    /// A date or a time. R writes those that are infinite as numbers.
    fn instant(&self, i: usize, text: impl Fn(f64) -> Option<String>) -> Shown {
        let text = match self.number(i) {
            Some(x) if !x.is_finite() => Some(exact(x)),
            Some(x) => text(x),
            None => None,
        };
        text.map_or_else(|| Shown::missing("<NA>"), Shown::value)
    }

    fn date_time(
        &self,
        seconds: f64,
        zone: &Zone,
        fraction: &str,
        has_zone: bool,
    ) -> Option<String> {
        let seconds = whole(seconds)?;
        let (offset, abbreviation) = zone.at(seconds)?;
        let seconds = seconds + offset;
        let mut text = date(seconds.div_euclid(DAY) as f64)?;
        if !matches!(self.format, Format::Midnight) {
            text = format!("{text} {}{fraction}", clock(seconds.rem_euclid(DAY)));
        }
        if has_zone {
            text = format!("{text} {abbreviation}");
        }
        Some(text)
    }

    fn time(&self, seconds: f64) -> String {
        let Format::Time(hours, decimals) = self.format else {
            return exact(seconds);
        };
        if !seconds.is_finite() {
            return exact(seconds);
        }
        let sign = if seconds < 0.0 { "-" } else { "" };
        let (time, rest) = split_time(seconds.abs());
        let time = clock(time);
        let mut text = format!("{sign}{time:>width$}", width = hours + 6);
        if decimals > 0 {
            let rest = rest / 10u32.pow(6 - decimals as u32);
            text.push_str(&format!(".{rest:0decimals$}"));
        }
        text.trim_start().to_owned()
    }
}

/// What is read to write a vector, besides its elements.
pub fn needs(object: &RObject) -> Vec<&RObject> {
    if object::inherits(object, "POSIXlt")
        && let Value::List(fields) = &object.value
    {
        return fields.iter().collect();
    }
    if object::inherits(object, "haven_labelled") {
        let labels = attribute(object, "labels");
        let names = labels.and_then(|labels| attribute(labels, "names"));
        let missing = ["na_values", "na_range"].map(|name| attribute(object, name));
        return [labels, names]
            .into_iter()
            .chain(missing)
            .flatten()
            .collect();
    }
    object::levels(object).into_iter().collect()
}

fn string(string: Option<Text>, is_exact: bool, longest: usize) -> Shown {
    if is_exact {
        return Shown::whole_string(string);
    }
    Shown::start_of(string, longest)
}

/// A text, when R cannot read it in another way.
fn certain(text: Option<Text<'_>>, i: usize) -> Result<Option<Cow<'_, str>>> {
    let text = text.map(|text| match text.encoding {
        TextEncoding::Latin1 => text.text.ok_or(rdata::Error::OutOfMemory.into()),
        _ => text.text.ok_or(Error::UncertainText(i)),
    });
    text.transpose()
}

/// Larger for a larger number.
fn key_of(x: f64) -> u64 {
    // Without a negative zero, the bits are in the order of the numbers, but those
    // of the negative ones are upside down.
    let bits = (x + 0.0).to_bits();
    if bits & SIGN == 0 { bits | SIGN } else { !bits }
}

/// `None` for `NA`, which is not `NaN`.
fn number(elements: &Elements, i: usize) -> Option<f64> {
    if let Some(&x) = elements.integers().get(i) {
        return (x != NA).then_some(x.into());
    }
    let x = *elements.reals().get(i)?;
    (!is_na(x)).then_some(x)
}

fn is_missing([real, imaginary]: [f64; 2]) -> bool {
    is_na(real) || is_na(imaginary)
}

/// Spaces align the second parts of a column, which are `width` characters wide.
pub fn complex(x: [f64; 2], real: NumberFormat, imaginary: NumberFormat, width: usize) -> String {
    let sign = if x[1] < 0.0 { '-' } else { '+' };
    let (real, imaginary) = (real.write(x[0]), imaginary.write(x[1].abs()));
    format!("{real}{sign}{imaginary:>width$}i")
}

/// Whole seconds, and millionths of a second.
fn split_time(seconds: f64) -> (i64, u32) {
    let millionths = (seconds * 1e6).round();
    let whole = (millionths / 1e6).floor();
    (whole as i64, (millionths - whole * 1e6) as u32)
}

/// Reads an attribute, or a field of a list.
type Read<'r, 'a> = &'r dyn Fn(&'a RObject) -> rdata::Result<Elements<'a>>;

impl<'a> Meaning<'a> {
    /// Also answers whether a class that we do not know comes first.
    fn of(
        file: &File,
        object: &'a RObject,
        kind: Kind,
        read: Read<'_, 'a>,
    ) -> rdata::Result<(Self, bool)> {
        if kind == Kind::Other {
            return Ok((Meaning::Hidden(file.hidden(object)), false));
        }
        let mut has_unknown_class = false;
        for class in object::own_class(object) {
            if let Some(meaning) = Self::of_class(&class, file, object, kind, read)? {
                return Ok((meaning, has_unknown_class));
            }
            has_unknown_class |= !is_plain(&class, kind);
        }
        Ok((Meaning::Stored, has_unknown_class))
    }

    fn of_class(
        class: &str,
        file: &File,
        object: &'a RObject,
        kind: Kind,
        read: Read<'_, 'a>,
    ) -> rdata::Result<Option<Self>> {
        let is_number = matches!(kind, Kind::Integer | Kind::Real);
        Ok(Some(match class {
            "factor" if kind < Kind::List => match object::levels(object) {
                Some(levels) if kind == Kind::Integer => Meaning::Factor(levels),
                _ => Meaning::Hidden("malformed factor".into()),
            },
            "Date" if is_number => Meaning::Date,
            "POSIXct" if is_number => {
                Meaning::DateTime(file.zone(strings(object, "tzone").first()))
            }
            "POSIXlt" if kind == Kind::List => {
                let parts = DateTimeParts::new(object, read)?;
                return Ok(parts.map(|parts| Meaning::DateTimeParts(Box::new(parts))));
            }
            "hms" if is_number => Meaning::Time,
            "ITime" if is_number => Meaning::WholeTime,
            "difftime" if is_number => Meaning::WithUnit(strings(object, "units").join(" ")),
            "units" if is_number && let Some(unit) = unit(object) => Meaning::WithUnit(unit),
            "yearmon" if is_number => Meaning::Month,
            "yearqtr" if is_number => Meaning::Quarter,
            "integer64" if kind == Kind::Real => Meaning::Integer64,
            "haven_labelled" if kind < Kind::List => {
                Meaning::Labelled(Box::new(Labels::new(object, read)?))
            }
            "numeric_version" if kind == Kind::List => Meaning::Version,
            _ => return Ok(None),
        }))
    }
}

/// Classes that change nothing to how R writes the elements, nor to what the next
/// class says.
pub fn is_plain(class: &str, kind: Kind) -> bool {
    const PLAIN: [&str; 20] = [
        "IDate",
        "R_system_version",
        "array",
        "character",
        "double",
        "formula",
        "glue",
        "haven_labelled_spss",
        "integer",
        "list",
        "logical",
        "matrix",
        "mts",
        "noquote",
        "ordered",
        "package_version",
        "table",
        "ts",
        "vctrs_list_of",
        "vctrs_vctr",
    ];
    // R writes more digits of numbers that are `AsIs`, and cuts lists.
    PLAIN.contains(&class) || class == "AsIs" && kind == Kind::Character
}

/// The unit of an object of the package units, such as `[kg*m^2/(s*K)]`. It has
/// two lists of names, where the same one can come several times.
fn unit(object: &RObject) -> Option<String> {
    let unit = attribute(object, "units")?;
    let Value::List(sides) = &unit.value else {
        return None;
    };
    let names = strings(unit, "names");
    let side = |name| {
        let position = names.iter().position(|other| other == name)?;
        Some(powers(object::texts(sides.get(position)?)))
    };
    let (above, below) = (side("numerator")?, side("denominator")?);
    let above = if above.is_empty() {
        "1".into()
    } else {
        product(&above)
    };
    Some(match below.as_slice() {
        [] => format!("[{above}]"),
        [below] => format!("[{above}/{below}]"),
        _ => format!("[{above}/({})]", product(&below)),
    })
}

/// `kg*m`, but `100km`: nothing comes after a name that starts with a digit.
fn product(names: &[String]) -> String {
    let mut text = String::new();
    let mut separator = "";
    for name in names {
        text.push_str(separator);
        text.push_str(name);
        let is_number = name.starts_with(|c: char| c.is_ascii_digit());
        separator = if is_number { "" } else { "*" };
    }
    text
}

/// `m`, `s`, `m` is `m^2`, `s`.
fn powers(names: Vec<String>) -> Vec<String> {
    let mut powers: Vec<(String, u32)> = Vec::new();
    for name in names.into_iter().filter(|name| name != "1") {
        match powers.iter_mut().find(|(other, _)| *other == name) {
            Some((_, power)) => *power += 1,
            None => powers.push((name, 1)),
        }
    }
    let text = |(name, power)| match power {
        1 => name,
        _ => format!("{name}^{power}"),
    };
    powers.into_iter().map(text).collect()
}

impl Format {
    fn of(meaning: &Meaning, elements: &Elements) -> Self {
        let reals = elements.reals().iter().copied();
        match meaning {
            Meaning::Stored | Meaning::WithUnit(_) | Meaning::Labelled(_) => {
                match elements.kind() {
                    Kind::Real => Format::Real(NumberFormat::of(reals, SHOWN)),
                    Kind::Complex => Format::of_complexes(elements.complexes(), SHOWN),
                    _ => Format::Each,
                }
            }
            Meaning::DateTime(zone) => {
                let mut times = (0..elements.len()).filter_map(|i| number(elements, i));
                let is_midnight = |x: f64| {
                    let offset = whole(x)
                        .and_then(|x| zone.at(x))
                        .map_or(0, |(offset, _)| offset);
                    !x.is_finite() || (x + offset as f64) % DAY as f64 == 0.0
                };
                if times.all(is_midnight) {
                    Format::Midnight
                } else {
                    Format::Each
                }
            }
            Meaning::Time => {
                let (mut hours, mut decimals) = (2, 0);
                for i in 0..elements.len() {
                    let time = number(elements, i).filter(|x| x.is_finite());
                    let (time, rest) = split_time(time.unwrap_or(0.0).abs());
                    hours = hours.max(clock(time).len() - 6);
                    let rest = format!("{rest:06}");
                    decimals = decimals.max(rest.trim_end_matches('0').len());
                }
                Format::Time(hours, decimals)
            }
            _ => Format::Each,
        }
    }

    pub fn of_complexes(numbers: &[[f64; 2]], digits: usize) -> Self {
        let known = || numbers.iter().filter(|x| !is_missing(**x));
        let imaginary = NumberFormat::of(known().map(|x| x[1].abs()), digits);
        let widths = known().map(|x| imaginary.write(x[1].abs()).len());
        Format::Complex(
            NumberFormat::of(known().map(|x| x[0]), digits),
            imaginary,
            widths.max().unwrap_or(0),
        )
    }
}

/// The fields of a `POSIXlt`. Short ones start again at their end.
struct DateTimeParts<'a> {
    seconds: Elements<'a>,
    /// Minute, hour, day, month from 0, year from 1900.
    others: [Elements<'a>; 5],
    zones: Option<Elements<'a>>,
    zone: String,
    has_time: bool,
}

impl<'a> DateTimeParts<'a> {
    fn new(object: &'a RObject, read: Read<'_, 'a>) -> rdata::Result<Option<Self>> {
        let Value::List(fields) = &object.value else {
            return Ok(None);
        };
        let names = strings(object, "names");
        let field = |name| {
            let position = names.iter().position(|other| other == name);
            position.and_then(|position| fields.get(position))
        };
        let (Some(seconds), Some(minute), Some(hour), Some(day), Some(month), Some(year)) = (
            field("sec"),
            field("min"),
            field("hour"),
            field("mday"),
            field("mon"),
            field("year"),
        ) else {
            return Ok(None);
        };
        let mut parts = DateTimeParts {
            seconds: read(seconds)?,
            others: [
                read(minute)?,
                read(hour)?,
                read(day)?,
                read(month)?,
                read(year)?,
            ],
            zones: field("zone").map(read).transpose()?,
            zone: strings(object, "tzone")
                .into_iter()
                .next()
                .unwrap_or_default(),
            has_time: false,
        };
        let [minute, hour, ..] = &parts.others;
        parts.has_time = [&parts.seconds, minute, hour].into_iter().any(|elements| {
            let mut numbers = (0..elements.len()).filter_map(|i| number(elements, i));
            numbers.any(|x| x.is_finite() && x != 0.0)
        });
        Ok(Some(parts))
    }

    /// The seconds, and the others when R can read them.
    fn fields(&self, i: usize) -> (Option<f64>, [Option<i64>; 5]) {
        let field = |elements: &Elements| number(elements, i.checked_rem(elements.len())?);
        let others = self.others.each_ref();
        let others = others.map(|x| field(x).and_then(whole_part));
        (field(&self.seconds), others)
    }

    /// For `is.na()`. R does not print all those that it knows.
    fn is_known(&self, i: usize) -> bool {
        let (seconds, others) = self.fields(i);
        let has_others = others.iter().all(Option::is_some);
        seconds.is_some_and(|x| x.is_infinite() || (has_others && !x.is_nan()))
    }

    fn cell(&self, i: usize) -> Shown {
        let (seconds, others) = self.fields(i);
        let Some(seconds) = seconds else {
            return Shown::missing("<NA>");
        };
        if !seconds.is_finite() {
            return Shown::value(exact(seconds));
        }
        let text = match others {
            // R gives a date at random.
            [Some(_), Some(_), Some(_), Some(_), Some(_)] if whole_part(seconds).is_none() => {
                return Shown::unreadable(format!("{} seconds", exact(seconds)));
            }
            [Some(minute), Some(hour), Some(day), Some(month), Some(year)] => {
                let seconds = seconds.floor() as i64;
                // Some minutes have 61 seconds, and R keeps the last one.
                let (more, second) = match seconds {
                    60 => (0, 60),
                    _ => (seconds.div_euclid(60), seconds.rem_euclid(60)),
                };
                let minutes = hour * 60 + minute + more;
                self.text([year, month, day], minutes, second, i)
            }
            _ => None,
        };
        text.map_or_else(|| Shown::missing("<NA>"), Shown::value)
    }

    fn text(&self, date: [i64; 3], minutes: i64, second: i64, i: usize) -> Option<String> {
        let [year, month, day] = date;
        let first_of_month = Date {
            year: 1900 + year + month.div_euclid(12),
            month: month.rem_euclid(12) + 1,
            day: 1,
        };
        let days = first_of_month.to_days() + day - 1 + minutes.div_euclid(24 * 60);
        let mut text = Date::from_days(days).text()?;
        if self.has_time {
            let minutes = minutes.rem_euclid(24 * 60);
            let (hour, minute) = (minutes / 60, minutes % 60);
            text = format!("{text} {hour:02}:{minute:02}:{second:02}");
        }
        let zone = self.zones.as_ref().and_then(|zones| zones.string(i));
        let zone = zone.and_then(|zone| zone.text).filter(|x| !x.is_empty());
        let zone = zone.as_deref().unwrap_or(&self.zone);
        Some(format!("{text} {zone}").trim_end().to_owned())
    }
}

/// Of a number that fits in the integers of R.
fn whole_part(x: f64) -> Option<i64> {
    (x.abs() <= i32::MAX.into()).then_some(x as i64)
}

/// The labels of some values, and the values that stand for missing ones.
struct Labels<'a> {
    values: Values<'a>,
    names: Option<Elements<'a>>,
    missing: Values<'a>,
    /// The smallest and the largest.
    missing_range: Option<Elements<'a>>,
}

impl<'a> Labels<'a> {
    fn new(object: &'a RObject, read: Read<'_, 'a>) -> rdata::Result<Self> {
        let read = |object: Option<&'a RObject>| object.map(read).transpose();
        let labels = attribute(object, "labels");
        Ok(Labels {
            values: Values::new(read(labels)?),
            names: read(labels.and_then(|labels| attribute(labels, "names")))?,
            missing: Values::new(read(attribute(object, "na_values"))?),
            missing_range: read(attribute(object, "na_range"))?,
        })
    }

    /// Like in a printed tibble: `1 [Male]`, `9 (NA) [Refused]`.
    fn cell(&self, elements: &Elements, i: usize, mut shown: Shown, is_exact: bool) -> Shown {
        if self.is_missing(elements, i) {
            shown.text.push_str(" (NA)");
            shown.state = State::Missing;
        }
        if let Some(name) = self.name(elements, i) {
            let name = string(Some(name), is_exact, LONGEST);
            shown.text.push_str(&format!(" [{}]", name.text));
            if shown.state == State::Value {
                shown.state = name.state;
            }
        }
        shown
    }

    fn name(&self, elements: &Elements, i: usize) -> Option<Text<'_>> {
        self.names.as_ref()?.string(self.place(elements, i)?)
    }

    fn place(&self, elements: &Elements, i: usize) -> Option<usize> {
        let names = self.names.as_ref()?;
        let place = self.values.find(elements, i);
        place.filter(|&place| names.has_string(place))
    }

    fn is_missing(&self, elements: &Elements, i: usize) -> bool {
        let range = self.missing_range.as_ref();
        let range = range.and_then(|range| Some(number(range, 0)?..=number(range, 1)?));
        let is_in_range = range.zip(number(elements, i));
        self.missing.find(elements, i).is_some()
            || is_in_range.is_some_and(|(range, x)| range.contains(&x))
    }
}

/// Values to look for, as they can be many.
struct Values<'a> {
    elements: Elements<'a>,
    /// Where each one comes first. Filled when somebody looks for one.
    positions: OnceCell<HashMap<Key, usize>>,
}

/// What makes two values the same.
#[derive(PartialEq, Eq, Hash)]
enum Key {
    /// Its bits.
    Number(u64),
    Tag(char),
    Text(String),
    /// What is shown instead.
    Unreadable(String),
}

impl<'a> Values<'a> {
    fn new(elements: Option<Elements<'a>>) -> Self {
        Values {
            elements: elements.unwrap_or_else(Elements::none),
            positions: OnceCell::new(),
        }
    }

    /// The position of the element `i` of some others.
    fn find(&self, others: &Elements, i: usize) -> Option<usize> {
        let positions = self.positions.get_or_init(|| {
            let mut positions = HashMap::new();
            for j in 0..self.elements.len() {
                if let Some(key) = key(&self.elements, j) {
                    positions.entry(key).or_insert(j);
                }
            }
            positions
        });
        if positions.is_empty() {
            return None;
        }
        positions.get(&key(others, i)?).copied()
    }
}

/// `None` for an `NA` without a tag, which is not the same as another one.
fn key(elements: &Elements, i: usize) -> Option<Key> {
    if let Some(x) = number(elements, i) {
        // The same numbers can have other bits: 0 and -0, or two `NaN`.
        let x = if x.is_nan() { f64::NAN } else { x + 0.0 };
        return Some(Key::Number(x.to_bits()));
    }
    if let Some(&x) = elements.reals().get(i) {
        return tag(x).map(Key::Tag);
    }
    let string = Shown::whole_string(Some(elements.string(i)?));
    Some(match string.state {
        State::Unreadable => Key::Unreadable(string.text),
        _ => Key::Text(string.text),
    })
}

/// The letter that haven keeps in the bits of an `NA`.
fn tag(x: f64) -> Option<char> {
    let letter = (x.to_bits() >> 32) as u8;
    (is_na(x) && letter.is_ascii_alphanumeric()).then_some(letter.into())
}
