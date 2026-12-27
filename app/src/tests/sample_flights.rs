//! # Sample Flights Tests
//!
//! The flights that come with Octant: a rocket, an uncrewed aircraft, and a
//! mission of a rocket and a spaceplane. Each has a recording for every device,
//! a 3D scene and a workspace that opens them, with what the devices send spread
//! over its pages. The recordings are not in the repository:
//! `tools/samples/scenes.sh` flies them with the simulator and has the test here
//! write them.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/sample_flights.rs` | Tests | Arturo de los Rios | 2026-12-26 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `the_sample_workspaces_show_what_their_devices_send` | test | every channel they name is in the device file, and their files are named as the installer puts them |
//! | `the_sample_workspaces_leave_nothing_out` | test | every value a device sends is on a page, but for places and attitudes, which the 3D view and the map show |
//! | `the_sample_flights_are_written` | test, ignored | writes the recordings, and opens each workspace as someone who follows the guide would |
//! | `the_sample_mission_is_written` | test, ignored | the same for the mission, which does not come with Octant, in a folder of its own |
//! | `the_sample_flights_are_pictured` | test, ignored | writes a picture of each page to `target/samples` |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::recorded`]; the framer and the decoder of `octant_origin::ingest`; `app/assets/samples/`, `flight/octant/`, `target/samples/` |
//! | Used by | `cargo test`; `tools/samples/scenes.sh` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::live::device_of;
use super::recorded::{Column, Recorded};
use super::scene::{contents, repository};
use super::{desktop, drop_files, headless_choosing, wait_for_loads};
use crate::state::views::ViewKind;
use crate::state::Intent;
use crate::workspace_file::WorkspaceDocument;
use octant_origin::ingest::{FrameDecoder, Framer};
use octant_origin::run::{RunId, RunInfo};
use octant_origin::{ChannelDescription, ChannelId, Timestamp};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// A flight that comes with Octant.
struct Sample {
    /// What its workspace is called.
    name: &'static str,
    /// What its scene file is called.
    scene: &'static str,
    /// What its model is called.
    model: &'static str,
    /// What sends its values.
    devices: &'static [Sender],
    /// The second of the flight at which each page is pictured.
    pages: &'static [u64],
}

/// A device of a flight.
struct Sender {
    /// What its recording is called.
    name: &'static str,
    /// What its device file and its bytes are called.
    file: &'static str,
    /// The UDP port the simulator sends it to.
    port: u16,
    /// Its run id: always the same, so the file is the same each time.
    run: &'static str,
    /// The least number of values it holds.
    values: usize,
}

/// The flights.
const SAMPLES: [Sample; 3] = [
    Sample {
        name: "Kestrel flight",
        scene: "kestrel.scene.toml",
        model: "kestrel.glb",
        devices: &[Sender {
            name: "Kestrel flight",
            file: "kestrel",
            port: 9005,
            run: "6b657374-7265-4c00-8000-000000000001",
            values: 250_000,
        }],
        pages: &[352, 60, 330, 352],
    },
    Sample {
        name: "Petrel flight",
        scene: "petrel.scene.toml",
        model: "petrel.glb",
        devices: &[Sender {
            name: "Petrel flight",
            file: "petrel",
            port: 9004,
            run: "70657472-656c-4000-8000-000000000001",
            values: 1_500_000,
        }],
        pages: &[400, 400, 400, 60],
    },
    Sample {
        name: "Orbital mission",
        scene: "launch.scene.toml",
        model: "stack.glb",
        devices: &[
            Sender {
                name: "Mission rocket",
                file: "rocket",
                port: 9001,
                run: "6d697373-696f-4e00-8000-000000000001",
                values: 1_000_000,
            },
            Sender {
                name: "Mission spaceplane",
                file: "craft",
                port: 9002,
                run: "6d697373-696f-4e00-8000-000000000002",
                values: 1_000_000,
            },
            Sender {
                name: "Mission truth",
                file: "truth",
                port: 9003,
                run: "6d697373-696f-4e00-8000-000000000003",
                values: 1_000_000,
            },
        ],
        pages: &[
            30, 95, 60, 60, 400, 60, 1_500, 1_345, 2_600, 1_365, 3_860, 3_000,
        ],
    },
];
/// When they were flown: 2026-12-26, 15:00 UTC.
const FLOWN: i64 = 1_798_297_200_000_000_000;

impl Sample {
    /// Whether it is too big to come with Octant: it has a folder of its own.
    fn is_apart(&self) -> bool {
        self.devices.len() > 1
    }

