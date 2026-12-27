//! # Reference Setup Tests
//!
//! The reference board's device file and the streamer that stands in for the
//! board, through the real app, with no GPU: the committed device file reads
//! with the app's parser and names the channels of the core's reference
//! profile in order, the profile crosses the file's limits as the profile
//! says, and `octant-sim` run as a child process into the app's UDP
//! connection gives `mode` as a state with its labels, the buttons as
//! on/off, and a card of `irq_lat_max_ns` that turns amber while button A is
//! held.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/sim.rs` | Tests | Arturo de los Rios | 2026-12-08 |
//!
//! ## Interface
//!
//! | Test | Path covered |
//! |---|---|
//! | `the_reference_device_file_names_the_profiles_columns_in_order` | `firmware/reference/reference.toml` against `ingest::reference::COLUMNS`, and against the example of `docs/DEVICE-FORMAT.md` |
//! | `the_profile_crosses_the_device_files_limits_as_it_says` | button A past the warning limit and short of the alarm, button B and rest under the warning limit, the load under its own |
//! | `the_firmwares_column_table_the_device_file_and_the_profile_hold_the_same_columns` | `k_channels` in the firmware's `telemetry.c`, `reference.toml` and `ingest::reference::COLUMNS`: the same names, decimals and order, and the mode values |
//! | `octant_sim_into_the_app_gives_a_state_on_off_buttons_and_an_amber_card_while_a_is_held` | the child process (run until stopped), UDP, the device file, a card checked in every frame against the latest line, nothing assumed delivered |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `headless` from `app/src/tests/mod.rs`; `firmware/reference/app/telemetry.c` and `telemetry.h`; the connection helpers of `app/src/tests/live.rs`; `octant_origin::ingest::reference`; the built `octant-sim` binary (built here when it is not up to date) |
//! | Used by | `cargo test` (all platforms; no GPU needed) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::live::{connect_id, device_of, free_loopback, live_source, udp_with, BY_MILLISECONDS};
use super::{headless, wait_until};
use crate::tests::arrange::add_cards;
use crate::ui::views::readouts::seen::PAINTED;
use octant_origin::ingest::reference::{self, Mode};
use octant_origin::{ChannelKind, Limits};
use std::path::PathBuf;
use std::process::Command;

/// The committed device file of the reference board.
const DEVICE_FILE: &str = include_str!("../../../firmware/reference/reference.toml");

/// Returns the device file as the app reads it.
fn reference_device() -> octant_origin::ingest::ValidDevice {
    crate::devices::read::read_device(DEVICE_FILE).expect("the reference device file reads")
}

#[test]
fn the_reference_device_file_names_the_profiles_columns_in_order() {
    let device = reference_device();
    let names = device.layout().unwrap().names.clone();
    let header: Vec<&str> = reference::COLUMNS.iter().map(|(name, _)| *name).collect();
    // The first column is the time, which a device file does not list.
    assert_eq!(header[0], "t_ms");
    assert_eq!(names, header[1..]);
    let device = crate::devices::read::read_device(DEVICE_FILE).unwrap();
    let octant_origin::ingest::DecoderSpec::Lines(lines) = &device.spec().decoder else {
        panic!("the reference board sends lines");
    };
    assert_eq!(
        lines.time, BY_MILLISECONDS,
        "time is the first column, in milliseconds"
    );
    // The example of the format document describes the same channels.
    let document = include_str!("../../../docs/DEVICE-FORMAT.md").replace("\r\n", "\n");
    let after = &document[document
        .find("## Example: the reference board")
        .expect("the example is documented")..];
    let block = &after[after.find("```toml\n").unwrap() + 8..];
    let example = crate::devices::read::read_device(&block[..block.find("```").unwrap()]).unwrap();
    assert_eq!(example.layout().unwrap().names, names);
    assert_eq!(example.descriptions(), device.descriptions());
}

