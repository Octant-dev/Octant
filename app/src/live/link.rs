//! # Link
//!
//! One open connection: its reader, and what the app keeps beside it. The
//! reader is behind a trait, so a test can put a scripted queue in its place.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/live/link.rs` | Entry | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Link`] | trait | what is needed of a reader: its queue, stop, join, and requests to it; [`LiveHandle`] in the app |
//! | [`Connection`], [`find`] | struct, fn | an open connection, and the one of an id |
//! | [`take`] | fn | at most so many of the messages that wait, without blocking |
//! | [`events`] | fn | what a message means to the state |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`LiveHandle`], [`LiveMessage`], [`Control`]; [`Tracker`]; [`LiveEvent`] |
//! | Used by | [`super::Live`], `recording`, `terminal` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::tracker::Tracker;
use crate::state::{LiveEvent, LiveId};
use octant_origin::ingest::{Control, ControlFull, LiveHandle, LiveMessage, LiveReport};
use std::sync::mpsc::Receiver;

/// What [`Live`](super::Live) needs of a connection's reader: [`LiveHandle`] in the app, a
/// scripted queue in tests.
pub(super) trait Link {
    /// The queue the reader fills.
    fn receiver(&self) -> &Receiver<LiveMessage>;
    /// Asks the reader to end; never waits.
    fn stop(&mut self);
    /// Whether the reader has ended.
    fn is_finished(&self) -> bool;
    /// Waits for the reader and returns its report.
    fn join(self: Box<Self>) -> LiveReport;
    /// Sends the reader a request (recording on or off); a link that cannot
    /// take one says so.
    fn control(&self, control: Control) -> Result<(), ControlFull> {
        let _ = control;
        Ok(())
    }
}

impl Link for LiveHandle {
    fn receiver(&self) -> &Receiver<LiveMessage> {
        LiveHandle::receiver(self)
    }

    fn stop(&mut self) {
        LiveHandle::stop(self);
    }

    fn is_finished(&self) -> bool {
        LiveHandle::is_finished(self)
    }

    fn join(self: Box<Self>) -> LiveReport {
        LiveHandle::join(*self)
    }

    fn control(&self, control: Control) -> Result<(), ControlFull> {
        LiveHandle::control(self, control)
    }
}

/// One open connection.
pub(super) struct Connection {
    /// The connection.
    pub(super) id: LiveId,
    /// Its reader.
    pub(super) link: Box<dyn Link>,
    /// What has arrived on it, for the link's health.
    pub(super) tracker: Tracker,
    /// The transport in words, for a recording's source facts.
    pub(super) description: String,
    /// The name of the device file it reads, if it reads one.
    pub(super) device: Option<String>,
    /// The device file's name and text as they were when the connection was
    /// made, kept for the run of a recording of it.
    pub(super) device_file: Option<(String, String)>,
    /// The source it may continue, until the state knows its layout: its
    /// recording and terminal wait for that.
    pub(super) continues: Option<String>,
}

/// Returns the connection `id`, if it is open.
pub(super) fn find(connections: &[Connection], id: LiveId) -> Option<&Connection> {
    connections.iter().find(|connection| connection.id == id)
}

/// Takes at most `budget` messages that are waiting, without blocking.
pub(super) fn take<T>(receiver: &Receiver<T>, budget: usize) -> Vec<T> {
    receiver.try_iter().take(budget).collect()
}

/// Returns the events a message means for the connection `id`.
pub(super) fn events(id: LiveId, message: LiveMessage) -> Vec<LiveEvent> {
    match message {
        // A header that differs from the channels a device fixed is shown with
        // the device files; until then it is only counted.
        LiveMessage::Opened { .. } | LiveMessage::HeaderMismatch { .. } => Vec::new(),
        LiveMessage::Layout(layout) => vec![LiveEvent::Layout { id, layout }],
        LiveMessage::Relabel(channels) => vec![LiveEvent::Relabel { id, channels }],
        LiveMessage::Sent { bytes, error } => vec![LiveEvent::Sent { id, bytes, error }],
        LiveMessage::Quiet(until) => vec![LiveEvent::Quiet { id, until }],
        LiveMessage::Samples { channels, stats } => vec![
            LiveEvent::Samples {
                id,
                batches: channels,
            },
            LiveEvent::Health { id, stats },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::super::MESSAGES_PER_FRAME;
    use super::*;
    use std::sync::mpsc::channel;

    #[test]
    fn a_burst_is_taken_in_slices_of_the_budget() {
        let (sender, receiver) = channel();
        for n in 0..10_000_u32 {
            sender.send(n).unwrap();
        }
        let first = take(&receiver, MESSAGES_PER_FRAME);
        assert_eq!(first.len(), MESSAGES_PER_FRAME);
        assert_eq!(first[0], 0);
        let second = take(&receiver, MESSAGES_PER_FRAME);
        assert_eq!(second[0], 64, "the next slice follows, none is lost");
        let mut rest = 0;
        loop {
            let slice = take(&receiver, MESSAGES_PER_FRAME);
            rest += slice.len();
            if slice.len() < MESSAGES_PER_FRAME {
                break;
            }
        }
        assert_eq!(rest + 2 * MESSAGES_PER_FRAME, 10_000);
    }
}
