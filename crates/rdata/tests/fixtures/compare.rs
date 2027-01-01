//! Finds the first difference between what R sees, in the JSON described in
//! `fixtures/README.md`, and what the reader found.

use std::collections::{BTreeSet, HashMap};
use std::fmt::Debug;
use std::ops::Range;

use rdata::sexptype::*;
use rdata::{Cell, Document, Format, Name, RObject, Skipped, Text, TextEncoding, Value};
use serde_json::{Value as Json, json};

/// Bits of R's `NA` and of its usual `NaN`.
const NA: u64 = 0x7ff0_0000_0000_07a2;
const NAN: u64 = 0x7ff8_0000_0000_0000;

/// An error starts with the place of the difference, like `[[1]]@names: `.
type Result<T = ()> = std::result::Result<T, String>;

/// Gives the texts that R knows and that the reader says it does not know: the
/// bytes of a string, in hexadecimal, or a number.
pub fn compare(expected: &Json, document: &Document, file: &[u8]) -> Result<BTreeSet<String>> {
    let mut comparison = Comparison {
        document,
        file,
        environments: HashMap::new(),
        not_known: BTreeSet::new(),
    };
    comparison.objects(list(&expected["objects"]))?;
    Ok(comparison.not_known)
}

struct Comparison<'a> {
    document: &'a Document,
    file: &'a [u8],
    /// Position of each `id` among the environments of the document.
    environments: HashMap<u64, usize>,
    not_known: BTreeSet<String>,
}

