//! # Terrain
//!
//! The real ground under a flight, from the elevation files the user has in
//! `Documents/Octant/Terrain`. Nothing is fetched from a network.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/terrain.rs` | Entry | Arturo de los Rios | 2026-12-26 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`around`] | fn | the ground around the camera of a view: what is known now; a worker reads what is missing |
//! | [`Ground`] | struct | that ground: the shape a picture is drawn with, and the height a file says a place has |
//! | [`file_for`] | fn | the name of the elevation file of a place |
//! | [`tend`] | fn | lets go of the ground of views that are closed |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `octant_origin::elevation`; `octant_scene::Relief`; [`crate::worker`]; [`crate::parallel`]; [`crate::recordings`] (the Octant folder) |
//! | Used by | [`crate::ui::views::scene`], [`crate::app`] |
//!
//! ## Design
//!
//! A tile has 26 MB. Only those right under the camera are kept as they are, at
//! most four; of the others, up to 4.6 degrees away, the coarser copies are
//! enough and take a sixteenth. The nearest are read first and shown, then the
//! rest. When the camera has left the middle of its ground a worker makes the next
//! one, and the last is drawn until that is there.
//!
//! What a file says is told from what is made up beside it
//! ([`octant_origin::elevation::Known`]): a height above the ground is only ever
//! measured from the first.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::parallel;
use crate::state::ViewId;
use crate::worker::Worker;
use eframe::egui;
use octant_origin::elevation::{sample, Corner, Known, Stack, Tile, MAX_TILE_BYTES};
use octant_scene::Relief;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

/// How far from the camera a tile may be to be read first, degrees.
const NEAR: f64 = 1.0;
/// How far from the camera a tile is still drawn, degrees.
const FAR: f64 = 4.6;
/// How far from the camera a tile is kept with all its points, degrees.
const FINE: f64 = 0.15;
/// How far the camera goes over ground without a file before it is looked for
/// again, degrees.
const AGAIN: f64 = 0.1;
/// The height from which no ground is drawn, m.
const SMOOTH: f64 = 220_000.0;

/// A tile that was read.
#[derive(Clone)]
struct Held {
    /// Its heights.
    stack: Arc<Stack>,
    /// Whether it has all its points.
    fine: bool,
}

impl Held {
    /// The same without all its points.
    fn lighter(&self) -> Self {
        if !self.fine {
            return self.clone();
        }
        Self {
            stack: Arc::new(self.stack.without_the_finest()),
            fine: false,
        }
    }
}

/// The tiles that were read, by their corners; `None` for a file that cannot
/// be used, which is not read again.
type Tiles = BTreeMap<Corner, Option<Held>>;

/// The real ground around a place.
#[derive(Clone, Default)]
pub(crate) struct Ground {
    /// What a picture is drawn with; `None` where no file is near.
    pub(crate) relief: Option<Arc<Relief>>,
    /// The tiles.
    tiles: Arc<Tiles>,
}

impl Ground {
    /// Returns the height of the ground at a place over mean sea level, m, where
    /// a file says it. The sea's depth, which some files have, is no height.
    pub(crate) fn height(&self, latitude: f64, longitude: f64) -> Option<f64> {
        match known(&self.tiles, latitude, longitude, 0.0)? {
            // The drawn ground knows the sea from land that lies below it.
            Known::Measured(height) if height < 0.0 => {
                let relief = self.relief.as_ref()?;
                Some(relief.height(latitude, longitude).min(0.0))
            }
            Known::Measured(height) => Some(height),
            Known::RunsOut(_) => None,
        }
    }
}

/// The height `tiles` have at a place, from points at most `apart` degrees from
/// each other.
fn known(tiles: &Tiles, latitude: f64, longitude: f64, apart: f64) -> Option<Known> {
    let find = |corner: Corner| Some(&*tiles.get(&corner)?.as_ref()?.stack);
    sample(find, latitude, longitude, apart)
}

/// Returns the name of the elevation file of a place.
pub(crate) fn file_for(latitude: f64, longitude: f64) -> Option<String> {
    Corner::of(latitude, longitude).map(|corner| format!("{corner}.hgt"))
}

/// What a worker is asked for and what it brings.
struct Read {
    /// The ground.
    ground: Ground,
    /// Whether there is more, farther away.
    more: bool,
}

/// The ground of one view.
#[derive(Default)]
struct Around {
    /// What is known.
    ground: Ground,
    /// The place it was made for, or found to have no file, degrees.
    middle: Option<[f64; 2]>,
    /// Whether there is more, farther away.
    more: bool,
    /// The worker that makes the next, and for which place.
    worker: Option<(Worker<Read>, [f64; 2])>,
}

/// The ground of every view.
type All = Arc<Mutex<BTreeMap<ViewId, Around>>>;

/// Where the context keeps it.
fn all(context: &egui::Context) -> All {
    context.data_mut(|data| {
        data.get_temp_mut_or_default::<All>(egui::Id::new("terrain"))
            .clone()
    })
}

