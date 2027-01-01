//! Code as text: functions, formulas, calls. R calls this to deparse.

use rdata::sexptype::*;
use rdata::{Cell, Name, RObject, Text, Value};
use serde::Serialize;
use ts_rs::TS;

use crate::file::{Elements, File, Kind, LONG};
use crate::number::{NumberFormat, PRECISE, alone, is_na};
use crate::object::{self, NA, attribute, resolve};
use crate::shown::{Shown, escape, quoted};
use crate::vector::complex;

/// The code of an object.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct Code {
    pub text: String,
    pub origin: Origin,
}

/// Where code comes from.
///
/// - `source`: what its author wrote, comments included.
/// - `deparsed`: written again like R does, from what the file holds.
/// - `partial`: the same, but without its end, or with data shown as
///   `<data.frame>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Origin {
    Source,
    Deparsed,
    Partial,
}

pub fn is_code(object: &RObject) -> bool {
    let types = [
        "closure",
        "builtin",
        "special",
        "language",
        "symbol",
        "expression",
    ];
    types.contains(&object::type_of(object))
}

/// Bytes of code shown at most: some calls hold all their data.
pub const LONGEST: usize = 1 << 20;
/// Enough for a line of preview, or a cell.
pub const SHORT: usize = 2000;

/// `longest` only limits code that has no source.
pub fn code(file: &File, object: &RObject, longest: usize) -> Code {
    match source(file, object) {
        Some(text) => Code {
            text,
            origin: Origin::Source,
        },
        None => deparse(file, object, longest),
    }
}

/// Functions can keep the lines of the file where they were written, and where
/// they are in it: first line, first byte, last line, last byte.
fn source(file: &File, object: &RObject) -> Option<String> {
    let place = attribute(object, "srcref")?;
    let Value::Integer(numbers) = &place.value else {
        return None;
    };
    let &[first, start, last, end, ..] = numbers.as_slice() else {
        return None;
    };
    let Value::Environment(i) = attribute(place, "srcfile")?.value else {
        return None;
    };
    let variables = file.variables(i);
    let lines = variables
        .iter()
        .find(|(name, _)| name.text() == Some("lines"))?;
    let lines = file.elements(resolve(&lines.1.value)).ok()?;
    let mut all = Vec::new();
    for i in 0..lines.len() {
        // Older files have them in one string.
        all.extend(lines.string(i)?.text?.split('\n').map(str::to_owned));
    }
    let position = |line: i32| usize::try_from(line).ok()?.checked_sub(1);
    let mut lines = all.get(position(first)?..=position(last)?)?.to_vec();
    let end_line = lines.last_mut()?;
    end_line.truncate(end_line.floor_char_boundary(usize::try_from(end).ok()?));
    let start_line = lines.first_mut()?;
    *start_line = start_line.get(position(start)?..)?.to_owned();
    Some(lines.join("\n"))
}

pub fn deparse(file: &File, object: &RObject, longest: usize) -> Code {
    let mut deparser = Deparser {
        file,
        text: String::new(),
        line: 0,
        indent: 0,
        next_operator: 0,
        has_attributes: true,
        are_names_apart: false,
        is_in_block: false,
        is_in_primitive: false,
        longest,
        is_complete: true,
    };
    match &object.value {
        // Alone, a name has no quotes.
        Value::Symbol(name) => deparser.write(&name.to_string()),
        _ => deparser.object(object),
    }
    let is_complete = deparser.is_complete && deparser.text.len() <= longest;
    Code {
        text: deparser.text,
        origin: if is_complete {
            Origin::Deparsed
        } else {
            Origin::Partial
        },
    }
}

struct Deparser<'a> {
    file: &'a File,
    text: String,
    /// Bytes in the current line.
    line: usize,
    indent: usize,
    /// The strength of the operator that follows the code that comes next, or 0.
    /// An `if` at the end of this code would take the operator with it: it needs
    /// parentheses.
    next_operator: u8,
    /// R does not show the attributes of the data that is in a function, or in an
    /// expression.
    has_attributes: bool,
    /// Whether all vectors are written like `structure(1, names = "a")`.
    are_names_apart: bool,
    is_in_block: bool,
    /// Whether the code is in the arguments of a primitive function.
    is_in_primitive: bool,
    longest: usize,
    is_complete: bool,
}

