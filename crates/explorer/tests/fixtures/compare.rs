//! Walks through a file and its JSON together. The format is described in
//! fixtures/README.md.

use explorer::{Code, Column, Element, Error, Explorer, Path, Shown, State, Step};
use serde_json::Value as Json;

use crate::{FILE, sorted};

/// Something that is not what R shows, and where.
pub struct Difference {
    pub place: String,
    pub what: String,
}

pub fn compare(explorer: &Explorer, json: &Json) -> Vec<Difference> {
    let mut differences = Vec::new();
    let objects = explorer.objects().expect("the objects can be listed");
    let expected = json.as_array().expect("the objects are a list");
    children(explorer, &objects, expected, "", &mut differences);
    differences
}

fn children(
    explorer: &Explorer,
    elements: &[Element],
    expected: &[Json],
    place: &str,
    differences: &mut Vec<Difference>,
) {
    let names: Vec<&Json> = expected.iter().map(|child| &child[0]).collect();
    let found: Vec<Json> = elements.iter().map(|x| text(&x.name)).collect();
    if found.iter().collect::<Vec<_>>() != names {
        return differences.push(Difference {
            place: place.to_owned(),
            what: format!("has {}, and not {}", Json::from(found), json_of(&names)),
        });
    }
    for (element, child) in elements.iter().zip(expected) {
        let place = format!("{place}/{}", element.name.text);
        node(explorer, element, &child[1], &place, differences);
    }
}

fn json_of(values: &[&Json]) -> Json {
    values.iter().map(|&value| value.clone()).collect()
}

fn node(
    explorer: &Explorer,
    element: &Element,
    json: &Json,
    place: &str,
    differences: &mut Vec<Difference>,
) {
    if json.as_object().is_some_and(|fields| fields.is_empty()) {
        // R cannot tell what is there without running code.
        return;
    }
    let path = &element.path;
    let found = path.to_string().parse::<Path>();
    assert_eq!(found.as_ref(), Ok(path), "a path can be read again");
    let mut expect = |what: &str, found: Json, expected: &Json| {
        if let Some((place, found, expected)) = first_difference(place, &found, expected) {
            let what = format!("has the {what} {found}, and not {expected}");
            differences.push(Difference { place, what });
        }
    };
    expect("class", element.class.clone().into(), &json["class"]);
    expect("type", element.type_of.into(), &json["type"]);
    expect("dim", element.dim.clone().into(), &json["dim"]);
    if !json["length"].is_null() {
        expect("length", element.length.into(), &json["length"]);
    }
    let code = explorer.code(path).ok().map(|Code { text, .. }| text);
    expect("code", code.into(), &json["code"]);
    expect(
        "table",
        table(explorer, path, element.is_table),
        &json["table"],
    );
    let all = json["children"].as_array().cloned().unwrap_or_default();
    let (in_table, others): (Vec<_>, Vec<_>) = (0..)
        .zip(all)
        .partition(|(i, child)| element.is_table && is_in_table(element, *i, &child[1]));
    for (i, column) in in_table {
        if i < count_items(element) {
            // It can still be found.
            let column_table = table(explorer, &path.with(Step::Item(i)), true);
            expect("column", column_table, &column[1]["table"]);
        }
    }
    if json.get("children").is_some_and(Json::is_null) {
        // An environment that contains itself.
        return;
    }
    let elements = explorer.children(path, 0..element.children);
    let elements = elements.expect("the children can be listed");
    assert_eq!(elements.len() as u64, element.children);
    let others: Vec<Json> = others.into_iter().map(|(_, child)| child).collect();
    children(explorer, &elements, &others, place, differences);
}

/// What the tree does not repeat: the columns of a table, and its attributes that
/// are not tables of several columns. A vector holds nothing else.
fn is_in_table(table: &Element, i: u64, child: &Json) -> bool {
    let is_table = !child["table"].is_null();
    let is_wide = !child["dim"].is_null();
    if i < count_items(table) {
        let is_frame = table.class.iter().any(|class| class == "data.frame");
        return is_frame && is_table && !is_wide;
    }
    table.dim.is_none() || !is_table || !is_wide
}

/// How many objects a table holds. The others are attributes.
fn count_items(table: &Element) -> u64 {
    let holds_objects = table.type_of == "list" && table.dim.is_some();
    table.length.filter(|_| holds_objects).unwrap_or(0)
}

