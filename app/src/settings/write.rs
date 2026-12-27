//! # Settings: Writing
//!
//! What a write changes: the keys whose value is another than when this window
//! last read or wrote the file, each put into the file's own table, so that all
//! else in it stays.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/settings/write.rs` | Persistence | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Key`] | enum | one value of the file |
//! | [`changed_keys`] | fn | the keys that differ between two [`Settings`] |
//! | [`put`], [`adopt`] | fn | copy the value of a key into the file's table, and into other settings |
//! | [`to_text`] | fn | the text of a table, its version first |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super`] (the values); [`super::read::FORMAT_VERSION`]; `toml` |
//! | Used by | [`super::store`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::read::FORMAT_VERSION;
use super::{FolderKind, Settings};
use std::path::Path;
use toml::{Table, Value};

/// The keys a write may change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Key {
    /// `theme`.
    Theme,
    /// `welcome_picture`.
    WelcomePicture,
    /// `live_memory_mib`.
    LiveMemory,
    /// `window.x`, `y`, `width` and `height`.
    WindowRect,
    /// `window.maximized`.
    Maximized,
    /// `recent`.
    Recent,
    /// One of `[folders]`.
    Folder(FolderKind),
}

/// Returns the keys whose value differs between `saved` and `current`.
pub(super) fn changed_keys(saved: &Settings, current: &Settings) -> Vec<Key> {
    let mut keys = Vec::new();
    if saved.theme != current.theme {
        keys.push(Key::Theme);
    }
    if saved.welcome_picture != current.welcome_picture {
        keys.push(Key::WelcomePicture);
    }
    if saved.live_memory_mib != current.live_memory_mib {
        keys.push(Key::LiveMemory);
    }
    if saved.window.rect != current.window.rect {
        keys.push(Key::WindowRect);
    }
    if saved.window.maximized != current.window.maximized {
        keys.push(Key::Maximized);
    }
    if saved.recent != current.recent {
        keys.push(Key::Recent);
    }
    for kind in FolderKind::ALL {
        if saved.folders.get(kind) != current.folders.get(kind) {
            keys.push(Key::Folder(kind));
        }
    }
    keys
}

/// Runs `change` on the table `name` of `table`, made when it is not there (or
/// is not a table).
fn with_section(table: &mut Table, name: &str, change: impl FnOnce(&mut Table)) {
    let mut section = match table.remove(name) {
        Some(Value::Table(section)) => section,
        _ => Table::new(),
    };
    change(&mut section);
    table.insert(name.to_owned(), Value::Table(section));
}

/// Puts the value of `key` of `settings` into `table`; an unset one goes.
pub(super) fn put(table: &mut Table, key: Key, settings: &Settings) {
    match key {
        Key::Theme => {
            let name = settings.theme.key().to_owned();
            table.insert("theme".to_owned(), Value::String(name));
        }
        Key::WelcomePicture => {
            let name = settings.welcome_picture.key().to_owned();
            table.insert("welcome_picture".to_owned(), Value::String(name));
        }
        Key::LiveMemory => {
            let mib = i64::try_from(settings.live_memory_mib).unwrap_or(i64::MAX);
            table.insert("live_memory_mib".to_owned(), Value::Integer(mib));
        }
        Key::WindowRect => with_section(table, "window", |window| {
            for name in ["x", "y", "width", "height"] {
                window.remove(name);
            }
            if let Some(rect) = settings.window.rect {
                for (name, value) in [
                    ("x", rect.x),
                    ("y", rect.y),
                    ("width", rect.width),
                    ("height", rect.height),
                ] {
                    window.insert(name.to_owned(), Value::Float(value));
                }
            }
        }),
        Key::Maximized => with_section(table, "window", |window| {
            window.insert(
                "maximized".to_owned(),
                Value::Boolean(settings.window.maximized),
            );
        }),
        Key::Recent => {
            let paths = settings.recent.paths().iter();
            let list = paths.map(|path| Value::String(path.to_string_lossy().into_owned()));
            table.insert("recent".to_owned(), Value::Array(list.collect()));
        }
        Key::Folder(kind) => with_section(table, "folders", |folders| {
            match settings.folders.get(kind) {
                Some(folder) => {
                    folders.insert(
                        kind.key().to_owned(),
                        Value::String(folder.to_string_lossy().into_owned()),
                    );
                }
                None => {
                    folders.remove(kind.key());
                }
            }
        }),
    }
}

/// Copies the value of `key` of `current` into `saved`.
pub(super) fn adopt(saved: &mut Settings, key: Key, current: &Settings) {
    match key {
        Key::Theme => saved.theme = current.theme,
        Key::WelcomePicture => saved.welcome_picture = current.welcome_picture,
        Key::LiveMemory => saved.live_memory_mib = current.live_memory_mib,
        Key::WindowRect => saved.window.rect = current.window.rect,
        Key::Maximized => saved.window.maximized = current.window.maximized,
        Key::Recent => saved.recent.clone_from(&current.recent),
        Key::Folder(kind) => saved
            .folders
            .set(kind, current.folders.get(kind).map(Path::to_path_buf)),
    }
}

/// Returns the text of `table`: `format_version` first, then the rest as the
/// serializer writes it.
pub(super) fn to_text(table: &Table) -> Result<String, String> {
    let mut rest = table.clone();
    rest.remove("format_version");
    let body = toml::to_string(&rest).map_err(|error| error.to_string())?;
    Ok(format!("format_version = {FORMAT_VERSION}\n{body}"))
}