/// R goes to the next line after this many bytes, where it can.
const LINE: usize = 60;

/// How an operator is written, and how strongly it holds what is around it.
#[derive(Clone, Copy)]
struct Operator {
    strength: u8,
    /// Which side is done first, when the operator comes twice.
    side: Side,
    has_spaces: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Side {
    Left,
    Right,
    /// R has to be told.
    Neither,
}

const EQUAL: u8 = 1;
const ASSIGNMENT: u8 = 2;
const SUM: u8 = 8;
const UNARY: u8 = 12;
const ACCESS: u8 = 14;

fn binary(name: &str) -> Option<Operator> {
    use Side::{Left, Neither, Right};
    let (strength, side, has_spaces) = match name {
        "=" => (EQUAL, Right, true),
        "<-" | "<<-" => (ASSIGNMENT, Right, true),
        "~" => (3, Left, true),
        "|" | "||" => (4, Left, true),
        "&" | "&&" => (5, Left, true),
        "==" | "!=" | "<" | ">" | "<=" | ">=" => (7, Neither, true),
        "+" | "-" => (SUM, Left, true),
        "*" => (9, Left, true),
        "/" => (9, Left, false),
        "%%" | "%/%" => (10, Left, false),
        _ if name.len() > 1 && name.starts_with('%') && name.ends_with('%') => (10, Left, true),
        ":" => (11, Left, false),
        "^" => (13, Right, false),
        "$" | "@" => (ACCESS, Left, false),
        "::" | ":::" => (15, Left, false),
        _ => return None,
    };
    Some(Operator {
        strength,
        side,
        has_spaces,
    })
}

fn unary(name: &str) -> Option<u8> {
    match name {
        "~" => Some(3),
        "!" => Some(6),
        "-" | "+" => Some(UNARY),
        _ => None,
    }
}

impl Deparser<'_> {
    fn write(&mut self, text: &str) {
        if self.text.len() > self.longest {
            return;
        }
        if self.line == 0 {
            // Four spaces, then two when the code is too far on the right.
            let spaces = 4 * self.indent.min(4) + 2 * self.indent.saturating_sub(4);
            self.text.push_str(&" ".repeat(spaces));
            self.line = spaces;
        }
        self.text.push_str(text);
        self.line += text.len();
    }

    fn new_line(&mut self) {
        if self.text.len() <= self.longest {
            self.text.push('\n');
            self.line = 0;
        }
    }

    /// Between two arguments, goes to the next line if this one is long enough.
    /// `is_broken` says whether the next lines already have more spaces.
    fn break_line(&mut self, is_broken: &mut bool) {
        if self.line > LINE {
            if !*is_broken {
                *is_broken = true;
                self.indent += 1;
            }
            self.new_line();
            // The next argument can be empty, and these spaces are still there.
            self.write("");
        }
    }

    fn object(&mut self, object: &RObject) {
        // Code that repeats itself can be endless.
        if self.text.len() > self.longest {
            return;
        }
        let object = resolve(object);
        let next_operator = std::mem::take(&mut self.next_operator);
        match &object.value {
            Value::Null => self.write("NULL"),
            Value::Symbol(name) => self.write(&symbol(name)),
            Value::Singleton(MISSINGARG) => {}
            Value::Pairlist {
                sexptype: LANG,
                items,
            } => match items.split_first() {
                Some(_) if is_open(object, next_operator) => {
                    self.in_parentheses(true, object);
                }
                Some((function, arguments)) => {
                    self.call(function, arguments, next_operator);
                }
                None => self.write("NULL"),
            },
            Value::Closure { formals, body, .. } => {
                let has_attributes = std::mem::take(&mut self.has_attributes);
                self.write("function (");
                self.arguments_of_function(formals);
                self.write(") ");
                self.new_line();
                self.object(body);
                self.has_attributes = has_attributes;
            }
            Value::Builtin { name, .. } => self.write(&format!(".Primitive({})", quoted(name))),
            Value::Pairlist { sexptype: DOT, .. } => self.write("<...>"),
            // No address is valid in another session.
            Value::ExternalPointer => self.write("<pointer: (nil)>"),
            Value::WeakReference => self.write("<weak reference>"),
            _ if object::type_of(object) == "environment" => self.write("<environment>"),
            _ if is_data(object) && object::elements(object) <= LONG => self.data(object),
            _ => self.hidden(object),
        }
    }