impl Comparison<'_> {
    fn objects(&mut self, expected: &[Json]) -> Result {
        let document = self.document;
        if document.format == Format::Rds {
            same(expected.len(), 1)?;
            same(&expected[0]["name"], &Json::Null)?;
            return self.node(&expected[0]["value"], &document.root);
        }
        let objects = match &document.root.value {
            Value::Null => &[],
            Value::Pairlist { items, .. } => items.as_slice(),
            _ => return Err(": the file does not hold named objects".to_owned()),
        };
        same(expected.len(), objects.len())?;
        for (e, f) in expected.iter().zip(objects) {
            self.name(&e["name"], f.tag.as_deref())?;
            at(&e["name"], self.node(&e["value"], &f.value))?;
        }
        Ok(())
    }

    fn node(&mut self, expected: &Json, found: &RObject) -> Result {
        if let Value::Bytecode(constants) = &found.value {
            // The first constant is the source of the compiled code.
            return self.node(expected, constants.first().expect("the source"));
        }
        // An environment described in the attributes is only named in the value.
        // Its own attributes are compared with its variables.
        if expected["type"] != "environment" {
            let found = found.attributes.iter().map(|(k, v)| (&**k, &**v));
            self.attributes(expected, found.collect())?;
        }
        at("<S4 mark>", same(expected["s4"] == true, found.is_s4))?;
        self.value(expected, &found.value)
    }

    fn attributes(&mut self, expected: &Json, mut found: Vec<(&Name, &RObject)>) -> Result {
        let expected = expected["attributes"].as_array();
        let expected = expected.map_or(&[] as &[Json], Vec::as_slice);
        at("<attributes>", same(expected.len(), found.len()))?;
        for attribute in expected {
            let step = format!("@{}", attribute["name"]);
            let value = self.take(&attribute["name"], &mut found)?;
            at(step, self.node(&attribute["value"], value))?;
        }
        Ok(())
    }

    /// Takes out what has this name, or else what has a name that is not known.
    fn take<T>(&mut self, name: &Json, found: &mut Vec<(&Name, T)>) -> Result<T> {
        let position = |answer| {
            let mut names = found
                .iter()
                .map(|(found, _)| is_same_text(expected_name(name), &text_of(found)));
            names.position(|same| same == answer)
        };
        let position = position(Some(true)).or_else(|| position(None));
        let position = position.ok_or_else(|| format!(": {name} not found"))?;
        let (found, value) = found.remove(position);
        self.name(name, Some(found))?;
        Ok(value)
    }

    fn name(&mut self, expected: &Json, found: Option<&Name>) -> Result {
        self.text(expected_name(expected), found.map(text_of))
    }

    fn text(&mut self, expected: &Json, found: Option<Text>) -> Result {
        let Some(found) = found else {
            return same(expected, &Json::Null);
        };
        match is_same_text(expected, &found) {
            Some(true) => {}
            Some(false) => return Err(format!(": expected {expected}, found {found:?}")),
            None if found.encoding == TextEncoding::Number => {
                let number = String::from_utf8_lossy(found.bytes);
                self.not_known.insert(number.into_owned());
            }
            None => {
                self.not_known.insert(hexadecimal(found.bytes));
            }
        }
        Ok(())
    }

    fn value(&mut self, expected: &Json, found: &Value) -> Result {
        match (text(&expected["type"]), found) {
            ("NULL", Value::Null)
            | ("S4" | "object", Value::S4)
            | ("externalptr", Value::ExternalPointer)
            | ("weakref", Value::WeakReference) => Ok(()),
            ("symbol", Value::Symbol(name)) => self.name(&expected["name"], Some(name)),
            ("symbol", Value::Singleton(MISSINGARG)) => same(text(&expected["name"]), ""),
            ("builtin", Value::Builtin { special, name })
            | ("special", Value::Builtin { special, name }) => {
                same(expected["type"] == "special", *special)?;
                same(text(&expected["name"]), name)
            }
            ("list", Value::List(x)) | ("expression", Value::Expression(x)) => {
                let expected = list(&expected["values"]);
                same(expected.len(), x.len())?;
                for (i, (e, f)) in expected.iter().zip(x).enumerate() {
                    at(format!("[[{}]]", i + 1), self.node(e, f))?;
                }
                Ok(())
            }
            ("pairlist", Value::Pairlist { sexptype, items }) => {
                same(LIST, *sexptype)?;
                self.cells(expected, items)
            }
            ("language", Value::Pairlist { sexptype, items }) => {
                same(LANG, *sexptype)?;
                self.cells(expected, items)
            }
            ("...", Value::Pairlist { sexptype, items }) => {
                same(DOT, *sexptype)?;
                self.cells(expected, items)
            }
            (
                "closure",
                Value::Closure {
                    formals,
                    body,
                    environment,
                },
            ) => {
                at("<formals>", self.node(&expected["formals"], formals))?;
                at("<body>", self.node(&expected["body"], body))?;
                at(
                    "<closure>",
                    self.node(&expected["environment"], environment),
                )
            }
            (
                "promise",
                Value::Promise {
                    environment,
                    value,
                    code,
                },
            ) => {
                at("<code>", self.node(&expected["code"], code))?;
                let has_value = !matches!(value.value, Value::Singleton(UNBOUNDVALUE));
                same(expected.get("value").is_some(), has_value)?;
                if has_value {
                    return at("<value>", self.node(&expected["value"], value));
                }
                let environment = environment.as_ref().expect("an environment");
                at(
                    "<environment>",
                    self.node(&expected["environment"], environment),
                )
            }
            ("environment", found) => self.environment(expected, found),
            (_, Value::Skipped(vector)) => self.on_demand(expected, vector),
            (_, found) => self.elements(expected, 0..length(expected), found),
        }
    }

    /// Reads a vector that was left out: its start, which is known, then as a
    /// whole, in the middle, past the end, and from its end to its start.
    #[allow(clippy::reversed_empty_ranges)]
    fn on_demand(&mut self, expected: &Json, vector: &Skipped) -> Result {
        let n = vector.len;
        same(length(expected) as u64, n)?;
        let first = 0..n.min(10) as usize;
        at("<first>", self.elements(expected, first, &vector.first))?;
        for range in [0..n, n / 3..n / 3 + 2, n..n + 1, n + 5..n + 9, n..0, 9..2] {
            let step = format!("[{range:?}]");
            let known = range.start.min(n)..range.end.min(n).max(range.start.min(n));
            let found = self.document.read_vectors(self.file, &[(vector, range)]);
            let found = found.map_err(|e| format!("{step}: {e}"))?.remove(0);
            at(&step, same(vector.sexptype, sexptype(&found)))?;
            let known = known.start as usize..known.end as usize;
            at(&step, self.elements(expected, known, &found))?;
        }
        Ok(())
    }

    fn cells(&mut self, expected: &Json, found: &[Cell]) -> Result {
        let values = list(&expected["values"]);
        same(values.len(), found.len())?;
        for (i, (e, f)) in values.iter().zip(found).enumerate() {
            let step = format!("[[{}]]", i + 1);
            at(&step, self.name(&expected["tags"][i], f.tag.as_deref()))?;
            at(&step, self.node(e, &f.value))?;
        }
        Ok(())
    }

    fn environment(&mut self, expected: &Json, found: &Value) -> Result {
        let special = match found {
            Value::Singleton(GLOBALENV) => "global".to_owned(),
            Value::Singleton(BASEENV) => "base".to_owned(),
            Value::Singleton(EMPTYENV) => "empty".to_owned(),
            Value::Singleton(BASENAMESPACE) => "namespace:base".to_owned(),
            Value::Reference { sexptype, info } => {
                let name = info.get(0).and_then(|x| x.text).expect("a name");
                match *sexptype {
                    NAMESPACE => format!("namespace:{name}"),
                    PACKAGE => name.into_owned(),
                    other => return Err(format!(": reference of type {other}")),
                }
            }
            Value::Environment(position) => return self.new_environment(expected, *position),
            _ => return Err(format!(": expected an environment, found {found:?}")),
        };
        same(&expected["special"], &json!(special))
    }

    fn new_environment(&mut self, expected: &Json, position: usize) -> Result {
        if let Some(id) = expected["ref"].as_u64() {
            return same(self.environments.get(&id), Some(&position));
        }
        let id = expected["id"].as_u64().ok_or(": not a new environment")?;
        let known = self.environments.values().any(|other| *other == position);
        at("<already seen>", same(false, known))?;
        self.environments.insert(id, position);

        let found = &self.document.environments[position];
        let own = cells(&found.attributes).iter();
        self.attributes(expected, own.map(|x| (name_of(x), &*x.value)).collect())?;
        at(
            "<enclosure>",
            self.node(&expected["enclosure"], &found.enclosure),
        )?;
        at("<locked>", same(expected["locked"] == true, found.locked))?;

        // In a list, or in the buckets of a table.
        let mut variables: Vec<&Cell> = cells(&found.frame).iter().collect();
        if let Value::List(buckets) = &found.hashtab.value {
            variables.extend(buckets.iter().flat_map(cells));
        }
        let expected = list(&expected["variables"]);
        same(expected.len(), variables.len())?;
        let mut variables = variables.into_iter().map(|x| (name_of(x), x)).collect();
        for e in expected {
            let step = format!("${}", e["name"]);
            let found: &Cell = self.take(&e["name"], &mut variables)?;
            at(&step, same(e["locked"] == true, found.locked))?;
            at(&step, same(e["active"] == true, found.active))?;
            at(&step, self.node(&e["value"], &found.value))?;
        }
        Ok(())
    }

    /// Compares the elements of `range` in an atomic vector.
    fn elements(&mut self, expected: &Json, range: Range<usize>, found: &Value) -> Result {
        let values = &expected["values"];
        match (text(&expected["type"]), found) {
            ("logical", Value::Logical(x)) => {
                let x: Vec<Json> = x.iter().map(|&x| or_na(x, json!(x != 0))).collect();
                vector(&list(values)[range], &x)
            }
            ("integer", Value::Integer(x)) => {
                let x: Vec<Json> = x.iter().map(|&x| or_na(x, json!(x))).collect();
                vector(&list(values)[range], &x)
            }
            ("double", Value::Real(x)) => {
                let x: Vec<u64> = x.iter().map(|x| x.to_bits()).collect();
                vector(&doubles(expected)[range], &x)
            }
            ("complex", Value::Complex(x)) => {
                let x: Vec<[u64; 2]> = x.iter().map(|x| x.map(f64::to_bits)).collect();
                let pair = |x: &Json| [double(&x[0]), double(&x[1])];
                let expected: Vec<_> = list(values).iter().map(pair).collect();
                vector(&expected[range], &x)
            }
            ("character", Value::Character(x)) => {
                let expected = &list(values)[range];
                same(expected.len(), x.len())?;
                for (i, (e, f)) in expected.iter().zip(x.iter()).enumerate() {
                    at(format!("[{}]", i + 1), self.text(e, f))?;
                }
                Ok(())
            }
            ("raw", Value::Raw(x)) => {
                let digits = text(values).as_bytes();
                let expected: Vec<_> = digits.chunks(2).map(String::from_utf8_lossy).collect();
                let x: Vec<_> = x.iter().map(|x| format!("{x:02x}").into()).collect();
                vector(&expected[range], &x)
            }
            (expected, found) => Err(format!(": expected {expected}, found {found:?}")),
        }
    }
}

