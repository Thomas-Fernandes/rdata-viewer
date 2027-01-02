//! One cell of a list column, as R prints it in a data frame: everything that
//! the cell holds, in one line.

use rdata::sexptype::LIST;
use rdata::{RObject, Value};

use crate::code::{self, Origin};
use crate::file::{Elements, FIRST, File, Kind, LONG};
use crate::number::{NumberFormat, PRECISE, SHOWN, alone, is_na};
use crate::object::{self, NA, resolve};
use crate::shown::{Joined, LONGEST, Shown, State, escape};
use crate::vector::{Format, Vector, complex, is_plain};

/// At most this many characters.
pub fn cell(file: &File, object: &RObject, longest: usize) -> rdata::Result<Shown> {
    let object = resolve(object);
    let content = Content::of(object);
    if !content.is_whole || content.size() > LONG {
        return Ok(summary(file, object));
    }
    let writer = Writer {
        file,
        is_preview: false,
        longest,
    };
    writer.cell(object, content)
}

/// The start of the cell of a list, without reading what is long: numbers only
/// have the decimals that the first ones need.
pub fn preview(file: &File, list: &RObject) -> rdata::Result<Shown> {
    let content = Content::of(list);
    let is_unread = |part: &&RObject| object::unread_levels(part).is_some();
    if !content.is_whole || content.parts.iter().any(is_unread) {
        return Ok(summary(file, list));
    }
    let count: u64 = content.parts.iter().copied().map(count).sum();
    let writer = Writer {
        file,
        is_preview: true,
        longest: LONGEST,
    };
    let mut shown = writer.cell(list, content)?;
    if count > FIRST {
        shown.state = State::Cut;
    }
    Ok(shown)
}

/// How R sums up such a cell in a matrix.
fn summary(file: &File, object: &RObject) -> Shown {
    let class = object::class(&file.document, object).swap_remove(0);
    Shown {
        text: format!("{class},{}", file.length(object)),
        state: State::Cut,
    }
}

/// Like `unlist()`: what is in an object, and in the lists that are in it.
struct Content<'a> {
    parts: Vec<&'a RObject>,
    /// How many lists and `NULL` there are, as they can be empty.
    lists: u64,
    /// A `NULL` or a pairlist is enough for R to forget the labels of factors.
    has_labels: bool,
    /// Whether all the parts are here, and not only the first ones.
    is_whole: bool,
}

impl<'a> Content<'a> {
    fn of(object: &'a RObject) -> Self {
        let mut content = Content {
            parts: Vec::new(),
            lists: 0,
            has_labels: true,
            is_whole: true,
        };
        content.add(object);
        content
    }

    fn add(&mut self, object: &'a RObject) {
        if self.parts.len() as u64 + self.lists >= LONG {
            self.is_whole = false;
        }
        if !self.is_whole {
            return;
        }
        let object = resolve(object);
        match &object.value {
            Value::List(elements) | Value::Expression(elements) => {
                self.lists += 1;
                elements.iter().for_each(|element| self.add(element));
            }
            Value::Pairlist {
                sexptype: LIST,
                items,
            } => {
                self.lists += 1;
                self.has_labels = false;
                items.iter().for_each(|item| self.add(&item.value));
            }
            Value::Null => {
                self.lists += 1;
                self.has_labels = false;
            }
            _ => self.parts.push(object),
        }
    }

    /// Whether R shows their labels.
    fn are_factors(&self) -> bool {
        let is_factor = |part: &&RObject| object::inherits(part, "factor");
        self.has_labels && !self.parts.is_empty() && self.parts.iter().all(is_factor)
    }

    /// What it takes to write it all.
    fn size(&self) -> u64 {
        let parts = self.parts.iter().map(|part| count(part));
        parts.sum::<u64>() + self.lists
    }
}

/// How many texts a part gives.
fn count(part: &RObject) -> u64 {
    if is_vector(part) {
        object::elements(part)
    } else {
        1
    }
}

fn is_vector(object: &RObject) -> bool {
    Elements::first(object).kind() < Kind::List
}

struct Writer<'a> {
    file: &'a File,
    /// Only looks at the first elements of each vector.
    is_preview: bool,
    longest: usize,
}

