//! What the tests of several crates share: the files of `fixtures/`, and limits.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use serde_json::Value as Json;

fn fixtures() -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2);
    root.expect("the root of the repository").join("fixtures")
}

pub fn content(file: &str) -> Vec<u8> {
    std::fs::read(fixtures().join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
}

pub fn json(file: &str) -> Json {
    let content = content(file);
    let mut json = serde_json::Deserializer::from_slice(&content);
    // Calls inside functions nest a lot.
    json.disable_recursion_limit();
    let first = json.into_iter().next().expect("a value");
    first.unwrap_or_else(|e| panic!("{file}: {e}"))
}

/// The files of a section of the manifest, with their names.
pub fn cases(section: &str) -> Vec<(String, Json)> {
    let manifest = json("manifest.json");
    let cases = manifest[section].as_array().expect("a list of files");
    let name = |case: &Json| case["file"].as_str().expect("a file name").to_owned();
    cases.iter().map(|x| (name(x), x.clone())).collect()
}

/// Far more than any small file needs.
const LONGEST: Duration = Duration::from_secs(20);

/// Fails when this takes too long.
pub fn in_time(work: impl FnOnce()) {
    let start = Instant::now();
    work();
    assert!(start.elapsed() < LONGEST, "{:?}", start.elapsed());
}

/// Runs a test of this program again, alone in a process whose time and memory
/// are limited. The file that broke a limit is the last one printed.
pub fn with_limits(test: &str, work: fn()) {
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
