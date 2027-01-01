//! Long vectors stay in the file until somebody looks at them.

use std::cell::Cell;
use std::io::Cursor;
use std::rc::Rc;

use explorer::{Code, Explorer, Origin, Path, Row, State};

use crate::support::{content, in_time};
use crate::written::{self, doubles, frame, integers, list, logicals, strings, with};

const ROWS: u64 = 30_000;

/// A data frame: numbers, strings, and a factor whose levels are also many.
fn file() -> Vec<u8> {
    let count = ROWS as i32;
    // The last one is the only one that needs decimals.
    let numbers = (0..count).map(|i| if i + 1 < count { i.into() } else { 0.125 });
    let attributes = [
        ("levels", strings((0..count).map(|i| format!("level{i}")))),
        ("class", strings(["factor"])),
    ];
    let columns = [
        doubles(numbers),
        strings((0..count).map(|i| format!("name{i}"))),
        with(&integers((0..count).map(|i| count - i)), attributes),
    ];
    written::file(&frame(count, columns))
}

fn open(file: Vec<u8>) -> (Explorer, Rc<Cell<u32>>) {
    let content: Rc<[u8]> = file.into();
    let count = Rc::new(Cell::new(0));
    let counted = Rc::clone(&count);
    let open = move || {
        counted.set(counted.get() + 1);
        Ok(Box::new(Cursor::new(Rc::clone(&content))) as Box<_>)
    };
    let explorer = Explorer::open(Box::new(open), "UTC").expect("a valid file");
    (explorer, count)
}

fn texts(row: &Row) -> Vec<&str> {
    let cells = row.cells.iter().map(|cell| cell.text.as_str());
    [row.name.text.as_str()].into_iter().chain(cells).collect()
}

#[test]
fn a_window_reads_the_file_once() {
    let (explorer, count) = open(file());
    let path = Path::default();
    explorer.columns(&path, 0..3).expect("headers");
    let rows = |rows, columns| explorer.rows(&path, rows, columns).expect("rows");
    let first = rows(0..2, 0..2);
    assert_eq!(texts(&first[0]), ["1", "0.000", "name0"]);
    assert_eq!(count.get(), 2, "once to open, once for two columns");
    let last = rows(ROWS - 1..ROWS + 10, 0..2);
    assert_eq!(last.len(), 1);
    assert_eq!(texts(&last[0]), ["30000", "0.125", "name29999"]);
    assert_eq!(count.get(), 2, "the columns were kept");
    assert_eq!(texts(&rows(7..8, 2..9)[0]), ["8", "level29992"]);
    assert_eq!(count.get(), 3, "a factor comes with its levels");
}

#[test]
fn what_a_class_needs_is_read_together() {
    let count = ROWS as i32;
    let values = || doubles((0..count).map(f64::from));
    let labels = with(
        &values(),
        [("names", strings((0..count).map(|i| format!("label{i}"))))],
    );
    let class = strings(["haven_labelled"]);
    let labelled = with(&values(), [("labels", labels), ("class", class)]);
    let fields = ["sec", "min", "hour", "mday", "mon", "year"];
    let times = with(
        &list(fields.map(|_| values())),
        [("names", strings(fields)), ("class", strings(["POSIXlt"]))],
    );
    let (explorer, count) = open(written::file(&frame(count, [labelled, times])));
    let path = Path::default();
    let rows = explorer.rows(&path, 1..2, 0..2).expect("rows");
    assert_eq!(texts(&rows[0]), ["2", "1 [label1]", "1901-02-01 01:01:01"]);
    assert_eq!(count.get(), 2, "once to open, once for the window");
}

/// The place of an object in memory says which values are its own.
#[test]
fn values_are_still_there_after_a_move() {
    let (explorer, count) = open(written::file(&numbers()));
    let rows = |explorer: &Explorer| explorer.rows(&Path::default(), 5..6, 0..1);
    rows(&explorer).expect("rows");
    let moved = Box::new(explorer);
    assert_eq!(texts(&rows(&moved).expect("rows")[0]), ["[6]", "5"]);
    assert_eq!(count.get(), 2);
}

