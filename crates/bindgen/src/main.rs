//! Writes the JavaScript around a module, and the types of its answers:
//! bindgen <module.wasm> <folder>

use std::env;
use std::error::Error;
use std::fs;
use std::path::Path;

use explorer::{Code, Column, Element, Kind, Origin, Role, Row, Shown, State, Table};
use ts_rs::{Config, TS};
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

/// A type that is not in this list is an error when TypeScript reads the others.
fn answers() -> String {
    let types = [
        declare::<explorer::Path>(),
        declare::<Shown>(),
        declare::<State>(),
        declare::<Element>(),
        declare::<Role>(),
        declare::<Table>(),
        declare::<Column>(),
        declare::<Row>(),
        declare::<Code>(),
        declare::<Origin>(),
        declare::<Kind>(),
    ];
    types.concat()
}

fn declare<T: TS>() -> String {
    let config = Config::new().with_large_int("number");
    let docs = T::docs().unwrap_or_default();
    format!("{docs}export {}\n", T::decl(&config))
}
