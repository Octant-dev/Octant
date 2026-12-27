//! # Crash Report
//!
//! What a panic says, kept in a file. A release build on Windows has no
//! console, so what a panic writes to standard error is seen by nobody: the
//! window closes, or a worker gives up, and there is nothing to find out why
//! with.
//!
//! Every panic of every thread is written, one that a worker's caller goes on
//! from too: the first of several is often the cause of the last. The file is
//! `crash.txt` beside `settings.toml`; it stays on this computer.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/crash.rs` | Entry | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`watch`] | fn | from now on, every panic is also written to the crash report |
//! | [`FILE_NAME`] | const | `crash.txt` |
//!
//! ## Design
//!
//! The report is appended, so that the panics of one run stay together, and the
//! file starts anew once it is [`LARGEST`]. Nothing here may panic: a failure to
//! write is left out, as standard error was told already.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `std::panic`, `std::backtrace`; [`crate::settings::default_path`], [`crate::recordings::utc_text`] |
//! | Used by | [`crate::run`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::recordings::utc_text;
use crate::settings::default_path;
use std::backtrace::Backtrace;
use std::io::Write as _;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// The file's name, in the folder of the settings.
pub(crate) const FILE_NAME: &str = "crash.txt";

/// The size in bytes from which the file starts anew.
const LARGEST: u64 = 256 * 1024;

/// Writes every panic from now on to the crash report, after the hook that is
/// there has told standard error. Does nothing where there is no folder for the
/// settings.
pub(crate) fn watch() {
    let Some(path) = default_path().map(|settings| settings.with_file_name(FILE_NAME)) else {
        return;
    };
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        before(panic);
        let thread = std::thread::current();
        let report = report(
            &panic.to_string(),
            thread.name().unwrap_or("without a name"),
            &Backtrace::force_capture().to_string(),
        );
        let _ = keep(&path, &report);
    }));
}

/// Returns what is written of a panic: when, in which version and thread, what
/// it said and where it came from.
fn report(panic: &str, thread: &str, calls: &str) -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let nanos = now.map_or(0, |time| i64::try_from(time.as_nanos()).unwrap_or(i64::MAX));
    format!(
        "{when} UTC, Octant {version} on {system} {machine}, thread {thread}\n{panic}\n{calls}\n\n",
        when = utc_text(nanos),
        version = env!("CARGO_PKG_VERSION"),
        system = std::env::consts::OS,
        machine = std::env::consts::ARCH,
        calls = calls.trim_end(),
    )
}

/// Adds `report` to the file at `path`, or starts it anew when it is
/// [`LARGEST`]; makes its folder when there is none.
fn keep(path: &Path, report: &str) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let full = std::fs::metadata(path).is_ok_and(|file| file.len() >= LARGEST);
    let mut options = std::fs::OpenOptions::new();
    let options = options.create(true).write(true);
    let options = if full {
        options.truncate(true)
    } else {
        options.append(true)
    };
    options.open(path)?.write_all(report.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::place::{config_folder_in, Platform};
    use crate::tests::Folder;

    /// Says to [`a_thread_panics_in_another_process`] that it is that process.
    const CHILD: &str = "OCTANT_TEST_CRASH";

    #[test]
    fn a_panic_of_any_thread_is_written_beside_the_settings() {
        // In a process of its own: a hook is the whole process's, and the tests
        // beside this one panic too.
        let folder = Folder::new("crash");
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "--ignored", "--nocapture"])
            .arg("crash::tests::a_thread_panics_in_another_process")
            .env(CHILD, "1")
            .envs(["APPDATA", "HOME", "XDG_CONFIG_HOME"].map(|name| (name, &folder.0)))
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&output.stderr);
        assert!(said.contains("the tank is empty"), "standard error: {said}");
        let place = config_folder_in(Platform::current(), &|_| Some(folder.0.clone().into()));
        let text = std::fs::read_to_string(place.unwrap().join(FILE_NAME)).unwrap();
        assert_eq!(text.matches("the tank is empty").count(), 1, "{text}");
        assert!(text.contains("thread octant-pump"), "{text}");
        assert!(text.contains("crash.rs"), "where it was: {text}");
        assert!(text.contains(env!("CARGO_PKG_VERSION")), "{text}");
    }

    #[test]
    #[ignore = "run by a_panic_of_any_thread_is_written_beside_the_settings, in a process of its own"]
    fn a_thread_panics_in_another_process() {
        if std::env::var_os(CHILD).is_none() {
            return;
        }
        watch();
        let pump = std::thread::Builder::new().name("octant-pump".to_owned());
        let pump = pump.spawn(|| panic!("the tank is empty")).unwrap();
        assert!(pump.join().is_err());
    }

    #[test]
    fn reports_are_added_until_the_file_is_large() {
        let folder = Folder::new("crashes");
        let path = folder.0.join("not there yet").join(FILE_NAME);
        keep(&path, "one\n").unwrap();
        keep(&path, "two\n").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "one\ntwo\n");
        let large = "x".repeat(usize::try_from(LARGEST).unwrap());
        std::fs::write(&path, large).unwrap();
        keep(&path, "three\n").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "three\n");
    }
}
