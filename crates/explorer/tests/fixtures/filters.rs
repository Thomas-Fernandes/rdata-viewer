//! The rows that stay. Missing values are those of `is.na()` in R 4.6, and the others
//! are compared as `which()` does, but for days, which are whole.

use explorer::{Bounds, Error, Explorer, Filter, Path, Sort, Test, Values, View, WrongBounds};

use crate::support::{cases, content};
use crate::written::{self, doubles, factor, frame, list, logicals, strings, with};
use crate::{FILE, filtered, sorted};

/// Each column repeats the same values in 61 rows.
fn open() -> Explorer {
    crate::open(content("files/r-4.6/shown-sorted.rds"), "UTC").expect("a valid file")
}

fn path(text: &str) -> Path {
    text.parse().expect("a path")
}

fn bounds(from: &str, to: &str) -> Bounds {
    let bound = |text: &str| (!text.is_empty()).then(|| text.to_owned());
    Bounds {
        from: bound(from),
        to: bound(to),
    }
}

fn range(column: u64, from: &str, to: &str) -> Filter {
    Filter {
        column,
        test: Some(Test::Range(bounds(from, to))),
        keeps_values: true,
        keeps_missing: false,
    }
}

fn kept(explorer: &Explorer, view: &View) -> explorer::Result<Vec<u64>> {
    let rows = explorer.rows(&Path::default(), 0..61, 0..0, view)?;
    Ok(rows.iter().map(|row| row.row).collect())
}

#[test]
fn rows_that_stay_are_sorted_by_their_texts() {
    let numbers = doubles([1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0]);
    let texts = strings(["a", "long text 2", "?", "b", "long text 1", "b", "a"]);
    // `NA`
    let texts = texts.replace("262153\n1\n?\n", "9\n-1\n");
    let object = frame(7, [numbers, texts]);
    let explorer = crate::open(written::file(&object), "UTC").expect("a file");
    for (is_down, expected) in [(false, [6, 3, 5, 4, 1, 2]), (true, [1, 4, 3, 5, 6, 2])] {
        let view = View {
            sort: Some(Sort { column: 1, is_down }),
            filters: vec![range(0, "2", "")],
        };
        assert_eq!(kept(&explorer, &view).expect("rows"), expected);
    }
}

#[test]
fn a_column_says_what_it_holds() {
    let explorer = open();
    let times = bounds("1969-12-28 13:40:00", "2032-09-09 15:40:00");
    let large = bounds("-9223372036854775807", "9223372036854775807");
    for (column, (missing, bounds)) in (0..).zip([
        (10, Some(bounds("-Inf", "Inf"))),
        (10, Some(bounds("-2147483647", "2147483647"))),
        (20, None),                                     // logical
        (0, None),                                      // factor with a level for NA
        (15, None),                                     // factor
        (25, None),                                     // complex
        (12, Some(bounds("1969-12-29", "2024-03-01"))), // at noon
        (12, Some(times)),
        (10, Some(bounds("-Inf", "Inf"))),
        (12, Some(bounds("-00:00:03", "05:29:43.5"))),
        (12, None), // yearmon
        (10, Some(large)),
        (24, Some(bounds("1", "3"))), // 99 is declared missing
        (20, Some(bounds("1", "3"))),
        (10, Some(bounds("-Inf", "Inf"))), // unknown class
        (6, None),                         // text
    ]) {
        let values = explorer
            .values(&Path::default(), column, "")
            .expect("values");
        assert_eq!(
            (values.missing, values.known),
            (missing, 61 - missing),
            "{column}"
        );
        assert_eq!(values.bounds, bounds, "{column}");
    }
}