    /// Something that code can hold but not say.
    fn hidden(&mut self, object: &RObject) {
        self.is_complete = false;
        self.write(&self.file.hidden(object));
    }

    /// A vector or a list, with its attributes.
    fn data(&mut self, object: &RObject) {
        let names = object::names(object).and_then(|names| self.file.elements(names).ok());
        let is_range = self
            .file
            .elements(object)
            .is_ok_and(|x| range(&x).is_some());
        // R writes a range without its names, and then also what it holds.
        let is_named_range = is_range && names.is_some();
        let names = names.as_ref();
        let names = names.filter(|names| !is_range && self.can_be_inside(object, names));
        let mut attributes: Vec<_> = object.attributes.iter().collect();
        attributes.retain(|(name, _)| {
            self.has_attributes && (names.is_none() || name.text() != Some("names"))
        });
        let has_attributes = !attributes.is_empty();
        if has_attributes {
            self.write("structure(");
        }
        match &object.value {
            Value::List(elements) => self.list("list", elements, names),
            Value::Expression(elements) => {
                let has_attributes = std::mem::take(&mut self.has_attributes);
                self.list("expression", elements, names);
                self.has_attributes = has_attributes;
            }
            Value::Pairlist { items, .. } => self.pairlist(items),
            _ => self.vector(object, names),
        }
        let are_names_apart = self.are_names_apart;
        self.are_names_apart |= is_named_range;
        for (name, value) in attributes {
            let name = symbol(name);
            self.write(&match name.starts_with('`') {
                true => format!(", \"{name}\" = "),
                false => format!(", {name} = "),
            });
            self.object(value);
        }
        self.are_names_apart = are_names_apart;
        if has_attributes {
            self.write(")");
        }
    }

    /// Whether `c(a = 1)` can say the names of a vector. It cannot when one is
    /// missing, or is an argument of `c()`.
    fn can_be_inside(&self, object: &RObject, names: &Elements) -> bool {
        let is_list = Elements::first(object).kind() >= Kind::List;
        let is_possible = |name: &str| is_list || !matches!(name, "recursive" | "use.names");
        let all = || (0..names.len()).map(|i| names.string(i).map(text_of));
        let are_possible =
            !self.has_attributes || all().all(|name| name.is_some_and(|name| is_possible(&name)));
        let are_empty = all().all(|name| name.is_some_and(|name| name.is_empty()));
        are_possible && !are_empty && !self.are_names_apart
    }

    /// The name of an element, if it has one. R writes it as it is.
    fn name(&mut self, name: &str) {
        if is_syntactic(name) {
            self.write(&format!("{name} = "));
        } else if !name.is_empty() {
            self.write(&format!("`{name}` = "));
        }
    }

    fn list(&mut self, function: &str, elements: &[RObject], names: Option<&Elements>) {
        self.write(&format!("{function}("));
        let mut is_broken = false;
        for (i, element) in elements.iter().enumerate() {
            if i > 0 {
                self.write(", ");
            }
            self.break_line(&mut is_broken);
            self.name(&name_of(names, i));
            self.object(element);
        }
        self.indent -= usize::from(is_broken);
        self.write(")");
    }

    /// R never goes to the next line between its elements.
    fn pairlist(&mut self, items: &[Cell]) {
        self.write("pairlist(");
        for (i, item) in items.iter().enumerate() {
            if i > 0 {
                self.write(", ");
            }
            self.tag(item);
            self.object(&item.value);
        }
        self.write(")");
    }

