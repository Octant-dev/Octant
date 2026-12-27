//! # Settings: Store Tests
//!
//! The file through a whole session: read, written, damaged, newer, and shared
//! by two windows.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/settings/store/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | round trips; what is kept, set aside, clamped and told; two windows; a write that fails |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::Store`]; `crate::tests::Folder` |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::settings::{Folders, WindowRect, WindowSettings, FILE_NAME};
use crate::state::live::MIN_LIVE_MIB;
use crate::state::{ColorScheme, RecentFiles, WelcomePicture};
use crate::tests::Folder;

/// A ceiling of 8 GiB, for tests.
const CEILING: u64 = 8192;

/// Opens the file `text` in a fresh folder, and returns the folder, the
/// file's path, the store, the settings read and the notes.
fn opened(name: &str, text: &str) -> (Folder, PathBuf, Store, Settings, Vec<Note>) {
    let folder = Folder::new(name);
    let path = folder.file(FILE_NAME, text);
    let (store, settings, notes) = Store::open(Some(path.clone()), CEILING);
    (folder, path, store, settings, notes)
}

/// Returns a settings value with every field away from its default.
fn everything() -> Settings {
    Settings {
        theme: ColorScheme::Light,
        welcome_picture: WelcomePicture::Ascent,
        live_memory_mib: 2048,
        window: WindowSettings {
            rect: Some(WindowRect {
                x: 120.0,
                y: 80.0,
                width: 1600.0,
                height: 900.0,
            }),
            maximized: false,
        },
        folders: Folders {
            open: Some(PathBuf::from("/data/open")),
            workspace: Some(PathBuf::from("/data/workspace")),
            export: Some(PathBuf::from("/data/export")),
            terminal: Some(PathBuf::from("/data/terminal")),
            picture: None,
            template: Some(PathBuf::from("/data/templates")),
        },
        recent: RecentFiles::new([PathBuf::from("/data/run.csv")]),
    }
}

#[test]
fn every_field_round_trips_through_the_file() {
    let folder = Folder::new("settings-round-trip");
    let path = folder.0.join("octant").join(FILE_NAME);
    let (mut store, settings, notes) = Store::open(Some(path.clone()), CEILING);
    assert_eq!(settings, Settings::default());
    assert!(notes.is_empty());
    assert!(store.save(&everything()).is_empty());
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.starts_with("format_version = 1\n"), "{text}");

    let (_, again, notes) = Store::open(Some(path), CEILING);
    assert_eq!(again, everything());
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn no_file_gives_the_defaults_and_writes_nothing_until_a_change() {
    let folder = Folder::new("settings-none");
    let path = folder.0.join(FILE_NAME);
    let (mut store, settings, notes) = Store::open(Some(path.clone()), CEILING);
    assert_eq!(settings.theme, ColorScheme::Dark);
    assert_eq!(settings.live_memory_mib, 1024);
    assert!(settings.window.maximized && settings.window.rect.is_none());
    assert_eq!(settings.folders, Folders::default());
    assert!(notes.is_empty());
    assert!(store.save(&settings).is_empty());
    assert!(!path.exists(), "nothing changed, so nothing is written");
}

#[test]
fn a_store_with_no_path_reads_and_writes_nothing() {
    let mut store = Store::none();
    assert!(!store.has_file());
    assert!(store.save(&everything()).is_empty());
}

#[test]
fn unknown_keys_are_used_never_written_and_said_once() {
    let text = "format_version = 1\ntheme = \"light\"\nfuture = 3\n[window]\nmaximized = false\nglow = true\n";
    let (_folder, path, mut store, settings, notes) = opened("settings-unknown", text);
    assert_eq!(settings.theme, ColorScheme::Light, "known keys are used");
    assert!(!settings.window.maximized);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert_eq!(notes[0].level, NoticeLevel::Info);
    assert!(
        notes[0].text.contains("2 keys this Octant does not know"),
        "{}",
        notes[0].text
    );
    assert!(notes[0].text.contains("keeps the file as it is"));
    assert!(!store.has_file());

    let mut changed = settings;
    changed.theme = ColorScheme::Dark;
    assert!(store.save(&changed).is_empty(), "and no second notice");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text, "untouched");
}

#[test]
fn a_newer_version_is_used_never_written_and_said_once() {
    let text = "format_version = 2\ntheme = \"light\"\nlive_memory_mib = \"lots\"\n";
    let (_folder, path, mut store, settings, notes) = opened("settings-newer", text);
    assert_eq!(settings.theme, ColorScheme::Light);
    assert_eq!(
        settings.live_memory_mib, 1024,
        "a key that reads differently in a newer file is left at its default"
    );
    assert_eq!(notes.len(), 1);
    assert!(notes[0].text.contains("version 2"), "{}", notes[0].text);
    let mut changed = settings;
    changed.live_memory_mib = 512;
    assert!(store.save(&changed).is_empty());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
}