#[test]
fn a_range_keeps_the_rows_of_r() {
    let explorer = open();
    for (filter, count, rows) in [
        // 2, NaN, 1, NA, -0, 0, Inf, -1.5, -Inf, 1 and a little, two tiny ones, 1e300
        (range(0, "0", "2"), 13, vec![0, 2, 4, 5, 9, 10]),
        (range(1, "-1.5", " 3 "), 6, vec![0, 2, 4]),
        // The first one is at noon on this day, which is a whole one.
        (range(6, "1970-01-01", "2024-03-01"), 5, vec![0, 3, 4]),
        (range(7, "1970-01-01 01:00", ""), 5, vec![0, 3, 4]),
        (range(7, "2032-09-09", "2032-09-09"), 5, vec![0, 3]),
        (range(9, "", "00:00"), 5, vec![2, 4]),
        (range(11, "-9223372036854775807", "3"), 6, vec![0, 1, 4, 5]),
        (range(12, "2", ""), 5, vec![0, 4]),
        (range(0, "3", "2"), 13, vec![]),
    ] {
        let expected: Vec<u64> = (0..61).filter(|i| rows.contains(&(i % count))).collect();
        let filters = vec![filter.clone()];
        let found = kept(&explorer, &View { filters, ..FILE });
        assert_eq!(found.expect("rows"), expected, "{filter:?}");
    }
}

#[test]
fn filters_and_a_sort_go_together() {
    let explorer = open();
    // Texts: b, "", NA, a, B...
    let mut view = filtered(15);
    assert_eq!(
        kept(&explorer, &view).expect("rows"),
        [2, 13, 24, 35, 46, 57]
    );

    view.filters.push(range(0, "0", ""));
    view.sort = sorted(0, true).sort;
    // 1, -0, 2, 1 and a little
    assert_eq!(kept(&explorer, &view).expect("rows"), [13, 35, 2, 57]);
    let arranged = |row| explorer.arrange(&Path::default(), &view, Some(row));
    let positions = [2, 24].map(|row| arranged(row).expect("an arrangement").position);
    assert_eq!(positions, [Some(2), None]);
    assert_eq!(arranged(2).expect("an arrangement").rows, 4);
    let cell = explorer.cell(&Path::default(), 0, 0, &view);
    assert_eq!(cell.expect("a cell").text, "2");
}

/// The second text is marked as bytes.
#[test]
fn a_sort_does_not_need_the_rows_that_a_filter_removes() {
    let texts = strings(["b", "é", "a"]).replace("262153\n2\n", "8201\n2\n");
    let object = frame(3, [texts, doubles([1.0, f64::NAN, 3.0])]);
    let explorer = crate::open(written::file(&object), "UTC").expect("a file");
    let kept = |filters| {
        let view = sorted(0, false);
        kept(&explorer, &View { filters, ..view })
    };
    let last = Filter {
        keeps_missing: true,
        ..range(1, "2", "")
    };
    // Always the row of the file.
    for filters in [vec![], vec![last]] {
        assert!(matches!(kept(filters), Err(Error::UncertainText(1))));
    }
    assert_eq!(kept(vec![range(1, "", "")]).expect("rows"), [2, 0]);
}

#[test]
fn what_cannot_be_filtered_says_why() {
    let explorer = open();
    let wrong = |filter| {
        let filters = vec![filter];
        let error = kept(&explorer, &View { filters, ..FILE }).expect_err("a failure");
        let text = error.to_string();
        let Error::WrongBounds(WrongBounds { column, from, to }) = error else {
            panic!("{error:?}");
        };
        assert_eq!(Some(text.as_str()), from.or(to));
        (column, from, to)
    };
    let number = Some("not a number, such as 12.5");
    assert_eq!(wrong(range(0, "x", "")), (0, number, None));
    assert_eq!(wrong(range(0, "", "x")), (0, None, number));
    assert_eq!(wrong(range(0, "x", "x")), (0, number, number));
    let date = Some("not a date, such as 2024-12-31");
    assert_eq!(wrong(range(6, "12 mars", "2024-03-12")), (6, date, None));
    let never = Some("clocks never showed this time");
    assert_eq!(wrong(range(7, "2024-03-31 02:30", "")), (7, never, None));
    let whole = Some("not a whole number, such as 12");
    assert_eq!(wrong(range(11, "", "0.5")), (11, None, whole));

    // A text has no range.
    let filters = vec![range(15, "a", "")];
    let texts = kept(&explorer, &View { filters, ..FILE });
    assert!(matches!(texts, Err(Error::NotFilterable)));

    let lists = content("files/r-4.6/data-frame-list-column.rds");
    let lists = crate::open(lists, "UTC").expect("a valid file");
    let top = Path::default();
    let column = &lists.columns(&top, 1..2).expect("headers")[0];
    assert!(!column.can_filter);
    assert!(matches!(
        lists.values(&top, 1, ""),
        Err(Error::NotFilterable)
    ));
    let arranged = lists.arrange(&top, &filtered(1), None);
    assert!(matches!(arranged, Err(Error::NotFilterable)));
}