#[test]
fn the_tree_does_not_read_long_vectors() {
    let (explorer, count) = open(file());
    let columns = explorer.children(&Path::default(), 0..10).expect("columns");
    assert_eq!(columns[0].preview.text, "0, 1, 2, 3, 4, 5, 6, 7, 8, 9");
    assert_eq!(columns[0].preview.state, State::Cut);
    assert_eq!(columns[0].length, Some(ROWS));
    assert!(columns[1].preview.text.starts_with("\"name0\", "));
    assert_eq!(columns[2].preview.text, "30000 levels");
    assert_eq!(count.get(), 1);
}

#[test]
fn long_strings_are_cut() {
    let string = "x".repeat(5000);
    let (explorer, _) = open(written::file(&strings([&string])));
    let path = Path::default();
    let cell = &explorer.rows(&path, 0..1, 0..1).expect("a row")[0].cells[0];
    assert_eq!((cell.text.len(), cell.state), (1000, State::Cut));
    let whole = explorer.cell(&path, 0, 0).expect("a cell");
    assert_eq!((whole.text, whole.state), (string, State::Value));
}

#[test]
fn the_preview_of_a_list_is_its_start() {
    let preview = |object: String| {
        let (explorer, _) = open(written::file(&object));
        explorer.objects().expect("one").remove(0).preview
    };
    let numbers = |count| list((0..count).map(|i| integers([i])));
    let start = "0, 1, 2, 3, 4, 5, 6, 7, 8, 9";
    for (object, text, state) in [
        (numbers(10), start, State::Value),
        (numbers(11), start, State::Cut),
        (
            list([integers(0..3000), integers(0..3000)]),
            start,
            State::Cut,
        ),
        (list([self::numbers()]), start, State::Cut),
        (
            (0..12).fold(list([]), |x, _| list([x])),
            "NULL",
            State::Value,
        ),
        (list([integers([]), list([])]), "", State::Value),
        (numbers(20_000), "list,20000", State::Cut),
        (
            list([logicals([1]), integers(1..13), strings(["a"])]),
            "TRUE, 1, 2, 3, 4, 5, 6, 7, 8, 9",
            State::Cut,
        ),
        (list([integers(0..12), doubles([0.5])]), start, State::Cut),
    ] {
        let preview = preview(object);
        assert_eq!((preview.text.as_str(), preview.state), (text, state));
    }
}

/// Of what the same list would be in a cell.
#[test]
fn previews_are_the_start_of_cells() {
    let (explorer, _) = open(content("files/r-4.6/shown-list-cells.rds"));
    let path = Path::default();
    let rows = explorer.rows(&path, 0..50, 1..2).expect("rows");
    let cells = explorer.children(&"1".parse().expect("a path"), 0..50);
    let mut count = 0;
    for (row, element) in rows.iter().zip(cells.expect("cells")) {
        if element.class != ["list"] || element.children == 0 {
            continue;
        }
        let (cell, preview) = (&row.cells[0], element.preview);
        assert!(cell.text.starts_with(&preview.text), "{preview:?} {cell:?}");
        assert_eq!(cell.text == preview.text, preview.state == State::Value);
        count += 1;
    }
    assert!(count > 10, "only {count} lists");
}

#[test]
fn previews_use_what_is_already_read() {
    let many = |count| (0..count).map(|i| format!("x{i}"));
    let labels = with(
        &doubles((0..12).map(f64::from)),
        [("names", strings(many(12)))],
    );
    let class = ("class", strings(["haven_labelled"]));
    let labelled = with(&doubles([11.0]), [("labels", labels), class]);
    let levels = ("levels", strings(many(ROWS)));
    let factor = with(&integers([1]), [levels, ("class", strings(["factor"]))]);
    let (explorer, count) = open(written::file(&list([labelled, list([factor])])));
    let previews = explorer.children(&Path::default(), 0..2).expect("two");
    assert_eq!(previews[0].preview.text, "11 [x11]");
    assert_eq!(previews[1].preview.text, "list,1");
    assert_eq!(count.get(), 1);
}

#[test]
fn columns_of_a_long_matrix_have_their_own_decimals() {
    let rows = 10_001;
    let numbers = (0..2 * rows).map(|i| if i < rows { 1.0 } else { 0.5 });
    let matrix = with(&doubles(numbers), [("dim", integers([rows, 2]))]);
    let (explorer, _) = open(written::file(&matrix));
    let rows = explorer.rows(&Path::default(), 0..1, 0..2).expect("a row");
    assert_eq!(texts(&rows[0]), ["[1,]", "1", "0.5"]);
}

