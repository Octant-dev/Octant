//! # Settings: Reading
//!
//! Reads the text of a settings file, which is untrusted input: every known key
//! is checked, a number outside its range is brought into it, and what this
//! build does not know is counted.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/settings/read.rs` | Persistence | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`parse`] | fn | what a text is: [`Parsed::Good`], [`Parsed::Newer`] or [`Parsed::Damaged`] |
//! | [`FORMAT_VERSION`] | const | the version of the file this build writes and reads |
//!
//! ## What a file may be
//!
//! ```mermaid
//! flowchart TB
//!     read["the file's text"] --> parsed{"parses as TOML,<br/>every known key right?"}
//!     parsed -- "no: damaged" --> bad["renamed to settings.toml.bad<br/>defaults used, a Warning"]
//!     parsed -- yes --> known{"newer format_version,<br/>or a key not known?"}
//!     known -- yes --> kept["known keys used<br/>never written, one Info"]
//!     known -- no --> used["used and written"]
//! ```
//!
//! - **Damaged:** the text does not parse, or a known key has the wrong type
//!   or a name it may not have (`theme = "blue"`). The file is renamed to
//!   `settings.toml.bad`, replacing an older one, the defaults are used and a
//!   Warning names the `.bad` file. If it cannot be renamed it is kept, and
//!   not written.
//! - **Out of range:** a number outside its range (`live_memory_mib = 10`, a
//!   window size below the smallest window) is not damage. It is clamped to
//!   the range, one Info notice names each value, and the file is used.
//! - **Unknown keys, or a `format_version` above [`FORMAT_VERSION`]:** the
//!   known keys are used, and the file is never written this session (the same
//!   rule as a run file's, `crate::run_file`): one Info notice says that
//!   Octant keeps the file as it is and this session's changes are not
//!   remembered. A file with no `format_version` is read as version 1.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super`] (the values); [`crate::theme::MIN_WINDOW_SIZE`]; `toml` |
//! | Used by | [`super::store`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{FolderKind, Folders, Settings, WindowRect, WindowSettings};
use crate::state::live::MIN_LIVE_MIB;
use crate::state::{ColorScheme, RecentFiles, WelcomePicture};
use std::path::PathBuf;
use toml::{Table, Value};

/// The version of the file this build writes and reads.
pub(super) const FORMAT_VERSION: u32 = 1;
/// The largest window size a file may hold, in points.
const MAX_WINDOW_SIZE: f64 = 16_384.0;
/// The farthest a window's corner may be from the origin, in points.
const MAX_WINDOW_OFFSET: f64 = 32_768.0;

/// The keys of the file at its top, and in `[window]` and `[folders]`: what
/// this build knows.
const TOP_KEYS: [&str; 7] = [
    "format_version",
    "theme",
    "welcome_picture",
    "live_memory_mib",
    "recent",
    "window",
    "folders",
];
/// See [`TOP_KEYS`]: the keys of `[window]`.
const WINDOW_KEYS: [&str; 5] = ["x", "y", "width", "height", "maximized"];
/// See [`TOP_KEYS`]: the keys of `[folders]`.
const FOLDER_KEYS: [&str; 6] = [
    "open",
    "workspace",
    "export",
    "terminal",
    "picture",
    "template",
];

/// What reading the text of a file found.
pub(super) enum Parsed {
    /// Every known key is right; `unknown` keys are not known, and `clamped`
    /// says each number that was brought into its range.
    Good {
        /// The values.
        settings: Settings,
        /// The file as a table, for a write that keeps what it holds.
        table: Table,
        /// Keys this build does not know.
        unknown: usize,
        /// What was clamped, one phrase each.
        clamped: Vec<String>,
    },
    /// A `format_version` above this build's: the known keys are read as well
    /// as they can be.
    Newer {
        /// The values.
        settings: Settings,
        /// The version.
        version: i64,
    },
    /// The text is not usable; why.
    Damaged(String),
}