    fn vector(&mut self, object: &RObject, names: Option<&Elements>) {
        let Ok(elements) = self.file.elements(object) else {
            return self.hidden(object);
        };
        if let Some((first, last)) = range(&elements) {
            return self.write(&format!("{first}:{last}"));
        }
        let texts = texts(&elements);
        if texts.is_empty() {
            let name = match elements.kind() {
                Kind::Real => "numeric",
                _ => object::type_of(object),
            };
            return self.write(&format!("{name}(0)"));
        }
        let is_raw = elements.kind() == Kind::Raw;
        // In a function, `c()` stays when it has no name to say.
        let has_names = names.is_some() || !self.has_attributes && object::names(object).is_some();
        let is_one = texts.len() == 1 && !has_names;
        self.write(if is_raw { "as.raw(" } else { "" });
        self.write(if is_one { "" } else { "c(" });
        for (i, text) in texts.iter().enumerate() {
            if i > 0 {
                self.write(", ");
                self.break_vector();
            }
            self.name(&name_of(names, i));
            self.write(text);
        }
        if texts.len() > 1 {
            self.break_vector();
        }
        self.write(if is_one { "" } else { ")" });
        self.write(if is_raw { ")" } else { "" });
    }

    /// The lines of a vector have no more spaces than what is around it.
    fn break_vector(&mut self) {
        if self.line > LINE {
            self.new_line();
        }
    }

    fn call(&mut self, function: &Cell, arguments: &[Cell], next_operator: u8) {
        let function = resolve(&function.value);
        let Value::Symbol(symbol) = &function.value else {
            let is_weak = match strength(function) {
                Some(strength) => strength < ACCESS && !is_complex(function),
                None => is_sentence(function) || has_computed_function(function),
            };
            self.in_parentheses(is_weak, function);
            return self.arguments_of_call(arguments);
        };
        let name = symbol.text().unwrap_or_default();
        if self.sentence(name, arguments) {
            return;
        }
        match arguments {
            [x] if let Some(strength) = unary(name) => {
                self.write(name);
                let x = resolve(&x.value);
                let is_weaker = self::strength(x).is_some_and(|x| x <= strength);
                self.next_operator = next_operator;
                self.in_parentheses(is_weaker && !is_unary(x), x);
            }
            [x, y]
                if let Some(operator) = binary(name)
                    && (operator.strength < ACCESS || is_name(&y.value)) =>
            {
                self.operation(name, operator, [x, y], next_operator);
            }
            _ => {
                let is_in_primitive = self.is_in_primitive;
                self.is_in_primitive |= is_primitive(name);
                self.write(&self::symbol(symbol));
                self.arguments_of_call(arguments);
                self.is_in_primitive = is_in_primitive;
            }
        }
    }

    fn operation(&mut self, name: &str, operator: Operator, [x, y]: [&Cell; 2], next_operator: u8) {
        let is_weaker = |object: &RObject, side| match strength(object) {
            Some(strength) if strength == operator.strength => operator.side != side,
            Some(strength) => strength < operator.strength,
            None => false,
        };
        let (x, y) = (resolve(&x.value), resolve(&y.value));
        self.next_operator = operator.strength;
        self.in_parentheses(is_weaker(x, Side::Left) && !is_unary(x), x);
        let mut is_broken = false;
        if operator.has_spaces {
            self.write(&format!(" {name} "));
            if operator.strength > ASSIGNMENT {
                self.break_line(&mut is_broken);
            }
        } else {
            self.write(name);
        }
        match &y.value {
            // `x$"a"` is `x$a`.
            Value::Character(text) if operator.strength == ACCESS => {
                let text = text.get(0).and_then(|text| text.text).unwrap_or_default();
                self.write(&match is_syntactic(&text) {
                    true => text.into_owned(),
                    false => quoted(&text),
                });
            }
            _ => {
                self.next_operator = next_operator;
                self.in_parentheses(is_weaker(y, Side::Right) && !is_unary(y), y);
            }
        }
        self.indent -= usize::from(is_broken);
    }

