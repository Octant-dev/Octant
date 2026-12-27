//! # Notices Tests
//!
//! Notices dismissed, capped, closing by themselves, and held open by the
//! pointer.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/notices/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | the tests | `#[test]` fns | named for what they show, each traced by an LLR in `requirements/` |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super`]; [`super::super::testing`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::state::{Intent, LoadError, LoadEvent};

#[test]
fn notices_are_dismissed_by_id_and_capped() {
    let mut state = AppState::default();
    for _ in 0..(MAX_NOTICES + 2) {
        state.receive(LoadEvent::Refused {
            file: "x.bin".to_owned(),
            reason: LoadError::Unsupported,
        });
    }
    assert_eq!(state.notices().len(), MAX_NOTICES);
    assert_eq!(state.notices()[0].id, 2, "the oldest went first");
    state.apply(Intent::DismissNotice(3));
    assert!(state.notices().iter().all(|notice| notice.id != 3));
    assert_eq!(state.notices().len(), MAX_NOTICES - 1);
}

#[test]
fn an_info_notice_closes_itself_after_six_seconds_and_an_error_does_not() {
    use std::time::{Duration, Instant};
    let mut state = AppState::default();
    state.notify(NoticeLevel::Info, "Exported a.csv.".to_owned());
    state.notify(NoticeLevel::Error, "It failed.".to_owned());
    state.notify(
        NoticeLevel::Warning,
        "It happened with a problem.".to_owned(),
    );
    let begun = Instant::now();
    let due = state.expire_notices(begun);
    assert_eq!(
        due,
        Some(crate::state::INFO_NOTICE_TIME),
        "a frame is asked for when it is due"
    );
    assert_eq!(state.notices().len(), 3);
    let due = state.expire_notices(begun + Duration::from_millis(5_900));
    assert_eq!(due, Some(Duration::from_millis(100)));
    assert_eq!(state.notices().len(), 3, "still there at 5.9 s");
    assert_eq!(
        state.expire_notices(begun + crate::state::INFO_NOTICE_TIME),
        None
    );
    let levels: Vec<NoticeLevel> = state.notices().iter().map(|n| n.level).collect();
    assert_eq!(
        levels,
        [NoticeLevel::Error, NoticeLevel::Warning],
        "only the Info went"
    );
    // Hours later the others are still there: only the user dismisses them.
    assert_eq!(
        state.expire_notices(begun + Duration::from_secs(36_000)),
        None
    );
    assert_eq!(state.notices().len(), 2);
}

#[test]
fn the_pointer_over_an_info_notice_holds_it_open_and_it_can_be_dismissed() {
    use std::time::{Duration, Instant};
    let mut state = AppState::default();
    state.notify(NoticeLevel::Info, "Saved the terminal.".to_owned());
    let id = state.notices()[0].id;
    let begun = Instant::now();
    let _ = state.expire_notices(begun);
    // The pointer is over it at 5 s: the time starts again.
    state.apply(Intent::HoldNotice(id));
    let _ = state.expire_notices(begun + Duration::from_secs(5));
    let _ = state.expire_notices(begun + Duration::from_secs(10));
    assert_eq!(state.notices().len(), 1, "5 s after the hold, still open");
    let _ = state.expire_notices(begun + Duration::from_secs(11));
    assert!(state.notices().is_empty(), "6 s after the hold, closed");
    // And a notice can be dismissed at any time.
    state.notify(NoticeLevel::Info, "Another.".to_owned());
    let id = state.notices()[0].id;
    state.apply(Intent::DismissNotice(id));
    assert!(state.notices().is_empty());
    assert_eq!(state.expire_notices(begun + Duration::from_secs(20)), None);
}