/// Goes down into lists of the same length.
fn first_difference(place: &str, found: &Json, expected: &Json) -> Option<(String, Json, Json)> {
    if found == expected {
        return None;
    }
    let inside = |key: &str, a, b| first_difference(&format!("{place} {key}"), a, b);
    match (found, expected) {
        (Json::Array(a), Json::Array(b)) if a.len() == b.len() => {
            let mut pairs = a.iter().zip(b).enumerate();
            pairs.find_map(|(i, (a, b))| inside(&i.to_string(), a, b))
        }
        (Json::Object(a), Json::Object(b)) => a.iter().find_map(|(key, a)| inside(key, a, &b[key])),
        _ => Some((place.to_owned(), found.clone(), expected.clone())),
    }
}

fn table(explorer: &Explorer, path: &Path, is_table: bool) -> Json {
    let Ok(table) = explorer.table(path) else {
        assert!(!is_table, "{path} is not a table");
        return Json::Null;
    };
    assert!(is_table, "{path} is a table");
    let headers = explorer.columns(path, 0..table.columns).expect("headers");
    let rows = explorer.rows(path, 0..table.rows, 0..table.columns, &FILE);
    let rows = rows.expect("rows");
    assert_eq!(headers.len() as u64, table.columns);
    assert_eq!(rows.len() as u64, table.rows);
    for (i, row) in rows.iter().enumerate().take(20) {
        for (j, shown) in row.cells.iter().enumerate() {
            let exact = explorer
                .cell(path, i as u64, j as u64, &FILE)
                .expect("a cell");
            let is_same = is_same(&exact, shown, headers[j].is_number);
            assert!(is_same, "{path} {i} {j}: {exact:?}, and not {shown:?}");
        }
    }
    let column = |j| rows.iter().map(|row| text(&row.cells[j])).collect::<Json>();
    serde_json::json!({
        "rows": rows.iter().map(|row| text(&row.name)).collect::<Json>(),
        "names": headers.iter().map(|column| text(&column.name)).collect::<Json>(),
        "columns": (0..headers.len()).map(column).collect::<Json>(),
        "orders": (0..).zip(&headers).map(|(j, x)| orders(explorer, path, j, x)).collect::<Json>(),
        "missing": (0..).zip(&headers).map(|(j, x)| missing(explorer, path, j, x)).collect::<Json>(),
    })
}

/// Where R finds the rows once they are sorted by a column, both ways.
fn orders(explorer: &Explorer, path: &Path, column: u64, header: &Column) -> Json {
    let order = |is_down| {
        let view = sorted(column, is_down);
        let rows = explorer.rows(path, 0..u64::MAX, column..column + 1, &view);
        if matches!(rows, Err(Error::UncertainText(_))) {
            return None;
        }
        assert_eq!(rows.is_ok(), header.can_sort, "{path}, column {column}");
        let rows = rows.ok()?;
        Some(rows.iter().map(|row| row.row + 1).collect::<Json>())
    };
    let orders = order(false).zip(order(true));
    orders.map_or(Json::Null, |(up, down)| [up, down].into_iter().collect())
}

/// How many elements of a column are missing for R.
fn missing(explorer: &Explorer, path: &Path, column: u64, header: &Column) -> Option<u64> {
    let values = explorer.values(path, column, "");
    assert_eq!(values.is_ok(), header.can_filter, "{path}, column {column}");
    Some(values.ok()?.missing)
}

/// A cell alone has all its digits, or its whole text.
fn is_same(exact: &Shown, shown: &Shown, is_number: bool) -> bool {
    let words = |x: &Shown| x.text.replace(|c| "0123456789.+-e ".contains(c), "");
    let number = |x: &Shown| x.text.split(' ').next()?.parse::<f64>().ok();
    let is_close = match (number(exact), number(shown)) {
        (Some(a), Some(b)) => a == b || (a - b).abs() < 1e-6 * a.abs() || a.is_nan(),
        _ => true,
    };
    let is_same_number = is_number && is_close && words(exact) == words(shown);
    let is_same_text = exact.text == shown.text || shown.text.contains('\\');
    exact.state == shown.state && (is_same_number || is_same_text) || shown.state == State::Cut
}

/// R says `NA` for the numbers and the logicals that are missing, and nothing for
/// strings.
fn text(shown: &Shown) -> Json {
    match shown.state {
        State::Missing if shown.text == "<NA>" => Json::Null,
        _ => shown.text.as_str().into(),
    }
}