#[test]
fn a_damaged_file_becomes_bad_and_the_defaults_are_used() {
    for (name, text) in [
        ("not-toml", "theme = = dark"),
        ("wrong-type", "theme = 4\n"),
        ("wrong-name", "theme = \"blue\"\n"),
        ("wrong-number", "live_memory_mib = \"lots\"\n"),
        ("wrong-table", "window = 3\n"),
        ("wrong-flag", "[window]\nmaximized = \"yes\"\n"),
        ("wrong-folder", "[folders]\nopen = 7\n"),
        ("wrong-recent", "recent = \"run.csv\"\n"),
        ("wrong-recent-file", "recent = [\"run.csv\", 7]\n"),
        ("zero-version", "format_version = 0\n"),
    ] {
        let (folder, path, mut store, settings, notes) =
            opened(&format!("settings-damaged-{name}"), text);
        assert_eq!(settings, Settings::default(), "{name}");
        assert!(!path.exists(), "{name}: the file was moved");
        let bad = folder.0.join("settings.toml.bad");
        assert_eq!(std::fs::read_to_string(&bad).unwrap(), text, "{name}");
        assert_eq!(notes.len(), 1, "{name}: {notes:?}");
        assert_eq!(notes[0].level, NoticeLevel::Warning);
        assert!(
            notes[0].text.contains("settings.toml.bad"),
            "{}",
            notes[0].text
        );
        // The file is gone, so a change writes a fresh one.
        let mut changed = settings;
        changed.theme = ColorScheme::Light;
        assert!(store.save(&changed).is_empty());
        assert!(path.exists(), "{name}");
    }
}

#[test]
fn a_damaged_file_replaces_an_older_bad_one() {
    let folder = Folder::new("settings-bad-replaced");
    folder.file("settings.toml.bad", "the older one");
    let path = folder.file(FILE_NAME, "theme = 4\n");
    let (_, _, notes) = Store::open(Some(path), CEILING);
    assert_eq!(notes.len(), 1);
    assert_eq!(
        std::fs::read_to_string(folder.0.join("settings.toml.bad")).unwrap(),
        "theme = 4\n"
    );
}

#[test]
fn a_file_over_a_mebibyte_is_damaged_unread() {
    let big = format!("theme = \"dark\"\n# {}\n", "x".repeat(1 << 20));
    let (folder, path, _store, settings, notes) = opened("settings-big", &big);
    assert_eq!(settings, Settings::default());
    assert!(!path.exists() && folder.0.join("settings.toml.bad").exists());
    assert!(
        notes[0].text.contains("could not be used"),
        "{}",
        notes[0].text
    );
}

#[test]
fn a_number_out_of_range_is_clamped_and_noted_and_the_file_is_used() {
    let text = "live_memory_mib = 10\n[window]\nx = 0.0\ny = 0.0\nwidth = 50.0\nheight = 5000.0\n";
    let (_folder, path, store, settings, notes) = opened("settings-clamped", text);
    assert_eq!(settings.live_memory_mib, MIN_LIVE_MIB);
    let rect = settings.window.rect.unwrap();
    assert!((rect.width - 968.0).abs() < 1e-9, "{rect:?}");
    assert!((rect.height - 5000.0).abs() < 1e-9);
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].level, NoticeLevel::Info);
    assert!(
        notes[0]
            .text
            .contains("live_memory_mib = 10 is outside 256 to 8192 MiB; 256 is used"),
        "{}",
        notes[0].text
    );
    assert!(
        notes[0].text.contains("window.width = 50"),
        "{}",
        notes[0].text
    );
    assert!(path.exists(), "it is not damaged, so it is not set aside");
    assert!(store.has_file(), "and it is written as usual");

    let high = "live_memory_mib = 99999\n";
    let (_folder, _, _, settings, notes) = opened("settings-clamped-high", high);
    assert_eq!(settings.live_memory_mib, CEILING);
    assert_eq!(notes.len(), 1);
}

