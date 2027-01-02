//! Compares the reader with R on every file of `fixtures/`.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

mod compare;
mod damage;
mod skipped;
mod support;

use rdata::{Document, Error, Skipped};
use serde_json::Value as Json;

use support::{cases, content, in_time, json, with_limits};

/// Files in `manifest.json`. All the valid ones must be read.
const VALID: usize = 824;
const HOSTILE: usize = 97;

/// The texts that R knows and that the reader says it does not know.
const NOT_KNOWN: [(&str, &[&str]); 6] = [
    ("strings-cp1251-session-v3.rds", &["e2e5f1"]),
    ("names-cp1251-session-v3.rds", &["e2e5f1"]),
    ("strings-gbk-session-v3.rds", &["c3a9"]),
    ("names-gbk-session-v3.rds", &["c3a9"]),
    ("same-bytes.RData", &["c3a9"]),
    (
        "altrep-strings-from-doubles-doubtful.rds",
        &[
            "1598550.433646505",
            "1e24",
            "2.823872851606405e-9",
            "80472.14773994805",
        ],
    ),
];

/// The hostile files that the reader refuses although R opens them, and why.
const REFUSED: [(&str, &str); 15] = [
    (
        "bzip2-trailing-bytes.rds",
        "the end is checked, R ignores it",
    ),
    ("xz-trailing-bytes.rds", "the end is checked, R ignores it"),
    ("lzma.rds", "nobody uses this format any more"),
    (
        "unknown-reference.rds",
        "R shows NULL for what does not exist",
    ),
    ("named-list.RData", "R never writes a list here"),
    (
        "same-attributes.rds",
        "R prints both, but finds only the first one",
    ),
    ("sequence-too-large.rds", "R shows NA for what is too large"),
    (
        "class-of-package.rds",
        "R shows an empty vector, with a warning",
    ),
    (
        "class-unknown.rds",
        "R shows an empty vector, with a warning",
    ),
    ("nested-1000.rds", "the stack would not be enough"),
    ("nested-shared-code.rds", "the stack would not be enough"),
    ("nested-pointers.rds", "the stack would not be enough"),
    ("nested-in-itself.rds", "an object cannot hold itself here"),
    ("huge-symbols.rds", "more memory than one file may use"),
    ("huge-sequence.rds", "more memory than one file may use"),
];

/// Reads a file and compares it with what R sees in it. Vectors of more than
/// `largest` elements are left out at first, then read alone.
fn check(file: &str, case: &Json, largest: u64) -> Result<(), String> {
    let content = content(file);
    let document =
        rdata::read(|| Ok(content.as_slice()), largest, 0).map_err(|e| format!(": {e}"))?;
    let expected = json(case["expected"].as_str().expect("the values"));
    let not_known = compare::compare(&expected, &document, &content)?;
    let known = NOT_KNOWN.iter().find(|(name, _)| file.ends_with(name));
    let allowed = known.map_or(&[] as &[&str], |(_, texts)| texts);
    if !not_known.iter().eq(allowed) {
        return Err(format!(": the text of {not_known:?} is not known"));
    }
    Ok(())
}