#[test]
fn the_profile_crosses_the_device_files_limits_as_it_says() {
    let device = reference_device();
    let described = device.descriptions().unwrap();
    let latency = described
        .iter()
        .zip(device.layout().unwrap().names.clone())
        .find(|(_, name)| name == "irq_lat_max_ns")
        .unwrap()
        .0;
    let load = described
        .iter()
        .zip(device.layout().unwrap().names.clone())
        .find(|(_, name)| name == "cpu_load_pct")
        .unwrap()
        .0;
    let high = |limits: Option<Limits>| limits.and_then(|limits| limits.high()).unwrap();
    let (warning, alarm) = (high(latency.warning), high(latency.alarm));
    let load_warning = high(load.warning);
    let mut seen = [false; 3];
    for line in 0..2 * reference::CYCLE_LINES {
        let values = reference::values(1, line, 100);
        let latency = values[7] as f64;
        let load = values[9] as f64 / 10.0;
        let mode = Mode::at(line);
        seen[mode as usize] = true;
        assert_eq!(values[13], mode as i64);
        match mode {
            Mode::Masked => assert!(
                latency > warning && latency < alarm,
                "button A: {latency} is amber, between {warning} and {alarm}"
            ),
            Mode::Idle | Mode::Busy => {
                assert!(latency < warning, "{mode:?}: {latency} is normal");
            }
        }
        assert!(load < load_warning, "the load stays normal in {mode:?}");
    }
    assert_eq!(seen, [true; 3], "every mode is entered");
}

/// Returns the built `octant-sim`, built first so it is never older than the
/// source (a no-op when it is current; `cargo test --workspace` has built it
/// already).
fn octant_sim() -> PathBuf {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let status = Command::new(cargo)
        .args(["build", "--quiet", "-p", "octant-sim"])
        .status()
        .expect("cargo runs");
    assert!(status.success(), "octant-sim builds");
    // The test binary is in target/<profile>/deps; the streamer is beside deps.
    let mut path = std::env::current_exe().unwrap();
    path.pop();
    path.pop();
    path.push(format!("octant-sim{}", std::env::consts::EXE_SUFFIX));
    assert!(path.exists(), "{} was built", path.display());
    path
}

/// A running `octant-sim`, stopped when it is dropped, so a failed test leaves
/// no streamer behind.
struct Streamer(std::process::Child);

