//! # 3D View
//!
//! Defines [`SceneView`], the state of a 3D view: which scene file it draws
//! and where its camera is. What the file asks for and the picture are not
//! state: [`crate::scene_host`] holds them while the view is open.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/views/scene.rs` | State | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`SceneView`] | struct | the scene file, and the camera |
//! | [`SceneCamera`] | struct | the direction, height, zoom and what it follows |
//! | [`WholeCamera`] | struct | the camera that has the whole flight in sight |
//! | [`SceneCamera::kept`] | fn | the camera within its limits |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `serde` |
//! | Used by | [`super::ViewKind`] (its `Scene` variant) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Highest and lowest the camera goes, degrees from level.
const MAX_HEIGHT: f32 = 85.0;
/// Nearest and farthest the camera stands, m.
const DISTANCE: (f32, f32) = (0.05, 40_000_000.0);

/// How high the camera stands that has the whole flight in sight, degrees.
const WHOLE_HEIGHT: f32 = 35.0;

/// The camera of a 3D view that has the whole flight in sight.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct WholeCamera {
    /// Which way it looks, degrees; `None` has the flight from left to right.
    pub(crate) heading: Option<f32>,
    /// How high it stands, degrees.
    pub(crate) height: f32,
    /// How far it stands from the middle of the flight, m; `None` goes back as
    /// the flight grows, so that all of it stays in sight.
    pub(crate) distance: Option<f32>,
}

impl Default for WholeCamera {
    fn default() -> Self {
        Self {
            heading: None,
            height: WHOLE_HEIGHT,
            distance: None,
        }
    }
}

impl WholeCamera {
    /// Returns the camera within its limits.
    fn kept(self) -> Self {
        let heading = self.heading.filter(|heading| heading.is_finite());
        Self {
            heading: heading.map(|heading| heading.rem_euclid(360.0)),
            height: height_kept(self.height, WHOLE_HEIGHT),
            distance: distance_kept(self.distance),
        }
    }
}

/// `height` within its limits, or `other` when it is not finite.
fn height_kept(height: f32, other: f32) -> f32 {
    let height = if height.is_finite() { height } else { other };
    height.clamp(-MAX_HEIGHT, MAX_HEIGHT)
}

/// `distance` within its limits; none when it is not finite.
fn distance_kept(distance: Option<f32>) -> Option<f32> {
    let distance = distance.filter(|distance| distance.is_finite());
    distance.map(|distance| distance.clamp(DISTANCE.0, DISTANCE.1))
}

/// The camera of a 3D view.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct SceneCamera {
    /// Which way it looks, degrees: 0 north, 90 east.
    pub(crate) heading: f32,
    /// How high it stands above what it looks at, degrees.
    pub(crate) height: f32,
    /// How far it stands from what it follows, m; `None`, until the user moves
    /// it, is as far as the scene file says. Being a distance and not a zoom,
    /// it stays when the mission goes on to follow something else.
    pub(crate) distance: Option<f32>,
    /// What it follows, by its name in the scene file; `None` goes with the
    /// mission, as the file says.
    pub(crate) follow: Option<String>,
    /// The whole flight in place of what it follows. The rest stays as it is,
    /// for the way back.
    pub(crate) whole: Option<WholeCamera>,
}

impl Default for SceneCamera {
    fn default() -> Self {
        Self {
            heading: 320.0,
            height: 8.0,
            distance: None,
            follow: None,
            whole: None,
        }
    }
}

impl SceneCamera {
    /// Returns the camera within its limits; a number that is not finite
    /// becomes the default's.
    pub(crate) fn kept(self) -> Self {
        let new = Self::default();
        let heading = Some(self.heading).filter(|heading| heading.is_finite());
        Self {
            heading: heading.unwrap_or(new.heading).rem_euclid(360.0),
            height: height_kept(self.height, new.height),
            distance: distance_kept(self.distance),
            follow: self.follow,
            whole: self.whole.map(WholeCamera::kept),
        }
    }
}

/// The state of a 3D view.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct SceneView {
    /// The scene file.
    pub(crate) file: PathBuf,
    /// Where it is from the folder of the workspace, in a workspace file only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) relative_file: Option<String>,
    /// The camera.
    #[serde(default)]
    pub(crate) camera: SceneCamera,
    /// Whether the path flown is shown.
    #[serde(default = "shown")]
    pub(crate) path: bool,
}

/// The path flown is shown unless the user says otherwise.
fn shown() -> bool {
    true
}

impl SceneView {
    /// A view of the scene file `file`, its camera going with the mission.
    pub(crate) fn new(file: PathBuf) -> Self {
        Self {
            file,
            relative_file: None,
            camera: SceneCamera::default(),
            path: shown(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_camera_stays_within_its_limits() {
        let camera = SceneCamera {
            heading: -10.0,
            height: 200.0,
            distance: Some(f32::NAN),
            follow: Some("Engines".to_owned()),
            whole: Some(WholeCamera {
                heading: Some(-90.0),
                height: f32::NAN,
                distance: Some(1e9),
            }),
        }
        .kept();
        let whole = camera.whole.clone().unwrap();
        assert_eq!(
            (whole.heading, whole.distance),
            (Some(270.0), Some(DISTANCE.1))
        );
        assert!((whole.height - WHOLE_HEIGHT).abs() < 1e-3);
        assert!((camera.heading - 350.0).abs() < 1e-3);
        assert!((camera.height - MAX_HEIGHT).abs() < 1e-3);
        assert_eq!(camera.distance, None);
        let near = SceneCamera {
            distance: Some(0.0),
            ..SceneCamera::default()
        };
        assert_eq!(near.kept().distance, Some(DISTANCE.0));
        assert_eq!(camera.follow.as_deref(), Some("Engines"));
    }
}
