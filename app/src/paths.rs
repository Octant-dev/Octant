//! # Paths
//!
//! The one place that reads a resolved Windows path the way a person does:
//! the extended-length prefixes that resolving adds are removed. Both what
//! the interface shows (`ui::format::path`) and what a workspace file saves
//! (`workspace_file`) use it, so they cannot drift apart.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/paths.rs` | Shared | Arturo de los Rios | 2026-11-18 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`file_name`] | fn | the file name of a path, for messages |
//! | [`without_extended_prefix`] | fn | the extended-length prefix of a resolved Windows path removed (a drive path or a share); any other text is unchanged |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `std` only |
//! | Used by | [`crate::ui::format`] (paths shown), [`crate::workspace_file`] (paths saved) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use std::path::Path;

/// Returns the file name of `path`, for messages; the whole path when it has
/// none.
pub(crate) fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// Returns `text` without Windows' extended-length prefix (`\\?\C:\…`,
/// `\\?\UNC\server\…`), which resolving a path adds.
pub(crate) fn without_extended_prefix(text: &str) -> String {
    if let Some(share) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{share}")
    } else if let Some(local) = text.strip_prefix(r"\\?\") {
        local.to_owned()
    } else {
        text.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_prefixes_go_and_other_text_stays() {
        assert_eq!(
            without_extended_prefix(r"\\?\C:\data\run.csv"),
            r"C:\data\run.csv"
        );
        assert_eq!(
            without_extended_prefix(r"\\?\UNC\server\share\run.csv"),
            r"\\server\share\run.csv"
        );
        assert_eq!(without_extended_prefix("data/run.csv"), "data/run.csv");
    }
}
