//! # Settings
//!
//! What Octant remembers between launches: the theme, the welcome page's
//! picture, the memory live sources share, the window's rectangle, the last
//! folder of each kind of dialog and the files opened last. They live in
//! `settings.toml` in the user's configuration folder, never in a workspace
//! file. The values are here; its parts find the file, read it and write it.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/settings.rs` | Persistence | Arturo de los Rios | 2026-12-14 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Settings`], [`WindowSettings`], [`WindowRect`], [`Folders`], [`FolderKind`] | structs, enum | the remembered values; [`Settings::default`] is what no file means: dark, [`DEFAULT_LIVE_MIB`], maximized, the system's folders |
//! | [`window_fits`] | fn | whether a saved window rectangle is on the monitor: at least 100 by 100 points of it |
//!
//! | Part | What it does |
//! |---|---|
//! | [`place`] | where the file is on each system: [`default_path`], [`place::FILE_NAME`] |
//! | [`memory`] | the most the live budget may be on this machine: [`ceiling_mib`] |
//! | [`read`] | what a text is: good, newer or damaged |
//! | [`write`](mod@write) | the keys that changed, put into the file's own table |
//! | [`store`] | the file of one window: [`Store`], and each [`Note`] for the user |
//!
//! ## The file
//!
//! ```toml
//! format_version = 1
//! theme = "dark"                    # "dark" | "light"
//! welcome_picture = "strands"       # "strands" | "turn" | "burn" | "liftoff" | "ascent"
//! live_memory_mib = 1024            # 256 up to the ceiling
//! recent = ['C:\data\run.csv']      # the files opened last, the newest first
//!
//! [window]                          # the normal (not maximized) rectangle, in points
//! x = 120.0
//! y = 80.0
//! width = 1600.0
//! height = 900.0
//! maximized = true
//!
//! [folders]                         # the last folder used, per kind; each optional
//! open = 'C:\Users\me\Documents\Octant\Recordings'
//! workspace = '…'
//! export = '…'
//! terminal = '…'
//! picture = '…'
//! template = '…'
//! ```
//!
//! Every key is optional; a missing one is its default.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::state`] ([`ColorScheme`], [`WelcomePicture`], [`RecentFiles`], [`DEFAULT_LIVE_MIB`]) |
//! | Used by | [`crate::app`] (reads it before the window opens and writes it as values change), [`crate::files`] (the folders of its dialogs), the Settings dialog (the ceiling) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

pub(crate) mod memory;
pub(crate) mod place;
pub(crate) mod read;
pub(crate) mod store;
pub(crate) mod write;

pub(crate) use memory::ceiling_mib;
pub(crate) use place::default_path;
#[cfg(test)]
pub(crate) use place::FILE_NAME;
pub(crate) use store::{Note, Store};

use crate::state::live::DEFAULT_LIVE_MIB;
use crate::state::{ColorScheme, RecentFiles, WelcomePicture};
use std::path::{Path, PathBuf};

/// How much of the window must be on the monitor, in points, each way.
const MIN_VISIBLE: f64 = 100.0;

/// Everything that is remembered.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Settings {
    /// The color scheme.
    pub(crate) theme: ColorScheme,
    /// The picture behind the welcome page.
    pub(crate) welcome_picture: WelcomePicture,
    /// The memory live sources share, in MiB.
    pub(crate) live_memory_mib: u64,
    /// The window.
    pub(crate) window: WindowSettings,
    /// The dialogs' folders.
    pub(crate) folders: Folders,
    /// The recordings and workspaces opened last.
    pub(crate) recent: RecentFiles,
}

impl Default for Settings {
    /// What no file means.
    fn default() -> Self {
        Self {
            theme: ColorScheme::Dark,
            welcome_picture: WelcomePicture::default(),
            live_memory_mib: DEFAULT_LIVE_MIB,
            window: WindowSettings::default(),
            folders: Folders::default(),
            recent: RecentFiles::default(),
        }
    }
}

/// What is remembered of the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct WindowSettings {
    /// The normal rectangle, when one was saved.
    pub(crate) rect: Option<WindowRect>,
    /// Whether the window was maximized.
    pub(crate) maximized: bool,
}

impl Default for WindowSettings {
    /// No rectangle, maximized: how the window always opened before.
    fn default() -> Self {
        Self {
            rect: None,
            maximized: true,
        }
    }
}