    /// Where it is written.
    fn folder(&self) -> PathBuf {
        let folder = if self.is_apart() { "mission" } else { "scenes" };
        repository("target/samples").join(folder)
    }

    /// Its workspace, as it is in the repository.
    fn workspace(&self) -> String {
        std::fs::read_to_string(repository(&format!(
            "app/assets/samples/{}.octant",
            self.name
        )))
        .unwrap()
    }
}

impl Sender {
    /// What the ids of its channels begin with.
    fn source(&self) -> String {
        self.name.to_lowercase().replace(' ', "_")
    }

    /// The names of its channels.
    fn sent(&self) -> Vec<String> {
        let (file, text) = self.device();
        let device = device_of(&file, &text);
        let decoder = FrameDecoder::new(device.device.decoder_config(), Some(&device.device));
        decoder.channels().unwrap().names.clone()
    }

    /// Its device file.
    fn device(&self) -> (String, String) {
        let file = format!("{}.toml", self.file);
        let text = std::fs::read_to_string(repository(&format!("flight/octant/{file}"))).unwrap();
        (file, text)
    }

    /// The recording of the `bytes` its computer sent, each message at the time
    /// it carries.
    fn recorded(&self, bytes: &[u8]) -> Recorded {
        let (file, text) = self.device();
        let device = device_of(&file, &text);
        let device = &device.device;
        let mut framer = Framer::new(&device.spec().framing).unwrap();
        let mut decoder = FrameDecoder::new(device.decoder_config(), Some(device));
        let mut samples = Vec::new();
        framer.push(bytes, |frame| {
            let ms = u32::from_le_bytes([frame[3], frame[4], frame[5], frame[6]]);
            let at = Timestamp::from_nanos(FLOWN + i64::from(ms) * 1_000_000);
            decoder.decode(frame, at, &mut samples);
        });
        assert_eq!(framer.stats().skipped, 0, "every byte is part of a message");
        assert_eq!(decoder.stats().bad_checksums, 0);
        assert!(samples.len() > self.values, "{} values", samples.len());
        let channels = decoder.channels().unwrap().clone();
        let mut own = vec![Vec::new(); channels.names.len()];
        for sample in samples {
            own[sample.channel].push(sample);
        }
        let said = device.descriptions().unwrap_or_default();
        let columns = own.iter().enumerate().map(|(index, own)| {
            let column = Column::new(&channels.names[index], own, |s| s.time, |s| s.value);
            let column = column.labelled(&channels.labels[index]);
            let said: Option<&ChannelDescription> = said.get(index);
            let column = column.said(said.cloned().unwrap_or_default());
            match &channels.units[index] {
                Some(unit) => column.unit(unit),
                None => column,
            }
        });
        Recorded::of(self.name, Timestamp::from_nanos(FLOWN))
            .over(&format!("UDP port {}, simulated", self.port))
            .run(RunInfo {
                run_id: RunId::parse(self.run).unwrap(),
                operator: String::new(),
                device: Some((file, text)),
                before_record: 0,
            })
            .columns(columns)
    }
}

/// Whether the 3D view and the map show the channel `name`, or it is a device's
/// clock: a place, an attitude, or what the simulator leaves out.
fn is_drawn(name: &str) -> bool {
    let ends = ["_north", "_east", "_down", "latitude", "longitude"];
    let of_part = ["rocket_altitude", "craft_altitude"].contains(&name);
    let is_place = of_part || ends.iter().any(|end| name.ends_with(end));
    is_place || name.contains("att_") || ["t_ms", "left_out"].contains(&name)
}

#[test]
fn the_sample_workspaces_show_what_their_devices_send() {
    for sample in &SAMPLES {
        let document = WorkspaceDocument::from_json(&sample.workspace()).unwrap();
        assert_eq!(document.skipped_views, 0);
        assert_eq!(document.sources.len(), sample.devices.len());
        for (source, device) in document.sources.iter().zip(sample.devices) {
            let recording = format!("{}.octrec", device.name);
            assert_eq!(source.relative_path.as_ref(), Some(&recording));
            assert_eq!(source.name, device.source());
        }
        let sent: Vec<(String, Vec<String>)> = sample
            .devices
            .iter()
            .map(|device| (device.source(), device.sent()))
            .collect();
        let mut scenes = 0;
        for view in &document.views {
            if let ViewKind::Scene(scene) = &view.kind {
                assert_eq!(scene.relative_file.as_deref(), Some(sample.scene));
                assert!(repository(&format!("flight/octant/{}", sample.scene)).is_file());
                scenes += 1;
            }
            for id in view.kind.channels().unwrap_or_default() {
                let of = sent.iter().find(|(source, _)| id.source() == source);
                let (_, names) = of.unwrap_or_else(|| panic!("{id}"));
                assert!(names.iter().any(|name| name == id.name()), "{id}");
            }
        }
        assert_eq!(scenes, 1);
    }
}

