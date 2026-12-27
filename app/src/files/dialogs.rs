//! # File Dialogs
//!
//! The system's Open and Save dialogs. Each kind of dialog starts in the
//! folder of the last path it returned, which the settings remember. The
//! dialogs belong to the window: they stay above it, and the window waits
//! while one is open (the documented exception of D16).
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/files/dialogs.rs` | Entry | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Dialogs`] | struct | asks for files to open, a scene, or where to save |
//! | [`Saved`] | enum | what is saved: it decides the dialog's title, its file types and its folder |
//! | [`Picker`], [`SavePicker`] | types | how a path is chosen: the system's dialog in the app, a function in a test |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `rfd` (the dialogs); [`Folders`], [`FolderKind`] |
//! | Used by | [`super::Files`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::loads::OPEN_EXTENSIONS;
use super::workspaces::WORKSPACE_EXTENSION;
use crate::recordings::templates_folder;
use crate::settings::{FolderKind, Folders};
use std::path::{Path, PathBuf};

/// Chooses files to open, over the window when there is one, starting in the
/// folder given; `None` or an empty list when the user cancels.
type Picker = Box<dyn FnMut(Option<&eframe::Frame>, Option<&Path>) -> Option<Vec<PathBuf>>>;

/// Chooses where to save, given a suggested file name; `None` when the user
/// cancels.
type SavePicker = Box<dyn FnMut(Option<&eframe::Frame>, &str, Option<&Path>) -> Option<PathBuf>>;