fn vector<T: PartialEq + Debug>(expected: &[T], found: &[T]) -> Result {
    same(expected.len(), found.len())?;
    for (i, (e, f)) in expected.iter().zip(found).enumerate() {
        at(format!("[{}]", i + 1), same(e, f))?;
    }
    Ok(())
}

fn same<T: PartialEq + Debug>(expected: T, found: T) -> Result {
    if expected == found {
        return Ok(());
    }
    Err(format!(": expected {expected:?}, found {found:?}"))
}

fn at(step: impl std::fmt::Display, result: Result) -> Result {
    result.map_err(|difference| format!("{step}{difference}"))
}

fn or_na(x: i32, value: Json) -> Json {
    if x == i32::MIN { Json::Null } else { value }
}

/// The text of a name, if it has one: R does not mark the names that it converts.
fn expected_name(json: &Json) -> &Json {
    json.get("text").unwrap_or(json)
}

/// A name in the form of a string.
fn text_of(name: &Name) -> Text<'_> {
    let (encoding, bytes) = match name {
        Name::Text(text) => (TextEncoding::Utf8, text.as_bytes()),
        Name::Unreadable { encoding, bytes } => (*encoding, bytes.as_slice()),
    };
    let text = name.text().map(Into::into);
    Text {
        encoding,
        bytes,
        text,
    }
}