/// How many rows the bounds of a column keep, when they are sent back.
fn sent_back(explorer: &Explorer, path: &Path, column: u64) -> Option<(u64, u64, Bounds)> {
    let values = explorer.values(path, column, "").ok()?;
    let bounds = values.bounds?;
    let test = Some(Test::Range(bounds.clone()));
    let filters = vec![Filter {
        test,
        ..range(column, "", "")
    }];
    let arranged = explorer.arrange(path, &View { filters, ..FILE }, None);
    let rows = arranged
        .unwrap_or_else(|error| panic!("{bounds:?}: {error}"))
        .rows;
    Some((rows, values.known, bounds))
}

#[test]
fn the_bounds_of_a_column_keep_all_its_values() {
    let mut count = 0;
    for (file, _) in cases("files") {
        let explorer = crate::open(content(&file), "Europe/Paris").expect("a valid file");
        for element in explorer.objects().expect("objects") {
            let Ok(table) = explorer.table(&element.path) else {
                continue;
            };
            for column in 0..table.columns.min(30) {
                if let Some((rows, known, bounds)) = sent_back(&explorer, &element.path, column) {
                    assert_eq!(rows, known, "{file}, column {column}: {bounds:?}");
                    count += 1;
                }
            }
        }
    }
    assert!(count > 300, "{count} columns");

    let of = |class: &[&str], values: &[f64]| {
        let values = doubles(values.iter().copied());
        with(&values, [("class", strings(class))])
    };
    let time = ["POSIXct", "POSIXt"];
    let (third, thirds) = (1.0 / 3.0, "0.3333333333333333");
    for (column, from, to) in [
        (doubles([0.1 + 0.2, third, 1.5e-7]), "1.5e-07", thirds),
        (of(&["difftime"], &[third]), thirds, thirds),
        (of(&["haven_labelled"], &[third, 2.0]), thirds, "2"),
        (
            of(&time, &[0.25, 1_700_000_000.75]),
            "1970-01-01 01:00:00.25",
            "2023-11-14 23:13:20.75",
        ),
        (
            of(&time, &[-1_700_000_000.25, -0.75]),
            "1916-02-18 01:46:39.75",
            "1970-01-01 00:59:59.25",
        ),
        // Before and after the change of October.
        (
            of(&time, &[1_729_989_000.0, 1_729_992_600.0]),
            "2024-10-27 02:30:00 CEST",
            "2024-10-27 02:30:00 CET",
        ),
        (
            of(&time, &[-1e11, 1e11]),
            "-1199-02-15 14:22:41",
            "5138-11-16 10:46:40",
        ),
        (of(&time, &[f64::NEG_INFINITY, f64::INFINITY]), "", ""),
        (of(&["Date"], &[-0.5, 19_000.5]), "1969-12-31", "2022-01-08"),
        (of(&["Date"], &[f64::INFINITY, 0.0]), "1970-01-01", ""),
        (of(&["Date"], &[f64::NAN]), "", ""),
        (
            of(&["hms", "difftime"], &[0.123_456_7, 86_399.999_999_9]),
            "00:00:00.1234567",
            "23:59:59.9999999",
        ),
    ] {
        let file = written::file(&list([column]));
        let explorer = crate::open(file, "Europe/Paris").expect("a file");
        let (rows, known, found) = sent_back(&explorer, &path("0"), 0).expect("bounds");
        assert_eq!(found, bounds(from, to));
        assert_eq!(rows, known, "{found:?}");
    }
}

/// Written here, as its bits are those of a `NaN`.
#[test]
fn the_largest_integer_is_a_bound() {
    let numbers = |x: &[u32]| x.iter().flat_map(|x| x.to_be_bytes()).collect();
    let file: [Vec<u8>; 6] = [
        b"X\n".into(),
        // A missing value, and the largest one.
        numbers(&[
            2,
            0x40602,
            0x20300,
            0x30e,
            2,
            1 << 31,
            0,
            u32::MAX >> 1,
            u32::MAX,
        ]),
        [numbers(&[0x402, 1, 0x40009, 5]), b"class".into()].concat(),
        numbers(&[16, 1, 0x40009, 9]),
        b"integer64".into(),
        numbers(&[254]),
    ];
    let explorer = crate::open(file.concat(), "UTC").expect("a file");
    let largest = "9223372036854775807";
    let found = sent_back(&explorer, &Path::default(), 0);
    assert_eq!(found, Some((1, 1, bounds(largest, largest))));
}

