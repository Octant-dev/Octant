//! # Welcome Picture
//!
//! Defines [`WelcomePicture`], which picture lies behind the welcome page. It
//! is application state: the Settings dialog changes it through an intent, and
//! `settings.toml` remembers it.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/welcome_picture.rs` | State | Arturo de los Rios | 2026-12-22 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`WelcomePicture`] | enum | `Strands` (default), `Turn`, `Burn`, `Liftoff`, `Ascent` |
//! | [`WelcomePicture::ALL`] | const | every picture, in the order of the Settings dialog |
//! | [`WelcomePicture::name`], [`WelcomePicture::key`], [`WelcomePicture::from_key`] | fn | its name on screen; its name in `settings.toml`, and back |
//! | [`WelcomePicture::is_for`] | fn | whether a color scheme has it: the three fires are for the dark one alone |
//! | [`WelcomePicture::shown_in`] | fn | the picture a color scheme shows when this one is chosen |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`ColorScheme`] |
//! | Used by | [`AppState`](super::AppState) (holds it), [`Intent`](super::Intent) (`SetWelcomePicture`), [`crate::settings`] (keeps it), the Settings dialog (chooses it), the welcome page (draws it) |
//!
//! ## Why the choice outlives the scheme
//!
//! Fire is light, and there is none on a white page. In the light scheme a
//! chosen fire is shown as [`WelcomePicture::Strands`], but it stays chosen:
//! back in the dark it is there again.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::ColorScheme;

/// The picture behind the welcome page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum WelcomePicture {
    /// One signal drawn many times, each a little later. The default.
    #[default]
    Strands,
    /// A turning phase that comes out of the light.
    Turn,
    /// A level engine exhaust, blue as methane burns.
    Burn,
    /// An engine exhaust seen upright, green as boron burns.
    Liftoff,
    /// An exhaust that opens wide high up, red as kerosene burns.
    Ascent,
}

impl WelcomePicture {
    /// Every picture, in the order of the Settings dialog.
    pub(crate) const ALL: [Self; 5] = [
        Self::Strands,
        Self::Turn,
        Self::Burn,
        Self::Liftoff,
        Self::Ascent,
    ];

    /// Returns its name on screen.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Strands => "Strands",
            Self::Turn => "Turn",
            Self::Burn => "Burn",
            Self::Liftoff => "Liftoff",
            Self::Ascent => "Ascent",
        }
    }

    /// Returns its name in `settings.toml`.
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Strands => "strands",
            Self::Turn => "turn",
            Self::Burn => "burn",
            Self::Liftoff => "liftoff",
            Self::Ascent => "ascent",
        }
    }

    /// Returns the picture whose name in `settings.toml` is `key`.
    pub(crate) fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|picture| picture.key() == key)
    }

    /// Returns whether `scheme` has this picture.
    pub(crate) fn is_for(self, scheme: ColorScheme) -> bool {
        scheme == ColorScheme::Dark || matches!(self, Self::Strands | Self::Turn)
    }

    /// Returns the picture `scheme` shows when this one is chosen.
    pub(crate) fn shown_in(self, scheme: ColorScheme) -> Self {
        if self.is_for(scheme) {
            self
        } else {
            Self::Strands
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_light_scheme_shows_strands_for_a_fire_and_the_dark_one_shows_every_picture() {
        use WelcomePicture::{Ascent, Burn, Liftoff, Strands, Turn};
        for picture in WelcomePicture::ALL {
            assert_eq!(picture.shown_in(ColorScheme::Dark), picture);
        }
        assert_eq!(Turn.shown_in(ColorScheme::Light), Turn);
        for picture in [Strands, Burn, Liftoff, Ascent] {
            assert_eq!(picture.shown_in(ColorScheme::Light), Strands);
        }
    }

    #[test]
    fn every_key_reads_back_and_another_does_not() {
        for picture in WelcomePicture::ALL {
            assert_eq!(WelcomePicture::from_key(picture.key()), Some(picture));
        }
        assert_eq!(WelcomePicture::from_key("horizon"), None);
    }
}
