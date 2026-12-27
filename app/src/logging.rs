//! # Logging
//!
//! Structured logging with `tracing`, off unless `OCTANT_LOG` is set. Its value
//! is a filter written like `RUST_LOG` (`info`, `octant=debug`); events go to
//! standard error. With the variable unset the app logs nothing, so a normal
//! run costs one environment lookup.
//!
//! The libraries under the app (eframe, winit, wgpu) log with the `log` crate;
//! while `OCTANT_LOG` is set, their records are passed on as events of the
//! target [`DEPENDENCY_TARGET`] (`deps`), the library's own target in the
//! field `dep`, so the same filter selects them: `OCTANT_LOG=deps=trace` shows
//! when the window system schedules and delivers each window's frames.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/logging.rs` | Entry | Arturo de los Rios | 2026-11-19 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`init`] | fn | installs the subscriber when `OCTANT_LOG` holds a filter |
//! | [`ENVIRONMENT_VARIABLE`] | const | `OCTANT_LOG` |
//! | [`filter_from`] | fn | a filter text → the filter, or why it is not one |
//! | [`DEPENDENCY_TARGET`] | const | `deps`, the target of the libraries' `log` records |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `tracing-subscriber`, `log` |
//! | Used by | [`crate::run`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use tracing_subscriber::EnvFilter;

/// The environment variable that turns logging on and filters it.
pub(crate) const ENVIRONMENT_VARIABLE: &str = "OCTANT_LOG";

/// Parses `text` as a log filter.
///
/// # Errors
///
/// Returns the parser's message when `text` is not a filter.
pub(crate) fn filter_from(text: &str) -> Result<EnvFilter, String> {
    EnvFilter::try_new(text).map_err(|error| error.to_string())
}

/// Installs the subscriber that writes events to standard error, when
/// [`ENVIRONMENT_VARIABLE`] holds a filter. An invalid filter is reported on
/// standard error and logging stays off; a second call does nothing.
pub(crate) fn init() {
    let Ok(text) = std::env::var(ENVIRONMENT_VARIABLE) else {
        return;
    };
    match filter_from(&text) {
        Ok(filter) => {
            // `try_init` fails only when a subscriber is already installed.
            if tracing_subscriber::fmt()
                .with_env_filter(filter)
                .with_writer(std::io::stderr)
                .try_init()
                .is_ok()
                && log::set_logger(&DEPENDENCIES).is_ok()
            {
                // Every record reaches the filter, which decides.
                log::set_max_level(log::LevelFilter::Trace);
            }
        }
        Err(error) => eprintln!("octant: {ENVIRONMENT_VARIABLE} ignored: {error}"),
    }
}

/// The target of the events made from the libraries' `log` records.
pub(crate) const DEPENDENCY_TARGET: &str = "deps";

/// Passes the libraries' `log` records on as `tracing` events.
struct Dependencies;

/// The one [`Dependencies`] logger.
static DEPENDENCIES: Dependencies = Dependencies;

impl log::Log for Dependencies {
    fn enabled(&self, _metadata: &log::Metadata<'_>) -> bool {
        true
    }

    fn log(&self, record: &log::Record<'_>) {
        let dep = record.target();
        let message = record.args();
        match record.level() {
            log::Level::Error => tracing::error!(target: DEPENDENCY_TARGET, dep, "{message}"),
            log::Level::Warn => tracing::warn!(target: DEPENDENCY_TARGET, dep, "{message}"),
            log::Level::Info => tracing::info!(target: DEPENDENCY_TARGET, dep, "{message}"),
            log::Level::Debug => tracing::debug!(target: DEPENDENCY_TARGET, dep, "{message}"),
            log::Level::Trace => tracing::trace!(target: DEPENDENCY_TARGET, dep, "{message}"),
        }
    }

    fn flush(&self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_and_a_target_are_filters() {
        assert!(filter_from("info").is_ok());
        assert!(filter_from("octant=debug,warn").is_ok());
    }

    #[test]
    fn the_libraries_records_are_selected_by_the_deps_target() {
        use log::Log as _;
        let written = std::sync::Arc::new(std::sync::Mutex::new(Vec::<u8>::new()));
        let sink = std::sync::Arc::clone(&written);
        let subscriber = tracing_subscriber::fmt()
            .with_env_filter(filter_from("deps=trace").unwrap())
            .with_writer(move || Sink(std::sync::Arc::clone(&sink)))
            .finish();
        tracing::subscriber::with_default(subscriber, || {
            DEPENDENCIES.log(
                &log::Record::builder()
                    .target("eframe::native::run")
                    .level(log::Level::Trace)
                    .args(format_args!("request_redraw for the window"))
                    .build(),
            );
        });
        let text = String::from_utf8(written.lock().unwrap().clone()).unwrap();
        assert!(text.contains("deps"), "{text}");
        assert!(text.contains("dep=\"eframe::native::run\""), "{text}");
        assert!(text.contains("request_redraw for the window"), "{text}");
        // A filter that leaves `deps` out drops them.
        let written = std::sync::Arc::new(std::sync::Mutex::new(Vec::<u8>::new()));
        let sink = std::sync::Arc::clone(&written);
        let subscriber = tracing_subscriber::fmt()
            .with_env_filter(filter_from("octant=trace").unwrap())
            .with_writer(move || Sink(std::sync::Arc::clone(&sink)))
            .finish();
        tracing::subscriber::with_default(subscriber, || {
            DEPENDENCIES.log(
                &log::Record::builder()
                    .target("winit")
                    .level(log::Level::Error)
                    .args(format_args!("left out"))
                    .build(),
            );
        });
        assert!(written.lock().unwrap().is_empty());
    }

    /// Collects what a subscriber writes.
    struct Sink(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

    impl std::io::Write for Sink {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn text_that_is_not_a_filter_is_refused_with_a_reason() {
        let error = filter_from("octant=loud").unwrap_err();
        assert!(!error.is_empty());
    }
}
