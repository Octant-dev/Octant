//! # Workspaces Tests
//!
//! A workspace read on a worker, what waits behind it, what a refusal leaves,
//! and a save that fails.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/files/workspaces/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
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
use crate::files::testing::{files, run};
use crate::requests::FileCommand;
use crate::tests::Folder;

#[test]
fn a_failed_save_leaves_the_existing_workspace_unchanged() {
    let folder = Folder::new("atomic-save");
    let path = folder.file("workspace.octant", "the old workspace");
    let mut state = AppState::default();
    state.receive(LoadEvent::WorkspaceSaved { path: path.clone() });
    // A folder has the temporary file's name: the save cannot be written.
    std::fs::create_dir(crate::disk::part_path(&path)).unwrap();
    run(&mut files(), &mut state, FileCommand::SaveWorkspace);
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "the old workspace",
        "the existing file is untouched"
    );
    let notice = &state.notices()[0].text;
    assert!(
        notice.starts_with("workspace.octant was not saved: "),
        "{notice}"
    );
}

#[test]
fn saving_replaces_the_file_whole() {
    let folder = Folder::new("save-replaces");
    let path = folder.file("workspace.octant", "the old workspace");
    let mut state = AppState::default();
    state.receive(LoadEvent::WorkspaceSaved { path: path.clone() });
    run(&mut files(), &mut state, FileCommand::SaveWorkspace);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.starts_with("{\n  \"format_version\": 1,"), "{text}");
    assert!(!folder.0.join("workspace.octant.tmp").exists());
}

/// Returns a runner that saves to `path` when it is asked where, on a disk that
/// writes nothing before the sender it returns sends.
fn slow_disk(path: &Path) -> (Files, std::sync::mpsc::Sender<()>) {
    let (release, held) = std::sync::mpsc::channel::<()>();
    let held = std::sync::Mutex::new(held);
    let path = path.to_path_buf();
    let files = files()
        .with_save_picker(Box::new(move |_, _| Some(path.clone())))
        .with_workspace_writer(std::sync::Arc::new(move |path, document| {
            held.lock().unwrap().recv().unwrap();
            write_workspace(path, document)
        }));
    (files, release)
}

/// Polls until no workspace is being written.
fn wait_for_saves(files: &mut Files, state: &mut AppState) {
    crate::tests::wait_until("the workspace to be written", || {
        files.poll(state);
        if files.saves.len() == 0 {
            Ok(())
        } else {
            Err("still writing".to_owned())
        }
    });
}

#[test]
fn a_save_never_waits_for_the_disk_and_names_the_workspace_once_it_is_written() {
    let folder = Folder::new("slow-save");
    let path = folder.0.join("slow.octant");
    let (mut files, release) = slow_disk(&path);
    let mut state = AppState::default();
    let context = egui::Context::default();
    // The disk is held: these return at once, or the test never ends.
    files.run(FileCommand::SaveWorkspaceAs, &mut state, &context, None);
    files.run(FileCommand::SaveWorkspace, &mut state, &context, None);
    files.poll(&mut state);
    assert!(state.workspace().is_none(), "not written yet");
    assert_eq!(
        files.dialog_starts().len(),
        1,
        "it is not asked where again"
    );
    release.send(()).unwrap();
    release.send(()).unwrap();
    wait_for_saves(&mut files, &mut state);
    assert_eq!(state.workspace(), Some(&*path.canonicalize().unwrap()));
}

#[test]
fn a_save_that_ends_after_another_workspace_opened_leaves_that_one_its_name() {
    let folder = Folder::new("save-overtaken");
    let data = folder.file("data.csv", "time,a\n0,1\n");
    let other = workspace_of(&folder, "other.octant", &data);
    let path = folder.0.join("slow.octant");
    let (mut files, release) = slow_disk(&path);
    let mut state = AppState::default();
    let context = egui::Context::default();
    files.run(FileCommand::SaveWorkspaceAs, &mut state, &context, None);
    let open = FileCommand::OpenWorkspace(other.clone());
    files.run(open, &mut state, &context, None);
    settle(&mut files, &mut state);
    release.send(()).unwrap();
    wait_for_saves(&mut files, &mut state);
    assert!(path.exists(), "what was asked for is written");
    assert_eq!(state.workspace(), Some(&*other.canonicalize().unwrap()));
}

