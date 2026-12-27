//! # Import
//!
//! What a worker does to open a recording: checks the path, makes sure the
//! memory it needs can be had, reads the file, and builds the source with every
//! index a frame would otherwise build. It knows nothing of the state.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/files/import.rs` | Entry | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`check`] | fn | the canonical path of a file that can be opened, or why not |
//! | [`open`] | fn | the source in a CSV file or an Octant recording |
//! | [`import_bytes`] | fn | the source in the bytes of a CSV file |
//! | [`import_recording`] | fn | the source in an Octant recording, read frame by frame |
//! | [`base_name`] | fn | the source name for a file |
//! | [`MEMORY_FACTOR`], [`RECORDING_FACTOR`] | const | memory a load needs, as a multiple of the file's size |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `octant_origin::csv`, `octant_origin::ingest::recording`; [`Source`]; [`crate::run_file`] |
//! | Used by | `loads`; the tests (a recording read back) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::loads::OPEN_EXTENSIONS;
use crate::state::source::SAMPLE_PATH;
use crate::state::{LoadError, Run, Source};
use octant_origin::csv::{self, CsvOptions};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Memory a load needs, as a multiple of the file's size: the bytes, plus the
/// channels parsed from them and the parser's working buffers. Measured peaks
/// run from 2.2 to 2.9 times the file for every column kind
/// (`column_kind_probe`), so 3 covers them.
const MEMORY_FACTOR: usize = 3;

/// What opening an Octant recording needs, as a multiple of the file's size:
/// the recording read from it (about its size) and the numeric views built
/// for the channels (about half). The file itself is not held.
const RECORDING_FACTOR: usize = 2;

/// The source name used when a file's name has nothing usable in it.
const FALLBACK_NAME: &str = "recording";

/// Returns the canonical path of the file at `path`, or why it cannot be
/// opened: missing or unreadable, a folder, or not a type Octant opens.
pub(super) fn check(path: &Path) -> Result<PathBuf, LoadError> {
    let canonical = path
        .canonicalize()
        .map_err(|error| LoadError::Unreadable(error.to_string()))?;
    if canonical.is_dir() {
        return Err(LoadError::Folder);
    }
    let supported = canonical
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            OPEN_EXTENSIONS
                .iter()
                .any(|known| known.eq_ignore_ascii_case(extension))
        });
    if supported {
        Ok(canonical)
    } else {
        Err(LoadError::Unsupported)
    }
}

/// Opens the recording at `path`, a CSV file or an Octant recording, as the
/// source `name`; `file` is its file name. What a worker does.
pub(super) fn open(path: PathBuf, name: String, file: String) -> Result<Source, LoadError> {
    let begun = Instant::now();
    if is_octant_recording(&path) {
        let (reader, size) = open_recording(&path)?;
        import_recording(reader, size, name, file, path, begun)
    } else {
        import_bytes(read(&path)?, name, file, path, begun)
    }
}

/// Parses `bytes`, the contents of the CSV file `file` at `path`, as the
/// source `name`, and builds each channel's indexes. The bytes are dropped as
/// soon as they are parsed. `begun` is when the load started, for the total
/// it logs.
///
/// Everything a frame would otherwise build is built here, on the worker:
/// the numeric view (an `f64` copy of the column and its min/max index) of
/// every channel but text, because the plot draws each of them through
/// `lod::visible_points`, lanes included.
pub(super) fn import_bytes(
    bytes: Vec<u8>,
    name: String,
    file: String,
    path: PathBuf,
    begun: Instant,
) -> Result<Source, LoadError> {
    let size = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    let parsing = Instant::now();
    let import =
        csv::import(&bytes, &CsvOptions::new(name.clone())).map_err(LoadError::NotARecording)?;
    let parse = parsing.elapsed();
    drop(bytes);
    let indexing = Instant::now();
    for channel in &import.channels {
        if channel.is_numeric() {
            let _ = channel.numeric();
        }
        let _ = channel.gaps();
        let _ = channel.code_index();
    }
    let index = indexing.elapsed();
    let label = file.clone();
    let data = path.clone();
    let mut source = Source::from_import(name, file, path, size, import);
    if data != Path::new(SAMPLE_PATH) {
        crate::run_file::attach(&mut source, &data);
    }
    tracing::info!(
        file = %label,
        bytes = size,
        rows = source.rows,
        channels = source.channels.len(),
        parse_ms = parse.as_millis(),
        index_ms = index.as_millis(),
        total_ms = begun.elapsed().as_millis(),
        "opened"
    );
    Ok(source)
}

/// Returns whether `path` names an Octant recording, by its extension.
fn is_octant_recording(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case(crate::recordings::EXTENSION))
}