/// Reads the text of a settings file against `ceiling` (MiB).
pub(super) fn parse(text: &str, ceiling: u64) -> Parsed {
    let table: Table = match toml::from_str(text) {
        Ok(table) => table,
        Err(error) => return Parsed::Damaged(format!("it is not TOML ({})", first_line(&error))),
    };
    let version = match table.get("format_version") {
        None => 1,
        Some(Value::Integer(version)) if *version >= 1 => *version,
        Some(Value::Integer(_)) => {
            return Parsed::Damaged("format_version must be 1 or more".to_owned());
        }
        Some(_) => return Parsed::Damaged("format_version is not a whole number".to_owned()),
    };
    if version > i64::from(FORMAT_VERSION) {
        // The newer file's keys may mean other things: take what reads as it
        // does here, and leave the rest.
        let mut clamped = Vec::new();
        let settings = read_values(&table, ceiling, false, &mut clamped).unwrap_or_default();
        return Parsed::Newer { settings, version };
    }
    let mut clamped = Vec::new();
    match read_values(&table, ceiling, true, &mut clamped) {
        Ok(settings) => {
            let unknown = count_unknown(&table);
            Parsed::Good {
                settings,
                table,
                unknown,
                clamped,
            }
        }
        Err(why) => Parsed::Damaged(why),
    }
}

/// The first line of an error's message, which names the key or the place.
fn first_line(error: &toml::de::Error) -> String {
    error
        .message()
        .lines()
        .next()
        .unwrap_or_default()
        .to_owned()
}

/// Counts the keys of `table` that this build does not know.
fn count_unknown(table: &Table) -> usize {
    let count = |table: Option<&Value>, known: &[&str]| {
        table.and_then(Value::as_table).map_or(0, |table| {
            table
                .keys()
                .filter(|key| !known.contains(&key.as_str()))
                .count()
        })
    };
    table
        .keys()
        .filter(|key| !TOP_KEYS.contains(&key.as_str()))
        .count()
        + count(table.get("window"), &WINDOW_KEYS)
        + count(table.get("folders"), &FOLDER_KEYS)
}

/// Takes the values out of `table`. A key of the wrong kind is damage when
/// `strict`, and ignored (its default stays) when not.
fn read_values(
    table: &Table,
    ceiling: u64,
    strict: bool,
    clamped: &mut Vec<String>,
) -> Result<Settings, String> {
    let mut settings = Settings::default();
    let to = &mut settings;
    for read in [
        read_theme(table, &mut to.theme),
        read_welcome_picture(table, &mut to.welcome_picture),
        read_live_memory(table, ceiling, &mut to.live_memory_mib, clamped),
        read_window(table, &mut to.window, clamped),
        read_folders(table, &mut to.folders),
        read_recent(table, &mut to.recent),
    ] {
        if strict {
            read?;
        }
    }
    Ok(settings)
}

/// Takes `theme` out of `table`.
fn read_theme(table: &Table, theme: &mut ColorScheme) -> Result<(), String> {
    match table.get("theme") {
        None => Ok(()),
        Some(Value::String(name)) => {
            *theme = ColorScheme::from_key(name)
                .ok_or_else(|| format!("theme is \"{name}\"; it must be \"dark\" or \"light\""))?;
            Ok(())
        }
        Some(_) => Err("theme is not text".to_owned()),
    }
}

/// Takes `live_memory_mib` out of `table`, within its range up to `ceiling`.
fn read_live_memory(
    table: &Table,
    ceiling: u64,
    chosen: &mut u64,
    clamped: &mut Vec<String>,
) -> Result<(), String> {
    let mib = match table.get("live_memory_mib") {
        None => return Ok(()),
        Some(Value::Integer(mib)) => *mib,
        Some(_) => return Err("live_memory_mib is not a whole number".to_owned()),
    };
    let ceiling = ceiling.max(MIN_LIVE_MIB);
    // A number below 0 is below the range too.
    let used = u64::try_from(mib).unwrap_or(0).clamp(MIN_LIVE_MIB, ceiling);
    if i64::try_from(used) != Ok(mib) {
        clamped.push(format!(
            "live_memory_mib = {mib} is outside {MIN_LIVE_MIB} to {ceiling} MiB; {used} is used"
        ));
    }
    *chosen = used;
    Ok(())
}

