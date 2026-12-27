//! # Devices: Folder
//!
//! The user's device files, read from `Documents/Octant/Devices` on a worker,
//! and which of them a port or a socket is.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/devices/folder.rs` | Entry | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`DeviceEntry`] | struct | a file in the folder, valid or with its error, and its text as read, so a recording can keep the very text a connection used |
//! | [`devices_folder`] | fn | `Documents/Octant/Devices`, made if need be |
//! | [`ask_for_devices`] | fn | has the folder read on a worker ([`crate::worker::Asked`]) |
//! | [`rank_matches`], [`udp_devices`] | fn | the devices that match a serial port, best first; the UDP devices with their ports |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::read`]; [`crate::recordings`] (the Octant folder); [`crate::worker`] |
//! | Used by | [`crate::ui::regions::connect`] (the Device choice), [`crate::ui::regions::source_explorer`] (the add menu), [`crate::live`] (where a remembered device goes) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::read::read_device;
use crate::paths::file_name;
use crate::worker::Asked;
use eframe::egui;
use octant_origin::ingest::{DeviceMatch, PortInfo, TcpConfig, ValidDevice};
use std::path::{Path, PathBuf};

/// The largest device file read: a file of more than this is refused.
const MAX_FILE_BYTES: u64 = 1 << 20;

/// Returns the folder device files are kept in, made if need be, and a note
/// when it is not under the Documents folder.
///
/// # Errors
///
/// Returns why the folder could not be made.
pub(crate) fn devices_folder() -> Result<(PathBuf, Option<String>), String> {
    crate::recordings::octant_folder("Devices")
}

/// One file of the devices folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DeviceEntry {
    /// The file.
    pub(crate) file: PathBuf,
    /// The file's name, as the list shows it.
    pub(crate) file_name: String,
    /// The device, or why the file is refused.
    pub(crate) device: Result<ValidDevice, String>,
    /// The file's text as it was read, which the device above was made from;
    /// empty when it could not be read.
    pub(crate) text: String,
}

impl DeviceEntry {
    /// Returns the entry of the file `file`, whose text is `text`.
    pub(crate) fn of(file: &Path, text: String) -> Self {
        let file_name = file_name(file);
        Self {
            file: file.to_path_buf(),
            device: read_device(&text).map_err(|error| format!("{file_name}: {error}")),
            file_name,
            text,
        }
    }

    /// Returns how a port or a socket is recognised as the device, when the
    /// file is valid and says so.
    fn matcher(&self) -> Option<&DeviceMatch> {
        self.device.as_ref().ok()?.spec().matcher.as_ref()
    }

    /// Returns what the list calls the entry: the device's name, or the
    /// file's when the file is refused.
    pub(crate) fn title(&self) -> &str {
        self.device
            .as_ref()
            .map_or(self.file_name.as_str(), |device| {
                device.spec().name.as_str()
            })
    }
}

/// Reads the device file `file` into an entry.
fn read_entry(file: &Path) -> DeviceEntry {
    let read = || {
        if std::fs::metadata(file)?.len() > MAX_FILE_BYTES {
            return Err(std::io::Error::other("the file is larger than 1 MiB"));
        }
        std::fs::read_to_string(file)
    };
    match read() {
        Ok(text) => DeviceEntry::of(file, text),
        Err(error) => {
            let file_name = file_name(file);
            DeviceEntry {
                file: file.to_path_buf(),
                device: Err(format!("{file_name}: {error}")),
                file_name,
                text: String::new(),
            }
        }
    }
}

/// Lists the device files in `folder`, by file name.
pub(super) fn list_folder(folder: &Path) -> Result<Vec<DeviceEntry>, String> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder)
        .map_err(|error| format!("{} could not be read ({error})", folder.display()))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("toml"))
        })
        .collect();
    files.sort();
    Ok(files.iter().map(|file| read_entry(file)).collect())
}

/// Returns the valid device files that match the serial port `port`, best
/// first: a file whose match names a serial number comes before one that does
/// not, and of those the first by file name. The first is the device the port
/// is; the others are what the hover says also matched.
pub(crate) fn rank_matches<'a>(
    entries: &'a [DeviceEntry],
    port: &PortInfo,
) -> Vec<&'a DeviceEntry> {
    let mut found: Vec<&DeviceEntry> = entries
        .iter()
        .filter(|entry| entry.matcher().is_some_and(|matcher| matcher.matches(port)))
        .collect();
    let specific = |entry: &DeviceEntry| {
        entry
            .matcher()
            .is_some_and(DeviceMatch::names_a_serial_number)
    };
    found.sort_by(|a, b| {
        specific(b)
            .cmp(&specific(a))
            .then_with(|| a.file_name.cmp(&b.file_name))
    });
    found
}

/// Returns the valid files that match a UDP port by number, by file name.
pub(crate) fn udp_devices(entries: &[DeviceEntry]) -> Vec<(&DeviceEntry, u16)> {
    let mut found: Vec<(&DeviceEntry, u16)> = entries
        .iter()
        .filter_map(|entry| match entry.matcher()? {
            DeviceMatch::Udp { port, .. } => Some((entry, *port)),
            _ => None,
        })
        .collect();
    found.sort_by(|a, b| a.0.file_name.cmp(&b.0.file_name));
    found
}

/// Returns the valid files that match a device listening on a TCP port, with
/// its address, by file name.
pub(crate) fn tcp_devices(entries: &[DeviceEntry]) -> Vec<(&DeviceEntry, &TcpConfig)> {
    let mut found: Vec<(&DeviceEntry, &TcpConfig)> = entries
        .iter()
        .filter_map(|entry| match entry.matcher()? {
            DeviceMatch::Tcp(address) => Some((entry, address)),
            _ => None,
        })
        .collect();
    found.sort_by(|a, b| a.0.file_name.cmp(&b.0.file_name));
    found
}

/// Has the device files of the folder read into `list`, on a worker.
pub(crate) fn ask_for_devices(list: &mut Asked<DeviceEntry>, context: &egui::Context) {
    if cfg!(test) {
        // A test never reads the user's folder: the answer is an empty one,
        // and a test that wants files sets them (`Asked::set`).
        list.ask("octant-list-devices", context, || Ok(Vec::new()));
        return;
    }
    list.ask("octant-list-devices", context, || {
        let (folder, _) = devices_folder()?;
        list_folder(&folder)
    });
}

#[cfg(test)]
mod tests;
