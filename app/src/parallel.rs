//! # Parallel Map
//!
//! Runs one function over many items on the machine's cores and waits for all
//! of them: for work inside a frame that is too long for the interface thread
//! alone, such as choosing the points of every trace.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/parallel.rs` | Shared helpers | Arturo de los Rios | 2026-12-22 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`map`] | fn | the results of a function over a slice, in the slice's order, worked out on several threads |
//!
//! ## Design
//!
//! The threads live for one call ([`std::thread::scope`]), so they may borrow
//! what the caller holds and none is left behind. Starting them costs some
//! tens of microseconds each, so a caller uses [`map`] only for work of a
//! millisecond or more. The caller's own thread works too, so a thread that
//! cannot be started costs time and nothing else.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `std::thread`, `std::sync::atomic` |
//! | Used by | [`crate::state::align`] (the points of a plot's traces) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use std::sync::atomic::{AtomicUsize, Ordering};

/// The most threads one call uses, the caller's included.
const MAX_WORKERS: usize = 8;

/// Returns `work` of each of `items`, in their order, worked out on up to
/// [`MAX_WORKERS`] threads. Each thread takes the next item when it is done
/// with one, so items of unequal cost spread evenly. A panic in `work` is
/// the caller's.
pub(crate) fn map<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let workers = std::thread::available_parallelism()
        .map_or(1, std::num::NonZero::get)
        .min(MAX_WORKERS)
        .min(items.len());
    let next = AtomicUsize::new(0);
    let take = || {
        let mut done = Vec::new();
        loop {
            let index = next.fetch_add(1, Ordering::Relaxed);
            let Some(item) = items.get(index) else {
                return done;
            };
            done.push((index, work(item)));
        }
    };
    let mut results = std::thread::scope(|scope| {
        let threads: Vec<_> = (1..workers)
            .filter_map(|_| {
                std::thread::Builder::new()
                    .name("octant-draw".to_owned())
                    .spawn_scoped(scope, take)
                    .ok()
            })
            .collect();
        let mut results = take();
        for thread in threads {
            match thread.join() {
                Ok(done) => results.extend(done),
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
        results
    });
    results.sort_unstable_by_key(|(index, _)| *index);
    results.into_iter().map(|(_, result)| result).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_results_keep_the_order_of_the_items() {
        let items: Vec<u64> = (0..1_000).collect();
        // The first items take longest, so they finish out of order.
        let results = map(&items, |item| {
            if *item < 8 {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            item * 2
        });
        assert_eq!(results, items.iter().map(|n| n * 2).collect::<Vec<_>>());
        assert_eq!(map(&[], |item: &u64| *item), Vec::<u64>::new());
    }

    #[test]
    #[should_panic(expected = "the third item")]
    fn a_panic_in_the_work_reaches_the_caller() {
        let _ = map(&[1, 2, 3, 4], |item| assert!(*item != 3, "the third item"));
    }
}
