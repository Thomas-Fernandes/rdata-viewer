//! What the screen needs and R has no words for.

use explorer::{Error, Explorer, Origin, Path, Role, Shown, State, View};

use crate::support::content;
use crate::written::{self, doubles, expression, frame, integers, list, sequence, strings, with};
use crate::{FILE, sorted};

fn open(name: &str) -> Explorer {
    let file = format!("files/r-4.6/{name}.rds");
    crate::open(content(&file), "Europe/Paris").expect("a valid file")
}

fn path(text: &str) -> Path {
    text.parse().expect("a path")
}

#[test]
fn previews_say_what_is_there() {
    for (file, expected) in [
        (
            "character",
            r#""a", "", <NA>, "NA", "two words", "quote \" and"#,
        ),
        ("data-frame-column-types", "lgl, int, dbl, cpl, chr, "),
        ("date", "2024-02-29, <NA>, 1969-12-31"),
        ("environment-cycle", "forward, name, self"),
        ("factor", "low, "),
        ("formula", "y ~ x + log(z)"),
        ("lm", "coefficients, residuals, effects, rank"),
        ("null", "NULL"),
        ("primitives", r#".Primitive("sum"), "#),
        ("s4", "name, age, note"),
        ("symbol", "x"),
    ] {
        let objects = open(file).objects().expect("an object");
        let preview = &objects[0].preview.text;
        assert!(preview.starts_with(expected), "{file}: {preview}");
    }
    let preview = |file, element, i: usize| {
        let children = open(file)
            .children(&path(element), 0..30)
            .expect("elements");
        children[i].preview.text.clone()
    };
    assert_eq!(preview("shown-dots", "env", 0), "<...>");
    assert_eq!(preview("shown-missing-argument", "", 3), "");
    let times = "2016-12-31 23:59:60 UTC, 2016-12-31 12:00:00 UTC";
    assert_eq!(preview("shown-date-time-parts", "", 3), times);
}

#[test]
fn long_previews_are_cut() {
    for (file, state) in [
        ("lm", State::Cut),
        ("function-source", State::Cut),
        ("s4", State::Value),
    ] {
        assert_eq!(open(file).objects().expect("one")[0].preview.state, state);
    }
}

#[test]
fn headers_describe_columns() {
    let explorer = open("haven-labelled");
    let columns = explorer.columns(&Path::default(), 1..9).expect("columns");
    let label = columns[0].label.as_ref().expect("a label");
    assert_eq!(label.text, "Sex");
    assert_eq!(columns[0].path, path("1"));
    assert!(columns[0].is_number && !columns[0].is_stored);
    assert_eq!(columns.len(), 3, "the range is cut");

    let columns = open("posixct-paris").columns(&Path::default(), 0..1);
    let column = &columns.expect("columns")[0];
    assert_eq!(column.zone.as_deref(), Some("Europe/Paris"));
    assert!(!column.is_number);
}

#[test]
fn numbers_are_aligned_on_the_right() {
    let columns = open("data-frame-column-types").columns(&Path::default(), 0..20);
    let columns = columns.expect("columns");
    let numbers = columns.iter().filter(|column| column.is_number);
    let numbers: Vec<_> = numbers.map(|column| column.name.text.as_str()).collect();
    assert_eq!(numbers, ["int", "dbl", "cpl", "span"]);
    let columns = open("integer64").columns(&Path::default(), 0..1);
    assert!(columns.expect("a column")[0].is_number);
}

#[test]
fn dimensions_that_are_wrong_are_ignored() {
    let file = content("hostile/inconsistent-dim.rds");
    let objects = crate::open(file, "UTC").expect("a file").objects();
    assert_eq!(objects.expect("an object")[0].dim, None);
}

#[test]
fn unknown_classes_are_announced() {
    let columns = open("sf").columns(&Path::default(), 0..2);
    let columns = columns.expect("columns");
    assert!(!columns[0].is_stored, "strings");
    assert!(columns[1].is_stored, "shapes, of class sfc");
    let columns = open("shown-classes").columns(&Path::default(), 0..30);
    let unknown = columns
        .expect("columns")
        .into_iter()
        .filter(|x| x.is_stored);
    let unknown: Vec<String> = unknown.map(|column| column.name.text).collect();
    assert_eq!(unknown, ["unknown", "numbers"]);
}

/// A list can hold one in any cell. R forgets the classes in a list of lists.
#[test]
fn cells_of_unknown_classes_are_announced() {
    let of_class = |object: String| with(&object, [("class", strings(["hexmode"]))]);
    let objects = [
        of_class(integers([255])),
        of_class(expression([strings(["a"])])),
        of_class(integers(0..2000)),
        list([of_class(integers([255]))]),
        expression([]),
    ];
    let cells = cells(&frame(5, [list(objects)]));
    let cells: Vec<_> = cells.iter().map(|x| (x.text.as_str(), x.state)).collect();
    let expected = [
        ("255", State::Stored),
        (
            "structure(expression(\"a\"), class = \"hexmode\")",
            State::Stored,
        ),
        ("hexmode,2000", State::Cut),
        ("255", State::Value),
        ("expression()", State::Value),
    ];
    assert_eq!(cells, expected);
    let explorer = open("shown-list-cells");
    let rows = explorer
        .rows(&Path::default(), 0..50, 1..2, &FILE)
        .expect("rows");
    assert!(rows.iter().all(|row| row.cells[0].state == State::Value));
}

#[test]
fn the_sides_of_a_matrix_can_have_a_title() {
    let table = open("matrix-dimnames").table(&Path::default());
    let table = table.expect("a table");
    assert_eq!(table.row_title.expect("a title").text, "row");
    assert_eq!(table.column_title.expect("a title").text, "col");
}

#[test]
fn missing_values_are_not_texts() {
    let states = |file, element| {
        let rows = open(file).rows(&path(element), 0..9, 0..1, &FILE);
        let states = rows
            .expect("rows")
            .into_iter()
            .map(|row| row.cells[0].state);
        states.collect::<Vec<_>>()
    };
    let (value, missing) = (State::Value, State::Missing);
    assert_eq!(states("difftime", "0"), [value, missing]);
    assert_eq!(
        states("character", "")[2..4],
        [missing, value],
        "NA and \"NA\""
    );
    assert_eq!(states("shown-numbers", "9"), [missing, value], "NA and NaN");
    assert_eq!(
        states("strings-cp1251-session-v3", "")[0],
        State::Unreadable
    );
}

/// The cells of the first column of a file written by hand.
fn cells(object: &str) -> Vec<Shown> {
    let explorer = crate::open(written::file(object), "UTC").expect("a file");
    let rows = explorer
        .rows(&Path::default(), 0..9, 0..1, &FILE)
        .expect("rows");
    rows.into_iter()
        .map(|mut row| row.cells.remove(0))
        .collect()
}

/// R stops with an error on all of these, or shows something else.
#[test]
fn what_cannot_be_shown_says_why() {
    let class = |class| ("class", strings([class]));
    let expect = |object: &str, texts: &[&str]| {
        let cells = cells(object);
        let found: Vec<&str> = cells.iter().map(|cell| cell.text.as_str()).collect();
        assert_eq!(found, texts);
        assert!(
            cells.iter().all(|cell| cell.state == State::Unreadable),
            "{texts:?}"
        );
    };
    let month = with(&doubles([2024.97]), [class("yearmon")]);
    expect(&month, &["2024.97 has no month"]);
    let levels = ("levels", strings(["a"]));
    let factor = with(&integers([2, 0]), [levels, class("factor")]);
    expect(&factor, &["2 has no level", "0 has no level"]);
    let of_doubles = with(
        &doubles([1.0]),
        [("levels", strings(["a"])), class("factor")],
    );
    expect(&of_doubles, &["malformed factor"]);
    let malformed = with(
        &integers([1]),
        [("levels", integers([10])), class("factor")],
    );
    expect(&malformed, &["malformed factor"]);
    expect(
        &with(&integers([1]), [class("factor")]),
        &["malformed factor"],
    );
    expect(&frame(1, [list([malformed])]), &["malformed factor"]);
    let fields = ["sec", "min", "hour", "mday", "mon", "year"];
    let values = [3e9, 0.0, 0.0, 1.0, 0.0, 70.0].map(|x| doubles([x]));
    let time = with(
        &list(values),
        [("names", strings(fields)), class("POSIXlt")],
    );
    expect(&time, &["3000000000 seconds"]);
    let code = expression([strings(["a"]), strings(["b"])]);
    expect(&frame(2, [code]), &["<expression>", "<expression>"]);
    // An S4 object: a matrix of the package Matrix.
    let matrix = with("65561\n", [("Dim", integers([2, 1])), class("dgCMatrix")]);
    expect(&frame(2, [matrix]), &["<dgCMatrix>", "<dgCMatrix>"]);
}

#[test]
fn unreadable_text_in_a_list_says_so() {
    let bytes = strings(["a"]).replace("262153\n1\na", "8201\n1\n\\351");
    let cell = &cells(&frame(1, [list([bytes])]))[0];
    assert_eq!(
        (cell.text.as_str(), cell.state),
        ("\\\\xe9", State::Unreadable)
    );
}

/// Labels are found whatever the encoding, and can be unreadable too.
#[test]
fn labels_are_texts_like_the_others() {
    let latin1 = |text: &str| text.replace("262153\n1\na", "16393\n1\n\\351");
    let utf8 = |text: &str| text.replace("262153\n1\na", "32777\n2\n\\303\\251");
    let bytes = |text: &str| text.replace("262153\n1\na", "8201\n1\n\\351");
    let labelled = |value: String, label: String, name: String| {
        let labels = with(&label, [("names", name)]);
        let class = ("class", strings(["haven_labelled"]));
        cells(&with(&value, [("labels", labels), class])).remove(0)
    };
    let a = || strings(["a"]);
    let found = labelled(latin1(&a()), utf8(&a()), strings(["x"]));
    assert_eq!(found, Shown::value("é [x]"));
    let found = labelled(a(), a(), bytes(&a()));
    assert_eq!(found, Shown::unreadable("a [\\\\xe9]"));
    let written = a().replace("262153\n1\na", "262153\n5\n\\\\\\\\xe9");
    let found = labelled(bytes(&a()), written, strings(["x"]));
    assert_eq!(found, Shown::unreadable("\\\\xe9"));
}

/// The first one counts.
#[test]
fn labels_of_numbers_are_those_that_are_equal() {
    let names = strings(["zero", "none", "one", "again"]);
    let labels = with(&doubles([0.0, f64::NAN, 1.0, 1.0]), [("names", names)]);
    let class = ("class", strings(["haven_labelled"]));
    let values = doubles([-0.0, f64::NAN, 1.0]);
    let cells = cells(&with(&values, [("labels", labels), class]));
    let texts: Vec<_> = cells.iter().map(|cell| cell.text.as_str()).collect();
    assert_eq!(texts, ["0 [zero]", "NaN [none]", "1 [one]"]);
}

/// A character can take four bytes.
#[test]
fn unreadable_strings_are_cut_after_enough_characters() {
    let text = format!(
        "32777\n4004\n{}\\377abc",
        "\\360\\237\\230\\200".repeat(1000)
    );
    let cell = &cells(&strings(["a"]).replace("262153\n1\na", &text))[0];
    assert_eq!(
        (cell.text.as_str(), cell.state),
        ("😀".repeat(1000).as_str(), State::Cut)
    );
}

#[test]
fn variables_can_have_no_value() {
    let (environment, _) = written::environment(["a", "b"].map(String::from));
    let environment = environment.replacen("a\n254\n", "a\n252\n", 1);
    let explorer = crate::open(written::file(&environment), "UTC").expect("a file");
    let variables = explorer.children(&Path::default(), 0..9).expect("two");
    let previews: Vec<_> = variables.into_iter().map(|x| x.preview).collect();
    assert_eq!(
        previews,
        [Shown::unreadable("no value"), Shown::value("NULL")]
    );
}

/// Tiny files can announce them.
#[test]
fn windows_that_are_too_large_are_errors() {
    let path = Path::default();
    let open = |object: &str| crate::open(written::file(object), "UTC").expect("a file");
    let is_refused = |result: explorer::Result<()>| matches!(result, Err(Error::TooLarge));
    let wide = open(&with(&doubles([]), [("dim", integers([0, i32::MAX]))]));
    assert_eq!(wide.table(&path).expect("a table").columns, i32::MAX as u64);
    assert!(is_refused(wide.columns(&path, 0..u64::MAX).map(drop)));
    assert!(is_refused(
        wide.rows(&path, 0..9, 0..u64::MAX, &FILE).map(drop)
    ));
    assert_eq!(wide.columns(&path, 5..9).expect("columns").len(), 4);
    // More columns than can be counted.
    let array = with(
        &doubles([]),
        [("dim", integers([0, i32::MAX, i32::MAX, i32::MAX]))],
    );
    let widest = open(&frame(0, [array]));
    assert_eq!(widest.table(&path).expect("a table").columns, u64::MAX);
    assert!(is_refused(
        widest.rows(&path, 0..1, 0..u64::MAX, &FILE).map(drop)
    ));
    let long = open(&frame(i32::MAX, []));
    assert!(is_refused(
        long.rows(&path, 0..u64::MAX, 0..9, &FILE).map(drop)
    ));
    assert!(is_refused(
        long.rows(&path, 0..100_000, 0..9, &FILE).map(drop)
    ));
    assert_eq!(
        long.rows(&path, 0..1000, 0..9, &FILE).expect("rows").len(),
        1000
    );
    let last = i32::MAX as u64 - 3..u64::MAX;
    assert_eq!(long.rows(&path, last, 0..9, &FILE).expect("rows").len(), 3);
    let many = open(&list((0..20_000).map(|_| list([]))));
    assert!(is_refused(many.children(&path, 0..u64::MAX).map(drop)));
    assert_eq!(
        many.children(&path, 19_999..u64::MAX).expect("one").len(),
        1
    );
}

/// The file is fine: only its numbers do not fit in memory.
#[test]
fn vectors_that_are_too_large_are_errors() {
    let path = Path::default();
    let explorer = crate::open(written::file(&sequence(300_000_000)), "UTC");
    let explorer = explorer.expect("a file");
    assert_eq!(explorer.table(&path).expect("a table").rows, 300_000_000);
    let rows = explorer.rows(&path, 0..3, 0..1, &FILE);
    assert!(matches!(rows, Err(Error::TooLarge)), "{rows:?}");
}

#[test]
fn files_that_are_too_large_say_so() {
    let error = crate::open(content("hostile/huge-symbols.rds"), "UTC").err();
    let message = error.expect("an error").to_string();
    assert_eq!(message, "opening this file takes too much memory");
}

#[test]
fn names_of_nested_data_frames_are_cut() {
    let two = frame(1, [integers([1]), integers([2])]);
    let nested = (0..700).fold(two, |inside, _| frame(1, [inside]));
    let explorer = crate::open(written::file(&nested), "UTC").expect("a file");
    let columns = explorer.columns(&Path::default(), 0..9).expect("columns");
    assert_eq!(columns.len(), 2);
    let name = &columns[1].name;
    assert_eq!(
        (name.text.as_str(), name.state),
        ("a.".repeat(500).as_str(), State::Cut)
    );
    let inside = explorer
        .rows(&columns[1].path, 0..1, 0..1, &FILE)
        .expect("a row");
    assert_eq!(inside[0].cells[0].text, "2");
}

#[test]
fn cells_have_an_exact_value() {
    let exact = |file, element, row| {
        let cell = open(file).cell(&path(element), row, 0, &FILE);
        cell.expect("a cell").text
    };
    assert_eq!(exact("shown-numbers", "7", 0), "0.30000000000000004");
    assert_eq!(exact("shown-numbers", "0", 0), "1e-20");
    assert_eq!(exact("shown-numbers", "10", 0), "1.7976931348623157e+308");
    assert_eq!(exact("shown-strings", "", 0), "tab\tline\nreturn\r");
    assert_eq!(exact("shown-complex", "0", 2), "100000+0.00001i");
    assert_eq!(exact("shown-units", "3", 1), "0.00001 [kg*m^2/s^2]");
    assert_eq!(exact("factor", "", 0), "low");
    assert_eq!(exact("logical", "", 0), "TRUE");
    assert_eq!(exact("shown-haven-missing", "0", 2), "9 (NA) [Refused]");
}

#[test]
fn cells_end_with_the_last_row() {
    for (file, rows) in [("factor", 4), ("matrix", 2)] {
        let explorer = open(file);
        let table = explorer.table(&Path::default()).expect("a table");
        assert_eq!(table.rows, rows, "{file}");
        let cell = explorer.cell(&Path::default(), rows, 0, &FILE);
        assert!(matches!(cell, Err(Error::NotFound)), "{cell:?}");
    }
}

#[test]
fn the_zone_of_the_computer_is_the_default() {
    let explorer = open("shown-date-times");
    let times = |element| {
        let rows = explorer
            .rows(&path(element), 0..11, 0..1, &FILE)
            .expect("rows");
        let texts = rows.into_iter().map(|row| row.cells[0].text.clone());
        texts.collect::<Vec<_>>()
    };
    assert_eq!(times("10"), times("0"), "no zone, and Europe/Paris");
    assert_ne!(times("10"), times("9"), "no zone, and UTC");
}

#[test]
fn code_says_where_it_comes_from() {
    let origin = |file| open(file).code(&Path::default()).expect("code").origin;
    assert_eq!(origin("function-source"), Origin::Source);
    assert_eq!(origin("function"), Origin::Deparsed);
}

#[test]
fn a_table_shows_its_columns_itself() {
    let paths = |object: &str| {
        let explorer = crate::open(written::file(object), "UTC").expect("a file");
        let count = explorer.objects().expect("one")[0].children;
        let children = |range| {
            explorer
                .children(&Path::default(), range)
                .expect("children")
        };
        let all = children(0..count);
        for (i, child) in (0..count).zip(&all) {
            assert_eq!(children(i..i + 1), std::slice::from_ref(child));
        }
        let paths = all.iter().map(|child| child.path.to_string());
        paths.collect::<Vec<_>>().join(" ")
    };
    let one = || integers([1, 2]);
    let dim = |sides: [i32; 2]| ("dim", integers(sides));
    let matrix = || with(&one(), [dim([2, 1])]);
    let array = || with(&one(), [("dim", integers([2]))]);

    let columns = [one(), matrix(), list([one(), one()]), frame(2, [one()])];
    assert_eq!(paths(&frame(2, columns)), "1 2 3");
    assert_eq!(paths(&frame(2, [one(), array()])), "1");
    // Not a table: its columns do not have the same length.
    assert_eq!(paths(&frame(2, [one(), integers([1])])), "0 1");

    let cube = with(&one(), [("dim", integers([2, 1, 1]))]);
    let others = [("vector", one()), ("cube", cube), ("matrix", matrix())];
    let [a, b, c] = &others;
    let with_others = |object: String, dim| with(&object, [dim, a.clone(), b.clone(), c.clone()]);
    assert_eq!(paths(&with_others(one(), dim([1, 2]))), "@3");
    assert_eq!(paths(&with_others(list([one()]), dim([1, 1]))), "0 @3");
    let s4 = written::s4(&with_others(one(), dim([1, 2])));
    assert_eq!(paths(&s4), "@1 @2 @3");
    assert_eq!(paths(&with(&one(), others)), "");
}

#[test]
fn endless_code_is_cut() {
    let file = content("hostile/huge-shared-code.rds");
    let explorer = crate::open(file, "UTC").expect("a file");
    let code = explorer.code(&Path::default()).expect("code");
    assert_eq!(code.origin, Origin::Partial);
    assert!((1 << 20..1 << 21).contains(&code.text.len()));
}

#[test]
fn paths_lead_to_elements() {
    let explorer = open("function-closure");
    let environment = &explorer.children(&Path::default(), 0..9).expect("one")[0];
    assert_eq!(environment.role, Role::Environment);
    let variables = explorer.children(&environment.path, 0..9);
    assert_eq!(variables.expect("variables")[0].path, path("env/0"));

    let array = open("array");
    assert_eq!(
        array
            .rows(&path("#1"), 0..9, 0..9, &FILE)
            .expect("a slice")
            .len(),
        2
    );
    for wrong in ["0", "#9", "@9", "env", "#0/0", "#0/@0"] {
        let result = array.objects().and(array.children(&path(wrong), 0..9));
        assert!(matches!(result, Err(Error::NotFound)), "{wrong}");
    }
    let objects = content("files/r-4.6/rdata-names.RData");
    let objects = crate::open(objects, "UTC").expect("a file");
    let top = objects.children(&Path::default(), 0..9);
    assert!(matches!(top, Err(Error::NotFound)), "{top:?}");
    assert!("x/1".parse::<Path>().is_err());
    assert!(matches!(array.code(&path("#1")), Err(Error::NotCode)));
    assert!(matches!(
        array.table(&Path::default()),
        Err(Error::NotATable)
    ));
}

#[test]
fn a_view_has_its_own_rows() {
    let explorer = open("data-frame");
    let top = Path::default();
    // The ages are 31, NA and 58.
    let oldest = sorted(1, true);
    let rows = explorer.rows(&top, 0..2, 0..1, &oldest).expect("rows");
    let rows: Vec<_> = rows.iter().map(|x| (x.row, x.name.text.as_str())).collect();
    assert_eq!(rows, [(2, "3"), (0, "1")]);
    let cell = explorer.cell(&top, 1, 0, &oldest).expect("a cell");
    assert_eq!(cell.text, "Ana");
    assert!(explorer.cell(&top, 3, 0, &oldest).is_err());

    let position = |view: &View, row| {
        let arranged = explorer.arrange(&top, view, row).expect("an arrangement");
        assert_eq!(arranged.rows, 3);
        arranged.position
    };
    assert_eq!(position(&oldest, Some(1)), Some(2));
    assert_eq!(position(&oldest, Some(3)), None);
    assert_eq!(position(&sorted(1, false), Some(2)), Some(1));
    assert_eq!(position(&FILE, Some(1)), Some(1));
    assert_eq!(position(&FILE, None), None);

    // Another table has its own.
    let last = |column: &str| explorer.arrange(&path(column), &sorted(0, true), Some(2));
    let last = ["1", "2"].map(|column| last(column).expect("an arrangement").position);
    assert_eq!(last, [Some(0), Some(2)]);
}

#[test]
fn some_columns_cannot_be_sorted() {
    let top = Path::default();
    let refused = |name, column| open(name).arrange(&top, &sorted(column, false), None);
    assert!(matches!(refused("raw", 0), Err(Error::NotSortable)));
    assert!(matches!(refused("posixlt-utc", 0), Err(Error::NotSortable)));
    assert!(matches!(refused("data-frame", 3), Err(Error::NotFound)));
}

#[test]
fn texts_that_r_may_read_in_another_way_are_not_sorted() {
    // R rounds these numbers in a way that we cannot foresee.
    let numbers = open("altrep-strings-from-doubles-doubtful");
    // The second text is marked as bytes.
    let texts = strings(["a", "é"]).replace("262153\n2\n", "8201\n2\n");
    let bytes = crate::open(written::file(&list([texts])), "UTC").expect("a file");
    for (explorer, path, row) in [(numbers, Path::default(), 1), (bytes, path("0"), 2)] {
        let failure = explorer.arrange(&path, &sorted(0, false), None);
        assert_eq!(
            failure.expect_err("a failure").to_string(),
            format!("the text of row {row} is not certain: its column cannot be sorted")
        );
    }
}