fn name_of(cell: &Cell) -> &Name {
    cell.tag.as_deref().expect("a name")
}

/// Whether a string is the one of the JSON. `None` when the reader does not know
/// its text and R does.
fn is_same_text(expected: &Json, found: &Text) -> Option<bool> {
    let encoding = match found.encoding {
        TextEncoding::Utf8 if found.text.is_some() => {
            return Some(*expected == json!(found.text));
        }
        TextEncoding::Other if expected.is_string() => return None,
        TextEncoding::Number => {
            let number = |x: &str| x.trim().parse::<f64>().expect("a number");
            let known = number(text(expected));
            let found = number(&String::from_utf8_lossy(found.bytes));
            let is_close = (known / found - 1.0).abs() < 1e-14;
            return if is_close { None } else { Some(false) };
        }
        TextEncoding::Utf8 => "UTF-8",
        TextEncoding::Latin1 => "latin1",
        TextEncoding::Bytes => "bytes",
        TextEncoding::Unknown | TextEncoding::Other => "unknown",
    };
    let mut json = json!({"encoding": encoding, "bytes": hexadecimal(found.bytes)});
    if let Some(text) = &found.text {
        json["text"] = json!(text);
    }
    Some(*expected == json)
}

fn hexadecimal(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn doubles(expected: &Json) -> Vec<u64> {
    if let Some(integers) = expected["integer64"].as_array() {
        let bits = |x: &Json| {
            x.as_str()
                .map_or(i64::MIN, |x| x.parse().expect("a number"))
        };
        return integers.iter().map(|x| bits(x).cast_unsigned()).collect();
    }
    let mut bits: Vec<u64> = list(&expected["values"]).iter().map(double).collect();
    for (position, value) in expected["nan_bits"].as_object().into_iter().flatten() {
        let position: usize = position.parse().expect("a position");
        bits[position] = u64::from_str_radix(text(value), 16).expect("bits");
    }
    bits
}

fn double(expected: &Json) -> u64 {
    match text(expected) {
        "NA" => NA,
        "NaN" => NAN,
        x => x.parse::<f64>().expect("a double").to_bits(),
    }
}

fn sexptype(vector: &Value) -> u8 {
    match vector {
        Value::Logical(_) => LGL,
        Value::Integer(_) => INT,
        Value::Real(_) => REAL,
        Value::Complex(_) => CPLX,
        Value::Character(_) => STR,
        Value::Raw(_) => RAW,
        other => panic!("not a vector: {other:?}"),
    }
}

fn cells(object: &RObject) -> &[Cell] {
    match &object.value {
        Value::Pairlist { items, .. } => items,
        _ => &[],
    }
}

fn length(expected: &Json) -> usize {
    expected["length"].as_u64().unwrap_or(0) as usize
}

fn list(json: &Json) -> &Vec<Json> {
    json.as_array()
        .unwrap_or_else(|| panic!("not a list: {json}"))
}

fn text(json: &Json) -> &str {
    json.as_str()
        .unwrap_or_else(|| panic!("not a text: {json}"))
}
