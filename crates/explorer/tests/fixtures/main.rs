//! Opens the files of fixtures/ like a screen does.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

mod compare;
#[path = "../../../rdata/tests/fixtures/damage.rs"]
mod damage;
mod filters;
mod long;
mod screen;
#[path = "../../../rdata/tests/fixtures/support.rs"]
mod support;
mod written;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::Cursor;
use std::rc::Rc;

use explorer::{Explorer, Filter, Path, Sort, Test, View};
use serde_json::Value as Json;
use support::{cases, content, in_time, json, with_limits};

/// What is not shown like R shows it: the JSON of texts/, and why.
const ACCEPTED: [(&str, &str); 6] = [
    (
        "altrep-strings-from-doubles-doubtful",
        "R rounds these numbers badly",
    ),
    ("names-cp1251-session-v3", CHARSET),
    ("names-gbk-session-v3", CHARSET),
    (
        "shown-date-times-unknown-zone",
        "R writes the unknown name next to a time in UTC",
    ),
    ("strings-cp1251-session-v3", CHARSET),
    ("strings-gbk-session-v3", CHARSET),
];
const CHARSET: &str = "the bytes are shown, in an encoding that we cannot read";

/// The rows as they are in the file.
const FILE: View = View {
    sort: None,
    filters: Vec::new(),
};

fn sorted(column: u64, is_down: bool) -> View {
    let sort = Some(Sort { column, is_down });
    View { sort, ..FILE }
}

/// The missing values of a column.
fn filtered(column: u64) -> View {
    let filters = vec![Filter {
        column,
        test: None,
        keeps_values: false,
        keeps_missing: true,
    }];
    View { filters, ..FILE }
}

fn open(content: Vec<u8>, zone: &str) -> explorer::Result<Explorer> {
    let content: Rc<[u8]> = content.into();
    let open = move || Ok(Box::new(Cursor::new(Rc::clone(&content))) as Box<_>);
    Explorer::open(Box::new(open), zone)
}

#[test]
fn files_are_shown_like_r_shows_them() {
    let cases = cases("files");
    let expected = |case: &Json| {
        let path = case["expected"].as_str().expect("a path");
        path.replace("expected/", "texts/")
    };
    let mut texts: HashMap<String, Json> = HashMap::new();
    let mut errors = BTreeMap::new();
    let mut accepted = BTreeSet::new();
    for (file, case) in &cases {
        let expected = expected(case);
        let texts = texts
            .entry(expected.clone())
            .or_insert_with(|| json(&expected));
        let explorer = open(content(file), "UTC").expect("a valid file");
        for difference in compare::compare(&explorer, texts) {
            let name = expected.trim_start_matches("texts/");
            let name = name.trim_end_matches(".json");
            if ACCEPTED.iter().any(|(accepted, _)| *accepted == name) {
                accepted.insert(name.to_owned());
                continue;
            }
            let error = format!("{name}{}: {}", difference.place, difference.what);
            errors.entry(error).or_insert(file);
        }
    }
    let errors = errors.iter().map(|(x, file)| format!("{x} ({file})"));
    let errors: Vec<String> = errors.collect();
    assert!(errors.is_empty(), "{}", errors.join("\n"));
    assert_eq!(accepted.len(), ACCEPTED.len(), "only {accepted:?} differ");
}

/// The others are not described, and some columns are in matrices or data frames.
#[test]
fn a_column_is_the_same_alone() {
    let mut count = 0;
    for (file, _) in cases("files") {
        let explorer = open(content(&file), "UTC").expect("a valid file");
        for path in explorer.objects().expect("objects").iter().map(|x| &x.path) {
            let Ok(table) = explorer.table(path) else {
                continue;
            };
            let columns = 0..table.columns.min(20);
            let headers = explorer.columns(path, columns.clone()).expect("headers");
            let rows = explorer
                .rows(path, 0..5, columns.clone(), &FILE)
                .expect("rows");
            for (header, j) in headers.into_iter().zip(columns) {
                let alone = explorer.columns(path, j..j + 1).expect("a header");
                assert_eq!(alone, [header], "{file}, column {j}");
                let alone = explorer.rows(path, 0..5, j..j + 1, &FILE).expect("rows");
                let alone: Vec<_> = alone.iter().flat_map(|row| &row.cells).collect();
                let cells: Vec<_> = rows.iter().map(|row| &row.cells[j as usize]).collect();
                assert_eq!(alone, cells, "{file}, column {j}");
                count += 1;
            }
        }
    }
    assert!(count > 900, "only {count} columns");
}

#[test]
fn hostile_files_do_not_crash() {
    with_limits("hostile_files_do_not_crash", || {
        for (file, _) in cases("hostile") {
            println!("{file}");
            in_time(|| look_everywhere(content(&file)));
        }
    });
}

#[test]
fn damaged_files_do_not_crash() {
    with_limits("damaged_files_do_not_crash", || {
        for (file, _) in cases("files") {
            println!("{file}");
            for copy in damage::copies(&content(&file), 100) {
                in_time(|| look_everywhere(copy));
            }
        }
    });
}

/// Asks for a part of everything, as somebody who opens the whole tree would.
fn look_everywhere(content: Vec<u8>) {
    let Ok(explorer) = open(content, "UTC") else {
        return;
    };
    let objects = explorer.objects().unwrap_or_default();
    let mut paths: Vec<Path> = objects.into_iter().map(|x| x.path).collect();
    // Environments can contain themselves.
    for _ in 0..500 {
        let Some(path) = paths.pop() else {
            return;
        };
        drop(explorer.code(&path));
        if let Ok(table) = explorer.table(&path) {
            let (rows, columns) = (table.rows, table.columns);
            let last = columns.saturating_sub(3)..columns;
            drop(explorer.columns(&path, last.clone()));
            drop(explorer.rows(&path, 0..3, 0..3, &FILE));
            drop(explorer.rows(&path, rows.saturating_sub(3)..rows, last, &FILE));
            drop(explorer.cell(&path, rows.saturating_sub(1), 0, &FILE));
            for column in [0, columns.saturating_sub(1)] {
                drop(explorer.arrange(&path, &sorted(column, true), Some(0)));
                drop(explorer.values(&path, column, ""));
                drop(explorer.values(&path, column, "a"));
                let mut view = filtered(column);
                drop(explorer.arrange(&path, &view, Some(0)));
                for filter in &mut view.filters {
                    filter.test = Some(Test::Contains { text: "é".into() });
                }
                drop(explorer.arrange(&path, &view, Some(0)));
            }
        }
        let children = explorer.children(&path, 0..20).unwrap_or_default();
        paths.extend(children.into_iter().map(|x| x.path));
    }
}
