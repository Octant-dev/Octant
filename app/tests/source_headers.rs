//! # Source Header Check
//!
//! Enforces the file-header standard (`docs/DOCUMENTATION.md`) on every Rust
//! source file in the workspace, so the standard stays accurate.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/tests/source_headers.rs` | Tests | Arturo de los Rios | 2026-10-30 |
//!
//! ## Interface
//!
//! | Test | Checks |
//! |---|---|
//! | `every_source_file_has_a_standard_header` | each file under `app/src`, `app/tests`, `origin/src`, `origin/benches`, `fuzz/fuzz_targets`, `tools/octant-sim/src` and `tools/octant-sim/tests` opens with a `//!` header that has a title, the metadata table with its own path, and the `Interface`, `Dependencies` and `Copyright` sections in order, and no `Revision history` section (git keeps the history) |
//! | `every_crate_root_links_its_modules` | the header of `app/src/lib.rs` and `origin/src/lib.rs` links every module of its crate, so the module map in the documentation cannot go stale |
//! | `module_paths_follow_the_file_layout` | the helper that turns a file path into its module path |
//! | `the_checker_rejects_a_bare_header`, `the_checker_rejects_a_revision_history` | the checker itself fails on a header that breaks the standard |
//!
//! Every failing file is reported at once, with the reason.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `std` only (reads the files from disk) |
//! | Used by | `cargo test`, on every platform |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

// This whole file is test code: an unreadable source tree should fail the
// test loudly, and clippy's test exemption covers only `#[test]` functions,
// not the helpers they call.
#![allow(clippy::expect_used)]

use std::fs;
use std::path::{Path, PathBuf};

/// Directories whose `.rs` files must carry the header, relative to the
/// repository root.
const CHECKED_DIRECTORIES: [&str; 7] = [
    "app/src",
    "app/tests",
    "origin/src",
    "origin/benches",
    "fuzz/fuzz_targets",
    "tools/octant-sim/src",
    "tools/octant-sim/tests",
];

/// Source directories of the crates whose root header must link every module.
const CRATE_SOURCES: [&str; 2] = ["app/src", "origin/src"];

/// Required sections, in the order they must appear.
const REQUIRED_SECTIONS: [&str; 3] = [
    "//! ## Interface",
    "//! ## Dependencies",
    "//! ## Copyright",
];

/// A section the standard no longer allows: file history lives in git.
const RETIRED_SECTION: &str = "//! ## Revision history";

/// Header row of the metadata table.
const METADATA_HEADER: &str = "//! | File | Component | Author | Created |";

/// Returns the repository root: the parent of this crate's manifest.
fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the app crate lives one level below the repository root")
        .to_path_buf()
}

