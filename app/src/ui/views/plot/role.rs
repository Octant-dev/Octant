//! # Roles
//!
//! What a channel stands for in a plot, and so how it is drawn and called there:
//! for itself, for one of the two flights compared, or for how far they are
//! apart.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/role.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Role`] | enum | what a channel stands for |
//! | [`Role::color`], [`Role::value_color`], [`Role::name`], [`Role::signed`] | fn | the color of its trace and of its value, what it is called, and how its value is written |
//! | [`Roles`] | struct | the roles of the channels of one plot, and what each is called there |
//!
//! ## Design
//!
//! Only a plot by channel has roles. A lane of it holds one channel, so the
//! color is free to say which flight a trace is of, the same as in the 3D view
//! and on the map. In the other plots a color tells channels apart, and every
//! channel stands for itself.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`AppState`] (the flights compared, the differences); [`Palette`] |
//! | Used by | [`super::overlay`], [`super::grouped`], [`super::rows`], [`super::legend`], [`super::measure`], [`super::selection`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::state::flights::{Side, Sides};
use crate::state::names::{with_source, Names};
use crate::state::views::{PlotView, Stacking};
use crate::state::{AppState, ChannelDisplay};
use crate::theme::Palette;
use eframe::egui;
use octant_origin::{Channel, ChannelId};

/// What a channel stands for in a plot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Role<'a> {
    /// Itself.
    #[default]
    Own,
    /// The channel as one of the two flights compared has it.
    Of(Side),
    /// What this flight has more than the other of the channel with this label.
    Apart(Side, &'a str),
}

impl Role<'_> {
    /// Returns the color a channel with this role and `display` is drawn in.
    pub(crate) fn color(self, display: &ChannelDisplay, palette: &Palette) -> egui::Color32 {
        match self {
            Self::Own => palette.channel(display),
            Self::Of(side) => palette.flight(side),
            Self::Apart(..) => palette.text_primary,
        }
    }

    /// Returns the color its value is written in where that says whose it is.
    pub(crate) fn value_color(self, display: &ChannelDisplay, palette: &Palette) -> egui::Color32 {
        match self {
            Self::Own | Self::Of(_) => self.color(display, palette),
            Self::Apart(side, _) => palette.flight(side),
        }
    }

    /// Returns what a channel called `label` is called here: `Altitude`,
    /// `Altitude, A` or `Altitude, B − A`.
    pub(crate) fn name(self, label: &str) -> String {
        match self {
            Self::Own => label.to_owned(),
            Self::Of(side) => format!("{label}, {}", side.letter()),
            Self::Apart(side, label) => {
                let other = side.other();
                format!("{label}, {} \u{2212} {}", side.letter(), other.letter())
            }
        }
    }

    /// Returns `value`, its value as text, with a plus where it is a difference
    /// above zero: which flight has more is what it is there to say.
    pub(crate) fn signed(self, mut value: String) -> String {
        // The number is before the unit, which may have digits of its own.
        let number = value.split(' ').next().unwrap_or_default();
        let above = number.contains(|digit| matches!(digit, '1'..='9')) && !number.starts_with('-');
        if above && matches!(self, Self::Apart(..)) {
            value.insert(0, '+');
        }
        value
    }
}

/// The roles of the channels of one plot.
pub(crate) struct Roles<'a> {
    /// Where the channels and the differences are.
    state: &'a AppState,
    /// Which of the two flights a source is of.
    sides: Sides,
}

impl<'a> Roles<'a> {
    /// Returns the roles in `plot`.
    pub(crate) fn new(state: &'a AppState, plot: &PlotView) -> Self {
        let sides = match plot.stacking {
            Stacking::Channels => state.sides(),
            Stacking::Overlay | Stacking::Lanes => Sides::default(),
        };
        Self { state, sides }
    }

    /// Returns what `channel` is called here: by its role, else as it is
    /// called among `names`. A dashed one, of the second run of a comparison,
    /// always has its source.
    pub(crate) fn name(&self, channel: &Channel, names: &Names<'_>) -> String {
        let id = channel.id();
        let dashed = || self.state.display(id).is_some_and(|display| display.dashed);
        match self.of(id) {
            Role::Own if dashed() => with_source(channel.label(), id.source()),
            Role::Own => names.name(channel),
            role => role.name(channel.label()),
        }
    }

    /// Returns what the channel `id` stands for.
    pub(crate) fn of(&self, id: &ChannelId) -> Role<'a> {
        if let Some(side) = self.sides.of(id.source()) {
            return Role::Of(side);
        }
        let apart = || {
            let difference = self.state.difference(id)?;
            let side = self.sides.of(difference.a.source())?;
            let other = self.sides.of(difference.b.source())?;
            let channel = self.state.channel(&difference.a)?;
            (other == side.other()).then(|| Role::Apart(side, channel.label()))
        };
        apart().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::app_state::testing::{channel_id, open};
    use crate::state::Intent;
    use crate::theme::{DARK, LIGHT};

    #[test]
    fn a_role_says_whose_a_trace_is_by_its_color_and_its_name() {
        let display = ChannelDisplay::new(0);
        for palette in [&DARK, &LIGHT] {
            let [a, b] = [Side::A, Side::B].map(|side| palette.flight(side));
            let colors = |role: Role<'_>| {
                (
                    role.color(&display, palette),
                    role.value_color(&display, palette),
                )
            };
            let own = palette.channel(&display);
            assert_eq!(colors(Role::Own), (own, own));
            assert_eq!(colors(Role::Of(Side::A)), (a, a));
            assert_eq!(colors(Role::Of(Side::B)), (b, b));
            let apart = Role::Apart(Side::B, "Altitude");
            assert_eq!(colors(apart), (palette.text_primary, b));
        }
        assert_eq!(Role::Own.name("Altitude"), "Altitude");
        assert_eq!(Role::Of(Side::B).name("Altitude"), "Altitude, B");
        let apart = Role::Apart(Side::B, "Altitude");
        assert_eq!(apart.name("altitude_diff"), "Altitude, B \u{2212} A");
    }

    #[test]
    fn the_second_run_of_a_comparison_has_its_source_in_its_name() {
        let mut state = AppState::default();
        open(&mut state, 1, "a", "time_s,p\n0,1\n1,2\n");
        open(&mut state, 2, "b", "time_s,p\n0,1\n1,2\n");
        let called = |state: &AppState| {
            let roles = Roles::new(state, &PlotView::default());
            ["a/p", "b/p"].map(|id| {
                // Alone in its plot, a label needs no source.
                let channel = state.channel(&channel_id(id)).unwrap();
                roles.name(channel, &std::iter::once(channel).collect())
            })
        };
        assert_eq!(called(&state), ["p", "p"]);
        state.apply(Intent::Compare {
            a: "a".to_owned(),
            b: "b".to_owned(),
        });
        assert_eq!(called(&state), ["p", "p \u{b7} b"]);
    }

    #[test]
    fn only_a_difference_above_zero_has_a_plus() {
        let apart = Role::Apart(Side::B, "Altitude");
        let said = |value: &str| apart.signed(value.to_owned());
        assert_eq!(said("39.34 m"), "+39.34 m");
        for same in ["-39.34 m", "0.000 m/s2", "no data", "\u{2014}"] {
            assert_eq!(said(same), same);
        }
        for role in [Role::Own, Role::Of(Side::B)] {
            assert_eq!(role.signed("39.34 m".to_owned()), "39.34 m");
        }
    }
}