/// A name shown in a dialog's list of file types, and the extensions it takes.
type Filter = (&'static str, &'static [&'static str]);

/// What a Save dialog saves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Saved {
    /// The workspace.
    Workspace,
    /// A source as CSV.
    Export,
    /// The terminal's lines.
    Terminal,
    /// A plot as a picture.
    Picture,
    /// A view as a template.
    Template,
}

impl Saved {
    /// Returns the dialog's kind, for the folder it starts in.
    fn folder(self) -> FolderKind {
        match self {
            Self::Workspace => FolderKind::Workspace,
            Self::Export => FolderKind::Export,
            Self::Terminal => FolderKind::Terminal,
            Self::Picture => FolderKind::Picture,
            Self::Template => FolderKind::Template,
        }
    }

    /// Returns the dialog's title and its file types.
    fn words(self) -> (&'static str, &'static [Filter]) {
        match self {
            Self::Workspace => (
                "Save the workspace",
                &[("Octant workspace", &[WORKSPACE_EXTENSION])],
            ),
            Self::Export => ("Export to CSV", &[("CSV", &["csv"])]),
            Self::Terminal => ("Save the terminal", &[("Text", &["txt"])]),
            Self::Picture => (
                "Export the plot as a picture",
                &[("PNG picture", &["png"]), ("SVG drawing", &["svg"])],
            ),
            Self::Template => (
                "Save the view as a template",
                &[("Octant template", &[WORKSPACE_EXTENSION])],
            ),
        }
    }
}

/// How paths are chosen, and where each kind of dialog starts.
pub(super) struct Dialogs {
    /// Chooses files to open.
    open: Picker,
    /// Chooses a scene file.
    scene: Picker,
    /// Chooses the workspace whose layout is used.
    layout: Picker,
    /// Chooses where the workspace goes.
    workspace: SavePicker,
    /// Chooses where an export goes.
    export: SavePicker,
    /// Chooses where the terminal's lines go.
    terminal: SavePicker,
    /// Chooses where a plot's picture goes.
    picture: SavePicker,
    /// Chooses the template to use.
    template: Picker,
    /// Chooses where a template goes.
    template_save: SavePicker,
    /// The last folder each kind of dialog returned a path in.
    folders: Folders,
    /// Where each dialog was asked to start, oldest first.
    #[cfg(test)]
    starts: Vec<(FolderKind, Option<PathBuf>)>,
}

impl Dialogs {
    /// Returns the system's dialogs.
    pub(super) fn system() -> Self {
        Self {
            open: Box::new(|window, start| {
                let filters: &[Filter] = &[
                    ("Recordings", &OPEN_EXTENSIONS),
                    ("Octant workspace", &[WORKSPACE_EXTENSION]),
                    ("3D scene", &["toml"]),
                    ("All files", &["*"]),
                ];
                dialog("Open a recording or a workspace", filters, window, start).pick_files()
            }),
            scene: Box::new(|window, start| {
                dialog("Open a 3D scene", &[("3D scene", &["toml"])], window, start)
                    .pick_file()
                    .map(|file| vec![file])
            }),
            layout: Box::new(|window, start| {
                let filters: &[Filter] = &[("Octant workspace", &[WORKSPACE_EXTENSION])];
                dialog("Use the layout of a workspace", filters, window, start)
                    .pick_file()
                    .map(|file| vec![file])
            }),
            workspace: save_dialog(Saved::Workspace),
            export: save_dialog(Saved::Export),
            terminal: save_dialog(Saved::Terminal),
            picture: save_dialog(Saved::Picture),
            template: Box::new(|window, start| {
                let filters: &[Filter] = &[("Octant template", &[WORKSPACE_EXTENSION])];
                let start = start.map(Path::to_path_buf).or_else(templates_folder);
                dialog("Use a template", filters, window, start.as_deref())
                    .pick_file()
                    .map(|file| vec![file])
            }),
            template_save: Box::new(|window, name, start| {
                let start = start.map(Path::to_path_buf).or_else(templates_folder);
                save_dialog(Saved::Template)(window, name, start.as_deref())
            }),
            folders: Folders::default(),
            #[cfg(test)]
            starts: Vec::new(),
        }
    }

    /// Returns the folder each kind of dialog starts in.
    pub(super) fn folders(&self) -> &Folders {
        &self.folders
    }

    /// Makes each kind of dialog start in its folder of `folders`.
    pub(super) fn set_folders(&mut self, folders: Folders) {
        self.folders = folders;
    }

    /// Asks for files to open; none when the user cancels.
    pub(super) fn files(&mut self, window: Option<&eframe::Frame>) -> Vec<PathBuf> {
        let chosen = (self.open)(window, self.folders.get(FolderKind::Open));
        self.returned(FolderKind::Open, chosen.unwrap_or_default())
    }

    /// Asks for a scene file; none when the user cancels.
    pub(super) fn scene(&mut self, window: Option<&eframe::Frame>) -> Vec<PathBuf> {
        let chosen = (self.scene)(window, self.folders.get(FolderKind::Open));
        self.returned(FolderKind::Open, chosen.unwrap_or_default())
    }

    /// Asks for the workspace whose layout to use; none when the user cancels.
    pub(super) fn layout(&mut self, window: Option<&eframe::Frame>) -> Vec<PathBuf> {
        let chosen = (self.layout)(window, self.folders.get(FolderKind::Workspace));
        self.returned(FolderKind::Workspace, chosen.unwrap_or_default())
    }

    /// Asks for the template to use; none when the user cancels.
    pub(super) fn template(&mut self, window: Option<&eframe::Frame>) -> Vec<PathBuf> {
        let chosen = (self.template)(window, self.folders.get(FolderKind::Template));
        self.returned(FolderKind::Template, chosen.unwrap_or_default())
    }

    /// Asks where to save `what`, suggesting the file name `name`; `None` when
    /// the user cancels.
    pub(super) fn save(
        &mut self,
        what: Saved,
        name: &str,
        window: Option<&eframe::Frame>,
    ) -> Option<PathBuf> {
        let start = self.folders.get(what.folder());
        let chosen = match what {
            Saved::Workspace => (self.workspace)(window, name, start),
            Saved::Export => (self.export)(window, name, start),
            Saved::Terminal => (self.terminal)(window, name, start),
            Saved::Picture => (self.picture)(window, name, start),
            Saved::Template => (self.template_save)(window, name, start),
        };
        self.returned(what.folder(), Vec::from_iter(chosen)).pop()
    }

    /// Remembers the folder of the first of `paths`, which the dialog of
    /// `kind` returned, as where that dialog starts next, and gives them back.
    fn returned(&mut self, kind: FolderKind, paths: Vec<PathBuf>) -> Vec<PathBuf> {
        #[cfg(test)]
        self.starts
            .push((kind, self.folders.get(kind).map(Path::to_path_buf)));
        let folder = paths
            .first()
            .and_then(|path| path.parent())
            .filter(|parent| !parent.as_os_str().is_empty());
        if let Some(folder) = folder {
            self.folders.set(kind, Some(folder.to_path_buf()));
        }
        paths
    }
}

/// How a test chooses: it shows no dialog of the system's.
#[cfg(test)]
impl Dialogs {
    /// Returns dialogs whose files to open are chosen by `picker`; every other
    /// one is cancelled, until it is told how to choose.
    pub(super) fn choosing(
        picker: impl FnMut(Option<&eframe::Frame>) -> Option<Vec<PathBuf>> + 'static,
    ) -> Self {
        // Files to open, and the layout or template to use, by the same one.
        let picker = std::rc::Rc::new(std::cell::RefCell::new(picker));
        let other = std::rc::Rc::clone(&picker);
        let third = std::rc::Rc::clone(&picker);
        Self {
            open: Box::new(move |window, _| (*picker.borrow_mut())(window)),
            layout: Box::new(move |window, _| (*other.borrow_mut())(window)),
            template: Box::new(move |window, _| (*third.borrow_mut())(window)),
            template_save: Box::new(|_, _, _| None),
            scene: Box::new(|_, _| None),
            workspace: Box::new(|_, _, _| None),
            export: Box::new(|_, _, _| None),
            terminal: Box::new(|_, _, _| None),
            picture: Box::new(|_, _, _| None),
            ..Self::system()
        }
    }

    /// Lets `picker` choose where `what` is saved.
    pub(super) fn choose_save(
        &mut self,
        what: Saved,
        mut picker: impl FnMut(Option<&eframe::Frame>, &str) -> Option<PathBuf> + 'static,
    ) {
        let picker: SavePicker = Box::new(move |window, name, _| picker(window, name));
        match what {
            Saved::Workspace => self.workspace = picker,
            Saved::Export => self.export = picker,
            Saved::Terminal => self.terminal = picker,
            Saved::Picture => self.picture = picker,
            Saved::Template => self.template_save = picker,
        }
    }

    /// Returns where each dialog was asked to start, oldest first.
    pub(super) fn starts(&self) -> &[(FolderKind, Option<PathBuf>)] {
        &self.starts
    }
}

/// Returns a dialog titled `title` for files of the types `filters`, over
/// `window`, starting in the folder `start`.
fn dialog(
    title: &str,
    filters: &[Filter],
    window: Option<&eframe::Frame>,
    start: Option<&Path>,
) -> rfd::FileDialog {
    let mut dialog = rfd::FileDialog::new().set_title(title);
    for (name, extensions) in filters {
        dialog = dialog.add_filter(*name, extensions);
    }
    if let Some(folder) = start {
        dialog = dialog.set_directory(folder);
    }
    if let Some(window) = window {
        dialog = dialog.set_parent(window);
    }
    dialog
}

/// Returns the system's Save dialog for `what`.
fn save_dialog(what: Saved) -> SavePicker {
    Box::new(move |window, name, start| {
        let (title, filters) = what.words();
        dialog(title, filters, window, start)
            .set_file_name(name)
            .save_file()
    })
}
