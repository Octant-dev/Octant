//! # Threads
//!
//! Does the parts of a work side by side.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `scene/src/threads.rs` | Scene | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `each` | fn | works on every item of a list on a thread of its own |
//! | `joined` | fn | waits for a thread and returns what it made |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use std::thread::ScopedJoinHandle;

/// Waits for `thread` and returns what it made; a panic there goes on here.
pub(crate) fn joined<T>(thread: ScopedJoinHandle<'_, T>) -> T {
    thread
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

/// Returns `work` of each of `items`, in their order, each on its own thread:
/// for a few long works, not for many short ones.
pub(crate) fn each<I: Send, T: Send, const N: usize>(
    items: [I; N],
    work: impl Fn(I) -> T + Sync,
) -> [T; N] {
    let work = &work;
    std::thread::scope(|on| {
        items
            .map(|item| on.spawn(move || work(item)))
            .map(|thread| joined(thread))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_made_side_by_side_keeps_its_order() {
        assert_eq!(each([3, 1, 2], |n| n * n), [9, 1, 4]);
    }

    #[test]
    #[should_panic(expected = "three")]
    fn a_panic_on_a_thread_goes_on_here() {
        each([1, 2, 3], |n| assert!(n < 3, "three"));
    }
}