/// Opens the Octant recording at `path` for reading, through a buffer, and
/// returns it with its size. The memory the load needs, [`RECORDING_FACTOR`]
/// times the size, is reserved up front and released, so a file too large for
/// the free memory is refused with a reason.
fn open_recording(path: &Path) -> Result<(std::io::BufReader<std::fs::File>, u64), LoadError> {
    let unreadable = |error: std::io::Error| LoadError::Unreadable(error.to_string());
    let file = std::fs::File::open(path).map_err(unreadable)?;
    let size = file.metadata().map_err(unreadable)?.len();
    reserve(
        usize::try_from(size).map_err(|_| LoadError::TooLarge)?,
        RECORDING_FACTOR,
    )?;
    Ok((std::io::BufReader::with_capacity(1 << 20, file), size))
}

/// Reads `reader`, an Octant recording of `size` bytes, as the source `name`:
/// one channel of floats for each recorded channel, equal times shared, with
/// the numeric view and gaps built here on the worker, as an import does. The
/// file is read frame by frame and never held whole; its columns are moved
/// into the channels. A recording that was cut opens as far as it goes; its
/// hover says how much was left out.
pub(crate) fn import_recording(
    reader: impl std::io::Read,
    size: u64,
    name: String,
    file: String,
    path: PathBuf,
    begun: Instant,
) -> Result<Source, LoadError> {
    let mut recording = octant_origin::ingest::recording::read_recording(reader)
        .map_err(|error| LoadError::Unreadable(error.to_string()))?;
    let Some(info) = recording.source.clone() else {
        return Err(LoadError::Unreadable(
            "it holds no recording: the file ends before its first frame is whole".to_owned(),
        ));
    };
    let opened = recording.take_channels(&name);
    let (channels, out_of_order, rejected) =
        (opened.channels, opened.out_of_order, opened.rejected);
    for channel in &channels {
        let _ = channel.numeric();
        let _ = channel.gaps();
    }
    let lost = recording.losses.iter().map(|loss| loss.samples).sum();
    let facts = crate::state::RecordingFacts {
        source: info.name.clone(),
        description: info.description.clone(),
        device: recording
            .run
            .as_ref()
            .and_then(|run| run.device.as_ref())
            .and_then(|(_, text)| crate::devices::read::device_name(text)),
        version: info.version.clone(),
        started: info.started.as_nanos(),
        connections: recording.connections.len(),
        ended_cleanly: recording.ended_cleanly,
        tail: recording.tail,
        lost,
        out_of_order,
        rejected,
        left_out_channels: usize::try_from(opened.left_out_channels).unwrap_or(usize::MAX),
    };
    let data = path.clone();
    let mut source = Source::from_recording(name, file, path, size, channels, facts);
    source.listened = Some(recording.listened);
    source.run = recording
        .run
        .as_ref()
        .map(|info| Run::recorded(info, std::mem::take(&mut recording.events)));
    crate::run_file::attach(&mut source, &data);
    tracing::info!(
        file = %source.file,
        bytes = size,
        rows = source.rows,
        channels = source.channels.len(),
        total_ms = begun.elapsed().as_millis(),
        "opened a recording"
    );
    Ok(source)
}

/// Reads the whole file at `path`, refusing it when the memory to load it
/// cannot be had.
///
/// While a file loads, its bytes and the channels parsed from them are held
/// together: about [`MEMORY_FACTOR`] times its size. That much is reserved
/// up front and released, so a file too large for the free memory is
/// refused with a reason instead of the allocation aborting the app.
fn read(path: &Path) -> Result<Vec<u8>, LoadError> {
    let unreadable = |error: std::io::Error| LoadError::Unreadable(error.to_string());
    let mut file = std::fs::File::open(path).map_err(unreadable)?;
    let size = file.metadata().map_err(unreadable)?.len();
    let size = usize::try_from(size).map_err(|_| LoadError::TooLarge)?;
    reserve_for(size)?;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(size)
        .map_err(|_| LoadError::TooLarge)?;
    file.read_to_end(&mut bytes).map_err(unreadable)?;
    Ok(bytes)
}

/// Reserves, then releases, the memory a load of `size` bytes needs
/// ([`MEMORY_FACTOR`] times `size`), or refuses with
/// [`LoadError::TooLarge`] when it cannot be had or its size overflows.
fn reserve_for(size: usize) -> Result<(), LoadError> {
    reserve(size, MEMORY_FACTOR)
}

/// Reserves, then releases, `factor` times `size` bytes, or refuses with
/// [`LoadError::TooLarge`] when they cannot be had or the product overflows.
fn reserve(size: usize, factor: usize) -> Result<(), LoadError> {
    let mut probe: Vec<u8> = Vec::new();
    size.checked_mul(factor)
        .and_then(|needed| probe.try_reserve_exact(needed).ok())
        .ok_or(LoadError::TooLarge)
}

/// Returns the source name for the file at `path`: its stem in lower case,
/// with characters not allowed in a channel id replaced, or
/// [`FALLBACK_NAME`] when the stem has no ASCII letter or digit.
pub(super) fn base_name(path: &Path) -> String {
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    if stem.chars().any(|c| c.is_ascii_alphanumeric()) {
        CsvOptions::new(stem).source_name()
    } else {
        FALLBACK_NAME.to_owned()
    }
}

#[cfg(test)]
mod tests;