impl Drop for Streamer {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The latest value of `channel` (a state's code, or an on/off 0 or 1), if it
/// has a sample.
fn latest_code(source: &crate::state::Source, segment: &str) -> Option<u32> {
    let channel = source
        .channels
        .iter()
        .find(|channel| channel.id().as_str().ends_with(&format!("/{segment}")))?;
    match channel.value(channel.len().checked_sub(1)?)? {
        octant_origin::Value::State { code, .. } => Some(code),
        _ => None,
    }
}

#[test]
fn octant_sim_into_the_app_gives_a_state_on_off_buttons_and_an_amber_card_while_a_is_held() {
    let sim = octant_sim();
    let mut harness = headless();
    let device = device_of("reference.toml", DEVICE_FILE);
    let address = free_loopback();
    connect_id(
        &mut harness,
        udp_with(address, BY_MILLISECONDS, Some(&device)),
    );
    let name = format!("udp_{}", address.port());
    // The streamer runs until it is stopped, so no line is needed for the test
    // to end, and the lines sent before the socket was bound are not missed:
    // nothing waits for the reader but the first line it reads.
    let _streamer = Streamer(
        Command::new(sim)
            .args(["udp", &address.to_string(), "--rate", "400"])
            .spawn()
            .expect("octant-sim runs"),
    );
    wait_until("the first line from octant-sim", || {
        harness.step();
        if live_source(harness.state()).is_some() {
            Ok(())
        } else {
            Err("no source yet".to_owned())
        }
    });
    // A card of the latency, in a readouts view.
    add_cards(&mut harness, &[format!("{name}/irq_lat_max_ns")]);
    let palette = *crate::theme::active_palette(&harness.ctx);
    // Step until the streamer has held button A and then button B. In each
    // frame the card is checked against the latest line it was drawn with:
    // amber when that line is in A's stretch, not amber when it is not.
    let (mut amber_seen, mut busy_seen) = (false, false);
    wait_until("button A held and then button B", || {
        PAINTED.with(|painted| painted.borrow_mut().clear());
        harness.step();
        let source = live_source(harness.state()).unwrap();
        let mode = latest_code(source, "mode");
        let painted = PAINTED
            .with(|painted| painted.borrow().clone())
            .into_iter()
            .rev()
            .find(|(label, _)| label == "IRQ_LAT_MAX_NS")
            .map(|(_, colour)| colour);
        if let (Some(mode), Some(colour)) = (mode, painted) {
            if mode == Mode::Masked as u32 {
                assert_eq!(colour, palette.limit_warning, "amber while A is held");
                amber_seen = true;
            } else {
                assert_ne!(colour, palette.limit_warning, "not amber with mode {mode}");
            }
            busy_seen |= amber_seen && mode == Mode::Busy as u32;
        }
        if busy_seen {
            Ok(())
        } else {
            Err(format!("amber seen {amber_seen}, BUSY seen {busy_seen}"))
        }
    });
    let source = live_source(harness.state()).unwrap();
    let channel = |segment: &str| {
        source
            .channels
            .iter()
            .find(|channel| channel.id().as_str() == format!("{name}/{segment}"))
            .unwrap_or_else(|| panic!("a channel {segment}"))
    };
    let mode = channel("mode");
    assert!(matches!(mode.kind(), ChannelKind::State(_)));
    assert_eq!(mode.state_labels().unwrap(), ["IDLE", "MASKED", "BUSY"]);
    for button in ["btn_a", "btn_b", "led_a", "led_b"] {
        assert_eq!(channel(button).kind(), ChannelKind::Boolean, "{button}");
    }
    // At least a whole stretch of A and of B has come, whatever UDP lost.
    assert!(channel("irq_lat_max_ns").len() > 200);
}

/// The firmware's column table, `k_channels` in its `telemetry.c`.
const FIRMWARE_TELEMETRY: &str = include_str!("../../../firmware/reference/app/telemetry.c");

/// Reads the name and the decimals of each row of the firmware's column table.
fn firmware_columns() -> Vec<(String, u32)> {
    let start = FIRMWARE_TELEMETRY
        .find("k_channels[TM_CHANNEL_COUNT]")
        .expect("the column table");
    let table = &FIRMWARE_TELEMETRY[start..];
    let table = &table[..table.find("};").expect("the table ends")];
    table
        .lines()
        .filter_map(|row| {
            let row = row.trim().strip_prefix('{')?.strip_suffix("},")?;
            let (name, decimals) = row.split_once(',')?;
            Some((
                name.trim().trim_matches('"').to_owned(),
                decimals.trim().trim_end_matches('U').parse().ok()?,
            ))
        })
        .collect()
}

#[test]
fn the_firmwares_column_table_the_device_file_and_the_profile_hold_the_same_columns() {
    let firmware = firmware_columns();
    let profile: Vec<(String, u32)> = reference::COLUMNS
        .iter()
        .map(|(name, decimals)| ((*name).to_owned(), *decimals))
        .collect();
    assert_eq!(firmware.len(), 14, "the table was read: {firmware:?}");
    assert_eq!(firmware, profile, "names and decimals, in order");
    // The device file names every column after the time column, in order.
    let device = reference_device();
    let names: Vec<&str> = firmware[1..]
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    assert_eq!(device.layout().unwrap().names, names);
    // The firmware's mode values are the device file's state labels, in order.
    let header = include_str!("../../../firmware/reference/app/telemetry.h");
    for (value, label) in ["TM_MODE_IDLE = 0", "TM_MODE_MASKED", "TM_MODE_BUSY"]
        .iter()
        .zip(["IDLE", "MASKED", "BUSY"])
    {
        assert!(header.contains(value), "{value} is in telemetry.h");
        assert!(DEVICE_FILE.contains(&format!("\"{label}\"")));
    }
}