    fn in_parentheses(&mut self, are_needed: bool, object: &RObject) {
        if are_needed {
            self.next_operator = 0;
            self.write("(");
        }
        self.object(object);
        if are_needed {
            self.write(")");
        }
    }

    /// The value of an argument: `=` would name it.
    fn argument(&mut self, object: &RObject) {
        let object = resolve(object);
        self.in_parentheses(strength(object) == Some(EQUAL), object);
    }

    /// Code that has a form of its own. Answers `false` for the others.
    fn sentence(&mut self, name: &str, arguments: &[Cell]) -> bool {
        match (name, arguments) {
            ("{", _) => self.block(arguments),
            ("(", [x]) => self.in_parentheses(true, &x.value),
            ("if", [condition, yes]) => self.condition(condition, yes, None),
            ("if", [condition, yes, no]) => self.condition(condition, yes, Some(no)),
            ("for", [variable, values, body]) => {
                self.write("for (");
                self.object(&variable.value);
                self.write(" in ");
                self.object(&values.value);
                self.write(") ");
                self.object(&body.value);
            }
            ("while", [condition, body]) => {
                self.write("while (");
                self.object(&condition.value);
                self.write(") ");
                self.object(&body.value);
            }
            ("repeat", [body]) => {
                self.write("repeat ");
                self.object(&body.value);
            }
            ("break" | "next", []) => self.write(name),
            ("function", [formals, body, ..]) => {
                self.write("function(");
                self.arguments_of_function(&formals.value);
                self.write(") ");
                self.object(&body.value);
            }
            ("[" | "[[", [x, rest @ ..]) => {
                let object = resolve(&x.value);
                let is_weak = strength(object).is_some_and(|x| x < ACCESS) && !is_unary(object);
                self.next_operator = ACCESS;
                self.in_parentheses(is_weak, object);
                self.write(name);
                self.arguments(rest);
                self.write(if name == "[" { "]" } else { "]]" });
            }
            _ => return false,
        }
        true
    }

    fn block(&mut self, lines: &[Cell]) {
        self.write("{");
        let is_in_block = std::mem::replace(&mut self.is_in_block, true);
        self.indent += 1;
        self.new_line();
        for line in lines {
            self.object(&line.value);
            self.new_line();
        }
        self.indent -= 1;
        self.is_in_block = is_in_block;
        self.write("}");
    }

    fn condition(&mut self, condition: &Cell, yes: &Cell, no: Option<&Cell>) {
        self.write("if (");
        self.object(&condition.value);
        self.write(") ");
        let is_block = head(resolve(&yes.value)) == Some("{");
        let has_lines = self.is_in_block && !self.is_in_primitive;
        if has_lines && !is_block {
            self.indent += 1;
            self.new_line();
        }
        self.object(&yes.value);
        if has_lines && !is_block {
            self.indent -= 1;
        }
        if let Some(no) = no {
            if has_lines {
                self.new_line();
                self.write("else ");
            } else {
                self.write(" else ");
            }
            self.object(&no.value);
        }
    }

    fn arguments_of_call(&mut self, arguments: &[Cell]) {
        self.write("(");
        self.arguments(arguments);
        self.write(")");
    }

    fn arguments(&mut self, arguments: &[Cell]) {
        let mut is_broken = false;
        for (i, argument) in arguments.iter().enumerate() {
            if i > 0 {
                self.write(", ");
                self.break_line(&mut is_broken);
            }
            self.tag(argument);
            self.argument(&argument.value);
        }
        self.indent -= usize::from(is_broken);
    }

    fn tag(&mut self, argument: &Cell) {
        if let Some(name) = &argument.tag {
            self.write(&format!("{} = ", symbol(name)));
        }
    }

