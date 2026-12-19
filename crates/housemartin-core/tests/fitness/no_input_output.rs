//! The core does no input or output, and no dependency of the core does either.
//!
//! This is a fitness function. The core must run the same way inside a procedural macro at
//! compile time, inside the runner, and wrapped for another language. A file, network,
//! environment, clock, thread or async use would break that without any failing test: the code
//! would simply behave differently on another machine, or not at all inside a compiler. The core
//! is `no_std`, so the compiler refuses the standard library's input and output in the core's own
//! code. This test keeps the `no_std` guard in place and checks what the compiler cannot see: the
//! dependencies.
//!
//! A crate may join the allow-list only if it does no file, network, environment, clock, thread
//! or async use when it runs. A person reviews each new crate before it is added.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The packages that the core may pull in at run time, by name. Each does only pure computation.
const ALLOWED_PACKAGES: [&str; 9] = [
    "housemartin-core",
    "serde",
    "serde_core",
    "serde_spanned",
    "thiserror",
    "toml",
    "toml_datetime",
    "toml_parser",
    "winnow",
];

/// Text that has no place in the core's own code. Each one brings the standard library, the
/// environment, a file or an async runtime in by a way that `no_std` does not stop.
const FORBIDDEN_TEXT: [&str; 9] = [
    "extern crate std",
    "env!(",
    "option_env!(",
    "include!(",
    "include_str!(",
    "include_bytes!(",
    "async fn",
    "async move",
    ".await",
];

#[test]
fn core_does_no_input_or_output() {
    let core = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut problems = Vec::new();
    problems.extend(guard_problems(core));
    problems.extend(forbidden_text_problems(core));
    problems.extend(dependency_problems(core));
    assert!(
        problems.is_empty(),
        "the core must do no input or output:\n{}",
        problems.join("\n")
    );
}

/// `lib.rs` keeps the two lines that make the compiler refuse input and output and unsafe code.
fn guard_problems(core: &Path) -> Vec<String> {
    let lib = core.join("src/lib.rs");
    let text = match fs::read_to_string(&lib) {
        Ok(text) => text,
        Err(error) => return vec![format!("{lib:?} cannot be read: {error}")],
    };
    ["#![no_std]", "#![forbid(unsafe_code)]"]
        .into_iter()
        .filter(|line| !text.lines().any(|candidate| candidate.trim() == *line))
        .map(|line| format!("{lib:?} must hold the line {line}"))
        .collect()
}

fn forbidden_text_problems(core: &Path) -> Vec<String> {
    let mut files = Vec::new();
    if let Err(error) = rust_files(&core.join("src"), &mut files) {
        return vec![format!("the source of the core cannot be read: {error}")];
    }
    let mut problems = Vec::new();
    for file in files {
        let text = match fs::read_to_string(&file) {
            Ok(text) => text,
            Err(error) => {
                problems.push(format!("{file:?} cannot be read: {error}"));
                continue;
            }
        };
        problems.extend(
            FORBIDDEN_TEXT
                .into_iter()
                .filter(|forbidden| text.contains(forbidden))
                .map(|forbidden| format!("{file:?} holds `{forbidden}`")),
        );
    }
    problems
}

fn rust_files(folder: &Path, files: &mut Vec<PathBuf>) -> io::Result<()> {
    for item in fs::read_dir(folder)? {
        let path = item?.path();
        if path.is_dir() {
            rust_files(&path, files)?;
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
    Ok(())
}

/// Lists what the core depends on when it runs, for every platform, and checks each package.
fn dependency_problems(core: &Path) -> Vec<String> {
    let output = Command::new(env!("CARGO"))
        .arg("tree")
        .arg("--manifest-path")
        .arg(core.join("Cargo.toml"))
        .args(["--package", "housemartin-core"])
        // Only what runs with the core counts. Procedural macros run inside the compiler.
        .args(["--edges", "normal,no-proc-macro"])
        // Every platform counts, so a dependency that only Windows needs is checked too.
        .args(["--target", "all", "--no-dedupe", "--prefix", "none"])
        .args(["--format", "{p}|{f}", "--frozen"])
        .output();
    let output = match output {
        Ok(output) => output,
        Err(error) => return vec![format!("cargo tree could not start: {error}")],
    };
    if !output.status.success() {
        return vec![format!(
            "cargo tree failed. If a dependency for another platform is not downloaded, run `cargo fetch --locked` first.\n{}",
            String::from_utf8_lossy(&output.stderr)
        )];
    }
    let mut problems = Vec::new();
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let Some((package, features)) = line.rsplit_once('|') else {
            problems.push(format!(
                "cargo tree printed a line this test cannot read: {line}"
            ));
            continue;
        };
        let name = package.split(' ').next().unwrap_or_default();
        if !ALLOWED_PACKAGES.contains(&name) {
            problems.push(format!(
                "the core depends on `{name}`, which is not on the allow-list of this test"
            ));
        }
        if features.split(',').any(|feature| feature == "std") {
            problems.push(format!("the core turns on the `std` feature of `{name}`"));
        }
    }
    problems
}
