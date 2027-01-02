//! The bindings between [`explorer::Explorer`] and JavaScript. All that crosses
//! is plain data, whose types are written by `crates/bindgen`.

use std::io::{self, Read};
use std::ops::Range;
use std::rc::Rc;

use explorer::{Bounds, Error, Filter, Kind, Path, Sort, Test, View, WrongBounds};
use serde::Serialize;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    /// A file in the memory of JavaScript: the module has only 4 GB.
    type Source;

    /// Copies what is at this position, and returns how many bytes.
    #[wasm_bindgen(method)]
    fn read(this: &Source, position: f64, buffer: &mut [u8]) -> usize;

    /// Gives the memory of the file back.
    #[wasm_bindgen(method)]
    fn close(this: &Source);

    /// An error when the text is longer than JavaScript allows.
    #[wasm_bindgen(catch, js_namespace = JSON)]
    fn parse(text: &str) -> Result<JsValue, JsValue>;

    /// A `View`, read field by field: a parser of JSON would be much larger.
    pub type JsView;

    #[wasm_bindgen(method, getter)]
    fn sort(this: &JsView) -> Option<JsSort>;

    #[wasm_bindgen(method, getter)]
    fn filters(this: &JsView) -> Vec<JsFilter>;

    pub type JsSort;

    #[wasm_bindgen(method, getter)]
    fn column(this: &JsSort) -> f64;

    #[wasm_bindgen(method, getter, js_name = isDown)]
    fn is_down(this: &JsSort) -> bool;

    type JsFilter;

    #[wasm_bindgen(method, getter)]
    fn column(this: &JsFilter) -> f64;

    #[wasm_bindgen(method, getter)]
    fn test(this: &JsFilter) -> Option<JsTest>;

    #[wasm_bindgen(method, getter, js_name = keepsValues)]
    fn keeps_values(this: &JsFilter) -> bool;

    #[wasm_bindgen(method, getter, js_name = keepsMissing)]
    fn keeps_missing(this: &JsFilter) -> bool;

    /// With the fields of its kind.
    type JsTest;

    #[wasm_bindgen(method, getter)]
    fn kind(this: &JsTest) -> String;

    #[wasm_bindgen(method, getter)]
    fn from(this: &JsTest) -> Option<String>;

    #[wasm_bindgen(method, getter)]
    fn to(this: &JsTest) -> Option<String>;

    #[wasm_bindgen(method, getter)]
    fn values(this: &JsTest) -> Vec<JsValue>;

    #[wasm_bindgen(method, getter, js_name = isExcluded)]
    fn is_excluded(this: &JsTest) -> bool;

    #[wasm_bindgen(method, getter)]
    fn text(this: &JsTest) -> String;
}

#[wasm_bindgen]
pub struct Explorer(explorer::Explorer);

/// A failure is thrown as a `Failure`. Anything else that is thrown means that
/// the module has stopped, and cannot be used again.
type Answer = Result<JsValue, JsValue>;

#[wasm_bindgen]
impl Explorer {
    #[wasm_bindgen(constructor)]
    pub fn new(source: JsValue, zone: &str) -> Result<Self, JsValue> {
        let source = Rc::new(Opened(source.unchecked_into()));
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

    pub fn objects(&self) -> Answer {
        answer(self.0.objects())
    }

    pub fn children(&self, path: &str, start: f64, end: f64) -> Answer {
        answer(find(path).and_then(|path| self.0.children(&path, range(start, end))))
    }

    pub fn table(&self, path: &str) -> Answer {
        answer(find(path).and_then(|path| self.0.table(&path)))
    }

    pub fn columns(&self, path: &str, start: f64, end: f64) -> Answer {
        answer(find(path).and_then(|path| self.0.columns(&path, range(start, end))))
    }

    pub fn arrange(&self, path: &str, view: &JsView, row: Option<f64>) -> Answer {
        let row = row.map(|row| row as u64);
        answer(find(path).and_then(|path| self.0.arrange(&path, &view_of(view), row)))
    }

    pub fn rows(
        &self,
        path: &str,
        top: f64,
        bottom: f64,
        left: f64,
        right: f64,
        view: &JsView,
    ) -> Answer {
        let (rows, columns) = (range(top, bottom), range(left, right));
        answer(find(path).and_then(|path| self.0.rows(&path, rows, columns, &view_of(view))))
    }

    pub fn cell(&self, path: &str, row: f64, column: f64, view: &JsView) -> Answer {
        let (row, column) = (row as u64, column as u64);
        answer(find(path).and_then(|path| self.0.cell(&path, row, column, &view_of(view))))
    }

    pub fn values(&self, path: &str, column: f64, text: &str) -> Answer {
        answer(find(path).and_then(|path| self.0.values(&path, column as u64, text)))
    }

    pub fn code(&self, path: &str) -> Answer {
        answer(find(path).and_then(|path| self.0.code(&path)))
    }
}

/// Closed as soon as the explorer needs the file no more.
struct Opened(Source);

impl Drop for Opened {
    fn drop(&mut self) {
        self.0.close();
    }
}

struct File {
    source: Rc<Opened>,
    position: f64,
}

impl Read for File {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = self.source.0.read(self.position, buffer);
        self.position += count as f64;
        Ok(count)
    }
}

#[derive(Serialize)]
struct Failure<'a> {
    kind: Kind,
    message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    wrong: Option<&'a WrongBounds>,
}

fn answer<T: Serialize>(result: explorer::Result<T>) -> Answer {
    let value = result.map_err(|error| failure(&error))?;
    plain(&value).ok_or_else(|| failure(&Error::TooLarge))
}

fn failure(error: &Error) -> JsValue {
    let failure = Failure {
        kind: error.kind(),
        message: error.to_string(),
        wrong: match error {
            Error::WrongBounds(wrong) => Some(wrong),
            _ => None,
        },
    };
    plain(&failure).unwrap_or_default()
}

/// Through JSON, which is faster than making each object from here. Nothing when
/// it is too long for JavaScript.
fn plain(value: &impl Serialize) -> Option<JsValue> {
    parse(&serde_json::to_string(value).ok()?).ok()
}

fn find(path: &str) -> explorer::Result<Path> {
    path.parse().map_err(|_| Error::NotFound)
}

fn view_of(view: &JsView) -> View {
    let filter = |filter: JsFilter| Filter {
        column: filter.column() as u64,
        test: filter.test().map(|test| match &*test.kind() {
            "oneOf" => Test::OneOf {
                values: test.values().iter().map(JsValue::as_string).collect(),
                is_excluded: test.is_excluded(),
            },
            "contains" => Test::Contains { text: test.text() },
            _ => Test::Range(Bounds {
                from: test.from(),
                to: test.to(),
            }),
        }),
        keeps_values: filter.keeps_values(),
        keeps_missing: filter.keeps_missing(),
    };
    View {
        sort: view.sort().map(|sort| Sort {
            column: sort.column() as u64,
            is_down: sort.is_down(),
        }),
        filters: view.filters().into_iter().map(filter).collect(),
    }
}

/// JavaScript counts with floating point numbers.
fn range(start: f64, end: f64) -> Range<u64> {
    start as u64..end as u64
}
