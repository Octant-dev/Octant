//! # Settings: Place
//!
//! Where `settings.toml` is: the folder each system keeps such files in, found
//! from the environment.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/settings/place.rs` | Persistence | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`default_path`] | fn | where this machine's file is |
//! | [`config_folder_in`] | fn | the folder on a [`Platform`], given how to read a variable: `%APPDATA%\Octant`, `$XDG_CONFIG_HOME/octant` or `~/.config/octant`, `~/Library/Application Support/Octant` |
//! | [`Platform`] | enum | the systems whose rules differ |
//! | [`FILE_NAME`] | const | the file's name |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `std::env` |
//! | Used by | [`crate::app`] (which file it opens) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use std::ffi::OsString;
use std::path::PathBuf;

/// The file's name in the configuration folder.
pub(crate) const FILE_NAME: &str = "settings.toml";

/// The operating systems whose folder rules differ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Platform {
    /// Windows: `%APPDATA%\Octant`.
    Windows,
    /// macOS: `~/Library/Application Support/Octant`.
    Mac,
    /// Everything else: `$XDG_CONFIG_HOME/octant`, or `~/.config/octant`.
    Other,
}

impl Platform {
    /// The platform this build runs on.
    pub(crate) const fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::Mac
        } else {
            Self::Other
        }
    }
}

/// Returns the configuration folder of Octant on `platform`, given how to read
/// an environment variable, or `None` where the variables it needs are not
/// set. It is not created.
pub(crate) fn config_folder_in(
    platform: Platform,
    variable: &dyn Fn(&str) -> Option<OsString>,
) -> Option<PathBuf> {
    let set = |name: &str| variable(name).filter(|value| !value.is_empty());
    match platform {
        Platform::Windows => set("APPDATA").map(|root| PathBuf::from(root).join("Octant")),
        Platform::Mac => set("HOME").map(|home| {
            PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("Octant")
        }),
        Platform::Other => set("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|root| root.has_root())
            .or_else(|| set("HOME").map(|home| PathBuf::from(home).join(".config")))
            .map(|root| root.join("octant")),
    }
}

/// Returns where this machine's `settings.toml` is, from the environment.
pub(crate) fn default_path() -> Option<PathBuf> {
    config_folder_in(Platform::current(), &|name| std::env::var_os(name))
        .map(|folder| folder.join(FILE_NAME))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_is_found_from_the_environment_on_each_platform() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |name: &str| {
                pairs
                    .iter()
                    .find(|(key, _)| *key == name)
                    .map(|(_, value)| OsString::from(value))
            }
        };
        assert_eq!(
            config_folder_in(
                Platform::Windows,
                &env(&[("APPDATA", "C:\\Users\\me\\AppData\\Roaming")])
            ),
            Some(PathBuf::from("C:\\Users\\me\\AppData\\Roaming").join("Octant"))
        );
        assert_eq!(config_folder_in(Platform::Windows, &env(&[])), None);
        assert_eq!(
            config_folder_in(Platform::Mac, &env(&[("HOME", "/Users/me")])),
            Some(PathBuf::from(
                "/Users/me/Library/Application Support/Octant"
            ))
        );
        assert_eq!(
            config_folder_in(
                Platform::Other,
                &env(&[("XDG_CONFIG_HOME", "/cfg"), ("HOME", "/home/me")])
            ),
            Some(PathBuf::from("/cfg/octant"))
        );
        assert_eq!(
            config_folder_in(Platform::Other, &env(&[("HOME", "/home/me")])),
            Some(PathBuf::from("/home/me/.config/octant"))
        );
        assert_eq!(
            config_folder_in(
                Platform::Other,
                &env(&[("XDG_CONFIG_HOME", "relative"), ("HOME", "/home/me")])
            ),
            Some(PathBuf::from("/home/me/.config/octant")),
            "a relative XDG_CONFIG_HOME is ignored, as its specification says"
        );
        assert_eq!(config_folder_in(Platform::Other, &env(&[])), None);
    }
}
