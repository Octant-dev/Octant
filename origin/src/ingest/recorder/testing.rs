//! # Sinks and Sources for Tests
//!
//! What the tests of the recorder and of the live reader record from and to.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/recorder/testing.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `source`, `run` | fn | the facts of a source and of a run |
//! | `Memory` | struct | a sink a test can read, that can fail or be slow |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Durable`] |
//! | Used by | the tests of [`super`] and of [`crate::ingest::live`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::Durable;
use crate::ingest::recording::SourceInfo;
use crate::run::RunInfo;
use crate::Timestamp;
use std::io::{self, Write};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// A recording's source facts.
pub(crate) fn source() -> SourceInfo {
    SourceInfo {
        name: "board".to_owned(),
        description: "test".to_owned(),
        version: "0".to_owned(),
        started: Timestamp::from_nanos(1),
    }
}

/// A run's facts.
pub(crate) fn run() -> RunInfo {
    RunInfo {
        run_id: crate::run::RunId::new(),
        operator: "tester".to_owned(),
        device: None,
        before_record: 0,
    }
}

/// A sink that keeps its bytes where the test can read them.
#[derive(Clone, Default)]
pub(crate) struct Memory {
    /// What was written.
    pub(crate) bytes: Arc<Mutex<Vec<u8>>>,
    /// The bytes the sink takes before it fails, if it fails.
    pub(crate) budget: Option<usize>,
    /// A pause on every write.
    pub(crate) pause: Duration,
}

impl Write for Memory {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        std::thread::sleep(self.pause);
        let mut bytes = self.bytes.lock().unwrap();
        if let Some(budget) = self.budget {
            if bytes.len() >= budget {
                return Err(io::Error::other("the disk is full"));
            }
            let room = (budget - bytes.len()).min(buffer.len());
            bytes.extend_from_slice(&buffer[..room]);
            return Ok(room);
        }
        bytes.extend_from_slice(buffer);
        Ok(buffer.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Durable for Memory {}
