//! # Documentation Navigation
//!
//! Keeps the file tree in the sidebar of the generated documentation
//! (`docs/rustdoc/navigation.html`) in step with the source files, so a new or
//! renamed module appears in the tree without anyone editing it.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/tests/docs_navigation.rs` | Tests | Arturo de los Rios | 2026-11-07 |
//!
//! ## Interface
//!
//! | Test | Checks |
//! |---|---|
//! | `navigation_lists_every_module` | the generated block in `navigation.html` matches the modules of `app/src` and `origin/src`; set `UPDATE_DOCS_NAVIGATION=true` to rewrite it |
//! | `module_paths_follow_the_file_layout` | a file path maps to the module path rustdoc uses |
//! | `summaries_are_the_first_sentence` | the tooltip text is the first sentence of a header, without markup |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `serde_json` (writes the entries), `std` (reads the files) |
//! | Used by | `cargo test`; the script in `docs/rustdoc/navigation.html` reads what this writes |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

// Test code: an unreadable source tree should fail the test loudly, and
// clippy's test exemption covers only `#[test]` functions, not their helpers.
#![allow(clippy::expect_used)]

use std::fs;
use std::path::{Path, PathBuf};

/// The crates in the tree, in display order: rustdoc name and source directory.
const CRATES: [(&str, &str); 2] = [("octant", "app/src"), ("octant_origin", "origin/src")];

/// The file the entries are written into, relative to the repository root.
const NAVIGATION_FILE: &str = "docs/rustdoc/navigation.html";

/// Line that starts the generated block.
const BEGIN: &str = "/* BEGIN GENERATED: app/tests/docs_navigation.rs */";

/// Line that ends the generated block.
const END: &str = "/* END GENERATED */";

/// Longest tooltip text, in characters.
const SUMMARY_LIMIT: usize = 140;

/// One module in the tree.
struct Entry {
    /// The rustdoc crate name, such as `octant`.
    crate_name: &'static str,
    /// The module path, such as `ui::regions`; empty for the crate root.
    module: String,
    /// The file path inside the crate's `src` directory, such as `ui/regions/mod.rs`.
    file: String,
    /// The title of the file's header.
    title: String,
    /// The first sentence of the file's header.
    summary: String,
}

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

/// Returns the module path of the file at `path_in_src` (relative to its
/// crate's `src`, `/`-separated), or `None` for files rustdoc has no page for:
/// the binary entry point and the test-only `tests` module.
fn module_path(path_in_src: &str) -> Option<String> {
    let stem = path_in_src.strip_suffix(".rs")?;
    if stem == "main" || stem == "tests" || stem.starts_with("tests/") {
        return None;
    }
    if stem == "lib" {
        return Some(String::new());
    }
    let stem = stem.strip_suffix("/mod").unwrap_or(stem);
    Some(stem.replace('/', "::"))
}

/// Returns the title and the one-sentence summary of a file's `//!` header.
fn describe(source: &str) -> (String, String) {
    let header: Vec<&str> = source
        .lines()
        .take_while(|line| line.starts_with("//!"))
        .collect();
    let title = header
        .first()
        .and_then(|line| line.strip_prefix("//! # "))
        .unwrap_or_default()
        .to_owned();
    let paragraph: Vec<&str> = header
        .iter()
        .skip(1)
        .map(|line| line.trim_start_matches("//!").trim())
        .skip_while(|line| line.is_empty())
        .take_while(|line| !line.is_empty())
        .collect();
    let text = paragraph.join(" ");
    let sentence = text
        .split_once(". ")
        .map_or(text.as_str(), |(first, _)| first);
    let plain: String = sentence
        .chars()
        .filter(|character| !matches!(character, '`' | '[' | ']'))
        .collect();
    let plain = plain.trim_end_matches('.').to_owned();
    if plain.chars().count() <= SUMMARY_LIMIT {
        return (title, plain);
    }
    let cut: String = plain.chars().take(SUMMARY_LIMIT).collect();
    let cut = cut.rsplit_once(' ').map_or(cut.as_str(), |(head, _)| head);
    (title, format!("{cut}…"))
}