/// Where the context keeps the folder, in a test: there none is read without it.
#[cfg(test)]
fn folder_id() -> egui::Id {
    egui::Id::new("terrain_folder")
}

/// Has a test read the elevation files in `folder`.
#[cfg(test)]
pub(crate) fn set_folder(context: &egui::Context, folder: &Path) {
    context.data_mut(|data| data.insert_temp(folder_id(), folder.to_path_buf()));
}

/// The folder the user keeps elevation files in.
#[cfg(not(test))]
fn folder(_context: &egui::Context) -> Option<PathBuf> {
    crate::recordings::octant_folder("Terrain")
        .ok()
        .map(|(folder, _)| folder)
}

/// The folder a test has set.
#[cfg(test)]
fn folder(context: &egui::Context) -> Option<PathBuf> {
    context.data(|data| data.get_temp(folder_id()))
}

/// How far apart two longitudes are, degrees.
fn across(a: f64, b: f64) -> f64 {
    ((a - b + 180.0).rem_euclid(360.0) - 180.0).abs()
}

/// Returns the ground around the camera of `view`, which is at the latitude,
/// longitude and altitude `eye`, as far as it is known; a worker reads what is
/// missing, and asks for a frame when it is there.
pub(crate) fn around(context: &egui::Context, view: ViewId, eye: [f64; 3]) -> Ground {
    let all = all(context);
    let mut all = all.lock().unwrap_or_else(PoisonError::into_inner);
    let one = all.entry(view).or_default();
    let answer = one
        .worker
        .as_ref()
        .and_then(|(worker, middle)| Some((worker.answer()?, *middle)));
    if let Some((answer, middle)) = answer {
        one.worker = None;
        one.middle = Some(middle);
        match answer {
            Ok(read) => (one.ground, one.more) = (read.ground, read.more),
            Err(reason) => tracing::warn!(%reason, "the ground could not be read"),
        }
    }
    let [latitude, longitude, altitude] = eye;
    let place = [latitude, longitude];
    if altitude < SMOOTH && one.worker.is_none() {
        let serves = match (&one.ground.relief, one.middle) {
            (Some(relief), _) => {
                relief.serves(place, altitude - relief.height(latitude, longitude))
            }
            (None, Some(middle)) => {
                let east = across(longitude, middle[1]);
                (latitude - middle[0]).abs().max(east) < AGAIN
            }
            (None, None) => false,
        };
        if !serves || one.more {
            // Far from where it was, what is near comes first again.
            let first = !serves && !one.more;
            if let Some(folder) = folder(context) {
                let tiles = Arc::clone(&one.ground.tiles);
                let work = move || read(&folder, place, &tiles, first);
                let worker = Worker::start("terrain", context, work);
                one.worker = Some((worker, place));
            }
        }
    }
    one.ground.clone()
}

/// Lets go of the ground of the views for which `open` is false.
pub(crate) fn tend(context: &egui::Context, open: impl Fn(ViewId) -> bool) {
    let all = all(context);
    let mut all = all.lock().unwrap_or_else(PoisonError::into_inner);
    all.retain(|view, _| open(*view));
}

/// The elevation files in `folder`.
fn files(folder: &Path) -> BTreeMap<Corner, PathBuf> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return BTreeMap::new();
    };
    let paths = entries.filter_map(|entry| Some(entry.ok()?.path()));
    let named = paths.filter_map(|path| {
        let is_one = path.extension()?.eq_ignore_ascii_case("hgt");
        let corner = Corner::parse(path.file_stem()?.to_str()?)?;
        is_one.then_some((corner, path))
    });
    named.collect()
}

/// How far the tile at `corner` is from a place, degrees: 0 inside it.
fn away(corner: Corner, [latitude, longitude]: [f64; 2]) -> f64 {
    let [south, west] = corner.degrees();
    let north = (latitude - (south + 0.5)).abs() - 0.5;
    let east = across(longitude, west + 0.5) - 0.5;
    let shrinks = latitude.to_radians().cos();
    north.max(east * shrinks).max(0.0)
}

/// Reads one tile, with all its points when it is `fine`; says why in the log
/// when it cannot be used.
fn open(corner: Corner, path: &Path, fine: bool) -> Option<Held> {
    let tile = || {
        let length = std::fs::metadata(path)
            .map_err(|error| error.to_string())?
            .len();
        if length > MAX_TILE_BYTES as u64 {
            return Err(format!(
                "it has {length} bytes, more than any elevation file"
            ));
        }
        let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
        Tile::read(corner, &bytes).map_err(|error| error.to_string())
    };
    match tile() {
        Ok(tile) => {
            let stack = Stack::new(tile);
            let stack = if fine {
                stack
            } else {
                stack.without_the_finest()
            };
            Some(Held {
                stack: Arc::new(stack),
                fine,
            })
        }
        Err(reason) => {
            tracing::warn!(file = %path.display(), %reason, "an elevation file cannot be used");
            None
        }
    }
}

