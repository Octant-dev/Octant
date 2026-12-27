//! # Remembered Devices
//!
//! "Remember this device": writes a device file from a source connected in
//! this session, or rewrites the one it is read as, on a worker, since the
//! system is asked for a serial port's USB identity, which may take a moment.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/live/remember.rs` | Entry | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Remembering::keep`] | fn | keeps what a connection asked for, which the device file is made from |
//! | [`Remembering::start`] | fn | writes the device file of a source |
//! | [`Remembering::poll`] | fn | says how the files being written ended |
//!
//! Dropped with the app, it waits a moment for the files being written.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`ConnectRequest`]; [`crate::devices::remember::remember`]; [`Worker`]; [`AppState::live_facts`] |
//! | Used by | [`super::Live`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::folders::{Folders, Kept};
use super::ConnectRequest;
use crate::devices::remember::{Remember, RememberTransport};
use crate::state::{AppState, LiveId, NoticeLevel};
use crate::worker::{Worker, EXIT_WAIT};
use eframe::egui;
use octant_origin::ingest::{ChannelDetail, ChannelSpec};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::Instant;

/// How many connections' requests are kept.
const REQUESTS_KEPT: usize = 64;

/// What device files can be made from, and those being written.
#[derive(Default)]
pub(super) struct Remembering {
    /// What each connection asked for, newest last; the oldest are forgotten
    /// past [`REQUESTS_KEPT`].
    requests: VecDeque<(LiveId, ConnectRequest)>,
    /// The device files being written: each worker answers with the file.
    writing: Vec<Worker<Result<PathBuf, String>>>,
}

impl Drop for Remembering {
    fn drop(&mut self) {
        let deadline = Instant::now() + EXIT_WAIT;
        for worker in std::mem::take(&mut self.writing) {
            worker.see_out("a device file", deadline);
        }
    }
}

impl Remembering {
    /// Keeps what the connection `id` asked for.
    pub(super) fn keep(&mut self, id: LiveId, request: ConnectRequest) {
        self.requests.push_back((id, request));
        if self.requests.len() > REQUESTS_KEPT {
            self.requests.pop_front();
        }
    }

    /// Writes a device file from the source whose latest connection is `id`
    /// (or, to `update`, rewrites the one it is read as), on a worker.
    /// [`poll`](Self::poll) says how it ended.
    pub(super) fn start(
        &mut self,
        id: LiveId,
        update: bool,
        folders: &Folders,
        state: &mut AppState,
        context: &egui::Context,
    ) {
        let job = match self.file_of(id, update, folders, state) {
            Ok(job) => job,
            Err((level, reason)) => return state.notify(level, reason),
        };
        self.writing.push(Worker::start(
            "octant-remember-device",
            context,
            move || {
                let serial = matches!(job.transport, RememberTransport::Serial { .. });
                let ports = if serial {
                    octant_origin::ingest::list_ports().unwrap_or_default()
                } else {
                    Vec::new()
                };
                crate::devices::remember::remember(&job, &ports)
            },
        ));
    }

    /// Returns the device file to write for the source whose latest connection
    /// is `id`, or what to say when it is not one to remember.
    fn file_of(
        &self,
        id: LiveId,
        update: bool,
        folders: &Folders,
        state: &AppState,
    ) -> Result<Remember, (NoticeLevel, String)> {
        let request = self.requests.iter().find(|(known, _)| *known == id);
        let (Some((_, request)), Some(facts)) = (request, state.live_facts(id)) else {
            return Err((
                NoticeLevel::Warning,
                "This source cannot be remembered: it was not connected in this session."
                    .to_owned(),
            ));
        };
        let Some(transport) = request.transport_to_remember(facts.sender) else {
            return Err((
                NoticeLevel::Warning,
                "The simulator is not a device to remember.".to_owned(),
            ));
        };
        let (folder, _) = folders.get(Kept::Devices).map_err(|reason| {
            (
                NoticeLevel::Error,
                format!("The devices folder could not be made: {reason}."),
            )
        })?;
        let config = request.config();
        let file = facts.device.as_ref().filter(|_| update);
        let channels = facts
            .channels
            .iter()
            .map(|(segment, label, unit)| ChannelSpec {
                name: segment.clone(),
                label: (label != segment).then(|| label.clone()),
                unit: unit.clone(),
                detail: ChannelDetail::default(),
            });
        Ok(Remember {
            transport,
            framing: config.framer,
            delimiter: config.decoder.delimiter,
            time: config.decoder.time,
            channels: channels.collect(),
            update: file.map(|(_, file)| folder.join(file)),
            folder,
        })
    }

    /// Says how the device files that were being written ended.
    pub(super) fn poll(&mut self, state: &mut AppState) {
        self.writing.retain(|worker| {
            let Some(answer) = worker.answer() else {
                return true;
            };
            match answer.and_then(|written| written) {
                Ok(path) => state.notify(
                    NoticeLevel::Info,
                    format!(
                        "Saved the device file {}. A source's menu opens the devices folder.",
                        path.display()
                    ),
                ),
                Err(reason) => state.notify(
                    NoticeLevel::Error,
                    format!("The device could not be remembered: {reason}."),
                ),
            }
            false
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Folder;
    use std::time::Duration;

    #[test]
    fn a_device_file_still_being_written_when_the_app_closes_is_written() {
        let folder = Folder::new("device-file-at-exit");
        let path = folder.0.join("board.toml");
        let target = path.clone();
        let mut remembering = Remembering::default();
        let context = egui::Context::default();
        let write = move || {
            // Slow work: the system is asked for its ports first.
            std::thread::sleep(Duration::from_millis(300));
            let written = std::fs::write(&target, "a device");
            written.map(|()| target).map_err(|error| error.to_string())
        };
        remembering
            .writing
            .push(Worker::start("test", &context, write));
        drop(remembering);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "a device");
    }
}
