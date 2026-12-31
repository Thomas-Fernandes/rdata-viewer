//! Compares the reader with R on every file of `fixtures/`.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

mod compare;
mod damage;
mod skipped;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use rdata::{Error, Skipped};
use serde_json::Value as Json;

/// Files in `manifest.json`. All the valid ones must be read.
const VALID: usize = 769;
const HOSTILE: usize = 96;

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
const REFUSED: [(&str, &str); 14] = [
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
    ("nested-shared-code.rds", "the stack would not be enough"),
    ("nested-pointers.rds", "the stack would not be enough"),
    ("nested-in-itself.rds", "an object cannot hold itself here"),
    ("huge-symbols.rds", "more memory than one file may use"),
    ("huge-sequence.rds", "more memory than one file may use"),
];

/// Far more than any small file needs.
const LONGEST: Duration = Duration::from_secs(20);

fn fixtures() -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2);
    root.expect("the root of the repository").join("fixtures")
}

fn content(file: &str) -> Vec<u8> {
    std::fs::read(fixtures().join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
}

fn json(file: &str) -> Json {
    let content = content(file);
    let mut json = serde_json::Deserializer::from_slice(&content);
    // Calls inside functions nest a lot.
    json.disable_recursion_limit();
    let first = json.into_iter().next().expect("a value");
    first.unwrap_or_else(|e| panic!("{file}: {e}"))
}

/// The files of a section of the manifest, with their names.
fn cases(section: &str) -> Vec<(String, Json)> {
    let manifest = json("manifest.json");
    let cases = manifest[section].as_array().expect("a list of files");
    let name = |case: &Json| case["file"].as_str().expect("a file name").to_owned();
    cases.iter().map(|x| (name(x), x.clone())).collect()
}

/// Reads a file and compares it with what R sees in it. Vectors of more than
/// `largest` elements are left out at first, then read alone.
fn check(file: &str, case: &Json, largest: u64) -> Result<(), String> {
    let content = content(file);
    let document = rdata::read(content.as_slice(), largest).map_err(|e| format!(": {e}"))?;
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
                let start = Instant::now();
                hostile(&file, &case, largest);
                assert!(start.elapsed() < LONGEST, "{:?}", start.elapsed());
            }
        }
    });
}

fn hostile(file: &str, case: &Json, largest: u64) {
    let opens = case["r"] == "opens";
    let refused = REFUSED.iter().find(|(name, _)| file.ends_with(name));
    match rdata::read(content(file).as_slice(), largest) {
        Err(error) => {
            println!("  {error}");
            assert!(!opens || refused.is_some(), "R opens this file");
            assert!(error.to_string().len() < 500, "the message is too long");
            let is_huge = file.contains("huge-");
            assert!(
                is_huge || !matches!(error, Error::TooLarge),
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
            let read = |x: &Skipped| document.read_vector(content(file).as_slice(), x, 0..x.len);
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
            for copy in damage::copies(&content(&file)) {
                let start = Instant::now();
                damage::read(&copy);
                assert!(start.elapsed() < LONGEST, "{:?}", start.elapsed());
            }
        }
    });
}

/// Runs a test of this program again, alone in a process whose time and memory
/// are limited. The file that broke a limit is the last one printed.
fn with_limits(test: &str, work: fn()) {
    // WebAssembly has limits of its own.
    if cfg!(not(target_os = "linux")) || std::env::var_os("LIMITED").is_some() {
        return work();
    }
    let program = std::env::current_exe().expect("this program");
    let limits = "ulimit -c 0; ulimit -v 4194304; exec timeout -s KILL 240 \"$@\"";
    let output = Command::new("sh")
        .args(["-c", limits, "sh"])
        .arg(program)
        .args(["--exact", test, "--nocapture"])
        .env("LIMITED", "1")
        // What WebAssembly is given: see `.cargo/config.toml`.
        .env("RUST_MIN_STACK", (8 << 20).to_string())
        .output()
        .expect("a process");
    let text = String::from_utf8_lossy(&output.stdout);
    let done = output.status.success() && text.contains("1 passed");
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(done, "{}\n{text}\n{errors}", output.status);
}
