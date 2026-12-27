//! # Layer Check
//!
//! Holds the app's layers apart (`docs/ARCHITECTURE.md`, decisions D2 and
//! D16): the state is data and rules, with no window, no file and no clock,
//! and the interface reads it and asks, with no file and no thread of its own.
//! The core needs no check here: its crate does not depend on the app or egui.
//! One thing crosses on purpose: the state holds the cell of a terminal in its
//! own window (`crate::terminal_window`), which both windows' frames lock.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/tests/layers.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Test | Checks |
//! |---|---|
//! | `each_layer_names_only_what_it_may` | no line of code under a layer's folder names anything its [`Layer`] forbids; comments and test code are left out |
//! | `the_checker_finds_a_forbidden_name_in_code_only` | the checker itself: it reports a line of code, and passes a comment, a test module, a test-only statement and a longer word |
//!
//! Every line at fault is reported at once, with the reason.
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

/// What the code of one layer may not name.
struct Layer {
    /// The folder of the layer, relative to `app/src`.
    folder: &'static str,
    /// The names it may not use, each with why.
    forbidden: &'static [(&'static str, &'static str)],
}

/// Why a layer may not touch the disk.
const NO_DISK: &str = "reading and writing files is the work of `files` and `live`";
/// Why a layer may not name the runtimes.
const NO_RUNTIME: &str = "the layers above know the state and the interface, never the reverse";

/// The layers and their rules.
const LAYERS: [Layer; 3] = [
    Layer {
        folder: "state",
        forbidden: &[
            ("egui", "the state is drawn, it does not draw"),
            (
                "crate::ui",
                "the interface reads the state, never the reverse",
            ),
            ("crate::theme", "colors belong to the interface"),
            ("crate::app", NO_RUNTIME),
            ("crate::files", NO_RUNTIME),
            ("crate::live", NO_RUNTIME),
            ("crate::settings", NO_RUNTIME),
            ("crate::devices", NO_RUNTIME),
            ("std::fs", NO_DISK),
            ("canonicalize", NO_DISK),
            ("std::thread", "the state starts no work"),
            ("std::env", "what the state holds comes in by its functions"),
            ("Instant::now", "a time comes in as an argument"),
            ("SystemTime::now", "a time comes in as an argument"),
        ],
    },
    Layer {
        folder: "ui",
        forbidden: &[
            ("crate::app", NO_RUNTIME),
            ("crate::files", NO_RUNTIME),
            (
                "&mut AppState",
                "a view asks with an `Intent`, and the reducer changes the state",
            ),
            ("std::fs", NO_DISK),
            ("canonicalize", NO_DISK),
            ("UdpSocket", "a connection is the work of `live`"),
        ],
    },
    Layer {
        folder: "theme",
        forbidden: &[
            ("crate::app", NO_RUNTIME),
            (
                "crate::ui",
                "the interface uses the theme, never the reverse",
            ),
            ("crate::files", NO_RUNTIME),
            ("std::fs", NO_DISK),
        ],
    },
];

/// Appends every Rust file under `directory`, recursively, to `files`, but
/// those that hold only tests.
fn collect_code(directory: &Path, files: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(directory).expect("source directory is readable") {
        let path = entry.expect("directory entry is readable").path();
        let is = |name: &str| path.file_stem().is_some_and(|stem| stem == name);
        if is("tests") || is("testing") {
            continue;
        }
        if path.is_dir() {
            collect_code(&path, files);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
}

/// Returns the lines of `source` that are built into the app, with their
/// numbers from 1: no comment, and nothing that `#[cfg(test)]` marks.
fn built_lines(source: &str) -> Vec<(usize, &str)> {
    let mut built = Vec::new();
    // The indentation of the item only tests build, until its last line.
    let mut skipped: Option<usize> = None;
    let mut marked = false;
    for (number, line) in (1..).zip(source.lines()) {
        let code = line.trim_start();
        let indent = line.len() - code.len();
        if let Some(of) = skipped {
            if indent == of && code.starts_with(['}', ')', ']']) {
                skipped = None;
            }
            continue;
        }
        if code.is_empty() || code.starts_with("//") {
            continue;
        }
        if code == "#[cfg(test)]" {
            marked = true;
        } else if marked {
            // Another attribute of the same item leaves the mark standing.
            if !code.starts_with("#[") {
                marked = false;
                if !code.ends_with(';') && !code.ends_with('}') && !code.ends_with(',') {
                    skipped = Some(indent);
                }
            }
        } else {
            built.push((number, line));
        }
    }
    built
}

/// Returns whether `line` names `name` as a word or a path of its own, not as
/// a part of a longer word.
fn names(line: &str, name: &str) -> bool {
    let part = |c: char| c.is_alphanumeric() || c == '_';
    line.match_indices(name).any(|(at, found)| {
        let before = line[..at].chars().next_back();
        let after = line[at + found.len()..].chars().next();
        !before.is_some_and(part) && !after.is_some_and(part)
    })
}

/// Returns what the code `source` of the file at `path` names against the
/// rules of `layer`.
fn faults(layer: &Layer, path: &str, source: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (number, line) in built_lines(source) {
        for (name, why) in layer.forbidden {
            if names(line, name) {
                found.push(format!("{path}:{number}: `{name}`: {why}"));
            }
        }
    }
    found
}

#[test]
fn each_layer_names_only_what_it_may() {
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = Vec::new();
    for layer in &LAYERS {
        let mut files = Vec::new();
        collect_code(&sources.join(layer.folder), &mut files);
        assert!(!files.is_empty(), "no source under {}", layer.folder);
        for file in files {
            let source = fs::read_to_string(&file).expect("source file is readable");
            let path = file.strip_prefix(&sources).unwrap_or(&file);
            found.extend(faults(layer, &path.display().to_string(), &source));
        }
    }
    assert!(found.is_empty(), "\n{}", found.join("\n"));
}

#[test]
fn the_checker_finds_a_forbidden_name_in_code_only() {
    let layer = Layer {
        folder: "state",
        forbidden: &[("egui", "why"), ("Instant::now", "why")],
    };
    let source = "//! egui in a comment\n\
                  use eframe::egui;\n\
                  /// egui in a comment\n\
                  fn ours(egui_like: u8) {\n\
                  \x20   #[cfg(test)]\n\
                  \x20   let begun = Instant::now();\n\
                  \x20   let at = Instant::now();\n\
                  }\n\
                  #[cfg(test)]\n\
                  #[derive(Debug)]\n\
                  mod tests {\n\
                  \x20   use egui;\n\
                  }\n\
                  fn after() -> egui::Rect {}\n";
    assert_eq!(
        faults(&layer, "a.rs", source),
        [
            "a.rs:2: `egui`: why",
            "a.rs:7: `Instant::now`: why",
            "a.rs:14: `egui`: why"
        ]
    );
}