#[test]
fn many_labels_are_found_quickly() {
    let count = 200_000;
    let many = || (0..count).map(|i| format!("x{i}"));
    let labels = with(&strings(many()), [("names", strings(many()))]);
    let values = (0..10_000).map(|i| format!("x{}", count - 1 - i));
    let class = ("class", strings(["haven_labelled"]));
    let labelled = with(&strings(values), [("labels", labels), class]);
    let (explorer, _) = open(written::file(&labelled));
    in_time(|| {
        let rows = explorer.rows(&Path::default(), 0..10_000, 0..1);
        let rows = rows.expect("rows");
        assert_eq!(texts(&rows[0]), ["[1]", "x199999 [x199999]"]);
    });
}

#[test]
fn the_variables_of_an_environment_are_sorted_once() {
    let names = (0..20_000).map(|i| format!("x{i}"));
    let (environment, again) = written::environment(names);
    let objects = std::iter::once(environment).chain(vec![again; 9999]);
    let (explorer, _) = open(written::file(&list(objects)));
    in_time(|| {
        let all = explorer.children(&Path::default(), 0..10_000).expect("all");
        assert!(
            all.iter()
                .all(|x| x.preview.text.starts_with("x0, x1, x10, "))
        );
    });
}

#[test]
fn what_is_cut_says_so_everywhere() {
    let long = "x".repeat(1500);
    let levels = [("levels", strings([&long])), ("class", strings(["factor"]))];
    let factor = with(&integers([1]), levels);
    let several = strings(["x".repeat(600), "x".repeat(600)]);
    let cells = list([
        strings([&long]),
        list([strings([&long])]),
        factor.clone(),
        several,
    ]);
    let (explorer, _) = open(written::file(&frame(4, [cells])));
    let path = Path::default();
    let rows = explorer.rows(&path, 0..4, 0..1).expect("rows");
    for (row, element) in rows
        .iter()
        .zip(explorer.children(&path, 0..4).expect("one"))
    {
        assert_eq!(
            (row.cells[0].text.len(), row.cells[0].state),
            (1000, State::Cut)
        );
        assert_eq!(element.preview.state, State::Cut);
    }
    let (explorer, _) = open(written::file(&factor));
    assert_eq!(
        explorer.objects().expect("one")[0].preview.state,
        State::Cut
    );
    assert_eq!(explorer.cell(&path, 0, 0).expect("a cell").text, long);
}

/// Whole numbers, from 0.
fn numbers() -> String {
    integers(0..ROWS as i32)
}

/// R would write everything.
#[test]
fn cells_that_hold_long_vectors_are_summed_up() {
    let several = list((0..4).map(|_| integers(0..3000)));
    let many = |x: String| list(vec![x; 20_000]);
    let cells = list([
        numbers(),
        list([numbers()]),
        several,
        many(integers([1])),
        many(list([])),
        many("254\n".into()),
    ]);
    let (explorer, count) = open(written::file(&frame(6, [cells])));
    let rows = explorer.rows(&Path::default(), 0..6, 0..1).expect("rows");
    let cells: Vec<_> = rows.iter().map(|row| &row.cells[0]).collect();
    assert_eq!(cells[0].text, "integer,30000");
    assert_eq!(cells[1].text, "list,1");
    assert_eq!(cells[2].text, "list,4");
    assert_eq!(cells[3].text, "list,20000");
    assert_eq!(cells[4].text, "list,20000");
    assert_eq!(cells[5].text, "list,20000");
    assert!(cells.iter().all(|cell| cell.state == State::Cut));
    assert_eq!(count.get(), 1);
}

#[test]
fn code_does_not_write_long_vectors() {
    let call = "6\n1\n262153\n1\nf\n2\n";
    let call = format!("{call}{}254\n", numbers());
    let (explorer, _) = open(written::file(&call));
    let path = Path::default();
    let Code { text, origin } = explorer.code(&path).expect("code");
    assert_eq!((text.as_str(), origin), ("f(<integer>)", Origin::Partial));
    let preview = explorer.objects().expect("one").remove(0).preview;
    let (explorer, _) = open(written::file(&frame(1, [list([call])])));
    let cell = explorer.rows(&path, 0..1, 0..1).expect("a row")[0].cells[0].clone();
    for shown in [preview, cell] {
        assert_eq!((shown.text, shown.state), (text.clone(), State::Cut));
    }
}