/// Makes the ground around a place from the files in `folder` and the tiles that
/// are there already; the nearest files alone when it is the `first`.
fn read(folder: &Path, middle: [f64; 2], before: &Tiles, first: bool) -> Read {
    let files = files(folder);
    let within = |reach: f64| {
        let near = files.iter().map(|(corner, path)| (*corner, path));
        near.filter(move |(corner, _)| away(*corner, middle) < reach)
    };
    let reach = if first { NEAR } else { FAR };
    let wanted: Vec<(Corner, &PathBuf)> = within(reach).collect();
    let held = parallel::map(&wanted, |(corner, path)| {
        let fine = away(*corner, middle) < FINE;
        let there = match before.get(corner) {
            Some(None) => return (*corner, None),
            Some(Some(held)) => held,
            None => return (*corner, open(*corner, path, fine)),
        };
        let held = match (there.fine, fine) {
            (false, true) => open(*corner, path, true),
            (true, false) => Some(there.lighter()),
            _ => Some(there.clone()),
        };
        (*corner, held)
    });
    let mut tiles: Tiles = held.into_iter().collect();
    if first {
        // What was read before and is still near enough stays.
        for (corner, _) in within(FAR) {
            if let Some(held) = before.get(&corner) {
                let lighter = || held.as_ref().map(Held::lighter);
                tiles.entry(corner).or_insert_with(lighter);
            }
        }
    }
    let more = first && within(FAR).any(|(corner, _)| !tiles.contains_key(&corner));
    let relief = Relief::new(middle, |latitude, longitude, apart| {
        known(&tiles, latitude, longitude, apart).map(Known::height)
    });
    Read {
        ground: Ground {
            relief: relief.map(Arc::new),
            tiles: Arc::new(tiles),
        },
        more,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tests::Folder;

    /// Writes an elevation file whose ground is all `height` metres high.
    pub(crate) fn level(folder: &Folder, name: &str, height: i16) {
        let bytes = height.to_be_bytes().repeat(1_201 * 1_201);
        std::fs::write(folder.0.join(name), bytes).unwrap();
    }

    #[test]
    fn the_nearest_files_come_first_and_then_the_rest() {
        let folder = Folder::new("terrain-order");
        level(&folder, "N45E000.hgt", 700);
        level(&folder, "n45e003.HGT", 900);
        level(&folder, "N45E020.hgt", 100);
        std::fs::write(folder.0.join("N45E001.hgt"), [0; 10]).unwrap();
        std::fs::write(folder.0.join("notes.txt"), "N45E000").unwrap();
        let place = [45.5, 0.95];
        let near = read(&folder.0, place, &Tiles::new(), true);
        assert!(near.more);
        assert_eq!(near.ground.height(45.5, 0.5), Some(700.0));
        assert_eq!(near.ground.height(45.5, 1.01), None, "it runs out there");
        assert!(near.ground.relief.unwrap().height(45.5, 1.01) > 600.0);
        assert_eq!(near.ground.tiles.len(), 2, "a bad file is remembered");

        let all = read(&folder.0, place, &near.ground.tiles, false);
        assert!(!all.more);
        assert_eq!(all.ground.height(45.5, 3.5), Some(900.0));
        assert_eq!(all.ground.height(45.5, 20.5), None, "too far away");
        let fine = |corner: &str| {
            let held = all.ground.tiles.get(&Corner::parse(corner).unwrap());
            held.unwrap().as_ref().unwrap().fine
        };
        assert!(fine("N45E000") && !fine("N45E003"));

        let next = read(&folder.0, [45.5, 3.5], &all.ground.tiles, true);
        let held = |corner: &str| next.ground.tiles[&Corner::parse(corner).unwrap()].clone();
        assert!(held("N45E003").unwrap().fine, "all its points now");
        assert!(!held("N45E000").is_some_and(|held| held.fine));
    }

    #[test]
    fn without_files_there_is_no_ground() {
        let folder = Folder::new("terrain-none");
        for folder in [folder.0.clone(), folder.0.join("not there")] {
            let read = read(&folder, [45.5, 0.5], &Tiles::new(), true);
            assert!(read.ground.relief.is_none() && !read.more);
            assert_eq!(read.ground.height(45.5, 0.5), None);
        }
        assert_eq!(file_for(36.6, -118.2).as_deref(), Some("N36W119.hgt"));
        assert_eq!(file_for(f64::NAN, 0.0), None);
    }

    #[test]
    fn how_far_a_tile_is_counts_from_its_edge_and_over_the_date_line() {
        let corner = Corner::parse("N00E179").unwrap();
        assert!(away(corner, [0.5, 179.5]).abs() < 1e-9);
        assert!((away(corner, [0.5, -179.5]) - 0.5).abs() < 1e-4);
        assert!((away(corner, [2.0, 179.5]) - 1.0).abs() < 1e-9);
    }
}
