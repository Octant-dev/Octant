//! # Sources: Details
//!
//! What the hover of a source tells of it: a file's place, size and time, what
//! a recording says of itself, and every counter of a live source that has
//! something to say.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/regions/source_explorer/details.rs` | UI regions | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`details`] | fn | the lines of a source's hover, for a file, a recording or a live source |
//! | [`clock_line`] | fn | a device clock's drift, offset and jitter in one line, or that it is being measured |
//! | [`rejected_line`], [`left_out_line`] | fn | what a recording left out: values its kinds do not allow, channels with a repeated or invalid name |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Source`], [`LiveInfo`], [`RecordingFacts`]; [`format`](mod@format) |
//! | Used by | [`super::render`]; the app's tests |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::state::{LinkState, LiveInfo, RecordingFacts, RecordingInfo, Source};
use crate::theme;
use crate::ui::format;
use eframe::egui;
use std::fmt::Write as _;

/// Returns `nanos` as milliseconds with a decimal, or seconds from one second.
pub(super) fn milliseconds(nanos: i64) -> String {
    let millis = nanos as f64 / 1.0e6;
    if millis >= 1_000.0 {
        format!("{:.1} s", millis / 1_000.0)
    } else {
        format!("{millis:.1} ms")
    }
}

/// Returns the line of a live source's hover about its clock: for a device
/// clock its drift (fast or slow), how far behind or ahead it is and the jitter
/// of the arrivals, over the last 10 minutes, or that it is being measured; for
/// a source timed by the arrival only the jitter. `None` while there is
/// nothing to say.
pub(crate) fn clock_line(clock: &octant_origin::ingest::ClockReport) -> Option<String> {
    let jitter = clock
        .jitter_p99_ns
        .map(|nanos| format!("jitter p99 {}", milliseconds(nanos)));
    if !clock.device_clock {
        return jitter.map(|jitter| {
            let mut text = jitter;
            text.replace_range(..1, &text[..1].to_uppercase());
            text
        });
    }
    let (Some(drift), Some(offset)) = (clock.drift_ppb, clock.offset_ns) else {
        return Some("Device clock: measuring\u{2026}".to_owned());
    };
    let ppm = drift as f64 / 1_000.0;
    let direction = if drift >= 0 { "fast" } else { "slow" };
    let side = if offset >= 0 { "gained" } else { "lost" };
    let mut text = format!(
        "Device clock {:.0} ppm {direction} \u{b7} {side} {}",
        ppm.abs(),
        milliseconds(offset.abs()),
    );
    if let Some(jitter) = jitter {
        let _ = write!(text, " \u{b7} {jitter} (10 min)");
    }
    Some(text)
}

/// Returns `count` as a number of samples, in words.
fn samples(count: u64) -> String {
    format::counted(count, "sample", "samples")
}

/// Returns `count` as a number of lines, in words.
fn lines(count: u64) -> String {
    format::counted(count, "line", "lines")
}

/// Shows a live source's details: transport, clock, device and link, then its
/// counters and the window kept.
fn live_details(ui: &mut egui::Ui, source: &Source, info: &LiveInfo, window: usize) {
    ui.set_max_width(360.0);
    let state = if info.connected {
        ""
    } else {
        " (disconnected)"
    };
    ui.label(format!("Live: {}{state}", info.description));
    clock_details(ui, info);
    if let Some((name, file)) = &info.device {
        ui.label(format!("Device: {name} ({file})"));
    }
    ui.label(format!(
        "Link: {}, about {}",
        info.link.state.word(),
        format::rate(info.link.rate)
    ));
    if let LinkState::Failed(reason) = &info.link.state {
        ui.label(reason.as_str());
    }
    ui.label(format!(
        "{} · {} kept",
        format::counted(source.channels.len(), "channel", "channels"),
        samples(source.rows as u64),
    ));
    if info.connections > 1 {
        ui.label(format!(
            "Counters add up over {} connections",
            info.connections
        ));
    }
    for line in counter_lines(info) {
        ui.label(line);
    }
    if let Some(recording) = &info.recording {
        recording_details(ui, recording);
    }
    if let Some(run) = &source.run {
        run_details_lines(ui, run, source);
    }
    if info.trimmed {
        ui.label(window_line(info, window));
    }
}