impl<'a> Writer<'a> {
    fn cell(&self, object: &'a RObject, content: Content<'a>) -> rdata::Result<Shown> {
        let is_list = match &object.value {
            Value::List(_) | Value::Pairlist { sexptype: LIST, .. } | Value::Null => true,
            Value::Expression(_) => content.are_factors(),
            _ => false,
        };
        let most = if self.is_preview {
            FIRST as usize
        } else {
            usize::MAX
        };
        let mut all = Joined::new(", ", self.longest, most);
        if is_list {
            // R forgets its class.
            self.together(content, &mut all)?;
            return Ok(all.end());
        }
        let (mut shown, has_unknown_class) = match &object.value {
            _ if is_vector(object) => {
                let vector = self.vector(object)?;
                texts(&vector, &mut all)?;
                (all.end(), vector.has_unknown_class)
            }
            Value::S4 => return Ok(self.other(object)),
            _ => {
                let class = object::own_class(object);
                let has_unknown_class = !class.iter().all(|class| is_plain(class, Kind::Other));
                (self.other(object), has_unknown_class)
            }
        };
        if has_unknown_class {
            match shown.state {
                State::Value => shown.state = State::Stored,
                // This one says the class.
                State::Cut => return Ok(summary(self.file, object)),
                _ => {}
            }
        }
        Ok(shown)
    }

