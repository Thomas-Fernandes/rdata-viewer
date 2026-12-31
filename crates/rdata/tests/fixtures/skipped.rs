//! Finds the vectors that the reader left out.

use std::collections::HashSet;

use rdata::{Document, RObject, Skipped, Value};

pub fn skipped(document: &Document) -> Vec<&Skipped> {
    let mut search = Search::default();
    search.object(&document.root);
    for environment in &document.environments {
        search.object(&environment.enclosure);
        search.object(&environment.frame);
        search.object(&environment.hashtab);
        search.object(&environment.attributes);
    }
    search.found
}

#[derive(Default)]
struct Search<'a> {
    found: Vec<&'a Skipped>,
    /// Compiled code can hold the same object many times.
    seen: HashSet<*const RObject>,
}

impl<'a> Search<'a> {
    fn object(&mut self, object: &'a RObject) {
        if !self.seen.insert(object) {
            return;
        }
        for (_, value) in &object.attributes {
            self.object(value);
        }
        match &object.value {
            Value::Skipped(vector) => self.found.push(vector),
            Value::List(x) | Value::Expression(x) => x.iter().for_each(|x| self.object(x)),
            Value::Bytecode(x) => x.iter().for_each(|x| self.object(x)),
            Value::Pairlist { items, .. } => items.iter().for_each(|x| self.object(&x.value)),
            Value::Closure {
                environment,
                formals,
                body,
            } => [environment, formals, body]
                .iter()
                .for_each(|x| self.object(x)),
            Value::Promise {
                environment,
                value,
                code,
            } => {
                self.object(value);
                self.object(code);
                environment.iter().for_each(|x| self.object(x));
            }
            _ => {}
        }
    }
}
