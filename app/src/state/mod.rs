//! # Application State
//!
//! The application state, free of egui: what the user has chosen, and the
//! only code allowed to change it. This file declares the state modules and
//! re-exports their types.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/mod.rs` | State | Arturo de los Rios | 2026-10-30 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`AppState`] | re-export | everything the user has chosen and opened, and its three doors |
//! | [`Source`] | re-export | one opened recording |
//! | [`Run`], [`RunSave`] | re-exports | a source as a run, and a run file the state wants written |
//! | [`LoadEvent`], [`LoadId`], [`LoadError`], [`Opening`], [`Notice`], [`NoticeLevel`] | re-exports | what happens while files open |
//! | [`LiveEvent`], [`LiveId`], [`LiveInfo`], [`LiveKind`], [`LiveReply`], [`LinkState`], [`LinkHealth`], [`Follow`] | re-exports | what happens on a live connection, how its link is doing, and whether the window follows it |
//! | [`Intent`] | re-export | every state change a region can request |
//! | [`Layout`], [`Place`], [`SplitAxis`] | re-exports | where the views sit: a tree of splits and tab groups |
//! | [`ColorScheme`] | re-export | dark or light |
//! | [`WelcomePicture`] | re-export | the picture behind the welcome page |
//! | [`Cursors`], [`CursorId`] | re-exports | the two measurement cursors, shared by every view |
//! | [`ChannelDisplay`], [`LineWidth`] | re-exports | a numeric channel's trace color index and line width |
//! | [`Views`], [`ViewId`], [`ViewKind`] | re-exports | the views, which one is active, and what each shows; [`views`] also has [`views::View`] and [`views::PlotView`] |
//! | [`align`], [`app_state`], [`color_scheme`], [`cursors`], [`difference`], [`display`], [`flights`], [`intent`], [`layout`], [`live`], [`loading`], [`recent`], [`run`], [`source`], [`views`], [`welcome_picture`] | modules | see the table below |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `octant_origin` (channels, the CSV import's result); no egui |
//! | Used by | [`crate::app`] (owns and updates state), [`crate::ui`] (reads state, emits intents), the GUI tests in `app/src/tests/` |
//!
//! ## Unidirectional data flow
//!
//! Regions never mutate [`AppState`]. Each frame they read it, and describe
//! what the user asked for: [`Intent`]s for state changes, commands (such as
//! "open these files") for the app to carry out. After the frame, the
//! application hands every intent to [`AppState::apply`]. Loads run on
//! worker threads and report back as [`LoadEvent`]s, which the application
//! hands to [`AppState::receive`]; live connections report as [`LiveEvent`]s,
//! which it hands to [`AppState::receive_live`]. Those three are the only
//! doors into the state, so all behavior stays in one place and testable
//! without a window.
//!
//! ```mermaid
//! sequenceDiagram
//!     autonumber
//!     participant App as OctantApp
//!     participant UI as ui::regions
//!     participant State as AppState
//!     participant Files as files (worker threads)
//!     App->>UI: render(&AppState, &mut Requests)
//!     Note over UI: reads state, never writes it
//!     UI-->>App: intents and commands
//!     loop every intent, in order
//!         App->>State: apply(intent)
//!     end
//!     App->>Files: run commands (open these files)
//!     Files-->>App: load events, as loads start and finish
//!     App->>State: receive(event)
//!     App->>App: request repaint if anything changed
//! ```
//!
//! ## Modules
//!
//! | Module | Owns |
//! |---|---|
//! | [`color_scheme`] | [`ColorScheme`]: show the workbench dark or light |
//! | [`welcome_picture`] | [`WelcomePicture`]: the picture behind the welcome page |
//! | [`cursors`] | [`Cursors`]: measurement cursors A and B on the shared time axis |
//! | [`difference`] | [`difference::Difference`]: a channel of the derived source, `a − b`, its state and the job that computes it |
//! | [`display`] | [`ChannelDisplay`]: a numeric channel's trace color |
//! | [`limits`] | [`limits::LimitSet`]: a channel's warning and alarm limits and range, the one level check, and the editor's text |
//! | [`grouping`] | [`grouping::plan`]: where the channels of a new file go, one plot per unit |
//! | [`views`] | [`Views`], [`views::View`], [`ViewKind`]: the views and which one is active |
//! | [`intent`] | [`Intent`]: every state change a region can request |
//! | [`layout`] | [`Layout`]: the tree of splits and tab groups over the views |
//! | [`source`] | [`Source`]: one opened recording or live connection |
//! | [`live`] | [`LiveEvent`]: a live connection's data as plain values, the third door |
//! | [`loading`] | [`LoadEvent`], [`Opening`], [`Notice`]: loads starting, finishing or refused, and messages |
//! | [`recent`] | [`RecentFiles`]: the files opened last, for the welcome page |
//! | [`app_state`] | [`AppState`] and its three doors, `apply`, `receive` and `receive_live` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

pub(crate) mod alerts;
pub(crate) mod align;
pub(crate) mod app_state;
pub(crate) mod color_scheme;
pub(crate) mod cursors;
pub(crate) mod difference;
pub(crate) mod display;
pub(crate) mod flights;
pub(crate) mod grouping;
pub(crate) mod intent;
pub(crate) mod layout;
pub(crate) mod limits;
pub(crate) mod live;
pub(crate) mod loading;
pub(crate) mod names;
pub(crate) mod positions;
pub(crate) mod recent;
pub(crate) mod run;
pub(crate) mod source;
pub(crate) mod state_levels;
pub(crate) mod terminal;
pub(crate) mod views;
pub(crate) mod welcome_picture;

pub(crate) use app_state::{AppState, MarkPlan, MARK_NEEDS_CURSOR, SPEEDS};
pub(crate) use color_scheme::ColorScheme;
pub(crate) use cursors::{CursorId, Cursors};
pub(crate) use display::{ChannelDisplay, LineWidth, Rgb};
pub(crate) use intent::Intent;
pub(crate) use layout::{Dock, Layout, Place, SplitAxis};
pub(crate) use live::{
    Follow, LinkHealth, LinkState, LiveEvent, LiveId, LiveInfo, LiveKind, LiveReply, Pending,
    RecordingInfo, FOLLOW_LENGTHS,
};
pub(crate) use loading::{
    ExportStatus, LoadError, LoadEvent, LoadId, Notice, NoticeLevel, Opening, PendingWorkspace,
    INFO_NOTICE_TIME,
};
pub(crate) use recent::RecentFiles;
pub(crate) use run::{Run, RunSave};
pub(crate) use source::{RecordingFacts, RunFile, Source};
pub(crate) use terminal::{format_hex, parse_hex, LineEnding, Terminal, HISTORY};
pub(crate) use views::{View, ViewId, ViewKind, Views};
pub(crate) use welcome_picture::WelcomePicture;