/// R compares them in the language of the computer.
#[test]
fn a_range_of_missing_texts_cannot_be_filtered() {
    let class = ["haven_labelled_spss", "haven_labelled"];
    let attributes = [("class", strings(class)), ("na_range", strings(["y", "z"]))];
    let file = written::file(&with(&strings(["a", "z"]), attributes));
    let explorer = crate::open(file, "UTC").expect("a file");
    let values = explorer.values(&Path::default(), 0, "");
    assert!(matches!(values, Err(Error::NotFilterable)));
}

#[test]
fn months_and_quarters_have_no_range() {
    let file = content("files/r-4.6/shown-months.rds");
    let explorer = crate::open(file, "UTC").expect("a valid file");
    for column in ["0", "1"] {
        let values = explorer.values(&path(column), 0, "").expect("values");
        assert_eq!((values.missing, values.bounds), (2, None));
    }
}

/// The level `NA` is written `-`.
fn listed(values: &Values) -> Option<(u64, Vec<(&str, u64)>)> {
    let list = values.list.as_ref()?;
    let values = list.values.iter();
    let values = values.map(|x| (x.text.as_deref().unwrap_or("-"), x.count));
    Some((list.total, values.collect()))
}

/// As `table()` counts them.
#[test]
fn values_are_listed_with_their_counts() {
    let explorer = open();
    let values_of = |column, find| {
        explorer
            .values(&Path::default(), column, find)
            .expect("values")
    };
    for (column, find, expected) in [
        (2, "", &[("FALSE", 20), ("TRUE", 21)][..]),
        (3, "", &[("lo", 21), ("hi", 20), ("-", 20)]),
        (4, "", &[("c", 15), ("a", 15), ("b", 16)]),
        (4, "A", &[("a", 15)]),
        (
            15,
            "",
            &[
                ("é", 11),
                ("", 6),
                ("B", 6),
                ("a", 6),
                ("b", 6),
                ("NA", 5),
                ("a b", 5),
                ("€", 5),
                ("😀", 5),
            ],
        ),
        (15, "B", &[("B", 6), ("b", 6), ("a b", 5)]),
        (15, "É", &[("é", 11)]),
        (15, "x", &[]),
        (17, "", &[("y [Yes]", 21), ("n", 20)]),
    ] {
        let values = values_of(column, find);
        let count = expected.len() as u64;
        assert_eq!(
            listed(&values),
            Some((count, expected.to_vec())),
            "{column} {find}"
        );
        assert_eq!(values.bounds, None);
    }
    // Numbers, and labels that some values do not have.
    for column in [0, 5, 6, 12, 13] {
        assert_eq!(values_of(column, "").list, None, "{column}");
    }

    let names = ("names", strings(["No", "Yes"]));
    let labels = ("labels", with(&doubles([1.0, 2.0]), [names]));
    let class = ("class", strings(["haven_labelled"]));
    let column = with(&doubles([2.0, 1.0, 2.0]), [labels, class]);
    let file = written::file(&list([column]));
    let explorer = crate::open(file, "UTC").expect("a file");
    let values = explorer.values(&path("0"), 0, "").expect("values");
    assert_eq!(
        listed(&values),
        Some((2, vec![("1 [No]", 1), ("2 [Yes]", 2)]))
    );
    assert_eq!(values.bounds, None);
}

/// The level `NA` is written `-`.
fn one_of(values: &[&str], is_excluded: bool) -> Test {
    let text = |&x: &&str| (x != "-").then(|| x.to_owned());
    let values = values.iter().map(text).collect();
    Test::OneOf {
        values,
        is_excluded,
    }
}

fn contains(text: &str) -> Test {
    Test::Contains {
        text: text.to_owned(),
    }
}

