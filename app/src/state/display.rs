//! # Channel Display
//!
//! Defines [`ChannelDisplay`], how one numeric channel is shown: which trace
//! color it draws in and how thick its line is. Whether it has a lane is the views' business (see
//! [`super::views`]). Display settings are
//! application state, keyed by [`ChannelId`](octant_origin::ChannelId), so a
//! saved workspace can restore them.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/display.rs` | State | Arturo de los Rios | 2026-11-16 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`ChannelDisplay`] | struct | the `trace` index into the palette's trace colors, an optional user `color` that overrides it, and the line `width`, and whether it is `dashed` |
//! | [`Rgb`] | struct | a color the user chose, read and written as `"#rrggbb"` |
//! | [`LineWidth`] | enum | `Thin`, `Normal`, `Thick`: a trace's thickness in points |
//! | [`TRACE_COLORS`] | const | how many trace colors the palette has |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `serde` |
//! | Used by | [`AppState`](super::AppState) (holds one per numeric channel); the Sources panel (swatch); the views (trace color) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::limits::LimitSet;
use serde::{Deserialize, Serialize};

/// How many trace colors the palette has: a trace index is taken modulo
/// this. A test in the theme keeps it equal to the palette's.
pub(crate) const TRACE_COLORS: usize = 8;

/// How thick a channel's trace is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum LineWidth {
    /// 1 pt.
    Thin,
    /// 1.25 pt: how traces were always drawn.
    #[default]
    Normal,
    /// 2.5 pt.
    Thick,
}

impl LineWidth {
    /// Every width, thinnest first.
    pub(crate) const ALL: [Self; 3] = [Self::Thin, Self::Normal, Self::Thick];

    /// Returns the stroke width in points.
    pub(crate) fn points(self) -> f32 {
        match self {
            Self::Thin => 1.0,
            Self::Normal => 1.25,
            Self::Thick => 2.5,
        }
    }

    /// Returns the width's name, as menus and the workspace file spell it.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Thin => "thin",
            Self::Normal => "normal",
            Self::Thick => "thick",
        }
    }
}

/// A color the user chose, as red, green and blue. It is written and read as
/// `"#rrggbb"`, the form people type and copy; anything else is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Rgb(pub(crate) [u8; 3]);

impl Rgb {
    /// Returns the `#rrggbb` form.
    pub(crate) fn hex(self) -> String {
        let [r, g, b] = self.0;
        format!("#{r:02x}{g:02x}{b:02x}")
    }

    /// Reads `#rrggbb` (either case); `None` for anything else.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let digits = text.strip_prefix('#')?;
        if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        let part = |at: usize| u8::from_str_radix(&digits[at..at + 2], 16).ok();
        Some(Self([part(0)?, part(2)?, part(4)?]))
    }
}

impl Serialize for Rgb {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.hex())
    }
}

impl<'de> Deserialize<'de> for Rgb {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::parse(&text)
            .ok_or_else(|| serde::de::Error::custom(format!("the color \"{text}\" is not #rrggbb")))
    }
}

/// How one numeric channel is shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ChannelDisplay {
    /// The channel's place in the order channels were added; the palette
    /// turns it into a color, repeating after its last trace color. Never
    /// reassigned by opening files; the user may pick another color.
    pub(crate) trace: usize,
    /// A color the user chose instead of the palette's; picking a palette
    /// color clears it.
    pub(crate) color: Option<Rgb>,
    /// How thick its trace is.
    pub(crate) width: LineWidth,
    /// Whether its trace is drawn dashed: the second run of a comparison.
    pub(crate) dashed: bool,
    /// The limits and range the user set instead of the source's, in the
    /// workspace; `None` when the source's stand.
    pub(crate) limits: Option<LimitSet>,
}

impl ChannelDisplay {
    /// Returns a display with the default width and the trace index `trace`.
    pub(crate) fn new(trace: usize) -> Self {
        Self {
            trace,
            color: None,
            width: LineWidth::default(),
            dashed: false,
            limits: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_color_reads_and_writes_as_hex() {
        let color = Rgb::parse("#A1b2C3").unwrap();
        assert_eq!(color, Rgb([0xa1, 0xb2, 0xc3]));
        assert_eq!(color.hex(), "#a1b2c3");
        for bad in [
            "a1b2c3", "#a1b2c", "#a1b2c3d", "#g1b2c3", "", "#", "#é1b2c3",
        ] {
            assert_eq!(Rgb::parse(bad), None, "{bad:?}");
        }
        assert_eq!(serde_json::to_string(&color).unwrap(), "\"#a1b2c3\"");
        assert_eq!(serde_json::from_str::<Rgb>("\"#a1b2c3\"").unwrap(), color);
        assert!(serde_json::from_str::<Rgb>("\"red\"").is_err());
    }
}
