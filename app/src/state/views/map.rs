//! # Map View
//!
//! Defines [`MapView`], the state of a map: what part of the Earth it shows,
//! how it looks and which positions are left out. The positions themselves are
//! found in the data ([`crate::state::positions`]), not kept here.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/views/map.rs` | State | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`MapView`] | struct | the camera, the look and the positions left out |
//! | [`MapView::set_shown`] | fn | shows a position or leaves it out |
//! | [`MapCamera`] | struct | the place shown and the position it goes with |
//! | [`MapPlace`] | struct | a middle and how much of the Earth is seen |
//! | [`MapPlace::kept`] | fn | the place within its limits |
//! | [`MapLook`] | enum | drawn, or as photographed |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`ChannelId`]; `serde` |
//! | Used by | [`super::ViewKind`] (its `Map` variant) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::MAX_VIEW_CHANNELS;
use octant_origin::ChannelId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// The least and the most of the Earth a map shows from its top to its
/// bottom, degrees: about a hundred metres, and twice around, which a narrow
/// panel needs to show all of it across.
const HEIGHT: (f64, f64) = (0.001, 720.0);

/// A part of the Earth.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct MapPlace {
    /// The latitude in the middle, degrees north.
    pub(crate) latitude: f64,
    /// The longitude in the middle, degrees east.
    pub(crate) longitude: f64,
    /// Degrees of latitude from the top to the bottom.
    pub(crate) height: f64,
}

impl MapPlace {
    /// Returns the place within its limits, neither pole past the edge unless
    /// both are in sight; `None` when a number is not finite.
    pub(crate) fn kept(self) -> Option<Self> {
        let all = [self.latitude, self.longitude, self.height];
        all.iter().all(|number| number.is_finite()).then(|| {
            let height = self.height.clamp(HEIGHT.0, HEIGHT.1);
            let most = (90.0 - height / 2.0).max(0.0);
            Self {
                latitude: self.latitude.clamp(-most, most),
                longitude: (self.longitude + 180.0).rem_euclid(360.0) - 180.0,
                height,
            }
        })
    }
}

/// What a map shows.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct MapCamera {
    /// The place; `None` is wherever the positions are, all of them.
    pub(crate) place: Option<MapPlace>,
    /// The position that stays in the middle, by its latitude channel.
    pub(crate) follow: Option<ChannelId>,
}

impl MapCamera {
    /// Returns the camera with its place within the limits.
    pub(crate) fn kept(self) -> Self {
        Self {
            place: self.place.and_then(MapPlace::kept),
            follow: self.follow,
        }
    }
}

/// How the Earth looks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum MapLook {
    /// Land, sea and coast in the theme's colors.
    #[default]
    Drawn,
    /// As photographed from space.
    Satellite,
}

/// The state of a map.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct MapView {
    /// What it shows.
    pub(crate) camera: MapCamera,
    /// How the Earth looks.
    pub(crate) look: MapLook,
    /// The positions left out, by their latitude channels. New ones are shown.
    pub(crate) hidden: BTreeSet<ChannelId>,
}

impl MapView {
    /// Shows the position `id` or leaves it out. Past [`MAX_VIEW_CHANNELS`] no
    /// more are left out.
    pub(crate) fn set_shown(&mut self, id: ChannelId, shown: bool) {
        if shown {
            self.hidden.remove(&id);
        } else if self.hidden.len() < MAX_VIEW_CHANNELS {
            self.hidden.insert(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A place, within its limits.
    fn kept(latitude: f64, longitude: f64, height: f64) -> Option<MapPlace> {
        let place = MapPlace {
            latitude,
            longitude,
            height,
        };
        place.kept()
    }

    #[test]
    #[allow(clippy::float_cmp, reason = "limits are set, not computed")]
    fn a_place_stays_on_the_earth() {
        let near = kept(89.99, 540.0, 0.0).unwrap();
        assert_eq!(near.height, HEIGHT.0);
        assert!((near.latitude - 89.99).abs() < 1e-9);
        assert_eq!(near.longitude, -180.0);
        assert_eq!(
            kept(80.0, 0.0, 60.0).unwrap().latitude,
            60.0,
            "no sky past a pole"
        );
        assert_eq!(kept(-20.0, 0.0, 200.0).unwrap().latitude, 0.0, "all of it");
        assert_eq!(kept(f64::NAN, 0.0, 10.0), None);
        assert_eq!(kept(0.0, f64::INFINITY, 10.0), None);
    }

    #[test]
    fn a_position_is_left_out_and_shown_again() {
        let id = ChannelId::parse("run/lat").unwrap();
        let mut view = MapView::default();
        view.set_shown(id.clone(), false);
        assert!(view.hidden.contains(&id));
        let text = serde_json::to_string(&view).unwrap();
        assert_eq!(serde_json::from_str::<MapView>(&text).unwrap(), view);
        view.set_shown(id, true);
        assert_eq!(view, MapView::default());
    }
}
