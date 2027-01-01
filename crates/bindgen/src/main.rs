//! Writes the JavaScript around a module, and the types of its answers:
//! bindgen <module.wasm> <folder>

use std::collections::BTreeMap;
use std::env;
use std::error::Error;
use std::fs;
use std::path::Path;

use explorer::{Code, Column, Element, Kind, Row, Table};
use ts_rs::{Config, TS, TypeVisitor};
use wasm_bindgen_cli_support::Bindgen;

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args_os().skip(1);
    let (Some(module), Some(folder)) = (args.next(), args.next()) else {
        return Err("bindgen <module.wasm> <folder>".into());
    };
    Bindgen::new()
        .input_path(module)
        .web(true)?
        .typescript(true)
        .remove_name_section(true)
        .remove_producers_section(true)
        .generate(&folder)?;
    fs::write(Path::new(&folder).join("answers.ts"), answers())?;
    Ok(())
}

/// What the module answers, and all that these types hold.
fn answers() -> String {
    let mut types = Types::default();
    types.visit::<Element>();
    types.visit::<Table>();
    types.visit::<Column>();
    types.visit::<Row>();
    types.visit::<Code>();
    types.visit::<Kind>();
    types.0.into_values().collect()
}

/// By name.
#[derive(Default)]
struct Types(BTreeMap<String, String>);

impl TypeVisitor for Types {
    fn visit<T: TS + 'static + ?Sized>(&mut self) {
        let config = Config::new().with_large_int("number");
        let name = T::ident(&config);
        // Without a path, it is a type of the standard library.
        if T::output_path().is_none() || self.0.contains_key(&name) {
            return;
        }
        let docs = T::docs().unwrap_or_default();
        let declaration = format!("{docs}export {}\n", T::decl(&config));
        self.0.insert(name, declaration);
        T::visit_dependencies(self);
    }
}
