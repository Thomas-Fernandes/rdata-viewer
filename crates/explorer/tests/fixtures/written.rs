//! Files written by hand, in the text form of the format: R would not make them,
//! or they would be large.

/// A whole file, from its object.
pub fn file(object: &str) -> Vec<u8> {
    format!("A\n2\n263682\n131840\n{object}").into()
}

pub fn integers(numbers: impl IntoIterator<Item = i32>) -> String {
    vector(13, numbers.into_iter().map(|x| format!("{x}\n")))
}

pub fn logicals(values: impl IntoIterator<Item = i32>) -> String {
    vector(10, values.into_iter().map(|x| format!("{x}\n")))
}

pub fn doubles(numbers: impl IntoIterator<Item = f64>) -> String {
    vector(14, numbers.into_iter().map(|x| format!("{x}\n")))
}

pub fn strings<T: AsRef<str>>(strings: impl IntoIterator<Item = T>) -> String {
    vector(16, strings.into_iter().map(|x| string(x.as_ref())))
}

pub fn factor(codes: impl IntoIterator<Item = i32>, levels: String) -> String {
    let attributes = [("levels", levels), ("class", strings(["factor"]))];
    with(&integers(codes), attributes)
}

pub fn list(objects: impl IntoIterator<Item = String>) -> String {
    vector(19, objects.into_iter())
}

/// The numbers from 1 to `n`, that R only describes: a list of its class, its
/// numbers, and no attribute.
pub fn sequence(n: u32) -> String {
    let class = "2\n1\n262153\n15\ncompact_realseq\n2\n1\n262153\n4\nbase\n2\n13\n1\n14\n254\n";
    format!("238\n{class}14\n3\n{n}\n1\n1\n254\n")
}

/// An environment, and a second time the same one in a file that has no other.
pub fn environment(names: impl IntoIterator<Item = String>) -> (String, String) {
    let variable = |name: String| format!("1026\n1\n{}254\n", string(&name));
    let variables: String = names.into_iter().map(variable).collect();
    let new = format!("4\n0\n253\n{variables}254\n254\n254\n");
    (new, "511\n".into())
}

pub fn expression(objects: impl IntoIterator<Item = String>) -> String {
    vector(20, objects.into_iter())
}

fn vector(kind: u32, elements: impl Iterator<Item = String>) -> String {
    let elements: Vec<String> = elements.collect();
    format!("{kind}\n{}\n{}", elements.len(), elements.concat())
}

fn string(text: &str) -> String {
    format!("262153\n{}\n{text}\n", text.len())
}

/// The same object with attributes.
pub fn with<'a>(object: &str, attributes: impl IntoIterator<Item = (&'a str, String)>) -> String {
    let (kind, rest) = object.split_once('\n').expect("a vector");
    let kind: u32 = kind.parse().expect("the code of a type");
    let attribute = |(name, value)| format!("1026\n1\n{}{value}", string(name));
    let attributes: String = attributes.into_iter().map(attribute).collect();
    // An object, with attributes.
    format!("{}\n{rest}{attributes}254\n", kind + 256 + 512)
}

/// The same object, which is now one of S4.
pub fn s4(object: &str) -> String {
    let (kind, rest) = object.split_once('\n').expect("an object");
    let kind: u32 = kind.parse().expect("the code of a type");
    format!("{}\n{rest}", kind + (1 << 16))
}

/// A data frame with these columns, named `a`, `b`, `c`.
pub fn frame<const N: usize>(rows: i32, columns: [String; N]) -> String {
    let names = ["a", "b", "c", "d"].into_iter().take(N);
    let attributes = [
        ("names", strings(names)),
        (
            "row.names",
            integers([i32::MIN, -rows]).replace("-2147483648", "NA"),
        ),
        ("class", strings(["data.frame"])),
    ];
    with(&list(columns), attributes)
}