#[test]
fn two_windows_each_change_a_key_and_the_file_ends_with_both() {
    let folder = Folder::new("settings-two-windows");
    let path = folder.0.join(FILE_NAME);
    let (mut first, mut one, _) = Store::open(Some(path.clone()), CEILING);
    let (mut second, mut two, _) = Store::open(Some(path.clone()), CEILING);

    one.theme = ColorScheme::Light;
    assert!(first.save(&one).is_empty());
    two.live_memory_mib = 512;
    assert!(second.save(&two).is_empty());
    let (_, merged, notes) = Store::open(Some(path.clone()), CEILING);
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(
        merged.theme,
        ColorScheme::Light,
        "the first window's key stayed"
    );
    assert_eq!(merged.live_memory_mib, 512, "and the second's was added");

    // The first window changes its own key again: the second's survives.
    one.theme = ColorScheme::Dark;
    assert!(first.save(&one).is_empty());
    let (_, merged, _) = Store::open(Some(path), CEILING);
    assert_eq!(merged.theme, ColorScheme::Dark);
    assert_eq!(merged.live_memory_mib, 512);
}

#[test]
fn a_file_that_turns_newer_or_unknown_meanwhile_is_not_written() {
    let folder = Folder::new("settings-meanwhile");
    let path = folder.0.join(FILE_NAME);
    let (mut store, mut settings, _) = Store::open(Some(path.clone()), CEILING);
    std::fs::write(&path, "format_version = 3\ntheme = \"dark\"\n").unwrap();
    settings.theme = ColorScheme::Light;
    let notes = store.save(&settings);
    assert_eq!(notes.len(), 1);
    assert!(notes[0].text.contains("version 3"));
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "format_version = 3\ntheme = \"dark\"\n"
    );
    assert!(
        store.save(&settings).is_empty(),
        "never written this session"
    );
}

#[test]
fn a_file_that_turns_damaged_meanwhile_is_set_aside_and_not_written() {
    let folder = Folder::new("settings-meanwhile-damaged");
    let path = folder.0.join(FILE_NAME);
    let (mut store, mut settings, _) = Store::open(Some(path.clone()), CEILING);
    std::fs::write(&path, "theme = = =").unwrap();
    settings.theme = ColorScheme::Light;
    let notes = store.save(&settings);
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].level, NoticeLevel::Warning);
    assert!(!path.exists());
    assert!(folder.0.join("settings.toml.bad").exists());
    // The change is still owed: the next write makes a fresh file.
    assert!(store.save(&settings).is_empty());
    assert!(std::fs::read_to_string(&path)
        .unwrap()
        .contains("theme = \"light\""));
}

#[test]
fn a_write_that_fails_leaves_the_old_file_and_is_tried_again() {
    let folder = Folder::new("settings-write-fails");
    let path = folder.file(FILE_NAME, "format_version = 1\ntheme = \"dark\"\n");
    let (mut store, mut settings, _) = Store::open(Some(path.clone()), CEILING);
    // A folder where the temporary file goes makes the write fail.
    let part = crate::disk::part_path(&path);
    std::fs::create_dir(&part).unwrap();
    settings.theme = ColorScheme::Light;
    let notes = store.save(&settings);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert_eq!(notes[0].level, NoticeLevel::Warning);
    assert!(
        notes[0].text.contains("was not written"),
        "{}",
        notes[0].text
    );
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "format_version = 1\ntheme = \"dark\"\n",
        "the old file is as it was"
    );
    std::fs::remove_dir(&part).unwrap();
    assert!(
        store.save(&settings).is_empty(),
        "the next write goes through"
    );
    assert!(std::fs::read_to_string(&path).unwrap().contains("light"));
}

#[test]
fn a_folder_that_is_unset_goes_from_the_file() {
    let folder = Folder::new("settings-unset-folder");
    let path = folder.0.join(FILE_NAME);
    let (mut store, mut settings, _) = Store::open(Some(path.clone()), CEILING);
    settings.folders.open = Some(PathBuf::from("/a"));
    assert!(store.save(&settings).is_empty());
    settings.folders.open = None;
    assert!(store.save(&settings).is_empty());
    let (_, again, _) = Store::open(Some(path), CEILING);
    assert_eq!(again.folders.open, None);
}

#[test]
fn a_rectangle_needs_all_four_numbers_and_whole_numbers_read_as_numbers() {
    let (_, _, _, partial, notes) = opened(
        "settings-partial-rect",
        "[window]\nx = 5.0\nwidth = 1200.0\n",
    );
    assert_eq!(partial.window.rect, None);
    assert!(notes.is_empty());
    let (_, _, _, whole, _) = opened(
        "settings-integer-rect",
        "[window]\nx = 10\ny = 20\nwidth = 1200\nheight = 800\n",
    );
    let rect = whole.window.rect.unwrap();
    assert!((rect.x - 10.0).abs() < 1e-9 && (rect.height - 800.0).abs() < 1e-9);
}
