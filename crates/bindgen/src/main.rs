//! Writes the JavaScript around a module, the types of its answers, and a module
//! for the tests that counts its instructions: bindgen <module.wasm> <folder>

use std::collections::BTreeMap;
use std::env;
use std::error::Error;
use std::fs;
use std::mem;
use std::path::Path;

use explorer::{Arrangement, Code, Column, Element, Kind, Row, Table, Values, View, WrongBounds};
use ts_rs::{Config, TS, TypeVisitor};
use walrus::ir::{
    BinaryOp, Binop, Const, GlobalGet, GlobalSet, Instr, InstrSeq, Value, VisitorMut,
    dfs_pre_order_mut,
};
use walrus::{ConstExpr, GlobalId, InstrLocId, Module, ValType};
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
    let folder = Path::new(&folder);
    fs::write(folder.join("answers.ts"), answers())?;
    let mut module = Module::from_file(folder.join("wasm_bg.wasm"))?;
    count_instructions(&mut module);
    module.emit_wasm_file(folder.join("counted.wasm"))?;
    Ok(())
}

/// Adds a global, `instructions`: how many have run. Each counts for one, even a copy
/// of much memory.
fn count_instructions(module: &mut Module) {
    let zero = ConstExpr::Value(Value::I64(0));
    let count = module.globals.add_local(ValType::I64, true, false, zero);
    module.exports.add("instructions", count);
    for (_, function) in module.funcs.iter_local_mut() {
        let entry = function.entry_block();
        dfs_pre_order_mut(&mut Counter(count), function, entry);
    }
}

struct Counter(GlobalId);

impl VisitorMut for Counter {
    fn start_instr_seq_mut(&mut self, block: &mut InstrSeq) {
        let global = self.0;
        let one = Value::I64(1);
        let add = [
            Instr::from(GlobalGet { global }),
            Instr::from(Const { value: one }),
            Instr::from(Binop {
                op: BinaryOp::I64Add,
            }),
            Instr::from(GlobalSet { global }),
        ];
        let add = add.map(|x| (x, InstrLocId::default()));
        let old = mem::take(&mut block.instrs);
        block.instrs = old
            .into_iter()
            .flat_map(|x| add.clone().into_iter().chain([x]))
            .collect();
    }
}

/// What the module reads and answers, and all that these types hold.
fn answers() -> String {
    let mut types = Types::default();
    types.visit::<Element>();
    types.visit::<Table>();
    types.visit::<Column>();
    types.visit::<View>();
    types.visit::<Arrangement>();
    types.visit::<WrongBounds>();
    types.visit::<Values>();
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