#[test]
fn a_test_on_texts_keeps_the_rows_of_r() {
    let explorer = open();
    let filtered = |column, test| {
        let filters = vec![Filter {
            test: Some(test),
            ..range(column, "", "")
        }];
        kept(&explorer, &View { filters, ..FILE })
    };
    for (column, test, count, rows) in [
        (2, one_of(&["TRUE"], false), 3, vec![0]),
        (3, one_of(&["hi", "-"], false), 3, vec![1, 2]),
        (3, contains("L"), 3, vec![0]),
        (3, one_of(&["hi", "<NA>"], true), 3, vec![0, 2]),
        (3, contains("n"), 3, vec![]),
        // b, "", NA, a, B, é, é, €, 😀, NA as a text, a b
        (15, one_of(&["b", "a", "b", "x"], false), 11, vec![0, 3]),
        (
            15,
            one_of(&["b", ""], true),
            11,
            vec![3, 4, 5, 6, 7, 8, 9, 10],
        ),
        (
            15,
            one_of(&[], true),
            11,
            vec![0, 1, 3, 4, 5, 6, 7, 8, 9, 10],
        ),
        (15, contains("B"), 11, vec![0, 4, 10]),
        (15, contains("É"), 11, vec![5, 6]),
        (15, contains("A B"), 11, vec![10]),
        (17, contains("yes"), 3, vec![0]),
    ] {
        let expected: Vec<u64> = (0..61).filter(|i| rows.contains(&(i % count))).collect();
        let found = filtered(column, test.clone());
        assert_eq!(found.expect("rows"), expected, "{column} {test:?}");
    }
    // In the last one, some values have no label.
    for column in [0, 5, 6, 10, 12] {
        let found = filtered(column, contains("1"));
        assert!(matches!(found, Err(Error::NotFilterable)), "{column}");
    }
}

/// What a column alone lists, and the rows that a test keeps.
fn ask(object: &str, find: &str, test: Test) -> (Values, explorer::Result<Vec<u64>>) {
    let explorer = crate::open(written::file(object), "UTC").expect("a file");
    let values = explorer.values(&Path::default(), 0, find).expect("values");
    let filters = vec![Filter {
        test: Some(test),
        ..range(0, "", "")
    }];
    (values, kept(&explorer, &View { filters, ..FILE }))
}

/// Texts, of which each `é` is marked as bytes.
fn uncertain(texts: &[&str]) -> String {
    strings(texts).replace("262153\n2\né", "8201\n2\né")
}

#[test]
fn texts_that_are_not_certain_are_neither_listed_nor_compared() {
    let names = ("names", uncertain(&["No", "é"]));
    let labels = ("labels", with(&doubles([1.0, 2.0]), [names]));
    let class = ("class", strings(["haven_labelled"]));
    let labelled = with(&doubles([1.0, 2.0]), [labels, class.clone()]);
    let names = strings(["No", "?"]).replace("262153\n1\n?\n", "9\n-1\n");
    let labels = ("labels", with(&doubles([1.0, 2.0]), [("names", names)]));
    let unnamed = with(&doubles([1.0, 2.0]), [labels, class.clone()]);
    let texts = with(&uncertain(&["a", "é"]), [class]);
    for object in [
        uncertain(&["a", "é"]),
        factor([1, 2], uncertain(&["a", "é"])),
        labelled,
        texts,
        // A label that is `NA`.
        unnamed,
        // Codes without a level.
        factor([1, 2], strings(["a"])),
        factor([1, 0], strings(["a"])),
        factor([1, -1], strings(["a"])),
    ] {
        for find in ["", "a"] {
            let (values, rows) = ask(&object, find, contains("a"));
            assert_eq!((values.known, values.list), (2, None), "{object}");
            assert!(matches!(rows, Err(Error::NotFilterable)), "{object}");
        }
    }
    // No row has the last level.
    let (values, rows) = ask(&factor([1, 1], uncertain(&["a", "é"])), "", contains("a"));
    assert_eq!(listed(&values), Some((1, vec![("a", 2)])));
    assert_eq!(rows.expect("rows"), [0, 1]);
}

