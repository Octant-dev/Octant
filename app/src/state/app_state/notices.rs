//! # Notices
//!
//! The messages the state has for the user: added, kept to the newest few,
//! closed by themselves after a while when they only inform, and gone when what
//! they were about is gone.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/notices.rs` | State | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`AppState::notify`] | fn | a message to the user |
//! | [`AppState::notify_about`], [`AppState::notify_about_connection`] | fn | one about a live source, which goes with it |
//! | [`AppState::expire_notices`] | fn | closes the ones that have been read long enough |
//! | [`AppState::forget_notices_about`] | fn | the notices about a source that is no longer there |
//! | [`MAX_NOTICES`] | const | the most kept |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Notice`], [`NoticeLevel`] |
//! | Used by | the other doors; [`crate::app::OctantApp`], [`crate::files`] and [`crate::live`] (how what they ran ended) |
//!
//! ## What each change does
//!
//! | Change | Effect |
//! |---|---|
//! | `apply(DismissNotice(id))` | the notice `id` goes |
//!
//! At most [`MAX_NOTICES`] notices are kept; the oldest go first.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::AppState;
use crate::state::{LiveId, Notice, NoticeLevel, INFO_NOTICE_TIME};

/// Most notices kept at once; older ones are dropped.
pub(crate) const MAX_NOTICES: usize = 4;

impl AppState {
    /// Adds a notice, dropping the oldest beyond [`MAX_NOTICES`].
    pub(crate) fn notify(&mut self, level: NoticeLevel, text: String) {
        self.push_notice(level, text, None);
    }

    /// Adds a notice about the live connection `id`: it goes with its source,
    /// once there is one.
    pub(crate) fn notify_about_connection(&mut self, level: NoticeLevel, text: String, id: LiveId) {
        match self.live_source_name(id) {
            Some(name) => self.notify_about(level, text, &name),
            None => self.notify(level, text),
        }
    }

    /// Adds a notice about the live source called `name`: it goes with the
    /// source (it is removed, or a workspace is opened), not when the link
    /// is only closed.
    pub(super) fn notify_about(&mut self, level: NoticeLevel, text: String, name: &str) {
        self.push_notice(level, text, Some(name.to_owned()));
    }

    /// Adds a notice, dropping the oldest beyond [`MAX_NOTICES`].
    fn push_notice(&mut self, level: NoticeLevel, text: String, about: Option<String>) {
        self.notices.push(Notice {
            id: self.next_notice,
            level,
            text,
            about,
        });
        self.next_notice += 1;
        let excess = self.notices.len().saturating_sub(MAX_NOTICES);
        self.notices.drain(..excess);
    }

    /// Removes the notices about live sources: those about `name`, or about
    /// any when `name` is `None`; the notices of files and workspaces stay.
    pub(super) fn forget_notices_about(&mut self, name: Option<&str>) {
        self.notices.retain(|notice| match (&notice.about, name) {
            (None, _) => true,
            (Some(_), None) => false,
            (Some(about), Some(name)) => about != name,
        });
        let notices = &self.notices;
        self.notice_seen
            .retain(|(id, _)| notices.iter().any(|notice| notice.id == *id));
    }

    /// Closes the Info notices that have been shown for
    /// [`crate::state::INFO_NOTICE_TIME`] by the frame time `now` (an Error or a Warning
    /// stays until dismissed), and returns how long until the next one is
    /// due, so the caller asks for a frame then and not every frame.
    pub(crate) fn expire_notices(
        &mut self,
        now: std::time::Instant,
    ) -> Option<std::time::Duration> {
        let mut next: Option<std::time::Duration> = None;
        let mut expired = Vec::new();
        for notice in self.notices.iter().filter(|n| n.level == NoticeLevel::Info) {
            let seen =
                if let Some((_, seen)) = self.notice_seen.iter().find(|(id, _)| *id == notice.id) {
                    *seen
                } else {
                    self.notice_seen.push((notice.id, now));
                    now
                };
            let age = now.saturating_duration_since(seen);
            if age >= INFO_NOTICE_TIME {
                expired.push(notice.id);
            } else {
                let left = INFO_NOTICE_TIME.saturating_sub(age);
                next = Some(next.map_or(left, |current| current.min(left)));
            }
        }
        self.notices.retain(|notice| !expired.contains(&notice.id));
        let notices = &self.notices;
        self.notice_seen
            .retain(|(id, _)| notices.iter().any(|notice| notice.id == *id));
        next
    }
}

#[cfg(test)]
mod tests;