/// A window's normal (not maximized) rectangle, in points: where its outer
/// frame is, and the size of what it holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct WindowRect {
    /// The left edge.
    pub(crate) x: f64,
    /// The top edge.
    pub(crate) y: f64,
    /// The inner width.
    pub(crate) width: f64,
    /// The inner height.
    pub(crate) height: f64,
}

/// Returns whether a window at `rect` (its outer rectangle, in points) has at
/// least 100 by 100 points on a monitor of `monitor` points whose corner is
/// the origin; a monitor that is not known fits anything.
pub(crate) fn window_fits(rect: WindowRect, monitor: Option<(f64, f64)>) -> bool {
    let Some((width, height)) = monitor else {
        return true;
    };
    let across = (rect.x + rect.width).min(width) - rect.x.max(0.0);
    let down = (rect.y + rect.height).min(height) - rect.y.max(0.0);
    across >= MIN_VISIBLE && down >= MIN_VISIBLE
}

/// The kinds of dialog that remember a folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FolderKind {
    /// Open a recording or a workspace.
    Open,
    /// Save the workspace.
    Workspace,
    /// Export a source to CSV.
    Export,
    /// Save the terminal's lines.
    Terminal,
    /// Export a plot as a picture.
    Picture,
    /// Save a view as a template, or use one.
    Template,
}

impl FolderKind {
    /// Every kind, in the order of the file.
    pub(crate) const ALL: [Self; 6] = [
        Self::Open,
        Self::Workspace,
        Self::Export,
        Self::Terminal,
        Self::Picture,
        Self::Template,
    ];

    /// The key of the kind in `[folders]`.
    fn key(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Workspace => "workspace",
            Self::Export => "export",
            Self::Terminal => "terminal",
            Self::Picture => "picture",
            Self::Template => "template",
        }
    }
}

/// The last folder used by each kind of dialog.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Folders {
    /// Where the Open dialog starts.
    pub(crate) open: Option<PathBuf>,
    /// Where the workspace's Save dialog starts.
    pub(crate) workspace: Option<PathBuf>,
    /// Where the CSV export's Save dialog starts.
    pub(crate) export: Option<PathBuf>,
    /// Where the terminal's Save dialog starts.
    pub(crate) terminal: Option<PathBuf>,
    /// Where a picture's Save dialog starts.
    pub(crate) picture: Option<PathBuf>,
    /// Where the dialogs of templates start.
    pub(crate) template: Option<PathBuf>,
}

impl Folders {
    /// Returns the folder of `kind`.
    pub(crate) fn get(&self, kind: FolderKind) -> Option<&Path> {
        match kind {
            FolderKind::Open => &self.open,
            FolderKind::Workspace => &self.workspace,
            FolderKind::Export => &self.export,
            FolderKind::Terminal => &self.terminal,
            FolderKind::Picture => &self.picture,
            FolderKind::Template => &self.template,
        }
        .as_deref()
    }

    /// Remembers `folder` for `kind`.
    pub(crate) fn set(&mut self, kind: FolderKind, folder: Option<PathBuf>) {
        match kind {
            FolderKind::Open => self.open = folder,
            FolderKind::Workspace => self.workspace = folder,
            FolderKind::Export => self.export = folder,
            FolderKind::Terminal => self.terminal = folder,
            FolderKind::Picture => self.picture = folder,
            FolderKind::Template => self.template = folder,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_is_on_the_monitor_when_a_hundred_points_of_it_are() {
        let rect = |x, y| WindowRect {
            x,
            y,
            width: 800.0,
            height: 600.0,
        };
        let monitor = Some((1920.0, 1080.0));
        assert!(window_fits(rect(100.0, 100.0), monitor));
        assert!(window_fits(rect(-700.0, 0.0), monitor), "100 points show");
        assert!(!window_fits(rect(-701.0, 0.0), monitor));
        assert!(window_fits(rect(1820.0, 0.0), monitor));
        assert!(!window_fits(rect(1821.0, 0.0), monitor));
        assert!(!window_fits(rect(0.0, 1000.0), monitor), "80 points down");
        assert!(!window_fits(rect(5000.0, 5000.0), monitor));
        assert!(
            window_fits(rect(5000.0, 5000.0), None),
            "no monitor: no check"
        );
    }
}