#[test]
fn a_workspace_being_saved_when_the_app_closes_is_written() {
    let folder = Folder::new("save-at-exit");
    let path = folder.0.join("last.octant");
    let (mut files, release) = slow_disk(&path);
    let mut state = AppState::default();
    let context = egui::Context::default();
    files.run(FileCommand::SaveWorkspaceAs, &mut state, &context, None);
    let disk = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(200));
        release.send(()).unwrap();
    });
    drop(files);
    disk.join().unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.starts_with("{\n  \"format_version\": 1,"), "{text}");
}

/// How long a workspace at the size cap takes to read and parse: padded
/// with blanks to 64 MiB around a million channel entries. Run in release
/// mode: `cargo test --release -p octant workspace_at_the_size_cap -- --ignored --nocapture`.
#[test]
#[ignore = "timing: run in release mode"]
fn reading_a_workspace_at_the_size_cap_takes() {
    use std::fmt::Write;
    let mut text = String::from(r#"{ "format_version": 1, "sources": [], "channels": ["#);
    for n in 0..1_000_000 {
        let _ = write!(
            text,
            r#"{}{{ "id": "a/c{n}", "trace": 0 }}"#,
            if n > 0 { "," } else { "" }
        );
    }
    text.push_str(r#"], "views": [], "active_view": 1 }"#);
    let padding = usize::try_from(MAX_WORKSPACE_BYTES).unwrap() - text.len();
    text.push_str(&" ".repeat(padding));
    assert_eq!(text.len() as u64, MAX_WORKSPACE_BYTES);
    let start = std::time::Instant::now();
    let read = read_bounded(text.as_bytes(), MAX_WORKSPACE_BYTES)
        .unwrap()
        .unwrap();
    let read_time = start.elapsed();
    let parsed = WorkspaceDocument::from_json(&read);
    println!("read {read_time:?}, read and parse {:?}", start.elapsed());
    assert!(parsed.is_ok());
}

#[test]
fn a_reader_with_more_than_the_cap_is_refused_without_reading_it_all() {
    use std::io::Read;
    // An endless reader: only cap + 1 bytes may ever be asked of it.
    assert_eq!(read_bounded(std::io::repeat(b'a'), 100).unwrap(), None);
    assert_eq!(
        read_bounded(&b"abc"[..], 3).unwrap().as_deref(),
        Some("abc"),
        "exactly the cap is fine"
    );
    assert_eq!(read_bounded(&b"abcd"[..], 3).unwrap(), None);
    let mut counted = std::io::repeat(b'a').take(1_000_000);
    assert_eq!(read_bounded(&mut counted, 10).unwrap(), None);
    assert_eq!(counted.limit(), 1_000_000 - 11, "it stopped at cap + 1");
}

#[test]
fn a_workspace_file_over_the_size_cap_is_refused_unread() {
    let folder = Folder::new("huge-workspace");
    let path = folder.file("huge.octant", "");
    // A sparse file one byte over the cap: nothing near 64 MB is written.
    std::fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_len(MAX_WORKSPACE_BYTES + 1)
        .unwrap();
    let mut state = AppState::default();
    run(&mut files(), &mut state, FileCommand::OpenWorkspace(path));
    assert_eq!(
        state.notices()[0].text,
        "huge.octant did not open: it is too large to be a workspace."
    );
    assert!(state.workspace().is_none());
}

/// Holds back the worker that reads a workspace file until the test lets
/// that file go, and counts the reads that ended.
#[derive(Clone, Default)]
struct Gate {
    /// The file names let go.
    released: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    /// How many reads have ended.
    finished: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl Gate {
    /// Lets the worker that reads the file called `name` go on.
    fn release(&self, name: &str) {
        self.released.lock().unwrap().push(name.to_owned());
    }

    /// Returns a workspace reader that waits for its file's release.
    fn reader(&self) -> WorkspaceReader {
        let gate = self.clone();
        std::sync::Arc::new(move |path: &Path| {
            let name = file_name(path);
            crate::tests::wait_until("the test to release the workspace", || {
                if gate.released.lock().unwrap().contains(&name) {
                    Ok(())
                } else {
                    Err(format!("{name} is held"))
                }
            });
            let read = read_workspace(path);
            gate.finished
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            read
        })
    }

    /// Waits until `count` reads have ended.
    fn wait_for_reads(&self, count: usize) {
        crate::tests::wait_until("the workers to end", || {
            let done = self.finished.load(std::sync::atomic::Ordering::SeqCst);
            if done >= count {
                Ok(())
            } else {
                Err(format!("{done} of {count} reads ended"))
            }
        });
    }
}

/// Returns a runner whose workspace reader is held by `gate`.
fn held(gate: &Gate) -> Files {
    files().with_workspace_reader(gate.reader())
}

/// Polls until nothing is opening or pending.
fn settle(files: &mut Files, state: &mut AppState) {
    crate::tests::wait_until("the loads to finish", || {
        files.poll(state);
        if state.opening().is_empty() && state.pending_workspace().is_none() {
            Ok(())
        } else {
            Err("still opening".to_owned())
        }
    });
}

/// Writes a workspace file `name` in `folder` that names the recording at
/// `data`, and returns its path.
fn workspace_of(folder: &Folder, name: &str, data: &Path) -> PathBuf {
    let mut state = AppState::default();
    run(
        &mut files(),
        &mut state,
        FileCommand::Open(vec![data.to_path_buf()]),
    );
    let path = folder.0.join(name);
    state.receive(LoadEvent::WorkspaceSaved { path: path.clone() });
    run(&mut files(), &mut state, FileCommand::SaveWorkspace);
    path
}

/// The names of the open sources, in order.
fn names(state: &AppState) -> Vec<&str> {
    state
        .sources()
        .iter()
        .map(|source| source.name.as_str())
        .collect()
}

#[test]
fn a_workspace_is_read_on_a_worker_and_the_state_stays_until_it_is_applied() {
    let folder = Folder::new("ws-worker");
    let old = folder.file("old.csv", "time,a\n0,1\n");
    let new = folder.file("new.csv", "time,b\n0,1\n");
    let workspace = workspace_of(&folder, "new.octant", &new);
    let gate = Gate::default();
    let mut files = held(&gate);
    let mut state = AppState::default();
    run(&mut files, &mut state, FileCommand::Open(vec![old]));

    files.run(
        FileCommand::OpenWorkspace(workspace),
        &mut state,
        &egui::Context::default(),
        None,
    );
    files.poll(&mut state);
    assert_eq!(names(&state), ["old"], "the old state stays live");
    assert_eq!(state.pending_workspace().unwrap().file, "new.octant");
    assert!(state.workspace().is_none());

    gate.release("new.octant");
    settle(&mut files, &mut state);
    assert_eq!(names(&state), ["new"], "the workspace's state replaced it");
    assert!(state.workspace().is_some());
}

#[test]
fn a_second_workspace_cancels_the_first_and_its_result_is_dropped() {
    let folder = Folder::new("ws-cancel");
    let one = folder.file("one.csv", "time,a\n0,1\n");
    let two = folder.file("two.csv", "time,b\n0,1\n");
    let first = workspace_of(&folder, "first.octant", &one);
    let second = workspace_of(&folder, "second.octant", &two);
    let gate = Gate::default();
    let mut files = held(&gate);
    let mut state = AppState::default();
    let context = egui::Context::default();
    files.run(
        FileCommand::OpenWorkspace(first),
        &mut state,
        &context,
        None,
    );
    files.run(
        FileCommand::OpenWorkspace(second),
        &mut state,
        &context,
        None,
    );
    assert_eq!(state.pending_workspace().unwrap().file, "second.octant");

    // The first one's worker ends and sends: nothing is applied for it.
    gate.release("first.octant");
    gate.wait_for_reads(1);
    files.poll(&mut state);
    assert!(state.sources().is_empty() && state.opening().is_empty());
    assert!(state.workspace().is_none(), "the first was not applied");
    assert_eq!(state.pending_workspace().unwrap().file, "second.octant");

    gate.release("second.octant");
    settle(&mut files, &mut state);
    assert_eq!(names(&state), ["two"]);
}

#[test]
fn a_damaged_workspace_is_refused_with_a_notice_and_leaves_the_state() {
    let folder = Folder::new("ws-refused");
    let old = folder.file("old.csv", "time,a\n0,1\n");
    let broken = folder.file("broken.octant", "{ not json");
    let gate = Gate::default();
    let mut files = held(&gate);
    let mut state = AppState::default();
    run(&mut files, &mut state, FileCommand::Open(vec![old]));
    files.run(
        FileCommand::OpenWorkspace(broken),
        &mut state,
        &egui::Context::default(),
        None,
    );
    gate.release("broken.octant");
    settle(&mut files, &mut state);
    assert_eq!(names(&state), ["old"]);
    assert!(state.workspace().is_none());
    assert!(
        state.notices()[0]
            .text
            .starts_with("broken.octant did not open:"),
        "{:?}",
        state.notices()
    );
}

#[test]
fn files_asked_for_wait_behind_the_workspace_and_start_in_order_after_it() {
    let folder = Folder::new("ws-waiting");
    let old = folder.file("old.csv", "time,a\n0,1\n");
    let new = folder.file("new.csv", "time,b\n0,1\n");
    let late = folder.file("late.csv", "time,c\n0,1\n");
    let later = folder.file("later.csv", "time,d\n0,1\n");
    let workspace = workspace_of(&folder, "new.octant", &new);
    let gate = Gate::default();
    let mut files = held(&gate);
    let mut state = AppState::default();
    let context = egui::Context::default();
    run(&mut files, &mut state, FileCommand::Open(vec![old]));
    files.run(
        FileCommand::OpenWorkspace(workspace),
        &mut state,
        &context,
        None,
    );
    files.run(
        FileCommand::Open(vec![late, later]),
        &mut state,
        &context,
        None,
    );
    files.run(FileCommand::OpenSample, &mut state, &context, None);
    assert!(state.opening().is_empty(), "no load started");
    assert_eq!(
        state.pending_workspace().unwrap().waiting,
        ["late.csv", "later.csv", "hop_test.csv"]
    );

    gate.release("new.octant");
    settle(&mut files, &mut state);
    assert_eq!(
        names(&state),
        ["new", "late", "later", "hop_test"],
        "the workspace's recordings first, then the files in the order asked"
    );
}

#[test]
fn files_waiting_behind_a_refused_workspace_open_into_the_current_state() {
    let folder = Folder::new("ws-waiting-refused");
    let old = folder.file("old.csv", "time,a\n0,1\n");
    let late = folder.file("late.csv", "time,c\n0,1\n");
    let broken = folder.file("broken.octant", "{ not json");
    let gate = Gate::default();
    let mut files = held(&gate);
    let mut state = AppState::default();
    let context = egui::Context::default();
    run(&mut files, &mut state, FileCommand::Open(vec![old]));
    files.run(
        FileCommand::OpenWorkspace(broken),
        &mut state,
        &context,
        None,
    );
    files.run(FileCommand::Open(vec![late]), &mut state, &context, None);
    gate.release("broken.octant");
    settle(&mut files, &mut state);
    assert_eq!(names(&state), ["old", "late"]);
}

#[test]
fn files_waiting_behind_a_cancelled_workspace_go_with_it() {
    let folder = Folder::new("ws-waiting-cancelled");
    let new = folder.file("new.csv", "time,b\n0,1\n");
    let late = folder.file("late.csv", "time,c\n0,1\n");
    let first = workspace_of(&folder, "first.octant", &new);
    let second = workspace_of(&folder, "second.octant", &new);
    let gate = Gate::default();
    let mut files = held(&gate);
    let mut state = AppState::default();
    let context = egui::Context::default();
    files.run(
        FileCommand::OpenWorkspace(first),
        &mut state,
        &context,
        None,
    );
    files.run(FileCommand::Open(vec![late]), &mut state, &context, None);
    files.run(
        FileCommand::OpenWorkspace(second),
        &mut state,
        &context,
        None,
    );
    assert!(state.pending_workspace().unwrap().waiting.is_empty());
    gate.release("first.octant");
    gate.release("second.octant");
    settle(&mut files, &mut state);
    assert_eq!(
        names(&state),
        ["new"],
        "late.csv was replaced, as it would have been"
    );
}

#[test]
fn a_waiting_file_is_named_when_it_starts_not_when_it_was_asked_for() {
    let folder = Folder::new("ws-waiting-name");
    let other = std::fs::create_dir_all(folder.0.join("other")).map(|()| folder.0.join("other"));
    let other = other.unwrap();
    let held_name = folder.file("run.csv", "time,a\n0,1\n");
    let waiting = other.join("run.csv");
    std::fs::write(&waiting, "time,z\n0,1\n").unwrap();
    let new = folder.file("new.csv", "time,b\n0,1\n");
    let workspace = workspace_of(&folder, "new.octant", &new);
    let gate = Gate::default();
    let mut files = held(&gate);
    let mut state = AppState::default();
    let context = egui::Context::default();
    run(&mut files, &mut state, FileCommand::Open(vec![held_name]));
    files.run(
        FileCommand::OpenWorkspace(workspace),
        &mut state,
        &context,
        None,
    );
    files.run(FileCommand::Open(vec![waiting]), &mut state, &context, None);
    gate.release("new.octant");
    settle(&mut files, &mut state);
    assert_eq!(
        names(&state),
        ["new", "run"],
        "asked for while `run` was taken, it starts after the workspace freed the name"
    );
}

#[test]
fn a_scene_asked_for_waits_behind_the_workspace_and_is_shown_in_it() {
    let folder = Folder::new("ws-waiting-scene");
    let recording = folder.file("a.csv", "time,a\n0,1\n");
    let workspace = workspace_of(&folder, "w.octant", &recording);
    let scene = folder.file("rocket.scene.toml", "");
    let gate = Gate::default();
    let mut files = held(&gate);
    let mut state = AppState::default();
    let context = egui::Context::default();
    for path in [workspace, scene] {
        files.run(FileCommand::Open(vec![path]), &mut state, &context, None);
    }
    assert_eq!(
        state.pending_workspace().unwrap().waiting,
        ["rocket.scene.toml"]
    );
    gate.release("w.octant");
    settle(&mut files, &mut state);
    assert_eq!(names(&state), ["a"]);
    let scenes = state
        .views()
        .iter()
        .filter(|view| matches!(view.kind, crate::state::ViewKind::Scene(_)));
    assert_eq!(scenes.count(), 1, "the workspace did not take it away");
}

#[test]
fn the_layout_of_a_workspace_is_used_without_opening_it() {
    let folder = Folder::new("layout-only");
    let monday = folder.file("monday.csv", "time,a\n0,1\n1,2\n");
    let workspace = workspace_of(&folder, "monday.octant", &monday);
    let tuesday = folder.file("tuesday.csv", "time,a\n0,1\n1,2\n");
    let mut files = Files::with_picker(Box::new(move |_| Some(vec![workspace.clone()])));
    let mut state = AppState::default();
    run(&mut files, &mut state, FileCommand::Open(vec![tuesday]));
    run(&mut files, &mut state, FileCommand::ChooseLayout);
    assert_eq!(names(&state), ["tuesday"], "its recordings are not opened");
    assert_eq!(state.workspace(), None);
    assert_eq!(state.pending_workspace(), None);
    assert!(state.notices()[0]
        .text
        .starts_with("The layout of monday.octant"));
}

#[test]
fn a_view_is_saved_as_a_template_and_used_for_other_data() {
    use crate::state::{Intent, ViewId};
    let folder = Folder::new("template");
    let monday = folder.file("monday.csv", "time,a\n0,1\n1,2\n");
    let tuesday = folder.file("tuesday.csv", "time,a\n0,1\n1,2\n");
    let template = folder.0.join("climb.octant");
    let chosen = template.clone();
    let mut files = Files::with_picker(Box::new(move |_| Some(vec![chosen.clone()])));
    let target = folder.0.join("climb");
    files
        .dialogs
        .choose_save(Saved::Template, move |_, _| Some(target.clone()));
    let mut state = AppState::default();
    run(&mut files, &mut state, FileCommand::Open(vec![monday]));
    let view = state.views().active().id;
    run(
        &mut files,
        &mut state,
        FileCommand::SaveTemplate(ViewId(99)),
    );
    assert!(!template.exists(), "there is no such view");
    run(&mut files, &mut state, FileCommand::SaveTemplate(view));
    assert!(template.exists());
    assert_eq!(
        state.notices()[0].text,
        "The template climb.octant is saved."
    );
    assert_eq!(state.workspace(), None, "it is not the workspace's file");

    let mut state = AppState::default();
    run(&mut files, &mut state, FileCommand::Open(vec![tuesday]));
    let view = state.views().active().id;
    state.apply(Intent::SetPlotFill { view, filled: true });
    let before = state.views().iter().count();
    run(&mut files, &mut state, FileCommand::ChooseTemplate(view));
    assert_eq!(names(&state), ["tuesday"]);
    assert_eq!(state.views().iter().count(), before + 1);
    let shown = state.views().active().kind.channels().unwrap();
    assert_eq!(shown[0].as_str(), "tuesday/a");
    assert_eq!(state.pending_workspace(), None);
}