fn assert_valid_files(largest: u64) {
    let cases = cases("files");
    assert_eq!(cases.len(), VALID);
    let failures: Vec<String> = cases
        .iter()
        .filter_map(|(file, case)| {
            let failure = check(file, case, largest).err()?;
            Some(format!("{file}{failure}"))
        })
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn valid_files_are_identical_to_r() {
    assert_valid_files(u64::MAX);
}

#[test]
fn vectors_read_on_demand_are_identical_to_r() {
    assert_valid_files(0);
}

/// In any order, and with several parts of the same vector.
#[test]
fn many_vectors_can_be_read_at_once() {
    for (file, _) in cases("files") {
        let content = content(&file);
        let document = rdata::read(|| Ok(content.as_slice()), 0, 0).expect("a valid file");
        let mut parts = Vec::new();
        for vector in skipped::skipped(&document) {
            let middle = vector.len / 2;
            parts.extend([(vector, 0..middle), (vector, middle..vector.len)]);
        }
        parts.reverse();
        let read = |parts| {
            let values = document.read_vectors(content.as_slice(), parts);
            values.expect("the values")
        };
        for (part, together) in parts.iter().zip(read(&parts)) {
            let alone = read(std::slice::from_ref(part)).remove(0);
            assert_eq!(format!("{together:?}"), format!("{alone:?}"), "{file}");
        }
    }
}

/// Keeping vectors changes neither the objects nor the errors of a file.
fn assert_same(kept: &rdata::Result<Document>, document: &rdata::Result<Document>) {
    match (kept, document) {
        (Ok(kept), Ok(document)) => {
            let text = |x: &Document| format!("{:?} {:?}", x.root, x.environments);
            assert_eq!(text(kept), text(document));
        }
        (Err(kept), Err(error)) => assert_eq!(kept.to_string(), error.to_string()),
        _ => panic!("{:?} {:?}", kept.as_ref().err(), document.as_ref().err()),
    }
}

/// The vectors kept while reading are those that the file gives afterwards, and
/// the file is only needed for the others.
#[test]
fn kept_vectors_are_those_of_the_file() {
    let mut count = 0;
    for (file, _) in cases("files") {
        let content = content(&file);
        let read = |room| rdata::read(|| Ok(content.as_slice()), 0, room);
        let kept = read(usize::MAX);
        assert_same(&kept, &read(0));
        let document = kept.expect("a valid file");
        for vector in skipped::skipped(&document) {
            let all = [(vector, 0..vector.len)];
            let kept = document.kept.iter().find(|x| x.0 == vector.offset);
            if let Some((_, values)) = kept {
                let read = document.read_vectors(content.as_slice(), &all);
                let read = read.expect("the values").remove(0);
                assert_eq!(format!("{values:?}"), format!("{read:?}"), "{file}");
                count += 1;
            } else if !document.is_partial {
                let read = document.read_vectors(std::io::empty(), &all);
                assert!(read.is_ok(), "{file}: {read:?}");
            }
        }
    }
    assert!(count > 1000, "only {count} vectors");
}

/// Crashing on a hostile file, or showing other values than R, is not fine.
/// Refusing it is, but not by accident: see `REFUSED`.
#[test]
fn hostile_files_are_refused_or_identical_to_r() {
    with_limits("hostile_files_are_refused_or_identical_to_r", || {
        let cases = cases("hostile");
        assert_eq!(cases.len(), HOSTILE);
        for (file, case) in cases {
            for largest in [u64::MAX, 0] {
                println!("{file}, vectors up to {largest}");
                in_time(|| hostile(&file, &case, largest));
            }
        }
    });
}

fn hostile(file: &str, case: &Json, largest: u64) {
    let opens = case["r"] == "opens";
    let refused = REFUSED.iter().find(|(name, _)| file.ends_with(name));
    let content = content(file);
    match rdata::read(|| Ok(content.as_slice()), largest, 0) {
        Err(error) => {
            println!("  {error}");
            assert!(!opens || refused.is_some(), "R opens this file");
            assert!(error.to_string().len() < 500, "the message is too long");
            let is_huge = file.contains("huge-");
            assert!(
                is_huge || !matches!(error, Error::TooLarge | Error::OutOfMemory),
                "not that large"
            );
        }
        Ok(document) => {
            // Without its long vectors, a file may be small enough, or in order.
            let vectors = skipped::skipped(&document);
            assert!(refused.is_none() || !vectors.is_empty(), "{refused:?}");
            if opens && case["expected"].is_string() {
                check(file, case, largest).expect("the values that R sees");
            }
            let read = |x: &Skipped| document.read_vectors(content.as_slice(), &[(x, 0..x.len)]);
            let is_right = opens || vectors.into_iter().any(|vector| read(vector).is_err());
            assert!(is_right, "R refuses this file");
        }
    }
}

#[test]
fn damaged_files_do_not_crash() {
    with_limits("damaged_files_do_not_crash", || {
        for (file, _) in cases("files") {
            println!("{file}");
            for copy in damage::copies(&content(&file), 200) {
                in_time(|| read_damaged(&copy));
            }
        }
    });
}

/// Reads a file as a whole, then without its vectors, then parts of three of
/// them.
fn read_damaged(file: &[u8]) {
    let read = |largest, room| rdata::read(|| Ok(file), largest, room);
    drop(read(u64::MAX, 0));
    let (kept, document) = (read(0, usize::MAX), read(0, 0));
    assert_same(&kept, &document);
    let Ok(document) = document else {
        return;
    };
    let vectors = skipped::skipped(&document);
    let last = vectors.len().saturating_sub(1);
    for vector in [0, last / 2, last].iter().filter_map(|&i| vectors.get(i)) {
        let n = vector.len;
        for range in [0..100, n.saturating_sub(100)..n, n..0] {
            drop(document.read_vectors(file, &[(vector, range)]));
        }
    }
}