#[test]
fn the_sample_workspaces_leave_nothing_out() {
    for sample in &SAMPLES {
        let document = WorkspaceDocument::from_json(&sample.workspace()).unwrap();
        let shown: BTreeSet<&str> = document
            .views
            .iter()
            .flat_map(|view| view.kind.channels().unwrap_or_default())
            .map(ChannelId::as_str)
            .collect();
        for device in sample.devices {
            for name in device.sent().iter().filter(|name| !is_drawn(name)) {
                let id = format!("{}/{name}", device.source());
                // The rocket and the spaceplane say the same of what both did.
                let told = device.file == "truth" && !name.starts_with("module_");
                let told = told
                    && sample
                        .devices
                        .iter()
                        .any(|other| shown.contains(format!("{}/{name}", other.source()).as_str()));
                assert!(told || shown.contains(id.as_str()), "{id} is on no page");
            }
        }
    }
}

/// Opens the workspace in `folder` and checks that nothing is missing.
fn opens(sample: &Sample, folder: &Path) {
    let mut harness = headless_choosing(Vec::new());
    let workspace = folder.join(format!("{}.octant", sample.name));
    drop_files(&mut harness, vec![workspace]);
    wait_for_loads(&mut harness);
    harness.run();
    let state = &harness.state().state;
    assert_eq!(state.sources().len(), sample.devices.len());
    assert!(state.unresolved_sources().is_empty());
    for id in state
        .views()
        .iter()
        .flat_map(|view| view.kind.channels().unwrap_or_default())
    {
        assert!(state.channel(id).is_some(), "{id} is in the recording");
    }
    let (_, scene) = super::scene::scene(&harness);
    assert!(scene.file.starts_with(folder), "{}", scene.file.display());
    contents(&mut harness).unwrap();
}

/// Writes `sample` into its folder, and opens it there.
fn write(sample: &Sample) {
    let folder = sample.folder();
    std::fs::create_dir_all(&folder).unwrap();
    for device in sample.devices {
        let bytes = format!("target/samples/{}.bin", device.file);
        let bytes = std::fs::read(repository(&bytes)).unwrap();
        let recording = folder.join(format!("{}.octrec", device.name));
        std::fs::write(recording, device.recorded(&bytes).bytes()).unwrap();
    }
    for file in [sample.scene, sample.model] {
        let from = repository(&format!("flight/octant/{file}"));
        std::fs::copy(from, folder.join(file)).unwrap();
    }
    let workspace = folder.join(format!("{}.octant", sample.name));
    std::fs::write(workspace, sample.workspace()).unwrap();
    opens(sample, &folder);
}

#[test]
#[ignore = "needs the flown bytes and the models; tools/samples/scenes.sh runs it"]
fn the_sample_flights_are_written() {
    for sample in SAMPLES.iter().filter(|sample| !sample.is_apart()) {
        write(sample);
    }
}

#[test]
#[ignore = "needs the flown bytes and the launch stack's model; tools/samples/scenes.sh runs it"]
fn the_sample_mission_is_written() {
    for sample in SAMPLES.iter().filter(|sample| sample.is_apart()) {
        write(sample);
    }
}

#[test]
#[ignore = "needs the flights that tools/samples/scenes.sh makes, and a graphics device"]
fn the_sample_flights_are_pictured() {
    let folder = repository("target/samples");
    for sample in &SAMPLES {
        let mut harness = desktop();
        let workspace = sample.folder().join(format!("{}.octant", sample.name));
        drop_files(&mut harness, vec![workspace]);
        wait_for_loads(&mut harness);
        for (page, &second) in sample.pages.iter().enumerate() {
            let state = &mut harness.state_mut().state;
            state.apply(Intent::TurnPage(page));
            let start = *state.replay_extent().unwrap().start();
            let at = start.saturating_add(Duration::from_secs(second));
            state.apply(Intent::Scrub(at));
            if page == 0 {
                contents(&mut harness).unwrap();
            }
            // The 3D view draws beside the window: a few frames until it is there.
            for _ in 0..60 {
                harness.step();
                std::thread::sleep(Duration::from_millis(10));
            }
            let name = format!("{}-{}.png", sample.name, page + 1);
            harness.render().unwrap().save(folder.join(name)).unwrap();
        }
    }
}