    fn elements(&self, object: &'a RObject) -> rdata::Result<Elements<'a>> {
        if self.is_preview {
            return Ok(Elements::first(object));
        }
        self.file.elements(object)
    }

    fn vector(&self, object: &'a RObject) -> rdata::Result<Vector<'a>> {
        let vector = if self.is_preview {
            Vector::first(self.file, object)?
        } else {
            Vector::whole(self.file, object)?
        };
        Ok(vector.in_one_cell(self.longest))
    }

    /// R gives the same type to everything, the one that can hold it all. What is
    /// not a vector prevents it, and each element is then written alone.
    fn together(&self, content: Content<'a>, all: &mut Joined) -> rdata::Result<()> {
        let are_factors = content.are_factors();
        let mut parts = content.parts;
        if parts.is_empty() {
            all.push(Shown::value("NULL"));
            return Ok(());
        }
        let has_others = !parts.iter().all(|part| is_vector(part));
        let kinds = parts.iter().map(|part| Elements::first(part).kind());
        let kind = kinds.max().unwrap_or(Kind::Other);
        if self.is_preview {
            let mut total = 0;
            parts.retain(|part| {
                let is_first = total < FIRST;
                total += count(part);
                is_first
            });
        }
        if !has_others && !are_factors {
            let parts = parts.into_iter().map(|part| self.elements(part));
            combined(kind, &parts.collect::<rdata::Result<Vec<_>>>()?, all);
            return Ok(());
        }
        for part in parts {
            if all.is_full() {
                break;
            }
            if !is_vector(part) {
                all.push(self.other(part));
            } else if has_others {
                strings(&self.elements(part)?, SHOWN, all);
            } else {
                texts(&self.vector(part)?, all)?;
            }
        }
        Ok(())
    }

    /// What is not a vector.
    fn other(&self, object: &RObject) -> Shown {
        match &object.value {
            Value::Symbol(name) => Shown::start_of_name(name, self.longest),
            Value::S4 => Shown::value(s4(self.file, object)).cut(self.longest),
            _ if object::type_of(object) == "environment" => {
                Shown::value(code::environment(object))
            }
            _ => {
                let code = code::deparse(self.file, object, 2 * self.longest);
                Shown {
                    text: escape(code.text.replace('\n', ", ").chars(), None),
                    state: match code.origin {
                        Origin::Partial => State::Cut,
                        _ => State::Value,
                    },
                }
                .cut(self.longest)
            }
        }
    }
}

/// The elements of a vector.
fn texts(vector: &Vector, all: &mut Joined) -> rdata::Result<()> {
    for i in 0..vector.len() {
        if all.is_full() {
            break;
        }
        let cell = vector.cell(i)?;
        all.push(match cell.state {
            State::Missing if cell.text == "<NA>" => Shown::missing("NA"),
            _ => cell,
        });
    }
    Ok(())
}

/// The elements of some vectors, as if they were all of this kind.
fn combined(kind: Kind, parts: &[Elements], all: &mut Joined) {
    match kind {
        Kind::Logical | Kind::Integer | Kind::Real => {
            let numbers: Vec<f64> = parts.iter().flat_map(reals).collect();
            let format = NumberFormat::of(numbers.iter().copied(), SHOWN);
            let text = |x: f64| match kind {
                _ if is_na(x) => Shown::missing("NA"),
                Kind::Logical => Shown::value(if x == 0.0 { "FALSE" } else { "TRUE" }),
                Kind::Integer => Shown::value(x.to_string()),
                _ => Shown::value(format.write(x)),
            };
            all.extend(numbers.into_iter().map(text));
        }
        Kind::Complex => {
            let numbers: Vec<[f64; 2]> = parts.iter().flat_map(complexes).collect();
            let format = Format::of_complexes(&numbers, SHOWN);
            let text = |x: [f64; 2]| match format {
                Format::Complex(real, imaginary, _) if !x.map(is_na).contains(&true) => {
                    Shown::value(complex(x, real, imaginary, 0))
                }
                _ => Shown::missing("NA"),
            };
            all.extend(numbers.into_iter().map(text));
        }
        _ => parts.iter().for_each(|part| strings(part, PRECISE, all)),
    }
}

/// Like `as.character()`, with at most this many digits.
fn strings(elements: &Elements, digits: usize, all: &mut Joined) {
    let shown = |text: Option<String>| text.map_or_else(|| Shown::missing("NA"), Shown::value);
    let integer = |&x: &i32| shown((x != NA).then(|| x.to_string()));
    let logical = |&x: &i32| shown((x != NA).then(|| if x == 0 { "FALSE" } else { "TRUE" }.into()));
    let real = |&x: &f64| shown((!is_na(x)).then(|| alone(x, digits)));
    let complex = |x: &[f64; 2]| {
        let format = |x| NumberFormat::of([x], digits);
        let is_known = !x.map(is_na).contains(&true);
        shown(is_known.then(|| complex(*x, format(x[0]), format(x[1].abs()), 0)))
    };
    let raw = |x: &u8| Shown::value(format!("{x:02x}"));
    match elements.kind() {
        Kind::Raw => all.extend(elements.bytes().iter().map(raw)),
        Kind::Logical => all.extend(elements.integers().iter().map(logical)),
        Kind::Integer => all.extend(elements.integers().iter().map(integer)),
        Kind::Real => all.extend(elements.reals().iter().map(real)),
        Kind::Complex => all.extend(elements.complexes().iter().map(complex)),
        _ => {
            let longest = all.longest;
            let text = |i| match elements.string(i) {
                Some(string) => Shown::start_of(Some(string), longest),
                None => Shown::missing("NA"),
            };
            all.extend((0..elements.len()).map(text));
        }
    }
}

fn reals(elements: &Elements) -> Vec<f64> {
    let real = |&x: &i32| if x == NA { missing() } else { x.into() };
    match elements.kind() {
        Kind::Raw => elements.bytes().iter().map(|&x| x.into()).collect(),
        Kind::Real => elements.reals().to_vec(),
        _ => elements.integers().iter().map(real).collect(),
    }
}

/// `NA_real_`.
fn missing() -> f64 {
    f64::from_bits(0x7ff0_0000_0000_07a2)
}

fn complexes(elements: &Elements) -> Vec<[f64; 2]> {
    match elements.kind() {
        Kind::Complex => elements.complexes().to_vec(),
        _ => reals(elements).into_iter().map(|x| [x, 0.0]).collect(),
    }
}

/// How R names an S4 object that it cannot show.
fn s4(file: &File, object: &RObject) -> String {
    let class = object::class(&file.document, object).swap_remove(0);
    let package = object::attribute(object, "class").map(|class| object::strings(class, "package"));
    let package = package.unwrap_or_default().join("");
    let slots = object.attributes.len().saturating_sub(1);
    let s = if slots == 1 { "" } else { "s" };
    format!("<S4 class ‘{class}’ [package “{package}”] with {slots} slot{s}>")
}