/// Files of modules that rustdoc does not document (`#[doc(hidden)]`, and only
/// with a feature): a sidebar entry for them would link to no page.
const HIDDEN_FILES: [&str; 1] = ["fuzzing.rs"];

/// Returns the entries for every documented module, in tree order: per crate,
/// sorted by module path, so a parent always comes before its children.
fn collect_entries(root: &Path) -> Vec<Entry> {
    let mut entries = Vec::new();
    for (crate_name, source_directory) in CRATES {
        let directory = root.join(source_directory);
        let mut files = Vec::new();
        collect_rust_files(&directory, &mut files);
        let mut crate_entries = Vec::new();
        for path in files {
            let file = path
                .strip_prefix(&directory)
                .expect("file is inside its source directory")
                .to_string_lossy()
                .replace('\\', "/");
            let Some(module) = module_path(&file) else {
                continue;
            };
            if HIDDEN_FILES.contains(&file.as_str()) {
                continue;
            }
            let source = fs::read_to_string(&path).expect("source file is readable UTF-8");
            let (title, summary) = describe(&source);
            crate_entries.push(Entry {
                crate_name,
                module,
                file,
                title,
                summary,
            });
        }
        crate_entries.sort_by(|a, b| a.module.cmp(&b.module));
        entries.extend(crate_entries);
    }
    entries
}

/// Returns the generated block, markers included.
fn render(entries: &[Entry]) -> String {
    let lines: Vec<String> = entries
        .iter()
        .map(|entry| {
            let value = serde_json::json!({
                "crate": entry.crate_name,
                "module": entry.module,
                "file": entry.file,
                "title": entry.title,
                "summary": entry.summary,
            });
            format!("  {value},")
        })
        .collect();
    format!(
        "{BEGIN}\nwindow.OCTANT_FILES = [\n{}\n];\n{END}",
        lines.join("\n")
    )
}

/// Returns `html` with the text between the markers (inclusive) replaced by `block`.
fn replace_block(html: &str, block: &str) -> String {
    let start = html.find(BEGIN).expect("the file has the BEGIN marker");
    let end = html.find(END).expect("the file has the END marker") + END.len();
    format!("{}{block}{}", &html[..start], &html[end..])
}

#[test]
fn navigation_lists_every_module() {
    let root = repository_root();
    let path = root.join(NAVIGATION_FILE);
    let current = fs::read_to_string(&path)
        .expect("navigation.html is readable")
        .replace("\r\n", "\n");
    let updated = replace_block(&current, &render(&collect_entries(&root)));

    if std::env::var("UPDATE_DOCS_NAVIGATION").is_ok_and(|value| value == "true") {
        fs::write(&path, updated).expect("navigation.html is writable");
        return;
    }
    assert!(
        current == updated,
        "{NAVIGATION_FILE} is out of date; run \
         `UPDATE_DOCS_NAVIGATION=true cargo test -p octant --test docs_navigation`"
    );
}

#[test]
fn module_paths_follow_the_file_layout() {
    assert_eq!(module_path("lib.rs").as_deref(), Some(""));
    assert_eq!(module_path("cli.rs").as_deref(), Some("cli"));
    assert_eq!(module_path("ui/mod.rs").as_deref(), Some("ui"));
    assert_eq!(
        module_path("ui/regions/top_bar.rs").as_deref(),
        Some("ui::regions::top_bar")
    );
    assert_eq!(module_path("main.rs"), None);
    assert_eq!(module_path("tests/mod.rs"), None);
}

#[test]
fn summaries_are_the_first_sentence() {
    let source = "//! # Example\n//!\n//! Defines [`Thing`], a value. It is\n//! used elsewhere.\n//!\n//! More.\n";
    assert_eq!(
        describe(source),
        ("Example".to_owned(), "Defines Thing, a value".to_owned())
    );
}