/// Shows how a live source's clock keeps time, and what is wrong with it.
fn clock_details(ui: &mut egui::Ui, info: &LiveInfo) {
    if let Some(line) = clock_line(&info.stats.clock) {
        ui.label(line);
    }
    if info.time_runs_ahead() {
        ui.label("The device time runs far ahead of the arrivals: check its time unit.");
    }
    if let Some(ppm) = info.clock_off_ppm() {
        let percent = ppm.abs() as f64 / 10_000.0;
        ui.label(format!(
            "The device clock is {percent:.1} % off: check its time unit or its crystal."
        ));
    }
}

/// Returns a line for each counter of a live source: the first four always,
/// the others only when they counted something.
fn counter_lines(info: &LiveInfo) -> Vec<String> {
    let (stats, decoder, framer) = (&info.stats, &info.stats.decoder, &info.stats.framer);
    let mut all = vec![
        format!("{} received", samples(decoder.samples)),
        format!("{} dropped", samples(stats.dropped_samples)),
        format!("{} bad", lines(decoder.bad_lines)),
        format!("{} out of order", samples(info.out_of_order())),
    ];
    let mut when_any = |count: u64, words: &dyn Fn(u64) -> String, what: &str| {
        if count > 0 {
            all.push(format!("{}{what}", words(count)));
        }
    };
    when_any(
        info.rejected,
        &samples,
        " the device file's kind does not allow",
    );
    when_any(
        decoder.restarts,
        &|n| format::counted(n, "device restart", "device restarts"),
        "",
    );
    when_any(
        decoder.time_jumps,
        &lines,
        " refused for a time that jumped ahead",
    );
    when_any(
        stats.foreign_datagrams,
        &|n| format::counted(n, "datagram", "datagrams"),
        " from other senders ignored",
    );
    when_any(framer.oversize, &lines, " too long");
    when_any(framer.skipped, &format::bytes, " skipped");
    all
}

/// Returns the line that says how many samples a trimmed live source keeps,
/// with how long that is while it receives.
fn window_line(info: &LiveInfo, window: usize) -> String {
    let keeps = format!("Keeps the last {} per channel", samples(window as u64));
    if info.link.state == LinkState::Receiving && info.link.rate > 0.0 {
        let length = std::time::Duration::from_secs_f64(window as f64 / info.link.rate);
        format!(
            "{keeps} (about {} at the current rate)",
            format::rounded_duration(length)
        )
    } else {
        keeps
    }
}

/// Shows what a live source's recording is doing: its file, how much it
/// holds and for how long, the samples it lost, or why it failed.
fn recording_details(ui: &mut egui::Ui, recording: &RecordingInfo) {
    let file = crate::paths::file_name(&recording.path);
    if let Some(error) = &recording.error {
        ui.label(format!("Recording failed: {error}"));
        ui.label(format::path(&recording.path));
    } else {
        ui.label(format!("Recording to {file}"));
        ui.label(format!(
            "{} written \u{b7} {}",
            format::bytes(recording.bytes),
            format::duration(recording.elapsed)
        ));
        ui.label(format::path(&recording.path));
    }
    if recording.lost > 0 {
        ui.label(format!("{} lost (disk too slow)", samples(recording.lost)));
    }
}

/// Shows a run: its short id, who ran it, the device file it was read with,
/// how many samples came before Record, and, when its run file is kept as it
/// is, that edits are not saved.
fn run_details_lines(ui: &mut egui::Ui, run: &crate::state::Run, source: &Source) {
    ui.label(format!("Run {}", run.id.short()));
    if !run.operator().is_empty() {
        ui.label(format!("Operator {}", run.operator()));
    }
    if let Some(device) = run.device() {
        ui.label(format!("Device file {device}"));
    }
    if run.before_record() > 0 {
        ui.label(format!("Recorded after {}", samples(run.before_record())));
    }
    let events = run.events().len();
    if events > 0 {
        ui.label(format::counted(events, "event", "events"));
    }
    if let Some(kept) = source.run_file_kept() {
        let muted = theme::active_palette(ui.ctx()).text_muted;
        ui.label(egui::RichText::new(kept).color(muted));
    }
}