/// Labels that are not certain count after the first 1,000 values too.
#[test]
fn a_column_that_is_listed_can_be_filtered() {
    let texts: Vec<String> = (0..1100).map(|i| format!("v{i}")).collect();
    let labels = (
        "labels",
        with(&strings(["v1099"]), [("names", uncertain(&["é"]))]),
    );
    let class = ("class", strings(["haven_labelled"]));
    let rows = texts.iter().chain(&texts[..1099]);
    let (values, rows) = ask(&with(&strings(rows), [labels, class]), "", contains("v"));
    assert_eq!(values.list, None);
    assert!(matches!(rows, Err(Error::NotFilterable)));
}

/// As a sort, and not as the labels.
#[test]
fn labelled_numbers_are_in_their_order() {
    let names = ("names", strings(["High", "Low", "None"]));
    let labels = ("labels", with(&doubles([3.0, 1.0, -1.0]), [names]));
    let class = ("class", strings(["haven_labelled"]));
    let object = with(&doubles([1.0, 3.0, -1.0, 3.0]), [labels, class]);
    let (values, _) = ask(&object, "", contains("o"));
    let expected = vec![("-1 [None]", 1), ("1 [Low]", 1), ("3 [High]", 2)];
    assert_eq!(listed(&values), Some((3, expected)));
}

#[test]
fn texts_that_are_written_the_same_are_one() {
    let labels = (
        "labels",
        with(&strings(["y"]), [("names", strings(["Yes"]))]),
    );
    let class = ("class", strings(["haven_labelled"]));
    let texts = ["y", "n", "y [Yes]", "n", "y", "n", "y [Yes]"];
    let object = with(&strings(texts), [labels, class]);
    let (values, rows) = ask(&object, "", one_of(&["y [Yes]"], false));
    assert_eq!(listed(&values), Some((2, vec![("y [Yes]", 4), ("n", 3)])));
    assert_eq!(rows.expect("rows"), [0, 2, 4, 6]);
}

#[test]
fn a_level_that_comes_twice_is_one() {
    let twice = factor([1, 2, 3, 2, i32::MIN], strings(["a", "b", "a"]));
    let twice = twice.replace("-2147483648", "NA");
    let (values, rows) = ask(&twice, "", one_of(&["a"], false));
    assert_eq!(listed(&values), Some((2, vec![("a", 2), ("b", 2)])));
    assert_eq!(rows.expect("rows"), [0, 2]);
    // R writes `TRUE` for all that is not 0.
    let (values, rows) = ask(&logicals([1, 2, 0, -7]), "", one_of(&["TRUE"], false));
    assert_eq!(listed(&values), Some((2, vec![("FALSE", 1), ("TRUE", 3)])));
    assert_eq!(rows.expect("rows"), [0, 1, 3]);
}

/// The texts `z` are declared missing, and no label says so.
#[test]
fn missing_values_have_no_text() {
    let names = ("names", strings(["A", "Yes"]));
    let labelled = |object: String, values: String, missing| {
        let labels = ("labels", with(&values, [names.clone()]));
        let class = ("class", strings(["haven_labelled_spss", "haven_labelled"]));
        with(&object, [labels, ("na_values", missing), class])
    };
    let texts = strings(["y", "z", "b"]);
    let texts = labelled(texts, strings(["a", "y"]), strings(["z"]));
    let (values, rows) = ask(&texts, "", contains("z"));
    assert_eq!(listed(&values), Some((2, vec![("b", 1), ("y [Yes]", 1)])));
    assert!(rows.expect("rows").is_empty());
    let numbers = doubles([2.0, 9.0, 1.0]);
    let numbers = labelled(numbers, doubles([1.0, 2.0]), doubles([9.0]));
    let (values, rows) = ask(&numbers, "YES", contains("9"));
    assert_eq!(listed(&values), Some((1, vec![("2 [Yes]", 1)])));
    assert!(rows.expect("rows").is_empty());
}

/// As `tolower()`, which makes one letter of each.
#[test]
fn letters_are_compared_in_any_case() {
    let texts = strings(["İx", "ΟΔΟΣ", "ß", "ǅ"]);
    for (find, rows) in [
        ("ix", vec![0]),
        ("οδοσ", vec![1]),
        ("SS", vec![]),
        ("ǆ", vec![3]),
    ] {
        let (_, found) = ask(&texts, "", contains(find));
        assert_eq!(found.expect("rows"), rows, "{find}");
    }
}