/// Appends every `.rs` file under `directory`, recursively, to `files`.
fn collect_rust_files(directory: &Path, files: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(directory).expect("source directory is readable") {
        let path = entry.expect("directory entry is readable").path();
        if path.is_dir() {
            collect_rust_files(&path, files);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
}

/// Returns the leading block of `//!` lines of `source`.
fn header_lines(source: &str) -> Vec<&str> {
    source
        .lines()
        .take_while(|line| line.starts_with("//!"))
        .collect()
}

/// Returns every way `header` falls short of the standard, for the file at
/// `relative_path` (repository-relative, `/`-separated).
fn header_problems(relative_path: &str, header: &[&str]) -> Vec<String> {
    let mut problems = Vec::new();
    if !header
        .first()
        .is_some_and(|line| line.starts_with("//! # "))
    {
        problems.push("does not open with a `//! # <Title>` line".to_owned());
    }
    if !header.contains(&METADATA_HEADER) {
        problems.push("has no `| File | Component | Author | Created |` table".to_owned());
    }
    let file_cell = format!("//! | `{relative_path}` |");
    if !header.iter().any(|line| line.starts_with(&file_cell)) {
        problems.push(format!(
            "metadata table does not name the file as `{relative_path}`"
        ));
    }

    let mut cursor = 0;
    for section in REQUIRED_SECTIONS {
        match header[cursor..].iter().position(|line| *line == section) {
            Some(offset) => cursor += offset + 1,
            None => problems.push(format!("missing or out-of-order section `{section}`")),
        }
    }

    if header.contains(&RETIRED_SECTION) {
        problems.push("has a `Revision history` section; git keeps the history".to_owned());
    }
    problems
}

#[test]
fn every_source_file_has_a_standard_header() {
    let root = repository_root();
    let mut files = Vec::new();
    for directory in CHECKED_DIRECTORIES {
        collect_rust_files(&root.join(directory), &mut files);
    }
    files.sort();
    assert!(
        files.len() > 30,
        "expected the whole workspace, found {} files",
        files.len()
    );

    let mut failures = Vec::new();
    for path in &files {
        let relative = path
            .strip_prefix(&root)
            .expect("file is inside the repository")
            .to_string_lossy()
            .replace('\\', "/");
        let source = fs::read_to_string(path).expect("source file is readable UTF-8");
        for problem in header_problems(&relative, &header_lines(&source)) {
            failures.push(format!("{relative}: {problem}"));
        }
    }
    assert!(
        failures.is_empty(),
        "{} header problem(s); see docs/DOCUMENTATION.md:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// Returns the module path (`ui::regions::top_bar`) of the file at
/// `path_in_src`, relative to its crate's `src` directory and `/`-separated,
/// or `None` for files that are not documented modules: the crate roots and
/// the test-only `tests` module.
fn module_path(path_in_src: &str) -> Option<String> {
    let stem = path_in_src.strip_suffix(".rs")?;
    if matches!(stem, "lib" | "main" | "tests") || stem.starts_with("tests/") {
        return None;
    }
    let stem = stem.strip_suffix("/mod").unwrap_or(stem);
    Some(stem.replace('/', "::"))
}

#[test]
fn every_crate_root_links_its_modules() {
    let root = repository_root();
    let mut missing = Vec::new();
    for source_directory in CRATE_SOURCES {
        let directory = root.join(source_directory);
        let mut files = Vec::new();
        collect_rust_files(&directory, &mut files);
        files.sort();
        let crate_root = fs::read_to_string(directory.join("lib.rs")).expect("lib.rs is readable");
        let header = header_lines(&crate_root).join("\n");
        for file in files {
            let within = file
                .strip_prefix(&directory)
                .expect("file is inside its source directory")
                .to_string_lossy()
                .replace('\\', "/");
            if let Some(module) = module_path(&within) {
                if !header.contains(&format!("[`{module}`]")) {
                    missing.push(format!(
                        "{source_directory}/lib.rs does not link the module `{module}`"
                    ));
                }
            }
        }
    }
    assert!(
        missing.is_empty(),
        "{} module(s) missing from a crate root header; see docs/DOCUMENTATION.md:\n{}",
        missing.len(),
        missing.join("\n")
    );
}

#[test]
fn module_paths_follow_the_file_layout() {
    assert_eq!(module_path("cli.rs").as_deref(), Some("cli"));
    assert_eq!(module_path("ui/mod.rs").as_deref(), Some("ui"));
    assert_eq!(
        module_path("ui/regions/top_bar.rs").as_deref(),
        Some("ui::regions::top_bar")
    );
    assert_eq!(module_path("lib.rs"), None);
    assert_eq!(module_path("main.rs"), None);
    assert_eq!(module_path("tests/mod.rs"), None);
}

#[test]
fn the_checker_rejects_a_bare_header() {
    let problems = header_problems("app/src/example.rs", &["//! # Example", "//!", "//! Text."]);
    assert_eq!(problems.len(), 5, "{problems:#?}");
}

#[test]
fn the_checker_rejects_a_revision_history() {
    let header = [
        "//! # Example",
        "//! | File | Component | Author | Created |",
        "//! | `app/src/example.rs` | UI | Arturo de los Rios | 2026-10-30 |",
        "//! ## Interface",
        "//! ## Dependencies",
        "//! ## Revision history",
        "//! ## Copyright",
    ];
    let problems = header_problems("app/src/example.rs", &header);
    assert_eq!(problems.len(), 1, "{problems:#?}");
}
