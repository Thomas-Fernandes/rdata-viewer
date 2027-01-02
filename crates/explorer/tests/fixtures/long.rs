//! Long vectors that a screen starts with are kept while the file is read. The
//! others stay in the file until somebody looks at them.

use std::cell::Cell;
use std::io::Cursor;
use std::rc::Rc;

use explorer::{Code, Error, Explorer, Filter, Origin, Path, Row, State, Test, View};

use crate::support::{content, in_time, with_limits};
use crate::written::{
    self, doubles, expression, factor, frame, integers, list, logicals, strings, with,
};
use crate::{FILE, sorted};

const ROWS: u64 = 30_000;

/// Numbers, strings, and a factor whose levels are also many.
fn columns() -> [String; 3] {
    let count = ROWS as i32;
    // The last one is the only one that needs decimals.
    let numbers = (0..count).map(|i| if i + 1 < count { i.into() } else { 0.125 });
    let attributes = [
        ("levels", strings((0..count).map(|i| format!("level{i}")))),
        ("class", strings(["factor"])),
    ];
    [
        doubles(numbers),
        strings((0..count).map(|i| format!("name{i}"))),
        with(&integers((0..count).map(|i| count - i)), attributes),
    ]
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
fn the_file_is_read_once() {
    let (explorer, count) = open(written::file(&frame(ROWS as i32, columns())));
    let path = Path::default();
    explorer.columns(&path, 0..3).expect("headers");
    let rows = |rows, columns| explorer.rows(&path, rows, columns, &FILE).expect("rows");
    let first = rows(0..2, 0..2);
    assert_eq!(texts(&first[0]), ["1", "0.000", "name0"]);
    let last = rows(ROWS - 1..ROWS + 10, 0..2);
    assert_eq!(last.len(), 1);
    assert_eq!(texts(&last[0]), ["30000", "0.125", "name29999"]);
    assert_eq!(texts(&rows(7..8, 2..9)[0]), ["8", "level29992"]);
    assert_eq!(count.get(), 1);

    let (explorer, count) = open(written::file(&numbers()));
    let rows = explorer.rows(&path, 5..6, 0..1, &FILE).expect("rows");
    assert_eq!((texts(&rows[0]), count.get()), (vec!["[6]", "5"], 1));

    let lists = list(vec!["254\n".into(); ROWS as usize]);
    let (explorer, count) = open(written::file(&frame(ROWS as i32, [lists, numbers()])));
    let rows = explorer.rows(&path, 5..6, 0..2, &FILE).expect("rows");
    assert_eq!((texts(&rows[0]), count.get()), (vec!["6", "NULL", "5"], 1));
}

#[test]
fn a_sort_reads_the_file_once() {
    let (explorer, count) = open(written::file(&list([frame(ROWS as i32, columns())])));
    let path = "0".parse().expect("a path");
    let last = sorted(2, true);
    let arranged = explorer.arrange(&path, &last, Some(0));
    assert_eq!(arranged.expect("an arrangement").position, Some(0));
    let rows = explorer.rows(&path, 0..1, 2..3, &sorted(2, false));
    let rows = rows.expect("rows");
    assert_eq!((rows[0].row, texts(&rows[0])[1]), (ROWS - 1, "level0"));
    assert_eq!(count.get(), 1);
}

#[test]
fn long_texts_that_differ_at_their_end_are_sorted() {
    let start = "x".repeat(4_000_000);
    let texts = ["b", "", "c", "a", "b"].map(|end| format!("{start}{end}"));
    let (explorer, _) = open(written::file(&list([strings(texts)])));
    let path = "0".parse().expect("a path");
    in_time(|| {
        let rows = explorer.rows(&path, 0..5, 0..0, &sorted(0, true));
        let rows = rows.expect("rows");
        assert!(rows.iter().map(|x| x.row).eq([2, 0, 4, 3, 1]));
    });
}

/// The numbers of the first one would take gigabytes.
#[test]
fn missing_versions_are_found_without_their_numbers() {
    let versions = [
        written::sequence(1_000_000_000),
        integers([1]),
        integers([]),
    ];
    let class = ("class", strings(["numeric_version"]));
    let (explorer, _) = open(written::file(&with(&list(versions), [class])));
    let values = explorer.values(&Path::default(), 0, "").expect("values");
    assert_eq!((values.known, values.missing), (2, 1));
}

/// They would take gigabytes, and this file has 200 bytes.
#[test]
fn too_many_rows_are_not_sorted_nor_filtered() {
    let (explorer, count) = open(written::file(&list([written::sequence(100_000_001)])));
    let path = "0".parse().expect("a path");
    let arranged = explorer.arrange(&path, &sorted(0, true), None);
    assert!(matches!(arranged, Err(Error::TooLarge)));
    assert!(matches!(
        explorer.values(&path, 0, ""),
        Err(Error::TooLarge)
    ));
    assert_eq!(count.get(), 1, "the numbers are not read");
}

#[test]
fn a_window_in_a_list_reads_the_file_once() {
    let (explorer, count) = open(written::file(&list([numbers()])));
    let path = "0".parse().expect("a path");
    for row in [0, ROWS - 1] {
        let rows = explorer
            .rows(&path, row..row + 1, 0..1, &FILE)
            .expect("rows");
        assert_eq!(texts(&rows[0])[1], row.to_string());
        assert_eq!(count.get(), 2, "once to open, once for the vector");
    }
}

#[test]
fn what_a_class_needs_is_read_together() {
    let rows = ROWS as i32;
    let values = || doubles((0..rows).map(f64::from));
    let labels = with(
        &values(),
        [("names", strings((0..rows).map(|i| format!("label{i}"))))],
    );
    let class = strings(["haven_labelled"]);
    let labelled = with(&values(), [("labels", labels), ("class", class)]);
    let (explorer, count) = open(written::file(&list([labelled.clone()])));
    let path = "0".parse().expect("a path");
    let window = explorer.rows(&path, 1..2, 0..1, &FILE).expect("rows");
    assert_eq!(texts(&window[0]), ["[2]", "1 [label1]"]);
    assert_eq!(count.get(), 2, "once to open, once for the window");
    let fields = ["sec", "min", "hour", "mday", "mon", "year"];
    let times = with(
        &list(fields.map(|_| values())),
        [("names", strings(fields)), ("class", strings(["POSIXlt"]))],
    );
    let (explorer, count) = open(written::file(&frame(rows, [labelled, times])));
    let rows = explorer
        .rows(&Path::default(), 1..2, 0..2, &FILE)
        .expect("rows");
    assert_eq!(texts(&rows[0]), ["2", "1 [label1]", "1901-02-01 01:01:01"]);
    assert_eq!(count.get(), 1);
}

#[test]
fn the_tree_does_not_read_long_vectors() {
    let (explorer, count) = open(written::file(&list(columns())));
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
    let cell = &explorer.rows(&path, 0..1, 0..1, &FILE).expect("a row")[0].cells[0];
    assert_eq!((cell.text.len(), cell.state), (1000, State::Cut));
    let whole = explorer.cell(&path, 0, 0, &FILE).expect("a cell");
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
    let rows = explorer.rows(&path, 0..50, 1..2, &FILE).expect("rows");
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
    let rows = explorer
        .rows(&Path::default(), 0..1, 0..2, &FILE)
        .expect("a row");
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
        let rows = explorer.rows(&Path::default(), 0..10_000, 0..1, &FILE);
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
fn many_attributes_are_looked_at_once() {
    let names: Vec<String> = (0..100_000).map(|i| format!("x{i}")).collect();
    let attributes = names.iter().map(|name| (name.as_str(), integers([1])));
    let vector = with(&integers([1]), attributes);
    let (explorer, _) = open(written::file(&vector));
    in_time(|| assert_eq!(explorer.objects().expect("one")[0].children, 0));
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
    let rows = explorer.rows(&path, 0..4, 0..1, &FILE).expect("rows");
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
    assert_eq!(
        explorer.cell(&path, 0, 0, &FILE).expect("a cell").text,
        long
    );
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
    let rows = explorer
        .rows(&Path::default(), 0..6, 0..1, &FILE)
        .expect("rows");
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
fn a_cell_that_holds_a_list_is_exact_to_its_end() {
    let words: Vec<String> = (0..500).map(|i| format!("word{i}")).collect();
    let paragraphs = ["x".repeat(3000), "y\n".repeat(600)];
    let levels = [("levels", strings(&words)), ("class", strings(["factor"]))];
    let name = "z".repeat(1500);
    let cells = list([
        list([format!("1\n262153\n1500\n{name}\n")]),
        strings(&words),
        list([strings(&words), integers([1])]),
        with(&integers(1..=500), levels),
        strings(&paragraphs),
        list([strings(&paragraphs), expression([strings(&words)])]),
    ]);
    let (explorer, _) = open(written::file(&frame(6, [cells])));
    let words = words.join(", ");
    let paragraphs = paragraphs.join(", ").replace('\n', "\\n");
    let expected = [
        name,
        words.clone(),
        format!("{words}, 1"),
        words.clone(),
        paragraphs.clone(),
        format!("{paragraphs}, {words}"),
    ];
    let rows = explorer
        .rows(&Path::default(), 0..6, 0..1, &FILE)
        .expect("rows");
    for (i, expected) in (0..).zip(expected) {
        let exact = explorer
            .cell(&Path::default(), i, 0, &FILE)
            .expect("a cell");
        assert_eq!((exact.text, exact.state), (expected, State::Value), "{i}");
        let shown = &rows[i as usize].cells[0];
        assert_eq!((shown.text.len(), shown.state), (1000, State::Cut), "{i}");
    }
}

#[test]
fn a_cell_that_holds_a_list_does_not_take_all_the_memory() {
    with_limits(
        "long::a_cell_that_holds_a_list_does_not_take_all_the_memory",
        || {
            let level = strings(["x".repeat(1 << 20)]);
            let levels = [("levels", level), ("class", strings(["factor"]))];
            let factor = with(&integers(vec![1; 9_000]), levels);
            let cells = list([list([factor.clone()]), factor]);
            let (explorer, _) = open(written::file(&frame(2, [cells])));
            for row in 0..2 {
                let exact = explorer
                    .cell(&Path::default(), row, 0, &FILE)
                    .expect("a cell");
                assert_eq!((exact.text.len(), exact.state), (1 << 20, State::Cut));
            }
        },
    );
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
    let cell = explorer.rows(&path, 0..1, 0..1, &FILE).expect("a row")[0].cells[0].clone();
    for shown in [preview, cell] {
        assert_eq!((shown.text, shown.state), (text.clone(), State::Cut));
    }
}

/// The texts of a list and their counts, and how many there are.
fn listed(object: &str) -> (u64, Vec<(String, u64)>) {
    let (explorer, _) = open(written::file(object));
    let values = explorer.values(&Path::default(), 0, "").expect("values");
    let list = values.list.expect("a list");
    let values = list.values.into_iter();
    let values = values.map(|x| (x.text.expect("a text"), x.count));
    (list.total, values.collect())
}

#[test]
fn a_list_has_the_most_frequent_values() {
    let value = |text: &str, count| (text.to_owned(), count);
    let (total, values) = listed(&strings((0..3000).map(|i| (i % 1500 % 1400).to_string())));
    assert_eq!((total, values.len()), (1400, 1000));
    assert_eq!(values[..2], [value("0", 4), value("1", 4)]);
    assert_eq!(values[99..101], [value("99", 4), value("100", 2)]);

    // The last levels come twice, and levels stay in their order.
    let codes = (1..=1500).chain(1400..=1500);
    let (total, values) = listed(&factor(codes, strings((1..=1500).map(|i| i.to_string()))));
    assert_eq!((total, values.len()), (1500, 1000));
    assert_eq!(
        values[898..901],
        [value("899", 1), value("1400", 2), value("1401", 2)]
    );

    // Of texts of 4 MB, two have room. Others still come after.
    let long = ["a", "b", "c", "dd"].map(|x| x.repeat(if x == "dd" { 1 } else { 4_000_000 }));
    for object in [strings(&long), factor([1, 2, 3, 4], strings(&long))] {
        let (total, values) = listed(&object);
        assert_eq!((total, values.len()), (4, 3));
        assert_eq!(values[2], value("dd", 1));
    }
}

const MB: usize = 1 << 20;

/// Takes all the memory of a test that has limits, but for some megabytes.
fn take_memory(but: usize) -> Vec<Vec<u8>> {
    let mut taken = Vec::new();
    for size in [1024 * MB, 64 * MB, MB] {
        loop {
            let mut block = Vec::new();
            if block.try_reserve_exact(size).is_err() {
                break;
            }
            taken.push(block);
        }
    }
    taken.truncate(taken.len() - but);
    taken
}

fn keeping(column: u64, test: Option<Test>) -> View {
    let filters = vec![Filter {
        column,
        test,
        keeps_values: true,
        keeps_missing: false,
    }];
    View { filters, ..FILE }
}

#[test]
fn without_room_for_a_list_there_are_counts() {
    with_limits("long::without_room_for_a_list_there_are_counts", || {
        let texts = (0..1_000_000).map(|i| (i % 1000).to_string());
        let (explorer, _) = open(written::file(&strings(texts)));
        let path = Path::default();
        explorer.rows(&path, 0..1, 0..1, &FILE).expect("rows");
        let taken = take_memory(8);
        let values = explorer.values(&path, 0, "").expect("values");
        let text = "999".into();
        let found = explorer.arrange(&path, &keeping(0, Some(Test::Contains { text })), None);
        drop(taken);
        assert_eq!((values.known, values.list), (1_000_000, None));
        assert!(values.is_too_large);
        assert_eq!(found.expect("an arrangement").rows, 1000);
        let values = explorer.values(&path, 0, "").expect("values");
        assert!(values.list.is_some() && !values.is_too_large);
    });
}

#[test]
fn a_long_level_or_label_does_not_stop_the_program() {
    with_limits(
        "long::a_long_level_or_label_does_not_stop_the_program",
        || {
            let long = "x".repeat(9 * MB);
            let labels = with(&integers([1]), [("names", strings([&long]))]);
            let class = ("class", strings(["haven_labelled"]));
            let columns = [
                factor([1, 1], strings([&long])),
                with(&integers([1, 1]), [("labels", labels), class]),
            ];
            let (explorer, _) = open(written::file(&list([
                frame(2, columns),
                written::sequence(5_000_000),
            ])));
            let [table, other] = ["0", "1"].map(|path| path.parse::<Path>().expect("a path"));
            let values = |column| explorer.values(&table, column, "").expect("values");
            let is_other = Test::OneOf {
                values: vec![Some("y".into())],
                is_excluded: true,
            };
            let taken = take_memory(5);
            let found = explorer.arrange(&table, &keeping(0, Some(is_other)), None);
            let all = [0, 1].map(values);
            drop(taken);
            assert_eq!(found.expect("an arrangement").rows, 2);
            assert!(all.iter().all(|x| x.known == 2 && x.is_too_large));

            // The rows of another view give their memory.
            let all = explorer.arrange(&other, &keeping(0, None), None);
            assert_eq!(all.expect("an arrangement").rows, 5_000_000);
            let taken = take_memory(2);
            let values = values(0);
            drop(taken);
            assert!(!values.is_too_large);
        },
    );
}