/// Takes `welcome_picture` out of `table`.
fn read_welcome_picture(table: &Table, picture: &mut WelcomePicture) -> Result<(), String> {
    match table.get("welcome_picture") {
        None => Ok(()),
        Some(Value::String(name)) => {
            *picture = WelcomePicture::from_key(name).ok_or_else(|| {
                let known = WelcomePicture::ALL.map(WelcomePicture::key).join(", ");
                format!("welcome_picture is \"{name}\"; it must be one of {known}")
            })?;
            Ok(())
        }
        Some(_) => Err("welcome_picture is not text".to_owned()),
    }
}

/// Takes `[window]` out of `table`.
fn read_window(
    table: &Table,
    window: &mut WindowSettings,
    clamped: &mut Vec<String>,
) -> Result<(), String> {
    let section = match table.get("window") {
        None => return Ok(()),
        Some(Value::Table(section)) => section,
        Some(_) => return Err("window is not a table".to_owned()),
    };
    match section.get("maximized") {
        None => {}
        Some(Value::Boolean(maximized)) => window.maximized = *maximized,
        Some(_) => return Err("window.maximized is not true or false".to_owned()),
    }
    let number = |key: &str| -> Result<Option<f64>, String> {
        match section.get(key) {
            None => Ok(None),
            Some(Value::Float(value)) if value.is_finite() => Ok(Some(*value)),
            Some(Value::Integer(value)) => Ok(Some(*value as f64)),
            Some(_) => Err(format!("window.{key} is not a finite number")),
        }
    };
    let (x, y, width, height) = (
        number("x")?,
        number("y")?,
        number("width")?,
        number("height")?,
    );
    // A rectangle needs all four; part of one is not used.
    if let (Some(x), Some(y), Some(width), Some(height)) = (x, y, width, height) {
        let minimum = crate::theme::MIN_WINDOW_SIZE;
        let mut bring = |key: &str, value: f64, low: f64, high: f64| {
            let used = value.clamp(low, high);
            if (used - value).abs() > f64::EPSILON {
                clamped.push(format!(
                    "window.{key} = {value} is outside {low} to {high}; {used} is used"
                ));
            }
            used
        };
        window.rect = Some(WindowRect {
            x: bring("x", x, -MAX_WINDOW_OFFSET, MAX_WINDOW_OFFSET),
            y: bring("y", y, -MAX_WINDOW_OFFSET, MAX_WINDOW_OFFSET),
            width: bring("width", width, f64::from(minimum.x), MAX_WINDOW_SIZE),
            height: bring("height", height, f64::from(minimum.y), MAX_WINDOW_SIZE),
        });
    }
    Ok(())
}

/// Takes `[folders]` out of `table`.
fn read_folders(table: &Table, folders: &mut Folders) -> Result<(), String> {
    let section = match table.get("folders") {
        None => return Ok(()),
        Some(Value::Table(section)) => section,
        Some(_) => return Err("folders is not a table".to_owned()),
    };
    for kind in FolderKind::ALL {
        match section.get(kind.key()) {
            None => {}
            Some(Value::String(path)) => {
                folders.set(kind, (!path.is_empty()).then(|| PathBuf::from(path)));
            }
            Some(_) => return Err(format!("folders.{} is not text", kind.key())),
        }
    }
    Ok(())
}

/// Takes `recent` out of `table`.
fn read_recent(table: &Table, recent: &mut RecentFiles) -> Result<(), String> {
    let list = match table.get("recent") {
        None => return Ok(()),
        Some(Value::Array(list)) => list,
        Some(_) => return Err("recent is not a list".to_owned()),
    };
    let paths: Option<Vec<PathBuf>> = list
        .iter()
        .map(|path| path.as_str().map(PathBuf::from))
        .collect();
    *recent = RecentFiles::new(paths.ok_or("recent holds something that is not text")?);
    Ok(())
}