/// Shows what an Octant recording says of itself: the device's source and
/// transport, when it began and how often it connected, whether it ended with
/// its end mark, and what it lost.
fn recorded_details(ui: &mut egui::Ui, recorded: &RecordingFacts) {
    ui.label(format!(
        "Recorded from {}: {}",
        recorded.source, recorded.description
    ));
    ui.label(format!(
        "Started {} UTC \u{b7} {}",
        crate::recordings::utc_text(recorded.started),
        format::counted(recorded.connections, "connection", "connections")
    ));
    if recorded.ended_cleanly {
        ui.label("Ended cleanly");
    } else {
        ui.label(format!(
            "Ended without its end mark: {} ignored",
            format::bytes(recorded.tail)
        ));
    }
    if recorded.lost > 0 {
        ui.label(format!("{} lost while recording", samples(recorded.lost)));
    }
    if recorded.out_of_order > 0 {
        ui.label(format!(
            "{} out of order left out",
            samples(recorded.out_of_order)
        ));
    }
    if let Some(line) = rejected_line(recorded) {
        ui.label(line);
    }
    if let Some(line) = left_out_line(recorded) {
        ui.label(line);
    }
}

/// Returns the line that says values of a recording were left out because the
/// kind it gives their channel does not allow them, when there were:
/// `1 sample the recorded kind does not allow`.
pub(crate) fn rejected_line(recorded: &RecordingFacts) -> Option<String> {
    (recorded.rejected > 0).then(|| {
        format!(
            "{} the recorded kind does not allow",
            samples(recorded.rejected)
        )
    })
}

/// Returns the line that says channels of a recording were left out, when
/// there were: `2 channels left out (repeated or invalid name)`.
pub(crate) fn left_out_line(recorded: &RecordingFacts) -> Option<String> {
    (recorded.left_out_channels > 0).then(|| {
        format!(
            "{} left out (repeated or invalid name)",
            format::counted(recorded.left_out_channels, "channel", "channels")
        )
    })
}

/// Shows a source's details: path, size, time column, duration, problems.
pub(super) fn details(ui: &mut egui::Ui, source: &Source, live_window: usize) {
    if let Some(info) = source.live_info() {
        live_details(ui, source, info, live_window);
        return;
    }
    ui.set_max_width(360.0);
    if let Some(path) = source.path() {
        ui.label(format::path(path));
    }
    ui.label("Right-click the name to export it to CSV");
    ui.label(format!(
        "{} · {} · {}",
        format::bytes(source.bytes().unwrap_or(0)),
        format::counted(source.channels.len(), "channel", "channels"),
        format::duration(source.duration()),
    ));
    if let Some(run) = &source.run {
        run_details_lines(ui, run, source);
    }
    if let Some(recorded) = &source.recorded {
        recorded_details(ui, recorded);
    } else {
        ui.label(format!("Time: {}", source.time_description()));
    }
    if source.skipped_rows > 0 {
        ui.label(format!(
            "{} skipped: unreadable time",
            format::counted(source.skipped_rows, "row", "rows")
        ));
    }
    if source.bad_cells > 0 {
        ui.label(format!(
            "{} read as missing",
            format::counted(source.bad_cells, "unreadable cell", "unreadable cells")
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_opened_recording_says_how_many_values_its_kinds_did_not_allow() {
        let mut recorded = RecordingFacts {
            device: None,
            source: "board".to_owned(),
            description: String::new(),
            version: String::new(),
            started: 0,
            connections: 1,
            ended_cleanly: true,
            tail: 0,
            lost: 0,
            out_of_order: 0,
            rejected: 0,
            left_out_channels: 0,
        };
        assert_eq!(rejected_line(&recorded), None);
        recorded.rejected = 1;
        assert_eq!(
            rejected_line(&recorded).as_deref(),
            Some("1 sample the recorded kind does not allow")
        );
    }
}