    fn arguments_of_function(&mut self, formals: &RObject) {
        let Value::Pairlist { items, .. } = &resolve(formals).value else {
            return;
        };
        let mut is_broken = false;
        for (i, argument) in items.iter().enumerate() {
            if i > 0 {
                self.write(", ");
                self.break_line(&mut is_broken);
            }
            if let Some(name) = &argument.tag {
                self.write(&symbol(name));
            }
            if !matches!(argument.value.value, Value::Singleton(MISSINGARG)) {
                self.write(" = ");
                self.argument(&argument.value);
            }
        }
        self.indent -= usize::from(is_broken);
    }
}

/// Functions that are not written in R. In a block, R gives a line to each part
/// of an `if`, but not in the arguments of these.
fn is_primitive(name: &str) -> bool {
    name.starts_with('%')
        || include_str!("primitives.txt")
            .lines()
            .any(|line| line == name)
}

/// The name of the function that a call uses.
fn head(object: &RObject) -> Option<&str> {
    match &object.value {
        Value::Pairlist {
            sexptype: LANG,
            items,
        } => match &items.first()?.value.value {
            Value::Symbol(name) => name.text(),
            _ => None,
        },
        _ => None,
    }
}

/// The strength of the operator that a call uses, if it is one.
fn strength(object: &RObject) -> Option<u8> {
    if is_complex(object) {
        // Written `1+2i`.
        return Some(SUM);
    }
    let Value::Pairlist { items, .. } = &object.value else {
        return None;
    };
    let name = head(object)?;
    match items.len() {
        2 => unary(name),
        3 => binary(name).map(|operator| operator.strength),
        _ => None,
    }
}

/// Whether the function of a call is itself the result of code, as in `f(x)(y)`.
fn has_computed_function(object: &RObject) -> bool {
    matches!(&object.value, Value::Pairlist { sexptype: LANG, .. }) && head(object).is_none()
}

fn is_unary(object: &RObject) -> bool {
    matches!(&object.value, Value::Pairlist { items, .. } if items.len() == 2)
}

/// Whether code would take with it the operator that follows.
fn is_open(object: &RObject, next_operator: u8) -> bool {
    let is_weaker = is_unary(object) && strength(object).is_some_and(|x| x < next_operator);
    is_weaker || (next_operator > 0 && is_conditional(object))
}

fn is_conditional(object: &RObject) -> bool {
    matches!(head(object), Some("if" | "for" | "while" | "repeat"))
}

fn is_sentence(object: &RObject) -> bool {
    is_conditional(object) || matches!(head(object), Some("function" | "break" | "next"))
}

fn is_name(object: &RObject) -> bool {
    let is_string = Elements::first(object).kind() == Kind::Character;
    matches!(object.value, Value::Symbol(_)) || (is_string && object::elements(object) == 1)
}

fn is_complex(object: &RObject) -> bool {
    Elements::first(object).kind() == Kind::Complex && object::elements(object) == 1
}

/// How R names an environment. It gives the others an address, which changes
/// each time.
pub fn environment(object: &RObject) -> String {
    let name = match &object.value {
        Value::Singleton(GLOBALENV) => "R_GlobalEnv",
        Value::Singleton(EMPTYENV) => "R_EmptyEnv",
        Value::Singleton(BASEENV) => "base",
        Value::Singleton(BASENAMESPACE) => "namespace:base",
        Value::Reference { sexptype, info } => {
            let name = info.get(0).and_then(|name| name.text).unwrap_or_default();
            let kind = if *sexptype == NAMESPACE {
                "namespace:"
            } else {
                ""
            };
            return format!("<environment: {kind}{name}>");
        }
        _ => return "<environment>".into(),
    };
    format!("<environment: {name}>")
}

fn symbol(name: &Name) -> String {
    match name.text() {
        Some(text) => syntactic(text),
        None => format!("`{name}`"),
    }
}

/// Vectors, and lists of any kind.
fn is_data(object: &RObject) -> bool {
    let is_list = match object.value {
        Value::Expression(_) => true,
        Value::Pairlist { sexptype, .. } => sexptype == LIST,
        _ => false,
    };
    !object.is_s4 && (is_list || Elements::first(object).kind() <= Kind::List)
}

