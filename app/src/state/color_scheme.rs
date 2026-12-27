//! # Color Scheme
//!
//! Defines [`ColorScheme`], whether the workbench is shown dark or light.
//! It is application state: the top bar changes it through an intent, and
//! the theme makes egui follow it.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/color_scheme.rs` | State | Arturo de los Rios | 2026-11-10 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`ColorScheme`] | enum | `Dark` (default) or `Light` |
//! | [`ColorScheme::toggled`] | fn | the other scheme |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | nothing |
//! | Used by | [`AppState`](super::AppState) (holds it), [`Intent`](super::Intent) (`SetColorScheme`), [`crate::theme`] (shows it), the top bar (toggles it) |
//!
//! ## Why application state
//!
//! Every region draws with it, so it is not one widget's business; and like
//! every other change it goes through the reducer, which keeps it testable
//! without a window. It is egui-free: the theme maps it onto `egui::Theme`.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

/// Whether the workbench is shown dark or light.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ColorScheme {
    /// Light text on near-black surfaces. The default.
    #[default]
    Dark,
    /// Dark text on white content and pale-gray chrome.
    Light,
}

impl ColorScheme {
    /// Returns the other scheme.
    #[must_use]
    pub(crate) fn toggled(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
        }
    }

    /// The name of the scheme in `settings.toml`.
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
        }
    }

    /// Returns the scheme whose name in `settings.toml` is `key`.
    pub(crate) fn from_key(key: &str) -> Option<Self> {
        [Self::Dark, Self::Light]
            .into_iter()
            .find(|scheme| scheme.key() == key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_is_the_default_and_toggling_alternates() {
        assert_eq!(ColorScheme::default(), ColorScheme::Dark);
        assert_eq!(ColorScheme::Dark.toggled(), ColorScheme::Light);
        assert_eq!(ColorScheme::Light.toggled(), ColorScheme::Dark);
    }
}
