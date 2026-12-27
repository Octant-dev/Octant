//! # Requirement Traces
//!
//! Checks that the tests, the files and the requirements a requirement names
//! still exist, so that nothing renamed or removed leaves one pointing at
//! nothing.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/tests/requirement_traces.rs` | Tests | Arturo de los Rios | 2026-12-22 |
//!
//! ## Interface
//!
//! | Test | Checks |
//! |---|---|
//! | `every_test_a_requirement_names_exists` | each test named after a file in the `VERIFIED_BY` of a requirement in `requirements/` that is not obsolete is a function of that file |
//! | `every_component_and_link_of_a_requirement_exists` | each file a low-level requirement gives as its component is there, so is each requirement one derives from, and no two have the same id |
//! | `names_are_read_after_the_file_they_are_in` | the readers of a field and of a `VERIFIED_BY` |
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

// This whole file is test code: an unreadable tree should fail the test
// loudly, and clippy's test exemption does not cover helpers.
#![allow(clippy::expect_used)]

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

/// The root of the repository.
fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the app crate lives one level below the repository root")
}

/// Returns the id and the text of every item of the `.sdoc` files whose name
/// starts with `prefix`.
fn items(prefix: &str) -> Vec<(String, String)> {
    let folder = root().join("requirements");
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).expect("requirements directory is readable") {
        let path = entry.expect("directory entry is readable").path();
        let name = path.file_name().expect("a file name").to_string_lossy();
        let is_document = path
            .extension()
            .is_some_and(|extension| extension == "sdoc");
        if is_document && name.starts_with(prefix) {
            let text = fs::read_to_string(&path).expect("requirements are readable UTF-8");
            for item in text.split("\n[REQUIREMENT]\n").skip(1) {
                let id = field(item, "UID").expect("a requirement has an id");
                found.push((id.to_owned(), item.to_owned()));
            }
        }
    }
    found.sort();
    found
}

/// Returns the text of the field `name` of `item`: the rest of its line, or
/// the lines between `>>>` and `<<<`.
fn field<'a>(item: &'a str, name: &str) -> Option<&'a str> {
    let start = format!("{name}: ");
    let mut offset = 0;
    let mut in_block = false;
    for line in item.split_inclusive('\n') {
        offset += line.len();
        if in_block {
            in_block = line.trim_end() != "<<<";
        } else if let Some(value) = line.strip_prefix(start.as_str()) {
            return if value.trim_end() == ">>>" {
                item[offset..].split("\n<<<").next()
            } else {
                Some(value.trim_end())
            };
        } else {
            in_block = line.trim_end().ends_with(": >>>");
        }
    }
    None
}

/// Returns whether `word` is written as this repository names its tests:
/// lower case, with two underscores or more.
fn is_test_name(word: &str) -> bool {
    word.matches('_').count() >= 2
        && word
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// Returns each test the `VERIFIED_BY` of `item` names, with the file named
/// before it.
fn traced_tests(item: &str) -> Vec<(String, String)> {
    let Some(section) = field(item, "VERIFIED_BY") else {
        return Vec::new();
    };
    let mut file = None;
    let mut found = Vec::new();
    for word in section.split_whitespace() {
        let word = word.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '_');
        let is_rust = Path::new(word)
            .extension()
            .is_some_and(|extension| extension == "rs");
        if is_rust && word.contains('/') {
            file = Some(word.to_owned());
        } else if is_test_name(word) {
            if let Some(file) = &file {
                found.push((file.clone(), word.to_owned()));
            }
        }
    }
    found
}

#[test]
fn every_test_a_requirement_names_exists() {
    let mut sources: HashMap<String, Option<String>> = HashMap::new();
    let mut checked = 0;
    let mut missing = Vec::new();
    for (id, item) in items("llr-") {
        if field(&item, "STATUS") == Some("Obsolete") {
            continue;
        }
        for (file, test) in traced_tests(&item) {
            checked += 1;
            let source = sources
                .entry(file.clone())
                .or_insert_with(|| fs::read_to_string(root().join(&file)).ok());
            let exists = source
                .as_ref()
                .is_some_and(|source| source.contains(&format!("fn {test}(")));
            if !exists {
                missing.push(format!("{id}: {file} has no test {test}"));
            }
        }
    }
    assert!(checked > 1_000, "only {checked} traces were read");
    assert!(
        missing.is_empty(),
        "{} requirement(s) name a test that is not there:\n{}",
        missing.len(),
        missing.join("\n")
    );
}

#[test]
fn every_component_and_link_of_a_requirement_exists() {
    let all = items("");
    let ids: HashSet<&str> = all.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(ids.len(), all.len(), "two requirements have the same id");
    let mut checked = 0;
    let mut missing = Vec::new();
    for (id, item) in &all {
        for line in item.lines() {
            if let Some(target) = line.strip_prefix("  VALUE: ") {
                checked += 1;
                if !ids.contains(target.trim()) {
                    missing.push(format!("{id} derives from {target}"));
                }
            }
        }
        if let Some(files) = field(item, "COMPONENT") {
            checked += 1;
            let gone = files.split(',').map(str::trim);
            let gone = gone.filter(|file| !root().join(file).exists());
            missing.extend(gone.map(|file| format!("{id} is of {file}")));
        }
    }
    assert!(checked > 2_000, "only {checked} lines were read");
    assert!(
        missing.is_empty(),
        "these are not there:\n{}",
        missing.join("\n")
    );
}

#[test]
fn names_are_read_after_the_file_they_are_in() {
    let item =
        "UID: LLR-1\nSTATEMENT: >>>\nIt shall do_one_thing.\nVERIFIED_BY: not_this_one\n<<<\n\
                VERIFIED_BY: >>>\napp/src/a.rs: the_first_holds, the_second_holds. \
                origin/src/b.rs property test:\na_third_one (run with `--x`).\n<<<\n\
                RELATIONS:\n- TYPE: Parent\n  VALUE: nor_this_one\n";
    assert_eq!(field(item, "UID"), Some("LLR-1"));
    assert_eq!(field(item, "COMMENT"), None);
    let expected = [
        ("app/src/a.rs", "the_first_holds"),
        ("app/src/a.rs", "the_second_holds"),
        ("origin/src/b.rs", "a_third_one"),
    ]
    .map(|(file, test)| (file.to_owned(), test.to_owned()));
    assert_eq!(traced_tests(item), expected);
}