/// A name that is not valid in R code needs quotes.
fn syntactic(name: &str) -> String {
    if is_syntactic(name) {
        return name.to_owned();
    }
    format!("`{}`", escape(name.chars(), Some('`')))
}

fn is_syntactic(name: &str) -> bool {
    const RESERVED: [&str; 19] = [
        "NULL",
        "NA",
        "TRUE",
        "FALSE",
        "Inf",
        "NaN",
        "NA_integer_",
        "NA_real_",
        "NA_character_",
        "NA_complex_",
        "function",
        "while",
        "repeat",
        "for",
        "if",
        "in",
        "else",
        "next",
        "break",
    ];
    let mut characters = name.chars();
    let starts_well = match characters.next() {
        Some('.') => !characters.next().is_some_and(|c| c.is_ascii_digit()),
        Some(c) => c.is_alphabetic(),
        None => false,
    };
    let is_letter = |c: char| c.is_alphanumeric() || c == '.' || c == '_';
    starts_well && name.chars().all(is_letter) && !RESERVED.contains(&name)
}

fn name_of(names: Option<&Elements>, i: usize) -> String {
    let Some(names) = names else {
        return String::new();
    };
    names.string(i).map_or("NA".into(), text_of)
}

fn text_of(string: Text) -> String {
    match string.text {
        Some(text) => text.into_owned(),
        None => Shown::string(Some(string)).text,
    }
}

/// The first and the last of whole numbers that follow each other, up or down.
fn range(elements: &Elements) -> Option<(i32, i32)> {
    let numbers = elements.integers();
    let [first, second, ..] = *numbers else {
        return None;
    };
    let step = second
        .checked_sub(first)
        .filter(|step| matches!(step, -1 | 1))?;
    let follow = |pair: &[i32]| matches!(*pair, [a, b] if a.checked_add(step) == Some(b));
    let is_range = elements.kind() == Kind::Integer
        && !numbers.contains(&NA)
        && numbers.windows(2).all(follow);
    is_range.then_some((first, *numbers.last()?))
}

/// Each element as R code.
fn texts(elements: &Elements) -> Vec<String> {
    let all: Vec<Option<String>> = (0..elements.len()).map(|i| text(elements, i)).collect();
    // When all are missing, nothing else tells their type.
    let na = match elements.kind() {
        Kind::Integer if all.iter().all(Option::is_none) => "NA_integer_",
        Kind::Real if all.iter().all(Option::is_none) => "NA_real_",
        Kind::Complex if all.iter().all(Option::is_none) => "NA_complex_",
        Kind::Character if all.iter().all(Option::is_none) => "NA_character_",
        _ => "NA",
    };
    let all = all.into_iter();
    all.map(|text| text.unwrap_or_else(|| na.into())).collect()
}

/// `None` for `NA`.
fn text(elements: &Elements, i: usize) -> Option<String> {
    let real = |x: f64| alone(x, PRECISE);
    Some(match elements.kind() {
        Kind::Raw => format!("0x{:02x}", elements.bytes().get(i)?),
        Kind::Logical => match *elements.integers().get(i)? {
            NA => return None,
            0 => "FALSE".into(),
            _ => "TRUE".into(),
        },
        Kind::Integer => match *elements.integers().get(i)? {
            NA => return None,
            x => format!("{x}L"),
        },
        Kind::Real => {
            let x = *elements.reals().get(i)?;
            return (!is_na(x)).then(|| real(x));
        }
        Kind::Complex => match *elements.complexes().get(i)? {
            [x, y] if is_na(x) && is_na(y) => return None,
            [x, y] if x.is_nan() || !y.is_finite() => {
                format!("complex(real={}, imaginary={})", real(x), real(y))
            }
            x => {
                let format = |x: f64| NumberFormat::of([x], PRECISE);
                complex(x, format(x[0]), format(x[1].abs()), 0)
            }
        },
        _ => {
            let string = elements.string(i)?;
            match &string.text {
                Some(text) => quoted(text),
                None => format!("\"{}\"", Shown::string(Some(string)).text),
            }
        }
    })
}
