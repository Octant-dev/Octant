//! # Memory of a Probe
//!
//! How much memory the process of a probe holds, asked of the system without a
//! dependency.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/timing/memory.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`peak`] | fn | the most held so far, and what is committed, as text |
//! | [`most_held`], [`held`] | fn | the most held so far, and what is held now, in MiB |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | PowerShell on Windows, `/proc/self/status` elsewhere |
//! | Used by | the probes beside this file |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use std::process::Command;

/// `"peak 123 MiB, commit 456 MiB"`, or `"peak unknown"`.
pub(super) fn peak() -> String {
    let Some(peak) = most_held() else {
        return "peak unknown".to_owned();
    };
    let committed = committed().map_or(String::new(), |mib| format!(", commit {mib:.0} MiB"));
    format!("peak {peak:.0} MiB{committed}")
}

/// The most memory this process has held, in MiB, or `None` where the
/// platform gives no way to read it without a dependency.
pub(super) fn most_held() -> Option<f64> {
    read("PeakWorkingSet64", "VmHWM:")
}

/// The memory this process holds now.
pub(super) fn held() -> Option<f64> {
    read("WorkingSet64", "VmRSS:")
}

/// The memory this process has committed (Windows private bytes, Linux
/// `VmData`): what it has reserved, touched or not.
fn committed() -> Option<f64> {
    read("PrivateMemorySize64", "VmData:")
}

/// Reads one memory counter of this process in MiB: the Windows process
/// property `windows_counter`, or the `/proc/self/status` line starting with
/// `linux_key`.
fn read(windows_counter: &str, linux_key: &str) -> Option<f64> {
    let bytes = if cfg!(windows) {
        let script = format!("(Get-Process -Id {}).{windows_counter}", std::process::id());
        let out = Command::new("powershell")
            .args(["-NoProfile", "-Command", &script])
            .output()
            .ok()?;
        let text = String::from_utf8_lossy(&out.stdout);
        text.trim().parse::<f64>().ok()?
    } else {
        let status = std::fs::read_to_string("/proc/self/status").ok()?;
        let line = status.lines().find(|line| line.starts_with(linux_key))?;
        line.split_whitespace().nth(1)?.parse::<f64>().ok()? * 1_024.0
    };
    Some(bytes / 1_048_576.0)
}
