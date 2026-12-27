//! # Settings: Memory
//!
//! The memory of the machine, and the most of it live sources may be given.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/settings/memory.rs` | Persistence | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`ceiling_mib`] | fn | the most the live budget may be on this machine: 75 % of its memory, or [`FIXED_CEILING_MIB`] when that is not known |
//! | [`ceiling_from`] | fn | the same for a machine with the memory given |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::state::live`] (the budget's limits); `/proc/meminfo` on Linux |
//! | Used by | [`crate::app`], [`super::store`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::state::live::{FIXED_CEILING_MIB, MIN_LIVE_MIB};

/// One MiB, in bytes.
const MIB: u64 = 1 << 20;

/// Returns the bytes of memory the machine has, where Octant can read them
/// without a system call of its own: `MemTotal` of `/proc/meminfo` on Linux,
/// and `None` elsewhere.
fn physical_memory() -> Option<u64> {
    if cfg!(target_os = "linux") {
        meminfo_total(&std::fs::read_to_string("/proc/meminfo").ok()?)
    } else {
        None
    }
}

/// Returns `MemTotal` of the text of `/proc/meminfo` in bytes.
fn meminfo_total(text: &str) -> Option<u64> {
    let line = text.lines().find(|line| line.starts_with("MemTotal:"))?;
    let mut fields = line.split_whitespace().skip(1);
    let amount: u64 = fields.next()?.parse().ok()?;
    let unit = match fields.next() {
        Some("kB") | None => 1024,
        Some("MB") => MIB,
        Some(_) => return None,
    };
    amount.checked_mul(unit)
}

/// Returns the most the live budget may be on this machine, in MiB.
pub(crate) fn ceiling_mib() -> u64 {
    ceiling_from(physical_memory())
}

/// Returns the live budget's ceiling for a machine with `memory` bytes: 75 %
/// of it, but at least [`MIN_LIVE_MIB`], or [`FIXED_CEILING_MIB`] when the
/// memory is not known.
pub(crate) fn ceiling_from(memory: Option<u64>) -> u64 {
    memory.map_or(FIXED_CEILING_MIB, |bytes| {
        ((bytes / 4) * 3 / MIB).max(MIN_LIVE_MIB)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ceiling_is_three_quarters_of_the_memory_or_four_gibibytes() {
        let text = "MemTotal:       16384000 kB\nMemFree:  1 kB\n";
        let bytes = meminfo_total(text).unwrap();
        assert_eq!(bytes, 16_384_000 * 1024);
        assert_eq!(ceiling_from(Some(bytes)), 12_000);
        assert_eq!(
            ceiling_from(Some(64 * MIB)),
            MIN_LIVE_MIB,
            "never below the floor"
        );
        assert_eq!(ceiling_from(None), 4096);
        assert_eq!(meminfo_total("MemFree: 1 kB\n"), None);
        assert_eq!(meminfo_total("MemTotal: lots kB\n"), None);
        assert_eq!(meminfo_total("MemTotal: 5 pages\n"), None);
        if cfg!(target_os = "linux") {
            assert!(physical_memory().is_some_and(|bytes| bytes > 0));
        } else {
            assert_eq!(physical_memory(), None);
            assert_eq!(ceiling_mib(), FIXED_CEILING_MIB);
        }
    }
}
