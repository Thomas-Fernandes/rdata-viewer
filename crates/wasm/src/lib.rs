//! The bindings between [`explorer::Explorer`] and JavaScript. All that crosses
//! is plain data, whose types are in `packages/engine/src/contract.ts`.

use std::io::{self, Read};
use std::ops::Range;
use std::rc::Rc;

use explorer::{Error, FileError, Path};
use serde::Serialize;
use wasm_bindgen::prelude::*;

#[wasm_bindgen(typescript_custom_section)]
const TYPES: &str = r#"import type { Code, Column, Element, Row, Shown, Source, Table } from "../../src/contract";"#;

#[wasm_bindgen]
extern "C" {
    /// A file that stays in the memory of JavaScript: the module has only 4 GB.
    #[wasm_bindgen(typescript_type = "Source")]
    pub type Source;

    /// Copies what is at this position, and returns how many bytes.
    #[wasm_bindgen(method)]
    fn read(this: &Source, position: f64, buffer: &mut [u8]) -> usize;

    #[wasm_bindgen(js_namespace = JSON)]
    fn parse(text: &str) -> JsValue;
}

#[wasm_bindgen]
pub struct Explorer(explorer::Explorer);

/// A failure is thrown as a `Failure`. Anything else that is thrown means that
/// the module has stopped, and cannot be used again.
type Answer = Result<JsValue, JsValue>;

#[wasm_bindgen]
impl Explorer {
    #[wasm_bindgen(constructor)]
    pub fn new(source: Source, zone: &str) -> Result<Self, JsValue> {
        let source = Rc::new(source);
        let open = move || {
            let source = Rc::clone(&source);
            let file = File {
                source,
                position: 0.0,
            };
            Ok(Box::new(file) as Box<dyn Read>)
        };
        let explorer = explorer::Explorer::open(Box::new(open), zone);
        explorer.map(Explorer).map_err(|error| failure(&error))
    }

    #[wasm_bindgen(unchecked_return_type = "Element[]")]
    pub fn objects(&self) -> Answer {
        answer(self.0.objects())
    }

    #[wasm_bindgen(unchecked_return_type = "Element[]")]
    pub fn children(&self, path: &str, start: f64, end: f64) -> Answer {
        answer(find(path).and_then(|path| self.0.children(&path, range(start, end))))
    }

    #[wasm_bindgen(unchecked_return_type = "Table")]
    pub fn table(&self, path: &str) -> Answer {
        answer(find(path).and_then(|path| self.0.table(&path)))
    }

    #[wasm_bindgen(unchecked_return_type = "Column[]")]
    pub fn columns(&self, path: &str, start: f64, end: f64) -> Answer {
        answer(find(path).and_then(|path| self.0.columns(&path, range(start, end))))
    }

    #[wasm_bindgen(unchecked_return_type = "Row[]")]
    pub fn rows(&self, path: &str, top: f64, bottom: f64, left: f64, right: f64) -> Answer {
        let (rows, columns) = (range(top, bottom), range(left, right));
        answer(find(path).and_then(|path| self.0.rows(&path, rows, columns)))
    }

    #[wasm_bindgen(unchecked_return_type = "Shown")]
    pub fn cell(&self, path: &str, row: f64, column: f64) -> Answer {
        answer(find(path).and_then(|path| self.0.cell(&path, row as u64, column as u64)))
    }

    #[wasm_bindgen(unchecked_return_type = "Code")]
    pub fn code(&self, path: &str) -> Answer {
        answer(find(path).and_then(|path| self.0.code(&path)))
    }
}

struct File {
    source: Rc<Source>,
    position: f64,
}

impl Read for File {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = self.source.read(self.position, buffer);
        self.position += count as f64;
        Ok(count)
    }
}

#[derive(Serialize)]
struct Failure {
    kind: &'static str,
    message: String,
}

fn failure(error: &Error) -> JsValue {
    let kind = match error {
        Error::File(FileError::NotSerialized) => "notR",
        Error::File(FileError::UnexpectedEof { .. }) => "incomplete",
        Error::File(FileError::Io(_) | FileError::Malformed { .. }) => "damaged",
        Error::File(FileError::Unsupported { .. }) => "unsupported",
        Error::File(FileError::TooLarge) => "tooLarge",
        Error::TooLarge => "tooMuch",
        Error::NotFound => "notFound",
        Error::NotATable => "notATable",
        Error::NotCode => "notCode",
    };
    let message = error.to_string();
    plain(&Failure { kind, message })
}

fn answer<T: Serialize>(result: explorer::Result<T>) -> Answer {
    match result {
        Ok(value) => Ok(plain(&value)),
        Err(error) => Err(failure(&error)),
    }
}

/// JSON is faster than making each object from here.
fn plain(value: &impl Serialize) -> JsValue {
    serde_json::to_string(value).map_or(JsValue::NULL, |text| parse(&text))
}

fn find(path: &str) -> explorer::Result<Path> {
    path.parse().map_err(|_| Error::NotFound)
}

/// JavaScript counts with floating point numbers.
fn range(start: f64, end: f64) -> Range<u64> {
    start as u64..end as u64
}
